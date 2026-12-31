//! What an interface is built with.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt;
use std::panic::Location;
use std::rc::{Rc, Weak};

use nativane_core::{Application, NodeId, SignalId, UsageError, WeakApplication, WidgetKind};

use crate::error::{Call, Error};
use crate::node::Node;
use crate::records::Records;
use crate::sender::Sender;
use crate::signal::State;
use crate::sorted::Columns;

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
    /// How many of the application's functions are running with which a signal,
    /// a row, texts, a key or an order is made, see [`computing`].
    computing: Cell<usize>,
    /// Those of them that compute a signal, the innermost last.
    functions: RefCell<Vec<Rc<Function>>>,
<<<<<<< HEAD
    /// The instances of extensions, by their nodes, which own them.
    instances: RefCell<HashMap<NodeId, Weak<dyn Any>>>,
=======
    /// The TableColumns that hear a click or sort.
    columns: Columns,
>>>>>>> extensions
    /// Tells the handler in the next turn of the errors that wait.
    tell_held: Sender<()>,
}

/// The columns of an application whose clicks are heard or sort. No method of [`Ui`],
/// whose names a widget kind cannot have.
pub(crate) fn column_clicks(ui: Ui) -> &'static Columns {
    &ui.0.columns
}

/// The handler for errors and what waits for it.
struct ErrorSlot {
    /// Not borrowed while the handler runs, and taken out, so that what is wrong
    /// in it does not call it again. `None` as well if there is no handler.
    handler: RefCell<Option<ErrorHandler>>,
    /// The errors that were made while something was computed.
    held: RefCell<VecDeque<Error>>,
    /// The lines whose signals have read what is no input of them. Each is told of once.
    told: RefCell<HashSet<&'static Location<'static>>>,
}

/// A function of the application that computes a signal, and what the signal follows.
pub(crate) struct Function {
    call: Call,
    inputs: Vec<SignalId>,
    /// Whether it has read something else.
    is_told: Cell<bool>,
}

impl Function {
    pub fn new(call: Call, inputs: Vec<SignalId>) -> Rc<Function> {
        let is_told = Cell::new(false);
        Rc::new(Function {
            call,
            inputs,
            is_told,
        })
    }
}

impl ErrorSlot {
    /// Whether there is a handler and it is not running.
    fn is_free(&self) -> bool {
        self.handler.borrow().is_some()
    }

    fn tell(&self, error: &Error) {
        let handler = self.handler.take();
        let Some(mut handler) = handler else {
            print(error);
            return;
        };
        handler(error);
        *self.handler.borrow_mut() = Some(handler);
    }

    /// Those that wait come first, so that errors keep their order.
    fn tell_held(&self) {
        while self.is_free() {
            // Not borrowed while the handler runs.
            let next = self.held.borrow_mut().pop_front();
            let Some(error) = next else {
                return;
            };
            self.tell(&error);
        }
    }
}

impl Drop for ErrorSlot {
    /// The application ends, and the turn for these has not come.
    fn drop(&mut self) {
        for error in self.held.get_mut() {
            print(error);
        }
    }
}

/// Takes the innermost function away again, also when a panic unwinds.
struct Following<'a>(&'a RefCell<Vec<Rc<Function>>>);

impl Drop for Following<'_> {
    fn drop(&mut self) {
        self.0.borrow_mut().pop();
    }
}

/// Counts down again, also when a panic unwinds.
struct Computing<'a>(&'a Cell<usize>);

impl Drop for Computing<'_> {
    fn drop(&mut self) {
        self.0.set(self.0.get() - 1);
    }
}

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
        let slot = Rc::new(ErrorSlot {
            handler: RefCell::new(on_error),
            held: RefCell::default(),
            told: RefCell::default(),
        });
        let weak = Rc::downgrade(&slot);
        keep(app, slot);
        let held_for = Weak::clone(&weak);
        let tell_held = Sender::open(app, move |()| {
            if let Some(slot) = held_for.upgrade() {
                slot.tell_held();
            }
        });
        let shared = Shared {
            app: app.downgrade(),
            collected: RefCell::new(Some(Vec::new())),
            on_error: weak,
            computing: Cell::new(0),
            functions: RefCell::default(),
<<<<<<< HEAD
            instances: RefCell::default(),
=======
            columns: Columns::default(),
>>>>>>> extensions
            // Cannot fail in an application that has just been made. Otherwise the
            // errors that wait would be told of before the next one, or printed.
            tell_held: tell_held.unwrap_or_else(|_| Sender::refused()),
        };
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
    /// API, and to ask what the platform can do: its
    /// [`backend_info`](Application::backend_info) lists the capabilities,
    /// such as menus and dialogs for files, which a browser lacks.
    /// `None` once the application has ended.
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
        // Gone with the application. What the handler itself does wrong is printed.
        let slot = self.0.on_error.upgrade().filter(|slot| slot.is_free());
        let Some(slot) = slot else {
            print(&error);
            return;
        };
        // While something is computed, the handler could not set a state, and what it
        // made for a row would go with that.
        if self.0.computing.get() > 0 {
            let is_first = slot.held.borrow().is_empty();
            slot.held.borrow_mut().push_back(error);
            if is_first {
                // Fails once the application has ended, and the slot prints then.
                let _ = self.0.tell_held.send(());
            }
            return;
        }
        slot.tell_held();
        slot.tell(&error);
    }

    /// The interface is built. Returns the errors, and hands later ones to the
    /// error handler.
    pub(crate) fn finish(&self) -> Vec<Error> {
        self.0.collected.take().unwrap_or_default()
    }
}

/// The instances of extensions, by their nodes. Not a method either, see below.
pub(crate) fn instances(ui: Ui) -> &'static RefCell<HashMap<NodeId, Weak<dyn Any>>> {
    &ui.0.instances
}

/// Runs one of the application's functions with which a signal, a row, texts, a
/// key or an order is made. Errors made meanwhile wait until it has returned.
///
/// Not a method of [`Ui`], whose names a kind of widget may not take.
pub(crate) fn computing<R>(ui: Ui, compute: impl FnOnce() -> R) -> R {
    let computing = &ui.0.computing;
    computing.set(computing.get() + 1);
    let _end = Computing(computing);
    compute()
}

/// The same for a function that computes a signal.
pub(crate) fn following<R>(ui: Ui, function: &Rc<Function>, compute: impl FnOnce() -> R) -> R {
    ui.0.functions.borrow_mut().push(Rc::clone(function));
    let _end = Following(&ui.0.functions);
    computing(ui, compute)
}

/// Called when the application reads a signal, or records with this one. Reports it if a
/// function that computes another one does it, which would not learn of a change.
pub(crate) fn reads(ui: Ui, id: SignalId, wrong: impl FnOnce() -> UsageError) {
    let function = match ui.0.functions.borrow().last() {
        Some(last) if !last.is_told.get() && !last.inputs.contains(&id) => Rc::clone(last),
        _ => return,
    };
    function.is_told.set(true);
    let call = function.call;
    let slot = ui.0.on_error.upgrade();
    if slot.is_some_and(|slot| slot.told.borrow_mut().insert(call.location)) {
        ui.report(call.error(wrong()));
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
