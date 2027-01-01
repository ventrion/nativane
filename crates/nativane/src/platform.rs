//! The backend for the target: the only place that names one.

#[cfg(all(target_arch = "wasm32", feature = "web"))]
#[path = "platform/web.rs"]
mod backend;

#[cfg(all(target_os = "linux", feature = "gtk"))]
#[path = "platform/gtk.rs"]
mod backend;

#[cfg(all(windows, feature = "win32"))]
#[path = "platform/win32.rs"]
mod backend;

#[cfg(all(target_os = "macos", feature = "appkit"))]
#[path = "platform/appkit.rs"]
mod backend;

#[cfg(all(
    feature = "headless",
    not(any(
        all(target_arch = "wasm32", feature = "web"),
        all(target_os = "linux", feature = "gtk"),
        all(windows, feature = "win32"),
        all(target_os = "macos", feature = "appkit")
    ))
))]
#[path = "platform/headless.rs"]
mod backend;

#[cfg(not(any(
    all(target_arch = "wasm32", feature = "web"),
    all(target_os = "linux", feature = "gtk"),
    all(windows, feature = "win32"),
    all(target_os = "macos", feature = "appkit"),
    feature = "headless"
)))]
#[path = "platform/none.rs"]
mod backend;

pub(crate) use backend::run;
#[cfg(any(
    all(target_os = "linux", feature = "gtk"),
    all(windows, feature = "win32"),
    all(target_os = "macos", feature = "appkit")
))]
pub(crate) use backend::{Running, start};
