//! What the handles of all widget kinds have in common.

use std::fmt;

use nativane_core::{Application, Event, EventKind, NodeId, PropertyId, UsageError, WidgetKind};

use crate::error::Call;
use crate::property::{FromValue, Property, Source};
use crate::ui::Ui;

/// A node of a known kind. Errors go to the [`Ui`].
#[doc(hidden)]
#[derive(Clone)]
pub struct Node {
    ui: Ui,
    kind: WidgetKind,
    /// `None` if it could not be made. That was reported, so whatever is done
    /// with it is not.
    id: Option<NodeId>,
}

impl fmt::Debug for Node {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.id {
            Some(id) => write!(f, "{}", id.to_u64()),
            None => f.write_str("not made"),
        }
    }
}

impl PartialEq for Node {
    fn eq(&self, other: &Node) -> bool {
        self.id == other.id && self.ui == other.ui
    }
}

impl Eq for Node {}

impl Node {
    pub(crate) fn new(ui: Ui, kind: WidgetKind, id: Option<NodeId>) -> Node {
        Node { ui, kind, id }
    }

    pub(crate) fn id(&self) -> Option<NodeId> {
        self.id
    }

    /// Does something with the node, and reports the error.
    #[track_caller]
    fn change(
        &self,
        method: &'static str,
        change: impl FnOnce(&Application, NodeId, Call) -> Result<(), UsageError>,
    ) {
        let call = self.ui.call(Some(self.kind), method);
        let Some(id) = self.id else {
            return;
        };
        let result = self.ui.upgrade().and_then(|app| change(&app, id, call));
        if let Err(error) = result {
            self.ui.report(call.error(error));
        }
    }

    #[track_caller]
    pub(crate) fn set(&self, property: PropertyId, value: Property) {
        self.change(property.name(), |app, id, call| match value.0 {
            Source::Value(value) => app.set(id, property, value?),
            Source::Signal(signal) => {
                if signal.app != *self.ui.app() {
                    return Err(UsageError::OtherApplication);
                }
                let (ui, mut read) = (self.ui.clone(), signal.read);
                app.bind(id, property, &[signal.id], move |_| {
                    let value = read()?;
                    let checked = value.and_then(|value| property.check(&value).map(|()| value));
                    checked
                        .map_err(|error| ui.report(call.error(error.into())))
                        .ok()
                })
            }
        });
    }

    /// Sets the handler of an event without a value.
    #[track_caller]
    pub(crate) fn on<R: Outcome>(
        &self,
        event: EventKind,
        method: &'static str,
        mut handler: impl FnMut() -> R + 'static,
    ) {
        self.handle(event, method, move |_| handler().into_result());
    }

    /// Sets the handler of an event with a value.
    #[track_caller]
    pub(crate) fn on_value<T: FromValue, R: Outcome>(
        &self,
        event: EventKind,
        method: &'static str,
        mut handler: impl FnMut(T) -> R + 'static,
    ) {
        self.handle(event, method, move |event| {
            // Always there: the type comes from the spec, as does the check
            // of the core.
            match event.value.clone().and_then(T::from_value) {
                Some(value) => handler(value).into_result(),
                None => Ok(()),
            }
        });
    }

    #[track_caller]
    fn handle(
        &self,
        event: EventKind,
        method: &'static str,
        mut handler: impl FnMut(&Event) -> Result<(), UsageError> + 'static,
    ) {
        self.change(method, |app, id, call| {
            let ui = self.ui.clone();
            app.set_handler(id, event, move |event| {
                if let Err(error) = handler(event) {
                    ui.report(call.error(error));
                }
            })
        });
    }

    #[track_caller]
    pub(crate) fn insert(&self, method: &'static str, child: &Node, index: Option<usize>) {
        let Some(child_id) = child.id else {
            return;
        };
        self.change(method, |app, id, _| {
            if child.ui != self.ui {
                return Err(UsageError::OtherApplication);
            }
            match index {
                Some(index) => app.insert(id, child_id, index),
                None => app.append(id, child_id),
            }
        });
    }

    #[track_caller]
    pub(crate) fn clear(&self) {
        self.change("clear", |app, id, _| {
            for child in app.children(id)? {
                // Dropping the handlers of one may have destroyed another.
                let _ = app.destroy(child);
            }
            Ok(())
        });
    }

    #[track_caller]
    pub(crate) fn focus(&self) {
        self.change("focus", |app, id, _| app.focus(id));
    }

    #[track_caller]
    pub(crate) fn close(&self) {
        self.change("close", |app, id, _| app.close(id));
    }

    #[track_caller]
    pub(crate) fn detach(&self) {
        self.change("detach", |app, id, _| app.detach(id));
    }

    #[track_caller]
    pub(crate) fn destroy(&self) {
        self.change("destroy", |app, id, _| app.destroy(id));
    }
}

/// A node that can be in another one: every kind but a
/// [`Window`](crate::Window).
///
/// A function that makes a part of an interface returns `impl Child`, or the
/// kind itself if its caller goes on with it.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be the child of a node",
    label = "not a node that can be in another one",
    note = "a child is made by a method of `Ui`, such as `ui.label()`; a `Window` is never a child",
    note = "use `child` for one node and `children` for several of the same kind"
)]
pub trait Child {
    #[doc(hidden)]
    fn node(&self) -> &Node;
}

impl<C: Child> Child for &C {
    fn node(&self) -> &Node {
        (*self).node()
    }
}

/// What a handler may return: nothing, the result of a call such as
/// [`State::set`](crate::State::set), or a node, which is ignored so that a
/// handler can be a single call.
///
/// An error that a handler returns goes where all errors go, see
/// [`Error`](crate::Error).
#[diagnostic::on_unimplemented(
    message = "a handler cannot return `{Self}`",
    label = "returns `{Self}`",
    note = "a handler returns nothing or `Result<(), UsageError>`, as `State::set` does",
    note = "end the handler with `;`, and handle errors of the application inside, for example by showing them in a label"
)]
pub trait Outcome: Sized {
    #[doc(hidden)]
    fn into_result(self) -> Result<(), UsageError> {
        Ok(())
    }
}

impl Outcome for () {}

impl Outcome for Result<(), UsageError> {
    fn into_result(self) -> Result<(), UsageError> {
        self
    }
}
