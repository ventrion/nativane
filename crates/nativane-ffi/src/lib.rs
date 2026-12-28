//! The C ABI of Nativane: section 8 of the architecture document, whose reasons
//! are in ADR 0011. The header is `include/nativane.h`.
//!
//! The exported functions are generated from the API spec. Each one names itself
//! and hands its arguments to a function of [`by_hand`], [`node`], `gtk`, `win32`
//! or `appkit`, through [`error::export`], which turns the result into a status and
//! lets no panic out.
//!
//! This is the one crate for unsafe code besides the backends. It is in the
//! generated functions, which take the word of the caller for pointers, and where
//! these are used: [`callback`] and its callers, [`text`], [`signal`], `gtk`,
//! `win32` and `appkit`.

#![allow(unsafe_code)]
#![deny(clippy::undocumented_unsafe_blocks)]

#[cfg(all(target_os = "macos", feature = "appkit"))]
mod appkit;
mod application;
mod by_hand;
mod callback;
mod error;
mod generated;
#[cfg(all(target_os = "linux", feature = "gtk"))]
mod gtk;
mod handle;
mod node;
mod platform;
mod records;
mod signal;
#[cfg(feature = "test-support")]
mod test_support;
mod text;
mod value;
#[cfg(all(windows, feature = "win32"))]
mod win32;
