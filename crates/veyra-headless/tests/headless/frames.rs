//! Frames calculated by hand from the metrics of the headless backend: a
//! character is 8 wide, a line 16 high.

use veyra_core::PropertyId::{
    self, AlignSelf as Own, Gap, Grow, Height, MaxHeight, MaxWidth, MinHeight, MinWidth, Padding,
    Shrink, Visible, Width, Wrap,
};
use veyra_core::{Align, AlignSelf, Insets, Justify, Value, WidgetKind};

use crate::support::{Set, Ui, length, number, size, text};

/// Two nodes in a container that is the content of a window of 200 x 100.
struct Case {
    what: &'static str,
    container: WidgetKind,
    set: Vec<(PropertyId, Value)>,
    first: Vec<(PropertyId, Value)>,
    second: Vec<(PropertyId, Value)>,
    frames: [[f64; 4]; 2],
}

/// Two Labels, "abcd" each unless a case says otherwise: 32 x 16.
fn row(what: &'static str) -> Case {
    Case {
        what,
        container: WidgetKind::Row,
        set: vec![],
        first: vec![],
        second: vec![],
        frames: [[0., 0., 32., 16.], [32., 0., 32., 16.]],
    }
}

impl Case {
    fn set(mut self, set: Set) -> Case {
        self.set = set.to_vec();
        self
    }
    fn first(mut self, set: Set) -> Case {
        self.first = set.to_vec();
        self
    }
    fn second(mut self, set: Set) -> Case {
        self.second = set.to_vec();
        self
    }
    fn frames(mut self, first: [f64; 4], second: [f64; 4]) -> Case {
        self.frames = [first, second];
        self
    }

    fn check(self) {
        let ui = Ui::new();
        let window = ui.window(200., 100.);
        let container = ui.add(window, self.container, &self.set);
        let child = |set: &[(PropertyId, Value)]| {
            let mut all = vec![text("abcd")];
            all.extend_from_slice(set);
            ui.add(container, WidgetKind::Label, &all)
        };
        let (first, second) = (child(&self.first), child(&self.second));
        ui.run();
        assert_eq!(ui.frame(container), [0., 0., 200., 100.], "{}", self.what);
        let frames = [ui.frame(first), ui.frame(second)];
        assert_eq!(frames, self.frames, "{}", self.what);
    }
}

fn align(align: Align) -> (PropertyId, Value) {
    (PropertyId::Align, align.into())
}

fn justify(justify: Justify) -> (PropertyId, Value) {
    (PropertyId::Justify, justify.into())
}

fn own(align: AlignSelf) -> (PropertyId, Value) {
    (Own, align.into())
}

fn padding(top: f64, right: f64, bottom: f64, left: f64) -> (PropertyId, Value) {
    (
        Padding,
        Insets::new(top, right, bottom, left).unwrap().into(),
    )
}

#[test]
fn container_properties() {
    let mut column = row("the defaults of a column");
    column.container = WidgetKind::Column;
    column
        .frames([0., 0., 32., 16.], [0., 16., 32., 16.])
        .check();

    row("the defaults of a row").check();
    row("gap")
        .set(&[number(Gap, 10.)])
        .frames([0., 0., 32., 16.], [42., 0., 32., 16.])
        .check();
    row("padding")
        .set(&[padding(1., 2., 3., 4.), align(Align::Stretch)])
        .second(&[number(Grow, 1.)])
        .frames([4., 1., 32., 96.], [36., 1., 162., 96.])
        .check();
    row("align center")
        .set(&[align(Align::Center)])
        .frames([0., 42., 32., 16.], [32., 42., 32., 16.])
        .check();
    row("align end")
        .set(&[align(Align::End)])
        .frames([0., 84., 32., 16.], [32., 84., 32., 16.])
        .check();
    row("align stretch")
        .set(&[align(Align::Stretch)])
        .frames([0., 0., 32., 100.], [32., 0., 32., 100.])
        .check();
    row("justify center")
        .set(&[justify(Justify::Center)])
        .frames([68., 0., 32., 16.], [100., 0., 32., 16.])
        .check();
    row("justify end")
        .set(&[justify(Justify::End)])
        .frames([136., 0., 32., 16.], [168., 0., 32., 16.])
        .check();
    row("justify space_between")
        .set(&[justify(Justify::SpaceBetween), number(Gap, 10.)])
        .frames([0., 0., 32., 16.], [168., 0., 32., 16.])
        .check();
}

