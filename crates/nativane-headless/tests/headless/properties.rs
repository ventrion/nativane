//! What holds for every tree.

use nativane_core::{Align, Insets, Justify, NodeId, PropertyId, Size, Value, WidgetKind};
use nativane_headless::StandIn;
use proptest::prelude::*;

use crate::support::{Ui, number, px, text};

/// A node to build.
#[derive(Clone, Debug)]
enum Tree {
    Leaf(WidgetKind, String, u8),
    Container {
        kind: WidgetKind,
        gap: u8,
        padding: [u8; 4],
        align: Align,
        justify: Justify,
        grow: u8,
        children: Vec<Tree>,
    },
}

fn leaf() -> impl Strategy<Value = Tree> {
    let kind = prop::sample::select(vec![
        WidgetKind::Label,
        WidgetKind::Button,
        WidgetKind::TextInput,
        WidgetKind::Checkbox,
        WidgetKind::NativeHost,
    ]);
    (kind, "[a-z ]{0,30}", 0..3u8).prop_map(|(kind, text, grow)| Tree::Leaf(kind, text, grow))
}

fn tree() -> impl Strategy<Value = Tree> {
    leaf().prop_recursive(4, 30, 5, |child| {
        let kind = prop::sample::select(vec![WidgetKind::Row, WidgetKind::Column]);
        let align = prop::sample::select(vec![
            Align::Start,
            Align::Center,
            Align::End,
            Align::Stretch,
        ]);
        let justify = prop::sample::select(vec![
            Justify::Start,
            Justify::Center,
            Justify::End,
            Justify::SpaceBetween,
        ]);
        let spacing = (0..20u8, prop::array::uniform4(0..20u8));
        let children = prop::collection::vec(child, 0..5);
        (kind, spacing, align, justify, 0..3u8, children).prop_map(
            |(kind, (gap, padding), align, justify, grow, children)| Tree::Container {
                kind,
                gap,
                padding,
                align,
                justify,
                grow,
                children,
            },
        )
    })
}

/// The content of a NativeHost, which tells its natural width as its type.
fn content(width: f64) -> StandIn {
    StandIn {
        type_name: width.to_string(),
        min_width: 16.,
        natural: Size { width, height: 32. },
        takes_focus: false,
    }
}

fn build(ui: &Ui, parent: NodeId, tree: &Tree, nodes: &mut Vec<NodeId>) {
    match tree {
        Tree::Leaf(kind, label, grow) => {
            let mut set = vec![number(PropertyId::Grow, f64::from(*grow))];
            if kind.has_property(PropertyId::Text) {
                set.push(text(label));
            }
            let node = ui.add(parent, *kind, &set);
            nodes.push(node);
            if *kind == WidgetKind::NativeHost {
                ui.headless.attach(node, content(32.)).unwrap();
            }
        }
        Tree::Container {
            kind,
            gap,
            padding,
            align,
            justify,
            grow,
            children,
        } => {
            let [top, right, bottom, left] = padding.map(f64::from);
            let padding = Insets::new(top, right, bottom, left).unwrap();
            let set = [
                number(PropertyId::Gap, f64::from(*gap)),
                (PropertyId::Padding, padding.into()),
                (PropertyId::Align, (*align).into()),
                (PropertyId::Justify, (*justify).into()),
                number(PropertyId::Grow, f64::from(*grow)),
            ];
            let node = ui.add(parent, *kind, &set);
            nodes.push(node);
            for child in children {
                build(ui, node, child, nodes);
            }
        }
    }
}

/// The nodes below a window that is as large as its content, or a given size.
fn open(tree: &Tree, size: Option<[f64; 2]>) -> (Ui, Vec<NodeId>) {
    let ui = Ui::new();
    let window = ui.app.create(WidgetKind::Window).unwrap();
    if let Some([width, height]) = size {
        ui.set(window, PropertyId::Width, px(width));
        ui.set(window, PropertyId::Height, px(height));
    }
    let mut nodes = vec![window];
    build(&ui, window, tree, &mut nodes);
    ui.run();
    (ui, nodes)
}

