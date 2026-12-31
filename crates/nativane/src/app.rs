//! How an application starts and ends.

use std::error::Error as StdError;
use std::fmt;

use nativane_core::{Application, TurnError, is_application_id};

use crate::error::Error;
use crate::platform;
use crate::ui::{ErrorHandler, Ui};

type BoxError = Box<dyn StdError + Send + Sync>;

/// An application: its name, and what it does with errors. [`run`](Self::run)
/// shows its interface.
#[must_use = "an application starts with `run`"]
pub struct App {
    id: String,
    on_error: Option<ErrorHandler>,
}

impl App {
    /// An application with an id such as `org.example.Notes`, by which the
    /// platform knows it. The web has no use for it.
    ///
    /// The id has at least two parts with a `.` between them. Each consists of
    /// ASCII letters, digits, `_` and `-` and does not begin with a digit.
    pub fn new(id: impl Into<String>) -> App {
        App {
            id: id.into(),
            on_error: None,
        }
    }

    /// Calls `handler` for each wrong call made after the interface was built,
    /// for example to write it to a log. Without a handler they go to stderr,
    /// or to the console of the browser. So do those that `handler` itself
    /// makes, also in what it has computed, so that it does not call itself
    /// again and again.
    ///
    /// The handler may set states, which it gets through a slot that it shares
    /// with the function that builds the interface, and open a
    /// [`Message`](crate::Message), whatever the error is. So it does not run
    /// while something is computed: an error that comes from a function that
    /// computes a signal, builds a row of a List, makes the texts of a row of a
    /// Table, or a key or an order of records waits until that is done, and so
    /// does the one of a List with too many rows. The handler gets it in the
    /// next turn, or before the next error that arises otherwise, so errors
    /// keep their order.
    ///
    /// The handler is dropped when the application ends. An error that still
    /// waits then, and those of calls made after that, go to stderr.
    ///
    /// Errors made while the interface is built are returned by
    /// [`run`](Self::run) instead.
    pub fn on_error(mut self, handler: impl FnMut(&Error) + 'static) -> App {
        self.on_error = Some(Box::new(handler));
        self
    }

    /// Builds the interface with `build`, shows it, and runs until the last
    /// window has closed. `build` returns nothing, or a `Result` if it does
    /// something that may fail, such as reading a file. See [`BuildResult`].
    ///
    /// # Code after `run` is not portable
    ///
    /// In a browser the loop belongs to the browser. There, `run` returns as
    /// soon as the interface is built, and the application goes on without it.
    /// So nothing may follow `run` that needs the application to have ended.
    /// Such code belongs in the
    /// [`on_closed`](crate::Window::on_closed) of the window:
    ///
    /// ```no_run
    /// # use nativane::{App, RunError};
    /// # fn save(notes: &str) {}
    /// fn main() -> Result<(), RunError> {
    ///     App::new("org.example.Notes").run(|ui| {
    ///         let notes = ui.state(String::new());
    ///         ui.window().on_closed(move || save(&notes.get()));
    ///         // ...
    ///     })
    ///     // Not here: a browser gets here while the window is open.
    /// }
    /// ```
    ///
    /// # Errors
    ///
    /// Nothing is shown if the interface could not be built; the error then
    /// lists every wrong call that `build` has made. In a browser the error
    /// also goes to the console, since nobody sees what `main` returns.
    ///
    /// The error of a turn does not end the application, unless the platform
    /// has failed. It is printed at once, and the first one is returned when
    /// the application has ended. In a browser it goes to the console only.
    ///
    /// # Backends
    ///
    /// The target decides on the backend: GTK4 on Linux, Win32 on Windows, AppKit on
    /// macOS and the web on `wasm32`, each with the cargo feature of its name (`gtk`,
    /// `win32`, `appkit`, `web`), which are on by default. With `default-features = false` and the
    /// feature `headless` there is no screen, so that nobody closes the window
    /// but the inspection, or the application with
    /// [`close`](crate::Window::close). Other targets have only `headless` so far.
    ///
    /// On macOS, logging out and shutting down stop at a running application: the
    /// user has to ask for it again once the application has ended.
    ///
    /// With the feature `inspect`, an application that is started with
    /// `NATIVANE_INSPECT=1` can be inspected and operated by another program. In
    /// a browser the page sets `window.NATIVANE_INSPECT = "1"` before it loads
    /// the application, which then answers at `window.__nativane__`.
    pub fn run<R: BuildResult>(
        self,
        build: impl FnOnce(Ui) -> R + 'static,
    ) -> Result<(), RunError> {
        check_id(&self.id)?;
        #[cfg(all(feature = "inspect", any(unix, windows)))]
        let (server, slot) = {
            let server = std::rc::Rc::new(std::cell::RefCell::new(None));
            (std::rc::Rc::clone(&server), server)
        };
        let result = platform::run(&self.id, move |app| {
            start(app, self.on_error, build)?;
            #[cfg(all(feature = "inspect", any(unix, windows)))]
            {
                let started = nativane_inspect::start(app);
                *slot.borrow_mut() = started.map_err(|error| RunError::Start(error.into()))?;
            }
            Ok(())
        });
        // Only now, as it waits for the last answers to be sent.
        #[cfg(all(feature = "inspect", any(unix, windows)))]
        drop(server.take());
        result
    }

