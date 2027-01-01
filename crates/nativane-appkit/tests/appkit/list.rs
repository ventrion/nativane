//! The Lists: where AppKit has their rows, what the keys and Tab do, and what becomes of a
//! row and of what the user does in it. That the rows follow their records is in the
//! conformance suite.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

use nativane_core::{
    Action, Align, Application, EventKind, NodeId, PropertyId, RowSource, ScrollAxis, SignalId,
    UsageError, Value, WidgetKind,
};
use objc2::msg_send;
use objc2::rc::{Retained, Weak, autoreleasepool};
use objc2_app_kit::{
    NSAccessibility, NSButton, NSEventModifierFlags, NSEventType, NSScrollView, NSScrollerStyle,
    NSSlider, NSView,
};
use objc2_foundation::NSPoint;

use crate::input::{outline, tracked_work};
use crate::native_host::{parent, two_fields};
use crate::scrolling::Bars;
use crate::select::with_open_menu;
use crate::slider::{DOWN, END, HOME, PAGE_DOWN, PAGE_UP, UP};
use crate::support::{BACK_TAB, Buttons, RETURN, TAB, Ui, handled, is_tracking, platform};
use crate::text_input::{change, compose, composed, insert, select, selection, shown};

crate::tests![
    rows_are_exact_at_the_end_of_all_pixels_that_there_may_be,
    only_rows_near_the_view_have_views_and_none_is_left_of_the_others,
    the_keys_scroll_the_list_and_tab_passes_through_the_rows_in_view,
    tab_goes_around_in_a_window_with_nothing_but_a_list,
    tab_goes_on_from_a_button_in_a_view_that_scrolls,
    tab_leaves_a_list_whose_controls_are_higher_than_its_rows,
    a_row_is_cut_off_and_its_view_moves_with_it,
    a_bar_that_takes_room_makes_the_rows_narrower,
    a_view_of_the_application_leaves_the_window_with_its_row,
    a_drag_or_an_open_menu_ends_with_its_row,
    a_pressed_button_in_a_row_that_moves_is_clicked_and_in_one_that_goes_is_not,
    a_composition_goes_on_in_a_row_that_moves_and_ends_with_one_that_goes,
    a_row_stays_whatever_in_it_has_the_focus,
    a_control_that_leaves_its_row_works_after_the_row_has_gone,
    a_row_that_is_taken_out_outlives_its_list_and_is_shown_elsewhere,
    a_list_that_is_first_in_a_dialog_gets_the_focus,
    a_list_in_a_scroll_view_scrolls_by_itself_and_with_it,
    a_disabled_list_scrolls_and_takes_no_focus,
    a_text_is_typed_in_a_row_that_is_out_of_view,
    the_ring_of_the_focus_stays_in_view,
    a_screen_reader_has_the_rows_in_view_and_their_places,
];

const NONE: NSEventModifierFlags = NSEventModifierFlags::empty();
const SHIFT: NSEventModifierFlags = NSEventModifierFlags::Shift;

fn px(pixels: f64) -> Value {
    nativane_core::Length::px(pixels).unwrap().into()
}

/// The nodes of a row: a Row with a Checkbox and another control.
#[derive(Clone, Copy, Debug)]
pub struct Nodes {
    pub row: NodeId,
    pub check: NodeId,
    pub other: NodeId,
}

struct Source {
    first: Rc<Cell<usize>>,
    kind: WidgetKind,
    align: Align,
    built: Rc<RefCell<Vec<(usize, Nodes)>>>,
}

impl RowSource for Source {
    fn build(&mut self, app: &Application, list: NodeId, place: usize, _: SignalId) -> bool {
        let number = place + self.first.get();
        let add = |parent, kind, set: &[(PropertyId, Value)]| {
            let node = app.create(kind).unwrap();
            for (property, value) in set {
                app.set(node, *property, value.clone()).unwrap();
            }
            handled(app.append(parent, node));
            node
        };
        let row = add(list, WidgetKind::Row, &[]);
        app.set(row, PropertyId::Align, self.align).unwrap();
        let name = format!("Task {number}");
        let check = add(
            row,
            WidgetKind::Checkbox,
            &[(PropertyId::Text, name.into())],
        );
        let other = add(row, self.kind, &[]);
        match self.kind {
            WidgetKind::Button => app.set(other, PropertyId::Text, "Delete").unwrap(),
            WidgetKind::ScrollView => {
                // Wider than the view, and nothing that takes the focus.
                let long = format!("Long text {number} ").repeat(10);
                add(other, WidgetKind::Label, &[(PropertyId::Text, long.into())]);
                app.set(other, PropertyId::Axis, ScrollAxis::Horizontal)
                    .unwrap();
                app.set(other, PropertyId::Width, px(80.0)).unwrap();
            }
            WidgetKind::Select | WidgetKind::RadioGroup => {
                let options = Value::Strings(["One", "Two"].map(str::to_owned).to_vec().into());
                app.set(other, PropertyId::Options, options).unwrap();
            }
            WidgetKind::Tabs => {
                for name in ["One", "Two"] {
                    let tab = add(other, WidgetKind::Tab, &[(PropertyId::Text, name.into())]);
                    add(tab, WidgetKind::Label, &[(PropertyId::Text, name.into())]);
                }
            }
            WidgetKind::Table => {
                add(
                    other,
                    WidgetKind::TableColumn,
                    &[(PropertyId::Text, "Name".into())],
                );
            }
            _ => {}
        }
        let nodes = Nodes { row, check, other };
        self.built.borrow_mut().push((number, nodes));
        true
    }

    fn keys(&mut self, _: &Application, rows: Range<usize>) -> Vec<String> {
        let first = self.first.get();
        rows.map(|place| (place + first).to_string()).collect()
    }

