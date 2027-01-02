//! A page of the web, or HTML of the application, shown by the engine of the platform:
//! WebKitGTK with GTK4 and WKWebView on macOS. An extension of Nativane.
//!
//! **Experimental:** its functions may change. The library shows a page only once your
//! application knows its address, and we test that hard. Do not rest a decision that matters
//! on it alone, such as whether somebody may enter a password: a page of others is a page of
//! others.
//!
//! What a page may do is decided in the module `page` for all platforms, as a page can be
//! written by anybody:
//!
//! - Only HTML that the application has given can send it messages and gets any. As soon as
//!   another page is shown the way is closed, whatever has brought that page.
//! - No new window opens, nothing is downloaded, and no page gets the camera, the
//!   microphone or the place.
//! - Only addresses with `http` and `https` are shown.
//! - Nothing of a page is kept after the end.

mod generated;
pub use generated::*;

/// What a page may do, and what the application hears of it.
mod page;
/// The library, which is the same on every platform.
pub mod platform;
/// Whether the sandbox of the engine with GTK4 can be made.
#[cfg(any(test, all(feature = "widget", target_os = "linux")))]
#[cfg_attr(not(all(feature = "widget", target_os = "linux")), allow(dead_code))]
mod sandbox;

/// The engine of the platform.
#[cfg(all(feature = "widget", target_os = "linux"))]
#[path = "gtk.rs"]
mod view;
/// The engine of the platform.
#[cfg(all(feature = "widget", target_os = "macos"))]
#[path = "appkit.rs"]
mod view;
/// A stand-in for the engine, for tests without a screen.
#[cfg(not(all(feature = "widget", any(target_os = "linux", target_os = "macos"))))]
#[path = "stand_in.rs"]
pub mod view;
