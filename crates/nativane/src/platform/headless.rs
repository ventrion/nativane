//! No screen: for tests, and for programs that operate the application through
//! the inspection.

use nativane_core::{Application, TurnError};

use crate::RunError;

pub(crate) fn run(
    _: &str,
    start: impl FnOnce(&Application) -> Result<(), RunError> + 'static,
) -> Result<(), RunError> {
    let (app, headless) =
        nativane_headless::application().map_err(|error| RunError::Start(error.into()))?;
    start(&app)?;
    // As with GTK: only a failure of the platform ends the application.
    let mut first = None;
    while let Err(error) = headless.run_until_finished() {
        crate::ui::print(&error);
        let has_failed = matches!(error, TurnError::Apply(_));
        first.get_or_insert(error);
        if has_failed {
            break;
        }
    }
    first.map_or(Ok(()), |error| Err(RunError::Turn(error)))
}
