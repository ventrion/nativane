//! The signal graph without values: section 4 of the architecture document.
//!
//! [`Graph`] orders the work and never runs application code. Its methods hand
//! back the callbacks they let go of, to be dropped once it is released.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashSet};
use std::num::NonZeroU64;
use std::rc::{Rc, Weak};

use crate::application::{Inner, OnDrop};
use crate::arena::Arena;
use crate::{Application, NodeId, UsageError};

macro_rules! handle {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(NodeId);

        impl $name {
            /// The handle a number stands for. Zero is never a handle.
            pub const fn from_u64(raw: u64) -> Option<$name> {
                match NodeId::from_u64(raw) {
                    Some(raw) => Some($name(raw)),
                    None => None,
                }
            }

            /// The handle as a number, for interfaces such as the C ABI.
            pub const fn to_u64(self) -> NonZeroU64 {
                self.0.to_u64()
            }
        }
    };
}

handle!(
    /// The handle of a source or derived signal. It goes stale when the signal
    /// is released.
    SignalId
);
handle!(
    /// The handle of an effect. It goes stale when the effect is released or
    /// its node destroyed.
    EffectId
);

type Recompute = Rc<RefCell<dyn FnMut(&Application) -> bool>>;
type Run = Rc<RefCell<dyn FnMut(&Application)>>;

/// Callbacks the graph has let go of. Their `Drop` is application code.
#[derive(Default)]
#[must_use = "drop the callbacks only when the graph is no longer borrowed"]
pub(crate) struct Garbage {
    recomputes: Vec<Recompute>,
    runs: Vec<Run>,
}

/// What reads a signal.
#[derive(Clone, Copy)]
enum Dependent {
    Signal(SignalId),
    Effect(EffectId),
}

struct Signal {
    /// The order of creation, which is a dependency order.
    order: u64,
    /// How often the value has changed.
    version: u64,
    /// `None` for a source.
    derived: Option<Derived>,
    dependents: BTreeMap<u64, Dependent>,
    /// The handle was given back; the signal stays for its dependents.
    released: bool,
    /// The source of a row of a List, which only the core changes and releases.
    is_of_row: bool,
}

struct Derived {
    deps: Vec<SignalId>,
    /// The versions of the dependencies at the last recomputation.
    seen: Option<Vec<u64>>,
    recompute: Recompute,
}

struct Effect {
    order: u64,
    node: NodeId,
    deps: Vec<SignalId>,
    /// `None` until it has run.
    seen: Option<Vec<u64>>,
    run: Run,
    /// It was about a row that is gone, so it never runs again.
    has_ended: bool,
}

/// A stale signal or a pending effect makes all that depends on it stale or
/// pending too, until it is brought up to date itself.
pub(crate) struct Graph {
    signals: Arena<Signal>,
    effects: Arena<Effect>,
    /// Derived signals that may be out of date, in dependency order.
    stale: BTreeMap<u64, SignalId>,
    /// Effects that may have to run, in the order of their creation.
    pending: BTreeMap<u64, EffectId>,
    created: u64,
}

impl Graph {
    pub fn new() -> Self {
        Graph {
            signals: Arena::new(),
            effects: Arena::new(),
            stale: BTreeMap::new(),
            pending: BTreeMap::new(),
            created: 0,
        }
    }

    /// Whether a turn has something to settle.
    pub fn is_pending(&self) -> bool {
        !self.stale.is_empty() || !self.pending.is_empty()
    }

    /// Whether an effect still waits for its first run.
    pub fn has_new_effects(&self) -> bool {
        self.pending
            .values()
            .any(|id| self.effects.get(id.0).is_some_and(|b| b.seen.is_none()))
    }

    fn live(&self, id: SignalId) -> Result<&Signal, UsageError> {
        self.signals
            .get(id.0)
            .filter(|signal| !signal.released)
            .ok_or(UsageError::StaleSignal(id))
    }

