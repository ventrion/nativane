//! The awkward description of an extension in `extension.toml`: what is generated from it for
//! Rust has to compile.

mod generated;
pub use generated::*;

#[allow(missing_docs)]
pub mod platform;
