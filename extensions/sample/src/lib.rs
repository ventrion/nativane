//! A number with two buttons: the sample of an extension of Nativane.
//! docs/extensions.md goes through it file by file.

mod generated;
pub use generated::*;

/// The library, which is the same on every platform.
mod platform;

/// The controls of the platform. A build without the feature `widget`, and a platform that
/// has no line here, takes `view.rs`, which shows nothing: deleting its line is all it takes
/// to leave a platform out.
#[cfg_attr(all(feature = "widget", target_os = "linux"), path = "gtk.rs")]
#[cfg_attr(all(feature = "widget", windows), path = "win32.rs")]
#[cfg_attr(all(feature = "widget", target_os = "macos"), path = "appkit.rs")]
mod view;
