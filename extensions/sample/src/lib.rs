//! A number with two buttons: the sample of an extension of Nativane.
//! docs/extensions.md goes through it file by file.

mod generated;
pub use generated::*;

/// The library, which is the same on every platform.
mod platform;

/// The controls of the platform.
#[cfg(all(feature = "widget", target_os = "linux"))]
#[path = "gtk.rs"]
mod view;
#[cfg(not(all(feature = "widget", target_os = "linux")))]
#[path = "stand_in.rs"]
mod view;