#[test]
fn item_properties() {
    row("width and height")
        .first(&[length(Width, 50.), length(Height, 30.)])
        .frames([0., 0., 50., 30.], [50., 0., 32., 16.])
        .check();
    row("min_width and min_height")
        .first(&[length(MinWidth, 50.), length(MinHeight, 40.)])
        .frames([0., 0., 50., 40.], [50., 0., 32., 16.])
        .check();
    // The word does not fit and overflows the label, which keeps its limits.
    row("max_width and max_height")
        .first(&[length(MaxWidth, 20.), length(MaxHeight, 10.)])
        .frames([0., 0., 20., 10.], [20., 0., 32., 16.])
        .check();
    row("grow takes the free space")
        .first(&[number(Grow, 1.)])
        .frames([0., 0., 168., 16.], [168., 0., 32., 16.])
        .check();
    // 136 of free space, shared 1 : 3.
    row("grow shares")
        .first(&[number(Grow, 1.)])
        .second(&[number(Grow, 3.)])
        .frames([0., 0., 66., 16.], [66., 0., 134., 16.])
        .check();
    row("align_self start")
        .set(&[align(Align::End)])
        .first(&[own(AlignSelf::Start)])
        .frames([0., 0., 32., 16.], [32., 84., 32., 16.])
        .check();
    row("align_self center and end")
        .first(&[own(AlignSelf::Center)])
        .second(&[own(AlignSelf::End)])
        .frames([0., 42., 32., 16.], [32., 84., 32., 16.])
        .check();
    row("align_self stretch and auto")
        .set(&[align(Align::Center)])
        .first(&[own(AlignSelf::Stretch)])
        .second(&[own(AlignSelf::Auto)])
        .frames([0., 0., 32., 100.], [32., 42., 32., 16.])
        .check();
    row("an invisible node takes no space")
        .set(&[number(Gap, 10.)])
        .first(&[(Visible, false.into())])
        .frames([0.; 4], [0., 0., 32., 16.])
        .check();
}

/// "aaaa bbbb" is 72 wide on one line, its longest word 32.
#[test]
fn shrink_and_wrapping() {
    let long = || text("aaaa bbbb");
    let ui = |first: Set, second: Set| {
        let ui = Ui::new();
        let window = ui.window(100., 100.);
        let row = ui.add(window, WidgetKind::Row, &[]);
        let first = ui.add(row, WidgetKind::Label, &[&[long()], first].concat());
        let second = ui.add(row, WidgetKind::Label, &[&[long()], second].concat());
        ui.run();
        [ui.frame(first), ui.frame(second)]
    };
    // 44 too many, shared equally: two lines each.
    assert_eq!(ui(&[], &[]), [[0., 0., 50., 32.], [50., 0., 50., 32.]]);
    // Shared 3 : 1.
    assert_eq!(
        ui(&[number(Shrink, 3.)], &[]),
        [[0., 0., 39., 32.], [39., 0., 61., 32.]]
    );
    // The second one stops at its longest word and overflows the row.
    assert_eq!(
        ui(&[number(Shrink, 0.)], &[]),
        [[0., 0., 72., 16.], [72., 0., 32., 32.]]
    );
    // One line, which cannot shrink below its own width.
    assert_eq!(
        ui(&[(Wrap, false.into())], &[]),
        [[0., 0., 72., 16.], [72., 0., 32., 32.]]
    );
}

#[test]
fn the_natural_sizes_of_the_widgets() {
    let ui = Ui::new();
    let window = ui.window(400., 400.);
    let column = ui.add(window, WidgetKind::Column, &[]);
    let check = |kind, set: Set, expected: [f64; 2]| {
        let node = ui.add(column, kind, set);
        ui.run();
        assert_eq!(ui.size(node), expected, "{kind:?} {set:?}");
    };
    use WidgetKind::{Button, Checkbox, Label, NativeHost, TextInput};
    check(Label, &[], [0., 16.]);
    check(Label, &[text("ab\ncdef")], [32., 32.]);
    check(Button, &[text("OK")], [32., 24.]);
    check(Button, &[], [16., 24.]);
    check(TextInput, &[], [160., 24.]);
    let long = "much more than twenty characters";
    let content = [
        (PropertyId::Value, long.into()),
        (PropertyId::Placeholder, long.into()),
    ];
    check(TextInput, &content, [160., 24.]);
    check(Checkbox, &[], [16., 16.]);
    check(Checkbox, &[text("ab")], [40., 16.]);
    check(NativeHost, &[], [32., 32.]);
}

