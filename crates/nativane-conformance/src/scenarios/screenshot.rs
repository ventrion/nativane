//! A picture of a window and of a node in it.

use nativane::Ui;
use nativane::untyped::Capability;

use crate::{Driver, Log, Scenario};

pub const SCREENSHOT: Scenario = Scenario {
    name: "screenshot",
    needs: &[Capability::Screenshot],
    build,
    check,
};

fn build(ui: Ui) {
    let log = Log::new(ui);
    ui.window().id("main").width(320).height(200).child(
        ui.column()
            .child(ui.column().id("cell").width(120).height(60))
            .child(ui.label().text("In the picture"))
            .child(log.label()),
    );
}

fn check(ui: &mut Driver) {
    ui.expect_screenshot("main");
    ui.expect_screenshot("cell");
}
