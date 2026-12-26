//! The signal graph without values: section 4 of the architecture document.
//!
//! [`Graph`] orders the work and never runs application code. Its methods hand
//! back the callbacks they let go of, to be dropped once it is released.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};
use std::num::NonZeroU64;
use std::rc::{Rc, Weak};

use crate::application::Inner;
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
    /// The handle of a binding. It goes stale when the binding is released or
    /// its node destroyed.
    BindingId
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
    Binding(BindingId),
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
}

struct Derived {
    deps: Vec<SignalId>,
    /// The versions of the dependencies at the last recomputation.
    seen: Option<Vec<u64>>,
    recompute: Recompute,
}

struct Binding {
    order: u64,
    node: NodeId,
    deps: Vec<SignalId>,
    /// `None` until it has run.
    seen: Option<Vec<u64>>,
    run: Run,
}

/// A stale signal or a pending binding makes all that depends on it stale or
/// pending too, until it is brought up to date itself.
pub(crate) struct Graph {
    signals: Arena<Signal>,
    bindings: Arena<Binding>,
    /// Derived signals that may be out of date, in dependency order.
    stale: BTreeMap<u64, SignalId>,
    /// Bindings that may have to run, in the order of their creation.
    pending: BTreeMap<u64, BindingId>,
    created: u64,
}

impl Graph {
    pub fn new() -> Self {
        Graph {
            signals: Arena::new(),
            bindings: Arena::new(),
            stale: BTreeMap::new(),
            pending: BTreeMap::new(),
            created: 0,
        }
    }

    /// Whether a turn has something to settle.
    pub fn is_pending(&self) -> bool {
        !self.stale.is_empty() || !self.pending.is_empty()
    }

    /// Whether a binding still waits for its first run.
    pub fn has_new_bindings(&self) -> bool {
        self.pending
            .values()
            .any(|id| self.bindings.get(id.0).is_some_and(|b| b.seen.is_none()))
    }

    fn live(&self, id: SignalId) -> Result<&Signal, UsageError> {
        self.signals
            .get(id.0)
            .filter(|signal| !signal.released)
            .ok_or(UsageError::StaleSignal(id))
    }

    fn check_deps(&self, deps: &[SignalId]) -> Result<(), UsageError> {
        deps.iter().try_for_each(|&dep| self.live(dep).map(drop))
    }

    fn is_stale(&self, id: SignalId) -> bool {
        self.signals
            .get(id.0)
            .is_some_and(|signal| self.stale.contains_key(&signal.order))
    }

