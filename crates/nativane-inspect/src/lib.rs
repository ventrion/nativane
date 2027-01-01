//! Lets another program, such as a coding agent, inspect and operate a running
//! Nativane application: section 7 of the architecture document.
//!
//! - [`protocol`] has the messages. Their JSON Schema is
//!   `docs/inspection.schema.json`.
//! - [`Handling`] carries out a request in the application. It needs no
//!   transport and works in a browser too.
//! - [`start`] serves the application on a Unix socket, if the environment
//!   variable `NATIVANE_INSPECT` is `1`.
//! - [`client`] finds running applications and talks to them.
//!
//! The first two belong to the application, which needs the feature
//! `application`, on by default. A pure client turns it off and does not depend
//! on the core.
//!
//! Inspection gives full control of the application to whoever reaches it.

#[cfg(feature = "application")]
mod handle;
#[cfg(feature = "application")]
mod host_input;
#[cfg(feature = "application")]
mod issues;
pub mod limits;
pub mod protocol;
#[cfg(feature = "application")]
mod snapshot;
#[cfg(any(unix, windows))]
mod socket;

#[cfg(feature = "application")]
pub use handle::{Handled, Handling, Progress, Waiting};
#[cfg(any(unix, windows))]
pub use socket::client;
#[cfg(any(unix, windows))]
pub use socket::directory::{Directory, DirectoryError};
#[cfg(all(any(unix, windows), feature = "application"))]
pub use socket::server::{Server, StartError, start};

/// The environment variable that turns inspection on. Its value must be `1`.
pub const VARIABLE: &str = "NATIVANE_INSPECT";
