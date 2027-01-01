//! Tabs with the tab control of Windows: which page is on the screen, where clicks, keys
//! and the focus go, and what UI Automation knows.

use nativane_core::{
    Action, ActionError, Align, EventKind, NodeId, PropertyId, ScrollAxis, Value, WidgetKind,
};
use nativane_win32::windows::Win32::Foundation::HWND;
use nativane_win32::windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use nativane_win32::windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomationElement, IUIAutomationSelectionItemPattern,
    TreeScope_Descendants, UIA_PositionInSetPropertyId, UIA_SelectionItemPatternId,
    UIA_SizeOfSetPropertyId, UIA_TabControlTypeId, UIA_TabItemControlTypeId,
};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, VK_CONTROL, VK_END, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RIGHT, VK_SHIFT, VK_TAB,
};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;

use crate::common::layout::rescale;
use crate::common::list;
use crate::common::looks::contrast;
use crate::common::radio::radio_group;
use crate::common::tabs::{Page, arrows, chosen, count, middle_of_tab, tab_rect, tabs};
use crate::common::text_area::{area, first_line, lines};
use crate::support::{Seen, Ui, client, content, outer, select, send};
use crate::user::{bring_to_front, click_at, middle, press, turn_wheel_over, type_text};

/// Tabs between two buttons, in a window that has the keyboard.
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
        bring_to_front(&ui, window);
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

    fn control(&self) -> HWND {
        self.ui.handle(self.tabs)
    }

    fn focus(&self, node: NodeId) {
        self.ui.app.perform(node, &Action::Focus).unwrap();
        self.ui.settle();
        assert!(self.ui.is_focused(node));
    }

    /// The one page that can be seen, whose tab is the chosen one.
    #[track_caller]
    fn shown(&self) -> Option<usize> {
        // SAFETY: takes a handle, valid or not.
        let is_seen = |node| unsafe { wm::IsWindowVisible(self.ui.handle(node)) }.as_bool();
        let pages = self.pages.iter().enumerate();
        let shown: Vec<_> = pages
            .filter(|(_, page)| self.ui.app.parent(page.tab) == Ok(Some(self.tabs)))
            .filter(|(_, page)| is_seen(page.tab))
            .collect();
        assert!(shown.len() <= 1, "{} pages", shown.len());
        let (index, page) = shown.first()?;
        assert!(is_seen(page.input));
        let children = self.ui.app.children(self.tabs).unwrap();
        let visible = children
            .iter()
            .filter(|tab| self.ui.value(**tab, PropertyId::Visible) == Value::Bool(true));
        let place = visible.clone().position(|tab| *tab == page.tab);
        assert_eq!(chosen(self.control()), place.unwrap() as isize);
        assert_eq!(count(self.control()), visible.count() as isize);
        Some(*index)
    }

    fn change(&self, name: &str) -> Seen {
        (self.tabs, EventKind::Change, Some(name.into()))
    }

    /// The user has just chosen this page, and the application has heard of it once.
    #[track_caller]
    fn assert_chosen(&self, page: usize, name: &str) {
        assert_eq!(self.ui.events(1), [self.change(name)]);
        assert_eq!(self.shown(), Some(page));
    }

    /// Presses a key that changes nothing, as the next one shows, which leads to a page.
    #[track_caller]
    fn press_and_choose(&self, page: usize, name: &str, press: impl FnOnce()) {
        press();
        self.assert_chosen(page, name);
    }
}

#[test]
fn the_page_that_the_value_names_is_shown_where_the_control_leaves_room() {
    let scene = Scene::new(&["One", "Two", "Three"]);
    let ui = &scene.ui;
    ui.length(scene.pages[2].input, PropertyId::Height, 150.0);
    ui.settle();
    let frame = ui.observe(scene.tabs).frame;
    for (value, page) in [("", 0), ("Two", 1), ("Three", 2), ("Four", 0)] {
        ui.set(scene.tabs, PropertyId::Value, value);
        ui.settle();
        assert_eq!(scene.shown(), Some(page), "{value}");
        assert_eq!(ui.observe(scene.tabs).frame, frame);
        let page = ui.handle(scene.pages[page].tab);
        let (page, all) = (outer(page), outer(scene.control()));
        let row = tab_rect(scene.control(), 0);
        assert!(page.top >= all.top + row.bottom, "{page:?} {row:?}");
        assert!(page.left > all.left && page.right < all.right);
        assert!(page.bottom < all.bottom);
    }
    // It has the room of the largest one.
    assert!(ui.observe(scene.pages[0].tab).frame.height > 160.0);
    assert_eq!(ui.take_events(), []);
}

