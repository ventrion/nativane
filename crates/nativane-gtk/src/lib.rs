//! The GTK4 backend of Nativane: every node is a GTK control, placed by a layout
//! manager at the frames that the core computes.
//!
//! An application calls [`run`], which owns GTK's loop:
//!
//! ```no_run
//! use nativane_core::{PropertyId, WidgetKind};
//!
//! nativane_gtk::run("org.example.Hello", |app| {
//!     let window = app.create(WidgetKind::Window)?;
//!     let label = app.create(WidgetKind::Label)?;
//!     app.set(label, PropertyId::Text, "Hello")?;
//!     app.append(window, label)?;
//!     Ok(())
//! })?;
//! # Ok::<(), nativane_gtk::RunError>(())
//! ```
//!
//! [`application`] is for a program that iterates the default main context
//! itself, such as a test.
//!
//! # Behaviour
//!
//! | Kind | Control |
//! |---|---|
//! | Window | `gtk::Window` with one container for its content, below its menu bar |
//! | Dialog | a modal `gtk::Window`, transient for that of its owner |
//! | Message | such a window of our own, which looks like GTK's message dialog |
//! | OpenDialog, SaveDialog | a `gtk::FileDialog`: the dialog of the desktop through a portal, or else GTK's own |
//! | Column, Row, Grid | a container with Nativane's layout manager |
//! | ScrollView | a `gtk::ScrolledWindow` with such a container |
//! | Label | `gtk::Label` |
//! | Button | `gtk::Button` |
//! | TextInput | `gtk::Entry` |
//! | TextArea | a `gtk::TextView` in a `gtk::ScrolledWindow` |
//! | Checkbox | `gtk::CheckButton` |
//! | Toggle | a `gtk::Label` and a `gtk::Switch` in a box |
//! | Slider | `gtk::Scale` |
//! | ProgressBar | a `gtk::ProgressBar` in a box |
//! | Image | a widget of its own that draws a `gdk::Texture` |
//! | Tabs | a scrollable `gtk::Notebook`, cut off where its frame is too small for it |
//! | Tab | a page of that notebook, a container like that of a Column |
//! | RadioGroup | a vertical `gtk::Box` of `gtk::CheckButton`s in one group, one for each option |
//! | Select | a `gtk::DropDown` with a `gtk::StringList`, in a box |
//! | Table | a `gtk::ColumnView` in a `gtk::ScrolledWindow`, with cells that draw their text themselves |
//! | List | a `gtk::ScrolledWindow` with a widget of our own, which holds the rows that there are |
//! | TableColumn | a `gtk::ColumnViewColumn` |
//! | Separator | a `gtk::Separator` in a box, with the line in its middle |
//! | Menu, MenuItem | an entry of a `gtk::PopoverMenuBar`, of a menu in it, or of the `gtk::PopoverMenu` at a node, with a `gio::SimpleAction` |
//! | NativeHost | a container for the widget given to [`attach`]; empty it has the size zero |
//!
//! Tab moves the focus in the order of the tree, not by position as GTK
//! otherwise does. A window that the user closes stays open and reports the
//! request.
//!
//! A Dialog is in a `gtk::WindowGroup` with its Window, so that it blocks
//! only that one. Enter is taken on its way to the focus, before GTK toggles
//! a CheckButton or activates a default widget, and Escape after the controls
//! have had it. A window manager draws the title of a Dialog, as of a Window.
//! The second click of a double click that began in another window presses no
//! Button and no button of a Message.
//!
//! A `gtk::FileDialog` adds no extension to a name without one, and asks before a
//! file is replaced. Where a portal shows it, it is a window of another process, and the
//! backend keeps the pointer and the keys from the window behind it.
//!
//! A text that the application copies is given to other programs by this process, as
//! everything on the clipboards of X11 and Wayland is. After its end it is there only if a
//! clipboard manager has taken it, as those of the large desktops do. Who asks for a text
//! waits at most 30 seconds for a program that does not answer.
//!
//! Menus are as GTK has them: a line only between two entries, and one more
//! after a click on an entry with a box, which an item gets when the application
//! has first set `checked`. The items of roles have the texts and the keys of the
//! applications of GNOME, in English. "Undo" and "Redo" are enabled whenever a
//! `gtk::Entry` has the focus, because it does not say whether it has something
//! to take back. When a menu closes, what had the focus before gets it back,
//! which GTK would leave on the entry of the bar.
//!
//! GTK allocates whole logical pixels. The edges of a frame are rounded, not
//! its size, so neighbours neither overlap nor drift apart. A control that
//! GTK cannot make as small as its frame keeps its minimum size and
//! overflows, as CSS content does.
//!
//! GTK strings cannot hold the character U+0000; it is shown as U+FFFD. The
//! buffer of GTK for a `gtk::Entry` holds at most 65,535 bytes, so a TextInput
//! has one of its own. No width or height given to GTK is above 8,192 logical
//! pixels.
//!
//! The locale mirrors none of the controls: each widget is set to run from
//! left to right. A Label, Button, Checkbox or placeholder that begins with a
//! right-to-left letter gets a left-to-right mark (U+200E) in front, so that
//! its base direction is that of CSS.
//!
//! # In another application
//!
//! A GTK application with windows and a loop of its own calls [`start`], and gets a
//! widget for a Window from [`widget`]. A root that is no Window (`add_root`) has
//! controls but is not shown.

