//! A Separator lies across its container, as thick as a line of the platform.

use nativane::Ui;
use nativane_inspect::protocol::{ActionKind, Refusal};

use crate::{Driver, Scenario};

pub const SEPARATOR: Scenario = Scenario {
    name: "separator",
    needs: &[],
    build,
    check,
};

/// The most that a line may take, with the space that a platform keeps around
/// it.
const THICKEST: f64 = 8.0;

fn build(ui: Ui) {
    let line = |id: &str| ui.separator().id(id);
    ui.window().id("main").child(
        ui.column()
            .id("column")
            .width(200)
            // The `align` of the container does not matter to a line.
            .align(nativane::Align::Center)
            .child(ui.label().text("Above"))
            .child(line("flat"))
            // Thicker than a line: the frame has that size, with the line in it.
            .child(line("high").height(20))
            .child(
                ui.row()
                    .id("row")
                    .height(40)
                    .align(nativane::Align::Center)
                    .child(ui.label().text("Left"))
                    .child(line("upright"))
                    .child(line("thick").width(40))
                    .child(ui.label().text("Right")),
            ),
    );
}

fn check(ui: &mut Driver) {
    ui.expect_layout(|at| {
        at.equal("length in a Column", at.width("flat"), at.width("column"));
        at.equal("length in a Row", at.height("upright"), at.height("row"));
        at.equal(
            "the same thickness either way",
            at.width("upright"),
            at.height("flat"),
        );
        at.at_least("the line has a thickness", at.height("flat"), 1.0);
        at.at_least("and it is a line", THICKEST, at.height("flat"));
        at.equal("a height that is asked for", at.height("high"), 20.0);
        at.equal("its length", at.width("high"), at.width("column"));
        at.equal("a width that is asked for", at.width("thick"), 40.0);
        at.equal("its length", at.height("thick"), at.height("row"));
    });
    ui.expect_refused("flat", ActionKind::Click, Refusal::Unsupported);
    ui.expect_refused("flat", ActionKind::Focus, Refusal::Unsupported);
}