    pub(crate) fn check_deps(&self, deps: &[SignalId]) -> Result<(), UsageError> {
        deps.iter().try_for_each(|&dep| self.live(dep).map(drop))
    }

    fn is_stale(&self, id: SignalId) -> bool {
        self.signals
            .get(id.0)
            .is_some_and(|signal| self.stale.contains_key(&signal.order))
    }

    fn versions(&self, deps: &[SignalId]) -> Vec<u64> {
        let versions = deps
            .iter()
            .map(|dep| self.signals.get(dep.0).map_or(0, |signal| signal.version));
        versions.collect()
    }

    /// The source of a row of a List.
    pub fn add_row(&mut self) -> Result<SignalId, UsageError> {
        let id = self.add_signal(None)?;
        if let Some(signal) = self.signals.get_mut(id.0) {
            signal.is_of_row = true;
        }
        Ok(id)
    }

    fn check_own(&self, id: SignalId) -> Result<(), UsageError> {
        match self.live(id)?.is_of_row {
            true => Err(UsageError::SignalOfRow(id)),
            false => Ok(()),
        }
    }

    fn add_signal(&mut self, derived: Option<Derived>) -> Result<SignalId, UsageError> {
        self.created += 1;
        let order = self.created;
        let deps = derived.as_ref().map(|d| d.deps.clone());
        let signal = Signal {
            order,
            version: 0,
            derived,
            dependents: BTreeMap::new(),
            released: false,
            is_of_row: false,
        };
        let id = self.signals.insert(signal).map(SignalId);
        let id = id.ok_or(UsageError::TooManySignals)?;
        if let Some(deps) = deps {
            self.connect(&deps, order, Dependent::Signal(id));
            if deps.iter().any(|&dep| self.is_stale(dep)) {
                self.stale.insert(order, id);
            }
        }
        Ok(id)
    }

    fn connect(&mut self, deps: &[SignalId], order: u64, dependent: Dependent) {
        for dep in deps {
            if let Some(signal) = self.signals.get_mut(dep.0) {
                signal.dependents.insert(order, dependent);
            }
        }
    }

    fn add_effect(
        &mut self,
        node: NodeId,
        deps: &[SignalId],
        seen: Option<Vec<u64>>,
        run: &Run,
    ) -> Result<EffectId, UsageError> {
        self.check_deps(deps)?;
        let is_current = seen.as_ref() == Some(&self.versions(deps))
            && !deps.iter().any(|&dep| self.is_stale(dep));
        self.created += 1;
        let order = self.created;
        let effect = Effect {
            order,
            node,
            deps: deps.to_vec(),
            seen,
            run: Rc::clone(run),
            has_ended: false,
        };
        let id = self.effects.insert(effect).map(EffectId);
        let id = id.ok_or(UsageError::TooManyEffects)?;
        self.connect(deps, order, Dependent::Effect(id));
        if !is_current {
            self.pending.insert(order, id);
        }
        Ok(id)
    }

    /// Runs an effect in the next settle step though no signal has changed.
    pub fn repeat_effect(&mut self, id: EffectId) {
        let effect = self.effects.get_mut(id.0);
        if let Some(effect) = effect.filter(|effect| !effect.has_ended) {
            effect.seen = None;
            self.pending.insert(effect.order, id);
        }
    }

    /// The value of a signal has changed.
    fn changed(&mut self, id: SignalId) {
        let Some(signal) = self.signals.get_mut(id.0) else {
            return;
        };
        signal.version += 1;
        let dependents = signal.dependents.values().copied().collect();
        self.mark(dependents);
    }

    /// The recomputation of a signal did not finish, so it is stale again.
    fn spoil(&mut self, id: SignalId) {
        let Some(signal) = self.signals.get_mut(id.0) else {
            return;
        };
        if let Some(derived) = signal.derived.as_mut() {
            derived.seen = None;
            self.mark(vec![Dependent::Signal(id)]);
        }
    }

