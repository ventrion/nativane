//! A counter, written against the core's API.
//!
//! In the check container: `cargo run -p nativane-gtk --example counter`.

use std::cell::Cell;
use std::error::Error;

use nativane_core::{
    Align, Application, EventKind, Insets, Justify, NodeId, PropertyId, UsageError, Value,
    WidgetKind,
};

fn main() -> Result<(), nativane_gtk::RunError> {
    nativane_gtk::run("dev.nativane.Counter", |app| build(app).map(drop))
}

/// Builds the window and returns it.
fn build(app: &Application) -> Result<NodeId, Box<dyn Error>> {
    let window = app.create(WidgetKind::Window)?;
    app.set(window, PropertyId::Title, "Counter")?;
    app.set(window, PropertyId::Width, nativane_core::Length::px(280.0)?)?;
    let column = add(app, window, WidgetKind::Column)?;
    app.set(
        column,
        PropertyId::Padding,
        Value::Insets(Insets::uniform(16.0)?),
    )?;
    app.set(column, PropertyId::Gap, 12.0)?;
    app.set(column, PropertyId::Align, Align::Stretch)?;

    let count = add(app, column, WidgetKind::Label)?;
    app.set(count, PropertyId::Text, "Count: 0")?;

    let row = add(app, column, WidgetKind::Row)?;
    app.set(row, PropertyId::Gap, 8.0)?;
    app.set(row, PropertyId::Justify, Justify::End)?;
    let reset = add(app, row, WidgetKind::Button)?;
    app.set(reset, PropertyId::Text, "Reset")?;
    let increment = add(app, row, WidgetKind::Button)?;
    app.set(increment, PropertyId::Text, "Increment")?;

    let value = std::rc::Rc::new(Cell::new(0_u64));
    for (button, step) in [(increment, true), (reset, false)] {
        let value = value.clone();
        // A handler must not keep its application alive.
        let weak = app.downgrade();
        app.set_handler(button, EventKind::Click, move |_| {
            value.set(if step { value.get() + 1 } else { 0 });
            if let Some(app) = weak.upgrade() {
                // Fails only if the label is gone, and then there is nothing
                // to show.
                let _ = app.set(count, PropertyId::Text, format!("Count: {}", value.get()));
            }
        })?;
    }
    Ok(window)
}

/// A new node at the end of `parent`.
fn add(app: &Application, parent: NodeId, kind: WidgetKind) -> Result<NodeId, UsageError> {
    let node = app.create(kind)?;
    app.append(parent, node)?;
    Ok(node)
}
