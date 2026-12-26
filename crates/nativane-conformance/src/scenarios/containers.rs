//! What a container does with its children: a Column and a Row, each with a
//! box for each property and for each value of an alignment, with cells in it.
//! A click changes the properties from their default. A cell that is to be
//! stretched has no size across the direction of the container.

use nativane::untyped::PropertyId;
use nativane::{Align, AlignSelf, Insets, Justify, Signal, State, Ui};

use crate::{Driver, Log, Scenario};

pub const CONTAINERS: Scenario = Scenario {
    name: "containers",
    needs: &[],
    build,
    check,
};

/// Every container is this wide and high, a cell this.
const SIZE: [i32; 2] = [200, 100];
const CELL: [i32; 2] = [40, 20];
const GAP: f64 = 10.0;

fn padding() -> Insets {
    Insets::new(4.0, 6.0, 8.0, 10.0).expect("four numbers")
}

/// The boxes with one cell, whose place across the direction of the container
/// tells its alignment. `align_*` sets it on the container, `self_*` on the
/// cell, in a container whose `align` puts it elsewhere.
const ALIGNED: [(&str, Align, AlignSelf); 7] = [
    ("align_center", Align::Center, AlignSelf::Auto),
    ("align_end", Align::End, AlignSelf::Auto),
    ("align_stretch", Align::Stretch, AlignSelf::Auto),
    ("self_start", Align::End, AlignSelf::Start),
    ("self_center", Align::End, AlignSelf::Center),
    ("self_end", Align::Start, AlignSelf::End),
    ("self_stretch", Align::End, AlignSelf::Stretch),
];

/// `from` until the click, `to` then.
fn after<T: Clone + PartialEq + 'static>(changed: State<bool>, from: T, to: T) -> Signal<T> {
    changed.map(move |&is_changed| if is_changed { to.clone() } else { from.clone() })
}