/// The narrowest and the widest size of a node's content, from the rules of
/// CSS: a text breaks at every space or nowhere, a Row adds up, a Column takes
/// the largest.
fn content_widths(tree: &Tree) -> [f64; 2] {
    match tree {
        Tree::Leaf(kind, text, _) => {
            let width = |text: &str| text.len() as f64 * 8.;
            let fixed = |width| [width, width];
            match kind {
                WidgetKind::Label => {
                    let longest = text.split(' ').map(width).fold(0., f64::max);
                    [longest, width(text)]
                }
                WidgetKind::Button => fixed(width(text) + 16.),
                WidgetKind::TextInput => fixed(160.),
                WidgetKind::Checkbox if text.is_empty() => fixed(16.),
                WidgetKind::Checkbox => fixed(24. + width(text)),
                WidgetKind::NativeHost => [16., 32.],
                _ => unreachable!("not a leaf"),
            }
        }
        Tree::Container {
            kind,
            gap,
            padding: [_, right, _, left],
            children,
            ..
        } => {
            let gaps = f64::from(*gap) * children.len().saturating_sub(1) as f64;
            let padding = f64::from(*left) + f64::from(*right);
            let widths: Vec<_> = children.iter().map(content_widths).collect();
            [0, 1].map(|which| {
                let widths = widths.iter().map(|widths| widths[which]);
                padding
                    + match kind {
                        WidgetKind::Row => widths.sum::<f64>() + gaps,
                        _ => widths.fold(0., f64::max),
                    }
            })
        }
    }
}

/// The items of a Column are as wide as it, or as CSS says for `fit-content`.
/// `nodes` are those of `tree` and below, in the order of `build`.
fn check_column_widths(
    ui: &Ui,
    tree: &Tree,
    nodes: &mut std::slice::Iter<NodeId>,
) -> Result<(), TestCaseError> {
    let [_, _, width, _] = ui.frame(*nodes.next().unwrap());
    let Tree::Container {
        kind,
        padding: [_, right, _, left],
        align,
        children,
        ..
    } = tree
    else {
        return Ok(());
    };
    let available = width - f64::from(*left) - f64::from(*right);
    for child in children {
        if *kind == WidgetKind::Column {
            let [min, max] = content_widths(child);
            let expected = match align {
                Align::Stretch => available,
                _ => max.min(available).max(min),
            };
            let [_, _, got, _] = ui.frame(nodes.as_slice()[0]);
            prop_assert!(
                (got - expected).abs() <= TOLERANCE,
                "{got} != {expected} in {available}: {child:?}"
            );
        }
        check_column_widths(ui, child, nodes)?;
    }
    Ok(())
}

/// Frames that follow from fractions, as `grow` gives, are `f32`.
const TOLERANCE: f64 = 0.01;

fn check_containment_and_gaps(ui: &Ui, nodes: &[NodeId]) -> Result<(), TestCaseError> {
    for &node in &nodes[1..] {
        let state = ui.headless.control(node).unwrap();
        if !matches!(state.kind, WidgetKind::Row | WidgetKind::Column) {
            continue;
        }
        let [_, _, width, height] = ui.frame(node);
        let Some(&Value::F64(gap)) = state.value(PropertyId::Gap) else {
            unreachable!()
        };
        let spread = state.value(PropertyId::Justify) == Some(&Justify::SpaceBetween.into());
        let axis = usize::from(state.kind == WidgetKind::Column);
        let mut end: Option<f64> = None;
        for &child in &state.children {
            let frame = ui.frame(child);
            let [x, y, w, h] = frame;
            prop_assert!(x >= -TOLERANCE && y >= -TOLERANCE, "{state:?} {frame:?}");
            prop_assert!(x + w <= width + TOLERANCE, "{state:?} {frame:?}");
            prop_assert!(y + h <= height + TOLERANCE, "{state:?} {frame:?}");
            if let Some(end) = end {
                let space = frame[axis] - end;
                if spread {
                    prop_assert!(space >= gap - TOLERANCE, "{space} < {gap}");
                } else {
                    prop_assert!((space - gap).abs() <= TOLERANCE, "{space} != {gap}");
                }
            }
            end = Some(frame[axis] + frame[axis + 2]);
        }
    }
    Ok(())
}

