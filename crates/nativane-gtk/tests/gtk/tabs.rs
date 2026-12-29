//! Tabs with the notebook that GTK shows for them: which page is on the screen, where the
//! focus and the keys go, and what assistive technology is told, which the conformance
//! suite cannot read.

use gtk4::prelude::*;
use nativane_core::{Action, ActionError, EventKind, NodeId, PropertyId, WidgetKind};

use crate::appearance::{has, has_state, relation};
use crate::support::{Ui, gtk_test, px, text, wait_until};
use crate::x11::{CONTROL, END, HOME, LEFT, PAGE_DOWN, PAGE_UP, RIGHT, TAB, User};

/// A button, Tabs with a TextInput on each page, and another button.
struct Scene {
    ui: Ui,
    window: NodeId,
    column: NodeId,
    above: NodeId,
    tabs: NodeId,
    pages: Vec<(NodeId, NodeId)>,
    below: NodeId,
}

fn button(ui: &Ui, parent: NodeId, label: &str) -> NodeId {
    ui.add(
        parent,
        WidgetKind::Button,
        &[(PropertyId::Text, text(label))],
    )
}

fn scene(names: &[&str]) -> Scene {
    let ui = Ui::new();
    let window = ui.window(500.0, 400.0);
    // By which the user of the tests finds it.
    ui.set(window, PropertyId::Title, "Settings");
    let column = ui.add(window, WidgetKind::Column, &[]);
    let above = button(&ui, column, "Above");
    let tabs = ui.add(column, WidgetKind::Tabs, &[]);
    let pages = names.iter().map(|name| {
        let tab = ui.add(tabs, WidgetKind::Tab, &[(PropertyId::Text, text(name))]);
        let content = ui.add(tab, WidgetKind::Column, &[]);
        let input = ui.add(content, WidgetKind::TextInput, &[]);
        ui.listen(input, EventKind::Change);
        (tab, input)
    });
    let pages = pages.collect();
    let below = button(&ui, column, "Below");
    ui.listen(tabs, EventKind::Change);
    ui.settle();
    Scene {
        ui,
        window,
        column,
        above,
        tabs,
        pages,
        below,
    }
}

impl Scene {
    fn user(&self) -> User {
        User::at(&self.ui.gtk_window(self.window))
    }

    fn focus(&self, node: NodeId) {
        self.ui.settle();
        self.ui.app.perform(node, &Action::Focus).unwrap();
        self.ui.settle();
        assert!(self.is_focused(node));
    }

    fn is_focused(&self, node: NodeId) -> bool {
        let observed = self.ui.app.observe(node).unwrap();
        observed.is_some_and(|observed| observed.focused)
    }

    fn wait_focused(&self, what: &str, node: NodeId) {
        wait_until(what, || self.is_focused(node));
        self.ui.settle();
    }

    fn notebook(&self) -> gtk4::Notebook {
        let outer: gtk4::Widget = self.ui.widget(self.tabs);
        outer.first_child().unwrap().downcast().unwrap()
    }

    /// The tab of a page, which GTK has made around the label.
    fn tab(&self, page: usize) -> gtk4::Widget {
        let page: gtk4::Widget = self.ui.widget(self.pages[page].0);
        let label = self.notebook().tab_label(&page).unwrap();
        label.parent().unwrap()
    }

    /// The one page that is on the screen, and that the tabs say is chosen.
    #[track_caller]
    fn shown(&self) -> Option<usize> {
        let is_mapped = |node: NodeId| self.ui.widget::<gtk4::Widget>(node).is_mapped();
        let shown: Vec<_> = (0..self.pages.len())
            .filter(|page| is_mapped(self.pages[*page].0))
            .collect();
        assert!(shown.len() <= 1, "{shown:?}");
        for page in &shown {
            let state = self.tab(*page).state_flags();
            assert!(state.contains(gtk4::StateFlags::CHECKED));
            assert!(is_mapped(self.pages[*page].1));
        }
        shown.first().copied()
    }