mod backend;
mod buffer;
mod click;
mod clipboard;
mod color_scheme;
mod container;
mod context_menu;
mod controls;
mod dialog;
mod drawing;
mod embedded;
mod files;
mod focus;
mod host;
#[cfg(feature = "host-input")]
mod host_input;
mod image;
mod list;
mod menu;
mod message;
mod ours;
mod progress;
mod radio;
mod select;
mod separator;
mod slider;
mod table;
mod tabs;
mod text_area;
mod toggle;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::ours::Ours;
use gtk4::prelude::*;
use gtk4::{gio, glib};
use nativane_core::{Application, BackendError, NodeId, TurnError, UsageError};

pub use backend::{Gtk, GtkBackend};
/// The GTK of this backend, for the widgets given to [`attach`].
pub use gtk4;

/// Why [`run`] ended with an error.
#[derive(Debug, thiserror::Error)]
pub enum RunError {
    /// The application id is not a valid one for a `gio::Application`.
    #[error("{0:?} is not a valid application id")]
    Id(String),
    /// The backend could not be built, for example for lack of a display, or
    /// because this is not the thread that GTK runs on.
    #[error(transparent)]
    Backend(#[from] BackendError),
    /// The closure that builds the user interface failed.
    #[error("cannot build the user interface: {0}")]
    Build(Box<dyn std::error::Error + Send + Sync>),
    /// A turn failed. The first such error is returned. All but a failure of
    /// `apply` leave the application running, and are also printed to stderr
    /// when they happen.
    #[error(transparent)]
    Turn(#[from] TurnError),
}

/// Makes an application with a GTK backend. Turns run when the default main
/// context is iterated on this thread, which must be GTK's main thread or
/// become it. [`run_application`] does that until the application is finished.
///
/// The controls of an application that is dropped, its windows among them, go
/// with the next iteration of the main loop, or at once if the last one was that
/// of [`run`] and has ended.
pub fn application() -> Result<(Application, Gtk), BackendError> {
    init()?;
    let mut handle = None;
    let app = Application::new(|sink| {
        let backend = GtkBackend::new(sink)?;
        handle = Some(backend.handle());
        Ok(backend)
    })?;
    // `Application::new` has called the closure if it succeeded.
    let handle = handle.ok_or_else(|| BackendError::new("no backend was built"))?;
    Ok((app, handle))
}

/// Puts a widget of the application into a NativeHost, in place of the one it
/// has, with which [`detach`] is done first. It may be called at any time after
/// the node was created, also before a turn has shown it, and in a handler.
///
/// The NativeHost has another content at once. The widgets get and lose their
/// parents with the next iteration of the main loop, because GTK does not bear
/// that inside some of its signals.
///
/// The host keeps the widget until it is detached, or the node destroyed, and
/// no longer. A widget that the application takes away itself, with
/// `unparent`, is detached by that. Before the next iteration of the main loop
/// the widget may not be in yet: `unparent` then does nothing and the widget
/// still goes in, so take it back with [`detach`].
///
/// The widget gets the frame of the node, but no size below its own minimum,
/// and the layout follows when it asks GTK for another size. Its focus, its
/// events and its text direction are its own. While the node is disabled, it is
/// insensitive like everything in an insensitive GTK container.
///
/// ```no_run
/// use gtk4::prelude::*;
/// # fn build(app: &nativane_core::Application) -> Result<(), nativane_core::UsageError> {
/// let host = app.create(nativane_core::WidgetKind::NativeHost)?;
/// let area = gtk4::DrawingArea::new();
/// area.set_draw_func(|_, context, _, _| context.set_line_width(2.0));
/// nativane_gtk::attach(app, host, &area)?;
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// Nothing changes if the node is no NativeHost of the application, if the
/// application has another backend, or if the widget cannot be hosted: one that
/// has a parent, contains the host, is a window or a popover, or is the control
/// of a node.
///
/// Widgets belong to the UI thread, as the application does:
///
/// ```compile_fail,E0277
/// # use nativane_core::{Application, NodeId};
/// fn attach_elsewhere(app: Application, host: NodeId, area: gtk4::DrawingArea) {
///     std::thread::spawn(move || nativane_gtk::attach(&app, host, &area));
/// }
/// ```
pub fn attach(
    app: &Application,
    host: NodeId,
    widget: &impl IsA<gtk4::Widget>,
) -> Result<(), UsageError> {
    backend::attach(app, host, widget.upcast_ref())
}

/// Takes the widget out of a NativeHost and returns it, if there is one.
///
/// It is no longer the content at once, and loses its parent with the next
/// iteration of the main loop. It can be given to [`attach`] before that, for
/// this NativeHost or another one. An application that needs it without a parent
/// at once calls `unparent` itself, at a moment of its own choice: GTK does not
/// bear that inside some of its signals.
pub fn detach(app: &Application, host: NodeId) -> Result<Option<gtk4::Widget>, UsageError> {
    backend::detach(app, host)
}

/// The widget of an embedded Window: a GTK application puts it into a window of its own,
/// and the Window is shown there instead of in one that the backend makes. Every call
/// returns the same one.
///
/// Call it before the turn that shows the Window, best while the interface is built.
///
/// The widget belongs to the caller, and the backend holds no reference. Once nobody holds
/// one, as after the window around it is gone, the Window closes, with `closed` and
/// without `close_requested`. When the Window goes first the widget stays, empty.
///
/// It asks for the least and the natural size of its content, or the `width` and `height`
/// of the Window, and has the background, the fonts and the scale of its place. Dialogs over
/// the Window are over the window around it. Menus of the Window are not shown.
///
/// ```no_run
/// use gtk4::prelude::*;
/// use nativane_core::{PropertyId, WidgetKind};
///
/// # fn example(page: &gtk4::Box) -> Result<(), nativane_gtk::RunError> {
/// let running = nativane_gtk::start(|app| {
///     let window = app.create(WidgetKind::Window)?;
///     let label = app.create(WidgetKind::Label)?;
///     app.set(label, PropertyId::Text, "Hello")?;
///     app.append(window, label)?;
///     page.append(&nativane_gtk::widget(app, window)?);
///     Ok(())
/// })?;
/// // Before the program ends its loop itself:
/// running.quit();
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// The node is no Window, the Window is shown in a window of its own already, its widget is
/// gone, or the application has another backend. Nothing changes then.
pub fn widget(app: &Application, window: NodeId) -> Result<gtk4::Widget, UsageError> {
    embedded::widget(app, window)
}

/// The same for a caller that does not own a reference from the first moment, as one that gets
/// a bare pointer: the widget keeps itself until it gets a parent for the first time, or the
/// Window has gone.
pub fn widget_to_place(app: &Application, window: NodeId) -> Result<gtk4::Widget, UsageError> {
    embedded::widget_to_place(app, window)
}

thread_local! {
    /// What [`start`] has started. This is what keeps it. It is torn down when the thread
    /// ends, with what still runs, so nothing may fail that asks for it then.
    static STARTED: Ours<RefCell<HashMap<u64, Started>>> = Ours::new(RefCell::default());
}

struct Started {
    /// Before the application, which they may still use.
    at_end: Vec<Box<dyn FnOnce()>>,
    /// Drops the application.
    end: Box<dyn FnOnce()>,
}

/// Ends what was started, if that has not happened yet.
fn end_started(id: u64) {
    // No borrow is held while anything of the application runs.
    let started = STARTED.try_with(|all| all.borrow_mut().remove(&id));
    if let Some(Started { at_end, end }) = started.ok().flatten() {
        at_end.into_iter().for_each(|work| work());
        end();
    }
}

/// Builds an application within a program that runs the default main context itself, on
/// this thread, and returns after the first turn, so the widgets know their sizes. It goes on until its last Window has closed or
/// [`quit`](Running::quit) ends it, whether the handle is kept or not. The program around
/// it goes on after that.
pub fn start(
    build: impl FnOnce(&Application) -> Result<(), Box<dyn std::error::Error + Send + Sync>>,
) -> Result<Running, RunError> {
    let (app, gtk) = application()?;
    build(&app).map_err(RunError::Build)?;
    Ok(start_application(&gtk, move || drop(app)))
}

/// The same for an application that [`application`] has made and that has its user interface
/// already. `end` drops the application, and is called when that is finished, which may be
/// before this returns. The caller keeps it until then.
pub fn start_application(gtk: &Gtk, end: impl FnOnce() + 'static) -> Running {
    let started = Started {
        at_end: Vec::new(),
        end: Box::new(end),
    };
    let id = gtk.on_end(end_started);
    if let Some(id) = id {
        STARTED.with(|all| all.borrow_mut().insert(id, started));
    }
    // So the widgets know what size they need when the program shows its window.
    gtk.run_turn_now();
    let gtk = gtk.clone();
    Running { gtk, id }
}

/// An application that [`start`] has started. Clones refer to the same one.
#[derive(Clone)]
pub struct Running {
    gtk: Gtk,
    id: Option<u64>,
}

impl Running {
    /// The GTK side of it, for the errors of its turns.
    pub fn gtk(&self) -> &Gtk {
        &self.gtk
    }

    /// Whether it has not ended yet.
    pub fn is_running(&self) -> bool {
        let id = self.id;
        let has = |id| STARTED.try_with(|all| all.borrow().contains_key(&id));
        id.is_some_and(|id| has(id).unwrap_or(false))
    }

    /// Calls `work` when the application ends, after the handlers of `closed`. Of one that
    /// has ended already it is dropped.
    pub fn at_end(&self, work: impl FnOnce() + 'static) {
        // Fails only while the thread ends, and `work` is dropped, as after the end.
        let _ = STARTED.try_with(|all| {
            let mut all = all.borrow_mut();
            if let Some(started) = self.id.and_then(|id| all.get_mut(&id)) {
                started.at_end.push(Box::new(work));
            }
        });
    }

    /// Ends the application as [`Application::quit`] does, and at once: the handlers of
    /// `closed` have run when this returns. Within a turn, as in a handler, they run after
    /// that. Not for a signal of a widget in one of its NativeHosts. Does nothing the second
    /// time.
    pub fn quit(&self) {
        self.gtk.quit_now();
    }

    /// Ends the application without another turn, so no handler of `closed` runs. Not within
    /// a turn.
    pub fn abandon(&self) {
        self.id.into_iter().for_each(end_started);
    }
}

/// Runs a GTK application: `build` creates the user interface, and the call
/// returns when the application is finished, which it is when its last window
/// has closed.
///
/// The `gtk::Application` has the flag `NON_UNIQUE`: every process is an
/// application of its own.
pub fn run(
    application_id: &str,
    build: impl FnOnce(&Application) -> Result<(), Box<dyn std::error::Error + Send + Sync>> + 'static,
) -> Result<(), RunError> {
    // First, so that `build` finds it as `gio::Application::default`.
    let platform = platform(application_id)?;
    let (app, gtk) = application()?;
    build(&app).map_err(RunError::Build)?;
    run_application(&platform, &app, &gtk)
}

/// The `gtk::Application` for [`run_application`]. It is the default one of the
/// process from now on, unless the program has another. It is registered, which
/// GTK wants before it gets a `gtk::ApplicationWindow`, when it runs.
pub fn platform(application_id: &str) -> Result<gtk4::Application, RunError> {
    if !gio::Application::id_is_valid(application_id) {
        return Err(RunError::Id(application_id.to_owned()));
    }
    init()?;
    let platform = gtk4::Application::builder()
        .application_id(application_id)
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    Ok(platform)
}

/// The loop of [`run`] for an application that [`application`] has made and that
/// has its user interface already. Returns when it is finished, and at once if it
/// is.
///
/// Drop both applications afterwards: nothing is shown any more, also if the loop
/// has ended with an error.
pub fn run_application(
    platform: &gtk4::Application,
    app: &Application,
    gtk: &Gtk,
) -> Result<(), RunError> {
    register(platform)?;
    let (started, handle) = (app.downgrade(), gtk.clone());
    // Keeps the loop running without a window, until the core says that the
    // application is finished.
    let hold = RefCell::new(None);
    platform.connect_activate(move |platform| {
        hold.borrow_mut().get_or_insert_with(|| platform.hold());
        let quit = platform.downgrade();
        handle.attach(platform, move || {
            if let Some(platform) = quit.upgrade() {
                platform.quit();
            }
        });
        // Nothing may be left that would ask for a turn, and so end the loop.
        if started.upgrade().is_none_or(|app| app.is_finished()) {
            platform.quit();
        }
    });
    platform.run_with_args::<&str>(&[]);
    gtk.loop_is_over();
    first_error(gtk)
}

/// What comes before the loop.
fn register(platform: &gtk4::Application) -> Result<(), BackendError> {
    // The one that was the default when this one was made may have ended.
    if gio::Application::default().is_none() {
        platform.set_default();
    }
    // `run_with_args` only prints this error. One is that an application with the
    // same id runs in this process.
    let registered = platform.register(gio::Cancellable::NONE);
    registered.map_err(|error| BackendError::new(format!("cannot register: {error}")))
}

/// What is returned at the end.
fn first_error(gtk: &Gtk) -> Result<(), RunError> {
    let first = gtk.take_errors().into_iter().next();
    first.map_or(Ok(()), |error| Err(error.into()))
}

/// How long a step goes on with what waits, about half the time of a picture.
const WORK: Duration = Duration::from_millis(8);

/// [`run_application`] in steps, for a program that has a loop of its own. It ends with the
/// last step, or when it is dropped.
///
/// `GApplication` has no steps, so the main context is that of the program meanwhile, and a
/// `quit` of the `gtk::Application` that is not ours has no effect.
pub struct Steps {
    platform: Ours<gtk4::Application>,
    gtk: Gtk,
    /// Whether the application is finished, or the platform has failed.
    is_over: Rc<Cell<bool>>,
}

impl Steps {
    /// What [`run_application`] does before its loop.
    pub fn begin(
        platform: &gtk4::Application,
        app: &Application,
        gtk: &Gtk,
    ) -> Result<Steps, RunError> {
        register(platform)?;
        let is_over = Rc::new(Cell::new(app.is_finished()));
        let quit = Rc::clone(&is_over);
        gtk.attach(platform, move || quit.set(true));
        let (platform, gtk) = (Ours::new(platform.clone()), gtk.clone());
        Ok(Steps {
            platform,
            gtk,
            is_over,
        })
    }

    /// Handles what waits in the main context. If that is nothing, it waits for it, at most
    /// for `timeout`. Returns whether the application goes on.
    pub fn step(&self, timeout: Option<Duration>) -> bool {
        let context = glib::MainContext::default();
        if !self.is_over.get() && !context.iteration(false) && timeout != Some(Duration::ZERO) {
            let _alarm = timeout.map(Alarm::after);
            context.iteration(true);
        }
        let since = Instant::now();
        while !self.is_over.get() && since.elapsed() < WORK && context.iteration(false) {}
        !self.is_over.get()
    }

    /// Ends it, and returns the first error of its turns.
    pub fn end(self) -> Result<(), RunError> {
        let gtk = self.gtk.clone();
        drop(self);
        first_error(&gtk)
    }
}

impl Drop for Steps {
    fn drop(&mut self) {
        if !self.platform.is_own() {
            return;
        }
        // Only `g_application_run` has GTK do what it does at the end, such as leaving the
        // clipboard to others, and takes the application off the session bus. It gets to its
        // loop no more, as `quit` ends it while it is activated.
        self.platform.connect_activate(|platform| platform.quit());
        self.platform.run_with_args::<&str>(&[]);
        self.gtk.loop_is_over();
    }
}

/// Ends the wait of the main context once, after a time. Not any more when it is dropped.
struct Alarm(Rc<Cell<Option<glib::SourceId>>>);

impl Alarm {
    fn after(time: Duration) -> Alarm {
        let source = Rc::new(Cell::new(None));
        let fired = Rc::clone(&source);
        // A little more than asked for, or who waits for a moment would go round until it
        // comes. GLib counts in milliseconds, with 32 bits.
        let whole = time.as_micros().div_ceil(1000).min(u128::from(u32::MAX));
        let whole = Duration::from_millis(u64::try_from(whole).unwrap_or_default());
        // A source that has fired is gone, and may not be removed.
        let id = glib::timeout_add_local_once(whole, move || fired.set(None));
        source.set(Some(id));
        Alarm(source)
    }
}

impl Drop for Alarm {
    fn drop(&mut self) {
        if let Some(source) = self.0.take() {
            source.remove();
        }
    }
}

/// `gtk4::init`, which panics on a second thread.
fn init() -> Result<(), BackendError> {
    if gtk4::is_initialized() && !gtk4::is_initialized_main_thread() {
        return Err(BackendError::new("GTK runs on another thread"));
    }
    // A program that has GTK already decides itself how it looks.
    let is_ours = !gtk4::is_initialized();
    gtk4::init().map_err(|error| BackendError::new(format!("cannot initialize GTK: {error}")))?;
    if is_ours {
        color_scheme::follow();
    }
    Ok(())
}
