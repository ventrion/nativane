//! Grids: frames calculated by hand from the metrics of the headless backend, in
//! which a character is 8 wide and a line 16 high.

use nativane_core::PropertyId::{
    self, Align as Cross, AlignSelf as Own, Axis, ColumnSpan, Columns, Gap, Grow, Height,
    MaxHeight, MaxWidth, MinWidth, Padding, Shrink, Visible, Width,
};
use nativane_core::{Align, AlignSelf, Insets, NodeId, ScrollAxis, Value, WidgetKind};

use crate::support::{Set, Ui, length, number, text};

fn own(align: AlignSelf) -> (PropertyId, Value) {
    (Own, align.into())
}

fn columns(count: f64) -> (PropertyId, Value) {
    number(Columns, count)
}

fn span(count: f64) -> (PropertyId, Value) {
    number(ColumnSpan, count)
}

fn labels<const N: usize>(ui: &Ui, grid: NodeId, all: [(&str, Set); N]) -> [NodeId; N] {
    all.map(|(content, set)| {
        let set = [&[text(content)], set].concat();
        ui.add(grid, WidgetKind::Label, &set)
    })
}

fn frames<const N: usize>(ui: &Ui, nodes: [NodeId; N]) -> [[f64; 4]; N] {
    nodes.map(|node| ui.frame(node))
}

/// A Grid that is the content of a window of this width, so as wide as that.
fn filling(width: f64, set: Set) -> (Ui, NodeId) {
    let ui = Ui::new();
    let window = ui.window(width, 400.);
    let grid = ui.add(window, WidgetKind::Grid, set);
    (ui, grid)
}

/// A Grid with its natural width, in a window of 400.
fn natural(set: Set) -> (Ui, NodeId) {
    let ui = Ui::new();
    let window = ui.window(400., 400.);
    let column = ui.add(window, WidgetKind::Column, &[]);
    let grid = ui.add(column, WidgetKind::Grid, set);
    (ui, grid)
}

#[test]
fn children_fill_the_cells_row_by_row_and_an_invisible_one_takes_none() {
    let (ui, grid) = filling(200., &[columns(2.), number(Gap, 4.)]);
    let [a, hidden, b, c, d] = labels(
        &ui,
        grid,
        [
            ("ab", &[]),
            ("a very long one", &[(Visible, false.into())]),
            ("abcdef", &[]),
            ("abc", &[]),
            ("a", &[]),
        ],
    );
    ui.run();
    // A column is as wide as its widest child, and the Grid wider than both does
    // not stretch them, nor does it stretch the rows.
    assert_eq!(
        frames(&ui, [a, b, c, d]),
        [
            [0., 0., 16., 16.],
            [28., 0., 48., 16.],
            [0., 20., 24., 16.],
            [28., 20., 8., 16.],
        ]
    );
    assert_eq!(ui.app.observe(hidden).unwrap(), None);
    assert_eq!(ui.frame(grid), [0., 0., 200., 400.]);

    ui.set(hidden, Visible, true);
    ui.run();
    assert_eq!(ui.frame(hidden), [52., 0., 120., 16.]);
    assert_eq!(ui.frame(b), [0., 20., 48., 16.]);
}

#[test]
fn padding_and_one_column_as_by_default() {
    let (ui, grid) = natural(&[
        number(Gap, 2.),
        (Padding, Insets::new(1.0, 2.0, 3.0, 4.0).unwrap().into()),
    ]);
    let [a, b] = labels(&ui, grid, [("ab", &[]), ("abcd", &[])]);
    ui.run();
    assert_eq!(ui.frame(grid), [0., 0., 38., 38.]);
    assert_eq!(
        frames(&ui, [a, b]),
        [[4., 1., 16., 16.], [4., 19., 32., 16.]]
    );
}

/// Columns that no child is in are there all the same, with their gaps.
#[test]
fn every_column_is_there() {
    let (ui, grid) = natural(&[columns(3.), number(Gap, 5.)]);
    labels(&ui, grid, [("ab", &[])]);
    ui.run();
    assert_eq!(ui.frame(grid), [0., 0., 26., 16.]);
}