/// Windows gives a page another colour than a window, and what is on it has to have it.
#[test]
fn what_is_on_a_page_has_the_colour_that_windows_gives_it() {
    let scene = Scene::new(&["One"]);
    let ui = &scene.ui;
    let column = ui.app.parent(scene.pages[0].label).unwrap().unwrap();
    let add = |kind, label: &str| {
        let node = ui.text(kind, label);
        ui.app.append(column, node).unwrap();
        node
    };
    let disabled = add(WidgetKind::Label, "Some words");
    ui.set(disabled, PropertyId::Enabled, false);
    let others = [
        disabled,
        add(WidgetKind::Checkbox, "Some words"),
        add(WidgetKind::Toggle, "Some words"),
        scene.pages[0].label,
    ];
    let slider = ui.app.create(WidgetKind::Slider).unwrap();
    ui.app.append(column, slider).unwrap();
    let group = radio_group(ui, &["Some words"], "");
    ui.app.append(column, group).unwrap();
    let view = ui.app.create(WidgetKind::ScrollView).unwrap();
    ui.length(view, PropertyId::Height, 40.0);
    let inner = ui.text(WidgetKind::Label, "Some words");
    ui.app.append(view, inner).unwrap();
    ui.app.append(column, view).unwrap();
    ui.settle();
    crate::user::move_the_pointer_away();
    let page = ui.picture(scene.pages[0].tab);
    let ground = page[page.len() - 2][page[0].len() - 2];
    for node in others.into_iter().chain([inner, view, slider, group]) {
        let picture = ui.picture(node);
        let (own, _) = contrast(&picture, 1..picture[0].len() - 20);
        assert_eq!(own, ground, "{node:?}");
    }
    // The edge that the control draws around the page has it too.
    let all = ui.picture(scene.tabs);
    let (page, tabs) = (outer(ui.handle(scene.pages[0].tab)), outer(scene.control()));
    let beside = all[(page.bottom - tabs.top - 3) as usize][(page.left - tabs.left - 1) as usize];
    assert_eq!(beside, ground);
}

#[test]
fn a_click_chooses_a_page_unless_it_is_disabled() {
    let scene = Scene::new(&["One", "Two", "Three"]);
    let ui = &scene.ui;
    ui.set(scene.pages[2].tab, PropertyId::Enabled, false);
    ui.settle();
    scene.focus(scene.pages[0].input);
    click_at(middle_of_tab(scene.control(), 1));
    scene.assert_chosen(1, "Two");
    // The one with the focus is gone.
    assert!(ui.is_focused(scene.tabs));
    scene.focus(scene.pages[1].input);
    click_at(middle_of_tab(scene.control(), 2));
    click_at(middle_of_tab(scene.control(), 0));
    scene.assert_chosen(0, "One");
    // The wheel chooses nothing.
    turn_wheel_over(scene.control());
    ui.settle();
    assert_eq!(scene.shown(), Some(0));
    ui.set(scene.tabs, PropertyId::Enabled, false);
    ui.settle();
    let refused = ui.app.perform(scene.tabs, &Action::SetValue("Two".into()));
    assert!(refused.is_err());
    assert_eq!(ui.take_events(), []);
}