    fn mark(&mut self, mut waiting: Vec<Dependent>) {
        while let Some(dependent) = waiting.pop() {
            match dependent {
                Dependent::Signal(id) => {
                    let Some(signal) = self.signals.get(id.0) else {
                        continue;
                    };
                    // A stale one has marked its dependents already.
                    if self.stale.insert(signal.order, id).is_none() {
                        waiting.extend(signal.dependents.values().copied());
                    }
                }
                Dependent::Effect(id) => {
                    if let Some(effect) = self.effects.get(id.0) {
                        self.pending.insert(effect.order, id);
                    }
                }
            }
        }
    }

    /// Removes the signals among `waiting` that nothing needs any more, and
    /// then those that only they needed.
    fn free_unused(&mut self, mut waiting: Vec<SignalId>, garbage: &mut Garbage) {
        while let Some(id) = waiting.pop() {
            let is_unused = self
                .signals
                .get(id.0)
                .is_some_and(|s| s.released && s.dependents.is_empty());
            if !is_unused {
                continue;
            }
            let Some(signal) = self.signals.remove(id.0) else {
                continue;
            };
            self.stale.remove(&signal.order);
            if let Some(derived) = signal.derived {
                self.disconnect(&derived.deps, signal.order);
                waiting.extend(derived.deps);
                garbage.recomputes.push(derived.recompute);
            }
        }
    }

    fn disconnect(&mut self, deps: &[SignalId], order: u64) {
        for dep in deps {
            if let Some(signal) = self.signals.get_mut(dep.0) {
                signal.dependents.remove(&order);
            }
        }
    }

    fn release_signal(&mut self, id: SignalId) -> Result<Garbage, UsageError> {
        self.live(id)?;
        if let Some(signal) = self.signals.get_mut(id.0) {
            signal.released = true;
        }
        let mut garbage = Garbage::default();
        self.free_unused(vec![id], &mut garbage);
        Ok(garbage)
    }

    /// Ends the source of a row of a List. What was computed from it keeps its last value
    /// and follows nothing any more, also not the other signals that it depends on: its
    /// record may be gone. What depends on that in turn still follows the others.
    fn end_row(&mut self, id: SignalId) -> Garbage {
        let mut garbage = Garbage::default();
        let Some(source) = self.signals.get_mut(id.0) else {
            return garbage;
        };
        source.released = true;
        let mut unused = vec![id];
        let dependents: Vec<(u64, Dependent)> = source
            .dependents
            .iter()
            .map(|(order, dependent)| (*order, *dependent))
            .collect();
        for (order, dependent) in dependents {
            let deps = match dependent {
                Dependent::Signal(id) => {
                    self.stale.remove(&order);
                    let signal = self.signals.get_mut(id.0);
                    let derived = signal.and_then(|signal| signal.derived.as_mut());
                    derived.map(|derived| std::mem::take(&mut derived.deps))
                }
                Dependent::Effect(id) => {
                    self.pending.remove(&order);
                    self.effects.get_mut(id.0).map(|effect| {
                        effect.has_ended = true;
                        std::mem::take(&mut effect.deps)
                    })
                }
            };
            let deps = deps.unwrap_or_default();
            self.disconnect(&deps, order);
            unused.extend(deps);
        }
        self.free_unused(unused, &mut garbage);
        garbage
    }

    /// Returns the node the effect belonged to.
    fn remove_effect(&mut self, id: EffectId, garbage: &mut Garbage) -> Option<NodeId> {
        let effect = self.effects.remove(id.0)?;
        self.pending.remove(&effect.order);
        self.disconnect(&effect.deps, effect.order);
        self.free_unused(effect.deps, garbage);
        garbage.runs.push(effect.run);
        Some(effect.node)
    }

    /// For the effects of destroyed nodes.
    pub fn remove_effects(&mut self, ids: impl IntoIterator<Item = EffectId>) -> Garbage {
        let mut garbage = Garbage::default();
        for id in ids {
            self.remove_effect(id, &mut garbage);
        }
        garbage
    }
}