    fn find(&mut self, _: &Application, keys: &[String]) -> Option<Vec<Option<usize>>> {
        let place = |key: &String| key.parse::<usize>().unwrap().checked_sub(self.first.get());
        Some(keys.iter().map(place).collect())
    }

    fn refused(&mut self, _: &Application, error: UsageError) {
        panic!("{error}");
    }
}

/// What a test knows about the records of a List: which numbers they have, and the rows
/// that were built.
pub struct Records {
    first: Rc<Cell<usize>>,
    built: Rc<RefCell<Vec<(usize, Nodes)>>>,
}

impl Records {
    /// The row of the record with this number that was built last.
    #[track_caller]
    pub fn row(&self, number: usize) -> Nodes {
        let built = self.built.borrow();
        let mut rows = built.iter().rev();
        rows.find(|(n, _)| *n == number).expect("the row").1
    }
}

/// A List of 300 by 200 points with `count` records, and in each row a Checkbox and a
/// control of `kind`.
pub fn list_of(
    ui: &Ui,
    count: usize,
    height: f64,
    kind: WidgetKind,
    align: Align,
) -> (NodeId, Records) {
    let size = [
        (PropertyId::RowHeight, px(height)),
        (PropertyId::Height, px(200.0)),
        (PropertyId::Width, px(300.0)),
    ];
    let list = ui.node(WidgetKind::List, &size);
    let (first, built): (Rc<Cell<usize>>, Rc<RefCell<_>>) = Default::default();
    let source = Source {
        first: Rc::clone(&first),
        kind,
        align,
        built: Rc::clone(&built),
    };
    ui.app.set_list_records(list, count, source).unwrap();
    (list, Records { first, built })
}

/// A Window with a TextInput, a List and a TextInput, to which Tab goes on every Mac.
struct Scene {
    ui: Ui,
    window: NodeId,
    column: NodeId,
    before: NodeId,
    list: NodeId,
    after: NodeId,
    count: usize,
    records: Records,
}

impl Scene {
    fn new(count: usize, height: f64, kind: WidgetKind, align: Align) -> Scene {
        let ui = Ui::new();
        let [before, after] = [(); 2].map(|()| ui.node(WidgetKind::TextInput, &[]));
        let (list, records) = list_of(&ui, count, height, kind, align);
        let (window, column) = ui.window(&[before, list, after]);
        ui.settle();
        Scene {
            ui,
            window,
            column,
            before,
            list,
            after,
            count,
            records,
        }
    }

    #[track_caller]
    fn row(&self, number: usize) -> Nodes {
        self.records.row(number)
    }

    fn at(&self) -> f64 {
        position(&self.ui, self.list)
    }

    #[track_caller]
    fn scroll_to(&self, number: usize) {
        let action = Action::ScrollToKey(number.to_string());
        self.ui.app.perform(self.list, &action).unwrap();
        self.ui.settle();
    }

    /// The first records are gone, up to the one with this number.
    fn remove_up_to(&self, number: usize) {
        self.records.first.set(number);
        self.ui
            .app
            .reset_records(self.list, self.count - number)
            .unwrap();
    }

    fn focus(&self, node: NodeId) {
        self.ui.app.perform(node, &Action::Focus).unwrap();
        self.ui.settle();
    }

    #[track_caller]
    fn tab(&self, is_back: bool, what: &str, node: NodeId) {
        let (held, key) = if is_back {
            (SHIFT, BACK_TAB)
        } else {
            (NONE, TAB)
        };
        self.ui.press(self.window, held, key);
        assert!(self.ui.is_focused(node), "{what}");
        self.ui.settle();
        assert!(self.ui.is_focused(node), "{what} keeps it");
    }

    /// Those of a row at which Tab stops, by the setting of the user.
    fn stops(&self, number: usize) -> Vec<NodeId> {
        let row = self.row(number);
        match platform().isFullKeyboardAccessEnabled() {
            true => vec![row.check, row.other],
            false => vec![row.other],
        }
    }
}

fn native(ui: &Ui, list: NodeId) -> Retained<NSScrollView> {
    ui.view(list).downcast().unwrap()
}

/// How far a List is scrolled, for AppKit.
fn position(ui: &Ui, list: NodeId) -> f64 {
    native(ui, list).contentView().bounds().origin.y
}

/// Scrolls as AppKit does for the user.
fn scroll(ui: &Ui, list: NodeId, y: f64) {
    let view = native(ui, list);
    let clip = view.contentView();
    clip.scrollToPoint(NSPoint::new(0.0, y));
    view.reflectScrolledClipView(&clip);
}

/// The views around the rows.
fn items(ui: &Ui, list: NodeId) -> Vec<Retained<NSView>> {
    let content = native(ui, list).documentView().unwrap();
    content.subviews().to_vec()
}

fn is_same(one: &NSView, other: &NSView) -> bool {
    std::ptr::eq(one, other)
}