/// A change to a tree, on nodes chosen by number.
#[derive(Clone, Debug)]
enum Change {
    Text(usize, String),
    Visible(usize, bool),
    Gap(usize, u8),
    Width(usize, Option<u8>),
    Move(usize, usize),
    Destroy(usize),
    Add(usize, String),
    /// The user resizes the window.
    Resize(u16, u16),
}

fn change() -> impl Strategy<Value = Change> {
    let at = any::<usize>;
    prop_oneof![
        (at(), "[a-z ]{0,30}").prop_map(|(node, text)| Change::Text(node, text)),
        (at(), any::<bool>()).prop_map(|(node, on)| Change::Visible(node, on)),
        (at(), 0..20u8).prop_map(|(node, gap)| Change::Gap(node, gap)),
        (at(), prop::option::of(0..100u8)).prop_map(|(node, w)| Change::Width(node, w)),
        (at(), at()).prop_map(|(node, to)| Change::Move(node, to)),
        at().prop_map(Change::Destroy),
        (at(), "[a-z ]{0,30}").prop_map(|(node, text)| Change::Add(node, text)),
        (0..300u16, 0..300u16).prop_map(|(width, height)| Change::Resize(width, height)),
    ]
}

/// Makes the change if the tree allows it.
fn make(ui: &Ui, nodes: &mut Vec<NodeId>, change: &Change) {
    if let Change::Resize(width, height) = change {
        let size = crate::support::size(f64::from(*width), f64::from(*height));
        ui.headless.resize(nodes[0], size).unwrap();
        return;
    }
    // The window stays.
    let pick = |number: usize| nodes[1 + number % (nodes.len() - 1).max(1)];
    if nodes.len() < 2 {
        return;
    }
    let set = |node: usize, property, value: Value| {
        let _ = ui.app.set(pick(node), property, value);
    };
    match change {
        Change::Text(node, text) => {
            set(*node, PropertyId::Text, text.as_str().into());
            if ui.app.kind(pick(*node)) == Ok(WidgetKind::NativeHost) {
                let content = content(16. + text.len() as f64);
                ui.headless.attach(pick(*node), content).unwrap();
            }
        }
        Change::Visible(node, on) => set(*node, PropertyId::Visible, (*on).into()),
        Change::Gap(node, gap) => set(*node, PropertyId::Gap, f64::from(*gap).into()),
        Change::Width(node, width) => {
            let width = width.map_or(nativane_core::Length::AUTO, |w| px(f64::from(w)));
            set(*node, PropertyId::Width, width.into());
        }
        Change::Move(node, to) => {
            let _ = ui.app.append(pick(*to), pick(*node));
        }
        Change::Destroy(node) => {
            let _ = ui.app.destroy(pick(*node));
            nodes.retain(|node| ui.app.kind(*node).is_ok());
        }
        Change::Add(parent, content) => {
            let parent = pick(*parent);
            if ui
                .app
                .kind(parent)
                .is_ok_and(|kind| kind.children() == nativane_core::Children::Any)
            {
                nodes.push(ui.add(parent, WidgetKind::Label, &[text(content)]));
            }
        }
        Change::Resize(..) => unreachable!("made above"),
    }
}

/// A new application with the same tree and values.
fn copy(of: &Ui, node: NodeId, into: &Ui, parent: Option<NodeId>) -> NodeId {
    let kind = of.app.kind(node).unwrap();
    let copied = into.app.create(kind).unwrap();
    for &property in kind.properties() {
        into.set(copied, property, of.app.property(node, property).unwrap());
    }
    if let Some(width) = of.app.content_type(node).unwrap() {
        let content = content(width.parse().unwrap());
        into.headless.attach(copied, content).unwrap();
    }
    if let Some(parent) = parent {
        into.app.append(parent, copied).unwrap();
    }
    for child in of.app.children(node).unwrap() {
        copy(of, child, into, Some(copied));
    }
    copied
}

