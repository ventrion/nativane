//! How a value gets out of the callback of a bound property. As in `by_hand`, the
//! exported functions have the same names.

use std::cell::{Cell, RefCell};

use nativane_core::{Insets, PropertyId, Value, ValueType};

use crate::application;
use crate::callback::{Callback, ValueFn};
use crate::error::{Failure, Outcome};
use crate::generated::status;
use crate::handle::{self, MAX_VALUE};
use crate::node::{code, length};
use crate::text::{Text, Texts};

/// Where a callback that is running puts its value.
struct Slot {
    handle: u64,
    property: PropertyId,
    value: Option<Value>,
}

thread_local! {
    /// One for each callback that is running, one inside the other.
    static SLOTS: RefCell<Vec<Slot>> = const { RefCell::new(Vec::new()) };
    /// How many there have been.
    static COUNT: Cell<u64> = const { Cell::new(0) };
}

/// Asks the program for the value of a property. `None` if it has none, or has
/// failed, which the application is told.
pub(crate) fn compute(
    application: u32,
    property: PropertyId,
    callback: &Callback<ValueFn>,
) -> Option<Value> {
    // It starts again after 2^44, when nobody has the first ones any more.
    let count = COUNT.get() % MAX_VALUE + 1;
    COUNT.set(count);
    let handle = handle::from_value(application, count);
    let slot = Slot {
        handle,
        property,
        value: None,
    };
    SLOTS.with_borrow_mut(|slots| slots.push(slot));
    // SAFETY: a function of this type takes these arguments.
    let result = callback.ask(|function, data| unsafe { function(data, handle) });
    // Its own again: those of callbacks inside this one are gone.
    let slot = SLOTS.with_borrow_mut(Vec::pop);
    if let Some(Err(failure)) = result {
        callback.tell(failure);
        return None;
    }
    slot?.value
}

/// Checks a value and puts it into its slot. `fits` says whether the function is
/// for a type.
fn set(
    out: u64,
    fits: impl FnOnce(ValueType) -> bool,
    make: impl FnOnce(PropertyId) -> Outcome<Value>,
) -> Outcome<()> {
    application::find(handle::to_value(out)?)?;
    let property = SLOTS.with_borrow(|slots| {
        let slot = slots.iter().find(|slot| slot.handle == out);
        slot.map(|slot| slot.property)
    });
    let property = property.ok_or_else(|| {
        let message = "the callback that was given the value has returned";
        Failure::new(status::HANDLE, message)
    })?;
    let ty = property.value_type();
    if !fits(ty) {
        let name = property.name();
        let message = format!("property \"{name}\" takes {ty:?}, which another function is for");
        return Err(Failure::new(status::KIND, message));
    }
    let value = make(property)?;
    property.check(&value)?;
    SLOTS.with_borrow_mut(|slots| {
        if let Some(slot) = slots.iter_mut().find(|slot| slot.handle == out) {
            slot.value = Some(value);
        }
    });
    Ok(())
}

pub(crate) fn value_set_bool(out: u64, value: i32) -> Outcome<()> {
    set(out, |ty| ty == ValueType::Bool, |_| Ok((value != 0).into()))
}

pub(crate) fn value_set_f64(out: u64, value: f64) -> Outcome<()> {
    set(out, |ty| ty == ValueType::F64, |_| Ok(value.into()))
}

pub(crate) fn value_set_string(out: u64, value: Text) -> Outcome<()> {
    set(
        out,
        |ty| ty == ValueType::String,
        |_| Ok(value.read()?.into()),
    )
}

pub(crate) fn value_set_strings(out: u64, texts: Texts) -> Outcome<()> {
    set(
        out,
        |ty| ty == ValueType::Strings,
        |_| Ok(texts.read()?.into()),
    )
}

pub(crate) fn value_set_length(out: u64, value: f64) -> Outcome<()> {
    set(out, |ty| ty == ValueType::Length, |_| length(value))
}

pub(crate) fn value_set_insets(
    out: u64,
    top: f64,
    right: f64,
    bottom: f64,
    left: f64,
) -> Outcome<()> {
    set(
        out,
        |ty| ty == ValueType::Insets,
        |_| Ok(Insets::new(top, right, bottom, left)?.into()),
    )
}

pub(crate) fn value_set_enum(out: u64, value: i32) -> Outcome<()> {
    let is_enum = |ty| matches!(ty, ValueType::Enum(_));
    set(out, is_enum, |property| code(property, value))
}