    /// The versions of the dependencies, and whether all are up to date.
    fn inputs(&self, deps: &[SignalId]) -> (Vec<u64>, bool) {
        let versions = deps
            .iter()
            .map(|dep| self.signals.get(dep.0).map_or(0, |signal| signal.version));
        (versions.collect(), !deps.iter().any(|&d| self.is_stale(d)))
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
        };
        let id = self.signals.insert(signal).map(SignalId);
        let id = id.ok_or(UsageError::TooManySignals)?;
        if let Some(deps) = deps {
            self.connect(&deps, order, Dependent::Signal(id));
            if !self.inputs(&deps).1 {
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

    fn add_binding(
        &mut self,
        node: NodeId,
        deps: &[SignalId],
        run: &Run,
    ) -> Result<BindingId, UsageError> {
        self.check_deps(deps)?;
        self.created += 1;
        let order = self.created;
        let binding = Binding {
            order,
            node,
            deps: deps.to_vec(),
            seen: None,
            run: Rc::clone(run),
        };
        let id = self.bindings.insert(binding).map(BindingId);
        let id = id.ok_or(UsageError::TooManyBindings)?;
        self.connect(deps, order, Dependent::Binding(id));
        self.pending.insert(order, id);
        Ok(id)
    }

    /// The value of a signal has changed.
    fn changed(&mut self, id: SignalId) {
        let Some(signal) = self.signals.get_mut(id.0) else {
            return;
        };
        signal.version += 1;
        let mut waiting: Vec<Dependent> = signal.dependents.values().copied().collect();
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
                Dependent::Binding(id) => {
                    if let Some(binding) = self.bindings.get(id.0) {
                        self.pending.insert(binding.order, id);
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

    /// Returns the node the binding belonged to.
    fn remove_binding(&mut self, id: BindingId, garbage: &mut Garbage) -> Option<NodeId> {
        let binding = self.bindings.remove(id.0)?;
        self.pending.remove(&binding.order);
        self.disconnect(&binding.deps, binding.order);
        self.free_unused(binding.deps, garbage);
        garbage.runs.push(binding.run);
        Some(binding.node)
    }

    /// For the bindings of destroyed nodes.
    pub fn remove_bindings(&mut self, ids: impl IntoIterator<Item = BindingId>) -> Garbage {
        let mut garbage = Garbage::default();
        for id in ids {
            self.remove_binding(id, &mut garbage);
        }
        garbage
    }
}

impl Application {
    /// Creates a source: a signal whose value the host language changes, and
    /// reports with [`source_changed`](Self::source_changed).
    pub fn create_source(&self) -> Result<SignalId, UsageError> {
        self.inner.signals.borrow_mut().add_signal(None)
    }

    /// Creates a derived signal. `recompute` computes its value from those of
    /// `deps` and returns whether it changed. It runs once right away, and
    /// after that when a dependency has changed: in the next settle step, or
    /// earlier in [`refresh`](Self::refresh).
    ///
    /// It may do whatever a handler may. To use the application it takes the
    /// one it is given; a captured clone would keep the application alive.
    pub fn create_derived(
        &self,
        deps: &[SignalId],
        recompute: impl FnMut(&Application) -> bool + 'static,
    ) -> Result<SignalId, UsageError> {
        // Lives until the graph has been released, also if it is refused.
        let recompute: Recompute = Rc::new(RefCell::new(recompute));
        self.inner.signals.borrow().check_deps(deps)?;
        for &dep in deps {
            self.bring_up_to_date(dep);
        }
        let id = {
            let mut graph = self.inner.signals.borrow_mut();
            graph.check_deps(deps)?;
            graph.add_signal(Some(Derived {
                deps: deps.to_vec(),
                seen: None,
                recompute: Rc::clone(&recompute),
            }))?
        };
        self.recompute(id);
        self.request_settling();
        Ok(id)
    }

    /// Binds a node to signals: `run` runs in the next settle step, and then
    /// in each settle step after one of `deps` has changed. It may do whatever
    /// a handler may. The binding lasts until the node is destroyed or
    /// [`release_binding`](Self::release_binding) is called.
    pub fn bind(
        &self,
        node: NodeId,
        deps: &[SignalId],
        run: impl FnMut(&Application) + 'static,
    ) -> Result<BindingId, UsageError> {
        // Lives until both borrows have ended, also if it is refused.
        let run: Run = Rc::new(RefCell::new(run));
        let id = {
            let mut tree = self.inner.tree.borrow_mut();
            tree.node(node)?;
            let id = self
                .inner
                .signals
                .borrow_mut()
                .add_binding(node, deps, &run)?;
            tree.add_binding(node, id);
            id
        };
        self.request_settling();
        Ok(id)
    }

    /// Reports that the value of a source has changed. The host stores the new
    /// value first, and reports nothing if it equals the old one.
    pub fn source_changed(&self, source: SignalId) -> Result<(), UsageError> {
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
    /// derived signal or a binding depends on it; then its callback is dropped.
    pub fn release_signal(&self, signal: SignalId) -> Result<(), UsageError> {
        let _garbage = self.inner.signals.borrow_mut().release_signal(signal)?;
        Ok(())
    }

    /// Removes a binding and drops its callback, after it has returned if it
    /// is running.
    pub fn release_binding(&self, binding: BindingId) -> Result<(), UsageError> {
        let mut garbage = Garbage::default();
        let node = self
            .inner
            .signals
            .borrow_mut()
            .remove_binding(binding, &mut garbage)
            .ok_or(UsageError::StaleBinding(binding))?;
        self.inner.tree.borrow_mut().remove_binding(node, binding);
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
            let Some((versions, is_current)) = deps.map(|d| graph.inputs(&d.deps)) else {
                return;
            };
            let Some(signal) = graph.signals.get_mut(id.0) else {
                return;
            };
            // A dependency that a callback has made stale again keeps it stale.
            if is_current {
                graph.stale.remove(&signal.order);
            }
            let Some(derived) = signal.derived.as_mut() else {
                return;
            };
            let has_new_input = derived.seen.as_ref() != Some(&versions);
            derived.seen = Some(versions);
            has_new_input
        };
        if has_new_input && callback(self) {
            self.inner.signals.borrow_mut().changed(id);
        }
    }

    /// Step 2 of a round: recomputes the derived signals that are stale now,
    /// and then runs the bindings that are pending now. What the callbacks
    /// change on the way waits for the next round.
    pub(crate) fn settle_signals(&self) {
        let (stale, pending): (Vec<SignalId>, Vec<BindingId>) = {
            let graph = self.inner.signals.borrow();
            let stale = graph.stale.values().copied().collect();
            (stale, graph.pending.values().copied().collect())
        };
        for id in stale {
            self.bring_up_to_date(id);
        }
        for id in pending {
            self.run_binding(id);
        }
    }

    fn run_binding(&self, id: BindingId) {
        let deps = {
            let graph = self.inner.signals.borrow();
            let binding = graph.bindings.get(id.0);
            let binding = binding.filter(|b| graph.pending.contains_key(&b.order));
            binding.map(|binding| binding.deps.clone())
        };
        let Some(deps) = deps else {
            return;
        };
        for &dep in &deps {
            self.bring_up_to_date(dep);
        }
        let run = {
            let mut graph = self.inner.signals.borrow_mut();
            let (versions, is_current) = graph.inputs(&deps);
            // It would see old and new state at once.
            if !is_current {
                return;
            }
            let graph = &mut *graph;
            let Some(binding) = graph.bindings.get_mut(id.0) else {
                return;
            };
            graph.pending.remove(&binding.order);
            let has_new_input = binding.seen.as_ref() != Some(&versions);
            binding.seen = Some(versions);
            has_new_input.then(|| Rc::clone(&binding.run))
        };
        // Always free: bindings run only here, and turns do not nest.
        if let Some(run) = run
            && let Ok(mut callback) = run.try_borrow_mut()
        {
            callback(self);
        }
    }
}

/// See [`Application::downgrade`].
#[derive(Clone)]
pub struct WeakApplication(Weak<Inner>);

impl WeakApplication {
    /// The application, unless it no longer exists.
    pub fn upgrade(&self) -> Option<Application> {
        self.0.upgrade().map(|inner| Application { inner })
    }
}
