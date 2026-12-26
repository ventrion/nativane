//! A window closes, or stays open if its handler wants that.

use nativane::Ui;
use nativane::untyped::PropertyId;

use crate::{Driver, Log, Scenario};

pub const CLOSING: Scenario = Scenario {
    name: "closing",
    needs: &[],
    build,
    check,
};

fn build(ui: Ui) {
    let log = Log::new(ui);
    let is_unsaved = ui.state(false);
    let is_closed = ui.state(false);

    let window = ui.window().id("main").title("Closing");
    window
        .on_close_requested(move || {
            log.event("main", "close_requested");
            if !is_unsaved.get() {
                window.close();
            }
        })
        .on_closed(move || {
            log.event("main", "closed");
            is_closed.set(true);
        })
        .child(
            ui.column()
                .child(
                    ui.checkbox()
                        .id("unsaved")
                        .text("Unsaved")
                        .on_change(move |is_on| {
                            log.event_with("unsaved", "change", is_on);
                            is_unsaved.set(is_on);
                        }),
                )
                .child(log.label()),
        );

    // The next window opens in the turn that closes the first one, so that the
    // application goes on and can tell of it. Not in the handler of `closed`:
    // the first window is still there then, and a backend may have only one. A
    // node that is in no window follows the state for as long as it exists.
    let follow_up = is_closed.map(move |is_closed| {
        if *is_closed {
            // No handler, so it just closes.
            ui.window().id("next").title("Next").child(
                ui.column()
                    .child(ui.label().id("goodbye").text("Goodbye"))
                    .child(log.label()),
            );
        }
        String::new()
    });
    ui.label().text(follow_up);
}

fn check(ui: &mut Driver) {
    ui.expect("main", PropertyId::Title, "Closing");
    ui.expect_gone("next");

    ui.toggle("unsaved", &["unsaved.change: true"]);
    ui.close("main", &["main.close_requested"]);
    ui.expect_shown("main", true);
    ui.close("main", &["main.close_requested"]);

    ui.toggle("unsaved", &["unsaved.change: false"]);
    ui.close("main", &["main.close_requested", "main.closed"]);
    ui.expect_gone("main");
    ui.expect_gone("unsaved");

    ui.expect("next", PropertyId::Title, "Next");
    ui.expect_shown("goodbye", true);
    ui.close_last("next");
}