#[test]
fn a_column_with_a_child_that_grows_takes_the_rest_of_the_width() {
    let (ui, grid) = filling(200., &[columns(3.)]);
    let one = number(Grow, 1.);
    let three = number(Grow, 3.);
    let half = number(Grow, 0.5);
    let [a, b, c, d, e, f] = labels(
        &ui,
        grid,
        [
            ("ab", &[]),
            ("a", std::slice::from_ref(&one)),
            ("a", std::slice::from_ref(&three)),
            ("abc", &[]),
            ("a", &[]),
            ("abcd", std::slice::from_ref(&half)),
        ],
    );
    ui.run();
    // 200 less 24 for the first column, shared as 1 to 3.
    assert_eq!(
        frames(&ui, [a, b, c, d, e, f]),
        [
            [0., 0., 16., 16.],
            [24., 0., 44., 16.],
            [68., 0., 132., 16.],
            [0., 16., 24., 16.],
            [24., 16., 8., 16.],
            [68., 16., 132., 16.],
        ]
    );
}

/// Only the ratio counts: below 1, CSS would leave room over.
#[test]
fn factors_below_one_share_all_of_the_rest() {
    let (ui, grid) = filling(300., &[columns(2.)]);
    let [a, b] = labels(
        &ui,
        grid,
        [("a", &[number(Grow, 0.25)]), ("a", &[number(Grow, 0.5)])],
    );
    ui.run();
    assert_eq!(
        frames(&ui, [a, b]),
        [[0., 0., 100., 16.], [100., 0., 200., 16.]]
    );
}

#[test]
fn columns_with_the_same_grow_are_all_as_wide_as_the_widest_of_them() {
    let (ui, grid) = natural(&[columns(2.)]);
    let [wide, narrow] = labels(
        &ui,
        grid,
        [
            ("abcdefgh", &[number(Grow, 1.)]),
            ("ab", &[number(Grow, 1.)]),
        ],
    );
    ui.run();
    assert_eq!(ui.frame(grid), [0., 0., 128., 16.]);
    assert_eq!(
        frames(&ui, [wide, narrow]),
        [[0., 0., 64., 16.], [64., 0., 64., 16.]]
    );
}

/// The columns with `grow` give way first, down to their longest word, then the
/// others, and after that the Grid sticks out.
#[test]
fn too_little_room() {
    let width_of = |width: f64| {
        let (ui, grid) = filling(width, &[columns(2.)]);
        let [a, b] = labels(
            &ui,
            grid,
            [("aaaa bbbb", &[]), ("cccc dddd eeee", &[number(Grow, 1.)])],
        );
        ui.run();
        frames(&ui, [a, b])
    };
    assert_eq!(width_of(200.), [[0., 0., 72., 16.], [72., 0., 128., 16.]]);
    assert_eq!(width_of(150.), [[0., 0., 72., 16.], [72., 0., 78., 32.]]);
    assert_eq!(width_of(80.), [[0., 0., 48., 32.], [48., 0., 32., 48.]]);
    assert_eq!(width_of(40.), [[0., 0., 32., 32.], [32., 0., 32., 48.]]);
}

#[test]
fn a_child_in_its_cell() {
    let (ui, grid) = filling(200., &[]);
    let grow = number(Grow, 1.);
    let [filled, natural, wide, limited, least, rigid] = labels(
        &ui,
        grid,
        [
            ("ab", std::slice::from_ref(&grow)),
            ("ab", &[]),
            ("ab", &[length(Width, 50.), grow.clone()]),
            ("ab", &[length(MaxWidth, 80.), grow.clone()]),
            ("ab", &[length(MinWidth, 100.)]),
            ("ab", &[length(Width, 60.), number(Shrink, 1.)]),
        ],
    );
    ui.run();
    assert_eq!(
        frames(&ui, [filled, natural, wide, limited, least, rigid]),
        [
            [0., 0., 200., 16.],
            [0., 16., 16., 16.],
            [0., 32., 50., 16.],
            [0., 48., 80., 16.],
            [0., 64., 100., 16.],
            [0., 80., 60., 16.],
        ]
    );
}

