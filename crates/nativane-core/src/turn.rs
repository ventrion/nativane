//! The turn loop: section 3 of the architecture document.

use std::rc::Rc;

use crate::application::{Inner, OnDrop, Quit};
use crate::event::Handler;
use crate::post::Callback;
use crate::{
    Action, Application, Event, EventKind, InputError, InputEvent, LayoutMode, Moment, NodeId,
    PropertyId, TurnError, Value,
};

/// How many rounds the work that arises during a turn may take. One round
/// handles one piece of work and settles the signals once.
pub(crate) const MAX_ROUNDS: usize = 100;

/// Something a turn has to handle.
pub(crate) enum Work {
    /// Input from the backend. `echo` marks what the user did not cause.
    Input { event: InputEvent, echo: bool },
    /// `close` was called for the window.
    Closed(NodeId),
    /// `quit` was called.
    Quit,
    /// A callback from [`Poster::post`](crate::Poster::post).
    Posted(Callback),
}

impl Inner {
    /// Whether a turn has something left to do.
    fn has_work(&self) -> bool {
        !self.queue.borrow().is_empty()
            || self.signals.borrow().is_pending()
            || self.tree.borrow().has_unsent()
            || self.has_stale_layout()
            // A release function has opened a window while `quit` took one.
            || (self.quit.get() == Quit::Done && !self.tree.borrow().roots().is_empty())
    }

    /// The last step of a turn that has settled: `focus` was called.
    fn give_focus(&self, app: &Application) {
        if let Some(node) = self.focus.take() {
            // Fails if the user could not focus it, or if the platform refuses.
            // Both are documented.
            let _ = app.perform(node, &Action::Focus);
        }
    }
}

impl Application {
    /// Runs one turn: handles the waiting input and callbacks, and brings the
    /// backend up to date, until nothing is pending. Costs next to nothing if
    /// nothing is.
    ///
    /// The platform's loop calls this whenever the core has requested a turn.
    /// It is an error inside a handler, a callback, a recomputation or a
    /// method of the backend.
    ///
    /// Work that arises during the turn may take 100 rounds, in addition to
    /// one for everything that was waiting at the start. Each round also
    /// settles the signals that are affected when it gets there; what effects
    /// change then waits for the next round. After that the turn
    /// ends with [`TurnError::Unsettled`] instead of hanging. [`TurnError`]
    /// says what state each error leaves.
    ///
    /// Afterwards it runs at most one callback of
    /// [`Poster::post_after_turn`](crate::Poster::post_after_turn), whose error
    /// it returns if the turn itself had none.
    pub fn run_turn(&self) -> Result<(), TurnError> {
        let result = self.run_one_turn();
        if result == Err(TurnError::Reentrant) {
            return result;
        }
        self.notify(Moment::Turn);
        let after = self.run_after_turn();
        result.and(after)
    }

    fn run_after_turn(&self) -> Result<(), TurnError> {
        let shared = &self.inner.shared;
        let Some(callback) = shared.start_after_turn() else {
            return Ok(());
        };
        // Also when a panic unwinds that a binding catches.
        let _reset = OnDrop(|| shared.end_after_turn());
        callback(self)
    }

    fn run_one_turn(&self) -> Result<(), TurnError> {
        let inner = &self.inner;
        let is_computing = inner.recomputing.get() > 0;
        if inner.in_turn.get() || is_computing || inner.is_backend_busy() {
            inner.refused.set(true);
            return Err(TurnError::Reentrant);
        }
        let result = {
            inner.in_turn.set(true);
            // Also when a panic unwinds that a binding catches.
            let _reset = OnDrop(|| inner.in_turn.set(false));
            self.run_rounds()
        };
        inner.repeat_refused_turn();
        let failed = matches!(
            result,
            Err(TurnError::Input(_) | TurnError::Apply(_) | TurnError::InvalidSize { .. })
        );
        if failed && (inner.has_work() || inner.focus.get().is_some()) {
            inner.shared.request_turn();
        }
        result
    }

    fn run_rounds(&self) -> Result<(), TurnError> {
        let inner = &self.inner;
        let mut rounds_left = {
            let posted = inner.shared.take();
            let mut queue = inner.queue.borrow_mut();
            queue.extend(posted.into_iter().map(Work::Posted));
            queue.len() + MAX_ROUNDS
        };
        loop {
            let work = inner.queue.borrow_mut().pop_front();
            if let Some(work) = work {
                self.handle(work)?;
            }
            self.settle_signals();
            if inner.quit.get() == Quit::Done {
                // Opened by the handlers, or by an effect just now.
                self.destroy_roots();
            }
            // An effect created while settling runs in the next round, and
            // its node should not be sent without its value.
            if rounds_left == 1 || !inner.signals.borrow().has_new_effects() {
                self.send_ops()?;
                inner.update_layout()?;
            }

            rounds_left -= 1;
            if !inner.has_work() {
                inner.give_focus(self);
                // The control that lost the focus may have reported an edit.
                if !inner.has_work() {
                    return Ok(());
                }
            }
            if rounds_left == 0 {
                return Err(TurnError::Unsettled);
            }
        }
    }

