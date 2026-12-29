//! The backend for the target: the only place that names one. As in the crate
//! `nativane`, GTK, Win32 and AppKit come before `headless`.

use nativane_core::{Application, TurnError};

use crate::error::{Failure, Outcome};

#[cfg(all(target_os = "macos", feature = "appkit"))]
pub(crate) use appkit::Platform;
#[cfg(all(target_os = "linux", feature = "gtk"))]
pub(crate) use gtk::Platform;
#[cfg(all(
    feature = "headless",
    not(any(
        all(target_os = "linux", feature = "gtk"),
        all(windows, feature = "win32"),
        all(target_os = "macos", feature = "appkit")
    ))
))]
pub(crate) use headless::Platform;
#[cfg(all(windows, feature = "win32"))]
pub(crate) use win32::Platform;

#[cfg(not(any(
    all(target_os = "linux", feature = "gtk"),
    all(windows, feature = "win32"),
    all(target_os = "macos", feature = "appkit"),
    feature = "headless"
)))]
compile_error!(
    "nativane-ffi has no backend: build it for Linux with the feature `gtk`, for Windows \
     with `win32` or for macOS with `appkit`, which are on by default, or with the feature \
     `headless` for applications without a screen"
);

#[cfg(all(target_os = "linux", feature = "gtk"))]
mod gtk {
    use nativane_gtk::{Gtk, RunError, gtk4};

    use super::*;
    use crate::generated::status;

    pub(crate) struct Platform {
        gtk: Gtk,
        platform: gtk4::Application,
    }

    impl Platform {
        pub fn start(id: &str) -> Outcome<(Application, Platform)> {
            let platform = nativane_gtk::platform(id).map_err(failure)?;
            let (app, gtk) = nativane_gtk::application()?;
            Ok((app, Platform { gtk, platform }))
        }

        /// Calls `handler` for every turn that fails.
        pub fn on_error(&self, handler: impl Fn(&TurnError) + 'static) {
            self.gtk.on_error(handler);
        }

        pub fn run(&self, app: &Application) -> Outcome<()> {
            nativane_gtk::run_application(&self.platform, app, &self.gtk).map_err(failure)
        }
    }

    fn failure(error: RunError) -> Failure {
        match error {
            RunError::Turn(error) => Failure::from(&error),
            error => Failure::new(status::PLATFORM, error.to_string()),
        }
    }
}

#[cfg(all(windows, feature = "win32"))]
mod win32 {
    use nativane_win32::windows::Win32::Foundation::HMODULE;
    use nativane_win32::windows::Win32::System::LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN, GetModuleHandleExW,
    };
    use nativane_win32::windows::core::PCWSTR;
    use nativane_win32::{RunError, Win32};

    use super::*;
    use crate::generated::status;

    pub(crate) struct Platform {
        win32: Win32,
    }

    impl Platform {
        // Windows knows a program by its file.
        pub fn start(_: &str) -> Outcome<(Application, Platform)> {
            stay_loaded();
            let (app, win32) = nativane_win32::application()?;
            Ok((app, Platform { win32 }))
        }

        /// Calls `handler` for every turn that fails.
        pub fn on_error(&self, handler: impl Fn(&TurnError) + 'static) {
            self.win32.on_error(handler);
        }

        pub fn run(&self, app: &Application) -> Outcome<()> {
            nativane_win32::run_application(app, &self.win32).map_err(|error| match error {
                RunError::Turn(error) => Failure::from(&error),
                error => Failure::new(status::PLATFORM, error.to_string()),
            })
        }
    }

    /// Windows keeps the classes of windows that a library has registered, so its
    /// code must stay when the program closes it.
    fn stay_loaded() {
        static IN_THIS_LIBRARY: u8 = 0;
        let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN;
        let mut library = HMODULE::default();
        // SAFETY: with this flag the name is any address in the library, and
        // `library` outlives the call. It cannot fail for such an address.
        let _ = unsafe {
            GetModuleHandleExW(
                flags,
                PCWSTR((&raw const IN_THIS_LIBRARY).cast()),
                &mut library,
            )
        };
    }
}

#[cfg(all(target_os = "macos", feature = "appkit"))]
mod appkit {
    use nativane_appkit::{AppKit, RunError};

    use super::*;
    use crate::generated::status;

    pub(crate) struct Platform {
        appkit: AppKit,
    }

    impl Platform {
        // macOS knows a program by its bundle.
        pub fn start(_: &str) -> Outcome<(Application, Platform)> {
            let (app, appkit) = nativane_appkit::application()?;
            Ok((app, Platform { appkit }))
        }

        /// Calls `handler` for every turn that fails.
        pub fn on_error(&self, handler: impl Fn(&TurnError) + 'static) {
            self.appkit.on_error(handler);
        }

        pub fn run(&self, app: &Application) -> Outcome<()> {
            nativane_appkit::run_application(app, &self.appkit).map_err(|error| match error {
                RunError::Turn(error) => Failure::from(&error),
                error => Failure::new(status::PLATFORM, error.to_string()),
            })
        }
    }
}

#[cfg(all(
    feature = "headless",
    not(any(
        all(target_os = "linux", feature = "gtk"),
        all(windows, feature = "win32"),
        all(target_os = "macos", feature = "appkit")
    ))
))]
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
        pub fn start(_: &str) -> Outcome<(Application, Platform)> {
            let (app, headless) = nativane_headless::application()?;
            let ignore: Handler = Box::new(|_| {});
            let on_error = RefCell::new(ignore);
            Ok((app, Platform { headless, on_error }))
        }

        /// For tests: it has a clipboard of its own.
        #[cfg(feature = "test-support")]
        pub fn headless(&self) -> &Headless {
            &self.headless
        }

        /// Calls `handler` for every turn that fails.
        pub fn on_error(&self, handler: impl Fn(&TurnError) + 'static) {
            *self.on_error.borrow_mut() = Box::new(handler);
        }

        pub fn run(&self, _: &Application) -> Outcome<()> {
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
