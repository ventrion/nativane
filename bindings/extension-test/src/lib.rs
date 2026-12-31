//! The extension with which the bindings are tested, as a library in Rust: a stand-in without
//! a widget, or with the feature `gtk` one of GTK4. `nativane_extension_test.c` is the same in C.

mod generated;
pub use generated::*;

#[cfg(all(target_os = "linux", feature = "gtk"))]
#[path = "gtk.rs"]
pub mod platform;
#[cfg(not(all(target_os = "linux", feature = "gtk")))]
#[path = "stand_in.rs"]
#[allow(missing_docs)]
pub mod platform;
