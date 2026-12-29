//! Signals with values. The core orders the updates and the values live here
//! (ADR 0005, section 4 of the architecture document).
//!
//! `PartialEq`, `Clone` and `Drop` of a value are application code, so no
//! value is borrowed while one of them runs: each sits behind an [`Rc`] that is
//! cloned out of its cell first.

use std::cell::RefCell;
use std::ops::Deref;
use std::rc::Rc;

use nativane_core::{Application, SignalId, UsageError};

use crate::error::Call;
use crate::ui::{Ui, computing};

/// A value and everything that may change it. `None` only until a derived
/// signal has computed its first value.
type Cell<T> = Rc<RefCell<Option<Rc<T>>>>;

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

/// A value that changes over time, to be read and bound to properties: a
/// [`State`], or what [`map`](Self::map) and [`combine`](Self::combine) derive
/// from one.
///
/// This is a handle; clones refer to the same signal. A derived signal lives as
/// long as a handle, another signal or a property needs it, so there is nothing
/// to release. A handle does not keep the application alive.
///
/// Unlike a state, a derived signal is not `Copy`, because it is released when
/// nothing needs it any more. Properties take it by reference, and one `move`
/// closure can take the signal itself; each further one needs a clone.
///
/// ```
/// # fn save() {}
/// # fn build(ui: nativane::Ui) {
/// let name = ui.state(String::new());
/// let is_valid = name.map(|name| !name.is_empty());
/// ui.button().text("Save").enabled(&is_valid).on_click(save);
/// ui.text_input()
///     .value(name)
///     .on_change(move |text| name.set(text))
///     .on_submit(move || if is_valid.get() { save() });
/// # }
/// ```
///
/// A closure given to [`map`](Self::map) or [`combine`](Self::combine) computes
/// a value from the values it is given, and changes nothing.
///
/// A wrong call is reported like that of a node, see [`Error`](crate::Error). A
/// signal that could not be made has the value computed from what it was to
/// depend on, and never changes. Whatever is done with it is no further error.
///
/// Below the binding, no closure and no value of a state should hold the
/// [`Application`], which would then never be dropped.
pub struct Signal<T>(Rc<Handle<T>>);

struct Handle<T> {
    ui: Ui,
    /// `None` if it could not be made. That was reported, so whatever is done
    /// with it is not.
    id: Option<SignalId>,
    value: Cell<T>,
}

impl<T> Drop for Handle<T> {
    fn drop(&mut self) {
        if let (Some(app), Some(id)) = (self.ui.application(), self.id) {
            // Cannot fail, only this releases the signal.
            let _ = app.release_signal(id);
        }
    }
}

impl<T> Clone for Signal<T> {
    fn clone(&self) -> Self {
        Signal(Rc::clone(&self.0))
    }
}

impl<T> Signal<T> {
    pub(crate) fn ui(&self) -> Ui {
        self.0.ui
    }

    /// The signal in the core, for tools and tests that work below this API.
    /// `None` if it could not be made, which is an error of its own. The
    /// exception is a [`combine`](Self::combine) of signals of two
    /// applications: it is refused, but has an id, of a signal that depends on
    /// nothing.
    pub fn signal_id(&self) -> Option<SignalId> {
        self.0.id
    }

    /// The value that was computed last, for a callback of the core, which
    /// has brought the signal up to date.
    pub(crate) fn last(&self) -> Option<Rc<T>> {
        current(&self.0.value)
    }
}

impl<T: 'static> Signal<T> {
    /// The signal of a record in the function that builds its row. `record` changes with
    /// it, and `read` returns it, or nothing if it is gone; then the last one stays.
    ///
    /// Records are not compared, so whatever follows it is computed for each change.
    pub(crate) fn of_record(
        ui: Ui,
        record: SignalId,
        first: T,
        read: impl Fn() -> Option<T> + 'static,
    ) -> Signal<T> {
        let value: Cell<T> = Rc::new(RefCell::new(Some(Rc::new(first))));
        let output = Rc::clone(&value);
        let recompute = move |_: &Application| match read() {
            Some(next) => {
                drop(output.replace(Some(Rc::new(next))));
                true
            }
            None => false,
        };
        // Cannot fail, the core has just made the source.
        let made = ui
            .upgrade()
            .and_then(|app| app.create_derived(&[record], recompute));
        let id = made.ok();
        Signal(Rc::new(Handle { ui, id, value }))
    }

    /// The current value: also right after a state it depends on was set.
    /// Once the application is gone, the last value that was computed.
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        T::clone(&self.shared())
    }

    fn shared(&self) -> Rc<T> {
        if let (Some(app), Some(id)) = (self.0.ui.application(), self.0.id) {
            // Cannot fail, this handle keeps the signal.
            let _ = app.refresh(id);
        }
        #[allow(clippy::expect_used)]
        // A state is made with a value, and `derive` computes one before it
        // returns a signal.
        current(&self.0.value).expect("a signal with a handle has a value")
    }

    /// A signal whose value is `f` of this one's.
    #[must_use = "a signal that nothing follows has no effect"]
    #[track_caller]
    pub fn map<U: PartialEq + 'static>(&self, mut f: impl FnMut(&T) -> U + 'static) -> Signal<U> {
        let call = self.0.ui.call("Signal", "map");
        let input = Rc::clone(&self.0.value);
        derive(&self.0.ui, call, &[self.0.id], move || {
            current(&input).map(|a| f(&a))
        })
    }

    /// A signal whose value is `f` of this one's and another's.
    ///
    /// Both have to belong to the same application. Anything else is an error,
    /// and gives a signal that never changes.
    #[must_use = "a signal that nothing follows has no effect"]
    #[track_caller]
    pub fn combine<B: PartialEq + 'static, U: PartialEq + 'static>(
        &self,
        other: &Signal<B>,
        mut f: impl FnMut(&T, &B) -> U + 'static,
    ) -> Signal<U> {
        let call = self.0.ui.call("Signal", "combine");
        let (a, b) = (Rc::clone(&self.0.value), Rc::clone(&other.0.value));
        let compute = move || current(&a).zip(current(&b)).map(|(a, b)| f(&a, &b));
        if self.0.ui == other.0.ui {
            return derive(&self.0.ui, call, &[self.0.id, other.0.id], compute);
        }
        if self.0.id.is_some() && other.0.id.is_some() {
            self.0.ui.report(call.error(UsageError::OtherApplication));
        }
        // It is computed from the present values and then depends on nothing.
        // `None` says that this was reported.
        drop((self.shared(), other.shared()));
        derive(&self.0.ui, call, &[None], compute)
    }
}

