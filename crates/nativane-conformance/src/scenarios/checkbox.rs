//! The application decides about a check mark, whatever the user does to it.

use nativane::Ui;
use nativane::untyped::PropertyId;

use crate::{Driver, Log, Scenario};

pub const CHECKBOX: Scenario = Scenario {
    name: "checkbox",
    needs: &[],
    build,
    check,
};

fn build(ui: Ui) {
    let log = Log::new(ui);
    let is_everything = ui.state(false);
    ui.window().id("main").child(
        ui.column()
            .child(
                ui.checkbox()
                    .id("everything")
                    .text("Everything")
                    .on_change(move |is_on| {
                        log.event_with("everything", "change", is_on);
                        is_everything.set(is_on);
                    }),
            )
            .child(
                ui.checkbox()
                    .id("one")
                    .text("One")
                    .checked(is_everything)
                    .on_change(move |is_on| log.event_with("one", "change", is_on)),
            )
            .child(log.label()),
    );
}

fn check(ui: &mut Driver) {
    // The other one follows without an event, as no user has changed it.
    ui.toggle("everything", &["everything.change: true"]);
    ui.expect("one", PropertyId::Checked, true);
    // The event tells that its control had the mark. Nothing takes the edit
    // over, so it is undone, and the control has the mark again.
    ui.toggle("one", &["one.change: false"]);
    ui.expect("one", PropertyId::Checked, true);
    ui.toggle("one", &["one.change: false"]);

    ui.toggle("everything", &["everything.change: false"]);
    ui.expect("one", PropertyId::Checked, false);
    ui.toggle("one", &["one.change: true"]);
    ui.expect("one", PropertyId::Checked, false);
}
