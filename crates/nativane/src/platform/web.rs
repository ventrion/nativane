//! `wasm32`: the page that loads the module.

use nativane_core::Application;

use crate::RunError;

pub(crate) fn run(
    _: &str,
    start: impl FnOnce(&Application) -> Result<(), RunError> + 'static,
) -> Result<(), RunError> {
    let mounted = nativane_web::mount(None, |app| Ok(start(app)?));
    mounted.map(drop).map_err(|error| {
        let error = match error {
            // `start` has made this one.
            nativane_web::MountError::Build(error) => error
                .downcast()
                .map_or_else(RunError::Start, |error| *error),
            error => RunError::Start(error.into()),
        };
        crate::ui::print(&error);
        error
    })
}
