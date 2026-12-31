//! macOS: AppKit.

use nativane_core::Application;

use crate::RunError;

pub(crate) fn run(
    // macOS knows a program by its bundle.
    _: &str,
    start: impl FnOnce(&Application) -> Result<(), RunError> + 'static,
) -> Result<(), RunError> {
    nativane_appkit::run(|app| Ok(start(app)?)).map_err(from_backend)
}

pub(crate) use nativane_appkit::Running;

/// The same without a loop: that of the program goes on.
pub(crate) fn start(
    start: impl FnOnce(&Application) -> Result<(), RunError>,
) -> Result<Running, RunError> {
    nativane_appkit::start(|app| Ok(start(app)?)).map_err(from_backend)
}

fn from_backend(error: nativane_appkit::RunError) -> RunError {
    match error {
        nativane_appkit::RunError::Turn(error) => RunError::Turn(error),
        // `start` has made this one.
        nativane_appkit::RunError::Build(error) => error
            .downcast()
            .map_or_else(RunError::Start, |error| *error),
        error => RunError::Start(error.into()),
    }
}