/// A width holds, whatever `shrink` says: the column is as wide as that.
#[test]
fn a_child_does_not_shrink_in_its_cell() {
    let ui = Ui::new();
    let window = ui.window(400., 400.);
    let column = ui.add(window, WidgetKind::Column, &[length(Width, 100.)]);
    let set = [columns(2.), (Cross, Align::Stretch.into())];
    let grid = ui.add(column, WidgetKind::Grid, &set);
    ui.set(column, Cross, Align::Stretch);
    let [a, b] = labels(
        &ui,
        grid,
        [
            ("ab", &[length(Width, 300.), number(Shrink, 1.)]),
            ("ab", &[]),
        ],
    );
    ui.run();
    assert_eq!(
        frames(&ui, [a, b]),
        [[0., 0., 300., 16.], [300., 0., 16., 16.]]
    );
    // The Grid sticks to its width, and what is in it sticks out of it.
    assert_eq!(ui.frame(grid), [0., 0., 100., 16.]);
}

/// A row is as high as its highest child, and `align` places the others in it.
#[test]
fn the_rows_and_align() {
    let (ui, grid) = filling(400., &[columns(5.)]);
    let [high, start, center, end, stretched] = labels(
        &ui,
        grid,
        [
            ("a\nb\nc", &[]),
            ("a", &[]),
            ("a", &[own(AlignSelf::Center)]),
            ("a", &[own(AlignSelf::End)]),
            ("a", &[own(AlignSelf::Stretch)]),
        ],
    );
    let [next] = labels(&ui, grid, [("a", &[])]);
    ui.run();
    assert_eq!(
        frames(&ui, [high, start, center, end, stretched, next]),
        [
            [0., 0., 8., 48.],
            [8., 0., 8., 16.],
            [16., 16., 8., 16.],
            [24., 32., 8., 16.],
            [32., 0., 8., 48.],
            [0., 48., 8., 16.],
        ]
    );

    ui.set(grid, Cross, Align::End);
    ui.set(stretched, Own, AlignSelf::Auto);
    ui.run();
    assert_eq!(ui.frame(start), [8., 32., 8., 16.]);
    assert_eq!(ui.frame(stretched), [32., 32., 8., 16.]);
    assert_eq!(ui.frame(center), [16., 16., 8., 16.]);

    ui.set(grid, Cross, Align::Stretch);
    ui.set(
        start,
        Height,
        Value::from(nativane_core::Length::px(20.).unwrap()),
    );
    ui.set(
        stretched,
        MaxHeight,
        Value::from(nativane_core::Length::px(24.).unwrap()),
    );
    ui.run();
    assert_eq!(ui.frame(start), [8., 0., 8., 20.]);
    assert_eq!(ui.frame(stretched), [32., 0., 8., 24.]);
}

/// Its cell is as wide as its columns and the gaps between them, and it makes
/// none of them wider.
#[test]
fn a_child_that_spans_widens_no_column() {
    let (ui, grid) = natural(&[columns(3.), number(Gap, 10.)]);
    let [_, _, _, long, last] = labels(
        &ui,
        grid,
        [
            ("ab", &[]),
            ("abcd", &[]),
            ("a", &[]),
            ("aa bb cc dd ee", &[span(2.)]),
            ("z", &[]),
        ],
    );
    ui.run();
    assert_eq!(ui.frame(grid), [0., 0., 76., 16. + 10. + 48.]);
    assert_eq!(
        frames(&ui, [long, last]),
        [[0., 26., 58., 48.], [68., 26., 8., 16.]]
    );
}

/// With `grow` it fills its cell, but no column takes the rest for it. One that
/// does not fit into the row begins the next one.
#[test]
fn a_child_that_spans_in_the_grid() {
    let (ui, grid) = filling(200., &[columns(3.)]);
    let [a, b, spanning, c, all, d] = labels(
        &ui,
        grid,
        [
            ("ab", &[]),
            ("abcd", &[]),
            // The row has one column left.
            ("a", &[span(2.9), number(Grow, 1.)]),
            ("abc", &[]),
            ("a", &[span(7.), number(Grow, 1.)]),
            ("a", &[]),
        ],
    );
    ui.run();
    assert_eq!(
        frames(&ui, [a, b, spanning, c, all, d]),
        [
            [0., 0., 16., 16.],
            [16., 0., 32., 16.],
            // The columns of the first two, 16 and 32.
            [0., 16., 48., 16.],
            [48., 16., 24., 16.],
            [0., 32., 72., 16.],
            [0., 48., 8., 16.],
        ]
    );
}

