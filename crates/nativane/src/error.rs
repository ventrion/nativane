//! Where a wrong call was made, and why it was wrong.

use std::fmt;
use std::panic::Location;

use nativane_core::{UsageError, WidgetKind};

/// A call that the application may not make. It changed nothing.
///
/// Methods that change a node do not return errors, so that an interface can
/// be written without a `?` in every line. The errors surface in one place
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
#[error("{location}: {place}: {source}", place = Place(*kind, method))]
#[non_exhaustive]
pub struct Error {
    /// The kind of the node, or `None` for a method of [`Ui`](crate::Ui).
    pub kind: Option<WidgetKind>,
    /// The method. A property has the method of its name. An error in a later
    /// value of a signal, or one that a handler returns, has the method that
    /// was given the signal or the handler.
    pub method: &'static str,
    /// Where the application calls the method.
    pub location: &'static Location<'static>,
    /// What is wrong.
    pub source: UsageError,
}

struct Place(Option<WidgetKind>, &'static str);

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let receiver = self.0.map_or("Ui", WidgetKind::name);
        write!(f, "{receiver}.{}", self.1)
    }
}

/// A call under way, to name in its error.
#[derive(Clone, Copy)]
pub(crate) struct Call {
    pub kind: Option<WidgetKind>,
    pub method: &'static str,
    pub location: &'static Location<'static>,
}

impl Call {
    pub fn error(self, source: UsageError) -> Error {
        Error {
            kind: self.kind,
            method: self.method,
            location: self.location,
            source,
        }
    }
}
