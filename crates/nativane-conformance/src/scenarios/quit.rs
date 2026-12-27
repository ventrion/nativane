//! An application ends itself, whatever its windows want.

use nativane::Ui;

use crate::{Driver, Log, Scenario};

pub const QUIT: Scenario = Scenario {
    name: "quit",
    needs: &[],
    build,
    check,
};

fn build(ui: Ui) {
    let log = Log::new(ui);
    let is_closed = ui.state(false);
    let quit = ui.button().id("quit").text("Quit").on_click(move || {
        log.event("quit", "click");
        ui.quit();
    });
    ui.window()
        .id("main")
        // A window that the user cannot close.
        .on_close_requested(move || log.event("main", "close_requested"))
        .on_closed(move || is_closed.set(true))
        .child(ui.column().child(quit).child(log.label()));

    // As in `closing`, where it keeps the application running.
    let follow_up = is_closed.map(move |is_closed| {
        if *is_closed {
            ui.window().id("next").title("Next");
        }
        String::new()
    });
    ui.label().text(follow_up);
}

fn check(ui: &mut Driver) {
    ui.close("main", &["main.close_requested"]);
    ui.expect_shown("main", true);
    ui.click_to_end("quit");
}
