//! Tabs: which page is on the screen, where clicks, keys and the focus go, and what a
//! screen reader finds.

use nativane_appkit::objc2_app_kit::{
    NSAccessibility, NSAccessibilityTabButtonSubrole, NSAccessibilityTabGroupRole, NSAppearance,
    NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSControl,
    NSEventModifierFlags, NSEventType, NSScrollView, NSSegmentedControl, NSTextField, NSView,
};
use nativane_core::{Action, ActionError, Align, EventKind, NodeId, PropertyId, Value, WidgetKind};
use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::{NSPoint, NSRect, NSString};

use crate::list::list_of;
use crate::slider::{DOWN, END, HOME};
use crate::support::{
    BEGAN, Buttons, ENDED, Key, RETURN, SPACE, Seen, TAB, Ui, handled, swipe, wheel,
};
use crate::text_area;
use crate::text_input::{change, compose, composed, select, selection, shown};

crate::tests![
    the_page_that_the_value_names_is_shown_in_the_box,
    a_click_chooses_a_page_unless_it_is_disabled,
    the_keys_choose_a_page_and_pass_over_those_that_are_disabled,
    a_key_for_the_focus_or_a_menu_changes_no_page,
    tab_goes_to_the_row_and_through_the_page_that_is_shown,
    without_keyboard_navigation_tab_goes_to_the_page,
    the_focus_is_that_of_the_tabs_as_long_as_they_can_take_it,
    a_composition_ends_with_its_page,
    all_tabs_can_be_reached_in_a_narrow_frame,
    tabs_that_are_cut_off_are_scrolled_into_view,
    the_wheel_shifts_a_row_that_is_cut_off,
    tab_brings_the_row_into_view,
    the_row_is_placed_by_its_alignment_rectangle,
    a_field_that_leaves_the_page_keeps_the_focus,
    nothing_sticks_out_of_a_page_or_of_the_tabs,
    pages_in_pages_views_and_rows_work_like_any_other,
    a_widget_on_a_page_that_is_not_shown_stays_there,
    a_dialog_gives_its_first_focus_to_what_tab_reaches,
    tabs_can_be_read_in_both_looks,
    a_screen_reader_finds_the_tabs_and_the_page,
];

const LEFT: Key = Key("\u{f702}", 123);
const RIGHT: Key = Key("\u{f703}", 124);
const NONE: NSEventModifierFlags = NSEventModifierFlags::empty();

/// A page, the label on it and its text field.
#[derive(Clone, Copy)]
pub struct Page {
    pub tab: NodeId,
    pub label: NodeId,
    pub input: NodeId,
}

/// Tabs with a page for each name, that note their changes.
pub fn tabs(ui: &Ui, names: &[&str]) -> (NodeId, Vec<Page>) {
    let node = ui.app.create(WidgetKind::Tabs).unwrap();
    ui.listen(node, EventKind::Change);
    let pages = names.iter().map(|name| {
        let tab = ui.text(WidgetKind::Tab, name);
        let column = ui.app.create(WidgetKind::Column).unwrap();
        let label = ui.text(WidgetKind::Label, "Some words");
        let input = ui.app.create(WidgetKind::TextInput).unwrap();
        for child in [label, input] {
            handled(ui.app.append(column, child));
        }
        handled(ui.app.append(tab, column));
        handled(ui.app.append(node, tab));
        Page { tab, label, input }
    });
    let pages = pages.collect();
    (node, pages)
}

fn row_in(view: &NSView) -> Retained<NSSegmentedControl> {
    let mut found = view.subviews().to_vec().into_iter();
    found.find_map(|view| view.downcast().ok()).unwrap()
}

/// What AppKit tells a screen reader of the tabs.
fn segments(row: &NSSegmentedControl) -> Vec<Retained<AnyObject>> {
    let told = row.cell().unwrap().accessibilityChildren().unwrap();
    told.to_vec()
}

/// Where a tab is in the window.
pub fn place_of_tab(ui: &Ui, node: NodeId, tab: usize) -> NSRect {
    let row = row_in(&ui.view(node));
    // Up to macOS 15 AppKit has the old places until it lays out the window, which it does
    // not do for one behind others.
    row.layoutSubtreeIfNeeded();
    let segments = segments(&row);
    // SAFETY: the segments take part in the accessibility.
    let place: NSRect = unsafe { msg_send![&*segments[tab], accessibilityFrame] };
    row.window().unwrap().convertRectFromScreen(place)
}

pub fn middle_of_tab(ui: &Ui, node: NodeId, tab: usize) -> NSPoint {
    let place = place_of_tab(ui, node, tab);
    NSPoint::new(
        place.origin.x + place.size.width / 2.0,
        place.origin.y + place.size.height / 2.0,
    )
}

fn chosen(node: NodeId, name: &str) -> Seen {
    (node, EventKind::Change, Some(Value::String(name.into())))
}

/// Tabs between two buttons.
struct Scene {
    ui: Ui,
    window: NodeId,
    column: NodeId,
    above: NodeId,
    tabs: NodeId,
    pages: Vec<Page>,
    below: NodeId,
}