/// The containers of one kind, named `<prefix>_<box>`, with the cells
/// `<name>_a` and `<name>_b`. `$main` sets the size of a cell in the direction
/// of the container, which is the `$along`th of [`CELL`].
macro_rules! containers {
    ($ui:ident, $changed:ident, $make:ident, $prefix:literal, $main:ident, $along:literal) => {{
        let container = |name: &str| {
            $ui.$make()
                .id(format!("{}_{name}", $prefix))
                .width(SIZE[0])
                .height(SIZE[1])
        };
        let cell = |name: &str, id: &str| $ui.column().id(format!("{}_{name}_{id}", $prefix));
        let sized = |name: &str, id: &str| cell(name, id).width(CELL[0]).height(CELL[1]);
        let pair = |name: &str| {
            container(name)
                .child(sized(name, "a"))
                .child(sized(name, "b"))
        };

        let gap = pair("gap");
        gap.gap(after($changed, 0.0, GAP));
        let justified = pair("justify");
        justified.justify(after($changed, Justify::Start, Justify::End));
        // One cell that fills the box shows all four sides.
        let padded =
            container("padding").child(cell("padding", "a").grow(1).align_self(AlignSelf::Stretch));
        padded.padding(after($changed, Insets::default(), padding()));

        let aligned = ALIGNED.map(|(name, align, align_self)| {
            let is_stretched = align == Align::Stretch || align_self == AlignSelf::Stretch;
            let cell = if is_stretched {
                cell(name, "a").$main(CELL[$along])
            } else {
                sized(name, "a")
            };
            let around = container(name);
            if align_self == AlignSelf::Auto {
                around.align(after($changed, Align::Start, align));
            } else {
                around.align(align);
                cell.align_self(after($changed, AlignSelf::Auto, align_self));
            }
            around.child(cell)
        });
        let [
            center,
            end,
            stretch,
            self_start,
            self_center,
            self_end,
            self_stretch,
        ] = aligned;
        $ui.column()
            .gap(8)
            .child($ui.row().gap(8).children([gap, justified, padded]))
            .child($ui.row().gap(8).children([center, end, stretch]))
            .child(
                $ui.row()
                    .gap(8)
                    .children([self_start, self_center, self_end, self_stretch]),
            )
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
            .child(containers!(ui, changed, column, "column", height, 1))
            .child(containers!(ui, changed, row, "row", width, 0))
            .child(change)
            .child(log.label()),
    );
}

fn check(ui: &mut Driver) {
    let check_layout = |ui: &mut Driver, is_changed: bool| {
        ui.expect_layout(|at| {
            // `main` is the direction in which the cells follow each other.
            for (prefix, main) in [("column", 1), ("row", 0)] {
                let cross = 1 - main;
                let size = [f64::from(SIZE[0]), f64::from(SIZE[1])];
                let cell = [f64::from(CELL[0]), f64::from(CELL[1])];
                let start = |id: &str| [at.left(id), at.top(id)];
                let end = |id: &str| [at.right(id), at.bottom(id)];
                let extent = |id: &str| [at.width(id), at.height(id)];
                let name = |name: &str| format!("{prefix}_{name}");
                let equal = |what: String, actual: f64, before: f64, after: f64| {
                    at.equal(&what, actual, if is_changed { after } else { before });
                };

                let gap = name("gap");
                let between = start(&format!("{gap}_b"))[main] - end(&format!("{gap}_a"))[main];
                equal(format!("the gap of {gap}"), between, 0.0, GAP);

                let justified = name("justify");
                let left_over = end(&justified)[main] - end(&format!("{justified}_b"))[main];
                let free = size[main] - 2.0 * cell[main];
                equal(
                    format!("the space at the end of {justified}"),
                    left_over,
                    free,
                    0.0,
                );

                let padded = name("padding");
                let inner = format!("{padded}_a");
                let sides = [
                    (
                        "left",
                        start(&inner)[0] - start(&padded)[0],
                        padding().left(),
                    ),
                    ("top", start(&inner)[1] - start(&padded)[1], padding().top()),
                    ("right", end(&padded)[0] - end(&inner)[0], padding().right()),
                    (
                        "bottom",
                        end(&padded)[1] - end(&inner)[1],
                        padding().bottom(),
                    ),
                ];
                for (side, space, expected) in sides {
                    equal(
                        format!("the {side} space of {padded}"),
                        space,
                        0.0,
                        expected,
                    );
                }

                // Where a cell is across the direction, and how large.
                let (own, full) = (cell[cross], size[cross]);
                let (middle, far) = ((full - own) / 2.0, full - own);
                for (box_name, before, after) in [
                    ("align_center", [0.0, own], [middle, own]),
                    ("align_end", [0.0, own], [far, own]),
                    ("align_stretch", [0.0, 0.0], [0.0, full]),
                    ("self_start", [far, own], [0.0, own]),
                    ("self_center", [far, own], [middle, own]),
                    ("self_end", [0.0, own], [far, own]),
                    ("self_stretch", [full, 0.0], [0.0, full]),
                ] {
                    let around = name(box_name);
                    let inner = format!("{around}_a");
                    let offset = start(&inner)[cross] - start(&around)[cross];
                    let what = format!("the place across of {inner}");
                    equal(what, offset, before[0], after[0]);
                    let what = format!("the size across of {inner}");
                    equal(what, extent(&inner)[cross], before[1], after[1]);
                }
            }
        });
    };
    check_layout(ui, false);
    ui.click("change", &["change.click"]);
    for prefix in ["column", "row"] {
        let id = |name: &str| format!("{prefix}_{name}");
        ui.expect(&id("gap"), PropertyId::Gap, GAP);
        ui.expect(&id("padding"), PropertyId::Padding, padding());
        ui.expect(&id("justify"), PropertyId::Justify, Justify::End);
        for (name, align, align_self) in ALIGNED {
            if align_self == AlignSelf::Auto {
                ui.expect(&id(name), PropertyId::Align, align);
            } else {
                let cell = id(&format!("{name}_a"));
                ui.expect(&cell, PropertyId::AlignSelf, align_self);
            }
        }
    }
    check_layout(ui, true);
}
