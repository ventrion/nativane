//! The user writes several lines, which have line feeds alone however they came, and
//! the size stays that of four lines.

use nativane::Ui;
use nativane::untyped::PropertyId;

use crate::{Driver, Log, Scenario};

pub const TEXT_AREA: Scenario = Scenario {
    name: "text_area",
    needs: &[],
    build,
    check,
};

fn build(ui: Ui) {
    let log = Log::new(ui);
    let notes = ui.state(String::from("a\r\nb"));
    let wraps = ui.state(true);
    let is_named = ui.state(true);
    let grows = ui.state(false);
    let area = ui
        .text_area()
        .id("notes")
        .accessible_label(
            is_named.map(|&is_named| String::from(if is_named { "Notes" } else { "" })),
        )
        .wrap(wraps)
        .grow(grows.map(|&grows| if grows { 1.0 } else { 0.0 }))
        .value(notes)
        .on_change(move |text| {
            // On one line of the log.
            log.event_with("notes", "change", text.replace('\n', "|"));
            // What the application makes of it may have any line breaks.
            notes.set(text.to_uppercase().replace('\n', "\r\n"));
        });
    let column = ui
        .column()
        .height(400)
        .child(ui.text_input().id("line").accessible_label("Line"))
        .child(area)
        .child(ui.button().id("wrap").text("Wrap").on_click(move || {
            log.event("wrap", "click");
            wraps.set(!wraps.get());
        }))
        .child(ui.button().id("grow").text("Grow").on_click(move || {
            log.event("grow", "click");
            grows.set(true);
        }))
        .child(ui.button().id("name").text("Name").on_click(move || {
            log.event("name", "click");
            is_named.set(!is_named.get());
        }))
        .child(
            ui.button()
                .id("go")
                .text("Go")
                .primary(true)
                .on_click(move || log.event("go", "click")),
        )
        .child(log.label());
    ui.window().id("main").child(column);
}

fn check(ui: &mut Driver) {
    ui.expect("notes", PropertyId::Value, "a\nb");
    ui.expect("notes", PropertyId::Wrap, true);
    ui.focus("notes", &[]);
    let is_natural = |ui: &mut Driver| {
        ui.expect_layout(|at| {
            at.equal("width of both", at.width("notes"), at.width("line"));
            at.at_least("four lines", at.height("notes"), at.height("line") * 1.5);
            at.equal("place of what is below", at.top("wrap"), at.bottom("notes"));
        });
    };
    is_natural(ui);

    // A control that has not got the value of the application would tell of no change.
    ui.set_value("notes", "", &["notes.change: "]);
    // Whatever the line breaks were, and what the application sets has them too.
    ui.set_value(
        "notes",
        "one\r\ntwo\rthree\n",
        &["notes.change: one|two|three|"],
    );
    ui.expect("notes", PropertyId::Value, "ONE\nTWO\nTHREE\n");
    ui.set_value(
        "notes",
        "one\r\ntwo\rthree\n",
        &["notes.change: one|two|three|"],
    );
    ui.set_value("notes", "ONE\r\nTWO\r\nTHREE\r\n", &[]);
    ui.set_value("notes", "", &["notes.change: "]);
    ui.expect("notes", PropertyId::Value, "");
    is_natural(ui);
    // More lines and longer ones than there is room for change no size, and are no issue.
    let long = "A LINE THAT IS LONGER THAN THE FIELD IS WIDE, AND GOES ON\n".repeat(20);
    ui.set_value(
        "notes",
        &long,
        &[&format!("notes.change: {}", long.replace('\n', "|"))],
    );
    is_natural(ui);
    ui.click("wrap", &["wrap.click"]);
    ui.expect("notes", PropertyId::Wrap, false);
    is_natural(ui);
    ui.expect_focused("notes", true);

    ui.click("grow", &["grow.click"]);
    ui.expect_layout(|at| at.at_least("height with grow", at.height("notes"), 150.0));

    ui.click("name", &["name.click"]);
    ui.expect_issues(&["notes: missing_accessible_name"]);
    ui.click("name", &["name.click"]);
    ui.expect_issues(&[]);
}
