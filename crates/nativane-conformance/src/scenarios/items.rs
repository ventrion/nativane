//! How a node takes part in its container: one scenario for each kind that can
//! be in one. Each has a box for each property, with a node in it that has this
//! property alone. A click changes them all from their default, so that each
//! is seen to work at first and later.

use nativane::untyped::PropertyId;
use nativane::{AlignSelf, Length, Signal, State, Ui};
use nativane_inspect::protocol::{ActionKind, Refusal};

use super::grid::{expect_spanned, two_columns};
use crate::{Driver, Log, Scenario};

/// What a kind has beyond the item properties, which every one has.
#[derive(Clone, Copy)]
struct Traits {
    /// Its `text` can be set.
    text: bool,
    /// What takes the focus and, when disabled, refuses an action: the node
    /// itself or a button in it.
    operated: Option<(&'static str, ActionKind)>,
    /// It is stretched unless `align_self` says otherwise, and has no length
    /// of its own.
    is_line: bool,
    /// What is added to all heights, for a kind that keeps more than 44 pixels of its
    /// height for itself on some platform.
    higher: i32,
    /// By nature it is higher than a box, so it needs a height wherever that is not what
    /// is under test.
    is_tall: bool,
}

/// The boxes are this wide and high, without `higher`.
const BOX: [i32; 2] = [300, 56];

/// The scenario of a kind. `$make` makes its node in every box. `$more` adds
/// the boxes `text` and `enabled`, which not every kind has.
macro_rules! items {
    (
        $name:literal, $build:ident, $check:ident, $scenario:ident,
        is_host: $is_host:expr,
        traits: $traits:expr,
        make: |$ui:ident| $make:expr,
        more: |$column:ident, $boxed:ident, $changed:ident| $more:expr
    ) => {
        pub const $scenario: Scenario = Scenario {
            name: $name,
            needs: &[],
            build: $build,
            check: $check,
        };

        fn $check(ui: &mut Driver) {
            check(ui, $traits);
        }

        fn $build($ui: Ui) {
            let log = Log::new($ui);
            let $changed = $ui.state(false);
            let length = move |pixels: f64| -> Signal<Length> {
                $changed.map(move |&is_changed| match Length::px(pixels) {
                    Ok(length) if is_changed => length,
                    _ => Length::AUTO,
                })
            };
            let factor = move |from: f64, to: f64| -> Signal<f64> {
                $changed.map(move |&is_changed| if is_changed { to } else { from })
            };
            let higher = f64::from($traits.higher);
            // An empty host has no size, and would be reported for that. So it
            // gets what the property under test does not decide.
            macro_rules! node {
                ($id:expr, $width:expr, $height:expr) => {{
                    let node = $make.id($id);
                    // A line is stretched by itself. So where its width is
                    // under test it gets the one it has on its own.
                    if $traits.is_line && $width == 0 {
                        node.align_self(AlignSelf::Start);
                    }
                    if $is_host {
                        if $width > 0 {
                            node.width($width);
                        }
                        if $height > 0 {
                            node.height($height);
                        }
                    }
                    node
                }};
            }
            let $boxed = move |id: &str| {
                $ui.column()
                    .id(format!("{id}_box"))
                    .width(BOX[0])
                    .height(BOX[1] + $traits.higher)
            };
            let line = move |id: &str| {
                $ui.row()
                    .id(format!("{id}_box"))
                    .width(BOX[0])
                    .height(BOX[1] + $traits.higher)
            };

            let grown = node!("grow", 0, 20);
            grown.grow(factor(0.0, 1.0));
            let shrunk = node!("shrink", 0, 20);
            shrunk.width(300).shrink(factor(1.0, 0.0));
            let width = node!("width", 0, 20);
            width.width(length(250.0));
            let height = node!("height", 20, 0);
            height.height(length(48.0 + higher));
            let min_width = node!("min_width", 0, 20);
            min_width.min_width(length(250.0));
            let min_height = node!("min_height", 20, 0);
            min_height.min_height(length(48.0 + higher));
            if $traits.is_tall {
                min_height.height(20);
            }
            let max_width = node!("max_width", 0, 20);
            max_width.width(280).max_width(length(230.0));
            let max_height = node!("max_height", 20, 0);
            max_height
                .height(52 + $traits.higher)
                .max_height(length(44.0 + higher));
            let aligned = node!("align_self", 20, 20);
            aligned.align_self($changed.map(|&is_changed| match is_changed {
                true => AlignSelf::End,
                false => AlignSelf::Auto,
            }));
            let visible = node!("visible", 20, 20);
            visible.visible($changed.map(|&is_changed| !is_changed));
            let spanning = node!("column_span", 20, 20);
            spanning.column_span(factor(1.0, 2.0));
            // Read, but nothing shows them.
            let named = node!("named", 20, 20);
            named
                .accessible_label("Name")
                .accessible_description("Description");

            let change = $ui.button().id("change").text("Change").on_click(move || {
                log.event("change", "click");
                $changed.set(true);
            });
            let height_box = $boxed("height").child(height);
            if $traits.is_tall {
                height_box.height(2 * BOX[1]);
            }
            let left = $ui
                .column()
                .child($boxed("width").child(width))
                .child(height_box)
                .child($boxed("min_width").child(min_width))
                .child($boxed("min_height").child(min_height))
                .child($boxed("max_width").child(max_width))
                .child($boxed("max_height").child(max_height));
            let right = $ui
                .column()
                .child(line("grow").child(grown))
                .child(
                    line("shrink")
                        .child(shrunk)
                        .child($ui.column().id("other").width(300))
                        .width(440),
                )
                .child($boxed("align_self").child(aligned))
                .child($boxed("visible").child(visible))
                .child($boxed("named").child(named))
                .child($boxed("column_span").child(two_columns($ui, |grid| grid.child(spanning))))
                .child(change)
                .child(log.label());
            let $column = right;
            let right = $more;
            $ui.window()
                .id("main")
                .child($ui.row().child(left).child(right));
        }
    };
}

fn check(ui: &mut Driver, traits: Traits) {
    let higher = f64::from(traits.higher);
    let initial = |ui: &mut Driver| {
        ui.expect_shown("visible", true);
        ui.expect_layout(|at| {
            // No kind is this large by itself.
            for id in ["width", "min_width", "grow"] {
                at.at_least(&format!("space beside {id}"), 240.0, at.width(id));
            }
            at.at_least("space below min_height", 40.0, at.height("min_height"));
            if traits.is_tall {
                at.at_least("its own height", at.height("height"), 56.0);
            } else {
                at.at_least("space below height", 40.0, at.height("height"));
            }
            at.equal("width below the maximum", at.width("max_width"), 280.0);
            at.equal(
                "height below the maximum",
                at.height("max_height"),
                52.0 + higher,
            );
            // Both give up the same: what a control has as border and padding
            // counts as much as the rest of it.
            at.equal("what it keeps of its width", 220.0, at.width("shrink"));
            at.equal("what the other keeps", 220.0, at.width("other"));
            at.equal(
                "left of align_self",
                at.left("align_self"),
                at.left("align_self_box"),
            );
        });
    };
    initial(ui);
    expect_spanned(ui, 1.0);
    if let Some((id, _)) = traits.operated {
        ui.focus(id, &[]);
    }

    ui.click("change", &["change.click"]);
    for (id, property) in [
        ("width", PropertyId::Width),
        ("min_width", PropertyId::MinWidth),
    ] {
        ui.expect(id, property, 250.0);
    }
    ui.expect("height", PropertyId::Height, 48.0 + higher);
    ui.expect("min_height", PropertyId::MinHeight, 48.0 + higher);
    ui.expect("max_width", PropertyId::MaxWidth, 230.0);
    ui.expect("max_height", PropertyId::MaxHeight, 44.0 + higher);
    ui.expect("grow", PropertyId::Grow, 1.0);
    ui.expect("shrink", PropertyId::Shrink, 0.0);
    ui.expect("align_self", PropertyId::AlignSelf, AlignSelf::End);
    ui.expect("visible", PropertyId::Visible, false);
    ui.expect("named", PropertyId::AccessibleLabel, "Name");
    ui.expect("named", PropertyId::AccessibleDescription, "Description");
    ui.expect_shown("visible", false);
    expect_spanned(ui, 2.0);
    ui.expect_layout(|at| {
        at.equal("width", at.width("width"), 250.0);
        at.equal("height", at.height("height"), 48.0 + higher);
        at.equal("width with a minimum", at.width("min_width"), 250.0);
        at.equal(
            "height with a minimum",
            at.height("min_height"),
            48.0 + higher,
        );
        at.equal("width with a maximum", at.width("max_width"), 230.0);
        at.equal(
            "height with a maximum",
            at.height("max_height"),
            44.0 + higher,
        );
        at.equal("width when grown", at.width("grow"), 300.0);
        at.equal("width that does not shrink", at.width("shrink"), 300.0);
        at.equal("what is left", at.width("other"), 140.0);
        at.equal(
            "right of align_self",
            at.right("align_self"),
            at.right("align_self_box"),
        );
        if traits.is_line {
            at.at_least(
                "a line at the end is stretched no more",
                8.0,
                at.width("align_self"),
            );
        }
    });

    if traits.text {
        ui.expect("text", PropertyId::Text, "A much longer text");
        ui.expect_layout(|at| at.at_least("width of the longer text", at.width("text"), 100.0));
    }
    // What a disabled container holds is disabled too.
    ui.expect("enabled", PropertyId::Enabled, false);
    ui.expect_enabled("enabled", false);
    if let Some((id, action)) = traits.operated {
        ui.expect_enabled(id, false);
        ui.expect_focused(id, false);
        ui.expect_refused(id, action, Refusal::Disabled);
    }
}

/// A text for the box `text`.
fn longer(changed: State<bool>) -> Signal<&'static str> {
    changed.map(|&is_changed| match is_changed {
        true => "A much longer text",
        false => "x",
    })
}

