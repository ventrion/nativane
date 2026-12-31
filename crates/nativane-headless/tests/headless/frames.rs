//! Frames calculated by hand from the metrics of the headless backend: a
//! character is 8 wide, a line 16 high.

use nativane_core::PropertyId::{
    self, AlignSelf as Own, Gap, Grow, Height, MaxHeight, MaxWidth, MinHeight, MinWidth, Padding,
    Shrink, Visible, Width, Wrap,
};
use nativane_core::{Align, AlignSelf, Insets, Justify, TextStyle, UsageError, Value, WidgetKind};

use crate::support::{Set, Ui, length, number, px, size, text};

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
    use WidgetKind::{Button, Checkbox, Label, NativeHost, Separator, TextInput, Toggle};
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
    check(NativeHost, &[], [0., 0.]);
    check(Toggle, &[], [32., 16.]);
    check(Toggle, &[text("ab")], [56., 16.]);
    // A Separator is as thick as a line, and as long as its container is wide.
    check(Separator, &[], [400., 1.]);
}

/// A Separator lies across its container: `align_self` `auto` stretches it,
/// whatever the container's `align` says.
#[test]
fn a_separator_lies_across_its_container() {
    let frame = |container, set: Set| {
        let ui = Ui::new();
        let window = ui.window(200., 100.);
        let container = ui.add(window, container, &[align(Align::Center)]);
        ui.add(container, WidgetKind::Label, &[text("abcd")]);
        let separator = ui.add(container, WidgetKind::Separator, set);
        ui.add(container, WidgetKind::Label, &[text("abcd")]);
        ui.run();
        ui.frame(separator)
    };
    use WidgetKind::{Column, Row};
    assert_eq!(frame(Column, &[]), [0., 16., 200., 1.]);
    assert_eq!(frame(Row, &[]), [32., 0., 1., 100.]);
    // Set back to `auto`, it stretches again.
    let back = [own(AlignSelf::Start), own(AlignSelf::Auto)];
    assert_eq!(frame(Column, &back), [0., 16., 200., 1.]);
    // Anything else is what it says, and leaves a dot as long as it is thick.
    assert_eq!(frame(Column, &[own(AlignSelf::Start)]), [0., 16., 1., 1.]);
    assert_eq!(frame(Row, &[own(AlignSelf::End)]), [32., 99., 1., 1.]);
    // A length stays.
    assert_eq!(frame(Column, &[length(Width, 40.)]), [0., 16., 40., 1.]);
    assert_eq!(frame(Row, &[length(Height, 40.)]), [32., 0., 1., 40.]);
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

/// 34 characters: 272 on one line, 24 characters and then 9 in 200.
const LONG: &str = "aaaa bbbb cccc dddd eeee ffff gggg";

/// The automatic width of a node is the CSS `fit-content`: the available
/// width, but not more than the content on one line needs and not less than
/// its longest words do. The available width is that of a column of 200.
#[test]
fn an_automatic_width_stays_within_the_available_one() {
    use WidgetKind::{Button, Column, Label, Row};
    // The column, the node in it, the children of that.
    let check =
        |own: Set, kind, set: Set, children: &[(WidgetKind, Set)], expected: &[[f64; 4]]| {
            let ui = Ui::new();
            let window = ui.window(400., 400.);
            let outer = ui.add(window, Column, &[own, &[length(Width, 200.)]].concat());
            let node = ui.add(outer, kind, set);
            let children = children.iter().map(|(kind, set)| ui.add(node, *kind, set));
            let nodes: Vec<_> = [node].into_iter().chain(children).collect();
            ui.run();
            let frames: Vec<_> = nodes.iter().map(|node| ui.frame(*node)).collect();
            assert_eq!(frames, expected, "{kind:?} {set:?}");
        };
    let long: Set = &[text(LONG)];
    let words: Set = &[text("aaaa bbbb")];

    check(&[], Row, &[], &[(Label, long)], &[[0., 0., 200., 32.]; 2]);
    check(
        &[],
        Column,
        &[],
        &[(Label, long)],
        &[[0., 0., 200., 32.]; 2],
    );
    // A wrapped text is as wide as it may be, not as its longest line.
    check(&[], Label, long, &[], &[[0., 0., 200., 32.]]);
    let centered = [align(Align::Center)];
    check(&centered, Label, long, &[], &[[0., 0., 200., 32.]]);
    check(&centered, Label, words, &[], &[[64., 0., 72., 16.]]);
    check(
        &centered,
        Row,
        &[],
        &[(Label, words)],
        &[[64., 0., 72., 16.], [0., 0., 72., 16.]],
    );

    // 176 for the text: 22 characters, so 19 and 14.
    let inset = [padding(4., 12., 4., 12.)];
    let frames = [[0., 0., 200., 40.], [12., 4., 176., 32.]];
    check(&[], Row, &inset, &[(Label, long)], &frames);
    // 72 of 208 is the button, whose text does not wrap.
    let button: Set = &[text("OK sure")];
    let frames = [
        [0., 0., 200., 48.],
        [0., 0., 72., 24.],
        [72., 0., 128., 48.],
    ];
    check(&[], Row, &[], &[(Button, button), (Label, long)], &frames);
    // Limits of its own.
    let narrow = [length(MaxWidth, 100.)];
    let frames = [[0., 0., 100., 64.]; 2];
    check(&[], Row, &narrow, &[(Label, long)], &frames);
    // Three buttons of 72 do not fit, so the row overflows.
    let button: Set = &[text("no wrap")];
    let frames = [
        [0., 0., 216., 24.],
        [0., 0., 72., 24.],
        [72., 0., 72., 24.],
        [144., 0., 72., 24.],
    ];
    check(&[], Row, &[], &[(Button, button); 3], &frames);
}

/// The same several levels down, where every level leaves less space.
#[test]
fn an_automatic_width_stays_within_the_available_one_at_any_depth() {
    let ui = Ui::new();
    let window = ui.window(224., 400.);
    let mut parent = ui.add(window, WidgetKind::Column, &[]);
    let mut nodes = Vec::new();
    for level in 0..6 {
        let kind = [WidgetKind::Row, WidgetKind::Column][level % 2];
        parent = ui.add(parent, kind, &[padding(2., 2., 2., 2.)]);
        nodes.push(parent);
    }
    let label = ui.add(parent, WidgetKind::Label, &[text(LONG)]);
    ui.run();
    for (level, node) in nodes.iter().enumerate() {
        let (at, less) = (if level == 0 { 0. } else { 2. }, 4. * level as f64);
        assert_eq!(ui.frame(*node), [at, at, 224. - less, 56. - less]);
    }
    assert_eq!(ui.frame(label), [2., 2., 200., 32.]);
}

/// The height of a column is that of its children, whatever limits it.
#[test]
fn an_automatic_height_respects_the_limits_of_the_children() {
    let ui = Ui::new();
    let window = ui.window(200., 100.);
    let outer = ui.add(window, WidgetKind::Column, &[]);
    let column = ui.add(outer, WidgetKind::Column, &[]);
    ui.add(
        column,
        WidgetKind::Label,
        &[text("a"), length(MaxHeight, 10.)],
    );
    let row = ui.add(outer, WidgetKind::Row, &[]);
    ui.add(
        row,
        WidgetKind::Label,
        &[text("abcd"), length(MaxWidth, 20.)],
    );
    ui.run();
    assert_eq!(ui.size(column), [8., 10.]);
    assert_eq!(ui.size(row), [20., 16.]);
}

/// In a width below its longest word a text still breaks where it can, and
/// has the height of all its lines.
#[test]
fn a_text_is_as_high_as_its_limited_width_makes_it() {
    let ui = Ui::new();
    let window = ui.window(200., 100.);
    let column = ui.add(window, WidgetKind::Column, &[]);
    let set = [text("aaaa b b"), length(MaxWidth, 16.)];
    let label = ui.add(column, WidgetKind::Label, &set);
    let below = ui.add(column, WidgetKind::Label, &[text("c")]);
    ui.run();
    assert_eq!(ui.frame(label), [0., 0., 16., 48.]);
    assert_eq!(ui.frame(below), [0., 48., 8., 16.]);
}

/// What an item gives up counts from its size without limits: here both want
/// 152 and would get 100 of 200, of which the second one takes only 60.
#[test]
fn a_limited_container_shrinks_like_a_limited_text() {
    let long = || text("aaaa bbbb cccc dddd");
    for kind in [WidgetKind::Label, WidgetKind::Row, WidgetKind::Column] {
        let ui = Ui::new();
        let window = ui.window(200., 100.);
        let row = ui.add(window, WidgetKind::Row, &[]);
        let first = ui.add(row, WidgetKind::Label, &[long()]);
        let limited = ui.add(row, kind, &[length(MaxWidth, 60.)]);
        if kind == WidgetKind::Label {
            ui.set(limited, PropertyId::Text, long().1);
        } else {
            ui.add(limited, WidgetKind::Label, &[long()]);
        }
        ui.run();
        assert_eq!(ui.frame(first), [0., 0., 140., 32.], "{kind:?}");
        assert_eq!(ui.frame(limited), [140., 0., 60., 64.], "{kind:?}");
    }
}

/// No limit and no lack of space makes a container smaller than its padding.
#[test]
fn a_container_is_as_large_as_its_padding() {
    let ui = Ui::new();
    let window = ui.window(200., 100.);
    let column = ui.add(window, WidgetKind::Column, &[]);
    let inset = padding(20., 10., 20., 10.);
    let narrow = [inset.clone(), length(MaxWidth, 5.), own(AlignSelf::Stretch)];
    let narrow = ui.add(column, WidgetKind::Row, &narrow);
    let flat = [inset.clone(), length(MaxHeight, 5.), justify(Justify::End)];
    let flat = ui.add(column, WidgetKind::Column, &flat);
    let label = ui.add(flat, WidgetKind::Label, &[text("a")]);
    let low = ui.add(column, WidgetKind::Row, &[length(Height, 20.)]);
    let stretched = [inset, own(AlignSelf::Stretch)];
    let stretched = ui.add(low, WidgetKind::Column, &stretched);
    ui.run();
    assert_eq!(ui.frame(narrow), [0., 0., 20., 40.]);
    assert_eq!(ui.frame(flat), [0., 40., 28., 40.]);
    // At the end of an inner height of 0, which starts at 20.
    assert_eq!(ui.frame(label), [10., 4., 8., 16.]);
    assert_eq!(ui.frame(low), [0., 80., 20., 20.]);
    assert_eq!(ui.frame(stretched), [0., 0., 20., 40.]);
}

/// Spaces are kept. Those at a line break count for neither line.
#[test]
fn white_space_and_line_breaks_in_a_label() {
    let label = |content: &str, width: Option<f64>| {
        let ui = Ui::new();
        let window = ui.window(400., 400.);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let label = ui.add(column, WidgetKind::Label, &[text(content)]);
        if let Some(width) = width {
            ui.set(label, Width, crate::support::px(width));
        }
        ui.run();
        let content = ui.app.observe(label).unwrap().unwrap().content_size;
        (ui.size(label), [content.width, content.height])
    };
    let natural = |content| label(content, None).0;
    assert_eq!(natural(""), [0., 16.]);
    assert_eq!(natural("a  b "), [40., 16.]);
    assert_eq!(natural("a\n"), [8., 32.]);
    assert_eq!(natural("\n\nab"), [16., 48.]);
    let content = |content, width| label(content, Some(width)).1;
    assert_eq!(content("a   b", 8.), [8., 32.]);
    assert_eq!(content(" a ", 8.), [8., 32.]);
    assert_eq!(content("   ", 8.), [8., 16.]);
    assert_eq!(content("ab  \ncd", 24.), [24., 32.]);
    assert_eq!(content("abcdef g", 24.), [48., 32.]);
}

/// Numbers no display needs, but which the API spec allows.
#[test]
fn no_frame_is_infinite_or_not_a_number() {
    let huge = 1e300;
    let sizes = [Width, Height, MinWidth, MinHeight, MaxWidth, MaxHeight];
    let all = [Width, Height, MinWidth, MinHeight, Gap, Grow, Shrink];
    let padding = padding(huge, huge, huge, huge);
    let set = |property| {
        if sizes.contains(&property) {
            length(property, huge)
        } else {
            number(property, huge)
        }
    };
    let mut cases: Vec<Vec<(PropertyId, Value)>> = all.iter().map(|p| vec![set(*p)]).collect();
    cases.push(vec![padding.clone()]);
    cases.push(all.iter().map(|p| set(*p)).chain([padding]).collect());
    for case in cases {
        for outer in [WidgetKind::Row, WidgetKind::Column] {
            let ui = Ui::new();
            let window = ui.window(huge, huge);
            let mut nodes = vec![window, ui.add(window, outer, &case)];
            for kind in [WidgetKind::Row, WidgetKind::Column, WidgetKind::Label] {
                let fits = |(property, _): &&(PropertyId, Value)| kind.has_property(*property);
                let set: Vec<_> = case.iter().filter(fits).cloned().collect();
                let node = ui.add(nodes[1], kind, &set);
                nodes.push(node);
                if kind != WidgetKind::Label {
                    nodes.push(ui.add(node, WidgetKind::Label, &[text("ab cd")]));
                }
            }
            ui.run();
            for node in nodes {
                let frame = ui.frame(node);
                assert!(frame.iter().all(|n| n.is_finite()), "{case:?} {frame:?}");
            }
        }
    }
}

/// The largest tree the core allows, in the smallest stack it may meet: 1 MB,
/// as in a browser. The number of questions grows with the tree, not with the
/// combinations of its levels. A Grid takes more stack than the other
/// containers, so it counts as several levels and fewer of them fit.
#[test]
fn the_deepest_tree_is_laid_out_quickly_and_in_a_small_stack() {
    use WidgetKind::{Column, Grid, Row};
    let trees = [([Row, Column], 127), ([Grid, Grid], 25), ([Grid, Row], 42)];
    for (kinds, containers) in trees {
        let deep = move || {
            let ui = Ui::new();
            let mut parent = ui.app.create(WidgetKind::Window).unwrap();
            let (mut inside, mut labels) = (0, 0);
            loop {
                let node = ui.app.create(kinds[inside % 2]).unwrap();
                ui.set(node, Padding, Insets::new(1., 1., 1., 1.).unwrap());
                if let Err(error) = ui.app.append(parent, node) {
                    assert!(matches!(error, UsageError::TooDeep), "{error}");
                    break;
                }
                (parent, inside) = (node, inside + 1);
                let label = ui.app.create(WidgetKind::Label).unwrap();
                ui.set(label, PropertyId::Text, "aaa bbb");
                labels += usize::from(ui.app.append(parent, label).is_ok());
            }
            ui.run();
            assert_eq!(inside, containers, "{kinds:?}");
            let questions = ui.tap.measured.take().len();
            assert!(questions <= 20 * labels, "{kinds:?} {questions}");
        };
        let thread = std::thread::Builder::new().stack_size(1 << 20);
        thread.spawn(deep).unwrap().join().unwrap();
    }
}

/// A subtree counts with the levels of its Grids when it is put under others.
#[test]
fn a_subtree_with_grids_is_refused_where_its_levels_do_not_fit() {
    let ui = Ui::new();
    let chain = |kind: WidgetKind, length: usize| {
        let top = ui.app.create(kind).unwrap();
        let mut bottom = top;
        for _ in 1..length {
            bottom = ui.add(bottom, kind, &[]);
        }
        (top, bottom)
    };
    let (_, bottom) = chain(WidgetKind::Column, 118);
    let (two_grids, _) = chain(WidgetKind::Grid, 2);
    ui.app.append(bottom, two_grids).unwrap();
    let (_, bottom) = chain(WidgetKind::Column, 119);
    let (two_grids, _) = chain(WidgetKind::Grid, 2);
    let error = ui.app.append(bottom, two_grids).unwrap_err();
    assert_eq!(
        error.to_string(),
        "a tree cannot have more than 128 levels, of which a Grid counts as 5"
    );
}

/// CSS gives an item whose factor for the direction is zero the size its limits
/// say, before it shares out the free space. That matters where the other
/// factors add up to less than 1, as they take that share of the space.
#[test]
fn an_item_that_cannot_give_way_keeps_its_limit_before_space_is_shared() {
    // 118 are free beside a Label of 50: a quarter of them.
    row("a min_width above the content of an item that cannot grow")
        .first(&[length(MinWidth, 50.)])
        .second(&[number(Grow, 0.25)])
        .frames([0., 0., 50., 16.], [50., 0., 61.5, 16.])
        .check();
    let mut column = row("a min_height above the content of an item that cannot grow");
    column.container = WidgetKind::Column;
    column
        .set(&[align(Align::Start)])
        .first(&[length(MinHeight, 30.)])
        .second(&[number(Grow, 0.25)])
        // 100 - 30 - 16 are free.
        .frames([0., 0., 32., 30.], [0., 30., 32., 29.5])
        .check();
    // Of 80, a max_width leaves 40 to the item that cannot shrink: the other one
    // gives up a quarter of the 20 that are too many.
    let ui = Ui::new();
    let window = ui.window(200., 100.);
    let column = ui.add(window, WidgetKind::Column, &[]);
    let limited_row = ui.add(column, WidgetKind::Row, &[length(Width, 80.)]);
    let set = [
        length(Width, 60.),
        length(MaxWidth, 40.),
        number(Shrink, 0.),
    ];
    let limited = ui.add(limited_row, WidgetKind::Column, &set);
    let set = [length(Width, 60.), number(Shrink, 0.25)];
    let shrinking = ui.add(limited_row, WidgetKind::Column, &set);
    ui.run();
    assert_eq!(ui.size(limited), [40., 0.]);
    assert_eq!(ui.frame(shrinking), [40., 0., 55., 0.]);
}

/// No box is narrower than its padding, also not one that a `min_width` below
/// it would let shrink further.
#[test]
fn a_box_does_not_shrink_below_its_padding() {
    let ui = Ui::new();
    let window = ui.window(200., 100.);
    let column = ui.add(window, WidgetKind::Column, &[]);
    let set = [length(Width, 40.), justify(Justify::End)];
    let row = ui.add(column, WidgetKind::Row, &set);
    let label = ui.add(row, WidgetKind::Label, &[text("abcd"), number(Shrink, 0.)]);
    let set = [length(MinWidth, 0.), padding(0., 0., 0., 10.)];
    let padded = ui.add(row, WidgetKind::Row, &set);
    ui.add(padded, WidgetKind::Label, &[text("ab")]);
    ui.run();
    assert_eq!(ui.frame(padded), [30., 0., 10., 16.]);
    assert_eq!(ui.frame(label), [-2., 0., 32., 16.]);
}

/// At the smallest width of a Row, the minimum sizes and the `max_width` fill it
/// exactly: every item ends at its limit, whatever the factors are.
#[test]
fn limits_that_fill_a_line_exactly_hold_every_item() {
    let ui = Ui::new();
    let window = ui.window(0., 100.);
    let row = ui.add(window, WidgetKind::Row, &[]);
    let set = [number(Shrink, 0.7)];
    let column = ui.add(row, WidgetKind::Column, &set);
    let words = text(" abc abcd abcdefghi a");
    ui.add(column, WidgetKind::Label, &[words]);
    let set = [length(MaxWidth, 0.)];
    let limited = ui.add(row, WidgetKind::Row, &set);
    ui.add(limited, WidgetKind::Checkbox, &[]);
    ui.run();
    assert_eq!(ui.size(window), [72., 100.]);
    assert_eq!(ui.frame(column), [0., 0., 72., 48.]);
    assert_eq!(ui.frame(limited), [72., 0., 0., 16.]);
}

/// Where the limits contradict each other, `min_*` wins over `max_*`. A
/// `min_width` above the `width` raises the item, so a `max_width` below both
/// does not take an item that cannot shrink out of a line that grows.
#[test]
fn a_max_below_a_min_does_not_stop_an_item_from_growing() {
    let ui = Ui::new();
    let window = ui.window(300., 100.);
    let row = ui.add(window, WidgetKind::Row, &[]);
    let set = [
        length(Width, 100.),
        length(MaxWidth, 50.),
        length(MinWidth, 120.),
        number(Grow, 0.25),
        number(Shrink, 0.),
    ];
    let raised = ui.add(row, WidgetKind::Column, &set);
    let set = [length(Width, 10.), number(Grow, 0.25)];
    let growing = ui.add(row, WidgetKind::Column, &set);
    ui.run();
    assert_eq!(ui.frame(raised), [0., 0., 120., 0.]);
    // Both factors count: a quarter of the 190 that the widths leave.
    assert_eq!(ui.frame(growing), [120., 0., 57.5, 0.]);

    let ui = Ui::new();
    let window = ui.window(200., 100.);
    let column = ui.add(window, WidgetKind::Column, &[]);
    let set = [
        length(Height, 40.),
        length(MaxHeight, 20.),
        length(MinHeight, 50.),
        number(Grow, 0.25),
        number(Shrink, 0.),
    ];
    let raised = ui.add(column, WidgetKind::Column, &set);
    let set = [length(Height, 10.), number(Grow, 0.25)];
    let growing = ui.add(column, WidgetKind::Column, &set);
    ui.run();
    assert_eq!(ui.frame(raised), [0., 0., 0., 50.]);
    assert_eq!(ui.frame(growing), [0., 50., 0., 22.5]);
}

#[test]
fn a_window_resized_there_and_back_has_the_frames_it_had() {
    let ui = Ui::new();
    let window = ui.app.create(WidgetKind::Window).unwrap();
    let label = ui.add(window, WidgetKind::Label, &[text("abc abc")]);
    ui.run();
    let frames = || [ui.frame(window), ui.frame(label)];
    let first = frames();
    assert_eq!(ui.size(window), [56., 16.]);
    // At the smallest width the text has two lines, and the window holds them.
    ui.headless.resize(window, size(0., 0.)).unwrap();
    ui.run();
    assert_eq!(ui.size(window), [24., 32.]);
    // That height holds for that width only.
    ui.headless.resize(window, size(56., 16.)).unwrap();
    ui.run();
    assert_eq!(frames(), first);
}

#[test]
fn a_window_that_is_widened_and_flattened_keeps_its_minimum_height() {
    let ui = Ui::new();
    let window = ui.app.create(WidgetKind::Window).unwrap();
    let set = [length(Width, 10.), length(Height, 40.)];
    ui.add(window, WidgetKind::Column, &set);
    ui.run();
    assert_eq!(ui.size(window), [10., 40.]);
    // Neither the minimum size nor a frame in the window changes.
    ui.headless.resize(window, size(100., 10.)).unwrap();
    ui.run();
    assert_eq!(ui.size(window), [100., 40.]);
}

#[test]
fn a_root_told_its_size_again_keeps_its_own() {
    let ui = Ui::new();
    let column = ui.app.create(WidgetKind::Column).unwrap();
    ui.set(column, Width, px(10.));
    ui.set(column, Height, px(10.));
    ui.app.add_root(column).unwrap();
    ui.run();
    for _ in 0..2 {
        ui.headless.resize(column, size(100., 50.)).unwrap();
        ui.run();
        assert_eq!(ui.frame(column), [0., 0., 10., 10.]);
    }
}

#[test]
fn a_heading_is_measured_with_its_own_font_also_when_its_style_changes() {
    let ui = Ui::new();
    let window = ui.window(200., 100.);
    let column = ui.add(window, WidgetKind::Column, &[]);
    let title = (PropertyId::Style, TextStyle::Title.into());
    let label = ui.add(column, WidgetKind::Label, &[text("a title"), title]);
    ui.run();
    assert_eq!(ui.frame(label), [0., 0., 84., 24.]);
    ui.set(label, PropertyId::Style, TextStyle::Heading);
    ui.run();
    assert_eq!(ui.frame(label), [0., 0., 63., 16.]);
    ui.set(label, PropertyId::Style, TextStyle::Body);
    ui.run();
    assert_eq!(ui.frame(label), [0., 0., 56., 16.]);
}

#[test]
fn a_root_tells_the_sizes_that_it_asks_for() {
    let ui = Ui::new();
    let window = ui.app.create(WidgetKind::Window).unwrap();
    let column = ui.add(window, WidgetKind::Column, &[]);
    ui.add(
        column,
        WidgetKind::Label,
        &[text("abcd abcd"), (Wrap, true.into())],
    );
    // Whatever size it has.
    ui.run();
    let sizes = |width| ui.sink.measure_root(window, width).unwrap();
    let natural = sizes(None);
    assert_eq!(
        (natural.min, natural.natural),
        (size(32., 16.), size(72., 16.))
    );
    // The heights are for the width of the question, which is not less than the least.
    let narrow = sizes(Some(40.));
    assert_eq!(
        (narrow.min, narrow.natural),
        (size(32., 32.), size(72., 32.))
    );
    assert_eq!(sizes(Some(1.)), sizes(Some(32.)));

    // `width` and `height` of a Window replace the natural size, not the least one.
    ui.set(window, Width, px(200.));
    ui.set(window, Height, px(100.));
    ui.run();
    let asked = sizes(None);
    assert_eq!(
        (asked.min, asked.natural),
        (size(32., 16.), size(200., 100.))
    );
    // What is no root, and a Window that is hidden, ask for nothing.
    let nothing = Default::default();
    assert_eq!(ui.sink.measure_root(column, None), Some(nothing));
    ui.set(window, Visible, false);
    ui.run();
    assert_eq!(sizes(None), nothing);
}