fn rows_are_exact_at_the_end_of_all_pixels_that_there_may_be() {
    let scene = Scene::new(100_000, 300.0, WidgetKind::TextInput, Align::Center);
    let ui = &scene.ui;
    let top = ui.observe(scene.list).window_frame.y;
    // The one with the focus stays, and says where it is.
    let kept = scene.row(0);
    ui.listen(kept.other, EventKind::Change);
    scene.focus(kept.other);
    scene.scroll_to(99_999);
    // The row is higher than the view, which shows its beginning, and then its end.
    assert_eq!(scene.at(), 29_999_700.0);
    scroll(ui, scene.list, 29_999_800.0);
    ui.settle();
    let last = scene.row(99_999);
    let observed = ui.observe(last.row);
    assert_eq!(observed.frame.y, 29_999_700.0);
    assert_eq!(observed.window_frame.y, top + 200.0 - 300.0);
    assert_eq!(observed.frame.height, 300.0);
    // Where AppKit has it.
    let field = ui.view(last.other);
    let content = ui.native(scene.window).contentView().unwrap();
    let place = field.alignmentRectForFrame(field.frame()).origin;
    let place = parent(&field)
        .unwrap()
        .convertPoint_toView(place, Some(&content));
    let observed = ui.observe(last.other).window_frame;
    assert_eq!((place.x, place.y), (observed.x, observed.y));
    let observed = ui.observe(kept.row);
    assert_eq!(observed.frame.y, 0.0);
    assert_eq!(observed.window_frame.y, top - 29_999_800.0);
    assert!(ui.is_focused(kept.other));
    assert!(ui.app.is_out_of_view(kept.other).unwrap());
    // What is typed still reaches it, and Tab goes on from its last control to what is in
    // view.
    insert(ui, kept.other, "a");
    assert_eq!(ui.events(1), [change(kept.other, "a")]);
    scroll(ui, scene.list, 29_999_800.0);
    ui.settle();
    let stops = scene.stops(99_999);
    scene.tab(false, "the first in view", stops[0]);
}

fn only_rows_near_the_view_have_views_and_none_is_left_of_the_others() {
    let scene = Scene::new(100_000, 5.0, WidgetKind::Button, Align::Center);
    let ui = &scene.ui;
    // All that touches views is in a pool that ends before they are waited for: what AppKit
    // autoreleases outside one, such as in the layout after the loop, lives as long as the
    // test.
    let seen = autoreleasepool(|_| {
        scene.scroll_to(50_000);
        // 40 rows are in view, with a margin of twice as many on both sides at most.
        let there = autoreleasepool(|_| items(ui, scene.list).len());
        assert!((40..=205).contains(&there), "{there}");
        // Thousands of rows come and go, in steps, pages and jumps.
        let mut seen: Vec<Weak<NSView>> = Vec::new();
        let before = scene.records.built.borrow().len();
        let mut n = 0;
        while scene.records.built.borrow().len() - before < 2_000 {
            autoreleasepool(|_| {
                let at = scene.at();
                match n % 3 {
                    0 => scroll(ui, scene.list, at + 190.0),
                    1 => scroll(ui, scene.list, at + 30.0),
                    _ => scene.scroll_to((n * 7_919) % 90_000),
                }
                ui.settle();
                let items = items(ui, scene.list);
                assert!(items.len() <= 205, "{}", items.len());
                for item in items {
                    seen.extend(
                        item.subviews()
                            .iter()
                            .map(|view| Weak::from_retained(&view)),
                    );
                    seen.push(Weak::from_retained(&item));
                }
            });
            n += 1;
        }
        autoreleasepool(|_| {
            handled(ui.app.reset_records(scene.list, 0));
            ui.settle();
            assert_eq!(items(ui, scene.list).len(), 0);
        });
        seen
    });
    let left = || autoreleasepool(|_| seen.iter().filter(|view| view.load().is_some()).count());
    ui.wait_for("all views are gone", || left() == 0);
}

fn the_keys_scroll_the_list_and_tab_passes_through_the_rows_in_view() {
    // 5 rows are in view, and as many around them exist.
    let scene = Scene::new(1_000, 40.0, WidgetKind::TextInput, Align::Center);
    let ui = &scene.ui;
    scene.focus(scene.before);
    scene.tab(false, "the List", scene.list);
    let press = |key| {
        ui.press(scene.window, NONE, key);
        ui.settle();
        assert!(ui.is_focused(scene.list));
        scene.at()
    };
    let line = press(DOWN);
    assert!(line > 0.0 && line < 40.0, "{line}");
    assert_eq!(press(UP), 0.0);
    assert_eq!(press(UP), 0.0);
    assert_eq!(press(PAGE_DOWN), 200.0 - line);
    assert_eq!(press(END), 39_800.0);
    assert_eq!(press(PAGE_UP), 39_600.0 + line);
    assert_eq!(press(HOME), 0.0);

    scene.scroll_to(104);
    assert_eq!(scene.at(), 4_000.0);
    let stops: Vec<NodeId> = (100..105).flat_map(|n| scene.stops(n)).collect();
    for node in &stops {
        scene.tab(false, "the next in the rows", *node);
    }
    scene.tab(false, "what is behind the List", scene.after);
    assert_eq!(scene.at(), 4_000.0);
    for node in stops.iter().rev() {
        scene.tab(true, "the one before in the rows", *node);
    }
    scene.tab(true, "the List backwards", scene.list);
    scene.tab(true, "what is before the List", scene.before);
    scene.tab(true, "around the window", scene.after);
    assert_eq!(scene.at(), 4_000.0);

    // From a row that is kept out of view, Tab finishes that row, and goes on in view. It is
    // no place to go to once the focus has left it.
    let kept = scene.row(102);
    scene.focus(kept.check);
    scene.scroll_to(504);
    assert_eq!(scene.at(), 20_000.0);
    scene.tab(false, "the rest of the row", kept.other);
    let at = scene.at();
    assert!((102.0 * 40.0..=103.0 * 40.0).contains(&at), "{at}");
    scene.scroll_to(504);
    scene.tab(false, "the first in view", scene.stops(500)[0]);
    scene.tab(true, "the List, not the row that was kept", scene.list);
    assert_eq!(scene.at(), 20_000.0);
}