impl Application {
    /// Creates a source: a signal whose value the host language changes, and
    /// reports with [`source_changed`](Self::source_changed).
    pub fn create_source(&self) -> Result<SignalId, UsageError> {
        if self.inner.tree.borrow().building.is_some() {
            return Err(UsageError::SourceInRow);
        }
        self.inner.signals.borrow_mut().add_signal(None)
    }

    /// Creates a derived signal. `recompute` computes its value from those of
    /// `deps` and returns whether it changed. It runs once right away, and
    /// after that when a dependency has changed: in the next settle step, or
    /// earlier in [`refresh`](Self::refresh).
    ///
    /// It computes and changes no source: while any recomputation of this
    /// application runs, [`source_changed`](Self::source_changed) is refused.
    /// Side effects belong in an effect. Otherwise it may do whatever a
    /// handler may. To use the application it takes the one it is given; a
    /// captured clone would keep the application alive.
    ///
    /// If it panics, the signal stays stale and is computed again when it is
    /// next needed. A panic in the first run creates no signal.
    pub fn create_derived(
        &self,
        deps: &[SignalId],
        recompute: impl FnMut(&Application) -> bool + 'static,
    ) -> Result<SignalId, UsageError> {
        // Lives until the graph has been released, also if it is refused.
        let recompute: Recompute = Rc::new(RefCell::new(recompute));
        self.bring_up_to_date_all(deps)?;
        let id = {
            let mut graph = self.inner.signals.borrow_mut();
            graph.check_deps(deps)?;
            graph.add_signal(Some(Derived {
                deps: deps.to_vec(),
                seen: None,
                recompute: Rc::clone(&recompute),
            }))?
        };
        let unfinished = Cell::new(true);
        let _discard = OnDrop(|| {
            if unfinished.get() {
                // Cannot fail, nothing else has the handle.
                let _ = self.release_signal(id);
            }
        });
        self.recompute(id);
        unfinished.set(false);
        self.request_settling();
        Ok(id)
    }

    /// Binds a node to signals: `run` runs in the next settle step, and then
    /// in each settle step after one of `deps` has changed. It may do whatever
    /// a handler may. The effect lasts until the node is destroyed or
    /// [`release_effect`](Self::release_effect) is called.
    ///
    /// If `run` panics, the run counts: the effect runs again when a
    /// dependency changes. The panic ends the turn, and the effects that were
    /// still waiting run in the next one.
    ///
    /// A node of another application cannot be told apart: handles are only
    /// meaningful in the application that made them.
    pub fn create_effect(
        &self,
        node: NodeId,
        deps: &[SignalId],
        run: impl FnMut(&Application) + 'static,
    ) -> Result<EffectId, UsageError> {
        self.add_effect(node, deps, None, run)
    }

    /// `seen` are the versions of `deps` that the caller has used already, so
    /// that `run` waits for a change.
    pub(crate) fn add_effect(
        &self,
        node: NodeId,
        deps: &[SignalId],
        seen: Option<Vec<u64>>,
        run: impl FnMut(&Application) + 'static,
    ) -> Result<EffectId, UsageError> {
        // Lives until both borrows have ended, also if it is refused.
        let run: Run = Rc::new(RefCell::new(run));
        let id = {
            let mut tree = self.inner.tree.borrow_mut();
            tree.node(node)?;
            let id = self
                .inner
                .signals
                .borrow_mut()
                .add_effect(node, deps, seen, &run)?;
            tree.add_effect(node, id);
            id
        };
        self.request_settling();
        Ok(id)
    }

    /// Reports that the value of a source changes. The host calls this first
    /// and stores the new value only if it succeeds. That is safe, because no
    /// application code runs inside this call. It reports nothing if the new
    /// value equals the old one.
    ///
    /// Fails with [`UsageError::Recomputing`] inside a recomputation, and for the signal
    /// of a row of a List, which changes with the record.
    pub fn source_changed(&self, source: SignalId) -> Result<(), UsageError> {
        self.inner.signals.borrow().check_own(source)?;
        self.change_source(source)
    }