impl Scene {
    fn new(names: &[&str]) -> Scene {
        let ui = Ui::new();
        let above = ui.text(WidgetKind::Button, "above");
        let (node, pages) = tabs(&ui, names);
        let below = ui.text(WidgetKind::Button, "below");
        let (window, column) = ui.window(&[above, node, below]);
        ui.length(window, PropertyId::Width, 500.0);
        ui.settle();
        Scene {
            ui,
            window,
            column,
            above,
            tabs: node,
            pages,
            below,
        }
    }

    fn row(&self) -> Retained<NSSegmentedControl> {
        row_in(&self.ui.view(self.tabs))
    }

    fn focus(&self, node: NodeId) {
        handled(self.ui.app.focus(node));
        self.ui.settle();
        assert!(self.ui.is_focused(node));
    }

    fn set(&self, value: &str) {
        self.ui.set(self.tabs, PropertyId::Value, value);
        self.ui.settle();
    }

    fn click_tab(&self, tab: usize) {
        let place = middle_of_tab(&self.ui, self.tabs, tab);
        click(&self.ui, self.window, place);
    }

    fn press(&self, key: Key) {
        self.ui.press(self.window, NONE, key);
        self.ui.settle();
    }

    /// What AppKit does for a Tab, or a Tab with Shift.
    fn tab(&self, is_forward: bool) {
        let native = self.ui.native(self.window);
        let focus = native.firstResponder().unwrap();
        let view = focus.downcast::<NSView>().unwrap();
        // The editor of a field is in that, and stands for it.
        // SAFETY: the returned pointer holds the view.
        let around = |view: &Retained<NSView>| unsafe { view.superview() };
        let mut above = std::iter::successors(Some(view.clone()), around);
        let field = above.find(|view| view.downcast_ref::<NSTextField>().is_some());
        let view = field.unwrap_or(view);
        match is_forward {
            true => native.selectKeyViewFollowingView(&view),
            false => native.selectKeyViewPrecedingView(&view),
        }
        self.ui.settle();
    }

    /// The one page that can be seen, whose tab is the chosen one.
    #[track_caller]
    fn shown(&self) -> Option<usize> {
        let children = self.ui.app.children(self.tabs).unwrap();
        let is_seen = |node| !self.ui.view(node).isHiddenOrHasHiddenAncestor();
        let pages = self.pages.iter().enumerate();
        let shown: Vec<_> = pages
            .filter(|(_, page)| children.contains(&page.tab) && is_seen(page.tab))
            .collect();
        assert!(shown.len() <= 1, "{} pages", shown.len());
        let (index, page) = shown.first()?;
        assert!(is_seen(page.input));
        let visible = children
            .iter()
            .filter(|tab| self.ui.value(**tab, PropertyId::Visible) == Value::Bool(true));
        let place = visible.clone().position(|tab| *tab == page.tab).unwrap();
        let row = self.row();
        assert_eq!(row.selectedSegment(), place.cast_signed());
        assert_eq!(row.segmentCount(), visible.count().cast_signed());
        Some(*index)
    }

    /// The user has just chosen this page, and the application has heard of it once.
    #[track_caller]
    fn assert_chosen(&self, page: usize, name: &str) {
        assert_eq!(self.ui.events(1), [chosen(self.tabs, name)]);
        assert_eq!(self.shown(), Some(page));
    }
}

fn click(ui: &Ui, window: NodeId, place: NSPoint) {
    ui.wait_for_mouse(window);
    ui.mouse(window, NSEventType::LeftMouseDown, place);
    ui.mouse(window, NSEventType::LeftMouseUp, place);
    // It has reached the control once a later one has arrived.
    ui.wait_for_mouse(window);
    ui.settle();
}

fn the_page_that_the_value_names_is_shown_in_the_box() {
    let scene = Scene::new(&["One", "Two", "Three"]);
    let ui = &scene.ui;
    ui.length(scene.pages[2].input, PropertyId::Height, 150.0);
    ui.settle();
    let all = ui.observe(scene.tabs).window_frame;
    for (value, page) in [("", 0), ("Two", 1), ("Three", 2), ("Four", 0)] {
        scene.set(value);
        assert_eq!(scene.shown(), Some(page), "{value}");
        assert_eq!(ui.observe(scene.tabs).window_frame, all);
        // The box has room for all, and the page is in it below the tabs.
        let page = ui.observe(scene.pages[page].tab).window_frame;
        assert!(page.height > 160.0, "{page:?}");
        assert!(page.x > all.x && page.x + page.width < all.x + all.width);
        assert!(page.y + page.height < all.y + all.height);
        let row = scene.row();
        assert!(page.y >= all.y + row.frame().size.height, "{page:?}");
    }
    // The tabs are in the middle, as in an NSTabView.
    let [first, last] = [0, 2].map(|tab| place_of_tab(ui, scene.tabs, tab));
    let row = ui
        .view(scene.tabs)
        .convertRect_toView(scene.row().frame(), None);
    let middle = (first.origin.x + last.origin.x + last.size.width) / 2.0;
    assert!((middle - row.origin.x - row.size.width / 2.0).abs() <= 1.0);
    assert!((middle - all.x - all.width / 2.0).abs() <= 1.0, "{middle}");
    assert_eq!(ui.take_events(), []);
}