/// With one column, a child cannot take more than it, so it widens it.
#[test]
fn a_child_of_a_grid_with_one_column_does_not_span() {
    let (ui, grid) = natural(&[]);
    labels(&ui, grid, [("abcd", &[span(2.)])]);
    ui.run();
    assert_eq!(ui.frame(grid), [0., 0., 32., 16.]);
}

/// `column_span` counts only in a Grid.
#[test]
fn column_span_does_nothing_elsewhere() {
    let ui = Ui::new();
    let window = ui.window(200., 100.);
    let row = ui.add(window, WidgetKind::Row, &[]);
    let [a, b] = labels(&ui, row, [("ab", &[span(2.)]), ("ab", &[])]);
    ui.run();
    assert_eq!(
        frames(&ui, [a, b]),
        [[0., 0., 16., 16.], [16., 0., 16., 16.]]
    );
}

/// A Separator lies flat there, and `grow` makes it a line across its cell.
#[test]
fn a_separator_in_a_grid() {
    let (ui, grid) = filling(100., &[columns(2.)]);
    labels(&ui, grid, [("abcd", &[]), ("a", &[number(Grow, 1.)])]);
    let line = ui.add(grid, WidgetKind::Separator, &[span(2.), number(Grow, 1.)]);
    ui.run();
    assert_eq!(ui.frame(line), [0., 16., 100., 1.]);
}

#[test]
fn a_window_takes_its_size_from_a_grid() {
    let ui = Ui::new();
    let window = ui.app.create(WidgetKind::Window).unwrap();
    let grid = ui.add(window, WidgetKind::Grid, &[columns(2.)]);
    labels(&ui, grid, [("aa bb", &[]), ("cc", &[]), ("d", &[])]);
    ui.run();
    assert_eq!(ui.size(window), [56., 32.]);
}

/// A row is as high as its highest child, also where the Grid is in too little
/// room: what scrolls in a cell is as high as its content, and the Grid is not
/// lower than its rows.
#[test]
fn a_row_does_not_get_lower_than_its_content() {
    let ui = Ui::new();
    let window = ui.window(200., 100.);
    let column = ui.add(window, WidgetKind::Column, &[]);
    let grid = ui.add(column, WidgetKind::Grid, &[columns(2.)]);
    let [_] = labels(&ui, grid, [("ab", &[])]);
    let view = ui.add(grid, WidgetKind::ScrollView, &[own(AlignSelf::Stretch)]);
    let lines = ui.add(view, WidgetKind::Column, &[]);
    for _ in 0..20 {
        ui.add(lines, WidgetKind::Label, &[text("abcd")]);
    }
    let button = ui.add(column, WidgetKind::Button, &[text("ok")]);
    ui.run();
    assert_eq!(ui.frame(grid), [0., 0., 60., 320.]);
    assert_eq!(ui.frame(view), [16., 0., 44., 320.]);
    assert_eq!(ui.frame(button), [0., 320., 32., 24.]);

    // With a height of its own it scrolls.
    ui.set(
        view,
        Height,
        Value::from(nativane_core::Length::px(50.).unwrap()),
    );
    ui.run();
    assert_eq!(ui.frame(view), [16., 0., 44., 50.]);
    assert_eq!(ui.frame(button), [0., 50., 32., 24.]);
}

/// The view that scrolls sideways is as wide as its column.
#[test]
fn a_horizontal_scroll_view_in_a_column_that_grows() {
    let (ui, grid) = filling(100., &[columns(2.)]);
    labels(&ui, grid, [("ab", &[])]);
    let view = ui.add(
        grid,
        WidgetKind::ScrollView,
        &[(Axis, ScrollAxis::Horizontal.into()), number(Grow, 1.)],
    );
    ui.add(view, WidgetKind::Label, &[text("a very long line of text")]);
    ui.run();
    assert_eq!(ui.frame(view), [16., 0., 84., 28.]);
}

