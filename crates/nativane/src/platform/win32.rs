//! Windows: Win32 with the Common Controls.

use nativane_core::Application;

use crate::RunError;

pub(crate) fn run(
    // Windows knows a program by its file.
    _: &str,
    start: impl FnOnce(&Application) -> Result<(), RunError> + 'static,
) -> Result<(), RunError> {
    nativane_win32::run(|app| Ok(start(app)?)).map_err(|error| match error {
        nativane_win32::RunError::Turn(error) => RunError::Turn(error),
        // `start` has made this one.
        nativane_win32::RunError::Build(error) => error
            .downcast()
            .map_or_else(RunError::Start, |error| *error),
        error => RunError::Start(error.into()),
    })
}
