//! How a value gets out of a callback: that of a bound property, or one for the texts
//! of records. As in `by_hand`, the exported functions have the same names.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;

use nativane_core::{Insets, PropertyId, Value, ValueType};

use crate::application;
use crate::callback::{Callback, ValueFn};
use crate::error::{Failure, Outcome};
use crate::generated::status;
use crate::handle::{self, MAX_VALUE};
use crate::node::{code, length};
use crate::text::{Data, Text, Texts};

/// What a callback is asked for.
#[derive(Clone, Copy)]
enum Wanted {
    Of(PropertyId),
    /// So many texts of records.
    Texts(usize),
}

/// Where a callback that is running puts its value.
struct Slot {
    handle: u64,
    wanted: Wanted,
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
    // SAFETY: a function of this type takes these arguments.
    let call = |function: ValueFn, data, out| unsafe { function(data, out) };
    ask(application, Wanted::Of(property), callback, call)
}

/// Asks the program for so many texts. Empty if it has passed none, or has failed,
/// which the application is told.
pub(crate) fn texts<F: Copy>(
    application: u32,
    count: usize,
    callback: &Callback<F>,
    call: impl FnOnce(F, *mut c_void, u64),
) -> Vec<String> {
    match ask(application, Wanted::Texts(count), callback, call) {
        Some(Value::Strings(texts)) => texts.to_vec(),
        _ => Vec::new(),
    }
}

/// `call` gets the handle for the value.
fn ask<F: Copy>(
    application: u32,
    wanted: Wanted,
    callback: &Callback<F>,
    call: impl FnOnce(F, *mut c_void, u64),
) -> Option<Value> {
    // It starts again after 2^44, when nobody has the first ones any more.
    let count = COUNT.get() % MAX_VALUE + 1;
    COUNT.set(count);
    let handle = handle::from_value(application, count);
    let slot = Slot {
        handle,
        wanted,
        value: None,
    };
    SLOTS.with_borrow_mut(|slots| slots.push(slot));
    let result = callback.ask(|function, data| call(function, data, handle));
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
    make: impl FnOnce(Option<PropertyId>) -> Outcome<Value>,
) -> Outcome<()> {
    application::find(handle::to_value(out)?)?;
    let wanted = SLOTS.with_borrow(|slots| {
        let slot = slots.iter().find(|slot| slot.handle == out);
        slot.map(|slot| slot.wanted)
    });
    let wanted = wanted.ok_or_else(|| {
        let message = "the callback that was given the value has returned";
        Failure::new(status::HANDLE, message)
    })?;
    let (property, ty) = match wanted {
        Wanted::Of(property) => (Some(property), property.value_type()),
        Wanted::Texts(_) => (None, ValueType::Strings),
    };
    if !fits(ty) {
        let name = property.map(|property| format!("property \"{}\" takes", property.name()));
        let name = name.unwrap_or("the callback for records passes".to_owned());
        let message = format!("{name} {ty:?}, which another function is for");
        return Err(Failure::new(status::KIND, message));
    }
    let value = make(property)?;
    match (wanted, &value) {
        (Wanted::Of(property), value) => property.check(value)?,
        (Wanted::Texts(count), Value::Strings(texts)) if texts.len() != count => {
            let message = format!("{count} texts are asked for, not {}", texts.len());
            return Err(Failure::new(status::VALUE, message));
        }
        (Wanted::Texts(_), _) => {}
    }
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

pub(crate) fn value_set_bytes(out: u64, data: Data) -> Outcome<()> {
    set(
        out,
        |ty| ty == ValueType::Bytes,
        |_| Ok(data.read()?.into()),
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
    // An enum is always of a property.
    set(out, is_enum, |property| match property {
        Some(property) => code(property, value),
        None => Err(Failure::new(status::KIND, "the value is no enum")),
    })
}