/// For the box `enabled`.
fn enabled(changed: State<bool>) -> Signal<bool> {
    changed.map(|&is_changed| !is_changed)
}

const CONTAINER: Traits = Traits {
    text: false,
    operated: Some(("inner", ActionKind::Click)),
    is_line: false,
    higher: 0,
    is_tall: false,
};

items!(
    "column_items", build_column, check_column, COLUMN,
    is_host: false,
    traits: CONTAINER,
    make: |ui| ui.column(),
    more: |column, boxed, changed| column.child(
        boxed("enabled").child(
            ui.column()
                .id("enabled")
                .enabled(enabled(changed))
                .child(ui.button().id("inner").text("Inner")),
        ),
    )
);

items!(
    "row_items", build_row, check_row, ROW,
    is_host: false,
    traits: CONTAINER,
    make: |ui| ui.row(),
    more: |column, boxed, changed| column.child(
        boxed("enabled").child(
            ui.row()
                .id("enabled")
                .enabled(enabled(changed))
                .child(ui.button().id("inner").text("Inner")),
        ),
    )
);

items!(
    "grid_items", build_grid, check_grid, GRID,
    is_host: false,
    traits: CONTAINER,
    make: |ui| ui.grid(),
    more: |column, boxed, changed| column.child(
        boxed("enabled").child(
            ui.grid()
                .id("enabled")
                .enabled(enabled(changed))
                .child(ui.button().id("inner").text("Inner")),
        ),
    )
);