/// Makes a signal that is computed from `deps`, of which those that could not
/// be made never change.
pub(crate) fn derive<U: PartialEq + 'static>(
    ui: &Ui,
    call: Call,
    deps: &[Option<SignalId>],
    compute: impl FnMut() -> Option<U> + 'static,
) -> Signal<U> {
    let value: Cell<U> = Rc::default();
    // Shared, to have it still if the core refuses the signal. Never borrowed
    // twice, because the core does not run a recomputation inside itself.
    let compute = Rc::new(RefCell::new(compute));
    let ui = *ui;
    let recompute = {
        let (compute, output) = (Rc::clone(&compute), Rc::clone(&value));
        move |_: &Application| {
            let next = computing(ui, || (compute.borrow_mut())());
            next.is_some_and(|next| store(&output, next))
        }
    };
    let live: Vec<_> = deps.iter().copied().flatten().collect();
    let result = ui
        .upgrade()
        .and_then(|app| app.create_derived(&live, recompute));
    let id = match result {
        Ok(id) => Some(id),
        Err(error) => {
            if live.len() == deps.len() {
                ui.report(call.error(error));
            }
            // The core refuses it before it runs the callback.
            let only = computing(ui, || (compute.borrow_mut())());
            only.map(|only| store(&value, only));
            None
        }
    };
    Signal(Rc::new(Handle { ui, id, value }))
}

/// A signal whose value the application sets. It reads like any [`Signal`].
/// [`Ui::state`] makes it.
///
/// It is `Copy`, so any number of handlers can use it:
///
/// ```
/// # fn build(ui: nativane::Ui) {
/// let count = ui.state(0);
/// ui.label().text(count.map(|n| format!("Count: {n}")));
/// ui.button().text("Reset").on_click(move || count.set(0));
/// ui.button().text("More").on_click(move || count.update(|n| *n += 1));
/// # }
/// ```
///
/// # A state is never freed
///
/// Every state costs a little memory until the program ends, also one that was
/// made for a row that is long gone. So do not make a state for each row again
/// and again, but keep the data of all rows in one state. The documentation of
/// [the crate](crate#changing-the-interface-later) shows how.
///
/// A value is dropped when another one is set, but the last one is not, even
/// when the application ends. If its `Drop` matters, set another value in
/// [`on_closed`](crate::Window::on_closed).
pub struct State<T: 'static>(&'static Signal<T>);

impl<T> Clone for State<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for State<T> {}

impl<T> Deref for State<T> {
    type Target = Signal<T>;

    fn deref(&self) -> &Signal<T> {
        self.0
    }
}

impl<T: PartialEq + 'static> State<T> {
    /// Without a source, the state holds its value and never changes.
    pub(crate) fn from_source(ui: Ui, id: Option<SignalId>, value: T) -> State<T> {
        let value = Rc::new(RefCell::new(Some(Rc::new(value))));
        // Leaked on purpose (ADR 0010).
        State(Box::leak(Box::new(Signal(Rc::new(Handle {
            ui,
            id,
            value,
        })))))
    }

    /// Changes the value. An equal value does nothing. Properties follow in the
    /// next turn, which this requests.
    ///
    /// An error, which changes nothing, once the application is gone, and
    /// inside the closure of a [`map`](Signal::map) or
    /// [`combine`](Signal::combine), which computes and sets nothing.
    #[track_caller]
    pub fn set(&self, value: T) {
        self.replace("set", value);
    }

    /// Sets the value that `change` makes of a copy of the present one. A
    /// value that `change` itself sets on this state is overwritten.
    #[track_caller]
    pub fn update(&self, change: impl FnOnce(&mut T))
    where
        T: Clone,
    {
        let mut value = self.get();
        change(&mut value);
        self.replace("update", value);
    }

    #[track_caller]
    fn replace(&self, method: &'static str, value: T) {
        let Handle {
            ui,
            id,
            value: cell,
        } = &*self.0.0;
        let call = ui.call("State", method);
        let Some(id) = *id else {
            return;
        };
        let app = match ui.upgrade() {
            Ok(app) => app,
            Err(error) => return ui.report(call.error(error)),
        };
        if current(cell).is_some_and(|old| *old == value) {
            return;
        }
        // Nothing runs inside this call, so the value may be stored after it.
        if let Err(error) = app.source_changed(id) {
            return ui.report(call.error(error));
        }
        let previous = cell.replace(Some(Rc::new(value)));
        drop(previous);
    }
}