fn a_click_chooses_a_page_unless_it_is_disabled() {
    let scene = Scene::new(&["One", "Two", "Three"]);
    let ui = &scene.ui;
    ui.set(scene.pages[2].tab, PropertyId::Enabled, false);
    ui.settle();
    scene.focus(scene.above);
    scene.click_tab(2);
    scene.click_tab(0);
    assert_eq!(ui.take_events(), []);
    assert_eq!(scene.shown(), Some(0));
    scene.click_tab(1);
    scene.assert_chosen(1, "Two");
    // As with every button, a click takes no focus.
    assert!(ui.is_focused(scene.above));
    // The application may show a page that the user cannot choose.
    scene.set("Three");
    assert_eq!(scene.shown(), Some(2));
    scene.click_tab(1);
    scene.assert_chosen(1, "Two");
    ui.set(scene.tabs, PropertyId::Enabled, false);
    ui.settle();
    scene.click_tab(0);
    assert_eq!(scene.shown(), Some(1));
    assert_eq!(ui.take_events(), [], "a disabled row");
    let refused = ui.app.perform(scene.tabs, &Action::SetValue("One".into()));
    assert!(refused.is_err());
    // Nor does the box do anything.
    let page = ui.observe(scene.pages[1].tab).window_frame;
    let content = ui.native(scene.window).contentView().unwrap();
    let edge = NSPoint::new(page.x - 1.0, page.y + page.height / 2.0);
    ui.set(scene.tabs, PropertyId::Enabled, true);
    ui.settle();
    scene.focus(scene.above);
    click(ui, scene.window, content.convertPoint_toView(edge, None));
    assert!(ui.is_focused(scene.above));
    assert_eq!(ui.take_events(), []);
}

fn the_keys_choose_a_page_and_pass_over_those_that_are_disabled() {
    let scene = Scene::new(&["A", "B", "C", "D"]);
    let ui = &scene.ui;
    ui.set(scene.pages[1].tab, PropertyId::Enabled, false);
    ui.set(scene.pages[3].tab, PropertyId::Visible, false);
    ui.settle();
    scene.focus(scene.tabs);
    for (key, page, name) in [
        (RIGHT, 2, "C"),
        (LEFT, 0, "A"),
        (END, 2, "C"),
        (HOME, 0, "A"),
    ] {
        scene.press(key);
        scene.assert_chosen(page, name);
        assert!(ui.is_focused(scene.tabs));
    }
    // There is none before the first one, and Space has nothing to choose.
    for key in [LEFT, HOME, SPACE] {
        scene.press(key);
        assert_eq!(scene.shown(), Some(0));
    }
    scene.press(END);
    scene.assert_chosen(2, "C");
    scene.press(RIGHT);
    scene.press(SPACE);
    assert_eq!(scene.shown(), Some(2));
    assert_eq!(ui.take_events(), []);
}

/// macOS has no key for the pages from inside one: Ctrl with Tab moves the focus. Return
/// is for the primary button, and what has no use here for the view around.
fn a_key_for_the_focus_or_a_menu_changes_no_page() {
    let scene = Scene::new(&["A", "B"]);
    let ui = &scene.ui;
    ui.set(scene.below, PropertyId::Primary, true);
    ui.listen(scene.below, EventKind::Click);
    ui.settle();
    scene.focus(scene.pages[0].input);
    ui.press(scene.window, NSEventModifierFlags::Control, TAB);
    ui.settle();
    assert_eq!(scene.shown(), Some(0));
    scene.focus(scene.tabs);
    ui.press(scene.window, NSEventModifierFlags::Control, TAB);
    ui.settle();
    assert_eq!(scene.shown(), Some(0));
    scene.focus(scene.tabs);
    scene.press(DOWN);
    ui.press(scene.window, NSEventModifierFlags::Command, RIGHT);
    ui.settle();
    assert_eq!(scene.shown(), Some(0));
    assert_eq!(ui.take_events(), []);
    scene.press(RETURN);
    assert_eq!(ui.events(1), [(scene.below, EventKind::Click, None)]);
}

fn tab_goes_to_the_row_and_through_the_page_that_is_shown() {
    let scene = Scene::new(&["One", "Two"]);
    let ui = &scene.ui;
    scene.set("Two");
    let _navigation = Buttons::new(&scene.row());
    let above: Retained<NSControl> = ui.view(scene.above).downcast().unwrap();
    let _others = Buttons::new(&above);
    scene.focus(scene.above);
    let order = [scene.tabs, scene.pages[1].input, scene.below];
    for node in order {
        scene.tab(true);
        assert!(ui.is_focused(node));
    }
    for node in [order[1], order[0], scene.above] {
        scene.tab(false);
        assert!(ui.is_focused(node));
    }
    // Without a page they take no focus.
    for page in &scene.pages {
        ui.set(page.tab, PropertyId::Visible, false);
    }
    ui.settle();
    scene.tab(true);
    assert!(ui.is_focused(scene.below));
    let refused = ui.app.perform(scene.tabs, &Action::Focus);
    assert!(
        matches!(refused, Err(ActionError::Failed(_))),
        "{refused:?}"
    );
}