    /// The same for the source of a row as well.
    pub(crate) fn change_source(&self, source: SignalId) -> Result<(), UsageError> {
        if self.inner.recomputing.get() > 0 {
            return Err(UsageError::Recomputing);
        }
        {
            let mut graph = self.inner.signals.borrow_mut();
            if graph.live(source)?.derived.is_some() {
                return Err(UsageError::NotASource(source));
            }
            graph.changed(source);
        }
        self.request_settling();
        Ok(())
    }

    /// Recomputes a derived signal and what it depends on, as far as sources
    /// have changed since, so that the host can read its current value. The
    /// next settle step does not repeat this. Does nothing for a source, and
    /// for a signal whose recomputation is under way.
    pub fn refresh(&self, signal: SignalId) -> Result<(), UsageError> {
        self.inner.signals.borrow().live(signal)?;
        self.bring_up_to_date(signal);
        Ok(())
    }

    /// Gives up a signal's handle. The signal itself lives as long as a
    /// derived signal or an effect depends on it; then its callback is dropped.
    ///
    /// Fails for the signal of a row of a List, which ends with the row.
    pub fn release_signal(&self, signal: SignalId) -> Result<(), UsageError> {
        self.inner.signals.borrow().check_own(signal)?;
        let _garbage = self.inner.signals.borrow_mut().release_signal(signal)?;
        Ok(())
    }

    /// Ends the source of a row, with the row. Nothing computes from it again.
    pub(crate) fn end_row(&self, record: SignalId) {
        let _garbage = self.inner.signals.borrow_mut().end_row(record);
    }

    /// Removes an effect and drops its callback, after it has returned if it
    /// is running.
    pub fn release_effect(&self, effect: EffectId) -> Result<(), UsageError> {
        let mut garbage = Garbage::default();
        let node = self
            .inner
            .signals
            .borrow_mut()
            .remove_effect(effect, &mut garbage)
            .ok_or(UsageError::StaleEffect(effect))?;
        self.inner.tree.borrow_mut().remove_effect(node, effect);
        Ok(())
    }

    /// A reference that does not keep the application alive, for what the
    /// application itself may come to own.
    pub fn downgrade(&self) -> WeakApplication {
        WeakApplication(Rc::downgrade(&self.inner))
    }

    fn request_settling(&self) {
        if self.inner.signals.borrow().is_pending() {
            self.inner.request_turn();
        }
    }

    /// Makes signals current, and returns their versions.
    pub(crate) fn bring_up_to_date_all(&self, ids: &[SignalId]) -> Result<Vec<u64>, UsageError> {
        self.inner.signals.borrow().check_deps(ids)?;
        ids.iter().for_each(|&id| self.bring_up_to_date(id));
        Ok(self.inner.signals.borrow().versions(ids))
    }

    /// Recomputes the stale signals `root` depends on, dependencies first, and
    /// then `root`. Iterative, because a chain may be long.
    fn bring_up_to_date(&self, root: SignalId) {
        let mut waiting = vec![root];
        let mut expanded = HashSet::new();
        while let Some(&id) = waiting.last() {
            {
                let graph = self.inner.signals.borrow();
                if !graph.is_stale(id) {
                    waiting.pop();
                    continue;
                }
                let derived = graph.signals.get(id.0).and_then(|s| s.derived.as_ref());
                if let Some(derived) = derived.filter(|_| expanded.insert(id)) {
                    let before = waiting.len();
                    let deps = derived.deps.iter().copied();
                    waiting.extend(deps.filter(|&dep| graph.is_stale(dep)));
                    if waiting.len() > before {
                        continue;
                    }
                }
            }
            waiting.pop();
            self.recompute(id);
        }
    }

