//! The portable part of Veyra. It has no OS, GUI or browser dependency.

mod generated;
mod value;

pub use generated::*;
pub use value::{Insets, InvalidValue, Length, NodeId, Rect, Size, Value, ValueType};
