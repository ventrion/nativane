//! The Win32 backend of Nativane: every control is one of Windows, placed at the
//! frames that the core computes. On other systems this crate is empty.
#![cfg_attr(
    windows,
    doc = r#"
An application calls [`run`], which owns the message loop:

```no_run
use nativane_core::{PropertyId, WidgetKind};

nativane_win32::run(|app| {
    let window = app.create(WidgetKind::Window)?;
    let label = app.create(WidgetKind::Label)?;
    app.set(label, PropertyId::Text, "Hello")?;
    app.append(window, label)?;
    Ok(())
})?;
# Ok::<(), nativane_win32::RunError>(())
```

[`application`] is for a program with a message loop of its own.

# Behaviour

| Kind | Control |
|---|---|
| Window | a window with a frame and a title bar |
| Column, Row | none: the controls in it are in the window itself |
| Label | `STATIC` |
| Button | `BUTTON` |
| TextInput | `EDIT` with one line |
| Checkbox | `BUTTON` with `BS_AUTOCHECKBOX` |

The controls have the current look, version 6 of the Common Controls, without a
manifest of the application. The user's font, dark mode and contrast themes are
followed, also while the application runs. ADR 0017 has the reasons.

Each window has the scale of its monitor. The edges of a frame are rounded to
physical pixels, not its size, so neighbours neither overlap nor drift apart. No
control is wider or higher than 16,384 physical pixels, and none is further than
32,768 from the corner of its window. A control is cut off at its frame.

A NativeHost does not exist yet: a turn that creates one ends with an error.

Tab moves the focus in the order of the tree, and Enter presses the focused
Button, as Space does, or submits the focused TextInput. The arrow keys move the
focus too, except in a TextInput, as in the dialogs of Windows.

Windows strings cannot hold the character U+0000; it is shown as U+FFFD.

A root that is no Window (`add_root`) is not shown: embedding it in a foreign
window has no API yet. An `accessible_label` or `accessible_description` of a
Column or Row reaches nobody, as it has no control.
"#
)]
#![cfg(windows)]

mod backend;
mod controls;
mod event_loop;
mod scale;
mod sys;
mod window;

use nativane_core::{Application, BackendError, TurnError};

pub use backend::{Win32, Win32Backend};
/// The crate with the types of Windows, such as that of [`Win32::handle`].
pub use windows;

/// Why [`run`] ended with an error.
#[derive(Debug, thiserror::Error)]
pub enum RunError {
    /// The backend could not be built, for example on a Windows that is too old.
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

/// Makes an application with a Win32 backend. Its windows belong to the calling
/// thread, which can be any. Turns run while the thread handles its messages:
/// [`run_application`] does that until the application is finished.
///
/// A program with a loop of its own has to get and dispatch the messages of the
/// thread. Turns then run at a slower pace, after everything else that waits, and
/// Tab does nothing, nor does Enter on a Button.
///
/// From now on the windows of this thread have the scale of their monitor
/// (awareness "per monitor", version 2), also those of others. It stays so.
///
/// The windows of an application go when it is dropped.
pub fn application() -> Result<(Application, Win32), BackendError> {
    let mut handle = None;
    let app = Application::new(|sink| {
        let backend = Win32Backend::new(sink)?;
        handle = Some(backend.handle());
        Ok(backend)
    })?;
    // `Application::new` has called the closure if it succeeded.
    let handle = handle.ok_or_else(|| BackendError::new("no backend was built"))?;
    Ok((app, handle))
}

/// Runs an application: `build` creates the user interface, and the call returns
/// when the application is finished, which it is when its last window has closed.
/// The process goes on.
pub fn run(
    build: impl FnOnce(&Application) -> Result<(), Box<dyn std::error::Error + Send + Sync>>,
) -> Result<(), RunError> {
    let (app, win32) = application()?;
    build(&app).map_err(RunError::Build)?;
    run_application(&app, &win32)
}

/// The loop of [`run`] for an application that [`application`] has made and that
/// has its user interface already. Returns when it is finished, and at once if it
/// is.
///
/// Who calls `PostQuitMessage` on this thread ends the application like
/// [`Application::quit`], and the loops around this one do not see the message.
///
/// A panic of a handler leaves this function, also if it has happened while
/// Windows runs a loop of its own, as when the user resizes a window.
pub fn run_application(app: &Application, win32: &Win32) -> Result<(), RunError> {
    run_until(app, win32, || false)
}

/// The same, but returns as soon as `is_done` returns `true` as well. It is asked
/// whenever the messages that have waited are handled. For tests.
pub fn run_until(
    app: &Application,
    win32: &Win32,
    mut is_done: impl FnMut() -> bool,
) -> Result<(), RunError> {
    event_loop::run(app, || win32.is_over(app) || is_done());
    let first = win32.take_errors().into_iter().next();
    first.map_or(Ok(()), |error| Err(error.into()))
}