    /// Runs the callback of a derived signal, if a dependency has changed.
    fn recompute(&self, id: SignalId) {
        let recompute = {
            let graph = self.inner.signals.borrow();
            let derived = graph.signals.get(id.0).and_then(|s| s.derived.as_ref());
            derived.map(|derived| Rc::clone(&derived.recompute))
        };
        let Some(recompute) = recompute else {
            return;
        };
        // Taken: the callback is reading its own signal.
        let Ok(mut callback) = recompute.try_borrow_mut() else {
            return;
        };
        let has_new_input = {
            let mut graph = self.inner.signals.borrow_mut();
            let graph = &mut *graph;
            let deps = graph.signals.get(id.0).and_then(|s| s.derived.as_ref());
            let Some(versions) = deps.map(|d| graph.versions(&d.deps)) else {
                return;
            };
            let Some(signal) = graph.signals.get_mut(id.0) else {
                return;
            };
            graph.stale.remove(&signal.order);
            let Some(derived) = signal.derived.as_mut() else {
                return;
            };
            let has_new_input = derived.seen.as_ref() != Some(&versions);
            derived.seen = Some(versions);
            has_new_input
        };
        if !has_new_input {
            return;
        }
        let inner = &self.inner;
        inner.recomputing.set(inner.recomputing.get() + 1);
        let changed = {
            let unwinds = Cell::new(true);
            let _finish = OnDrop(|| {
                inner.recomputing.set(inner.recomputing.get() - 1);
                if unwinds.get() {
                    inner.signals.borrow_mut().spoil(id);
                }
                if inner.recomputing.get() == 0 && !inner.in_turn.get() {
                    inner.repeat_refused_turn();
                }
            });
            let changed = callback(self);
            unwinds.set(false);
            changed
        };
        if changed {
            inner.signals.borrow_mut().changed(id);
        }
    }

    /// Step 2 of a round: recomputes the derived signals that are stale now,
    /// and then runs the effects that are pending now. What the callbacks
    /// change on the way waits for the next round.
    pub(crate) fn settle_signals(&self) {
        let (stale, pending): (Vec<SignalId>, Vec<EffectId>) = {
            let graph = self.inner.signals.borrow();
            let stale = graph.stale.values().copied().collect();
            (stale, graph.pending.values().copied().collect())
        };
        for id in stale {
            self.bring_up_to_date(id);
        }
        for id in pending {
            self.run_effect(id);
        }
    }

    fn run_effect(&self, id: EffectId) {
        let deps = {
            let graph = self.inner.signals.borrow();
            let effect = graph.effects.get(id.0);
            let effect = effect.filter(|b| graph.pending.contains_key(&b.order));
            effect.map(|effect| effect.deps.clone())
        };
        let Some(deps) = deps else {
            return;
        };
        for &dep in &deps {
            self.bring_up_to_date(dep);
        }
        let run = {
            let mut graph = self.inner.signals.borrow_mut();
            let versions = graph.versions(&deps);
            let graph = &mut *graph;
            let Some(effect) = graph.effects.get_mut(id.0) else {
                return;
            };
            graph.pending.remove(&effect.order);
            let has_new_input = effect.seen.as_ref() != Some(&versions);
            effect.seen = Some(versions);
            has_new_input.then(|| Rc::clone(&effect.run))
        };
        // Always free: effects run only here, and turns do not nest.
        if let Some(run) = run
            && let Ok(mut callback) = run.try_borrow_mut()
        {
            callback(self);
        }
    }
}

/// See [`Application::downgrade`]. Two are equal if they refer to the same
/// application.
#[derive(Clone)]
pub struct WeakApplication(Weak<Inner>);

impl PartialEq for WeakApplication {
    fn eq(&self, other: &WeakApplication) -> bool {
        self.0.ptr_eq(&other.0)
    }
}

impl Eq for WeakApplication {}

impl WeakApplication {
    /// The application, unless it no longer exists.
    pub fn upgrade(&self) -> Option<Application> {
        self.0.upgrade().map(|inner| Application { inner })
    }
}
