//! A Grid of boxes whose sizes are set where they count, so that every number
//! is known.

use nativane::untyped::PropertyId;
use nativane::{Align, Column, Grid, Insets, Ui};

use crate::{Driver, Scenario};

pub const GRID: Scenario = Scenario {
    name: "grid",
    needs: &[],
    build,
    check,
};

/// For the box `column_span` of the scenarios about what every node can have: a
/// Grid in which the node is beside a box of 40 by 20, and below it once it
/// takes both columns. `add` puts the node into the Grid.
pub(super) fn two_columns(ui: Ui, add: impl FnOnce(Grid) -> Grid) -> Grid {
    let grid = ui.grid().columns(2);
    let grid = add(grid.child(ui.column().width(40).height(20)));
    // As wide as any node here, so that the columns are too once the node, which
    // widens none, takes both.
    grid.child(ui.column())
        .child(ui.column().width(220).height(1))
}

/// The node is where [`two_columns`] has it with a span of one or of two.
pub(super) fn expect_spanned(ui: &mut Driver, columns: f64) {
    let [left, top] = if columns > 1.0 {
        ui.expect("column_span", PropertyId::ColumnSpan, columns);
        [0.0, 20.0]
    } else {
        [40.0, 0.0]
    };
    ui.expect_layout(|at| {
        let [own, around] = [at.left("column_span"), at.left("column_span_box")];
        at.equal("left in the Grid", own - around, left);
        let [own, around] = [at.top("column_span"), at.top("column_span_box")];
        at.equal("top in the Grid", own - around, top);
    });
}

fn build(ui: Ui) {
    // Not a control, as a platform gives those a smallest size.
    let boxed = |id: &str, width: i32, height: i32| -> Column {
        ui.column().id(id).width(width).height(height)
    };
    let filling = |id: &str, height: i32| -> Column { ui.column().id(id).height(height).grow(1) };
    let changed = ui.state(false);
    let number = move |from: f64, to: f64| {
        changed.map(move |&is_changed| if is_changed { to } else { from })
    };
    let first = boxed("first", 40, 20);
    let third = boxed("third", 30, 10);
    let last = boxed("last", 20, 40);
    let grid: Grid = ui
        .grid()
        .id("grid")
        .width(300)
        .columns(number(3.0, 2.0))
        .gap(changed.map(|&is_changed| if is_changed { 20 } else { 10 }))
        .padding(changed.map(|&is_changed| match is_changed {
            true => Insets::new(0.0, 0.0, 0.0, 0.0),
            false => Insets::new(2.0, 4.0, 6.0, 8.0),
        }))
        .align(changed.map(|&is_changed| match is_changed {
            true => Align::End,
            false => Align::Center,
        }))
        .child(first)
        .child(filling("middle", 30))
        .child(boxed("hidden", 90, 90).visible(false))
        .child(third)
        // It does not widen the columns that it takes.
        .child(filling("wide", 20).column_span(2))
        .child(last);
    // Each does one thing to the Grid that there is.
    let change = ui
        .button()
        .id("change")
        .text("Change")
        .on_click(move || changed.set(true));
    let moving = ui.button().id("move").text("Move").on_click(move || {
        last.detach();
        grid.insert(1, last);
    });
    let add = ui.button().id("add").text("Add").on_click(move || {
        let new = ui.column().id("new").width(50).height(20);
        grid.insert(0, new);
    });
    let remove = ui
        .button()
        .id("remove")
        .text("Remove")
        .on_click(move || first.destroy());
    let hide = ui.button().id("hide").text("Hide").on_click(move || {
        third.visible(false);
    });
    let buttons = ui.row().gap(8);
    buttons.children([change, moving, add, remove, hide]);
    ui.window()
        .id("main")
        .width(500)
        .height(300)
        .child(ui.column().child(grid).child(buttons));
}