    /// Step 1 of a round.
    fn handle(&self, work: Work) -> Result<(), TurnError> {
        match work {
            Work::Input { event, echo } => self.handle_input(event, echo)?,
            Work::Closed(window) => {
                self.emit(window, EventKind::Closed, None);
                // Fails if the handler has destroyed the window itself.
                let _ = self.destroy(window);
            }
            Work::Quit => self.close_windows(),
            Work::Posted(callback) => callback(self),
        }
        Ok(())
    }

    /// Carries out [`quit`](Self::quit), in one piece: the number of windows is
    /// not limited by that of the rounds, and what a handler opens is not sent.
    fn close_windows(&self) {
        // Also when a panic of a handler unwinds that a binding catches.
        let _done = OnDrop(|| self.inner.quit.set(Quit::Done));
        let roots = self.roots();
        for &root in &roots {
            // So that `close` does nothing in the handlers. Fails for a root that
            // is no Window.
            let _ = self.change(|tree| tree.start_closing(root));
        }
        for root in roots {
            // Nothing if the handler of another window has destroyed it.
            self.emit(root, EventKind::Closed, None);
            let _ = self.destroy(root);
        }
    }

    fn destroy_roots(&self) {
        for root in self.roots() {
            let _ = self.destroy(root);
        }
    }

    /// Step 3 of a round.
    fn send_ops(&self) -> Result<(), TurnError> {
        if !self.inner.tree.borrow().has_unsent() {
            return Ok(());
        }
        let edited = self.waiting_edits();
        let finished = self.inner.quit.get() == Quit::Done;
        let ops = self.inner.tree.borrow_mut().take_ops(&edited, finished);
        if ops.is_empty() {
            return Ok(());
        }
        // Before the backend, which counts as told whatever `apply` returns.
        if self.inner.info.layout == LayoutMode::Core {
            self.inner.layout.apply(&ops);
        }
        self.inner
            .call_backend(|backend| backend.apply(&ops))
            .unwrap_or(Ok(()))
            .map_err(TurnError::Apply)
    }

    /// The properties whose control shows an edit that is still in the queue.
    ///
    /// Sending an older value now would overwrite what the user typed, and
    /// once the edit is handled the tree would take the control's content to
    /// be the edit, which it no longer is. The edit is handled in this turn
    /// and decides the value, so there is no need to send one before.
    fn waiting_edits(&self) -> Vec<(NodeId, PropertyId)> {
        let tree = self.inner.tree.borrow();
        let queue = self.inner.queue.borrow();
        let edits = queue.iter().filter_map(|work| match work {
            Work::Input { event, echo: false } => match event {
                InputEvent::Edit { node, value } => {
                    let kind = tree.node(*node).ok()?.kind();
                    let property = event.signature(kind)?.property?;
                    property.check(value).ok()?;
                    Some((*node, property))
                }
                _ => None,
            },
            _ => None,
        });
        edits.collect()
    }

    fn handle_input(&self, event: InputEvent, echo: bool) -> Result<(), InputError> {
        let node = event.node();
        let Ok(kind) = self.kind(node) else {
            return Ok(());
        };
        if echo {
            return Err(InputError::Echo { event });
        }
        let Some(signature) = event.signature(kind) else {
            return Err(InputError::WrongKind { event, kind });
        };
        match event {
            InputEvent::Edit { ref value, .. } => {
                let Some(property) = signature.property else {
                    return Err(InputError::WrongKind { event, kind });
                };
                if let Err(source) = property.check(value) {
                    return Err(InputError::InvalidValue { event, source });
                }
                let shown = value.clone();
                let mut tree = self.inner.tree.borrow_mut();
                let changed = tree.store_edit(node, property, shown);
                drop(tree);
                self.inner.layout.edited(node, property);
                if let Some(value) = changed {
                    let effect = self.inner.tree.borrow().effect_of(node, property);
                    if let Some(effect) = effect {
                        self.inner.signals.borrow_mut().repeat_effect(effect);
                    }
                    self.emit(node, signature.kind, Some(value));
                }
            }
            InputEvent::Click { .. } | InputEvent::Submit { .. } => {
                let is_operable = self.inner.tree.borrow().obstacle(node).is_none();
                if is_operable {
                    self.emit(node, signature.kind, None);
                }
            }
            InputEvent::CloseRequested { .. } => {
                if !self.emit(node, signature.kind, None) {
                    // Cannot fail, the node exists and has the event.
                    let _ = self.close(node);
                }
            }
        }
        Ok(())
    }

    /// Runs the node's handler. Returns whether there is one.
    fn emit(&self, node: NodeId, kind: EventKind, value: Option<Value>) -> bool {
        let handler: Option<Handler> = {
            let tree = self.inner.tree.borrow();
            let node = tree.node(node).ok();
            node.and_then(|node| node.handler(kind).map(Rc::clone))
        };
        let Some(handler) = handler else {
            return false;
        };
        // Always free: handlers run only here, and turns do not nest.
        if let Ok(mut handler) = handler.try_borrow_mut() {
            handler(&Event { node, kind, value });
        }
        true
    }
}
