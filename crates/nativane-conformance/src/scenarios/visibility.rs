//! A check mark shows and hides a part of the interface.

use nativane::Ui;
use nativane::untyped::PropertyId;
use nativane_inspect::protocol::{ActionKind, Refusal};

use crate::{Driver, Log, Scenario};

pub const VISIBILITY: Scenario = Scenario {
    name: "visibility",
    needs: &[],
    build,
    check,
};

fn build(ui: Ui) {
    let log = Log::new(ui);
    let has_details = ui.state(false);

    let details = ui
        .column()
        .id("details")
        .visible(has_details)
        .gap(8)
        .child(ui.label().id("hint").text("Say more"))
        .child(
            ui.text_input()
                .id("note")
                .accessible_label("Note")
                .on_change(move |text| log.event_with("note", "change", text)),
        );
    ui.window().id("main").child(
        ui.column()
            .id("all")
            .padding(16)
            .gap(10)
            .child(
                ui.checkbox()
                    .id("more")
                    .text("Details")
                    .on_change(move |is_on| {
                        log.event_with("more", "change", is_on);
                        has_details.set(is_on);
                    }),
            )
            .child(details)
            .child(ui.label().id("end").text("The end"))
            .child(log.label()),
    );
}

fn check(ui: &mut Driver) {
    let is_hidden = |ui: &mut Driver| {
        ui.expect("details", PropertyId::Visible, false);
        // What is in it is hidden with it, and keeps its own value.
        ui.expect("hint", PropertyId::Visible, true);
        ui.expect_shown("details", false);
        ui.expect_shown("hint", false);
        ui.expect_refused("note", ActionKind::SetValue, Refusal::Hidden);
        // It takes no space, and no gap.
        ui.expect_layout(|at| {
            at.equal(
                "space above the end",
                at.top("end") - at.bottom("more"),
                10.0,
            );
        });
    };
    let is_shown = |ui: &mut Driver| {
        ui.expect("details", PropertyId::Visible, true);
        ui.expect_shown("details", true);
        ui.expect_shown("note", true);
        ui.expect_layout(|at| {
            at.equal("gap", at.top("details") - at.bottom("more"), 10.0);
            at.equal("gap in it", at.top("note") - at.bottom("hint"), 8.0);
            at.equal("gap", at.top("end") - at.bottom("details"), 10.0);
            at.inside("note", "details");
            at.inside("details", "all");
            at.at_least("height of the hint", at.height("hint"), 8.0);
        });
    };

    ui.expect("more", PropertyId::Text, "Details");
    ui.expect("more", PropertyId::Checked, false);
    is_hidden(ui);

    ui.toggle("more", &["more.change: true"]);
    ui.expect("more", PropertyId::Checked, true);
    is_shown(ui);
    ui.set_value("note", "kept", &["note.change: kept"]);
    ui.focus("note", &[]);

    // Hidden, it loses the focus but not its state.
    ui.click("more", &["more.change: false"]);
    ui.expect("more", PropertyId::Checked, false);
    is_hidden(ui);
    ui.expect_focused("note", false);
    ui.toggle("more", &["more.change: true"]);
    is_shown(ui);
    ui.expect("note", PropertyId::Value, "kept");
}