#[test]
fn the_keys_choose_a_page_and_pass_over_those_that_are_disabled() {
    let scene = Scene::new(&["A", "B", "C", "D"]);
    let ui = &scene.ui;
    ui.set(scene.pages[1].tab, PropertyId::Enabled, false);
    ui.set(scene.pages[3].tab, PropertyId::Visible, false);
    ui.settle();
    scene.focus(scene.tabs);
    // There is none before the first one.
    press(&[], VK_LEFT);
    scene.press_and_choose(2, "C", || press(&[], VK_RIGHT));
    press(&[], VK_RIGHT);
    scene.press_and_choose(0, "A", || press(&[], VK_HOME));
    scene.press_and_choose(2, "C", || press(&[], VK_END));
    scene.press_and_choose(0, "A", || press(&[], VK_LEFT));
    assert!(ui.is_focused(scene.tabs));
    // From a control on the page too, and around at the ends.
    for (held, key) in [
        (&[VK_CONTROL][..], VK_TAB),
        (&[VK_CONTROL], VK_NEXT),
        (&[VK_CONTROL], VK_PRIOR),
        (&[VK_CONTROL, VK_SHIFT], VK_TAB),
    ] {
        for (from, to, name) in [(0, 2, "C"), (2, 0, "A")] {
            scene.focus(scene.pages[from].input);
            scene.press_and_choose(to, name, || press(held, key));
            assert!(ui.is_focused(scene.tabs));
        }
    }
    assert_eq!(ui.take_events(), []);
}

/// The item is chosen, and the page stays.
#[test]
fn a_shortcut_of_the_application_comes_before_the_keys_for_the_pages() {
    let scene = Scene::new(&["A", "B"]);
    let ui = &scene.ui;
    let menu = ui.text(WidgetKind::Menu, "Go");
    let item = ui.text(WidgetKind::MenuItem, "Down");
    ui.set(item, PropertyId::Shortcut, "Ctrl+PageDown");
    ui.listen(item, EventKind::Click);
    ui.app.append(menu, item).unwrap();
    ui.app.insert(scene.window, menu, 0).unwrap();
    ui.settle();
    scene.focus(scene.pages[0].input);
    press(&[VK_CONTROL], VK_NEXT);
    assert_eq!(ui.events(1), [(item, EventKind::Click, None)]);
    assert_eq!(scene.shown(), Some(0));
}

#[test]
fn tab_goes_to_the_tabs_and_through_the_page_that_is_shown() {
    let scene = Scene::new(&["One", "Two"]);
    let ui = &scene.ui;
    ui.set(scene.tabs, PropertyId::Value, "Two");
    ui.settle();
    scene.focus(scene.above);
    let order = [scene.tabs, scene.pages[1].input, scene.below];
    for node in order {
        press(&[], VK_TAB);
        ui.wait_for("the next one", || ui.is_focused(node));
    }
    for node in [order[1], order[0], scene.above] {
        press(&[VK_SHIFT], VK_TAB);
        ui.wait_for("the one before", || ui.is_focused(node));
    }
    // Without a page they take no focus.
    for page in &scene.pages {
        ui.set(page.tab, PropertyId::Visible, false);
    }
    ui.settle();
    press(&[], VK_TAB);
    ui.wait_for("the button below", || ui.is_focused(scene.below));
    let refused = ui.app.perform(scene.tabs, &Action::Focus);
    assert!(
        matches!(refused, Err(ActionError::Failed(_))),
        "{refused:?}"
    );
}

#[test]
fn the_focus_is_that_of_the_tabs_as_long_as_they_can_take_it() {
    let scene = Scene::new(&["One", "Two", "Three"]);
    let ui = &scene.ui;
    let [first, second, third] = [0, 1, 2].map(|page: usize| scene.pages[page]);
    scene.focus(first.input);
    ui.set(scene.tabs, PropertyId::Value, "Two");
    ui.settle();
    assert!(ui.is_focused(scene.tabs));
    ui.set(scene.tabs, PropertyId::Value, "Three");
    ui.settle();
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
    ui.set(scene.tabs, PropertyId::Value, "");
    ui.settle();
    assert_eq!(scene.shown(), Some(1));
    scene.focus(second.input);
    ui.app.insert(scene.tabs, second.tab, 1).unwrap();
    ui.settle();
    assert_eq!(scene.shown(), Some(0));
    assert!(ui.is_focused(scene.tabs), "the page has moved");
    // Nobody inherits it from what the application takes away.
    let nobody = || {
        ui.settle();
        // SAFETY: takes nothing.
        assert_eq!(unsafe { GetFocus() }, ui.handle(scene.window));
    };
    scene.focus(first.input);
    ui.set(first.tab, PropertyId::Enabled, false);
    nobody();
    ui.set(first.tab, PropertyId::Enabled, true);
    ui.settle();
    scene.focus(first.input);
    ui.set(first.tab, PropertyId::Visible, false);
    nobody();
    scene.focus(scene.tabs);
    ui.set(second.tab, PropertyId::Visible, false);
    nobody();
    assert_eq!(scene.shown(), None);
    assert_eq!(ui.take_events(), []);
}