fn without_keyboard_navigation_tab_goes_to_the_page() {
    if Ui::new().has_keyboard_navigation() {
        return;
    }
    let scene = Scene::new(&["One", "Two"]);
    let ui = &scene.ui;
    let last = ui.app.create(WidgetKind::TextInput).unwrap();
    handled(ui.app.append(scene.column, last));
    scene.set("Two");
    // `focus` works all the same, and Tab goes on from there.
    scene.focus(scene.tabs);
    scene.tab(true);
    assert!(ui.is_focused(scene.pages[1].input));
    scene.tab(true);
    assert!(ui.is_focused(last));
    scene.tab(true);
    assert!(ui.is_focused(scene.pages[1].input));
}

fn the_focus_is_that_of_the_tabs_as_long_as_they_can_take_it() {
    let scene = Scene::new(&["One", "Two", "Three"]);
    let ui = &scene.ui;
    let [first, second, third] = [0, 1, 2].map(|page: usize| scene.pages[page]);
    scene.focus(first.input);
    scene.set("Two");
    assert!(ui.is_focused(scene.tabs));
    scene.set("Three");
    assert!(ui.is_focused(scene.tabs));
    ui.app.destroy(third.tab).unwrap();
    ui.settle();
    assert_eq!(scene.shown(), Some(0));
    assert!(ui.is_focused(scene.tabs), "the page is gone");
    // A page that moves and stays shown keeps it.
    scene.focus(first.input);
    ui.set(scene.tabs, PropertyId::Value, "One");
    ui.app.insert(scene.tabs, first.tab, 1).unwrap();
    ui.settle();
    assert!(ui.is_focused(first.input));
    // Now the first one is shown, and the move shows another.
    scene.set("");
    assert_eq!(scene.shown(), Some(1));
    scene.focus(second.input);
    ui.app.insert(scene.tabs, second.tab, 1).unwrap();
    ui.settle();
    assert_eq!(scene.shown(), Some(0));
    assert!(ui.is_focused(scene.tabs), "the page has moved");
    // A click on a tab as well.
    scene.focus(first.input);
    scene.click_tab(1);
    scene.assert_chosen(1, "Two");
    assert!(ui.is_focused(scene.tabs), "a click");
    scene.set("One");
    // Nobody inherits it from what the application takes away.
    let nobody = |what: &str| {
        ui.settle();
        let native = ui.native(scene.window);
        let focus = native.firstResponder().unwrap();
        assert!(
            std::ptr::addr_eq(&raw const *focus, &raw const *native),
            "{what}"
        );
    };
    scene.focus(first.input);
    ui.set(first.tab, PropertyId::Enabled, false);
    nobody("disabled");
    ui.set(first.tab, PropertyId::Enabled, true);
    ui.settle();
    scene.focus(first.input);
    ui.set(first.tab, PropertyId::Visible, false);
    nobody("hidden");
    scene.focus(scene.tabs);
    ui.set(second.tab, PropertyId::Visible, false);
    nobody("no page");
    assert_eq!(scene.shown(), None);
    assert_eq!(ui.take_events(), []);
}

/// What is composed is the user's text by then, and comes before the page.
fn a_composition_ends_with_its_page() {
    let scene = Scene::new(&["One", "Two"]);
    let ui = &scene.ui;
    let input = scene.pages[0].input;
    ui.listen(input, EventKind::Change);
    scene.focus(input);
    compose(ui, input, "ni");
    ui.settle();
    assert!(composed(ui, input).is_some());
    scene.set("Two");
    assert_eq!(ui.events(1), [change(input, "ni")]);
    assert_eq!(shown(ui, input), "ni");
    scene.set("One");
    scene.focus(input);
    select(ui, input, 2..2);
    compose(ui, input, "hao");
    ui.settle();
    scene.click_tab(1);
    assert_eq!(
        ui.events(2),
        [change(input, "nihao"), chosen(scene.tabs, "Two")]
    );
    // What was selected in a TextArea is back with its page. A field has all of its text
    // selected by `focus`, as everywhere in macOS.
    scene.set("One");
    let area = ui.app.create(WidgetKind::TextArea).unwrap();
    ui.set(area, PropertyId::Value, "Some words");
    let column = ui.app.parent(input).unwrap().unwrap();
    handled(ui.app.append(column, area));
    scene.focus(area);
    text_area::select(ui, area, 2..5);
    scene.focus(input);
    select(ui, input, 1..3);
    scene.set("Two");
    scene.set("One");
    scene.focus(input);
    assert_eq!(selection(ui, input), 0.."nihao".len());
    scene.focus(area);
    assert_eq!(text_area::selection(ui, area), 2..5);
    assert_eq!(ui.take_events(), []);
}

fn all_tabs_can_be_reached_in_a_narrow_frame() {
    let names = ["General", "Network", "Advanced settings", "Another one"];
    let scene = Scene::new(&names);
    let ui = &scene.ui;
    ui.set(scene.column, PropertyId::Align, Align::Start);
    ui.settle();
    let natural = ui.observe(scene.tabs).frame.width;
    let room: f64 = (0..4)
        .map(|tab| place_of_tab(ui, scene.tabs, tab).size.width)
        .sum();
    assert!(natural >= room, "{natural} for {room}");
    for width in [natural, 200.0, 120.0] {
        ui.length(scene.tabs, PropertyId::Width, width);
        ui.settle();
        assert_eq!(ui.observe(scene.tabs).frame.width, width);
        let all = ui.view(scene.tabs);
        let all = all.convertRect_toView(all.bounds(), None);
        let mut end = all.origin.x;
        for (tab, name) in names.iter().enumerate().rev().chain([(0, &names[0])]) {
            let place = place_of_tab(ui, scene.tabs, tab);
            assert!(place.size.width > 10.0, "{name}: {place:?}");
            assert!(place.origin.x >= all.origin.x - 1.0, "{name}: {place:?}");
            end = end.max(place.origin.x + place.size.width);
            if tab != 3 || scene.shown() != Some(3) {
                scene.click_tab(tab);
                scene.assert_chosen(tab, name);
            }
            if tab == 0 {
                break;
            }
        }
        assert!(
            end <= all.origin.x + all.size.width + 1.0,
            "{end} in {all:?}"
        );
    }
}

