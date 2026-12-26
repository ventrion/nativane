//! Linux: GTK4.

use nativane_core::Application;

use crate::RunError;

pub(crate) fn run(
    id: &str,
    start: impl FnOnce(&Application) -> Result<(), RunError> + 'static,
) -> Result<(), RunError> {
    nativane_gtk::run(id, |app| Ok(start(app)?)).map_err(|error| match error {
        nativane_gtk::RunError::Turn(error) => RunError::Turn(error),
        // `start` has made this one.
        nativane_gtk::RunError::Build(error) => error
            .downcast()
            .map_or_else(RunError::Start, |error| *error),
        error => RunError::Start(error.into()),
    })
}
