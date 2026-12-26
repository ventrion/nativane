//! Nativane for applications written in Rust: the API of [`nativane_core`], and on
//! top of it signals that hold values.

mod signal;

pub use nativane_core::*;
pub use signal::{Signal, State};
