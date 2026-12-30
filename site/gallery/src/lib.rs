//! What the website shows of each kind of widget: the interfaces, the states in
//! which their pictures are taken, and where a platform has no picture and why.
//!
//! `tests/catalogue.rs` compares this with `spec/nativane.toml`.

mod catalogue;
mod scenes;

pub use catalogue::*;
pub use scenes::build;