    /// Builds the interface within a program that has windows and a loop of its own, and
    /// returns. The program gets the widget of a window with the method `widget` of the trait
    /// `EmbeddedWindow`, which is in the module of the platform, and puts it where it likes.
    /// With GTK4 it is a `gtk4::Widget`:
    ///
    #[cfg_attr(all(target_os = "linux", feature = "gtk"), doc = "```no_run")]
    #[cfg_attr(not(all(target_os = "linux", feature = "gtk")), doc = "```ignore")]
    /// use nativane::App;
    /// use nativane::gtk::EmbeddedWindow;
    /// use nativane::gtk::gtk4::prelude::*;
    ///
    /// # fn example(stack: &nativane::gtk::gtk4::Stack) -> Result<(), nativane::RunError> {
    /// let settings = App::new("org.example.Files").start(|ui| {
    ///     let window = ui.window().child(ui.checkbox().text("Show hidden files"));
    ///     stack.add_child(&window.widget());
    /// })?;
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// The application ends when its last window has closed, as after the one around the
    /// widget was destroyed, or with [`Running::quit`]. The handle need not be kept.
    ///
    /// On Windows it is an `HWND` for `SetParent`, see `nativane::win32::EmbeddedWindow`, and on
    /// macOS an `NSView` for `addSubview`, see `nativane::appkit::EmbeddedWindow`.
    ///
    /// The errors are those of [`run`](Self::run). Those of turns are only printed. It is
    /// not there in a page of the web, where an application is always in an element, nor with
    /// the headless backend.
    #[cfg(any(
        all(target_os = "linux", feature = "gtk"),
        all(windows, feature = "win32"),
        all(target_os = "macos", feature = "appkit")
    ))]
    pub fn start<R: BuildResult>(self, build: impl FnOnce(Ui) -> R) -> Result<Running, RunError> {
        check_id(&self.id)?;
        #[cfg(feature = "inspect")]
        let mut server = None;
        let running = platform::start(|app| {
            start(app, self.on_error, build)?;
            #[cfg(feature = "inspect")]
            {
                let started = nativane_inspect::start(app);
                server = started.map_err(|error| RunError::Start(error.into()))?;
            }
            Ok(())
        })?;
        #[cfg(feature = "inspect")]
        running.at_end(move || drop(server));
        Ok(Running(running))
    }

    /// Builds the interface for a test: with the headless backend whatever the
    /// target, and without a loop. The [`Headless`] runs the turns and shows
    /// the controls, and [`Application::perform`] does what a user does.
    ///
    /// ```
    /// # use nativane::untyped::Action;
    /// # use nativane::App;
    /// let mut button = None;
    /// let (app, headless) = App::new("org.example.Test").start_headless(|ui| {
    ///     let clicks = ui.state(0);
    ///     let new = ui.button().text(clicks.map(|n| format!("{n} clicks")));
    ///     button = new.on_click(move || clicks.update(|n| *n += 1)).node_id();
    ///     ui.window().child(new);
    /// })?;
    /// headless.run()?;
    /// let button = button.ok_or("no button")?;
    /// app.perform(button, &Action::Click)?;
    /// headless.run()?;
    /// let text = app.property(button, nativane::untyped::PropertyId::Text)?;
    /// assert_eq!(text, "1 clicks".into());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// [`Headless`]: nativane_headless::Headless
    #[cfg(feature = "headless")]
    pub fn start_headless<R: BuildResult>(
        self,
        build: impl FnOnce(Ui) -> R,
    ) -> Result<(Application, nativane_headless::Headless), RunError> {
        check_id(&self.id)?;
        let (app, headless) =
            nativane_headless::application().map_err(|error| RunError::Start(error.into()))?;
        start(&app, self.on_error, build)?;
        Ok((app, headless))
    }
}