/// The child of a window fills it. `grow`, `shrink` and `align_self` have no
/// effect on it, sizes and their limits have.
#[test]
fn the_child_of_a_window_fills_the_content_area() {
    let fill = |set: Set| {
        let ui = Ui::new();
        let window = ui.window(200., 100.);
        let column = ui.add(window, WidgetKind::Column, set);
        ui.run();
        ui.frame(column)
    };
    let ignored = [own(AlignSelf::Center), number(Grow, 0.), number(Shrink, 0.)];
    assert_eq!(fill(&ignored), [0., 0., 200., 100.]);
    assert_eq!(fill(&[length(Width, 80.)]), [0., 0., 80., 100.]);
    assert_eq!(fill(&[length(Height, 40.)]), [0., 0., 200., 40.]);
    // A height stays, also if it does not fit; the window grows to it.
    assert_eq!(fill(&[length(Height, 140.)]), [0., 0., 200., 140.]);
    let limits = [length(MaxWidth, 150.), length(MaxHeight, 60.)];
    assert_eq!(fill(&limits), [0., 0., 150., 60.]);
    let limits = [length(MinWidth, 300.), length(MinHeight, 120.)];
    assert_eq!(fill(&limits), [0., 0., 300., 120.]);
}

#[test]
fn nested_containers_have_frames_relative_to_their_parent() {
    let ui = Ui::new();
    let window = ui.window(200., 100.);
    let column = ui.add(window, WidgetKind::Column, &[padding(5., 5., 5., 5.)]);
    ui.add(column, WidgetKind::Label, &[text("ab")]);
    let inner = ui.add(column, WidgetKind::Row, &[padding(2., 2., 2., 2.)]);
    let button = ui.add(inner, WidgetKind::Button, &[text("ab")]);
    ui.run();
    assert_eq!(ui.frame(inner), [5., 21., 36., 28.]);
    assert_eq!(ui.frame(button), [2., 2., 32., 24.]);
    let observed = ui.app.observe(button).unwrap().unwrap();
    assert_eq!(
        [observed.window_frame.x, observed.window_frame.y],
        [7., 23.]
    );
    assert_eq!(observed.content_size, size(32., 24.));
}

#[test]
fn a_window_opens_with_the_natural_size_of_its_content() {
    let open = |set: Set, label: &str| {
        let ui = Ui::new();
        let window = ui.app.create(WidgetKind::Window).unwrap();
        for (property, value) in set {
            ui.set(window, *property, value.clone());
        }
        ui.add(window, WidgetKind::Label, &[text(label)]);
        ui.run();
        ui.size(window)
    };
    let label = "aaaa bbbb cccc";
    assert_eq!(open(&[], label), [112., 16.]);
    // As high as the text needs at the width.
    assert_eq!(open(&[length(Width, 100.)], label), [100., 32.]);
    assert_eq!(open(&[length(Height, 50.)], label), [112., 50.]);
    let both = [length(Width, 300.), length(Height, 200.)];
    assert_eq!(open(&both, label), [300., 200.]);

    let ui = Ui::new();
    let empty = ui.app.create(WidgetKind::Window).unwrap();
    ui.run();
    assert_eq!(ui.size(empty), [0., 0.]);
}

#[test]
fn clipped_text_shows_in_the_observed_content_size() {
    let ui = Ui::new();
    let window = ui.window(200., 100.);
    let column = ui.add(window, WidgetKind::Column, &[]);
    let narrow = [text("aaaa bbbb"), length(Width, 40.), length(Height, 16.)];
    let label = ui.add(column, WidgetKind::Label, &narrow);
    let button = ui.add(
        column,
        WidgetKind::Button,
        &[text("abcd"), length(Width, 20.)],
    );
    ui.run();
    let content = |node| ui.app.observe(node).unwrap().unwrap().content_size;
    assert_eq!(content(label), size(32., 32.));
    assert_eq!(content(button), size(48., 24.));
    assert_eq!(content(column), size(40., 40.));
}