    /// The user has just chosen this page, and the application has heard of it once.
    #[track_caller]
    fn assert_chosen(&self, page: usize, name: &str) {
        wait_until(name, || !self.ui.events.borrow().is_empty());
        self.ui.settle();
        let event = (self.tabs, EventKind::Change, Some(name.into()));
        assert_eq!(self.ui.take_events(), [event]);
        assert_eq!(self.shown(), Some(page));
    }

    #[track_caller]
    fn assert_nothing_chosen(&self, page: usize) {
        self.ui.settle();
        assert_eq!(self.ui.take_events(), []);
        assert_eq!(self.shown(), Some(page));
    }
}

#[test]
fn the_pages_lie_where_the_core_has_put_them() {
    gtk_test(|| {
        let scene = scene(&["One", "Two", "Three"]);
        let (ui, window) = (&scene.ui, scene.window);
        // Only the last page is wide and high.
        let content = ui.app.parent(scene.pages[2].1).unwrap().unwrap();
        ui.set(content, PropertyId::Width, px(300.0));
        ui.set(content, PropertyId::Height, px(150.0));
        for (page, name) in [(0, "One"), (2, "Three")] {
            ui.set(scene.tabs, PropertyId::Value, name);
            ui.settle();
            assert_eq!(scene.shown(), Some(page));
            let (tab, input) = scene.pages[page];
            ui.assert_placed(window, &[scene.tabs, tab, input, scene.below]);
            assert_eq!(ui.core_place(tab)[2..], [300.0, 150.0]);
        }
        // They fill a frame, and their pages with it.
        ui.set(scene.tabs, PropertyId::Width, px(420.0));
        ui.set(scene.tabs, PropertyId::Height, px(230.0));
        ui.settle();
        let (tab, input) = scene.pages[2];
        ui.assert_placed(window, &[scene.tabs, tab, input, scene.below]);
        assert!(ui.core_place(tab)[2] > 400.0);
        assert_eq!(ui.take_events(), []);
    });
}

#[test]
fn a_taller_text_in_a_tab_moves_the_pages_down() {
    gtk_test(|| {
        let scene = scene(&["One", "Two"]);
        let ui = &scene.ui;
        let before = ui.core_place(scene.pages[0].0)[1];
        ui.set(scene.pages[1].0, PropertyId::Text, "Two\nlines\nmore");
        ui.settle();
        assert!(ui.core_place(scene.pages[0].0)[1] > before + 10.0);
        ui.assert_placed(scene.window, &[scene.tabs, scene.pages[0].0, scene.below]);
        ui.set(scene.pages[1].0, PropertyId::Visible, false);
        ui.settle();
        assert_eq!(ui.core_place(scene.pages[0].0)[1], before);
        ui.assert_placed(scene.window, &[scene.tabs, scene.pages[0].0, scene.below]);
    });
}

/// By nature they are exactly as wide as all tabs. With less GTK scrolls them, and
/// nothing lies over a neighbour.
#[test]
fn all_tabs_are_in_view_by_nature_and_can_be_reached_in_a_narrow_frame() {
    gtk_test(|| {
        let names = ["Appearance", "Notifications", "Accounts", "Privacy"];
        let scene = scene(&names);
        let ui = &scene.ui;
        let in_view = || {
            let tabs = (0..names.len()).map(|page| scene.tab(page));
            tabs.filter(WidgetExt::is_mapped).count()
        };
        assert_eq!(in_view(), names.len());
        let natural = ui.core_place(scene.tabs)[2];
        ui.set(scene.tabs, PropertyId::Width, px(natural - 1.0));
        ui.settle();
        assert!(in_view() < names.len());
        let user = scene.user();
        for width in [200.0, 40.0] {
            ui.set(scene.tabs, PropertyId::Width, px(width));
            ui.set(scene.tabs, PropertyId::Value, names[0]);
            ui.settle();
            ui.assert_placed(scene.window, &[scene.tabs, scene.below]);
            let outer: gtk4::Widget = ui.widget(scene.tabs);
            assert_eq!(outer.overflow(), gtk4::Overflow::Hidden);
            let page = ui.app.observe(scene.pages[0].0).unwrap().unwrap().frame;
            let core = ui.tap.frames.borrow()[&scene.pages[0].0];
            assert!((page.width - core.width).abs() < 1.0, "{page:?} {core:?}");
            scene.focus(scene.tabs);
            for (page, name) in names.iter().enumerate().skip(1) {
                user.press(RIGHT);
                scene.assert_chosen(page, name);
                assert!(scene.tab(page).is_mapped());
            }
        }
    });
}

