//! Nativane's API spec: its model, its validation and the code generators.
//!
//! [`Spec::parse`] is the only way from text to a model, so a `Spec` obtained
//! from it is valid and generators need not check it again.

mod error;
mod model;
mod parse;
mod rust;
pub mod rust_binding;
pub mod rust_core;

pub use error::SpecError;
pub use model::{
    Capability, Children, Default, Enum, EnumValue, Event, Group, Kind, KindEvent, Payload,
    Property, Spec, Type,
};
