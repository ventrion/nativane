//! macOS: AppKit.

use nativane_core::Application;

use crate::RunError;

pub(crate) fn run(
    // macOS knows a program by its bundle.
    _: &str,
    start: impl FnOnce(&Application) -> Result<(), RunError> + 'static,
) -> Result<(), RunError> {
    nativane_appkit::run(|app| Ok(start(app)?)).map_err(|error| match error {
        nativane_appkit::RunError::Turn(error) => RunError::Turn(error),
        // `start` has made this one.
        nativane_appkit::RunError::Build(error) => error
            .downcast()
            .map_or_else(RunError::Start, |error| *error),
        error => RunError::Start(error.into()),
    })
}