#[test]
fn the_buttons_beside_the_tabs_pass_over_a_page_that_is_disabled() {
    gtk_test(|| {
        let scene = scene(&["Appearance", "Notifications", "Accounts", "Privacy"]);
        let ui = &scene.ui;
        ui.set(scene.pages[1].0, PropertyId::Enabled, false);
        ui.set(scene.tabs, PropertyId::Width, px(200.0));
        ui.settle();
        let user = scene.user();
        let window = ui.gtk_window(scene.window);
        let row = scene.tab(0).parent().unwrap();
        let arrow = |class: &str| {
            let children = std::iter::successors(row.first_child(), WidgetExt::next_sibling);
            let mut arrows = children.filter(|child| child.is::<gtk4::Button>());
            arrows.find(|child| child.has_css_class(class)).unwrap()
        };
        user.click(&window, &arrow("up"));
        scene.assert_chosen(2, "Accounts");
        user.click(&window, &arrow("up"));
        scene.assert_chosen(3, "Privacy");
        user.click(&window, &arrow("down"));
        scene.assert_chosen(2, "Accounts");
        user.click(&window, &arrow("down"));
        scene.assert_chosen(0, "Appearance");
        scene.wait_focused("the tabs", scene.tabs);
    });
}

#[test]
fn the_keys_pass_over_pages_that_are_disabled_or_hidden() {
    gtk_test(|| {
        let scene = scene(&["One", "Two", "Three", "Four", "Five"]);
        let ui = &scene.ui;
        ui.set(scene.pages[0].0, PropertyId::Enabled, false);
        ui.set(scene.pages[2].0, PropertyId::Visible, false);
        ui.set(scene.pages[4].0, PropertyId::Enabled, false);
        ui.set(scene.tabs, PropertyId::Value, "Two");
        ui.settle();
        let user = scene.user();
        scene.focus(scene.tabs);
        for (key, page, name) in [
            (RIGHT, 3, "Four"),
            (RIGHT, 1, "Two"),
            (LEFT, 3, "Four"),
            (HOME, 1, "Two"),
            (END, 3, "Four"),
        ] {
            user.press(key);
            scene.assert_chosen(page, name);
            assert!(scene.is_focused(scene.tabs));
        }
        // Also with the focus on the page, from where it goes to the tabs.
        for (key, page, name) in [(PAGE_DOWN, 1, "Two"), (PAGE_UP, 3, "Four")] {
            scene.focus(scene.pages[scene.shown().unwrap()].1);
            user.chord(&[CONTROL], key);
            scene.assert_chosen(page, name);
            assert!(scene.is_focused(scene.tabs));
        }
        // The application may show it, and the keys lead away.
        ui.set(scene.tabs, PropertyId::Value, "One");
        ui.settle();
        assert_eq!(scene.shown(), Some(0));
        scene.focus(scene.tabs);
        user.press(RIGHT);
        scene.assert_chosen(1, "Two");
    });
}

