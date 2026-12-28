//! A List: rows of nodes, of which only those in view and some around them exist.

use nativane::{Align, AlignSelf, List, Ui};
use nativane_inspect::protocol::{ActionKind, Refusal};

use crate::{Driver, Scenario};

pub const LIST: Scenario = Scenario {
    name: "list",
    needs: &[],
    build,
    check,
};

/// 50 rows, each a check box with the number of its record as its id.
fn list(ui: Ui, id: &'static str) -> List {
    let numbers = ui.records(1..=50, |n: &i32| n.to_string());
    ui.list().id(id).records(numbers, move |n| {
        let n = n.get();
        ui.checkbox()
            .id(format!("{id}-{n}"))
            .text(format!("Row {n}"))
    })
}

fn build(ui: Ui) {
    let small = list(ui, "small")
        .accessible_label("Small")
        .width(120)
        .height(90)
        .min_width(130)
        .min_height(100);
    ui.window().id("main").width(400).height(500).child(
        ui.column()
            .id("column")
            .align(Align::Stretch)
            .child(
                list(ui, "tasks")
                    .row_height(30)
                    .accessible_label("Tasks")
                    .accessible_description("What is to be done")
                    .grow(1),
            )
            .child(
                small
                    .row_height(30)
                    .max_width(125)
                    .max_height(95)
                    .shrink(0)
                    .align_self(AlignSelf::Start),
            )
            .child(
                list(ui, "off")
                    .accessible_label("Switched off")
                    .row_height(20)
                    .height(60)
                    .enabled(false),
            )
            .child(list(ui, "hidden").height(50).visible(false)),
    );
}

fn check(ui: &mut Driver) {
    ui.expect_layout(|at| {
        at.equal(
            "the second row is one height below",
            at.top("tasks-2") - at.top("tasks-1"),
            30.0,
        );
        at.equal("a row fills its height", at.height("tasks-2"), 30.0);
        at.equal("the smallest width wins", at.width("small"), 130.0);
        at.equal("the smallest height wins", at.height("small"), 100.0);
        at.equal("the List has what is left", at.height("tasks"), 340.0);
    });
    ui.toggle("tasks-2", &[]);
    ui.expect_refused("off-1", ActionKind::Click, Refusal::Disabled);
    ui.expect_refused("tasks", ActionKind::Click, Refusal::Unsupported);
    ui.focus("tasks", &[]);
}
