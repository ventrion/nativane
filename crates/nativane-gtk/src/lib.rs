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
//! | Window | `gtk::Window` with one container for its content |
//! | Column, Row | a container with Nativane's layout manager |
//! | Label | `gtk::Label` |
//! | Button | `gtk::Button` |
//! | TextInput | `gtk::Entry` |
//! | Checkbox | `gtk::CheckButton` |
//! | NativeHost | an empty container of size zero; `native_host` is not among the capabilities yet |
//!
//! Tab moves the focus in the order of the tree, not by position as GTK
//! otherwise does. A window that the user closes stays open and reports the
//! request.
//!
//! GTK allocates whole logical pixels. The edges of a frame are rounded, not
//! its size, so neighbours neither overlap nor drift apart. A control that
//! GTK cannot make as small as its frame keeps its minimum size and
//! overflows, as CSS content does.
//!
//! GTK strings cannot hold the character U+0000; it is shown as U+FFFD. A
//! `gtk::Entry` holds at most 65,535 characters. No width or height given to
//! GTK is above 8,192 logical pixels.
//!
//! The locale mirrors none of the controls: each widget is set to run from
//! left to right. A Label, Button, Checkbox or placeholder that begins with a
//! right-to-left letter gets a left-to-right mark (U+200E) in front, so that
//! its base direction is that of CSS.
//!
//! A root that is no Window (`add_root`) has controls but is not shown:
//! embedding it in a foreign GTK application has no API yet.

mod backend;
mod container;
mod controls;

use std::cell::RefCell;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{gio, glib};
use nativane_core::{Application, BackendError, TurnError};

pub use backend::{Gtk, GtkBackend};

/// Why [`run`] ended with an error.
#[derive(Debug, thiserror::Error)]
pub enum RunError {
    /// The application id is not a valid one for a `gio::Application`.
    #[error("{0:?} is not a valid application id")]
    Id(String),
    /// GTK could not be initialized, for example for lack of a display, or
    /// this is not the thread that GTK runs on.
    #[error("cannot initialize GTK: {0}")]
    Init(#[from] glib::BoolError),
    /// The backend could not be built.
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
/// become it.
pub fn application() -> Result<(Application, Gtk), BackendError> {
    gtk4::init().map_err(|error| BackendError::new(error.to_string()))?;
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
    if !gio::Application::id_is_valid(application_id) {
        return Err(RunError::Id(application_id.to_owned()));
    }
    gtk4::init()?;
    let platform = gtk4::Application::builder()
        .application_id(application_id)
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    let outcome: Rc<RefCell<Option<RunError>>> = Rc::default();
    let running = Rc::new(RefCell::new(None));
    let build = RefCell::new(Some(build));
    let started = Rc::clone(&running);
    let failure = Rc::clone(&outcome);
    platform.connect_activate(move |platform| {
        let Some(build) = build.borrow_mut().take() else {
            return;
        };
        // Keeps the loop running without a window, until the core says that
        // the application is finished.
        let hold = platform.hold();
        match start(platform, build) {
            Ok(app) => *started.borrow_mut() = Some((app, hold)),
            Err(error) => {
                *failure.borrow_mut() = Some(error);
                platform.quit();
            }
        }
    });
    platform.run_with_args::<&str>(&[]);

    let app = running.borrow_mut().take();
    let turn_error = app
        .as_ref()
        .and_then(|((_, gtk), _)| gtk.take_errors().into_iter().next());
    drop(app);
    match outcome.borrow_mut().take() {
        Some(error) => Err(error),
        None => turn_error.map_or(Ok(()), |error| Err(error.into())),
    }
}

fn start(
    platform: &gtk4::Application,
    build: impl FnOnce(&Application) -> Result<(), Box<dyn std::error::Error + Send + Sync>>,
) -> Result<(Application, Gtk), RunError> {
    let (app, gtk) = application()?;
    let quit = platform.downgrade();
    gtk.attach(platform, move || {
        if let Some(platform) = quit.upgrade() {
            platform.quit();
        }
    });
    build(&app).map_err(RunError::Build)?;
    // Nothing may be left that would ask for a turn, and so end the loop.
    if app.is_finished() {
        platform.quit();
    }
    Ok((app, gtk))
}