/// Fifteen tabs in 300 points, which have room for twelve at most.
fn cut_off() -> Scene {
    let names: Vec<String> = (1..=15).map(|tab| format!("Tab {tab}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let scene = Scene::new(&names);
    scene.ui.set(scene.column, PropertyId::Align, Align::Start);
    scene.ui.length(scene.tabs, PropertyId::Width, 300.0);
    scene.ui.settle();
    scene
}

#[track_caller]
fn assert_in_view(scene: &Scene, tab: usize) {
    assert!(is_in_view(scene, tab), "tab {tab} is not in view");
}

/// Whether all of a tab is in the Tabs.
fn is_in_view(scene: &Scene, tab: usize) -> bool {
    let all = scene.ui.view(scene.tabs);
    let all = all.convertRect_toView(all.bounds(), None);
    let place = place_of_tab(&scene.ui, scene.tabs, tab);
    let end = |place: NSRect| place.origin.x + place.size.width;
    place.origin.x >= all.origin.x - 0.5 && end(place) <= end(all) + 0.5
}

fn tabs_that_are_cut_off_are_scrolled_into_view() {
    let scene = cut_off();
    let ui = &scene.ui;
    assert_in_view(&scene, 0);
    assert!(!is_in_view(&scene, 14));
    // What the value names.
    for tab in (0..15).rev() {
        scene.set(&format!("Tab {}", tab + 1));
        assert_eq!(scene.shown(), Some(tab));
        assert_in_view(&scene, tab);
    }
    assert_eq!(ui.take_events(), []);
    // The arrows reach every tab.
    scene.focus(scene.tabs);
    for tab in (1..15).chain((0..14).rev()) {
        let is_forward = scene.shown() < Some(tab);
        scene.press(if is_forward { RIGHT } else { LEFT });
        scene.assert_chosen(tab, &format!("Tab {}", tab + 1));
        assert_in_view(&scene, tab);
    }
    // What is shown is in view after another width, and after other tabs.
    scene.set("Tab 9");
    for width in [200.0, 60.0, 300.0] {
        ui.length(scene.tabs, PropertyId::Width, width);
        ui.settle();
        assert_in_view(&scene, 8);
    }
    for page in &scene.pages[..3] {
        ui.set(page.tab, PropertyId::Visible, false);
    }
    ui.settle();
    assert_in_view(&scene, 5);
}

fn the_wheel_shifts_a_row_that_is_cut_off() {
    let scene = cut_off();
    let ui = &scene.ui;
    let row = scene.row();
    let around = crate::slider::Around::new();
    // SAFETY: it lives until the row has its own back.
    let next = unsafe { row.nextResponder() };
    // SAFETY: as above.
    unsafe { row.setNextResponder(Some(&around)) };
    let turn = |lines: i32| {
        row.scrollWheel(&wheel(1, lines));
        ui.settle();
    };
    // As in a browser, the end of the row is reached and then what is around it.
    turn(-1000);
    assert_in_view(&scene, 14);
    assert!(!is_in_view(&scene, 0));
    assert_eq!(around.count(), 0);
    turn(-3);
    assert_eq!(around.count(), 1);
    // No page is another, and the row stays where the user has it.
    ui.set(scene.pages[0].label, PropertyId::Text, "Other words");
    ui.settle();
    assert_eq!(scene.shown(), Some(0));
    assert_in_view(&scene, 14);
    assert_eq!(ui.take_events(), []);
    scene.click_tab(14);
    scene.assert_chosen(14, "Tab 15");
    // A swipe to the side does the same, the other way.
    row.scrollWheel(&swipe(BEGAN, 0, 10000));
    row.scrollWheel(&swipe(ENDED, 0, 0));
    ui.settle();
    assert_in_view(&scene, 0);
    scene.click_tab(0);
    scene.assert_chosen(0, "Tab 1");
    // Step by step every tab comes.
    for tab in 1..15 {
        while !is_in_view(&scene, tab) {
            turn(-1);
        }
        scene.click_tab(tab);
        scene.assert_chosen(tab, &format!("Tab {}", tab + 1));
    }
    // A row with room for all leaves the wheel to what is around it.
    ui.length(scene.tabs, PropertyId::Width, 480.0);
    scene.set("Tab 1");
    let before = around.count();
    let place = place_of_tab(ui, scene.tabs, 0);
    turn(-3);
    assert_eq!(around.count(), before + 1);
    assert_eq!(place_of_tab(ui, scene.tabs, 0), place);
    // SAFETY: as above.
    unsafe { row.setNextResponder(next.as_deref()) };
}

fn tab_brings_the_row_into_view() {
    let ui = Ui::new();
    let (node, pages) = tabs(&ui, &["One", "Two"]);
    ui.length(node, PropertyId::Height, 400.0);
    let view = ui.node(WidgetKind::ScrollView, &[]);
    ui.length(view, PropertyId::Height, 100.0);
    handled(ui.app.append(view, node));
    let (window, _) = ui.window(&[view]);
    ui.length(window, PropertyId::Width, 500.0);
    ui.settle();
    let _navigation = Buttons::new(&row_in(&ui.view(node)));
    handled(ui.app.focus(pages[0].input));
    ui.settle();
    let scrolled: Retained<NSScrollView> = ui.view(view).downcast().unwrap();
    let clip = scrolled.contentView();
    clip.scrollToPoint(NSPoint::new(0.0, 150.0));
    scrolled.reflectScrolledClipView(&clip);
    ui.settle();
    assert_eq!(clip.bounds().origin.y, 150.0);
    let native = ui.native(window);
    let focus = native
        .firstResponder()
        .unwrap()
        .downcast::<NSView>()
        .unwrap();
    // The editor of the field stands for it.
    // SAFETY: the returned pointer holds the view.
    let around = |view: &Retained<NSView>| unsafe { view.superview() };
    let mut above = std::iter::successors(Some(focus), around);
    let field = above.find(|view| view.downcast_ref::<NSTextField>().is_some());
    native.selectKeyViewPrecedingView(&field.unwrap());
    ui.settle();
    assert!(ui.is_focused(node));
    assert_eq!(clip.bounds().origin.y, 0.0);
}

fn the_row_is_placed_by_its_alignment_rectangle() {
    let scene = Scene::new(&["One", "Two"]);
    let row = scene.row();
    let seen = row.alignmentRectForFrame(row.frame());
    let natural = row.intrinsicContentSize();
    let all = scene.ui.view(scene.tabs).bounds().size.width;
    let left = ((all - natural.width.ceil()) / 2.0).floor();
    assert_eq!(seen.origin, NSPoint::new(left, 0.0));
    assert_eq!(seen.size.width, natural.width.ceil());
    assert_eq!(seen.size.height, natural.height);
}

fn a_field_that_leaves_the_page_keeps_the_focus() {
    let scene = Scene::new(&["One", "Two"]);
    let ui = &scene.ui;
    let input = scene.pages[0].input;
    ui.set(input, PropertyId::Value, "Some text");
    scene.focus(input);
    select(ui, input, 2..5);
    // As one handler does both.
    handled(ui.app.insert(scene.column, input, 0));
    ui.set(scene.tabs, PropertyId::Value, "Two");
    ui.settle();
    assert_eq!(scene.ui.app.children(scene.column).unwrap()[0], input);
    assert!(ui.is_focused(input));
    assert_eq!(selection(ui, input), 2..5);
    assert_eq!(ui.take_events(), []);
}

fn nothing_sticks_out_of_a_page_or_of_the_tabs() {
    let scene = Scene::new(&["One"]);
    let ui = &scene.ui;
    ui.set(scene.column, PropertyId::Align, Align::Start);
    ui.length(scene.pages[0].input, PropertyId::Width, 300.0);
    let content = ui.native(scene.window).contentView().unwrap();
    // The view that a click at a place in the content area is for.
    let under = |x: f64, y: f64| {
        let place = NSPoint::new(x, y);
        let place = content.convertPoint_toView(place, None);
        content.hitTest(place).unwrap()
    };
    for (width, height) in [(60.0, 50.0), (60.0, 12.0), (4.0, 50.0)] {
        ui.length(scene.tabs, PropertyId::Width, width);
        ui.length(scene.tabs, PropertyId::Height, height);
        ui.settle();
        let all = ui.observe(scene.tabs).window_frame;
        assert_eq!((all.width, all.height), (width, height));
        let input = ui.observe(scene.pages[0].input).window_frame;
        assert!(input.x + input.width > all.x + all.width + 100.0);
        let right = all.x + all.width + 2.0;
        for (x, y) in [
            (right, input.y + 2.0),
            (right, all.y + 5.0),
            (all.x + 1.0, all.y + all.height + 1.0),
        ] {
            let hit = under(x, y);
            let tabs = ui.view(scene.tabs);
            let page = ui.view(scene.pages[0].tab);
            assert!(
                !hit.isDescendantOf(&tabs) && !hit.isDescendantOf(&page),
                "{width} x {height}: {hit:?} at {x}, {y}"
            );
        }
    }
}

fn pages_in_pages_views_and_rows_work_like_any_other() {
    let scene = Scene::new(&["A", "B"]);
    let ui = &scene.ui;
    let view = ui.app.create(WidgetKind::ScrollView).unwrap();
    ui.length(view, PropertyId::Height, 90.0);
    let column = ui.app.create(WidgetKind::Column).unwrap();
    let space = |height| {
        let space = ui.app.create(WidgetKind::Column).unwrap();
        ui.length(space, PropertyId::Height, height);
        handled(ui.app.append(column, space));
    };
    space(200.0);
    let (inner, pages) = tabs(ui, &["One", "Two"]);
    handled(ui.app.append(column, inner));
    space(200.0);
    handled(ui.app.append(view, column));
    let outer = ui.app.parent(scene.pages[0].label).unwrap().unwrap();
    handled(ui.app.append(outer, view));
    ui.settle();
    // `focus` brings the Tabs into view, where the keys and the mouse choose.
    scene.focus(inner);
    scene.press(RIGHT);
    assert_eq!(ui.events(1), [chosen(inner, "Two")]);
    click(ui, scene.window, middle_of_tab(ui, inner, 0));
    assert_eq!(ui.events(1), [chosen(inner, "One")]);
    scene.focus(pages[0].input);
    scene.set("B");
    assert!(ui.is_focused(scene.tabs));
    assert_eq!(ui.app.observe(pages[0].input), Ok(None));
    assert_eq!(ui.app.observe(inner), Ok(None));
    scene.set("A");
    assert!(ui.app.observe(pages[0].input).unwrap().is_some());
    assert_eq!(ui.app.observe(pages[1].input), Ok(None));
    assert_eq!(ui.take_events(), []);

    let (list, records) = list_of(ui, 50, 90.0, WidgetKind::Tabs, Align::Start);
    let (window, _) = ui.window(&[list]);
    ui.settle();
    for number in [1, 30] {
        let action = Action::ScrollToKey(number.to_string());
        ui.app.perform(list, &action).unwrap();
        ui.settle();
        let node = records.row(number).other;
        ui.listen(node, EventKind::Change);
        let tabs = ui.app.children(node).unwrap();
        assert!(ui.app.observe(tabs[0]).unwrap().is_some());
        assert_eq!(ui.app.observe(tabs[1]), Ok(None));
        click(ui, window, middle_of_tab(ui, node, 1));
        assert_eq!(ui.events(1), [chosen(node, "Two")], "{number}");
        assert!(ui.app.observe(tabs[1]).unwrap().is_some());
        assert_eq!(ui.app.observe(tabs[0]), Ok(None));
    }
}

fn a_widget_on_a_page_that_is_not_shown_stays_there() {
    let scene = Scene::new(&["One", "Two"]);
    let ui = &scene.ui;
    let host = ui.app.create(WidgetKind::NativeHost).unwrap();
    let column = ui.app.parent(scene.pages[1].label).unwrap().unwrap();
    handled(ui.app.append(column, host));
    let (view, [field, _]) = crate::native_host::two_fields();
    nativane_appkit::attach(&ui.app, host, &view).unwrap();
    ui.settle();
    assert!(field.window().is_some() && field.isHiddenOrHasHiddenAncestor());
    let refused = ui.app.perform(host, &Action::Focus);
    assert_eq!(refused, Err(ActionError::Hidden));
    scene.set("Two");
    assert!(!field.isHiddenOrHasHiddenAncestor());
    scene.focus(host);
    scene.set("One");
    assert!(ui.is_focused(scene.tabs));
    assert!(field.window().is_some());
    assert_eq!(ui.take_events(), []);
}

fn a_dialog_gives_its_first_focus_to_what_tab_reaches() {
    let scene = Scene::new(&["One", "Two"]);
    let ui = &scene.ui;
    let has_navigation = ui.has_keyboard_navigation();
    let dialog = ui.app.create(WidgetKind::Dialog).unwrap();
    ui.set(dialog, PropertyId::Title, "Choose");
    handled(ui.app.append(dialog, scene.tabs));
    scene.set("Two");
    ui.app.open(dialog, scene.window).unwrap();
    ui.settle();
    // Not to the page that is not shown, which comes first.
    let first = match has_navigation {
        true => scene.tabs,
        false => scene.pages[1].input,
    };
    assert!(ui.is_focused(first));
    let scene = Scene::new(&["One", "Two"]);
    let ui = &scene.ui;
    let _navigation = Buttons::new(&scene.row());
    // As the sheet comes up, AppKit itself prefers a text field without the real setting.
    for page in &scene.pages {
        ui.app.destroy(page.input).unwrap();
    }
    let dialog = ui.app.create(WidgetKind::Dialog).unwrap();
    ui.set(dialog, PropertyId::Title, "Choose");
    handled(ui.app.append(dialog, scene.tabs));
    ui.app.open(dialog, scene.window).unwrap();
    ui.settle();
    assert!(ui.is_focused(scene.tabs));
}

fn tabs_can_be_read_in_both_looks() {
    let scene = Scene::new(&["Some words", "Some words ", "Some words  "]);
    let ui = &scene.ui;
    ui.set(scene.pages[2].tab, PropertyId::Enabled, false);
    ui.settle();
    let brightness = |pixel: [u8; 3]| pixel.into_iter().map(u32::from).sum::<u32>() / 3;
    // How far the text differs from what is behind it, which most of the pixels are.
    let contrast = |picture: &[Vec<[u8; 3]>]| {
        let mut all: Vec<u32> = picture.iter().flatten().map(|p| brightness(*p)).collect();
        all.sort_unstable();
        let ground = all[all.len() / 2];
        let far = all.iter().map(|one| one.abs_diff(ground)).max().unwrap();
        (ground, far)
    };
    // SAFETY: constants of the system.
    let names = unsafe {
        [
            NSAppearanceNameAqua,
            NSAppearanceNameDarkAqua,
            NSAppearanceNameAqua,
        ]
    };
    for (name, is_dark) in names.into_iter().zip([false, true, false]) {
        let appearance = NSAppearance::appearanceNamed(name);
        ui.native(scene.window).setAppearance(appearance.as_deref());
        ui.settle();
        let (ground, far) = contrast(&ui.picture(scene.pages[0].label));
        assert!((ground < 100) == is_dark && far > 120, "{ground}, {far}");
        let picture = ui.picture(scene.tabs);
        let all = ui.observe(scene.tabs).window_frame;
        let scale = picture[0].len() as f64 / all.width;
        let row = scene.row().frame().size.height;
        let of_tab = |tab| {
            let place = place_of_tab(ui, scene.tabs, tab);
            let [from, to] = [
                place.origin.x + 8.0,
                place.origin.x + place.size.width - 8.0,
            ]
            .map(|x| ((x - all.x) * scale) as usize);
            let rows = (4.0 * scale) as usize..((row - 4.0) * scale) as usize;
            let part: Vec<_> = picture[rows]
                .iter()
                .map(|row| row[from..to].to_vec())
                .collect();
            contrast(&part)
        };
        let [first, other, disabled] = [0, 1, 2].map(of_tab);
        assert!(first.1 > 90 && other.1 > 90, "{first:?}, {other:?}");
        assert!(disabled.1 + 40 < other.1, "{disabled:?}, {other:?}");
        assert!((other.0 < 128) == is_dark, "{other:?}");
    }
}

fn a_screen_reader_finds_the_tabs_and_the_page() {
    let scene = Scene::new(&["One", "R&D", "Hidden", "Four\nlines"]);
    let ui = &scene.ui;
    ui.set(scene.tabs, PropertyId::AccessibleLabel, "Settings");
    let first = scene.pages[0].tab;
    ui.set(first, PropertyId::AccessibleLabel, "The first one");
    ui.set(first, PropertyId::AccessibleDescription, "Begin here");
    ui.set(scene.pages[2].tab, PropertyId::Visible, false);
    ui.set(scene.pages[3].tab, PropertyId::Enabled, false);
    ui.settle();
    let row = scene.row();
    let cell = row.cell().unwrap();
    // SAFETY: constants of the system.
    let (group, button) = unsafe { (NSAccessibilityTabGroupRole, NSAccessibilityTabButtonSubrole) };
    assert_eq!(cell.accessibilityRole().as_deref(), Some(group));
    assert_eq!(cell.accessibilityLabel().unwrap().to_string(), "Settings");
    let found = || -> Vec<(String, String, bool, bool)> {
        let text = |text: Option<Retained<NSString>>| {
            text.map(|text| text.to_string()).unwrap_or_default()
        };
        let all = segments(&row).into_iter().map(|tab| {
            // SAFETY: the segments take part in the accessibility, and a tab answers with a
            // number.
            unsafe {
                let subrole: Option<Retained<NSString>> = msg_send![&*tab, accessibilitySubrole];
                assert_eq!(subrole.as_deref(), Some(button));
                let value: Option<Retained<objc2_foundation::NSNumber>> =
                    msg_send![&*tab, accessibilityValue];
                (
                    text(msg_send![&*tab, accessibilityLabel]),
                    text(msg_send![&*tab, accessibilityHelp]),
                    value.unwrap().boolValue(),
                    msg_send![&*tab, isAccessibilityEnabled],
                )
            }
        });
        all.collect()
    };
    let tab = |name: &str, help: &str, is_chosen, is_enabled| {
        (name.to_owned(), help.to_owned(), is_chosen, is_enabled)
    };
    let expected = [
        tab("The first one", "Begin here", true, true),
        tab("R&D", "", false, true),
        tab("Four lines", "", false, false),
    ];
    assert_eq!(found(), expected);
    let page = |page: usize| {
        let view = ui.view(scene.pages[page].tab);
        view.accessibilityLabel().map(|name| name.to_string())
    };
    assert_eq!(page(0).as_deref(), Some("The first one"));
    assert_eq!(page(1).as_deref(), Some("R&D"));
    let content = ui.native(scene.window).contentView().unwrap();
    let outline = || crate::input::outline(&content);
    let before = outline();
    let has_page = |outline: &str, name: &str| outline.contains(&format!("{name}("));
    assert!(
        has_page(&before, "The first one") && !has_page(&before, "R&D"),
        "{before}"
    );
    // A tool presses a tab as the user does.
    let tabs = segments(&row);
    // SAFETY: the segments take part in the accessibility.
    let _: bool = unsafe { msg_send![&*tabs[1], accessibilityPerformPress] };
    ui.settle();
    scene.assert_chosen(1, "R&D");
    // The same in a window with groups, where the backend tells what is in it.
    ui.set(scene.column, PropertyId::AccessibleLabel, "All");
    ui.settle();
    let after = outline();
    assert!(after.contains("(All") && has_page(&after, "R&D"), "{after}");
    assert!(!has_page(&after, "The first one"), "{after}");
    // The names follow the pages.
    ui.app.destroy(first).unwrap();
    ui.settle();
    let expected = [
        tab("R&D", "", true, true),
        tab("Four lines", "", false, false),
    ];
    assert_eq!(found(), expected);
}
