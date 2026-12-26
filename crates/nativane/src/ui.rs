//! What an interface is built with.

use std::cell::RefCell;
use std::fmt;
use std::panic::Location;
use std::rc::Rc;

use nativane_core::{Application, UsageError, WeakApplication, WidgetKind};

use crate::error::{Call, Error};
use crate::node::Node;
use crate::signal::State;

pub(crate) type ErrorHandler = Box<dyn FnMut(&Error)>;

/// Makes the nodes and the states of an application.
///
/// The function given to [`App::run`](crate::App::run) gets it. A handler that
/// makes nodes later takes a clone with it. It does not keep the application
/// alive.
///
/// ```
/// # use nativane::Ui;
/// # fn build(ui: &Ui) {
/// let list = ui.column();
/// let (ui_later, items) = (ui.clone(), list.clone());
/// let add = ui.button().text("Add").on_click(move || {
///     items.child(ui_later.label().text("New"));
/// });
/// ui.window().child(ui.column().child(add).child(list));
/// # }
/// ```
#[derive(Clone)]
pub struct Ui(Rc<Shared>);

struct Shared {
    app: WeakApplication,
    /// The errors so far, while the interface is being built.
    collected: RefCell<Option<Vec<Error>>>,
    /// Gets the later ones. The application made it before there was a `Ui`,
    /// but it can reach one later through a slot that it shares, as a `State`
    /// holds a `Ui`; that is a cycle, see [`App::on_error`](crate::App::on_error).
    /// Not borrowed while it runs.
    on_error: RefCell<Option<ErrorHandler>>,
}

impl fmt::Debug for Ui {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Ui").finish_non_exhaustive()
    }
}

impl PartialEq for Ui {
    /// Whether both belong to the same application.
    fn eq(&self, other: &Ui) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Ui {}

impl Ui {
    pub(crate) fn new(app: &Application, on_error: Option<ErrorHandler>) -> Ui {
        Ui(Rc::new(Shared {
            app: app.downgrade(),
            collected: RefCell::new(Some(Vec::new())),
            on_error: RefCell::new(on_error),
        }))
    }

    /// Makes a value that changes over time. A property that is given the
    /// state, or a signal derived from it, follows it.
    ///
    /// ```
    /// # fn build(ui: &nativane::Ui) {
    /// let count = ui.state(0);
    /// ui.label().text(count.map(|n| format!("Count: {n}")));
    /// # }
    /// ```
    #[track_caller]
    pub fn state<T: PartialEq + 'static>(&self, value: T) -> State<T> {
        let call = self.call("Ui", "state");
        let result = self.upgrade().and_then(|app| app.create_source());
        let id = result.map_err(|error| self.report(call.error(error))).ok();
        State::from_source(self.clone(), id, value)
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
        Node::new(self.clone(), kind, id)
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
        let handler = self.0.on_error.take();
        let Some(mut handler) = handler else {
            print(&error);
            return;
        };
        handler(&error);
        *self.0.on_error.borrow_mut() = Some(handler);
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
