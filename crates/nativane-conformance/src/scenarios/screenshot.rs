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

/// Of a node that is partly in view there is a picture of that part.
pub const SCROLLED: Scenario = Scenario {
    name: "scrolled_screenshot",
    needs: &[Capability::Screenshot],
    build: build_scrolled,
    check: check_scrolled,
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

fn build_scrolled(ui: Ui) {
    let log = Log::new(ui);
    let cell = |id: &str| ui.column().id(id).width(80).height(100);
    let cells = ui.column().children(["a", "b", "c"].map(cell));
    ui.window().id("main").child(
        ui.column()
            .padding(20)
            .child(
                ui.scroll_view()
                    .id("view")
                    .width(200)
                    .height(150)
                    .child(cells),
            )
            .child(log.label()),
    );
}

fn check_scrolled(ui: &mut Driver) {
    ui.expect_screenshot("main");
    ui.expect_screenshot("view");
    ui.expect_screenshot("a");
    ui.expect_screenshot_in("b", "view");
    ui.expect_no_screenshot("c");
    ui.scroll_to("c");
    ui.expect_screenshot("main");
    ui.expect_screenshot("c");
    ui.expect_screenshot_in("b", "view");
    ui.expect_no_screenshot("a");
}
