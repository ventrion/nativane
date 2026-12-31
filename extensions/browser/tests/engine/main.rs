//! What pages try with the engine of the platform: to get at the messages of the
//! application, out of the view, and at what the user has. All of them come from the test
//! or from its own server on the loopback address. The library is used as a binding uses
//! it, without Nativane. The engines run on the main thread only, so this is a program with
//! a harness of its own.
#![cfg_attr(
    not(all(feature = "widget", target_os = "linux")),
    allow(dead_code, unused_imports)
)]
#![allow(clippy::unwrap_used)]

#[cfg(target_os = "linux")]
#[path = "gtk.rs"]
mod desk;
mod server;

#[cfg(all(feature = "widget", target_os = "linux"))]
mod cases;

#[cfg(all(feature = "widget", target_os = "linux"))]
fn main() {
    cases::run();
}

#[cfg(not(all(feature = "widget", target_os = "linux")))]
fn main() {}