#[test]
fn a_click_chooses_a_page_and_gives_the_tabs_the_focus() {
    gtk_test(|| {
        let scene = scene(&["One", "Two", "Three"]);
        let ui = &scene.ui;
        ui.set(scene.pages[2].0, PropertyId::Enabled, false);
        ui.settle();
        let user = scene.user();
        let window = ui.gtk_window(scene.window);
        for before in [scene.above, scene.pages[0].1] {
            ui.set(scene.tabs, PropertyId::Value, "One");
            scene.focus(before);
            user.click(&window, &scene.tab(1));
            scene.assert_chosen(1, "Two");
            assert!(scene.is_focused(scene.tabs));
        }
        // What is shown already is no choice.
        user.click(&window, &scene.tab(1));
        scene.assert_nothing_chosen(1);
        scene.focus(scene.pages[1].1);
        user.click(&window, &scene.tab(2));
        scene.assert_nothing_chosen(1);
        assert!(scene.is_focused(scene.pages[1].1));
        user.point(&window, &scene.tab(0));
        user.turn_wheel();
        scene.assert_nothing_chosen(1);
        // As a whole, and then again.
        ui.set(scene.tabs, PropertyId::Enabled, false);
        ui.settle();
        user.click(&window, &scene.tab(0));
        scene.assert_nothing_chosen(1);
        ui.set(scene.tabs, PropertyId::Enabled, true);
        ui.settle();
        user.click(&window, &scene.tab(0));
        scene.assert_chosen(0, "One");
    });
}

#[test]
fn tab_goes_to_the_tabs_and_through_the_page_that_is_shown() {
    gtk_test(|| {
        let scene = scene(&["One", "Two"]);
        scene.ui.set(scene.tabs, PropertyId::Value, "Two");
        let user = scene.user();
        scene.focus(scene.above);
        let order = [scene.tabs, scene.pages[1].1, scene.below];
        for node in order {
            user.press(TAB);
            scene.wait_focused("the next one", node);
        }
        for node in order.iter().rev().skip(1) {
            user.shift_press(TAB);
            scene.wait_focused("the one before", *node);
        }
        user.shift_press(TAB);
        scene.wait_focused("the button above", scene.above);
    });
}

/// GTK goes to another page by itself when one is hidden, moved or taken out.
#[test]
fn only_what_the_core_says_changes_the_page() {
    gtk_test(|| {
        let scene = scene(&["One", "Two", "Three"]);
        let ui = &scene.ui;
        ui.set(scene.tabs, PropertyId::Value, "Two");
        ui.settle();
        assert_eq!(scene.shown(), Some(1));
        ui.app.insert(scene.tabs, scene.pages[1].0, 0).unwrap();
        ui.settle();
        assert_eq!(scene.shown(), Some(1));
        ui.app.insert(scene.tabs, scene.pages[0].0, 0).unwrap();
        ui.set(scene.pages[2].0, PropertyId::Visible, false);
        ui.settle();
        assert_eq!(scene.shown(), Some(1));
        ui.set(scene.pages[1].0, PropertyId::Visible, false);
        ui.settle();
        assert_eq!(scene.shown(), Some(0));
        ui.set(scene.pages[0].0, PropertyId::Visible, false);
        ui.settle();
        assert_eq!(scene.shown(), None);
        let refused = ui.app.perform(scene.tabs, &Action::Focus);
        assert!(
            matches!(refused, Err(ActionError::Failed(_))),
            "{refused:?}"
        );
        ui.set(scene.pages[2].0, PropertyId::Visible, true);
        ui.settle();
        assert_eq!(scene.shown(), Some(2));
        ui.set(scene.pages[1].0, PropertyId::Visible, true);
        ui.settle();
        assert_eq!(scene.shown(), Some(1));
        ui.app.destroy(scene.pages[1].0).unwrap();
        ui.app.destroy(scene.pages[2].0).unwrap();
        ui.set(scene.pages[0].0, PropertyId::Visible, true);
        ui.settle();
        assert_eq!(ui.app.shown_page(scene.tabs), Ok(Some(scene.pages[0].0)));
        assert!(ui.widget::<gtk4::Widget>(scene.pages[0].0).is_mapped());
        assert_eq!(ui.take_events(), []);
    });
}

