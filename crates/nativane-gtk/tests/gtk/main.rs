//! The GTK backend through its public interface, with real windows on a
//! display. GTK runs on one thread: each test hands its body to it, and any
//! warning or critical message that GTK logs fails the test.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod appearance;
mod clipboard;
mod context_menu;
mod dialog;
mod direction;
mod drawing;
mod embedded;
mod files;
mod focus;
#[cfg(feature = "host-input")]
mod host_input;
mod image;
mod input;
mod input_method;
mod layout;
mod lifecycle;
mod list;
mod menu;
mod message;
mod native_host;
mod radio;
mod resize;
mod scrolling;
mod select;
mod slider;
mod support;
mod tab_goes_on;
mod table;
mod tabs;
mod text_area;
mod toggle;
mod x11;