fn check(ui: &mut Driver) {
    ui.expect("grid", PropertyId::Columns, 3.0);
    ui.expect("grid", PropertyId::Gap, 10.0);
    let padding = Insets::new(2.0, 4.0, 6.0, 8.0).expect("four numbers");
    ui.expect("grid", PropertyId::Padding, padding);
    ui.expect("grid", PropertyId::Align, Align::Center);
    ui.expect("wide", PropertyId::ColumnSpan, 2.0);
    ui.expect_children(
        "grid",
        &["first", "middle", "hidden", "third", "wide", "last"],
    );

    // The paddings and gaps take 32, and the columns of the first and the third
    // box 70. The column of the middle one gets the other 198.
    ui.expect_layout(|at| {
        at.size("grid", [300.0, 2.0 + 30.0 + 10.0 + 40.0 + 6.0]);
        let left = |id: &str| at.left(id) - at.left("grid");
        let top = |id: &str| at.top(id) - at.top("grid");
        at.equal("left of first", left("first"), 8.0);
        at.equal("left of middle", left("middle"), 58.0);
        at.equal("left of third", left("third"), 266.0);
        at.equal("left of wide", left("wide"), 8.0);
        at.equal("left of last", left("last"), 266.0);
        // In the middle of the row.
        at.equal("top of first", top("first"), 7.0);
        at.equal("top of middle", top("middle"), 2.0);
        at.equal("top of third", top("third"), 12.0);
        at.equal("top of wide", top("wide"), 52.0);
        at.equal("top of last", top("last"), 42.0);
        at.size("first", [40.0, 20.0]);
        at.size("middle", [198.0, 30.0]);
        at.size("third", [30.0, 10.0]);
        at.size("wide", [248.0, 20.0]);
        at.size("last", [20.0, 40.0]);
    });

    // With two columns the third box begins the second row, and the wide one
    // takes the third. There is no padding, and the children lie at the end of
    // their rows.
    ui.click("change", &[]);
    ui.expect("grid", PropertyId::Columns, 2.0);
    ui.expect("grid", PropertyId::Gap, 20.0);
    let none = Insets::new(0.0, 0.0, 0.0, 0.0).expect("four numbers");
    ui.expect("grid", PropertyId::Padding, none);
    ui.expect("grid", PropertyId::Align, Align::End);
    ui.expect_layout(|at| {
        let left = |id: &str| at.left(id) - at.left("grid");
        let top = |id: &str| at.top(id) - at.top("grid");
        at.size("grid", [300.0, 30.0 + 10.0 + 20.0 + 40.0 + 3.0 * 20.0]);
        at.equal("left of third", left("third"), 0.0);
        at.equal("top of first", top("first"), 10.0);
        at.equal("top of third", top("third"), 50.0);
        at.equal("left of wide", left("wide"), 0.0);
        at.equal("top of wide", top("wide"), 80.0);
        at.size("wide", [300.0, 20.0]);
        at.equal("left of middle", left("middle"), 60.0);
        at.size("middle", [240.0, 30.0]);
    });

    // The last box goes between the first and the middle one, whose column is
    // the first one now.
    ui.click("move", &[]);
    ui.expect_children(
        "grid",
        &["first", "last", "middle", "hidden", "third", "wide"],
    );
    ui.expect_layout(|at| {
        let left = |id: &str| at.left(id) - at.left("grid");
        let top = |id: &str| at.top(id) - at.top("grid");
        at.size("grid", [300.0, 40.0 + 30.0 + 20.0 + 2.0 * 20.0]);
        at.equal("left of last", left("last"), 270.0);
        at.equal("top of last", top("last"), 0.0);
        at.equal("left of third", left("third"), 270.0);
        at.equal("top of wide", top("wide"), 110.0);
        at.size("middle", [250.0, 30.0]);
    });

    // A box before all of them moves each one cell on.
    ui.click("add", &[]);
    ui.expect_children(
        "grid",
        &["new", "first", "last", "middle", "hidden", "third", "wide"],
    );
    ui.expect_layout(|at| {
        let left = |id: &str| at.left(id) - at.left("grid");
        let top = |id: &str| at.top(id) - at.top("grid");
        at.size("new", [50.0, 20.0]);
        at.equal("left of new", left("new"), 0.0);
        at.equal("left of first", left("first"), 70.0);
        at.equal("left of last", left("last"), 0.0);
        at.equal("top of last", top("last"), 40.0);
        at.equal("left of middle", left("middle"), 70.0);
        at.size("middle", [230.0, 30.0]);
        at.equal("top of third", top("third"), 100.0);
        at.equal("top of wide", top("wide"), 130.0);
    });

    ui.click("remove", &[]);
    ui.expect_children(
        "grid",
        &["new", "last", "middle", "hidden", "third", "wide"],
    );
    ui.expect_layout(|at| {
        let left = |id: &str| at.left(id) - at.left("grid");
        at.equal("left of last", left("last"), 270.0);
        at.equal("left of third", left("third"), 270.0);
        at.size("middle", [250.0, 30.0]);
    });

    // Without the third box, its column is as wide as the last one.
    ui.click("hide", &[]);
    ui.expect_shown("third", false);
    ui.expect_layout(|at| {
        at.equal("left of last", at.left("last") - at.left("grid"), 280.0);
        at.size("middle", [260.0, 30.0]);
    });
}