/// Without neighbours.
fn tab_goes_around_in_a_window_with_nothing_but_a_list() {
    let ui = Ui::new();
    let (list, records) = list_of(&ui, 3, 40.0, WidgetKind::TextInput, Align::Center);
    let (window, _) = ui.window(&[list]);
    ui.settle();
    let has_all = platform().isFullKeyboardAccessEnabled();
    let stops = (0..3).flat_map(|n| {
        let row = records.row(n);
        [row.check, row.other]
            .into_iter()
            .skip(usize::from(!has_all))
    });
    let all: Vec<NodeId> = std::iter::once(list).chain(stops).collect();
    ui.app.perform(list, &Action::Focus).unwrap();
    for node in all[1..].iter().chain([&list, &all[1]]) {
        ui.press(window, NONE, TAB);
        ui.settle();
        assert!(ui.is_focused(*node));
    }
    for node in [&list].into_iter().chain(all.iter().rev()) {
        ui.press(window, SHIFT, BACK_TAB);
        ui.settle();
        assert!(ui.is_focused(*node));
    }
}

/// A button leaves Tab to what is around it, which is the view that scrolls. That is to go
/// on from the button and not from the first control in it.
fn tab_goes_on_from_a_button_in_a_view_that_scrolls() {
    let ui = Ui::new();
    let (list, records) = list_of(&ui, 3, 40.0, WidgetKind::Checkbox, Align::Center);
    let view = ui.node(WidgetKind::ScrollView, &[(PropertyId::Height, px(60.0))]);
    let column = ui.node(WidgetKind::Column, &[]);
    let checks = [(); 4].map(|()| ui.text(WidgetKind::Checkbox, "one"));
    for check in checks {
        handled(ui.app.append(column, check));
    }
    handled(ui.app.append(view, column));
    let last = ui.node(WidgetKind::TextInput, &[]);
    let (window, _) = ui.window(&[list, view, last]);
    ui.settle();
    let of_rows = (0..3).flat_map(|n| {
        let row = records.row(n);
        [row.check, row.other]
    });
    let stops: Vec<NodeId> = of_rows.chain(checks).chain([last]).collect();
    let button: Retained<NSButton> = ui.view(stops[0]).downcast().unwrap();
    let _navigation = Buttons::new(&button);
    handled(ui.app.focus(stops[0]));
    ui.settle();
    for (number, node) in stops.iter().enumerate().skip(1) {
        ui.press(window, NONE, TAB);
        ui.settle();
        assert!(ui.is_focused(*node), "stop {number}");
    }
    for (number, node) in stops.iter().enumerate().rev().skip(1) {
        ui.press(window, SHIFT, BACK_TAB);
        ui.settle();
        assert!(ui.is_focused(*node), "stop {number} on the way back");
    }
}

/// Else each control would bring a part of the next row into view, to the last record.
fn tab_leaves_a_list_whose_controls_are_higher_than_its_rows() {
    for align in [Align::Center, Align::Start] {
        // 20 rows are in view, and each TextInput sticks out of its row.
        let scene = Scene::new(1_000, 10.0, WidgetKind::TextInput, align);
        let ui = &scene.ui;
        scene.scroll_to(119);
        assert_eq!(scene.at(), 1_000.0);
        assert!(ui.observe(scene.row(119).other).frame.height > 14.0);
        scene.focus(scene.before);
        scene.tab(false, "the List", scene.list);
        let stops: Vec<NodeId> = (100..120).flat_map(|n| scene.stops(n)).collect();
        for node in &stops {
            scene.tab(false, "the next in the rows", *node);
        }
        scene.tab(false, "what is behind the List", scene.after);
        for node in stops.iter().rev() {
            scene.tab(true, "the one before in the rows", *node);
        }
        scene.tab(true, "the List backwards", scene.list);
        assert_eq!(scene.at(), 1_000.0);
        // The same for the core, which scrolls no further than the row.
        let last = scene.row(120).other;
        ui.app.perform(last, &Action::ScrollTo).unwrap();
        ui.settle();
        assert_eq!(scene.at(), 1_010.0);
        scene.focus(last);
        assert_eq!(scene.at(), 1_010.0);
    }
}

fn a_row_is_cut_off_and_its_view_moves_with_it() {
    let scene = Scene::new(1_000, 12.0, WidgetKind::Button, Align::Center);
    let ui = &scene.ui;
    let kept = scene.row(3);
    let around = |node| parent(&ui.view(node)).unwrap();
    let (row, next) = (around(kept.other), around(scene.row(4).other));
    assert!(!is_same(&row, &next));
    assert!(ui.view(kept.other).frame().size.height > 12.0);
    assert!(row.clipsToBounds());
    let frame = row.frame();
    assert_eq!((frame.size.width, frame.size.height), (300.0, 12.0));
    assert_eq!((frame.origin.y, next.frame().origin.y), (36.0, 48.0));
    // What is cut off is not seen, and a click there is for the next row.
    let place = ui.view(kept.other).frame();
    let below = NSPoint::new(place.origin.x + place.size.width / 2.0, 12.5);
    let content = ui.native(scene.window).contentView().unwrap();
    let outside = parent(&content).unwrap();
    let hit = content
        .hitTest(row.convertPoint_toView(below, Some(&outside)))
        .unwrap();
    assert!(hit.isDescendantOf(&next) && !hit.isDescendantOf(&row));
    assert_eq!(ui.picture(kept.other).len() as f64, {
        12.0 * ui.native(scene.window).backingScaleFactor()
    });
    // Without the first record all move, and keep their views.
    scene.remove_up_to(1);
    ui.settle();
    assert_eq!(scene.row(3).row, kept.row);
    assert!(is_same(&around(kept.other), &row));
    assert_eq!(row.frame().origin.y, 24.0);
    scene.remove_up_to(500);
    ui.settle();
    assert!(parent(&row).is_none());
    // Hidden and shown again, the rows are where they were.
    let first = around(scene.row(500).check);
    ui.set(scene.list, PropertyId::Visible, false);
    ui.settle();
    assert!(first.isHiddenOrHasHiddenAncestor());
    assert_eq!(ui.app.observe(scene.row(500).row).unwrap(), None);
    ui.set(scene.list, PropertyId::Visible, true);
    ui.settle();
    assert!(!first.isHiddenOrHasHiddenAncestor());
    assert_eq!(ui.observe(scene.row(500).row).frame.y, 0.0);
}