/// The frames of all that is shown, in the order of the tree.
fn shown_frames(ui: &Ui, node: NodeId, frames: &mut Vec<[f64; 4]>) {
    if ui.headless.control(node).unwrap().visible {
        frames.push(ui.frame(node));
        for child in ui.app.children(node).unwrap() {
            shown_frames(ui, child, frames);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 128,
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    #[test]
    fn children_stay_inside_and_gaps_are_exact(tree in tree(), extra in 0..3u8) {
        let (ui, nodes) = open(&tree, None);
        check_containment_and_gaps(&ui, &nodes)?;
        // With more space than the content wants.
        let [width, height] = ui.size(nodes[0]);
        let more = f64::from(extra) * 50.;
        ui.headless.resize(nodes[0], crate::support::size(width + more, height + more)).unwrap();
        ui.run();
        check_containment_and_gaps(&ui, &nodes)?;
    }

    /// Between the narrowest and the natural width texts wrap, and boxes of
    /// automatic width end at the space they have.
    #[test]
    fn narrow_windows_hold_their_content(tree in tree(), part in 0..=8u8) {
        let (ui, nodes) = open(&tree, None);
        let [min, max] = content_widths(&tree);
        let window = nodes[0];
        prop_assert_eq!(ui.size(window)[0], max);
        prop_assert_eq!(ui.headless.control(window).unwrap().min_size.width, min);
        let width = min + (max - min) * f64::from(part) / 8.;
        // As low as the window lets the user make it.
        ui.headless.resize(window, crate::support::size(width, 0.)).unwrap();
        ui.run();
        prop_assert_eq!(ui.size(window)[0], width);
        check_containment_and_gaps(&ui, &nodes)?;
        check_column_widths(&ui, &tree, &mut nodes[1..].iter())?;
    }

    #[test]
    fn layout_twice_gives_the_same_result(tree in tree()) {
        let size = Some([1500., 1500.]);
        let ((first, a), (second, b)) = (open(&tree, size), open(&tree, size));
        for (&a, &b) in a.iter().zip(&b) {
            prop_assert_eq!(first.frame(a), second.frame(b));
        }
        first.tap.batches.take();
        first.headless.change_fonts();
        first.run();
        prop_assert_eq!(first.tap.batches.take(), Vec::<Vec<nativane_core::Op>>::new());
    }

    /// What was laid out change by change equals a layout from scratch, in
    /// windows so narrow that texts wrap. The tap also refuses every frame that
    /// is sent without a change.
    #[test]
    fn changes_give_the_layout_of_a_new_application(
        tree in tree(),
        changes in prop::collection::vec(change(), 1..8),
        width in 0..300u16,
        height in 0..300u16,
    ) {
        // A window grows to the minimum size of its content.
        let size = Some([f64::from(width), f64::from(height)]);
        let (ui, mut nodes) = open(&tree, size);
        for change in &changes {
            make(&ui, &mut nodes, change);
            ui.run();
            let fresh = Ui::new();
            let window = copy(&ui, nodes[0], &fresh, None);
            // The platform decides the size of an open window.
            let [width, height] = ui.size(nodes[0]);
            fresh.set(window, PropertyId::Width, px(width));
            fresh.set(window, PropertyId::Height, px(height));
            fresh.run();
            let (mut got, mut expected) = (Vec::new(), Vec::new());
            shown_frames(&ui, nodes[0], &mut got);
            shown_frames(&fresh, window, &mut expected);
            prop_assert_eq!(got, expected, "after {:?}", change);
            let min_size = |ui: &Ui, node| ui.headless.control(node).unwrap().min_size;
            prop_assert_eq!(min_size(&ui, nodes[0]), min_size(&fresh, window), "after {:?}", change);
        }
    }
}
