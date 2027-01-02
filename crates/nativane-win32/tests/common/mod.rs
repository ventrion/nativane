//! What the test programs share. Each uses a part of it.
#![allow(dead_code)]

pub mod around;
#[cfg(feature = "host-input")]
pub mod host_input;
pub mod layout;
pub mod list;
pub mod looks;
pub mod menu;
pub mod message;
pub mod radio;
pub mod resize;
pub mod scrolling;
pub mod select;
pub mod support;
pub mod table;
pub mod tabs;
pub mod text_area;
pub mod toggle;
pub mod user;