fn a_bar_that_takes_room_makes_the_rows_narrower() {
    let bars = Bars::new();
    // The List opens with a bar that takes room.
    bars.choose(NSScrollerStyle::Legacy);
    let scene = Scene::new(1_000, 40.0, WidgetKind::Button, Align::Center);
    let ui = &scene.ui;
    // To the right edge of its row.
    ui.set(scene.row(0).other, PropertyId::Grow, 1.0);
    ui.settle();
    let widths = || {
        let row = scene.row(0);
        let item = parent(&ui.view(row.check)).unwrap();
        let rows = native(ui, scene.list).documentView().unwrap();
        [
            ui.observe(row.row).frame.width,
            item.frame().size.width,
            // AppKit takes no click outside of it.
            rows.frame().size.width,
        ]
    };
    let is_clickable_at_the_edge = |width: f64| {
        let item = parent(&ui.view(scene.row(0).check)).unwrap();
        let content = ui.native(scene.window).contentView().unwrap();
        let outside = parent(&content).unwrap();
        let edge = NSPoint::new(width - 2.0, 20.0);
        let hit = content.hitTest(item.convertPoint_toView(edge, Some(&outside)));
        hit.is_some_and(|hit| hit.isDescendantOf(&ui.view(scene.row(0).other)))
    };
    let clip = || native(ui, scene.list).contentView().frame().size.width;
    let narrow = clip();
    assert!((280.0..=290.0).contains(&narrow), "{narrow}");
    assert_eq!(widths(), [narrow; 3]);
    assert!(is_clickable_at_the_edge(narrow));
    bars.choose(NSScrollerStyle::Overlay);
    ui.settle();
    assert_eq!((clip(), widths()), (300.0, [300.0; 3]));
    assert!(is_clickable_at_the_edge(300.0));
    bars.choose(NSScrollerStyle::Legacy);
    ui.settle();
    assert_eq!((clip(), widths()), (narrow, [narrow; 3]));
    assert!(is_clickable_at_the_edge(narrow));
    // Also at the end of the rows.
    scene.scroll_to(999);
    assert_eq!(scene.at(), 39_800.0);
    bars.choose(NSScrollerStyle::Overlay);
    ui.settle();
    assert_eq!(ui.observe(scene.row(999).row).frame.width, 300.0);
}

/// It learns at once that it is in no window, and is free for the next row.
fn a_view_of_the_application_leaves_the_window_with_its_row() {
    let scene = Scene::new(1_000, 40.0, WidgetKind::NativeHost, Align::Stretch);
    let ui = &scene.ui;
    let host = scene.row(1).other;
    let (view, _fields) = two_fields();
    nativane_appkit::attach(&ui.app, host, &view).unwrap();
    ui.settle();
    assert!(view.window().is_some());
    scene.scroll_to(500);
    assert!(ui.app.kind(host).is_err(), "the row is there");
    assert!(view.window().is_none());
    assert!(parent(&view).is_none());
    let next = scene.row(500).other;
    nativane_appkit::attach(&ui.app, next, &view).unwrap();
    ui.settle();
    assert!(view.window().is_some());
    assert!(!view.isHiddenOrHasHiddenAncestor());
}

/// Nothing comes of them afterwards.
fn a_drag_or_an_open_menu_ends_with_its_row() {
    let scene = Scene::new(1_000, 40.0, WidgetKind::Slider, Align::Center);
    let ui = &scene.ui;
    let slider = scene.row(1).other;
    ui.listen(slider, EventKind::Change);
    ui.wait_for_mouse(scene.window);
    let control: Retained<NSSlider> = ui.view(slider).downcast().unwrap();
    let middle = ui.middle(slider);
    let at = |x: f64| NSPoint::new(middle.x + x, middle.y);
    ui.mouse(scene.window, NSEventType::LeftMouseDown, at(-72.0));
    ui.drag(scene.window, at(0.0));
    let (mut step, mut calls, mut last) = (0, 0, 0.0);
    ui.wait_for("the end of the drag", || {
        let is_done = !ui.app.is_turn_requested();
        if step == 0 && is_done && (40.0..=60.0).contains(&control.doubleValue()) {
            step = 1;
            scene.remove_up_to(500);
        } else if step == 1 && ui.app.kind(slider).is_err() && ui.appkit.view(slider).is_none() {
            step = 2;
            last = control.doubleValue();
            ui.take_events();
            ui.drag(scene.window, at(60.0));
        } else if step == 2 {
            calls += 1;
            if calls == 30 {
                step = 3;
                ui.mouse(scene.window, NSEventType::LeftMouseUp, at(60.0));
            }
        }
        step == 3 && !is_tracking()
    });
    ui.settle();
    assert_eq!(control.doubleValue(), last);
    assert_eq!(ui.take_events(), []);

    let scene = Scene::new(1_000, 40.0, WidgetKind::Select, Align::Center);
    let select = scene.row(1).other;
    scene.ui.listen(select, EventKind::Change);
    let (app, list, first) = (
        scene.ui.app.clone(),
        scene.list,
        Rc::clone(&scene.records.first),
    );
    with_open_menu(&scene.ui, select, move || {
        first.set(500);
        app.reset_records(list, 500).unwrap();
    });
    scene.ui.settle();
    assert!(scene.ui.app.kind(select).is_err());
    assert_eq!(scene.ui.take_events(), []);
}