#[test]
fn what_the_user_has_typed_stays_on_its_page() {
    let scene = Scene::new(&["One", "Two"]);
    let ui = &scene.ui;
    let input = scene.pages[0].input;
    scene.focus(input);
    type_text("typed");
    ui.wait_for("the text", || {
        ui.value(input, PropertyId::Value) == "typed".into()
    });
    select(ui.handle(input), 1, 3);
    ui.set(scene.tabs, PropertyId::Value, "Two");
    ui.settle();
    ui.set(scene.tabs, PropertyId::Value, "One");
    ui.settle();
    assert_eq!(content(ui.handle(input)), "typed");
    assert_eq!(crate::support::selection(ui.handle(input)), (1, 3));
}

#[test]
fn by_nature_all_tabs_have_room_and_else_the_one_of_the_page_is_in_view() {
    let scene = Scene::new(&["Appearance", "Notifications", "Accounts", "Privacy"]);
    let ui = &scene.ui;
    let control = scene.control();
    ui.set(scene.column, PropertyId::Align, nativane_core::Align::Start);
    ui.settle();
    assert!(arrows(control).is_none());
    let (width, _) = client(control);
    let last = tab_rect(control, 3);
    assert!(
        last.right <= width && width - last.right < 6,
        "{last:?} in {width}"
    );
    let is_in_view = |tab| {
        let area = tab_rect(control, tab);
        let end = arrows(control).map_or(outer(control).right, |arrows| outer(arrows).left);
        area.left >= 0 && area.right <= end - outer(control).left
    };
    for dpi in [96, 192] {
        rescale(ui, scene.window, dpi);
        ui.length(scene.tabs, PropertyId::Width, 180.0);
        ui.settle();
        assert!(arrows(control).is_some());
        for (value, tab) in [("Privacy", 3), ("Appearance", 0), ("Accounts", 2)] {
            ui.set(scene.tabs, PropertyId::Value, value);
            ui.settle();
            assert!(is_in_view(tab), "{value} at {dpi}");
        }
        // Also after the first has a longer text, after a move, and in a narrower frame.
        ui.set(scene.pages[0].tab, PropertyId::Text, "A longer appearance");
        ui.settle();
        assert!(is_in_view(2), "a longer text at {dpi}");
        ui.app.insert(scene.tabs, scene.pages[2].tab, 3).unwrap();
        ui.settle();
        assert_eq!(scene.shown(), Some(2));
        assert!(is_in_view(3), "the last one at {dpi}");
        ui.app.insert(scene.tabs, scene.pages[2].tab, 2).unwrap();
        ui.length(scene.tabs, PropertyId::Width, 400.0);
        ui.settle();
        ui.set(scene.tabs, PropertyId::Value, "Privacy");
        ui.settle();
        ui.length(scene.tabs, PropertyId::Width, 180.0);
        ui.settle();
        assert!(is_in_view(3), "narrower at {dpi}");
        ui.set(scene.pages[0].tab, PropertyId::Text, "Appearance");
    }
    // The buttons beside the tabs only scroll them.
    ui.set(scene.tabs, PropertyId::Value, "Appearance");
    ui.settle();
    let place = outer(arrows(control).unwrap());
    let right = nativane_win32::windows::Win32::Foundation::POINT {
        x: place.right - (place.right - place.left) / 4,
        y: (place.top + place.bottom) / 2,
    };
    ui.wait_for("the tabs scroll", || {
        click_at(right);
        tab_rect(control, 0).left < 0
    });
    assert_eq!(scene.shown(), Some(0));
    assert_eq!(ui.take_events(), []);
}

