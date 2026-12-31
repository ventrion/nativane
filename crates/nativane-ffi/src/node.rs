//! What a node of a kind can do: one function for each type of a value.

use nativane_core::{Event, EventKind, Insets, Length, NodeId, PropertyId, Value, WidgetKind};

use crate::application::{self, App};
use crate::callback::{
    BoolEventFn, Callback, EventFn, F64EventFn, StringEventFn, StringsEventFn, ValueFn,
};
use crate::error::{Failure, Outcome};
use crate::generated::{enum_value, status};
use crate::handle;
use crate::signal::Signals;
use crate::text::{Data, Pointers, Text, Texts};
use crate::value;

/// `NVA_AUTO`
const AUTO: f64 = -1e300;

/// Does something with a node.
pub(crate) fn with_node<T>(
    handle: u64,
    call: impl FnOnce(&App, NodeId) -> Outcome<T>,
) -> Outcome<T> {
    let (app, node) = application::of_node(handle)?;
    call(&app, node)
}

/// The node of a handle that has to belong to this application.
pub(crate) fn same_application(app: &App, handle: u64) -> Outcome<NodeId> {
    let (number, node) = handle::to_node(handle)?;
    app.check_owns(number)?;
    Ok(node)
}

/// The same with a node of one kind.
pub(crate) fn with_kind(
    kind: WidgetKind,
    handle: u64,
    call: impl FnOnce(&App, NodeId) -> Outcome<()>,
) -> Outcome<()> {
    with_node(handle, |app, node| {
        let found = app.core.kind(node)?;
        if found != kind {
            let message = format!(
                "the node is {}, not {}",
                found.with_article(),
                kind.with_article()
            );
            return Err(Failure::new(status::KIND, message));
        }
        call(app, node)
    })
}

pub(crate) fn create(app: u64, kind: WidgetKind) -> Outcome<u64> {
    let app = application::of_handle(app)?;
    Ok(handle::from_node(app.number, app.core.create(kind)?))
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

pub(crate) fn set_strings(
    kind: WidgetKind,
    property: PropertyId,
    node: u64,
    texts: Texts,
) -> Outcome<()> {
    set(kind, property, node, || Ok(texts.read()?.into()))
}

pub(crate) fn set_bytes(
    kind: WidgetKind,
    property: PropertyId,
    node: u64,
    data: Data,
) -> Outcome<()> {
    set(kind, property, node, || Ok(data.read()?.into()))
}

/// The value is another node, of the same application.
pub(crate) fn set_node(
    kind: WidgetKind,
    property: PropertyId,
    node: u64,
    other: u64,
) -> Outcome<()> {
    with_kind(kind, node, |app, node| {
        let other = same_application(app, other)?;
        Ok(app.core.set(node, property, Value::Node(Some(other)))?)
    })
}

pub(crate) fn set_length(
    kind: WidgetKind,
    property: PropertyId,
    node: u64,
    value: f64,
) -> Outcome<()> {
    set(kind, property, node, || length(value))
}

pub(crate) fn length(value: f64) -> Outcome<Value> {
    match value {
        // Exactly this number, which is no result of a calculation.
        value if value == AUTO => Ok(Length::AUTO.into()),
        value => Ok(Length::px(value)?.into()),
    }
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
    set(kind, property, node, || code(property, value))
}

pub(crate) fn code(property: PropertyId, value: i32) -> Outcome<Value> {
    enum_value(value).ok_or_else(|| {
        let message = format!("property \"{}\" has no value {value}", property.name());
        Failure::new(status::VALUE, message)
    })
}

/// Has a property follow signals. As with the binding for Rust, a callback that
/// fails, also the first time, leaves the property as it is and stays bound.
pub(crate) fn bind(
    kind: WidgetKind,
    property: PropertyId,
    node: u64,
    signals: Signals,
    value: Callback<ValueFn>,
) -> Outcome<()> {
    with_kind(kind, node, |app, node| {
        let signals = signals.read(app)?;
        value.check("value")?;
        let application = app.number;
        let compute = move |_: &_| value::compute(application, property, &value);
        Ok(app.core.bind(node, property, &signals, compute)?)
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

pub(crate) fn on_strings(
    kind: WidgetKind,
    event: EventKind,
    node: u64,
    handler: Callback<StringsEventFn>,
) -> Outcome<()> {
    handle(kind, event, node, handler, move |function, data, event| {
        // Always there, as above.
        if let Some(Value::Strings(texts)) = &event.value {
            let texts = Pointers::new(texts);
            let (starts, lengths) = (texts.starts.as_ptr(), texts.lengths.as_ptr());
            // SAFETY: a handler of this type takes these arguments, and the
            // list lives until it has returned.
            unsafe { function(data, node, starts, lengths, texts.starts.len()) };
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

pub(crate) fn on_f64(
    kind: WidgetKind,
    event: EventKind,
    node: u64,
    handler: Callback<F64EventFn>,
) -> Outcome<()> {
    handle(kind, event, node, handler, move |function, data, event| {
        // Always there, as above.
        if let Some(Value::F64(value)) = event.value {
            // SAFETY: a handler of this type takes these arguments.
            unsafe { function(data, node, value) };
        }
    })
}