fn a_pressed_button_in_a_row_that_moves_is_clicked_and_in_one_that_goes_is_not() {
    for goes in [false, true] {
        let scene = Scene::new(1_000, 40.0, WidgetKind::Button, Align::Center);
        let ui = &scene.ui;
        let button = scene.row(3).other;
        let clicks = ui.clicks(&[button]);
        ui.wait_for_mouse(scene.window);
        let place = ui.middle(button);
        ui.mouse(scene.window, NSEventType::LeftMouseDown, place);
        let (list, first) = (scene.list, if goes { 500 } else { 1 });
        let mut step = 0;
        ui.wait_for("the end", || {
            if step == 0 && is_tracking() {
                step = 1;
                scene.records.first.set(first);
                tracked_work(ui, move |app| {
                    app.reset_records(list, 1_000 - first).unwrap();
                });
            } else if step == 1 && !ui.app.is_turn_requested() {
                let view = ui.appkit.view(button);
                if view.is_none() == goes {
                    step = 2;
                    // Where it is by now.
                    let place = if goes { place } else { ui.middle(button) };
                    ui.mouse(scene.window, NSEventType::LeftMouseUp, place);
                }
            }
            step == 2 && !is_tracking()
        });
        ui.settle();
        assert_eq!(ui.app.kind(button).is_err(), goes);
        assert_eq!(clicks.count(), usize::from(!goes));
    }
}

fn a_composition_goes_on_in_a_row_that_moves_and_ends_with_one_that_goes() {
    let scene = Scene::new(1_000, 40.0, WidgetKind::TextInput, Align::Center);
    let ui = &scene.ui;
    let field = scene.row(3).other;
    ui.listen(field, EventKind::Change);
    scene.focus(field);
    compose(ui, field, "ni");
    scene.remove_up_to(2);
    ui.settle();
    assert_eq!(ui.observe(scene.row(3).row).frame.y, 40.0);
    scene.scroll_to(700);
    assert_eq!(composed(ui, field), Some(0..2));
    assert_eq!(ui.take_events(), []);
    insert(ui, field, "你");
    assert_eq!(ui.events(1), [change(field, "你")]);
    compose(ui, field, "hao");
    scene.remove_up_to(500);
    ui.settle();
    assert!(ui.app.kind(field).is_err());
    assert_eq!(ui.take_events(), []);
    let window = ui.native(scene.window);
    let focus = window.firstResponder().unwrap();
    assert!(std::ptr::addr_eq(&raw const *focus, &raw const *window));
}

/// `has_focus` keeps the row, and `observe` says the same.
fn a_row_stays_whatever_in_it_has_the_focus() {
    for kind in [
        WidgetKind::Button,
        WidgetKind::Checkbox,
        WidgetKind::Toggle,
        WidgetKind::TextInput,
        WidgetKind::Select,
        WidgetKind::RadioGroup,
        WidgetKind::Slider,
        WidgetKind::Table,
        WidgetKind::ScrollView,
        WidgetKind::NativeHost,
    ] {
        let scene = Scene::new(1_000, 60.0, kind, Align::Stretch);
        let ui = &scene.ui;
        let row = scene.row(0);
        let window = ui.native(scene.window);
        let (around, fields) = two_fields();
        match kind {
            // The backend lets it take the focus for a press of Tab, with the setting.
            WidgetKind::ScrollView => {
                scene.focus(row.check);
                if !platform().isFullKeyboardAccessEnabled() {
                    continue;
                }
                scene.tab(false, "the ScrollView", row.other);
            }
            WidgetKind::NativeHost => {
                nativane_appkit::attach(&ui.app, row.other, &around).unwrap();
                ui.settle();
                window.makeFirstResponder(Some(&fields[1]));
            }
            _ => scene.focus(row.other),
        }
        let focus = window.firstResponder().unwrap();
        scene.scroll_to(500);
        assert!(ui.app.kind(row.other).is_ok(), "{kind:?}: the row has gone");
        assert!(ui.is_focused(row.other), "{kind:?}");
        assert_eq!(window.firstResponder().unwrap(), focus, "{kind:?}");
        for node in [row.row, row.check, scene.list] {
            assert!(!ui.is_focused(node), "{kind:?}");
        }
        // Moving is no reason either.
        let records = 1_000;
        handled(ui.app.reset_records(scene.list, records));
        ui.settle();
        assert!(ui.is_focused(row.other), "{kind:?}");
        // It goes once it has it no more.
        scene.focus(scene.list);
        scene.scroll_to(700);
        assert!(ui.app.kind(row.other).is_err(), "{kind:?}: the row is left");
        assert!(ui.is_focused(scene.list), "{kind:?}");
    }
}