#[test]
fn the_focus_of_a_page_goes_to_the_tabs_only_when_another_one_is_shown() {
    gtk_test(|| {
        let scene = scene(&["One", "Two", "Three"]);
        let ui = &scene.ui;
        let window = ui.gtk_window(scene.window);
        let nobody = || {
            ui.settle();
            assert_eq!(gtk4::prelude::GtkWindowExt::focus(&window), None);
        };
        let [first, second, third] = [0, 1, 2].map(|page: usize| scene.pages[page]);
        scene.focus(first.1);
        ui.set(scene.tabs, PropertyId::Value, "Two");
        ui.settle();
        assert!(scene.is_focused(scene.tabs));
        // A page that moves and stays shown keeps it.
        scene.focus(second.1);
        ui.app.insert(scene.tabs, second.0, 0).unwrap();
        ui.settle();
        assert!(scene.is_focused(second.1));
        // Now the first one is shown, and the move shows another.
        ui.set(scene.tabs, PropertyId::Value, "");
        ui.settle();
        assert!(scene.is_focused(second.1));
        ui.app.insert(scene.tabs, second.0, 2).unwrap();
        ui.settle();
        assert_eq!(scene.shown(), Some(0));
        assert!(scene.is_focused(scene.tabs));
        // Nobody inherits it from what the application takes away.
        scene.focus(first.1);
        ui.set(first.0, PropertyId::Enabled, false);
        nobody();
        ui.set(first.0, PropertyId::Enabled, true);
        ui.settle();
        scene.focus(first.1);
        ui.set(first.0, PropertyId::Visible, false);
        nobody();
        scene.focus(third.1);
        ui.app.destroy(third.0).unwrap();
        nobody();
    });
}

#[test]
fn the_tabs_keep_their_focus_whichever_page_is_shown_as_long_as_there_is_one() {
    gtk_test(|| {
        let scene = scene(&["One", "Two", "Three"]);
        let ui = &scene.ui;
        let user = scene.user();
        let [first, second, third] = [0, 1, 2].map(|page: usize| scene.pages[page].0);
        scene.focus(scene.tabs);
        ui.set(scene.tabs, PropertyId::Value, "Two");
        ui.settle();
        assert!(scene.is_focused(scene.tabs));
        // The keys go on from the page that is shown.
        user.press(RIGHT);
        scene.assert_chosen(2, "Three");
        user.press(LEFT);
        scene.assert_chosen(1, "Two");
        user.press(TAB);
        scene.wait_focused("what is on the page", scene.pages[1].1);
        scene.focus(scene.tabs);
        ui.app.destroy(second).unwrap();
        ui.settle();
        assert!(scene.is_focused(scene.tabs), "the page is gone");
        ui.app.insert(scene.tabs, first, 1).unwrap();
        ui.settle();
        assert!(scene.is_focused(scene.tabs), "the page has moved");
        ui.set(third, PropertyId::Visible, false);
        ui.settle();
        assert!(scene.is_focused(scene.tabs), "the page is hidden");
        // Without a page they take none, neither from the application nor from the user.
        ui.set(first, PropertyId::Visible, false);
        ui.settle();
        let window = ui.gtk_window(scene.window);
        assert_eq!(gtk4::prelude::GtkWindowExt::focus(&window), None);
        scene.focus(scene.above);
        user.press(TAB);
        scene.wait_focused("the button below", scene.below);
        user.shift_press(TAB);
        scene.wait_focused("the button above", scene.above);
        ui.set(first, PropertyId::Visible, true);
        ui.settle();
        user.press(TAB);
        scene.wait_focused("the tabs", scene.tabs);
        assert_eq!(ui.take_events(), []);
    });
}

#[test]
fn what_the_user_has_typed_stays_on_its_page() {
    gtk_test(|| {
        let scene = scene(&["One", "Two"]);
        let ui = &scene.ui;
        let user = scene.user();
        scene.focus(scene.pages[0].1);
        user.type_text("typed");
        wait_until("the text", || {
            ui.value(scene.pages[0].1, PropertyId::Value) == text("typed")
        });
        ui.settle();
        ui.take_events();
        user.chord(&[CONTROL], PAGE_DOWN);
        scene.assert_chosen(1, "Two");
        user.chord(&[CONTROL], PAGE_DOWN);
        scene.assert_chosen(0, "One");
        let entry: gtk4::Entry = ui.widget(scene.pages[0].1);
        assert_eq!(entry.text(), "typed");
    });
}

