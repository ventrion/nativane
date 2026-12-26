//! What a container does with its children: a Column and a Row, each four
//! times with two cells of a known size, one for each property. A click changes
//! the properties from their default.

use nativane::untyped::PropertyId;
use nativane::{Align, Insets, Justify, Signal, State, Ui};

use crate::{Driver, Log, Scenario};

pub const CONTAINERS: Scenario = Scenario {
    name: "containers",
    needs: &[],
    build,
    check,
};

/// Every container is this wide and high, its cells this.
const SIZE: [i32; 2] = [200, 100];
const CELL: [i32; 2] = [40, 20];
const GAP: f64 = 10.0;

fn padding() -> Insets {
    Insets::new(4.0, 6.0, 8.0, 10.0).expect("four numbers")
}

/// `from` until the click, `to` then.
fn after<T: Clone + PartialEq + 'static>(changed: State<bool>, from: T, to: T) -> Signal<T> {
    changed.map(move |&is_changed| if is_changed { to.clone() } else { from.clone() })
}

/// The four containers of one kind, named `<prefix>_<property>`, with the cells
/// `<name>_a` and `<name>_b`.
macro_rules! containers {
    ($ui:ident, $changed:ident, $make:ident, $prefix:literal) => {{
        let filled = |property: &str| {
            let name = format!("{}_{property}", $prefix);
            let cell = |id: &str| {
                $ui.column()
                    .id(format!("{name}_{id}"))
                    .width(CELL[0])
                    .height(CELL[1])
            };
            $ui.$make()
                .id(name.as_str())
                .width(SIZE[0])
                .height(SIZE[1])
                .child(cell("a"))
                .child(cell("b"))
        };
        let gap = filled("gap");
        gap.gap(after($changed, 0.0, GAP));
        let padded = filled("padding");
        padded.padding(after($changed, Insets::default(), padding()));
        let aligned = filled("align");
        aligned.align(after($changed, Align::Start, Align::End));
        let justified = filled("justify");
        justified.justify(after($changed, Justify::Start, Justify::End));
        $ui.row()
            .gap(8)
            .child(gap)
            .child(padded)
            .child(aligned)
            .child(justified)
    }};
}

fn build(ui: Ui) {
    let log = Log::new(ui);
    let changed = ui.state(false);
    let change = ui.button().id("change").text("Change").on_click(move || {
        log.event("change", "click");
        changed.set(true);
    });
    ui.window().id("main").child(
        ui.column()
            .gap(8)
            .child(containers!(ui, changed, column, "column"))
            .child(containers!(ui, changed, row, "row"))
            .child(change)
            .child(log.label()),
    );
}

/// Where the cells are: the space before the first one, between the two and
/// after the second one, along x or along y.
struct Spaces {
    before: [f64; 2],
    between: [f64; 2],
    after: [f64; 2],
}

fn check(ui: &mut Driver) {
    let check_layout = |ui: &mut Driver, is_changed: bool| {
        ui.expect_layout(|at| {
            // `main` is the direction in which the cells follow each other.
            for (prefix, main) in [("column", 1), ("row", 0)] {
                let cross = 1 - main;
                let size = [f64::from(SIZE[0]), f64::from(SIZE[1])];
                let cell = [f64::from(CELL[0]), f64::from(CELL[1])];
                let spaces = |property: &str| {
                    let name = format!("{prefix}_{property}");
                    let (a, b) = (format!("{name}_a"), format!("{name}_b"));
                    let start = |id: &str| [at.left(id), at.top(id)];
                    let end = |id: &str| [at.right(id), at.bottom(id)];
                    let minus = |x: [f64; 2], y: [f64; 2]| [x[0] - y[0], x[1] - y[1]];
                    Spaces {
                        before: minus(start(&a), start(&name)),
                        between: minus(start(&b), end(&a)),
                        after: minus(end(&name), end(&b)),
                    }
                };
                let equal = |property: &str, what: &str, actual: f64, expected: f64| {
                    let changed = if is_changed { expected } else { 0.0 };
                    at.equal(&format!("{what} of {prefix}_{property}"), actual, changed);
                };
                equal("gap", "the gap", spaces("gap").between[main], GAP);
                let [left, top] = spaces("padding").before;
                equal("padding", "the space at the left", left, padding().left());
                equal("padding", "the space at the top", top, padding().top());
                // The first cell, at the far side across the direction.
                let across = spaces("align").before[cross];
                let far = size[cross] - cell[cross];
                equal("align", "the space across", across, far);
                let end = spaces("justify").after[main];
                let free = size[main] - 2.0 * cell[main];
                let at_start = if is_changed { 0.0 } else { free };
                at.equal(
                    &format!("the space at the end of {prefix}_justify"),
                    end,
                    at_start,
                );
            }
        });
    };
    check_layout(ui, false);
    ui.click("change", &["change.click"]);
    for prefix in ["column", "row"] {
        let id = |property: &str| format!("{prefix}_{property}");
        ui.expect(&id("gap"), PropertyId::Gap, GAP);
        ui.expect(&id("padding"), PropertyId::Padding, padding());
        ui.expect(&id("align"), PropertyId::Align, Align::End);
        ui.expect(&id("justify"), PropertyId::Justify, Justify::End);
    }
    check_layout(ui, true);
}