items!(
    "scroll_view_items", build_scroll_view, check_scroll_view, SCROLL_VIEW,
    is_host: false,
    traits: CONTAINER,
    make: |ui| ui.scroll_view(),
    more: |column, boxed, changed| column.child(
        boxed("enabled").child(
            ui.scroll_view()
                .id("enabled")
                .enabled(enabled(changed))
                .child(ui.button().id("inner").text("Inner")),
        ),
    )
);

items!(
    "label_items", build_label, check_label, LABEL,
    is_host: false,
    traits: Traits { text: true, operated: None, is_line: false, higher: 0, is_tall: false },
    make: |ui| ui.label().text("x"),
    more: |column, boxed, changed| column
        .child(boxed("text").child(ui.label().id("text").text(longer(changed))))
        .child(boxed("enabled").child(
            ui.label().id("enabled").text("x").enabled(enabled(changed)),
        ))
);

items!(
    "button_items", build_button, check_button, BUTTON,
    is_host: false,
    traits: Traits { text: true, operated: Some(("enabled", ActionKind::Click)), is_line: false, higher: 0, is_tall: false },
    make: |ui| ui.button().text("x"),
    more: |column, boxed, changed| column
        .child(boxed("text").child(ui.button().id("text").primary(true).text(longer(changed))))
        .child(boxed("enabled").child(
            ui.button().id("enabled").text("x").enabled(enabled(changed)),
        ))
);

items!(
    "text_input_items", build_input, check_input, TEXT_INPUT,
    is_host: false,
    traits: Traits { text: false, operated: Some(("enabled", ActionKind::SetValue)), is_line: false, higher: 0, is_tall: false },
    make: |ui| ui.text_input().accessible_label("x"),
    more: |column, boxed, changed| column.child(boxed("enabled").child(
        ui.text_input()
            .id("enabled")
            .accessible_label("x")
            .enabled(enabled(changed)),
    ))
);

items!(
    "checkbox_items", build_checkbox, check_checkbox, CHECKBOX,
    is_host: false,
    traits: Traits { text: true, operated: Some(("enabled", ActionKind::Toggle)), is_line: false, higher: 0, is_tall: false },
    make: |ui| ui.checkbox().accessible_label("x"),
    more: |column, boxed, changed| column
        .child(boxed("text").child(ui.checkbox().id("text").text(longer(changed))))
        .child(boxed("enabled").child(
            ui.checkbox()
                .id("enabled")
                .accessible_label("x")
                .enabled(enabled(changed)),
        ))
);

items!(
    "toggle_items", build_toggle, check_toggle, TOGGLE,
    is_host: false,
    traits: Traits { text: true, operated: Some(("enabled", ActionKind::Toggle)), is_line: false, higher: 0, is_tall: false },
    make: |ui| ui.toggle().accessible_label("x"),
    more: |column, boxed, changed| column
        .child(boxed("text").child(ui.toggle().id("text").text(longer(changed))))
        .child(boxed("enabled").child(
            ui.toggle()
                .id("enabled")
                .accessible_label("x")
                .enabled(enabled(changed)),
        ))
);