/// What changes a Grid: its frames are those of one that is built like that.
/// What a child of the Grid of the next test is to be.
struct Wanted {
    content: &'static str,
    grow: f64,
    column_span: f64,
    is_visible: bool,
}

/// The frames of the visible children of a Grid that is built as it is wanted,
/// each with its text.
fn built_anew(count: f64, align: Align, wanted: &[Wanted]) -> Vec<(&'static str, [f64; 4])> {
    let (ui, grid) = filling(300., &[columns(count), (Cross, align.into())]);
    let all: Vec<_> = wanted
        .iter()
        .map(|child| {
            let set = [
                text(child.content),
                number(Grow, child.grow),
                span(child.column_span),
                (Visible, child.is_visible.into()),
            ];
            (child, ui.add(grid, WidgetKind::Label, &set))
        })
        .collect();
    ui.run();
    all.iter()
        .filter(|(child, _)| child.is_visible)
        .map(|(child, node)| (child.content, ui.frame(*node)))
        .collect()
}

#[test]
fn after_each_change_a_grid_has_the_frames_of_a_new_one() {
    let (ui, grid) = filling(300., &[columns(2.)]);
    // The last one is two lines high, so that `align` shows.
    let contents = ["a", "bb bb", "ccc", "dddd", "e\ne"];
    let [a, b, c, d, e] = contents.map(|content| ui.add(grid, WidgetKind::Label, &[text(content)]));
    let mut wanted: Vec<_> = contents
        .map(|content| Wanted {
            content,
            grow: 0.,
            column_span: 1.,
            is_visible: true,
        })
        .into();
    let (mut count, mut align) = (2., Align::Start);
    ui.run();
    let mut before = built_anew(count, align, &wanted);

    for step in 0..9 {
        match step {
            0 => {
                ui.set(grid, Columns, 3.);
                count = 3.;
            }
            1 => {
                ui.set(b, Grow, 2.);
                wanted[1].grow = 2.;
            }
            2 => {
                ui.set(d, ColumnSpan, 2.);
                wanted[3].column_span = 2.;
            }
            3 => {
                ui.set(c, Visible, false);
                wanted[2].is_visible = false;
            }
            4 => {
                ui.app.detach(a).unwrap();
                wanted.remove(0);
            }
            5 => {
                ui.app.insert(grid, a, 2).unwrap();
                let moved = Wanted {
                    content: "a",
                    grow: 0.,
                    column_span: 1.,
                    is_visible: true,
                };
                wanted.insert(2, moved);
            }
            6 => {
                ui.set(grid, Cross, Align::Center);
                align = Align::Center;
            }
            7 => {
                ui.set(e, Grow, 4.);
                wanted[4].grow = 4.;
            }
            _ => {
                ui.set(c, Visible, true);
                // `c` is the second child, after `b`.
                wanted[1].is_visible = true;
            }
        }
        ui.run();
        let anew = built_anew(count, align, &wanted);
        let changed: Vec<_> = anew
            .iter()
            .map(|(content, _)| {
                let at = contents.iter().position(|own| own == content);
                let node = [a, b, c, d, e][at.unwrap_or_default()];
                (*content, ui.frame(node))
            })
            .collect();
        assert_eq!(changed, anew, "step {step}");
        assert_ne!(anew, before, "step {step} shows nothing");
        before = anew;
    }
}

/// A node that leaves a Grid is laid out as any other again.
#[test]
fn a_node_that_leaves_a_grid_keeps_nothing_of_it() {
    let ui = Ui::new();
    let window = ui.window(200., 100.);
    let column = ui.add(window, WidgetKind::Column, &[]);
    let grid = ui.add(column, WidgetKind::Grid, &[columns(2.)]);
    let [a, b] = labels(&ui, grid, [("ab", &[number(Grow, 1.)]), ("abcd", &[])]);
    ui.run();
    ui.app.detach(a).unwrap();
    ui.app.append(column, a).unwrap();
    ui.run();
    assert_eq!(ui.frame(a), [0., 16., 16., 100. - 16.]);
    assert_eq!(ui.frame(b), [0., 0., 32., 16.]);
    ui.app.destroy(grid).unwrap();
    ui.run();
    assert_eq!(ui.frame(a), [0., 0., 16., 100.]);
}
