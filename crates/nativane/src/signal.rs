//! Signals with values. The core orders the updates and the values live here
//! (ADR 0005, section 4 of the architecture document).
//!
//! `PartialEq`, `Clone` and `Drop` of a value are application code, so no
//! value is borrowed while one of them runs: each sits behind an [`Rc`] that is
//! cloned out of its cell first.

use std::cell::RefCell;
use std::ops::Deref;
use std::rc::Rc;

use nativane_core::{Application, EffectId, NodeId, SignalId, UsageError, WeakApplication};

/// A value and everything that may change it. `None` only until a derived
/// signal has computed its first value.
type Cell<T> = Rc<RefCell<Option<Rc<T>>>>;

/// A handle that is always stale: no signal gets the last generation of the last
/// slot.
const NO_SIGNAL: SignalId = match SignalId::from_u64(u64::MAX) {
    Some(id) => id,
    // Evaluated by the compiler, so it cannot happen at run time.
    None => unreachable!(),
};

/// The value, to be used after the cell has been released.
fn current<T>(cell: &Cell<T>) -> Option<Rc<T>> {
    cell.borrow().clone()
}

/// Stores a value unless it equals the present one, and returns whether it
/// did. What is left over is dropped here, with nothing borrowed.
fn store<T: PartialEq>(cell: &Cell<T>, value: T) -> bool {
    if current(cell).is_some_and(|old| *old == value) {
        return false;
    }
    drop(cell.replace(Some(Rc::new(value))));
    true
}

pub(crate) fn upgrade(app: &WeakApplication) -> Result<Application, UsageError> {
    app.upgrade().ok_or(UsageError::ApplicationGone)
}

/// A value that changes over time, to be read and bound to properties.
///
/// This is a handle; clones refer to the same signal. The signal lives as long
/// as a handle, a derived signal or an effect needs it, so there is nothing to
/// release. A handle does not keep the application alive.
///
/// A closure given to [`map`](Self::map) or [`combine`](Self::combine) computes
/// a value from the values it is given, and changes nothing. A property takes
/// what they return as it is; `?` is only needed to go on with the signal.
///
/// Below the binding, no closure should capture the [`Application`], which would
/// then never be dropped.
pub struct Signal<T>(Rc<Handle<T>>);

struct Handle<T> {
    app: WeakApplication,
    id: SignalId,
    value: Cell<T>,
}

impl<T> Drop for Handle<T> {
    fn drop(&mut self) {
        if let Some(app) = self.app.upgrade() {
            // Cannot fail, only this releases the signal.
            let _ = app.release_signal(self.id);
        }
    }
}

impl<T> Clone for Signal<T> {
    fn clone(&self) -> Self {
        Signal(Rc::clone(&self.0))
    }
}

impl<T> Signal<T> {
    pub(crate) fn app(&self) -> &WeakApplication {
        &self.0.app
    }

    pub(crate) fn id(&self) -> SignalId {
        self.0.id
    }

    /// The value that was computed last, for a callback of the core, which
    /// has brought the signal up to date.
    pub(crate) fn last(&self) -> Option<Rc<T>> {
        current(&self.0.value)
    }
}

