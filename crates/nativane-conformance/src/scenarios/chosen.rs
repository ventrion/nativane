//! What a user has chosen stays when the application changes something else.
//! The core does not tell a backend what the user did there, so a control that
//! is written anew must not fall back to what the application said last.

use nativane::Ui;
use nativane::untyped::PropertyId;

use crate::{Driver, Log, Scenario};

pub const CHOSEN: Scenario = Scenario {
    name: "chosen",
    needs: &[],
    build,
    check,
};

fn build(ui: Ui) {
    let log = Log::new(ui);
    let maximum = ui.state(100.0);
    let step = ui.state(5.0);
    let minimum = ui.state(0.0);
    let words = ui.state("Short".to_owned());
    let is_on = ui.state(true);
    let is_shown = ui.state(true);
    let is_longer = ui.state(false);
    let options = is_longer.map(|is_longer| {
        let mut options = vec!["first".to_owned(), "second".to_owned()];
        if *is_longer {
            options.push("third".to_owned());
        }
        options
    });
    ui.window().id("main").child(
        ui.column()
            .width(400)
            .align(nativane::Align::Stretch)
            .child(
                ui.row()
                    .child(
                        ui.slider()
                            .id("slider")
                            .accessible_label(words)
                            .enabled(is_on)
                            .visible(is_shown)
                            .grow(1)
                            .value(30)
                            .minimum(minimum)
                            .maximum(maximum)
                            .step(step)
                            .on_change(move |value| log.event_with("slider", "change", value)),
                    )
                    .child(ui.label().id("beside").text(words)),
            )
            .child(
                ui.checkbox()
                    .id("checkbox")
                    .text(words)
                    .enabled(is_on)
                    .visible(is_shown)
                    .on_change(move |value| log.event_with("checkbox", "change", value)),
            )
            .child(
                ui.toggle()
                    .id("toggle")
                    .text(words)
                    .enabled(is_on)
                    .visible(is_shown)
                    .on_change(move |value| log.event_with("toggle", "change", value)),
            )
            .child(
                ui.select()
                    .id("select")
                    .accessible_label(words)
                    .enabled(is_on)
                    .visible(is_shown)
                    .options(options)
                    .value("first")
                    .on_change(move |value| log.event_with("select", "change", value)),
            )
            .child(
                ui.text_input()
                    .id("input")
                    .accessible_label("Input")
                    .placeholder(words)
                    .enabled(is_on)
                    .visible(is_shown)
                    .value("before")
                    .on_change(move |value| {
                        log.event_with("input", "change", value);
                    }),
            )
            .child(ui.button().id("maximum").text("Maximum").on_click(move || {
                log.event("maximum", "click");
                maximum.set(200.0);
            }))
            .child(ui.button().id("minimum").text("Minimum").on_click(move || {
                log.event("minimum", "click");
                minimum.set(-100.0);
            }))
            .child(ui.button().id("step").text("Step").on_click(move || {
                log.event("step", "click");
                step.set(1.0);
            }))
            .child(ui.button().id("options").text("Options").on_click(move || {
                log.event("options", "click");
                is_longer.set(!is_longer.get());
            }))
            .child(ui.button().id("words").text("Words").on_click(move || {
                log.event("words", "click");
                words.set("Many more words".into());
            }))
            .child(ui.button().id("enable").text("Enable").on_click(move || {
                log.event("enable", "click");
                is_on.set(!is_on.get());
            }))
            .child(ui.button().id("show").text("Show").on_click(move || {
                log.event("show", "click");
                is_shown.set(!is_shown.get());
            }))
            .child(log.label()),
    );
}

fn check(ui: &mut Driver) {
    let changes: [&[&str]; 7] = [
        &["maximum"],
        &["minimum"],
        &["step"],
        &["words"],
        &["enable", "enable"],
        &["show", "show"],
        &["options"],
    ];
    for buttons in changes {
        ui.set_number("slider", 75.0, &["slider.change: 75"]);
        ui.toggle("checkbox", &["checkbox.change: true"]);
        ui.toggle("toggle", &["toggle.change: true"]);
        ui.set_value("select", "second", &["select.change: second"]);
        ui.set_value("input", "after", &["input.change: after"]);
        for button in buttons {
            ui.click(button, &[&format!("{button}.click")]);
        }
        ui.expect("slider", PropertyId::Number, 75.0);
        // A control that shows this again already would tell of no change.
        ui.set_number("slider", 30.0, &["slider.change: 30"]);
        ui.toggle("checkbox", &["checkbox.change: false"]);
        ui.toggle("toggle", &["toggle.change: false"]);
        ui.set_value("select", "first", &["select.change: first"]);
        ui.set_value("input", "before", &["input.change: before"]);
    }
    ui.expect("slider", PropertyId::Maximum, 200.0);
}
