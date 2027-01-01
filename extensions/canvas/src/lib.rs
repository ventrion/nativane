//! A drawing that a function of the application makes, for charts, ratings and diagrams: an
//! extension of Nativane.
//!
//! The function gets a [`Pen`] and the value of a signal. It runs again when the signal or
//! the size changes. A [`part`](Pen::part) is a place that the user can choose, with the
//! mouse, the keys or a screen reader:
//!
#![cfg_attr(
    feature = "nativane",
    doc = concat!("```no_run\n", include_str!("../examples/chart.rs"), "```")
)]

mod generated;
pub use generated::*;

/// The library, which is the same on every platform.
mod platform;

/// The drawing on the platform. A build without the feature `widget`, and a platform that
/// has no line here, takes `view.rs`, which shows nothing.
#[cfg_attr(all(feature = "widget", target_os = "linux"), path = "gtk.rs")]
#[cfg_attr(all(feature = "widget", windows), path = "win32.rs")]
#[cfg_attr(all(feature = "widget", target_arch = "wasm32"), path = "web.rs")]
#[cfg_attr(all(feature = "widget", target_os = "macos"), path = "appkit.rs")]
mod view;

/// What an application draws with.
#[cfg(feature = "nativane")]
mod pen;
#[cfg(feature = "nativane")]
pub use nativane::{Rect, untyped::Size};
#[cfg(feature = "nativane")]
pub use pen::{Brush, Color, Paint, Pen, canvas};

/// So that the code for agents compiles.
#[cfg(all(doctest, feature = "nativane"))]
#[doc = include_str!("../skills/nativane-canvas/making.md")]
struct Making;