items!(
    "select_items", build_select, check_select, SELECT,
    is_host: false,
    traits: Traits { text: false, operated: Some(("enabled", ActionKind::SetValue)), is_line: false, higher: 0, is_tall: false },
    make: |ui| ui.select().accessible_label("x").options(["x"]),
    more: |column, boxed, changed| column.child(boxed("enabled").child(
        ui.select()
            .id("enabled")
            .accessible_label("x")
            .options(["refused", "x"])
            .value("x")
            .enabled(enabled(changed)),
    ))
);

items!(
    "radio_group_items", build_radio_group, check_radio_group, RADIO_GROUP,
    is_host: false,
    traits: Traits { text: false, operated: Some(("enabled", ActionKind::SetValue)), is_line: false, higher: 0, is_tall: false },
    make: |ui| ui.radio_group().accessible_label("x").options(["x"]),
    more: |column, boxed, changed| column.child(boxed("enabled").child(
        ui.radio_group()
            .id("enabled")
            .accessible_label("x")
            .options(["refused", "x"])
            .value("x")
            .enabled(enabled(changed)),
    ))
);

items!(
    "tabs_items", build_tabs, check_tabs, TABS,
    is_host: false,
    traits: Traits { text: false, operated: Some(("enabled", ActionKind::SetValue)), is_line: false, higher: 40, is_tall: false },
    make: |ui| ui.tabs().accessible_label("x").child(ui.tab().text("x")),
    more: |column, boxed, changed| column.child(boxed("enabled").child(
        ui.tabs()
            .id("enabled")
            .accessible_label("x")
            .value("x")
            .enabled(enabled(changed))
            .child(ui.tab().text("refused"))
            .child(ui.tab().text("x")),
    ))
);

items!(
    "text_area_items", build_text_area, check_text_area, TEXT_AREA,
    // It gets a height, as a host does.
    is_host: true,
    traits: Traits { text: false, operated: Some(("enabled", ActionKind::SetValue)), is_line: false, higher: 0, is_tall: true },
    make: |ui| ui.text_area().accessible_label("x"),
    more: |column, boxed, changed| column.child(boxed("enabled").child(
        ui.text_area()
            .id("enabled")
            .accessible_label("x")
            .height(20)
            .enabled(enabled(changed)),
    ))
);

items!(
    "slider_items", build_slider, check_slider, SLIDER,
    is_host: false,
    traits: Traits { text: false, operated: Some(("enabled", ActionKind::SetValue)), is_line: false, higher: 0, is_tall: false },
    make: |ui| ui.slider().accessible_label("x"),
    more: |column, boxed, changed| column.child(boxed("enabled").child(
        ui.slider()
            .id("enabled")
            .accessible_label("x")
            .enabled(enabled(changed)),
    ))
);

items!(
    "progress_bar_items", build_progress_bar, check_progress_bar, PROGRESS_BAR,
    is_host: false,
    traits: Traits { text: false, operated: None, is_line: false, higher: 0, is_tall: false },
    make: |ui| ui.progress_bar().accessible_label("x"),
    more: |column, boxed, changed| column.child(boxed("enabled").child(
        ui.progress_bar()
            .id("enabled")
            .accessible_label("x")
            .enabled(enabled(changed)),
    ))
);

items!(
    "image_items", build_image, check_image, IMAGE,
    is_host: false,
    traits: Traits { text: false, operated: None, is_line: false, higher: 0, is_tall: false },
    make: |ui| ui.image().accessible_label("x").data(super::image::BAR),
    more: |column, boxed, changed| column.child(boxed("enabled").child(
        ui.image()
            .id("enabled")
            .accessible_label("x")
            .data(super::image::BAR)
            .enabled(enabled(changed)),
    ))
);

items!(
    "separator_items", build_separator, check_separator, SEPARATOR,
    is_host: false,
    traits: Traits { text: false, operated: None, is_line: true, higher: 0, is_tall: false },
    make: |ui| ui.separator(),
    more: |column, boxed, changed| column.child(boxed("enabled").child(
        ui.separator().id("enabled").enabled(enabled(changed)),
    ))
);

items!(
    "native_host_items", build_host, check_host, NATIVE_HOST,
    is_host: true,
    traits: Traits { text: false, operated: None, is_line: false, higher: 0, is_tall: false },
    make: |ui| ui.native_host(),
    more: |column, boxed, changed| column.child(boxed("enabled").child(
        ui.native_host()
            .id("enabled")
            .width(20)
            .height(20)
            .enabled(enabled(changed)),
    ))
);