#[test]
fn nothing_sticks_out_of_a_page_that_is_too_small() {
    let scene = Scene::new(&["One"]);
    let ui = &scene.ui;
    ui.length(scene.tabs, PropertyId::Width, 60.0);
    ui.length(scene.tabs, PropertyId::Height, 50.0);
    ui.length(scene.pages[0].input, PropertyId::Width, 300.0);
    ui.settle();
    assert_eq!(client(scene.control()), (60, 50));
    let (tabs, input) = (
        outer(scene.control()),
        outer(ui.handle(scene.pages[0].input)),
    );
    assert!(input.right > tabs.right, "{input:?} in {tabs:?}");
    let beside = nativane_win32::windows::Win32::Foundation::POINT {
        x: tabs.right + 5,
        y: tabs.bottom - 5,
    };
    // SAFETY: takes a point.
    let under = crate::support::past_groups(unsafe { wm::WindowFromPoint(beside) });
    assert_eq!(under, ui.handle(scene.window));
    // The page is where the control has its hole.
    let page = outer(ui.handle(scene.pages[0].tab));
    let on_page = nativane_win32::windows::Win32::Foundation::POINT {
        x: (page.left + page.right) / 2,
        y: page.top + 2,
    };
    // SAFETY: takes a point.
    let under = unsafe { wm::WindowFromPoint(on_page) };
    assert_ne!(under, scene.control());
}

#[test]
fn a_page_in_a_page_and_in_a_view_works_like_any_other() {
    let scene = Scene::new(&["A", "B"]);
    let ui = &scene.ui;
    let view = ui.node(
        WidgetKind::ScrollView,
        &[(PropertyId::Axis, ScrollAxis::Vertical.into())],
    );
    ui.length(view, PropertyId::Height, 90.0);
    let (inner, pages) = tabs(ui, &["One", "Two"]);
    let column = ui.app.create(WidgetKind::Column).unwrap();
    ui.app.append(column, inner).unwrap();
    let space = ui.app.create(WidgetKind::Column).unwrap();
    ui.length(space, PropertyId::Height, 200.0);
    ui.app.append(column, space).unwrap();
    ui.app.append(view, column).unwrap();
    let outer_column = ui.app.parent(scene.pages[0].label).unwrap().unwrap();
    ui.app.append(outer_column, view).unwrap();
    ui.settle();
    // The wheel over a page scrolls the view around it, and the tabs with it.
    let before = outer(ui.handle(inner)).top;
    turn_wheel_over(ui.handle(pages[0].tab));
    ui.wait_for("the view scrolls", || outer(ui.handle(inner)).top < before);
    ui.app.perform(inner, &Action::Focus).unwrap();
    ui.settle();
    press(&[], VK_RIGHT);
    let change = |node, name: &str| (node, EventKind::Change, Some(Value::from(name)));
    assert_eq!(ui.events(1), [change(inner, "Two")]);
    ui.app.perform(pages[1].input, &Action::Focus).unwrap();
    ui.settle();
    ui.set(scene.tabs, PropertyId::Value, "B");
    ui.settle();
    assert!(ui.is_focused(scene.tabs));
    assert_eq!(ui.app.observe(pages[1].input), Ok(None));
    ui.set(scene.tabs, PropertyId::Value, "A");
    ui.settle();
    assert!(ui.app.observe(pages[1].input).unwrap().is_some());
    assert_eq!(ui.take_events(), []);
}

/// The page can be larger than the view, which the Tabs then cover from edge to edge.
#[test]
fn shift_tab_brings_the_row_of_tabs_into_view() {
    let ui = Ui::new();
    let (node, pages) = tabs(&ui, &["One", "Two"]);
    ui.length(node, PropertyId::Height, 400.0);
    let view = ui.node(
        WidgetKind::ScrollView,
        &[(PropertyId::Axis, ScrollAxis::Vertical.into())],
    );
    ui.length(view, PropertyId::Height, 100.0);
    ui.app.append(view, node).unwrap();
    let (window, _) = ui.window(&[view]);
    ui.length(window, PropertyId::Width, 500.0);
    ui.settle();
    bring_to_front(&ui, window);
    ui.app.perform(pages[0].input, &Action::Focus).unwrap();
    ui.settle();
    let top = || ui.observe(node).window_frame.y;
    let start = top();
    let down = usize::try_from(wm::SB_PAGEDOWN.0).unwrap();
    send(ui.handle(view), wm::WM_VSCROLL, down, 0);
    ui.settle();
    assert!(top() < start - 50.0, "{} from {start}", top());
    press(&[VK_SHIFT], VK_TAB);
    ui.wait_for("the row", || ui.is_focused(node));
    ui.settle();
    assert_eq!(top(), start);
}