fn a_control_that_leaves_its_row_works_after_the_row_has_gone() {
    for kind in [
        WidgetKind::TextInput,
        WidgetKind::Slider,
        WidgetKind::Select,
        WidgetKind::Checkbox,
    ] {
        let scene = Scene::new(1_000, 40.0, kind, Align::Center);
        let ui = &scene.ui;
        let row = scene.row(1);
        ui.listen(row.other, EventKind::Change);
        handled(ui.app.append(scene.column, row.other));
        ui.settle();
        let view = ui.view(row.other);
        scene.remove_up_to(500);
        ui.settle();
        assert!(ui.app.kind(row.row).is_err(), "{kind:?}");
        assert!(is_same(&view, &ui.view(row.other)));
        let content = ui.native(scene.window).contentView().unwrap();
        assert!(is_same(&parent(&view).unwrap(), &content), "{kind:?}");
        let value = match kind {
            WidgetKind::TextInput => Value::from("new"),
            WidgetKind::Slider => Value::F64(30.0),
            _ => Value::from("Two"),
        };
        let action = match kind {
            WidgetKind::Checkbox => Action::Toggle,
            _ => Action::SetValue(value.clone()),
        };
        ui.app.perform(row.other, &action).unwrap();
        let value = match kind {
            WidgetKind::Checkbox => Value::Bool(true),
            _ => value,
        };
        let expected = (row.other, EventKind::Change, Some(value));
        assert_eq!(ui.events(1), [expected], "{kind:?}");
    }
}

/// With turns between all of it.
fn a_row_that_is_taken_out_outlives_its_list_and_is_shown_elsewhere() {
    for between in [false, true] {
        let scene = Scene::new(1_000, 40.0, WidgetKind::TextInput, Align::Center);
        let ui = &scene.ui;
        let pause = || {
            if between {
                ui.settle();
            }
        };
        let row = scene.row(1);
        ui.listen(row.other, EventKind::Change);
        scene.focus(row.other);
        let item = parent(&ui.view(row.other)).unwrap();
        handled(ui.app.detach(row.row));
        pause();
        ui.set(row.check, PropertyId::Text, "Another text");
        pause();
        handled(ui.app.destroy(scene.list));
        pause();
        handled(ui.app.append(scene.column, row.row));
        ui.settle();
        let content = ui.native(scene.window).contentView().unwrap();
        for node in [row.check, row.other] {
            let view = ui.view(node);
            assert!(is_same(&parent(&view).unwrap(), &content));
            assert!(!view.isHiddenOrHasHiddenAncestor());
            assert!(ui.observe(node).frame.width > 0.0);
        }
        assert!(parent(&item).is_none());
        assert_eq!(ui.value(row.check, PropertyId::Text), "Another text".into());
        scene.focus(row.other);
        insert(ui, row.other, "x");
        assert_eq!(ui.events(1), [change(row.other, "x")]);
    }
}

fn a_list_that_is_first_in_a_dialog_gets_the_focus() {
    let ui = Ui::new();
    let (window, _) = ui.window(&[]);
    ui.settle();
    let dialog = ui.app.create(WidgetKind::Dialog).unwrap();
    let column = ui.app.create(WidgetKind::Column).unwrap();
    handled(ui.app.append(dialog, column));
    let (list, records) = list_of(&ui, 100, 40.0, WidgetKind::Button, Align::Center);
    let ok = ui.text(WidgetKind::Button, "OK");
    ui.set(ok, PropertyId::Primary, true);
    for node in [list, ok] {
        handled(ui.app.append(column, node));
    }
    ui.app.open(dialog, window).unwrap();
    ui.wait_for("the List", || ui.is_focused(list));
    ui.settle();
    let row = records.row(1);
    ui.listen(ok, EventKind::Click);
    ui.listen(row.other, EventKind::Click);
    // The List and a Checkbox do not take Return, a Button in a row does.
    for (node, pressed) in [(list, ok), (row.check, ok), (row.other, row.other)] {
        ui.app.perform(node, &Action::Focus).unwrap();
        ui.settle();
        ui.press(dialog, NONE, RETURN);
        assert_eq!(ui.events(1), [(pressed, EventKind::Click, None)]);
    }
}

fn a_list_in_a_scroll_view_scrolls_by_itself_and_with_it() {
    let ui = Ui::new();
    let high = [(PropertyId::Height, px(150.0))];
    let [above, below] = [(); 2].map(|()| ui.node(WidgetKind::TextInput, &high));
    let (list, records) = list_of(&ui, 1_000, 40.0, WidgetKind::TextInput, Align::Center);
    let column = ui.app.create(WidgetKind::Column).unwrap();
    for node in [above, list, below] {
        handled(ui.app.append(column, node));
    }
    let view = ui.app.create(WidgetKind::ScrollView).unwrap();
    handled(ui.app.append(view, column));
    let window = ui.app.create(WidgetKind::Window).unwrap();
    ui.length(window, PropertyId::Width, 300.0);
    ui.length(window, PropertyId::Height, 200.0);
    handled(ui.app.append(window, view));
    ui.settle();
    let positions = || [position(&ui, view), position(&ui, list)];
    let top = |node| ui.observe(node).window_frame.y;
    let focus = |node| {
        ui.app.perform(node, &Action::Focus).unwrap();
        ui.settle();
    };
    // The last row of the List that is in view: the outer view shows it, and the List stays.
    let last = records.row(4);
    focus(last.other);
    let [outer, inner] = positions();
    assert!((140.0..=150.0).contains(&outer), "{outer}");
    assert_eq!(inner, 0.0);
    // And the next one scrolls the List alone.
    focus(records.row(5).other);
    let [outer, inner] = positions();
    assert_eq!(outer, 150.0);
    assert!((30.0..=40.0).contains(&inner), "{inner}");
    assert!(top(records.row(5).row) >= 150.0);
    // Tab leaves the view through the List, and comes to the List itself from behind when
    // it has nothing else.
    scroll(&ui, list, 40.0);
    ui.settle();
    ui.press(window, NONE, TAB);
    ui.settle();
    assert!(ui.is_focused(below));
    ui.app.reset_records(list, 0).unwrap();
    ui.settle();
    ui.press(window, SHIFT, BACK_TAB);
    assert!(ui.is_focused(list));
    // At its end the List leaves a key to the view around it.
    let before = positions()[0];
    ui.press(window, NONE, HOME);
    assert!(before > 0.0 && positions()[0] == 0.0);
}