#[test]
fn a_tab_has_a_name_a_place_and_a_state_and_the_page_its_name() {
    use gtk4::AccessibleProperty::{Description, Label};
    use gtk4::AccessibleRelation::{LabelledBy, PosInSet, SetSize};
    gtk_test(|| {
        let scene = scene(&["One", "Two", "Three"]);
        let ui = &scene.ui;
        ui.set(scene.tabs, PropertyId::AccessibleLabel, "Settings");
        ui.set(
            scene.pages[2].0,
            PropertyId::AccessibleLabel,
            "The third one",
        );
        ui.set(
            scene.pages[2].0,
            PropertyId::AccessibleDescription,
            "Rarely",
        );
        // GTK numbers and names the tabs anew each time that one comes or goes.
        ui.set(scene.pages[0].0, PropertyId::Visible, false);
        ui.add(
            scene.tabs,
            WidgetKind::Tab,
            &[(PropertyId::Text, text("Four"))],
        );
        // The text of the tab does not name what is on the page.
        let label = ui.add(
            ui.app.parent(scene.pages[2].1).unwrap().unwrap(),
            WidgetKind::Label,
            &[(PropertyId::Text, text("on it"))],
        );
        ui.set(scene.pages[2].0, PropertyId::Text, "3");
        ui.settle();
        let list = scene.tab(1).parent().unwrap();
        assert_eq!(list.accessible_role(), gtk4::AccessibleRole::TabList);
        assert!(has(&list, Label, c"Settings"));
        assert!(has(&scene.notebook(), Label, c"Settings"));
        for (page, name, place) in [(1, c"Two", 1), (2, c"The third one", 2)] {
            let tab = scene.tab(page);
            assert_eq!(tab.accessible_role(), gtk4::AccessibleRole::Tab);
            assert!(has(&tab, Label, name));
            let label = tab.first_child().unwrap();
            assert!(has(&label, Label, name));
            assert_eq!(relation(&tab, PosInSet), Some(place));
            assert_eq!(relation(&tab, SetSize), Some(3));
            let state = gtk4::AccessibleState::Selected;
            let is_selected = has_state(&tab, state, i32::from(true));
            assert_eq!(is_selected, page == 1);
            let widget: gtk4::Widget = ui.widget(scene.pages[page].0);
            let stack = widget.parent().and_downcast::<gtk4::Stack>().unwrap();
            assert!(gtk4::test_accessible_has_relation(
                &stack.page(&widget),
                LabelledBy
            ));
        }
        assert!(has(&scene.tab(2), Description, c"Rarely"));
        let label: gtk4::Widget = ui.widget(label);
        assert!(has(&label, Label, c"on it"));
    });
}

/// The inner ones have the keys, and what gets the focus comes into view.
#[test]
fn tabs_on_a_page_of_tabs_in_a_view_work_like_any_others() {
    gtk_test(|| {
        let scene = scene(&["One", "Two"]);
        let ui = &scene.ui;
        ui.set(scene.column, PropertyId::Height, px(300.0));
        let view = ui.add(
            scene.column,
            WidgetKind::ScrollView,
            &[(PropertyId::Height, px(120.0))],
        );
        let long = ui.add(view, WidgetKind::Column, &[]);
        ui.add(
            long,
            WidgetKind::Column,
            &[
                (PropertyId::Height, px(400.0)),
                (PropertyId::Width, px(9.0)),
            ],
        );
        ui.app.append(long, scene.tabs).unwrap();
        let page = ui.app.parent(scene.pages[0].1).unwrap().unwrap();
        let inner = ui.add(page, WidgetKind::Tabs, &[]);
        ui.listen(inner, EventKind::Change);
        let inputs = ["A", "B"].map(|name| {
            let tab = ui.add(inner, WidgetKind::Tab, &[(PropertyId::Text, text(name))]);
            let content = ui.add(tab, WidgetKind::Column, &[]);
            ui.add(
                content,
                WidgetKind::Column,
                &[(PropertyId::Height, px(200.0))],
            );
            ui.add(content, WidgetKind::TextInput, &[])
        });
        ui.settle();
        let is_in_view = |node: NodeId| {
            let [_, y, _, height] = ui.place(scene.window, node);
            let [_, top, _, room] = ui.place(scene.window, view);
            y >= top - 1.0 && y + height.min(20.0) <= top + room + 1.0
        };
        let user = scene.user();
        scene.focus(scene.tabs);
        assert!(is_in_view(scene.tabs));
        scene.focus(inputs[0]);
        assert!(is_in_view(inputs[0]));
        user.chord(&[CONTROL], PAGE_DOWN);
        wait_until("the inner page", || !ui.events.borrow().is_empty());
        ui.settle();
        let event = (inner, EventKind::Change, Some("B".into()));
        assert_eq!(ui.take_events(), [event]);
        scene.wait_focused("the inner tabs", inner);
        assert!(is_in_view(inner));
        // The page that goes takes the inner ones with the focus in them along.
        scene.focus(inputs[1]);
        ui.set(scene.tabs, PropertyId::Value, "Two");
        ui.settle();
        assert!(scene.is_focused(scene.tabs));
        assert_eq!(ui.app.observe(inner), Ok(None));
    });
}

