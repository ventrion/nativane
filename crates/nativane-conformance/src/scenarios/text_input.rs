//! The user edits a text and confirms it, and a handler rewrites what was
//! entered. Without a handler for that, it presses the primary button.

use nativane::Ui;
use nativane::untyped::PropertyId;

use crate::{Driver, Log, Scenario};

pub const TEXT_INPUT: Scenario = Scenario {
    name: "text_input",
    needs: &[],
    build,
    check,
};

fn build(ui: Ui) {
    let log = Log::new(ui);
    let code = ui.state(String::from("AB"));
    let sent = ui.state(String::new());

    let input = ui
        .text_input()
        .id("code")
        .accessible_label("Code")
        .placeholder("Two letters")
        .value(code)
        .on_change(move |text| {
            log.event_with("code", "change", &text);
            code.set(text.to_uppercase());
        })
        .on_submit(move || {
            log.event("code", "submit");
            sent.set(code.get());
            code.set(String::new());
        });
    ui.window().id("main").child(
        ui.column()
            .padding(16)
            .gap(8)
            .child(input)
            .child(ui.text_input().id("other").accessible_label("Other"))
            .child(
                ui.button()
                    .id("go")
                    .text("Go")
                    .primary(true)
                    .on_click(move || log.event("go", "click")),
            )
            .child(ui.label().id("sent").text(sent))
            .child(log.label()),
    );
}

fn check(ui: &mut Driver) {
    ui.expect("code", PropertyId::Placeholder, "Two letters");
    ui.expect("code", PropertyId::AccessibleLabel, "Code");
    ui.expect("code", PropertyId::Value, "AB");
    ui.focus("code", &[]);

    // The handler gets what was entered. What it writes instead is no edit.
    ui.set_value("code", "xy", &["code.change: xy"]);
    ui.expect("code", PropertyId::Value, "XY");
    // The signal keeps its value here, and the control still gets it back.
    ui.set_value("code", "xy", &["code.change: xy"]);
    ui.expect("code", PropertyId::Value, "XY");
    // The value it has is no change.
    ui.set_value("code", "XY", &[]);

    // It is one line.
    ui.set_value("code", "a\r\nb\nc", &["code.change: abc"]);
    ui.expect("code", PropertyId::Value, "ABC");
    ui.set_value("code", "grüße 🙂", &["code.change: grüße 🙂"]);
    ui.expect("code", PropertyId::Value, "GRÜSSE 🙂");

    ui.submit("code", &["code.submit"]);
    ui.expect("sent", PropertyId::Text, "GRÜSSE 🙂");
    // Without a handler for it, Enter presses the primary button.
    ui.expect("go", PropertyId::Primary, true);
    ui.submit("other", &["go.click"]);
    ui.expect_layout(|at| at.at_least("width of the text", at.width("sent"), 30.0));
    ui.expect("code", PropertyId::Value, "");
    ui.submit("code", &["code.submit"]);
    ui.expect("sent", PropertyId::Text, "");
    ui.expect_layout(|at| at.equal("width without a text", at.width("sent"), 0.0));
    ui.expect_focused("code", true);
}
