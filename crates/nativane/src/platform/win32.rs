//! Windows: Win32 with the Common Controls.

use nativane_core::Application;

use crate::RunError;

pub(crate) fn run(
    // Windows knows a program by its file.
    _: &str,
    start: impl FnOnce(&Application) -> Result<(), RunError> + 'static,
) -> Result<(), RunError> {
    nativane_win32::run(|app| Ok(start(app)?)).map_err(from_backend)
}

pub(crate) use nativane_win32::Running;

/// The same without a loop: that of the program goes on.
pub(crate) fn start(
    start: impl FnOnce(&Application) -> Result<(), RunError>,
) -> Result<Running, RunError> {
    nativane_win32::start(|app| Ok(start(app)?)).map_err(from_backend)
}

fn from_backend(error: nativane_win32::RunError) -> RunError {
    match error {
        nativane_win32::RunError::Turn(error) => RunError::Turn(error),
        // `start` has made this one.
        nativane_win32::RunError::Build(error) => error
            .downcast()
            .map_or_else(RunError::Start, |error| *error),
        error => RunError::Start(error.into()),
    }
}
