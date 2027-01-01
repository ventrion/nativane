//! Nativane's API spec: its model, its validation and the code generators.
//!
//! [`Spec::parse`] is the only way from text to a model, so a `Spec` obtained
//! from it is valid and generators need not check it again.

pub mod blood;
pub mod blood_every;
pub mod c_abi;
pub mod c_header;
pub mod c_tests;
pub mod cpp;
pub mod cpp_every;
pub mod csharp;
pub mod csharp_every;
mod error;
pub mod extension;
pub mod go;
pub mod go_every;
pub mod guides;
mod model;
pub mod notes;
pub mod own_control;
mod parse;
pub mod python;
pub mod python_every;
pub mod reference;
mod rust;
pub mod rust_binding;
pub mod rust_core;
pub mod rust_every;
pub mod rust_ffi;
pub mod samples;
pub mod typescript;
pub mod typescript_every;
mod write;

pub use error::SpecError;
pub use model::{
    AbiVersion, BACKENDS, Capability, Children, Default, Enum, EnumValue, Event, Group, Kind,
    KindEvent, Payload, Property, Spec, Type,
};
pub use write::{WriteError, update, update_generated};