/// The control of the Tabs and the window of their page are held at the edge of the view
/// while they are out of it, and have to fit each other once they come in.
#[test]
fn tabs_that_the_user_scrolls_into_view_have_their_row_and_their_page() {
    let ui = Ui::new();
    let view = ui.node(
        WidgetKind::ScrollView,
        &[(PropertyId::Axis, ScrollAxis::Vertical.into())],
    );
    ui.length(view, PropertyId::Height, 120.0);
    let column = ui.app.create(WidgetKind::Column).unwrap();
    let space = |height| {
        let space = ui.app.create(WidgetKind::Column).unwrap();
        ui.length(space, PropertyId::Height, height);
        ui.app.append(column, space).unwrap();
    };
    space(200.0);
    let (node, pages) = tabs(&ui, &["One", "Two"]);
    ui.app.append(column, node).unwrap();
    space(300.0);
    ui.app.append(view, column).unwrap();
    let (window, _) = ui.window(&[view]);
    ui.settle();
    bring_to_front(&ui, window);
    let control = ui.handle(node);
    let place = || ui.observe(node).window_frame.y;
    assert!(place() > 120.0, "{}", place());
    // No turn of the application runs from here on.
    while place() > 20.0 {
        let before = place();
        turn_wheel_over(ui.handle(view));
        ui.wait_for("the view scrolls", || place() < before);
    }
    // SAFETY: takes a point.
    let under = |place| unsafe { wm::WindowFromPoint(place) };
    let row = middle_of_tab(control, 1);
    assert_eq!(under(row), control, "the row of tabs");
    let input = ui.handle(pages[0].input);
    assert_eq!(under(middle(input)), input, "the page");
    click_at(row);
    let change = (node, EventKind::Change, Some("Two".into()));
    assert_eq!(ui.events(1), [change]);
}

/// As with a text field of one line.
#[test]
fn page_up_and_down_in_the_row_of_tabs_scroll_the_view_around_it() {
    let ui = Ui::new();
    let view = ui.node(
        WidgetKind::ScrollView,
        &[(PropertyId::Axis, ScrollAxis::Vertical.into())],
    );
    ui.length(view, PropertyId::Height, 100.0);
    let (node, _) = tabs(&ui, &["One", "Two"]);
    let space = ui.app.create(WidgetKind::Column).unwrap();
    ui.length(space, PropertyId::Height, 400.0);
    let column = ui.app.create(WidgetKind::Column).unwrap();
    ui.app.append(column, node).unwrap();
    ui.app.append(column, space).unwrap();
    ui.app.append(view, column).unwrap();
    let (window, _) = ui.window(&[view]);
    ui.settle();
    bring_to_front(&ui, window);
    ui.app.perform(node, &Action::Focus).unwrap();
    ui.settle();
    let place = || ui.observe(node).window_frame.y;
    let before = place();
    press(&[], VK_NEXT);
    ui.wait_for("the view scrolls down", || place() < before);
    press(&[], VK_PRIOR);
    ui.wait_for("the view scrolls up", || place() == before);
    assert!(ui.is_focused(node));
    assert_eq!(ui.take_events(), []);
}