/// An application that [`App::start`] has started. Clones refer to the same one.
#[cfg(any(
    all(target_os = "linux", feature = "gtk"),
    all(windows, feature = "win32"),
    all(target_os = "macos", feature = "appkit")
))]
#[derive(Clone)]
pub struct Running(platform::Running);

#[cfg(any(
    all(target_os = "linux", feature = "gtk"),
    all(windows, feature = "win32"),
    all(target_os = "macos", feature = "appkit")
))]
impl Running {
    /// Whether it has not ended yet.
    pub fn is_running(&self) -> bool {
        self.0.is_running()
    }

    /// Ends the application as [`Ui::quit`] does, and at once: the handlers of `on_closed`
    /// have run when this returns, unless a handler of the application calls it. A program
    /// that ends its loop itself calls it before that. Does nothing the second time.
    pub fn quit(&self) {
        self.0.quit();
    }
}

/// What the function that builds the interface may return: nothing, or a
/// `Result` with any error, which ends the start.
///
/// ```no_run
/// # use nativane::App;
/// App::new("org.example.Notes").run(|ui| {
///     let notes = std::fs::read_to_string("notes.txt")?;
///     ui.window().child(ui.text_input().value(notes));
///     Ok(())
/// })?;
/// # Ok::<(), nativane::RunError>(())
/// ```
///
/// A function of its own says `Result<(), Box<dyn Error + Send + Sync>>`.
#[diagnostic::on_unimplemented(
    message = "the function that builds the interface cannot return `{Self}`",
    label = "returns `{Self}`",
    note = "it returns nothing, or `Result<(), Box<dyn std::error::Error + Send + Sync>>`",
    note = "if it is to return nothing, end its last line with `;`"
)]
pub trait BuildResult {
    #[doc(hidden)]
    fn into_result(self) -> Result<(), Box<dyn StdError + Send + Sync>>;
}

impl BuildResult for () {
    fn into_result(self) -> Result<(), BoxError> {
        Ok(())
    }
}

impl BuildResult for Result<(), BoxError> {
    fn into_result(self) -> Result<(), BoxError> {
        self
    }
}

/// Builds the interface.
fn start<R: BuildResult>(
    app: &Application,
    on_error: Option<ErrorHandler>,
    build: impl FnOnce(Ui) -> R,
) -> Result<(), RunError> {
    let ui = Ui::new(app, on_error);
    let returned = build(ui).into_result().err();
    let errors = ui.finish();
    if !errors.is_empty() || returned.is_some() {
        return Err(RunError::Interface { errors, returned });
    }
    if app.roots().is_empty() && !app.is_finished() {
        return Err(RunError::NoWindow);
    }
    Ok(())
}

fn check_id(id: &str) -> Result<(), RunError> {
    if is_application_id(id) {
        return Ok(());
    }
    let message = format!("{id:?} is not an application id such as \"org.example.Notes\"");
    Err(RunError::Start(message.into()))
}

/// Why an application did not start, or has not run well.
///
/// `Debug` shows the same text as `Display`, because that is what Rust prints
/// when `main` returns an error.
#[derive(thiserror::Error)]
#[non_exhaustive]
pub enum RunError {
    /// The platform cannot run it, for lack of a display for example, or the
    /// application id is not valid.
    #[error("the application cannot start: {0}")]
    Start(BoxError),
    /// The function that builds the interface has made wrong calls, or has
    /// returned an error, or both.
    #[error("the interface cannot be built:{}", Lines(errors, returned.as_ref()))]
    Interface {
        /// The wrong calls, in their order.
        errors: Vec<Error>,
        /// What the function has returned.
        returned: Option<BoxError>,
    },
    /// The function that builds the interface has not made a window, so that
    /// the application would never end.
    #[error("the interface has no window: make one with `ui.window()`")]
    NoWindow,
    /// A turn failed while the application was running.
    #[error(transparent)]
    Turn(TurnError),
}

impl fmt::Debug for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self}")
    }
}

struct Lines<'a>(&'a [Error], Option<&'a BoxError>);

impl fmt::Display for Lines<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0
            .iter()
            .try_for_each(|error| write!(f, "\n  {error}"))?;
        self.1.map_or(Ok(()), |error| write!(f, "\n  {error}"))
    }
}
