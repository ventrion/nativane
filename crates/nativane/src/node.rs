//! What the handles of all widget kinds have in common.

use std::fmt;

use nativane_core::{Application, Event, EventKind, NodeId, PropertyId, UsageError, WidgetKind};

use crate::error::Call;
use crate::property::{FromValue, Property, Source};
use crate::ui::{Ui, column_clicks};

/// A node of a known kind. Errors go to the [`Ui`].
#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct Node {
    ui: Ui,
    /// The type of the handle, for errors.
    name: &'static str,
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
        Node::named(ui, kind.name(), id)
    }

    /// One whose handle is of a type of its own, that of an extension.
    pub(crate) fn named(ui: Ui, name: &'static str, id: Option<NodeId>) -> Node {
        Node { ui, name, id }
    }

    pub(crate) fn id(&self) -> Option<NodeId> {
        self.id
    }

    pub(crate) fn ui(&self) -> Ui {
        self.ui
    }

    /// Does something with the node, and reports the error.
    #[track_caller]
    pub(crate) fn change(
        &self,
        method: &'static str,
        change: impl FnOnce(&Application, NodeId, Call) -> Result<(), UsageError>,
    ) {
        let call = self.ui.call(self.name, method);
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
        if let Source::Signal(signal) = &value.0
            && signal.id.is_none()
            && self.ui.application().is_none()
        {
            // The signal was refused for the same reason, and reported.
            return;
        }
        self.change(property.name(), |app, id, call| match value.0 {
            Source::Value(value) => app.set(id, property, value?),
            Source::Signal(signal) => {
                if signal.id.is_some() && signal.ui != self.ui {
                    return Err(UsageError::OtherApplication);
                }
                let (ui, mut read) = (self.ui, signal.read);
                app.bind(id, property, signal.id.as_slice(), move |_| {
                    let value = read()?;
                    let checked = value.and_then(|value| property.check(&value).map(|()| value));
                    checked
                        .map_err(|error| ui.report(call.error(error.into())))
                        .ok()
                })
            }
        });
    }

    /// Sets a property whose value is another node.
    #[track_caller]
    pub(crate) fn refer(&self, property: PropertyId, other: &Node) {
        let of_this = other.ui == self.ui;
        // One that could not be made was reported.
        let Some(other) = other.id else {
            return;
        };
        self.change(property.name(), |app, id, _| match of_this {
            true => app.set(id, property, other),
            false => Err(UsageError::OtherApplication),
        });
    }

    /// Sets the handler of an event without a value.
    #[track_caller]
    pub(crate) fn on(
        &self,
        event: EventKind,
        method: &'static str,
        mut handler: impl FnMut() + 'static,
    ) {
        // The click on a header may sort records as well, which the column keeps.
        if self.name == WidgetKind::TableColumn.name() && event == EventKind::Click {
            let ui = self.ui;
            self.change(method, |app, id, _| {
                column_clicks(ui).hear(app, id, handler)
            });
            return;
        }
        self.handle(event, method, move |_| handler());
    }

    /// Sets the handler of an event with a value.
    #[track_caller]
    pub(crate) fn on_value<T: FromValue>(
        &self,
        event: EventKind,
        method: &'static str,
        mut handler: impl FnMut(T) + 'static,
    ) {
        self.handle(event, method, move |event| {
            // Always there: the type comes from the spec, as does the check
            // of the core.
            if let Some(value) = event.value.clone().and_then(T::from_value) {
                handler(value);
            }
        });
    }

    #[track_caller]
    fn handle(
        &self,
        event: EventKind,
        method: &'static str,
        handler: impl FnMut(&Event) + 'static,
    ) {
        self.change(method, |app, id, _| app.set_handler(id, event, handler));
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
        self.change("clear", |app, id, _| app.clear(id));
    }

    #[track_caller]
    pub(crate) fn focus(&self) {
        self.change("focus", |app, id, _| app.focus(id));
    }

    #[track_caller]
    pub(crate) fn scroll_into_view(&self) {
        self.change("scroll_into_view", |app, id, _| app.scroll_into_view(id));
    }

    #[track_caller]
    pub(crate) fn close(&self) {
        self.change("close", |app, id, _| app.close(id));
    }

    #[track_caller]
    pub(crate) fn open(&self, owner: &Node) {
        let of_this = owner.ui == self.ui;
        // One that could not be made was reported.
        let Some(owner) = owner.id else {
            return;
        };
        self.change("open", |app, id, _| match of_this {
            true => app.open(id, owner),
            false => Err(UsageError::OtherApplication),
        });
    }

    #[track_caller]
    pub(crate) fn context_menu(&self, menu: &Node) {
        let of_this = menu.ui == self.ui;
        // One that could not be made was reported.
        let Some(menu) = menu.id else {
            return;
        };
        self.change("context_menu", |app, id, _| match of_this {
            true => app.set_context_menu(id, Some(menu)),
            false => Err(UsageError::OtherApplication),
        });
    }

    #[track_caller]
    pub(crate) fn remove_context_menu(&self) {
        let remove = |app: &Application, id, _| app.set_context_menu(id, None);
        self.change("remove_context_menu", remove);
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

/// A node that can be in another one: every kind but [`Window`](crate::Window),
/// [`Dialog`](crate::Dialog) and [`Message`](crate::Message).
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

/// What a [`Dialog`](crate::Dialog) or a [`Message`](crate::Message) can be opened
/// over: a [`Window`](crate::Window) or a Dialog.
#[diagnostic::on_unimplemented(
    message = "nothing can be opened over `{Self}`",
    label = "this is not a Window or Dialog"
)]
pub trait Owner {
    #[doc(hidden)]
    fn window(&self) -> &Node;
}

impl<C: Child> Child for &C {
    fn node(&self) -> &Node {
        (*self).node()
    }
}