/// A field with several lines uses Page Up and Down itself, but not with Ctrl.
#[test]
fn a_text_area_on_a_page_leaves_the_keys_for_the_pages_alone() {
    let scene = Scene::new(&["A", "B"]);
    let ui = &scene.ui;
    let text = lines(30);
    let notes = area(ui, &text);
    ui.length(notes, PropertyId::Height, 60.0);
    let column = ui.app.parent(scene.pages[0].label).unwrap().unwrap();
    ui.app.append(column, notes).unwrap();
    ui.settle();
    for (held, key) in [
        (&[VK_CONTROL][..], VK_TAB),
        (&[VK_CONTROL, VK_SHIFT], VK_TAB),
        (&[VK_CONTROL], VK_NEXT),
        (&[VK_CONTROL], VK_PRIOR),
    ] {
        ui.set(scene.tabs, PropertyId::Value, "A");
        ui.settle();
        scene.focus(notes);
        scene.press_and_choose(1, "B", || press(held, key));
        assert!(ui.is_focused(scene.tabs));
        // Neither typed nor scrolled.
        assert_eq!(ui.value(notes, PropertyId::Value), text.as_str().into());
        assert_eq!(first_line(ui, notes), 0, "{key:?}");
    }
    ui.set(scene.tabs, PropertyId::Value, "A");
    ui.settle();
    scene.focus(notes);
    press(&[], VK_NEXT);
    ui.wait_for("the text scrolls", || first_line(ui, notes) > 0);
    assert_eq!(ui.take_events(), []);
}

#[test]
fn tabs_in_the_rows_of_a_list_work_like_any_other() {
    let ui = Ui::new();
    let scene = list::scene(&ui, 50, 90.0, WidgetKind::Tabs, Align::Start);
    bring_to_front(&ui, scene.window);
    let node = scene.row(1).other;
    ui.listen(node, EventKind::Change);
    click_at(middle_of_tab(ui.handle(node), 1));
    let change = |node| (node, EventKind::Change, Some(Value::from("Two")));
    assert_eq!(ui.events(1), [change(node)]);
    // The same in a row that has come into view since.
    scene.scroll_to(&ui, 30);
    let node = scene.row(30).other;
    ui.listen(node, EventKind::Change);
    let tabs = ui.app.children(node).unwrap();
    assert!(ui.app.observe(tabs[0]).unwrap().is_some());
    assert_eq!(ui.app.observe(tabs[1]), Ok(None));
    click_at(middle_of_tab(ui.handle(node), 1));
    assert_eq!(ui.events(1), [change(node)]);
    assert!(ui.app.observe(tabs[1]).unwrap().is_some());
    assert_eq!(ui.app.observe(tabs[0]), Ok(None));
}

/// A control tells what the user does to the window that it was made in.
#[test]
fn a_field_that_has_left_its_page_still_tells_what_is_typed_after_that_is_gone() {
    let scene = Scene::new(&["One", "Two"]);
    let ui = &scene.ui;
    let input = scene.pages[0].input;
    ui.app.append(scene.column, input).unwrap();
    ui.settle();
    ui.app.destroy(scene.pages[0].tab).unwrap();
    ui.settle();
    scene.focus(input);
    type_text("typed");
    ui.wait_for("the text", || {
        ui.value(input, PropertyId::Value) == "typed".into()
    });
    assert_eq!(scene.shown(), Some(1));
}

#[test]
fn a_dialog_gives_its_first_focus_to_the_tabs_in_it() {
    let scene = Scene::new(&["One", "Two"]);
    let ui = &scene.ui;
    let dialog = ui.app.create(WidgetKind::Dialog).unwrap();
    ui.app.append(dialog, scene.tabs).unwrap();
    ui.set(scene.tabs, PropertyId::Value, "Two");
    ui.app.open(dialog, scene.window).unwrap();
    ui.wait_for("the focus", || ui.is_focused(scene.tabs));
    assert_eq!(scene.shown(), Some(1));
    press(&[], VK_TAB);
    ui.wait_for("the text field", || ui.is_focused(scene.pages[1].input));
}

