//! What a window has of its own. Its size is a request that not every platform
//! can grant: one that shows a single window inside something else decides the
//! size there. So the size is compared only where there are several windows.

use nativane::untyped::{Capability, PropertyId};
use nativane::{Length, Ui};

use crate::{Driver, Log, Scenario};

pub const WINDOW: Scenario = Scenario {
    name: "window",
    needs: &[],
    build,
    check,
};

/// Two windows with a size of their own each.
pub const WINDOWS: Scenario = Scenario {
    name: "windows",
    needs: &[Capability::MultipleWindows],
    build: build_two,
    check: check_two,
};

fn length(pixels: i32) -> Length {
    Length::px(pixels.into()).expect("a size")
}

fn build(ui: Ui) {
    let log = Log::new(ui);
    ui.window()
        .id("main")
        .title("A window")
        .accessible_label("Main")
        .accessible_description("The only one")
        .width(420)
        .height(240)
        .child(
            ui.column()
                .id("all")
                .child(ui.label().text("All of it"))
                .child(log.label()),
        );
}

fn check(ui: &mut Driver) {
    ui.expect("main", PropertyId::Title, "A window");
    ui.expect("main", PropertyId::AccessibleLabel, "Main");
    ui.expect("main", PropertyId::AccessibleDescription, "The only one");
    ui.expect("main", PropertyId::Width, length(420));
    ui.expect("main", PropertyId::Height, length(240));
    // Its child fills it, whatever size it has.
    ui.expect_layout(|at| {
        at.equal("width", at.width("all"), at.width("main"));
        at.equal("height", at.height("all"), at.height("main"));
        at.at_least("height", at.height("main"), 8.0);
    });
}

fn build_two(ui: Ui) {
    let log = Log::new(ui);
    let is_larger = ui.state(false);
    let grow = ui.button().id("grow").text("Larger").on_click(move || {
        log.event("grow", "click");
        is_larger.set(true);
    });
    ui.window()
        .id("main")
        .width(is_larger.map(|&is_larger| length(if is_larger { 520 } else { 420 })))
        .height(is_larger.map(|&is_larger| length(if is_larger { 310 } else { 240 })))
        .child(ui.column().child(grow).child(log.label()));
    // Without a size it is as large as its content.
    ui.window().id("other").child(
        ui.column()
            .id("content")
            .child(ui.column().id("cell").width(230).height(130)),
    );
}

fn check_two(ui: &mut Driver) {
    ui.expect_layout(|at| {
        at.size("main", [420.0, 240.0]);
        at.size("other", [230.0, 130.0]);
    });
    ui.click("grow", &["grow.click"]);
    ui.expect("main", PropertyId::Width, length(520));
    ui.expect("main", PropertyId::Height, length(310));
    ui.expect_layout(|at| {
        at.size("main", [520.0, 310.0]);
        at.size("other", [230.0, 130.0]);
    });
    // The other one stays.
    ui.close("other", &[]);
    ui.expect_gone("other");
    ui.expect_gone("cell");
    ui.expect_shown("grow", true);
}
