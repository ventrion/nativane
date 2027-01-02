//! The tests that change a setting of the session: a contrast theme, dark
//! applications, how windows are dragged. Windows announces some of that late, so
//! they are a program of their own, which cargo runs after `win32`, as its name
//! comes after that one.
#![cfg(windows)]
#![allow(clippy::expect_used, clippy::unwrap_used, unsafe_code)]

#[path = "../common/mod.rs"]
mod common;
use common::{support, user};

mod dialog;
mod embedded;
#[cfg(feature = "host-input")]
mod host_input;
mod image;
mod list;
mod looks;
mod menu;
mod message;
mod radio_group;
mod resize;
mod scrolling;
mod select;
mod settings;
mod slider;
mod table;
mod tabs;
mod text_area;
mod toggle;