#[test]
fn a_dialog_gives_its_first_focus_to_the_tabs_in_it() {
    gtk_test(|| {
        let scene = scene(&["One", "Two"]);
        let ui = &scene.ui;
        let dialog = ui.app.create(WidgetKind::Dialog).unwrap();
        ui.set(dialog, PropertyId::Title, "Dialog");
        ui.app.append(dialog, scene.tabs).unwrap();
        ui.app.open(dialog, scene.window).unwrap();
        ui.settle();
        let user = User::at(&ui.gtk_window(dialog));
        scene.wait_focused("the tabs", scene.tabs);
        user.press(RIGHT);
        scene.assert_chosen(1, "Two");
    });
}

#[test]
fn a_widget_in_a_native_host_waits_on_a_page_that_is_not_shown() {
    gtk_test(|| {
        let scene = scene(&["One", "Two"]);
        let ui = &scene.ui;
        let page = ui.app.parent(scene.pages[1].1).unwrap().unwrap();
        let host = ui.add(page, WidgetKind::NativeHost, &[]);
        let widget = gtk4::Button::with_label("A widget of GTK");
        nativane_gtk::attach(&ui.app, host, &widget).unwrap();
        ui.settle();
        assert!(!widget.is_mapped());
        // It counts for the size all the same.
        assert!(
            ui.core_place(scene.tabs)[3]
                > 60.0 + f64::from(widget.measure(gtk4::Orientation::Vertical, -1).1)
        );
        ui.set(scene.tabs, PropertyId::Value, "Two");
        ui.settle();
        assert!(widget.is_mapped());
        ui.assert_placed(scene.window, &[host]);
        scene.focus(host);
        assert!(widget.has_focus());
        ui.set(scene.tabs, PropertyId::Value, "One");
        ui.settle();
        assert!(scene.is_focused(scene.tabs));
        assert!(!widget.is_mapped());
    });
}

/// A frame that is too small cuts them off.
#[test]
fn nothing_lies_beyond_a_frame_that_is_too_small() {
    gtk_test(|| {
        let scene = scene(&["One", "Two"]);
        let ui = &scene.ui;
        ui.set(scene.tabs, PropertyId::Width, px(20.0));
        ui.set(scene.tabs, PropertyId::Height, px(10.0));
        ui.settle();
        ui.assert_placed(scene.window, &[scene.tabs, scene.below]);
        let outer: gtk4::Widget = ui.widget(scene.tabs);
        assert_eq!((outer.width(), outer.height()), (20, 10));
        let beside = outer.parent().unwrap();
        let bounds = outer.compute_bounds(&beside).unwrap();
        let point = |x: f32, y: f32| (f64::from(bounds.x() + x), f64::from(bounds.y() + y));
        let (x, y) = point(30.0, 5.0);
        let there = beside.pick(x, y, gtk4::PickFlags::DEFAULT);
        assert!(!there.is_some_and(|widget| widget.is_ancestor(&outer)));
        let page: gtk4::Widget = ui.widget(scene.pages[0].0);
        assert_eq!(page.overflow(), gtk4::Overflow::Hidden);
    });
}
