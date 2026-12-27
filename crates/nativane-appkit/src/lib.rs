//! The AppKit backend of Nativane: every control is one of macOS, placed at the
//! frames that the core computes. On other systems this crate is empty.
#![cfg_attr(
    target_os = "macos",
    doc = r#"
An application calls [`run`] on the main thread. AppKit owns the loop:

```no_run
use nativane_core::{PropertyId, WidgetKind};

nativane_appkit::run(|app| {
    let window = app.create(WidgetKind::Window)?;
    let label = app.create(WidgetKind::Label)?;
    app.set(label, PropertyId::Text, "Hello")?;
    app.append(window, label)?;
    Ok(())
})?;
# Ok::<(), nativane_appkit::RunError>(())
```

[`application`] is for a program that runs `NSApplication` itself.

# Behaviour

| Kind | Control |
|---|---|
| Window | `NSWindow` with a title bar |
| Column, Row | none: the controls in it are in the content view of the window |
| Label | `NSTextField`, not editable |
| Button | `NSButton` |

TextInput, Checkbox and NativeHost do not exist yet: a turn that creates one ends
with an error.

The frame of a control is its alignment rectangle, so what one sees of it without
its shadow. Dark mode and the accent colour are AppKit's own business. ADR 0018 has
the reasons.

A logical pixel is a point. The edges of a frame are rounded to the pixels of the
screen, not its size, so neighbours neither overlap nor drift apart. No window and
no control is wider or higher than 10,000 points.

Tab reaches a Button only with the setting "Keyboard navigation" of macOS, and Space
presses the one that has the focus. [`focus`](nativane_core::Application::focus)
works with and without the setting.

With the environment variable `NATIVANE_BACKGROUND=1` the windows open behind those
of other applications and never take the keyboard from them, for tests and tools.

A root that is no Window (`add_root`) is not shown: embedding it in a foreign
window has no API yet. An `accessible_label` or `accessible_description` of a
Column or Row reaches nobody, as it has no control.
"#
)]
#![cfg(target_os = "macos")]

mod backend;
mod controls;
mod event_loop;
mod presence;
mod scale;
mod sys;
mod window;

use nativane_core::{Application, BackendError, TurnError};
use objc2::MainThreadMarker;

pub use backend::{AppKit, AppKitBackend};
/// The crate with the types of AppKit, such as that of [`AppKit::window`].
pub use objc2_app_kit;

/// Why [`run`] ended with an error.
#[derive(Debug, thiserror::Error)]
pub enum RunError {
    /// The backend could not be built, for example on another thread than the main
    /// one.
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

/// Makes an application with an AppKit backend, on the main thread. Turns run
/// while the main run loop runs in one of its common modes: [`run_application`]
/// does that until the application is finished.
///
/// A program that runs the loop itself has its turns run when the loop is about to
/// sleep and when a run of it ends, so also if it polls and never sleeps.
/// A program that runs `NSApplication` itself keeps its own activation policy, menu
/// and delegate. A panic of a handler does not leave its loop: it is only printed,
/// as Rust does with every panic.
///
/// The windows of an application go when it is dropped.
pub fn application() -> Result<(Application, AppKit), BackendError> {
    let mut handle = None;
    let app = Application::new(|sink| {
        let backend = AppKitBackend::new(sink)?;
        handle = Some(backend.handle());
        Ok(backend)
    })?;
    // `Application::new` has called the closure if it succeeded.
    let handle = handle.ok_or_else(|| BackendError::new("no backend was built"))?;
    Ok((app, handle))
}

/// Runs an application: `build` creates the user interface, and the call returns
/// when the application is finished, which it is when its last window has closed.
/// The process goes on, and may run another one.
pub fn run(
    build: impl FnOnce(&Application) -> Result<(), Box<dyn std::error::Error + Send + Sync>>,
) -> Result<(), RunError> {
    let (app, appkit) = application()?;
    build(&app).map_err(RunError::Build)?;
    run_application(&app, &appkit)
}

/// The loop of [`run`] for an application that [`application`] has made and that
/// has its user interface already: `NSApplication::run`. Returns when it is
/// finished, and at once if it is. It is not for a program whose `NSApplication`
/// runs already.
///
/// It gives the process what a program without a bundle lacks: a place in the
/// Dock, a menu bar and a delegate. What there is of these stays as it is.
///
/// "Quit" in the menu, in the Dock and at the end of the session asks every window
/// to close, as the user does with its button. Without a window, as before the
/// first one, it ends the application like [`Application::quit`]. The process is
/// never ended, so macOS takes a logout or shutdown for refused: it **stops at a
/// running application**, also at one that closes all its windows for it, and the
/// user has to ask again.
///
/// Whoever calls `stop` on
/// `NSApplication` ends the application like [`Application::quit`].
///
/// A panic of a handler leaves this function, also if it has happened while AppKit
/// runs a loop of its own, as when the user resizes a window: then once that ends.
pub fn run_application(app: &Application, appkit: &AppKit) -> Result<(), RunError> {
    run_until(app, appkit, || false)
}

/// The same, but returns as soon as `is_done` returns `true` as well. It is asked
/// whenever the loop is about to sleep. For tests.
pub fn run_until(
    app: &Application,
    appkit: &AppKit,
    mut is_done: impl FnMut() -> bool,
) -> Result<(), RunError> {
    let main = main_thread()?;
    presence::prepare(main);
    event_loop::run(main, app, || appkit.is_over(app) || is_done());
    let first = appkit.take_errors().into_iter().next();
    first.map_or(Ok(()), |error| Err(error.into()))
}

fn main_thread() -> Result<MainThreadMarker, BackendError> {
    let message = "AppKit works on the main thread of the process only";
    MainThreadMarker::new().ok_or_else(|| BackendError::new(message))
}
