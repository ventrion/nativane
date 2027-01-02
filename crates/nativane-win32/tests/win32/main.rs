//! What is special to Windows, through the public interface and with real windows.
//! The rest is in the conformance suite.
#![cfg(windows)]
#![allow(clippy::expect_used, clippy::unwrap_used, unsafe_code)]

#[path = "../common/mod.rs"]
mod common;
use common::{around, support, user};

mod checkbox;
mod clipboard;
mod context_menu;
mod dialog;
mod embedded;
mod embedded_tab;
mod files;
mod group_changes;
mod groups;
#[cfg(feature = "host-input")]
mod host_changes;
#[cfg(feature = "host-input")]
mod host_input;
#[cfg(feature = "host-input")]
mod host_loops;
#[cfg(feature = "host-input")]
mod host_person;
mod image;
mod input;
mod layout;
mod lifecycle;
mod list;
mod list_times;
mod looks;
mod menu;
mod message;
mod names;
mod native_host;
mod radio_group;
mod resize;
mod scrolling;
mod select;
mod slider;
mod tab_goes_on;
mod table;
mod tabs;
mod text_area;
mod text_input;
mod toggle;
