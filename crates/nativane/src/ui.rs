//! What an interface is built with.

use std::cell::RefCell;
use std::fmt;
use std::panic::Location;
use std::rc::{Rc, Weak};

use nativane_core::{Application, UsageError, WeakApplication, WidgetKind};

use crate::error::{Call, Error};
use crate::node::Node;
use crate::signal::State;

pub(crate) type ErrorHandler = Box<dyn FnMut(&Error)>;

/// Makes the nodes and the states of an application.
///
/// The function given to [`App::run`](crate::App::run) gets it. It is `Copy`,
/// like the nodes and the states that it makes, so a handler that makes nodes
/// later just uses it. It does not keep the application alive.
///
/// ```
/// # use nativane::Ui;
/// # fn build(ui: Ui) {
/// let list = ui.column();
/// let add = ui.button().text("Add").on_click(move || {
///     list.child(ui.label().text("New"));
/// });
/// ui.window().child(ui.column().child(add).child(list));
/// # }
/// ```
#[derive(Clone, Copy)]
pub struct Ui(&'static Shared);

/// Never freed (ADR 0010), so it owns nothing that the end of the application
/// should free.
struct Shared {
    app: WeakApplication,
    /// The errors so far, while the interface is being built.
    collected: RefCell<Option<Vec<Error>>>,
    /// Gets the later ones. The core owns it, see [`keep`].
    on_error: Weak<ErrorSlot>,
}

/// Not borrowed while the handler runs.
type ErrorSlot = RefCell<Option<ErrorHandler>>;

/// Has the core own `slot`, so that the end of the application drops it: a
/// derived signal without dependencies is computed once, and lives as long as
/// the application unless it is released.
fn keep(app: &Application, slot: Rc<ErrorSlot>) {
    let recompute = move |_: &Application| {
        let _ = &slot;
        false
    };
    // Cannot fail, it is the first signal. Otherwise errors would be printed.
    let _ = app.create_derived(&[], recompute);
}

impl fmt::Debug for Ui {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Ui").finish_non_exhaustive()
    }
}

impl PartialEq for Ui {
    /// Whether both belong to the same application.
    fn eq(&self, other: &Ui) -> bool {
        std::ptr::eq(self.0, other.0)
    }
}

impl Eq for Ui {}

impl Ui {
    pub(crate) fn new(app: &Application, on_error: Option<ErrorHandler>) -> Ui {
        let slot = Rc::new(RefCell::new(on_error));
        let shared = Shared {
            app: app.downgrade(),
            collected: RefCell::new(Some(Vec::new())),
            on_error: Rc::downgrade(&slot),
        };
        keep(app, slot);
        Ui(Box::leak(Box::new(shared)))
    }

    /// Makes a value that changes over time. A property that is given the
    /// state, or a signal derived from it, follows it.
    ///
    /// A state is never freed, see [`State`].
    ///
    /// ```
    /// # fn build(ui: nativane::Ui) {
    /// let count = ui.state(0);
    /// ui.label().text(count.map(|n| format!("Count: {n}")));
    /// # }
    /// ```
    #[track_caller]
    pub fn state<T: PartialEq + 'static>(&self, value: T) -> State<T> {
        let call = self.call("Ui", "state");
        let result = self.upgrade().and_then(|app| app.create_source());
        let id = result.map_err(|error| self.report(call.error(error))).ok();
        State::from_source(*self, id, value)
    }

    /// Ends the application, for a "Quit" in a menu: closes all windows without
    /// asking their [`on_close_requested`](crate::Window::on_close_requested),
    /// and runs their [`on_closed`](crate::Window::on_closed). A window that one
    /// of these handlers opens is not shown. [`App::run`](crate::App::run) then
    /// returns.
    ///
    /// Like every change it takes effect in the current turn or the next one, so
    /// the handler that calls it runs to its end. Once the application has ended
    /// it does nothing.
    ///
    /// ```
    /// # fn build(ui: nativane::Ui) {
    /// ui.button().text("Quit").on_click(move || ui.quit());
    /// # }
    /// ```
    pub fn quit(&self) {
        if let Some(app) = self.application() {
            app.quit();
        }
    }

    /// The application in the core, for tools and tests that work below this
    /// API. `None` once it has ended.
    pub fn application(&self) -> Option<Application> {
        self.0.app.upgrade()
    }

    /// Makes a node, for the methods that are named after the kinds.
    #[track_caller]
    pub(crate) fn create(&self, kind: WidgetKind, method: &'static str) -> Node {
        let call = self.call("Ui", method);
        let result = self.upgrade().and_then(|app| app.create(kind));
        let id = result.map_err(|error| self.report(call.error(error))).ok();
        Node::new(*self, kind, id)
    }

    #[track_caller]
    pub(crate) fn call(&self, receiver: &'static str, method: &'static str) -> Call {
        let location = Location::caller();
        Call {
            receiver,
            method,
            location,
        }
    }

    pub(crate) fn upgrade(&self) -> Result<Application, UsageError> {
        self.application().ok_or(UsageError::ApplicationGone)
    }

    /// The one place where the errors of all calls arrive.
    pub(crate) fn report(&self, error: Error) {
        if let Some(collected) = self.0.collected.borrow_mut().as_mut() {
            collected.push(error);
            return;
        }
        // Gone with the application.
        let slot = self.0.on_error.upgrade();
        let handler = slot.as_ref().and_then(|slot| slot.take());
        let (Some(slot), Some(mut handler)) = (slot, handler) else {
            print(&error);
            return;
        };
        handler(&error);
        *slot.borrow_mut() = Some(handler);
    }

    /// The interface is built. Returns the errors, and hands later ones to the
    /// error handler.
    pub(crate) fn finish(&self) -> Vec<Error> {
        self.0.collected.take().unwrap_or_default()
    }
}

/// Tells the developer, in the way of the platform.
pub(crate) fn print(error: &dyn fmt::Display) {
    #[cfg(all(target_arch = "wasm32", feature = "web"))]
    web_sys::console::error_1(&format!("nativane: {error}").into());
    #[cfg(not(all(target_arch = "wasm32", feature = "web")))]
    {
        use std::io::Write as _;
        // Not `eprintln!`, which panics if stderr is broken.
        let _ = writeln!(std::io::stderr(), "nativane: {error}");
    }
}
