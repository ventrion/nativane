//! What is special to Windows, through the public interface and with real windows.
//! The rest is in the conformance suite.
#![cfg(windows)]
#![allow(clippy::expect_used, clippy::unwrap_used, unsafe_code)]

mod checkbox;
mod dialog;
mod input;
mod layout;
mod lifecycle;
mod looks;
mod native_host;
mod resize;
mod select;
mod slider;
mod support;
mod text_input;
mod toggle;
mod user;
