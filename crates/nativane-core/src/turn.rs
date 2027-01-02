//! The turn loop: section 3 of the architecture document.

use std::mem;
use std::ops::ControlFlow;
use std::rc::Rc;
use std::thread;

use crate::application::{Inner, OnDrop};
use crate::event::Handler;
use crate::post::Budget;
use crate::rows::Seen;
use crate::tree::Obstacle;
use crate::{
    Action, Answer, Application, Event, EventKind, Files, InputError, InputEvent, LayoutMode,
    MenuRole, Moment, NodeId, PropertyId, TurnError, Value, ValueType, WidgetKind,
};

/// How many rounds the work that arises during a turn may take. One round
/// handles one piece of work and settles the signals once.
pub(crate) const MAX_ROUNDS: usize = 100;

/// How many nodes may wait for the batch that posted callbacks share. Making their
/// controls takes far longer than the callbacks, and nothing interrupts a batch. So
/// it is small enough that the longest turn is no longer than with a batch for each
/// callback; measured with GTK and on macOS.
const SHARED_BATCH: usize = 20;

/// How many rounds in a row may only settle for that batch, while effects go on to
/// create effects. It then goes out as it is, so that an endless chain does not keep
/// away what would end it, such as `quit`.
const MAX_SETTLING: usize = MAX_ROUNDS / 2;

/// What a round begins with.
#[derive(Clone, Copy, PartialEq)]
enum Step {
    /// `quit`, or the first piece of work in the queue, if there is any.
    Work,
    Posted,
    /// Nothing: it only settles the signals.
    Settle,
}

/// Something a turn has to handle, besides posted callbacks and `quit`.
pub(crate) enum Work {
    /// Input from the backend. `echo` marks what the user did not cause.
    /// `seen` is what a Table showed when its rows were selected.
    Input {
        event: InputEvent,
        echo: bool,
        seen: Option<Rc<Seen>>,
    },
    /// `close` was called for the window. Those over it close with it.
    Closed(NodeId),
    /// Something that the platform has refused, for the error of the turn.
    Failed(TurnError),
}

impl Inner {
    /// Whether a turn has something left to do, apart from posted callbacks.
    fn has_work(&self) -> bool {
        self.has_to_quit()
            || !self.queue.borrow().is_empty()
            || self.clipboard.has_waiting()
            || self.signals.borrow().is_pending()
            || self.tree.borrow().has_unsent()
            || self.has_stale_layout()
            // A release function has opened a window while `quit` took one.
            || (self.has_quit.get() && !self.tree.borrow().roots().is_empty())
    }

    /// Whether `quit` was called and the windows have not been closed for it.
    fn has_to_quit(&self) -> bool {
        self.shared.is_quitting() && !self.has_quit.get()
    }

    /// Whether something waits that nobody would request a turn for again.
    fn has_waiting(&self) -> bool {
        !self.queue.borrow().is_empty()
            || self.clipboard.has_waiting()
            || self.shared.has_after_turn()
    }

    /// Whether posted callbacks wait that still are to run.
    fn has_posted(&self) -> bool {
        !self.shared.is_quitting() && !self.posted.borrow().is_empty()
    }

    /// Whether the focus is still to be given, or a node to be scrolled into view.
    fn has_last_steps(&self) -> bool {
        self.focus.get().is_some()
            || !self.scroll.borrow().is_empty()
            || !self.scroll_rows.borrow().is_empty()
    }

    /// What a Table reports from here on is not an answer to what was before.
    fn begin_work(&self) {
        self.work.set(self.work.get() + 1);
    }

    /// The last steps of a turn that has settled: `focus` was called, or
    /// `scroll_into_view`. What the change of focus causes comes before the
    /// scrolling: an edit of the control that had it, or another call of `focus`,
    /// may change where the node is. The turn then gets here again, or the next one.
    fn give_focus(&self, app: &Application) {
        if let Some(node) = self.focus.take() {
            // Fails if the user could not focus it, or if the platform refuses.
            // Both are documented.
            let _ = app.perform(node, &Action::Focus);
            if self.has_work() || self.focus.get().is_some() {
                return;
            }
        }
        for (table, key) in self.scroll_rows.take() {
            // Fails if it is not shown or has no such record. Both are documented.
            let _ = app.perform(table, &Action::ScrollToKey(key));
        }
        // The function that finds a record may have changed something.
        if !self.has_work() {
            self.scroll_into_view(app);
        }
    }

