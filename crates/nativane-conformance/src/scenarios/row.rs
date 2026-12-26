//! Rows of boxes whose sizes are all set, so that every number is known.

use nativane::untyped::PropertyId;
use nativane::{Column, Insets, Justify, Row, Ui};

use crate::{Driver, Scenario};

pub const ROW: Scenario = Scenario {
    name: "row",
    needs: &[],
    build,
    check,
};

fn build(ui: Ui) {
    // Not a control, as a platform gives those a smallest size.
    let cell = |id: &str, width: i32, height: i32| -> Column {
        ui.column().id(id).width(width).height(height)
    };
    let justified = |name: &str, justify: Justify| -> Row {
        ui.row()
            .id(name)
            .width(300)
            .height(20)
            .gap(5)
            .justify(justify)
            .child(cell(&format!("{name}-a"), 40, 20))
            .child(cell(&format!("{name}-b"), 60, 20))
    };
    ui.window().id("main").width(500).height(300).child(
        ui.column()
            .child(
                ui.row()
                    .id("row")
                    .width(400)
                    .height(70)
                    .gap(12)
                    .padding(Insets::new(4.0, 10.0, 6.0, 20.0))
                    .child(cell("first", 80, 30))
                    .child(cell("middle", 10, 30).grow(1))
                    .child(cell("last", 60, 50).grow(2)),
            )
            .child(justified("start", Justify::Start))
            .child(justified("center", Justify::Center))
            .child(justified("end", Justify::End))
            .child(justified("between", Justify::SpaceBetween)),
    );
}

fn check(ui: &mut Driver) {
    ui.expect("row", PropertyId::Width, 400.0);
    ui.expect("row", PropertyId::Height, 70.0);
    ui.expect("row", PropertyId::Gap, 12.0);
    let padding = Insets::new(4.0, 10.0, 6.0, 20.0).expect("four numbers");
    ui.expect("row", PropertyId::Padding, padding);
    ui.expect("first", PropertyId::Width, 80.0);
    ui.expect("first", PropertyId::Height, 30.0);
    ui.expect("middle", PropertyId::Grow, 1.0);
    ui.expect("start", PropertyId::Justify, Justify::Start);
    ui.expect("center", PropertyId::Justify, Justify::Center);
    ui.expect("end", PropertyId::Justify, Justify::End);
    ui.expect("between", PropertyId::Justify, Justify::SpaceBetween);

    ui.expect_layout(|at| {
        // Its cells and paddings alone would make it 60 high.
        at.size("row", [400.0, 70.0]);
        at.equal(
            "padding at the left",
            at.left("first") - at.left("row"),
            20.0,
        );
        at.equal(
            "padding at the right",
            at.right("row") - at.right("last"),
            10.0,
        );
        for cell in ["first", "middle", "last"] {
            at.equal("padding at the top", at.top(cell) - at.top("row"), 4.0);
            at.inside(cell, "row");
        }
        at.equal("first gap", at.left("middle") - at.right("first"), 12.0);
        at.equal("second gap", at.left("last") - at.right("middle"), 12.0);
        // Of 400, the paddings take 30, the gaps 24 and the cells 150. One
        // third of the other 196 goes to the middle.
        at.size("first", [80.0, 30.0]);
        at.size("middle", [10.0 + 196.0 / 3.0, 30.0]);
        at.size("last", [60.0 + 196.0 * 2.0 / 3.0, 50.0]);
    });
    ui.expect_layout(|at| {
        // 300 less the cells and the gap leaves 195.
        for (name, before, gap) in [
            ("start", 0.0, 5.0),
            ("center", 97.5, 5.0),
            ("end", 195.0, 5.0),
            ("between", 0.0, 200.0),
        ] {
            let (a, b) = (format!("{name}-a"), format!("{name}-b"));
            at.size(&a, [40.0, 20.0]);
            at.size(&b, [60.0, 20.0]);
            at.equal(
                &format!("space before {a}"),
                at.left(&a) - at.left(name),
                before,
            );
            at.equal(
                &format!("space before {b}"),
                at.left(&b) - at.right(&a),
                gap,
            );
        }
    });
}
