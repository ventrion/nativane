//! A counter, built with the core's API.
//!
//! `scripts/check.sh web` builds it; load `counter.js` in a page to see it.

use std::cell::Cell;
use std::error::Error;
use std::rc::Rc;

use nativane_core::{
    Align, Application, EventKind, Insets, Length, PropertyId, UsageError, Value, WidgetKind,
};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(start)]
fn start() -> Result<(), JsError> {
    nativane_web::mount(None, build)?;
    Ok(())
}

fn build(app: &Application) -> Result<(), Box<dyn Error>> {
    let window = app.create(WidgetKind::Window)?;
    app.set(window, PropertyId::Title, "Counter")?;

    let column = app.create(WidgetKind::Column)?;
    app.set(column, PropertyId::Padding, Insets::uniform(16.0)?)?;
    app.set(column, PropertyId::Gap, 12.0)?;
    app.set(column, PropertyId::Align, Align::Start)?;
    app.append(window, column)?;

    let count = app.create(WidgetKind::Label)?;
    app.set(count, PropertyId::Text, "Count: 0")?;
    app.append(column, count)?;

    let row = app.create(WidgetKind::Row)?;
    app.set(row, PropertyId::Gap, 8.0)?;
    app.set(row, PropertyId::Align, Align::Center)?;
    app.append(column, row)?;

    let value = Rc::new(Cell::new(0_i64));
    let step = app.create(WidgetKind::TextInput)?;
    app.set(step, PropertyId::Value, "1")?;
    app.set(step, PropertyId::AccessibleLabel, "Step")?;
    app.set(step, PropertyId::Width, Length::px(64.0)?)?;
    app.append(row, step)?;

    for (text, sign) in [("Subtract", -1), ("Add", 1)] {
        let button = app.create(WidgetKind::Button)?;
        app.set(button, PropertyId::Text, text)?;
        app.append(row, button)?;
        let (app_in_handler, value) = (app.clone(), Rc::clone(&value));
        app.set_handler(button, EventKind::Click, move |_| {
            let step = match app_in_handler.property(step, PropertyId::Value) {
                Ok(Value::String(step)) => step.trim().parse().unwrap_or(0),
                _ => 0_i64,
            };
            value.set(value.get().saturating_add(step.saturating_mul(sign)));
            let text = format!("Count: {}", value.get());
            report(app_in_handler.set(count, PropertyId::Text, text));
        })?;
    }

    let reset = app.create(WidgetKind::Checkbox)?;
    app.set(reset, PropertyId::Text, "Lock the step")?;
    app.append(column, reset)?;
    let app_in_handler = app.clone();
    app.set_handler(reset, EventKind::Change, move |event| {
        let locked = event.value == Some(Value::Bool(true));
        report(app_in_handler.set(step, PropertyId::Enabled, !locked));
    })?;
    Ok(())
}

/// The nodes live as long as their handlers, so this does not happen.
fn report(result: Result<(), UsageError>) {
    if let Err(error) = result {
        web_sys::console::error_1(&error.to_string().into());
    }
}
