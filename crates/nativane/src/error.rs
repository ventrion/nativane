//! Where a wrong call was made, and why it was wrong.

use std::panic::Location;

use nativane_core::UsageError;

/// A call that the application may not make. It changed nothing.
///
/// The methods of nodes and signals do not return errors, so that an interface
/// can be written without a `?` in every line. The errors surface in one place
/// instead: [`App::run`](crate::App::run) returns those made while the
/// interface is built, and the handler of
/// [`App::on_error`](crate::App::on_error) gets the later ones.
///
/// It reads like this:
///
/// ```text
/// src/main.rs:12:18: Row.gap: property "gap" takes numbers >= 0, not -8
/// ```
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
#[error("{location}: {receiver}.{method}: {source}")]
#[non_exhaustive]
pub struct Error {
    /// The type whose method it is: the name of a widget kind, `Ui`, `State`,
    /// `Signal` or `Records`.
    pub receiver: &'static str,
    /// The method. A property has the method of its name. An error in a later
    /// value of a signal has the method that was given the signal.
    pub method: &'static str,
    /// Where the application calls the method.
    pub location: &'static Location<'static>,
    /// What is wrong.
    pub source: UsageError,
}

/// A call under way, to name in its error.
#[derive(Clone, Copy)]
pub(crate) struct Call {
    pub receiver: &'static str,
    pub method: &'static str,
    pub location: &'static Location<'static>,
}

impl Call {
    pub fn error(self, source: UsageError) -> Error {
        Error {
            receiver: self.receiver,
            method: self.method,
            location: self.location,
            source,
        }
    }
}
