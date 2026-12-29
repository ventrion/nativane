//! What an interface is built with.

use std::cell::RefCell;
use std::fmt;
use std::panic::Location;
use std::rc::{Rc, Weak};

use nativane_core::{Application, UsageError, WeakApplication, WidgetKind};

use crate::error::{Call, Error};
use crate::node::Node;
use crate::records::Records;
use crate::sender::Sender;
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

    /// Makes records: many items, each with a key, which a
    /// [`Table`](crate::Table) shows and which change one by one. `key` returns the
    /// key of a record, a text that no other one has.
    ///
    /// Two records with the same key are an error, and then there are none. Records are
    /// never freed, but their content is, see [`Records`].
    ///
    /// ```
    /// # struct File { path: String }
    /// # fn read_folder() -> Vec<File> { Vec::new() }
    /// # fn build(ui: nativane::Ui) {
    /// let files = ui.records(read_folder(), |file: &File| file.path.clone());
    /// ui.table()
    ///     .child(ui.table_column().text("Name").grow(1))
    ///     .records(files, |file| [file.path.clone()]);
    /// # }
    /// ```
    #[track_caller]
    pub fn records<T: 'static>(
        &self,
        records: impl IntoIterator<Item = T>,
        key: impl Fn(&T) -> String + 'static,
    ) -> Records<T> {
        let call = self.call("Ui", "records");
        Records::new(*self, call, records.into_iter().collect(), key)
    }

    /// Ends the application, for a "Quit" in a menu: closes all windows without
    /// asking their [`on_close_requested`](crate::Window::on_close_requested),
    /// and runs their [`on_closed`](crate::Window::on_closed). A window that one
    /// of these handlers opens is not shown. [`App::run`](crate::App::run) then
    /// returns.
    ///
    /// It takes effect after the handler that is running, and after the handlers for
    /// what the user has done before. It does not wait for values that were
    /// [sent](Sender::send): those that have not arrived do not arrive any more. To end after them, send a value whose handler calls this,
    /// which is also the way for another thread. Once the application has ended it
    /// does nothing.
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

    /// Puts a text on the clipboard, in place of what is there, for a button such as
    /// "Copy link". Text fields copy by themselves.
    ///
    /// It takes effect after the handler that is running, or when the application starts.
    /// If the platform refuses the text, that is an error of the turn, which is printed. A
    /// browser takes one only from a secure page, right after a click or a key.
    ///
    /// ```
    /// # fn build(ui: nativane::Ui) {
    /// ui.button()
    ///     .text("Copy link")
    ///     .on_click(move || ui.copy_text("https://nativane.dev"));
    /// # }
    /// ```
    #[track_caller]
    pub fn copy_text(&self, text: impl Into<String>) {
        let call = self.call("Ui", "copy_text");
        let result = self.upgrade().and_then(|app| app.copy_text(text));
        result.unwrap_or_else(|error| self.report(call.error(error)));
    }

    /// Reads the text on the clipboard and gives it to `handler`, with `\n` for each line
    /// break. Text fields paste by themselves.
    ///
    /// The handler runs once and later, never inside this call: many platforms answer
    /// later, and browsers and macOS may ask the user first. It gets an empty text if there
    /// is none, or if it is refused. If the application ends before the answer, it does not
    /// run.
    ///
    /// ```
    /// # fn build(ui: nativane::Ui) {
    /// let address = ui.state(String::new());
    /// ui.text_input().value(address).on_change(move |text| address.set(text));
    /// ui.button()
    ///     .text("Paste address")
    ///     .on_click(move || ui.paste_text(move |text| address.set(text)));
    /// # }
    /// ```
    #[track_caller]
    pub fn paste_text(&self, handler: impl FnOnce(String) + 'static) {
        let call = self.call("Ui", "paste_text");
        let result = self.upgrade().and_then(|app| app.paste_text(handler));
        result.unwrap_or_else(|error| self.report(call.error(error)));
    }

    /// Makes a way for other threads into the interface: what is
    /// [sent](Sender::send) through it, `handler` gets on the UI thread. So a
    /// thread that downloads or computes something reports its result, and its
    /// progress.
    ///
    /// The handler uses states and nodes as any other. It never leaves the UI
    /// thread, so it need not be `Send`; only the values are sent. Wrong calls
    /// that it makes are reported like all others.
    ///
    /// The handler is released when the last clone of the sender has been
    /// dropped, on whatever thread, and the values sent before have arrived, or
    /// when the application ends. A handler that holds a sender of itself keeps
    /// itself until the application ends.
    ///
    /// ```
    /// # fn download() -> String { String::new() }
    /// # fn build(ui: nativane::Ui) {
    /// let result = ui.state(String::from("Loading ..."));
    /// ui.label().text(result);
    /// let sender = ui.sender(move |text| result.set(text));
    /// std::thread::spawn(move || {
    ///     // Fails only if the application has ended.
    ///     let _ = sender.send(download());
    /// });
    /// # }
    /// ```
    ///
    /// A browser has no threads. There, a future does the work, such as one
    /// given to `wasm_bindgen_futures::spawn_local`, and sends in the same way.
    #[track_caller]
    pub fn sender<T: Send + 'static>(&self, handler: impl FnMut(T) + 'static) -> Sender<T> {
        let call = self.call("Ui", "sender");
        let result = self.upgrade().and_then(|app| Sender::open(&app, handler));
        result.unwrap_or_else(|error| {
            self.report(call.error(error));
            Sender::refused()
        })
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