fn a_disabled_list_scrolls_and_takes_no_focus() {
    let scene = Scene::new(1_000, 40.0, WidgetKind::TextInput, Align::Center);
    let ui = &scene.ui;
    scene.focus(scene.list);
    ui.set(scene.list, PropertyId::Enabled, false);
    ui.settle();
    assert!(!ui.is_focused(scene.list));
    scroll(ui, scene.list, 4_000.0);
    ui.settle();
    assert_eq!(ui.observe(scene.row(100).row).frame.y, 4_000.0);
    scene.focus(scene.before);
    scene.tab(false, "past the List", scene.after);
    ui.set(scene.list, PropertyId::Enabled, true);
    ui.settle();
    scene.focus(scene.before);
    scene.tab(false, "the List again", scene.list);
}

/// What is typed in a row stays with it, wherever the row goes.
fn a_text_is_typed_in_a_row_that_is_out_of_view() {
    let scene = Scene::new(1_000, 40.0, WidgetKind::TextInput, Align::Center);
    let ui = &scene.ui;
    let field = scene.row(3).other;
    ui.listen(field, EventKind::Change);
    scene.focus(field);
    insert(ui, field, "one");
    assert_eq!(ui.events(1), [change(field, "one")]);
    scene.remove_up_to(1);
    ui.settle();
    assert_eq!(scene.row(3).other, field);
    scene.scroll_to(700);
    select(ui, field, 1..2);
    insert(ui, field, " two ");
    assert_eq!(ui.events(1), [change(field, "o two e")]);
    assert_eq!(shown(ui, field), "o two e");
    assert_eq!(selection(ui, field), 6..6);
}

/// Along the edge of what is in view, also after the keys have scrolled.
fn the_ring_of_the_focus_stays_in_view() {
    let scene = Scene::new(1_000, 40.0, WidgetKind::Button, Align::Center);
    let ui = &scene.ui;
    scene.focus(scene.list);
    let content = native(ui, scene.list).documentView().unwrap();
    for (key, top) in [(HOME, 0.0), (END, 39_800.0)] {
        ui.press(scene.window, NONE, key);
        ui.settle();
        let ring = content.focusRingMaskBounds();
        assert_eq!((ring.origin.x, ring.origin.y), (4.0, top + 4.0));
        assert_eq!((ring.size.width, ring.size.height), (292.0, 192.0));
    }
}

fn a_screen_reader_has_the_rows_in_view_and_their_places() {
    let scene = Scene::new(100_000, 40.0, WidgetKind::Button, Align::Center);
    let ui = &scene.ui;
    ui.set(scene.list, PropertyId::AccessibleLabel, "Tasks");
    ui.set(scene.list, PropertyId::AccessibleDescription, "Of today");
    ui.settle();
    scene.scroll_to(503);
    let content = native(ui, scene.list).documentView().unwrap();
    let texts = [
        content.accessibilityRole().map(|role| role.to_string()),
        content.accessibilityLabel().map(|text| text.to_string()),
        content.accessibilityHelp().map(|text| text.to_string()),
    ];
    let expected = ["AXTable", "Tasks", "Of today"].map(|text| Some(text.to_owned()));
    assert_eq!(texts, expected);
    assert_eq!(content.accessibilityRowCount(), 100_000);
    let seen = || outline(&content).replace(" ()", "").replace("()", "");
    let names = |numbers: Range<usize>| {
        let rows: Vec<_> = numbers.map(|n| format!("(Task {n} Delete)")).collect();
        format!("Tasks({})", rows.join(" "))
    };
    // From 499 to 503, and none of those around the view.
    assert_eq!(seen(), names(499..504));
    let places = || -> Vec<isize> {
        let rows = content.accessibilityRows().unwrap();
        let place = |row: &NSView| {
            let role = row.accessibilityRole().map(|role| role.to_string());
            assert_eq!(role.as_deref(), Some("AXRow"));
            row.accessibilityIndex()
        };
        let rows = rows.iter().map(|row| {
            let row: Retained<objc2::runtime::AnyObject> = Retained::into(row);
            row.downcast::<NSView>().unwrap()
        });
        rows.map(|row| place(&row)).collect()
    };
    assert_eq!(places(), [499, 500, 501, 502, 503]);
    // The way back, from a control to the List.
    let check = ui.view(scene.row(500).check);
    // SAFETY: a view takes part in the accessibility.
    let row = unsafe {
        nativane_appkit::objc2_app_kit::NSAccessibilityUnignoredAncestor(&parent(&check).unwrap())
    };
    let row = row.unwrap().downcast::<NSView>().unwrap();
    assert_eq!(row.accessibilityIndex(), 500);
    // SAFETY: as above.
    let list: Option<Retained<objc2::runtime::AnyObject>> =
        unsafe { msg_send![&*row, accessibilityParent] };
    assert!(std::ptr::addr_eq(
        &raw const *list.unwrap(),
        &raw const *content
    ));
    // A row that has moved says its new place, and one with a name is a group in it.
    scene.remove_up_to(1);
    ui.set(scene.row(501).row, PropertyId::AccessibleLabel, "Urgent");
    ui.settle();
    assert_eq!(places(), [499, 500, 501, 502, 503]);
    let grouped = names(500..505).replace("(Task 501 Delete)", "(Urgent(Task 501 Delete))");
    assert_eq!(seen(), grouped);
    // The one with the focus is found wherever it is.
    scene.focus(scene.row(500).other);
    scene.scroll_to(60_000);
    assert_eq!(places()[0], 499);
    assert_eq!(places().len(), 6);
}