    /// For each ScrollView, only the last node counts that is directly in it.
    fn scroll_into_view(&self, app: &Application) {
        let asked = self.scroll.take();
        let mut views = Vec::new();
        let mut last = Vec::new();
        for node in asked.into_iter().rev() {
            let around = self.tree.borrow().views_around(node);
            if let Some(&view) = around.unwrap_or_default().first()
                && !views.contains(&view)
            {
                views.push(view);
                last.push(node);
            }
        }
        for node in last.into_iter().rev() {
            // Fails if it is not shown, which is documented.
            let _ = app.perform(node, &Action::ScrollTo);
        }
    }
}

impl Application {
    /// Runs one turn: handles the waiting input and callbacks, and brings the
    /// backend up to date, until nothing is pending. Costs next to nothing if
    /// nothing is. Posted callbacks for which there is no time, see
    /// [`POST_BUDGET`](crate::POST_BUDGET), have the next turn, which this one
    /// requests.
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
        let after = self.run_after_turn(&result);
        result.and(after)
    }

    fn run_after_turn(&self, turn: &Result<(), TurnError>) -> Result<(), TurnError> {
        let shared = &self.inner.shared;
        let Some(mut callback) = shared.start_after_turn() else {
            return Ok(());
        };
        // Also when a panic unwinds that a binding catches.
        let _reset = OnDrop(|| shared.end_after_turn());
        match callback(self, turn) {
            ControlFlow::Break(result) => result,
            ControlFlow::Continue(result) => {
                shared.repeat_after_turn(callback);
                result
            }
        }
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
            inner.begin_work();
            self.resume_rows();
            // Also when a panic unwinds that a binding catches.
            let _end = OnDrop(|| {
                inner.in_turn.set(false);
                let is_cut_short =
                    thread::panicking() && (inner.has_waiting() || inner.is_put_off.get());
                if is_cut_short || inner.has_posted() || inner.has_to_quit() || self.has_rows_left()
                {
                    inner.shared.request_turn();
                }
            });
            self.run_rounds()
        };
        inner.repeat_refused_turn();
        if self.is_finished() {
            self.drop_pastes();
        }
        let failed = matches!(
            result,
            Err(TurnError::Input(_)
                | TurnError::Apply(_)
                | TurnError::InvalidSize { .. }
                | TurnError::NotCopied(_)
                | TurnError::NotPasted(_))
        );
        if failed && (inner.has_work() || inner.has_last_steps()) {
            inner.shared.request_turn();
        }
        result
    }

    fn run_rounds(&self) -> Result<(), TurnError> {
        let inner = &self.inner;
        {
            let mut taken = inner.shared.take();
            let mut posted = inner.posted.borrow_mut();
            if posted.is_empty() {
                // Frees the memory of a list that was long once.
                *posted = taken;
            } else {
                posted.append(&mut taken);
            }
        }
        // What waited before the turn goes before the posted callbacks, and what
        // arises in it after those that it has time for.
        let mut first = inner.queue.borrow().len();
        let mut rounds_left = first + MAX_ROUNDS;
        let mut budget = Budget::default();
        // How much of the queue goes before `quit`, once that was called: what
        // waited then. An application may save in its handlers for `closed`, so
        // these find what the user has typed.
        let mut before_quit = None;
        // Decided at the end of the round before, together with whether that one
        // sends its changes.
        let mut step = match () {
            // A panic has ended the last turn before its batch. If this one ends so as
            // well, the next goes on with the other work: a signal may always panic.
            () if inner.is_put_off.take() => Step::Settle,
            () if first == 0 && inner.has_posted() => Step::Posted,
            () => Step::Work,
        };
        // Whether posted callbacks may have changed what is put off. Then nothing
        // but another one runs before the batch.
        let mut is_shared = step == Step::Settle;
        // How many rounds have only settled since the last posted callback, at most
        // `MAX_SETTLING`.
        let mut settled = 0;
        loop {
            if inner.has_to_quit() && before_quit.is_none() {
                let waiting = inner.queue.borrow().len();
                before_quit = Some(waiting);
                // What has arisen in this turn has waited by now as well.
                rounds_left += waiting.saturating_sub(first);
            }
            match step {
                Step::Posted => {
                    budget.begin();
                    // It has waited before the turn, so its round does not count, nor
                    // do those that the ones before it needed for their batch.
                    rounds_left += 1 + mem::take(&mut settled);
                    is_shared = true;
                    // If it panics, or what depends on it.
                    inner.is_put_off.set(true);
                    let callback = inner.posted.borrow_mut().pop_front();
                    if let Some(callback) = callback {
                        inner.begin_work();
                        inner.posted_run.set(inner.posted_run.get() + 1);
                        callback(self);
                    }
                }
                Step::Settle => settled += 1,
                Step::Work if before_quit == Some(0) && inner.has_to_quit() => {
                    self.close_windows();
                }
                Step::Work => {
                    first = first.saturating_sub(1);
                    before_quit = before_quit.map(|left: usize| left.saturating_sub(1));
                    let work = inner.queue.borrow_mut().pop_front();
                    if let Some(work) = work {
                        inner.begin_work();
                        self.handle(work)?;
                    }
                }
            }
            self.find_rows();
            self.settle_signals();
            self.use_clipboard();
            if inner.has_quit.get() {
                // Opened by the handlers, or by an effect just now.
                self.destroy_roots();
            }
            let may_post = || first == 0 && inner.has_posted() && budget.is_left();
            let mut is_posted = may_post();
            let is_full = inner.tree.borrow().unsent_len() >= SHARED_BATCH;
            // Between two posted callbacks no handler runs and nothing is drawn, so
            // only a callback can tell that the controls are behind: `perform`,
            // `observe` and a loop of the platform do. An effect created while
            // settling runs in the next round, and its node should not be sent
            // without its value.
            let is_followed = step == Step::Posted && is_posted && !is_full;
            let is_incomplete = settled < MAX_SETTLING && inner.signals.borrow().has_new_effects();
            let is_put_off = is_followed || is_incomplete;
            inner.is_put_off.set(is_put_off && rounds_left > 1);
            if !inner.is_put_off.get() {
                // Should a function of the application for rows panic, the next turn sends
                // what is there.
                inner.is_put_off.set(true);
                // A row may have a Table in it.
                self.build_rows();
                self.fetch_rows();
                inner.is_put_off.set(false);
                self.send_ops()?;
                inner.update_layout()?;
                self.settle_heights();
                is_shared = false;
                // The batch and the layout have taken some of the time.
                is_posted = may_post();
            }
            step = match () {
                () if is_shared && (is_full || !is_posted) => Step::Settle,
                () if is_posted => Step::Posted,
                () => Step::Work,
            };

            rounds_left -= 1;
            if !inner.has_work() && step != Step::Posted {
                inner.give_focus(self);
                // The control that lost the focus may have reported an edit, or a handler
                // may have asked for another focus or node.
                if !inner.has_work() && !inner.has_last_steps() {
                    return Ok(());
                }
            }
            if rounds_left == 0 {
                return Err(TurnError::Unsettled);
            }
        }
    }

    /// Step 1 of a round, unless that is a posted callback or `quit`.
    fn handle(&self, work: Work) -> Result<(), TurnError> {
        match work {
            Work::Input { event, echo, seen } => self.handle_input(event, echo, seen)?,
            Work::Closed(window) => {
                let mut windows = self.inner.tree.borrow().roots_over(window);
                windows.push(window);
                self.close_in_order(windows);
            }
            Work::Failed(error) => return Err(error),
        }
        Ok(())
    }

    /// Carries out [`quit`](Self::quit), in one piece: the number of windows is
    /// not limited by that of the rounds, and what a handler opens is not sent.
    fn close_windows(&self) {
        // Also when a panic of a handler unwinds that a binding catches.
        let _done = OnDrop(|| self.inner.has_quit.set(true));
        let mut roots = Vec::new();
        {
            let tree = self.inner.tree.borrow();
            for &root in tree.roots() {
                if tree.owner(root).is_none() {
                    roots.extend(tree.roots_over(root));
                    roots.push(root);
                }
            }
        }
        self.close_in_order(roots);
    }

    /// Closes windows one after the other, in one piece.
    fn close_in_order(&self, windows: Vec<NodeId>) {
        for &window in &windows {
            // So that `close` does nothing in the handlers. Fails for a root that
            // is no window.
            let _ = self.change(|tree| {
                tree.end_question(window);
                tree.start_closing(window)
            });
        }
        for window in windows {
            // Nothing if a handler has destroyed it, also its own.
            self.emit(window, EventKind::Closed, None);
            let _ = self.destroy(window);
        }
    }

    fn destroy_roots(&self) {
        for root in self.roots() {
            let _ = self.destroy(root);
        }
    }

    /// The user has chosen an item of a menu. "Quit" asks each Window to close, as its
    /// button does; the others are asked when it is their turn, as a handler may have
    /// closed them by then.
    fn choose(&self, item: NodeId) {
        if !self.is_operable(item) {
            return;
        }
        let role = {
            let tree = self.inner.tree.borrow();
            tree.node(item).map_or(MenuRole::None, |node| node.role())
        };
        match role {
            MenuRole::None | MenuRole::About | MenuRole::Settings => {
                self.emit(item, EventKind::Click, None);
            }
            MenuRole::Quit => {
                for node in self.roots() {
                    if self.kind(node) == Ok(WidgetKind::Window) {
                        self.inner.enqueue(Work::Input {
                            event: InputEvent::CloseRequested { node },
                            echo: false,
                            seen: None,
                        });
                    }
                }
            }
            // The platform does them, and tells nothing.
            MenuRole::Undo
            | MenuRole::Redo
            | MenuRole::Cut
            | MenuRole::Copy
            | MenuRole::Paste
            | MenuRole::SelectAll => {}
        }
    }

    /// Step 3 of a round.
    fn send_ops(&self) -> Result<(), TurnError> {
        if !self.inner.tree.borrow().has_unsent() {
            return Ok(());
        }
        let edited = self.waiting_edits();
        let finished = self.inner.has_quit.get();
        let places = self.places_after_changes();
        let ops = self.inner.tree.borrow_mut().take_ops(&edited, finished);
        if ops.is_empty() {
            return Ok(());
        }
        self.note_focus();
        // Before the backend, which counts as told whatever `apply` returns.
        if self.inner.info.layout == LayoutMode::Core {
            self.inner.layout.apply(&ops);
        }
        let applied = self.inner.call_backend(|backend| backend.apply(&ops));
        self.keep_places(places);
        applied.unwrap_or(Ok(())).map_err(TurnError::Apply)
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
            Work::Input {
                event, echo: false, ..
            } => match event {
                InputEvent::SelectRows { node, .. } => Some((*node, PropertyId::Selection)),
                InputEvent::ShowPage { node, .. } => Some((*node, PropertyId::Value)),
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

    fn handle_input(
        &self,
        event: InputEvent,
        echo: bool,
        seen: Option<Rc<Seen>>,
    ) -> Result<(), InputError> {
        let node = event.node();
        let Ok(kind) = self.kind(node) else {
            return Ok(());
        };
        if echo {
            return Err(InputError::Echo { event });
        }
        // What the user does to a window that is closing comes too late, as the second
        // click of a double click on "OK". What was typed or selected is stored all the
        // same.
        let is_edit = matches!(
            event,
            InputEvent::Edit { .. } | InputEvent::SelectRows { .. } | InputEvent::ShowPage { .. }
        );
        if !is_edit && self.is_closing(node) {
            return Ok(());
        }
        if kind == WidgetKind::Message {
            return self.answer(event);
        }
        if let InputEvent::Files { node, files } = event {
            return self.answer_files(node, kind, files);
        }
        if let InputEvent::Enter { .. } = event {
            if kind == WidgetKind::Table {
                let is_used = !self.is_operable(node)
                    || self.has_selected(node) && self.emit(node, EventKind::Submit, None);
                if !is_used {
                    self.press_primary_around(node);
                }
            } else if self.parent(node) == Ok(None) {
                self.press_primary(node);
            } else {
                return Err(InputError::WrongKind { event, kind });
            }
            return Ok(());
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
                self.emit_edit(node, property, signature.kind, changed);
            }
            InputEvent::SelectRows { ref rows, .. } => {
                let changed = self.select_rows(node, rows, seen);
                self.emit_edit(node, PropertyId::Selection, signature.kind, changed);
            }
            InputEvent::ShowPage { page, .. } => {
                let changed = self.inner.tree.borrow_mut().choose_page(node, page);
                self.emit_edit(node, PropertyId::Value, signature.kind, changed);
            }
            InputEvent::Submit { .. } if kind == WidgetKind::Table && !self.has_selected(node) => {}
            InputEvent::Click { .. } if kind == WidgetKind::MenuItem => self.choose(node),
            InputEvent::Click { .. } | InputEvent::Submit { .. } => {
                let is_handled = !self.is_operable(node) || self.emit(node, signature.kind, None);
                // Enter in a text input that does nothing with it. For a Table this is a
                // double click, which is no Enter.
                if kind == WidgetKind::TextInput && !is_handled {
                    self.press_primary_around(node);
                }
            }
            InputEvent::Ask { text, .. } => {
                if self.is_operable(node) {
                    self.emit(node, signature.kind, Some(Value::String(text)));
                }
            }
            // Of a Message or a file dialog alone, above.
            InputEvent::Enter { .. } | InputEvent::Answer { .. } | InputEvent::Files { .. } => {}
            InputEvent::CloseRequested { .. } => {
                let obstacle = self.inner.tree.borrow().obstacle(node);
                if matches!(obstacle, Some(Obstacle::Covered(_))) {
                    // The platform has let the user reach a window behind another.
                } else if !self.emit(node, signature.kind, None) {
                    // Cannot fail, the node exists and has the event.
                    let _ = self.close(node);
                }
            }
        }
        Ok(())
    }

    /// What the user does to a Message. The first answer ends it.
    fn answer(&self, event: InputEvent) -> Result<(), InputError> {
        let node = event.node();
        let answer = match event {
            InputEvent::Answer { answer, .. } => Some(answer),
            InputEvent::Enter { .. } => Some(Answer::Confirm),
            InputEvent::CloseRequested { .. } => self.inner.tree.borrow().dismissal(node),
            _ => {
                let kind = WidgetKind::Message;
                return Err(InputError::WrongKind { event, kind });
            }
        };
        // The button may have gone since.
        let is_there = |answer: &Answer| self.inner.tree.borrow().answers(node).contains(answer);
        if let Some(answer) = answer.filter(is_there)
            && self.is_operable(node)
        {
            // A second one, which waits already, is dropped with the node.
            self.inner.tree.borrow_mut().end_question(node);
            self.emit(node, answer.event(), None);
            // Fails if the handler has destroyed it.
            let _ = self.destroy(node);
        }
        Ok(())
    }

    /// What came of an OpenDialog or a SaveDialog, which ends it. The platform has closed its
    /// dialog already, so this counts also with another window in front of it.
    fn answer_files(&self, node: NodeId, kind: WidgetKind, files: Files) -> Result<(), InputError> {
        let event = InputEvent::Files { node, files };
        let Some(signature) = event.signature(kind) else {
            return Err(InputError::WrongKind { event, kind });
        };
        let InputEvent::Files { files, .. } = event else {
            return Ok(());
        };
        let owner = self.owner(node).ok().flatten();
        let (value, result) = match files {
            Files::Chosen(paths) if paths.is_empty() => (None, Ok(())),
            Files::Chosen(paths) if signature.payload == Some(ValueType::Strings) => {
                (Some(Value::Strings(paths.into())), Ok(()))
            }
            // Of the one path that there is.
            Files::Chosen(paths) => (paths.into_iter().next().map(Value::String), Ok(())),
            Files::Cancelled => (None, Ok(())),
            Files::WithoutPath(names) => (None, Err(InputError::WithoutPath { kind, names })),
            Files::Failed(reason) => (None, Err(InputError::NoDialog { kind, reason })),
        };
        self.inner.tree.borrow_mut().end_question(node);
        self.emit(node, signature.kind, value);
        // Fails if the handler has destroyed it.
        let _ = self.destroy(node);
        if let (Err(InputError::WithoutPath { names, .. }), Some(owner)) = (&result, owner) {
            self.tell_of_no_path(names, owner);
        }
        result
    }

    /// Tells the user why nothing came of the choice.
    fn tell_of_no_path(&self, names: &[String], owner: NodeId) {
        let Ok(message) = self.create(WidgetKind::Message) else {
            return;
        };
        let title = "This file cannot be used";
        let text = format!(
            "{}\n\nIt has no path that this application can read.",
            names.join("\n")
        );
        let is_open = self
            .set(message, PropertyId::Title, title)
            .and_then(|()| self.set(message, PropertyId::Text, text))
            .and_then(|()| self.open(message, owner));
        // The handler may have closed the window.
        if is_open.is_err() {
            let _ = self.destroy(message);
        }
    }

    /// Whether the window that a node is in is about to be destroyed.
    fn is_closing(&self, node: NodeId) -> bool {
        let tree = self.inner.tree.borrow();
        tree.top(node).is_some_and(|root| tree.is_closing(root))
    }

    /// Whether nothing keeps the user from operating a node.
    fn is_operable(&self, node: NodeId) -> bool {
        self.inner.tree.borrow().obstacle(node).is_none()
    }

    /// Enter in a control that has no use for the key.
    fn press_primary_around(&self, node: NodeId) {
        let root = self.inner.tree.borrow().top(node);
        root.into_iter().for_each(|root| self.press_primary(root));
    }

    /// Enter in a root, with no control that takes the key.
    fn press_primary(&self, root: NodeId) {
        let button = self.inner.tree.borrow().primary_button(root);
        if let Some(button) = button.filter(|button| self.is_operable(*button)) {
            self.emit(button, EventKind::Click, None);
        }
    }

    /// Tells of a value that the user has changed, if it is another one.
    fn emit_edit(&self, node: NodeId, of: PropertyId, kind: EventKind, value: Option<Value>) {
        if let Some(value) = value {
            let effect = self.inner.tree.borrow().effect_of(node, of);
            if let Some(effect) = effect {
                self.inner.signals.borrow_mut().repeat_effect(effect);
            }
            self.emit(node, kind, Some(value));
        }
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
