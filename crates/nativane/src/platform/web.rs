//! `wasm32`: the page that loads the module.

use nativane_core::Application;

use crate::RunError;

#[cfg(feature = "inspect")]
#[path = "web/inspection.rs"]
mod inspection;

pub(crate) fn run(
    _: &str,
    start: impl FnOnce(&Application) -> Result<(), RunError> + 'static,
) -> Result<(), RunError> {
    #[cfg(feature = "inspect")]
    let mut inspection = None;
    let mounted = nativane_web::mount(None, |app| {
        start(app)?;
        #[cfg(feature = "inspect")]
        {
            inspection = inspection::start(app)?;
        }
        Ok(())
    });
    #[cfg(feature = "inspect")]
    if let (Ok(mounted), Some(inspection)) = (&mounted, inspection) {
        mounted.on_unmount(move || drop(inspection));
    }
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
