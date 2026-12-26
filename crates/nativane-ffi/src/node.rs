//! What a node of a kind can do: one function for each type of a value.

use std::rc::Rc;

use nativane_core::{Event, EventKind, Insets, Length, NodeId, PropertyId, Value, WidgetKind};

use crate::application::{self, App};
use crate::callback::{BoolEventFn, Callback, EventFn, StringEventFn};
use crate::error::{Failure, Outcome};
use crate::generated::{enum_value, status};
use crate::handle;
use crate::text::Text;

/// `NVA_AUTO`
const AUTO: f64 = -1.0;

/// Does something with a node, and tells its application of an error.
pub(crate) fn with_node<T>(
    handle: u64,
    call: impl FnOnce(&App, NodeId) -> Outcome<T>,
) -> Outcome<T> {
    let (number, node) = handle::to_node(handle)?;
    let app = application::find(number)?;
    call(&app, node).map_err(|failure| failure.of(&app))
}

/// The same with a node of one kind.
fn with_kind(
    kind: WidgetKind,
    handle: u64,
    call: impl FnOnce(&App, NodeId) -> Outcome<()>,
) -> Outcome<()> {
    with_node(handle, |app, node| {
        let found = app.core.kind(node)?;
        if found != kind {
            let message = format!("the node is a {}, not a {}", found.name(), kind.name());
            return Err(Failure::new(status::KIND, message));
        }
        call(app, node)
    })
}

pub(crate) fn create(app: u64, kind: WidgetKind) -> Outcome<u64> {
    let app: Rc<App> = application::find(handle::to_application(app)?)?;
    match app.core.create(kind) {
        Ok(node) => Ok(handle::from_node(app.number, node)),
        Err(error) => Err(Failure::from(error).of(&app)),
    }
}

fn set(
    kind: WidgetKind,
    property: PropertyId,
    node: u64,
    value: impl FnOnce() -> Outcome<Value>,
) -> Outcome<()> {
    with_kind(kind, node, |app, node| {
        Ok(app.core.set(node, property, value()?)?)
    })
}

pub(crate) fn set_bool(
    kind: WidgetKind,
    property: PropertyId,
    node: u64,
    value: i32,
) -> Outcome<()> {
    set(kind, property, node, || Ok((value != 0).into()))
}

pub(crate) fn set_f64(
    kind: WidgetKind,
    property: PropertyId,
    node: u64,
    value: f64,
) -> Outcome<()> {
    set(kind, property, node, || Ok(value.into()))
}

pub(crate) fn set_string(
    kind: WidgetKind,
    property: PropertyId,
    node: u64,
    value: Text,
) -> Outcome<()> {
    set(kind, property, node, || Ok(value.read()?.into()))
}

pub(crate) fn set_length(
    kind: WidgetKind,
    property: PropertyId,
    node: u64,
    value: f64,
) -> Outcome<()> {
    set(kind, property, node, || match value {
        // Exactly this number, which is no result of a calculation.
        value if value == AUTO => Ok(Length::AUTO.into()),
        value => Ok(Length::px(value)?.into()),
    })
}

pub(crate) fn set_insets(
    kind: WidgetKind,
    property: PropertyId,
    node: u64,
    top: f64,
    right: f64,
    bottom: f64,
    left: f64,
) -> Outcome<()> {
    set(kind, property, node, || {
        Ok(Insets::new(top, right, bottom, left)?.into())
    })
}

pub(crate) fn set_enum(
    kind: WidgetKind,
    property: PropertyId,
    node: u64,
    value: i32,
) -> Outcome<()> {
    set(kind, property, node, || match enum_value(value) {
        Some(value) => Ok(value),
        None => {
            let message = format!("property \"{}\" has no value {value}", property.name());
            Err(Failure::new(status::VALUE, message))
        }
    })
}

/// Sets a handler, or takes the present one away if it is NULL.
fn handle<F: Copy + 'static>(
    kind: WidgetKind,
    event: EventKind,
    node: u64,
    handler: Callback<F>,
    call: impl Fn(F, *mut std::ffi::c_void, &Event) + 'static,
) -> Outcome<()> {
    with_kind(kind, node, |app, node| {
        if handler.is_null() {
            return Ok(app.core.remove_handler(node, event)?);
        }
        let handler =
            move |event: &Event| handler.call(|function, data| call(function, data, event));
        Ok(app.core.set_handler(node, event, handler)?)
    })
}

pub(crate) fn on_event(
    kind: WidgetKind,
    event: EventKind,
    node: u64,
    handler: Callback<EventFn>,
) -> Outcome<()> {
    handle(kind, event, node, handler, move |function, data, _| {
        // SAFETY: a handler of this type takes these arguments.
        unsafe { function(data, node) };
    })
}

pub(crate) fn on_string(
    kind: WidgetKind,
    event: EventKind,
    node: u64,
    handler: Callback<StringEventFn>,
) -> Outcome<()> {
    handle(kind, event, node, handler, move |function, data, event| {
        // Always a string: the type comes from the spec, as does the check of
        // the core.
        if let Some(Value::String(value)) = &event.value {
            let with_nul = format!("{value}\0");
            // SAFETY: a handler of this type takes these arguments, and the
            // string lives until it has returned.
            unsafe { function(data, node, with_nul.as_ptr().cast(), value.len()) };
        }
    })
}

pub(crate) fn on_bool(
    kind: WidgetKind,
    event: EventKind,
    node: u64,
    handler: Callback<BoolEventFn>,
) -> Outcome<()> {
    handle(kind, event, node, handler, move |function, data, event| {
        // Always there, as above.
        if let Some(Value::Bool(value)) = event.value {
            // SAFETY: a handler of this type takes these arguments.
            unsafe { function(data, node, value.into()) };
        }
    })
}
