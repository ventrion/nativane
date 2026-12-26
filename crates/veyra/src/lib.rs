//! Veyra for applications written in Rust: the API of [`veyra_core`], and on
//! top of it signals that hold values.

mod signal;

pub use signal::{Signal, State};
pub use veyra_core::*;