/// What UI Automation finds in a window, with the numbers of its places.
fn found(ui: &Ui, window: NodeId) -> Vec<(i32, String, i32, i32, bool, IUIAutomationElement)> {
    // SAFETY: the class is that of the interface, and the calls are those of one that
    // is there.
    unsafe {
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).unwrap();
        let element = automation.ElementFromHandle(ui.handle(window)).unwrap();
        let everything = automation.CreateTrueCondition().unwrap();
        let all = element.FindAll(TreeScope_Descendants, &everything).unwrap();
        let all = (0..all.Length().unwrap()).map(|at| all.GetElement(at).unwrap());
        let number = |element: &IUIAutomationElement, property| {
            let value = element.GetCurrentPropertyValue(property).unwrap();
            i32::try_from(&value).unwrap_or(-1)
        };
        all.map(|one| {
            let item: Result<IUIAutomationSelectionItemPattern, _> =
                one.GetCurrentPatternAs(UIA_SelectionItemPatternId);
            let is_chosen = item.is_ok_and(|item| item.CurrentIsSelected().unwrap().as_bool());
            (
                one.CurrentControlType().unwrap().0,
                String::from_utf16_lossy(&one.CurrentName().unwrap()),
                number(&one, UIA_PositionInSetPropertyId),
                number(&one, UIA_SizeOfSetPropertyId),
                is_chosen,
                one,
            )
        })
        .collect()
    }
}

#[test]
fn ui_automation_has_the_list_the_tabs_and_the_page() {
    let scene = Scene::new(&["One", "R&D", "Hidden", "Four"]);
    let ui = &scene.ui;
    ui.set(scene.tabs, PropertyId::AccessibleLabel, "Settings");
    ui.set(
        scene.pages[0].tab,
        PropertyId::AccessibleLabel,
        "The first one",
    );
    ui.set(scene.pages[2].tab, PropertyId::Visible, false);
    ui.set(scene.pages[3].tab, PropertyId::Enabled, false);
    ui.settle();
    let all = found(ui, scene.window);
    let of = |kind| {
        let ones = all.iter().filter(move |one| one.0 == kind);
        ones.map(|(_, name, place, count, is_chosen, _)| {
            (name.as_str(), *place, *count, *is_chosen)
        })
        .collect::<Vec<_>>()
    };
    let lists: Vec<_> = of(UIA_TabControlTypeId.0).iter().map(|one| one.0).collect();
    assert_eq!(lists, ["Settings"]);
    let expected = [
        ("The first one", 1, 3, true),
        ("R&D", 2, 3, false),
        ("Four", 3, 3, false),
    ];
    assert_eq!(of(UIA_TabItemControlTypeId.0), expected);
    let names = |all: &[(i32, String, i32, i32, bool, IUIAutomationElement)]| -> Vec<String> {
        let others = all.iter().filter(|one| one.0 != UIA_TabItemControlTypeId.0);
        others.map(|one| one.1.clone()).collect()
    };
    let first = names(&all);
    assert!(first.contains(&"The first one".into()), "{first:?}");
    assert!(!first.contains(&"R&D".into()), "{first:?}");
    // A tool chooses a page as the user does, but not one that is disabled.
    let choose = |name: &str| {
        let found = found(ui, scene.window);
        let is_it = |one: &&(i32, String, i32, i32, bool, IUIAutomationElement)| {
            one.0 == UIA_TabItemControlTypeId.0 && one.1 == name
        };
        let tab = &found.iter().find(is_it).unwrap().5;
        // SAFETY: the pattern is that of the interface.
        let item: IUIAutomationSelectionItemPattern =
            unsafe { tab.GetCurrentPatternAs(UIA_SelectionItemPatternId) }.unwrap();
        // SAFETY: takes nothing.
        let _ = unsafe { item.Select() };
    };
    choose("Four");
    choose("R&D");
    scene.assert_chosen(1, "R&D");
    let second = names(&found(ui, scene.window));
    assert!(second.contains(&"R&D".into()), "{second:?}");
    assert!(!second.contains(&"The first one".into()), "{second:?}");
    // The numbers follow the pages.
    ui.app.destroy(scene.pages[0].tab).unwrap();
    ui.settle();
    let all = found(ui, scene.window);
    let tabs = all.iter().filter(|one| one.0 == UIA_TabItemControlTypeId.0);
    let tabs: Vec<_> = tabs.map(|one| (one.1.as_str(), one.2, one.3)).collect();
    assert_eq!(tabs, [("R&D", 1, 2), ("Four", 2, 2)]);
}
