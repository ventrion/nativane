//! The backend for the target: the only place that names one. As in the crate
//! `nativane`, GTK comes before `headless`.

use nativane_core::{Application, TurnError};

use crate::error::{Failure, Outcome};

#[cfg(all(target_os = "linux", feature = "gtk"))]
pub(crate) use gtk::Platform;
#[cfg(all(feature = "headless", not(all(target_os = "linux", feature = "gtk"))))]
pub(crate) use headless::Platform;

#[cfg(not(any(all(target_os = "linux", feature = "gtk"), feature = "headless")))]
compile_error!(
    "nativane-ffi has no backend: build it for Linux with the feature `gtk`, which is on by \
     default, or with the feature `headless` for applications without a screen"
);

#[cfg(all(target_os = "linux", feature = "gtk"))]
mod gtk {
    use nativane_gtk::{Gtk, RunError};

    use super::*;

    pub(crate) struct Platform(Gtk);

    impl Platform {
        pub fn start() -> Outcome<(Application, Platform)> {
            let (app, gtk) = nativane_gtk::application()?;
            Ok((app, Platform(gtk)))
        }

        /// Calls `handler` for every turn that fails.
        pub fn on_error(&self, handler: impl Fn(&TurnError) + 'static) {
            self.0.on_error(handler);
        }

        pub fn run(&self, id: &str, app: &Application) -> Outcome<()> {
            let result = nativane_gtk::run_application(id, app, &self.0);
            result.map_err(|error| match error {
                RunError::Turn(error) => Failure::from(&error),
                error => Failure::new(crate::generated::status::PLATFORM, error.to_string()),
            })
        }
    }
}

#[cfg(all(feature = "headless", not(all(target_os = "linux", feature = "gtk"))))]
mod headless {
    use std::cell::RefCell;

    use nativane_headless::Headless;

    use super::*;

    type Handler = Box<dyn Fn(&TurnError)>;

    pub(crate) struct Platform {
        headless: Headless,
        on_error: RefCell<Handler>,
    }

    impl Platform {
        pub fn start() -> Outcome<(Application, Platform)> {
            let (app, headless) = nativane_headless::application()?;
            let ignore: Handler = Box::new(|_| {});
            let on_error = RefCell::new(ignore);
            Ok((app, Platform { headless, on_error }))
        }

        /// Calls `handler` for every turn that fails.
        pub fn on_error(&self, handler: impl Fn(&TurnError) + 'static) {
            *self.on_error.borrow_mut() = Box::new(handler);
        }

        pub fn run(&self, _: &str, _: &Application) -> Outcome<()> {
            // As with GTK: only a failure of the platform ends the application.
            let mut first = None;
            while let Err(error) = self.headless.run_until_finished() {
                (self.on_error.borrow())(&error);
                let has_failed = matches!(error, TurnError::Apply(_));
                first.get_or_insert(error);
                if has_failed {
                    break;
                }
            }
            first.map_or(Ok(()), |error| Err(Failure::from(&error)))
        }
    }
}