impl<T: PartialEq + 'static> Signal<T> {
    /// The current value: also right after a source it depends on was set.
    /// Once the application is gone, the last value that was computed.
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        T::clone(&self.shared())
    }

    fn shared(&self) -> Rc<T> {
        if let Some(app) = self.0.app.upgrade() {
            // Cannot fail, this handle keeps the signal.
            let _ = app.refresh(self.0.id);
        }
        #[allow(clippy::expect_used)]
        // A source is created with a value, and the core runs the callback of
        // a derived signal before `create_derived` returns its handle.
        current(&self.0.value).expect("a signal with a handle has a value")
    }

    /// A signal whose value is `f` of this one's.
    pub fn map<U: PartialEq + 'static>(
        &self,
        mut f: impl FnMut(&T) -> U + 'static,
    ) -> Result<Signal<U>, UsageError> {
        let input = Rc::clone(&self.0.value);
        derive(&self.0.app, &[self.0.id], move || {
            current(&input).map(|a| f(&a))
        })
    }

    /// A signal whose value is `f` of this one's and another's. Fails if the
    /// other belongs to another application.
    pub fn combine<B: PartialEq + 'static, U: PartialEq + 'static>(
        &self,
        other: &Signal<B>,
        mut f: impl FnMut(&T, &B) -> U + 'static,
    ) -> Result<Signal<U>, UsageError> {
        if self.0.app != other.0.app {
            return Err(UsageError::OtherApplication);
        }
        let (a, b) = (Rc::clone(&self.0.value), Rc::clone(&other.0.value));
        derive(&self.0.app, &[self.0.id, other.0.id], move || {
            current(&a).zip(current(&b)).map(|(a, b)| f(&a, &b))
        })
    }

    /// Runs `apply` with the value in the next settle step, and after each
    /// change. The effect ends with the node, or by
    /// [`Application::release_effect`].
    ///
    /// This is for code that works with the core. An application gives the
    /// signal to the method of a property instead.
    ///
    /// A node of another application cannot be told apart, so the node has to
    /// be one of this signal's application.
    pub fn effect(
        &self,
        node: NodeId,
        mut apply: impl FnMut(&Application, &T) + 'static,
    ) -> Result<EffectId, UsageError> {
        let input = Rc::clone(&self.0.value);
        upgrade(&self.0.app)?.create_effect(node, &[self.0.id], move |app| {
            if let Some(value) = current(&input) {
                apply(app, &value);
            }
        })
    }
}

fn derive<U: PartialEq + 'static>(
    app: &WeakApplication,
    deps: &[SignalId],
    mut compute: impl FnMut() -> Option<U> + 'static,
) -> Result<Signal<U>, UsageError> {
    let value: Cell<U> = Rc::default();
    let output = Rc::clone(&value);
    let id = upgrade(app)?.create_derived(deps, move |_| {
        compute().is_some_and(|next| store(&output, next))
    })?;
    let app = app.clone();
    Ok(Signal(Rc::new(Handle { app, id, value })))
}

/// A signal whose value the application sets. It reads like any [`Signal`].
pub struct State<T>(Signal<T>);

impl<T> Clone for State<T> {
    fn clone(&self) -> Self {
        State(self.0.clone())
    }
}

impl<T> Deref for State<T> {
    type Target = Signal<T>;

    fn deref(&self) -> &Signal<T> {
        &self.0
    }
}

impl<T: PartialEq + 'static> State<T> {
    /// A new state with a value, for code that works with the core. An
    /// application calls [`Ui::state`](crate::Ui::state).
    pub fn new(app: &Application, value: T) -> Result<State<T>, UsageError> {
        let id = app.create_source()?;
        Ok(State::from_source(&app.downgrade(), Some(id), value))
    }

    /// Without a source, the state holds its value and cannot be changed.
    pub(crate) fn from_source(app: &WeakApplication, id: Option<SignalId>, value: T) -> State<T> {
        let id = id.unwrap_or(NO_SIGNAL);
        let (app, value) = (app.clone(), Rc::new(RefCell::new(Some(Rc::new(value)))));
        State(Signal(Rc::new(Handle { app, id, value })))
    }

    /// Changes the value. An equal value does nothing. Effects see the new
    /// one in the next settle step, which this requests.
    ///
    /// Fails, and changes nothing, once the application is gone, and inside
    /// the closure of a [`map`](Signal::map) or [`combine`](Signal::combine),
    /// which computes and sets nothing.
    pub fn set(&self, value: T) -> Result<(), UsageError> {
        let app = upgrade(&self.0.0.app)?;
        let cell = &self.0.0.value;
        if current(cell).is_some_and(|old| *old == value) {
            return Ok(());
        }
        // Nothing runs inside this call, so the value may be stored after it.
        app.source_changed(self.0.0.id)?;
        let previous = cell.replace(Some(Rc::new(value)));
        drop(previous);
        Ok(())
    }

    /// Sets the value that `change` makes of a copy of the present one. A
    /// value that `change` itself sets on this state is overwritten.
    pub fn update(&self, change: impl FnOnce(&mut T)) -> Result<(), UsageError>
    where
        T: Clone,
    {
        let mut value = self.get();
        change(&mut value);
        self.set(value)
    }
}
