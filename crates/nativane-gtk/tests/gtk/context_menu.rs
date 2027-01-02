//! Context menus with real clicks and keys: what opens them, and what they leave. GTK
//! gives the focus to the first entry of a menu that opens.

use gtk4::gdk;
use gtk4::prelude::*;
use nativane_core::{
    Action, EnumValue, EventKind, MenuRole, NodeId, PropertyId, Strings, Value, WidgetKind,
};

use crate::list::list_in;
use crate::support::{Ui, change_while_animated, gtk_test, px, take_warnings, text, wait_until};
use crate::table::Names;
use crate::x11::{DOWN, ESCAPE, F10, RETURN, User};

const MENU: u32 = 0xff67;

struct Scene {
    ui: Ui,
    window: NodeId,
    column: NodeId,
    input: NodeId,
    button: NodeId,
}

/// Fails for the warnings so far, but for one that is GTK's own (4.18). A menu that is
/// closed by the user is hidden before it is unparented, and on a busy machine GTK may
/// only then handle that the pointer was on it, which it remembers. As the next menu
/// opens and takes the grab, GTK asks for the position of the pointer on the surface of
/// the old one, which has none: `gtk_window_grab_notify`, seen with gdb.
#[track_caller]
fn forgive_the_menu_before() {
    let gtks = "gdk_surface_get_device_position: assertion 'GDK_IS_SURFACE (surface)' failed";
    let others: Vec<String> = take_warnings()
        .into_iter()
        .filter(|warning| warning != gtks)
        .collect();
    assert_eq!(others, Vec::<String>::new(), "GTK warnings");
}

fn titled(title: &str) -> (PropertyId, Value) {
    (PropertyId::Text, text(title))
}

impl Scene {
    fn new() -> Scene {
        let ui = Ui::new();
        let window = ui.window(300.0, 200.0);
        ui.set(window, PropertyId::Title, "context menus");
        let column = ui.add(
            window,
            WidgetKind::Column,
            &[(PropertyId::Grow, 1.0.into())],
        );
        let input = ui.add(column, WidgetKind::TextInput, &[]);
        let button = ui.add(column, WidgetKind::Button, &[titled("Go")]);
        Scene {
            ui,
            window,
            column,
            input,
            button,
        }
    }

    /// Gives a node a menu with one item.
    fn give(&self, node: NodeId, title: &str) -> (NodeId, NodeId) {
        let menu = self.ui.app.create(WidgetKind::Menu).unwrap();
        self.ui.app.set_context_menu(node, Some(menu)).unwrap();
        let item = self.ui.add(menu, WidgetKind::MenuItem, &[titled(title)]);
        self.ui.listen(item, EventKind::Click);
        (menu, item)
    }

    fn user(&self) -> User {
        self.ui.settle();
        User::at(&self.gtk())
    }

    fn gtk(&self) -> gtk4::Window {
        self.ui.gtk_window(self.window)
    }

    /// The menu that is open at a node.
    fn open_at(&self, node: NodeId) -> Option<gtk4::PopoverMenu> {
        menu_in(&self.ui.widget(node))
    }

    /// A Table with the records n0, n1 and so on, and its handler for `change`.
    fn table(&self, count: usize) -> (NodeId, Names) {
        let set = [
            (PropertyId::Height, px(200.0)),
            (PropertyId::Multiple, true.into()),
        ];
        let table = self.ui.add(self.column, WidgetKind::Table, &set);
        self.ui
            .add(table, WidgetKind::TableColumn, &[titled("Name")]);
        let names = Names::default();
        let all = (0..count).map(|n| format!("n{n}")).collect();
        names.all.replace(all);
        let app = &self.ui.app;
        app.set_records(table, count, names.clone()).unwrap();
        self.ui.listen(table, EventKind::Change);
        (table, names)
    }

    fn row(&self, table: NodeId, row: usize) -> gtk4::Widget {
        // The header is such a row too.
        let view: gtk4::Widget = self.ui.widget(table);
        find(&view, "ColumnViewRow", &mut Vec::new())[row + 1].clone()
    }

    fn right_click_row(&self, user: &User, table: NodeId, row: usize) {
        user.right_click(&self.gtk(), &self.row(table, row));
        self.ui.settle();
    }

    #[track_caller]
    fn wait_for_menu(&self, node: NodeId) {
        wait_until("the menu to open", || self.open_at(node).is_some());
        self.ui.settle();
        forgive_the_menu_before();
    }

    #[track_caller]
    fn wait_for_no_menu(&self, node: NodeId) {
        wait_until("the menu to close", || self.open_at(node).is_none());
        self.ui.settle();
    }

    fn right_click(&self, user: &User, node: NodeId) {
        user.right_click(&self.gtk(), &self.ui.widget::<gtk4::Widget>(node));
        self.ui.settle();
    }

    #[track_caller]
    fn expect_clicks(&self, items: &[NodeId]) {
        wait_until("a click", || self.ui.events.borrow().len() >= items.len());
        self.ui.settle();
        let clicked: Vec<_> = self.ui.take_events().iter().map(|event| event.0).collect();
        assert_eq!(clicked, items);
    }

    fn focus(&self) -> Option<gtk4::Widget> {
        gtk4::prelude::GtkWindowExt::focus(&self.gtk())
    }

    /// As the application knows it, for which a menu does not have the focus.
    fn has_focus(&self, node: NodeId) -> bool {
        self.ui.app.observe(node).unwrap().unwrap().focused
    }

    fn focus_on(&self, node: NodeId) -> gtk4::Widget {
        self.ui.app.focus(node).unwrap();
        self.ui.settle();
        self.focus().unwrap()
    }
}

#[test]
fn the_right_button_opens_the_innermost_one_and_the_focus_comes_back() {
    gtk_test(|| {
        let scene = Scene::new();
        let (_, outer) = scene.give(scene.column, "Outer");
        let (menu, inner) = scene.give(scene.button, "Inner");
        let user = scene.user();
        let focus = scene.focus_on(scene.input);

        scene.right_click(&user, scene.button);
        scene.wait_for_menu(scene.button);
        assert!(scene.open_at(scene.column).is_none());
        // For the application the focus has not moved.
        let seen = scene.ui.app.observe(scene.input).unwrap().unwrap();
        assert!(seen.focused);
        user.press(RETURN);
        scene.wait_for_no_menu(scene.button);
        scene.expect_clicks(&[inner]);
        assert_eq!(scene.focus(), Some(focus.clone()));

        scene.right_click(&user, scene.button);
        scene.wait_for_menu(scene.button);
        user.press(ESCAPE);
        scene.wait_for_no_menu(scene.button);
        scene.expect_clicks(&[]);
        assert_eq!(scene.focus(), Some(focus));

        // What is disabled, and a menu that shows nothing, leave it to what is around.
        scene.ui.set(scene.button, PropertyId::Enabled, false);
        scene.right_click(&user, scene.button);
        scene.wait_for_menu(scene.column);
        user.press(ESCAPE);
        scene.wait_for_no_menu(scene.column);
        scene.ui.set(scene.button, PropertyId::Enabled, true);
        scene.ui.set(menu, PropertyId::Visible, false);
        scene.right_click(&user, scene.button);
        scene.wait_for_menu(scene.column);
        user.press(RETURN);
        scene.expect_clicks(&[outer]);
    });
}

#[test]
fn the_keys_for_it_open_that_of_the_control_with_the_focus_once() {
    gtk_test(|| {
        let scene = Scene::new();
        let (_, item) = scene.give(scene.column, "Outer");
        let user = scene.user();
        let focus = scene.focus_on(scene.button);
        for open in [(&|| user.press(MENU)) as &dyn Fn(), &|| {
            user.shift_press(F10)
        }] {
            open();
            scene.wait_for_menu(scene.column);
            user.press(RETURN);
            scene.wait_for_no_menu(scene.column);
            scene.expect_clicks(&[item]);
            assert_eq!(scene.focus(), Some(focus.clone()));
        }
        user.hold(MENU);
        scene.wait_for_menu(scene.column);
        let first = scene.open_at(scene.column);
        user.hold(MENU);
        scene.ui.settle();
        user.release(MENU);
        assert_eq!(scene.open_at(scene.column), first);
    });
}

#[test]
fn a_text_input_has_its_own_menu_until_it_gets_another() {
    gtk_test(|| {
        let scene = Scene::new();
        scene.give(scene.column, "Outer");
        let user = scene.user();
        let entry: gtk4::Entry = scene.ui.widget(scene.input);
        let own = entry.delegate().and_downcast::<gtk4::Text>().unwrap();
        let of_gtk = || {
            let mut children = std::iter::successors(own.first_child(), WidgetExt::next_sibling);
            children.any(|child| child.is::<gtk4::PopoverMenu>() && child.is_mapped())
        };
        scene.right_click(&user, scene.input);
        wait_until("the menu of GTK", of_gtk);
        scene.ui.settle();
        assert!(scene.open_at(scene.column).is_none());
        user.press(ESCAPE);
        wait_until("the menu of GTK to close", || !of_gtk());
        scene.focus_on(scene.button);

        let (menu, copy) = scene.give(scene.input, "");
        let role = Value::Enum(EnumValue::MenuRole(MenuRole::SelectAll));
        scene.ui.set(copy, PropertyId::Role, role);
        scene.ui.set(scene.input, PropertyId::Value, "text");
        scene.ui.settle();
        scene.right_click(&user, scene.input);
        scene.wait_for_menu(scene.input);
        assert!(!of_gtk());
        user.press(RETURN);
        scene.wait_for_no_menu(scene.input);
        // It acts on the text, which has the focus since the click.
        wait_until("the selection", || own.selection_bounds() == Some((0, 4)));
        assert!(own.has_focus());

        scene.ui.app.destroy(menu).unwrap();
        scene.ui.settle();
        scene.right_click(&user, scene.input);
        wait_until("the menu of GTK", of_gtk);
    });
}

#[test]
fn a_text_area_has_its_own_menu_until_it_gets_another() {
    gtk_test(|| {
        let scene = Scene::new();
        let ui = &scene.ui;
        ui.set(scene.window, PropertyId::Height, px(300.0));
        let value = "line\n".repeat(50);
        let area = [
            (PropertyId::Value, Value::from(value.as_str())),
            (PropertyId::Width, px(200.0)),
        ];
        let area = ui.add(scene.column, WidgetKind::TextArea, &area);
        scene.give(scene.column, "Outer");
        let user = scene.user();
        let widget: gtk4::Widget = ui.widget(area);
        let scrolled = widget.first_child().and_downcast::<gtk4::ScrolledWindow>();
        let view = scrolled.unwrap().child().and_downcast::<gtk4::TextView>();
        let view = view.unwrap();
        let of_gtk = || {
            let mut children = std::iter::successors(view.first_child(), WidgetExt::next_sibling);
            children.any(|child| child.is::<gtk4::PopoverMenu>() && child.is_mapped())
        };
        scene.right_click(&user, area);
        wait_until("the menu of GTK", of_gtk);
        ui.settle();
        assert!(scene.open_at(scene.column).is_none());
        user.press(ESCAPE);
        wait_until("the menu of GTK to close", || !of_gtk());
        // Its border, and its scroll bar.
        let (width, height) = (widget.width() as f32, widget.height() as f32);
        for place in [
            (0.5, height / 2.0),
            (width / 2.0, 0.5),
            (width - 4.0, height / 2.0),
        ] {
            user.right_click_at(&scene.gtk(), &widget, place);
            ui.settle();
            assert!(scene.open_at(scene.column).is_none(), "{place:?}");
        }
        user.press(ESCAPE);
        wait_until("no menu of GTK", || !of_gtk());
        ui.set(area, PropertyId::Enabled, false);
        ui.settle();
        scene.right_click(&user, area);
        scene.wait_for_menu(scene.column);
        user.press(ESCAPE);
        scene.wait_for_no_menu(scene.column);
        ui.set(area, PropertyId::Enabled, true);
        scene.focus_on(scene.button);

        let (_, all) = scene.give(area, "");
        let role = Value::Enum(EnumValue::MenuRole(MenuRole::SelectAll));
        ui.set(all, PropertyId::Role, role);
        ui.settle();
        scene.right_click(&user, area);
        scene.wait_for_menu(area);
        assert!(!of_gtk());
        user.press(RETURN);
        scene.wait_for_no_menu(area);
        // It acts on the text, which has the focus since the click.
        let count = view.buffer().char_count();
        let selected = || {
            let bounds = view.buffer().selection_bounds();
            bounds.map(|(start, end)| (start.offset(), end.offset()))
        };
        wait_until("the selection", || selected() == Some((0, count)));
        assert!(view.has_focus());
        user.right_click_at(&scene.gtk(), &widget, (0.5, height / 2.0));
        scene.wait_for_menu(area);
        // The caret and the selection stay.
        assert_eq!(selected(), Some((0, count)));
    });
}

#[test]
fn a_table_selects_the_row_before_its_menu_opens() {
    gtk_test(|| {
        let scene = Scene::new();
        let ui = &scene.ui;
        ui.set(scene.window, PropertyId::Height, px(400.0));
        let set = [
            (PropertyId::Height, px(300.0)),
            (PropertyId::Multiple, true.into()),
        ];
        let table = ui.add(scene.column, WidgetKind::Table, &set);
        ui.add(table, WidgetKind::TableColumn, &[titled("Name")]);
        let names = Names::default();
        names.all.replace(["a", "b", "c"].map(String::from).into());
        ui.app.set_records(table, 3, names.clone()).unwrap();
        ui.listen(table, EventKind::Change);
        let (menu, item) = scene.give(table, "Delete");
        // The menu depends on the selection.
        let app = ui.app.clone();
        ui.set(item, PropertyId::Visible, false);
        let (events, look) = (ui.events.clone(), app.clone());
        app.set_handler(table, EventKind::Change, move |event| {
            events.borrow_mut().push(event.clone());
            look.set(item, PropertyId::Visible, true).unwrap();
        })
        .unwrap();
        let other = ui.add(menu, WidgetKind::MenuItem, &[titled("Other")]);
        let user = scene.user();
        let cell = |row: usize| {
            // The header is such a row too.
            let view: gtk4::Widget = ui.widget(table);
            find(&view, "ColumnViewRow", &mut Vec::new())[row + 1].clone()
        };
        let click = |row| user.right_click(&scene.gtk(), &cell(row));
        let keys = |keys: &[&str]| Value::Strings(Strings::from_iter(keys.iter().copied()));

        click(2);
        scene.wait_for_menu(table);
        let events = ui.take_events();
        assert_eq!(events, [(table, EventKind::Change, Some(keys(&["c"])))]);
        assert!(scene.has_focus(table));
        let popover = scene.open_at(table).unwrap();
        let entries = find(popover.upcast_ref(), "GtkModelButton", &mut Vec::new());
        assert_eq!(entries.len(), 2, "what the handler has changed is there");
        // It stays while the rows change.
        names.all.borrow_mut().push("d".into());
        ui.app.reset_records(table, 4).unwrap();
        ui.set(table, PropertyId::Selection, Strings::from_iter(["b"]));
        ui.settle();
        assert!(scene.open_at(table).is_some());
        user.press(ESCAPE);
        scene.wait_for_no_menu(table);

        // With the keys, both of which arrive before a turn runs.
        ui.set(item, PropertyId::Visible, false);
        ui.settle();
        user.press(DOWN);
        user.shift_press(F10);
        scene.wait_for_menu(table);
        let popover = scene.open_at(table).unwrap();
        let entries = find(popover.upcast_ref(), "GtkModelButton", &mut Vec::new());
        assert_eq!(entries.len(), 2, "what the handler has changed is there");
        assert_eq!(ui.take_events().len(), 1);
        user.press(ESCAPE);
        scene.wait_for_no_menu(table);

        // One that is selected keeps the others, and so does the room below the rows.
        names.all.borrow_mut().pop();
        ui.app.reset_records(table, 3).unwrap();
        ui.set(table, PropertyId::Selection, Strings::from_iter(["a", "b"]));
        ui.settle();
        click(1);
        scene.wait_for_menu(table);
        user.press(ESCAPE);
        scene.wait_for_no_menu(table);
        scene.right_click(&user, table);
        scene.wait_for_menu(table);
        assert_eq!(ui.take_events(), []);
        assert_eq!(ui.value(table, PropertyId::Selection), keys(&["a", "b"]));
        // It closes with the node, and nothing is left.
        ui.app.destroy(table).unwrap();
        ui.settle();
        assert!(ui.app.kind(other).is_err());
    });
}

/// The menu that is open at a widget.
fn menu_in(widget: &gtk4::Widget) -> Option<gtk4::PopoverMenu> {
    let mut children = std::iter::successors(widget.first_child(), WidgetExt::next_sibling);
    let menu = children.find_map(|child| child.downcast::<gtk4::PopoverMenu>().ok());
    menu.filter(|menu| menu.is_mapped())
}

fn find(widget: &gtk4::Widget, name: &str, found: &mut Vec<gtk4::Widget>) -> Vec<gtk4::Widget> {
    let children = std::iter::successors(widget.first_child(), WidgetExt::next_sibling);
    for child in children {
        if child.type_().name().contains(name) && child.is_mapped() {
            found.push(child);
        } else {
            find(&child, name, found);
        }
    }
    found.clone()
}

/// The last entry of an open menu lies in the part of it that is shown.
#[track_caller]
fn assert_all_entries_shown(popover: &gtk4::PopoverMenu) {
    let entries = find(popover.upcast_ref(), "ModelButton", &mut Vec::new());
    let scrolled = find(popover.upcast_ref(), "ScrolledWindow", &mut Vec::new());
    let view = &scrolled[0];
    let bounds = entries.last().unwrap().compute_bounds(view).unwrap();
    let (bottom, height) = (bounds.y() + bounds.height(), view.height());
    assert!(
        bottom <= height as f32,
        "the last entry ends at {bottom} of {height}"
    );
}

/// A label and a field have no layout manager, which would give the popover the size
/// that GTK asks for once it has added the line above a section.
#[test]
fn a_menu_is_as_high_as_its_entries() {
    gtk_test(|| {
        let scene = Scene::new();
        let label = scene.ui.add(
            scene.column,
            WidgetKind::Label,
            &[titled("Right-click here")],
        );
        for node in [label, scene.input, scene.button] {
            let (menu, open) = scene.give(node, "Open");
            scene.ui.add(menu, WidgetKind::Separator, &[]);
            let delete = scene
                .ui
                .add(menu, WidgetKind::MenuItem, &[titled("Delete")]);
            let user = scene.user();
            scene.right_click(&user, node);
            scene.wait_for_menu(node);
            let popover = scene.open_at(node).unwrap();
            assert_all_entries_shown(&popover);

            // Also with what comes while it is open.
            scene.ui.add(menu, WidgetKind::Separator, &[]);
            scene
                .ui
                .add(menu, WidgetKind::MenuItem, &[titled("Properties")]);
            scene.ui.settle();
            assert_all_entries_shown(&popover);
            scene.ui.set(delete, PropertyId::Visible, false);
            scene.ui.set(open, PropertyId::Visible, false);
            scene.ui.settle();
            assert_all_entries_shown(&popover);

            user.press(ESCAPE);
            scene.wait_for_no_menu(node);
        }
    });
}

/// The theme of GTK animates the scroll bar of a menu that has just opened, which is not
/// shown, but has a part in how small the menu may be. A menu with one entry is no larger
/// than that, and GTK closes one that has become too small.
#[test]
fn a_menu_with_one_entry_stays_open_as_it_changes() {
    gtk_test(|| {
        let scene = Scene::new();
        let label = scene.ui.add(
            scene.column,
            WidgetKind::Label,
            &[titled("Right-click here")],
        );
        let (_, item) = scene.give(label, "One");
        let user = scene.user();
        scene.right_click(&user, label);
        wait_until("the menu", || scene.open_at(label).is_some());
        let popover = scene.open_at(label).unwrap();
        let mut texts = ["Two", "One"].into_iter().cycle();
        change_while_animated(&scene.gtk(), || {
            scene.ui.set(item, PropertyId::Text, texts.next().unwrap());
        });
        assert!(popover.is_mapped(), "the menu has closed");
    });
}

#[test]
fn a_widget_in_a_native_host_keeps_the_clicks_that_it_uses() {
    gtk_test(|| {
        let scene = Scene::new();
        let set = [
            (PropertyId::Width, px(80.0)),
            (PropertyId::Height, px(40.0)),
        ];
        let host = scene.ui.add(scene.column, WidgetKind::NativeHost, &set);
        let area = gtk4::DrawingArea::new();
        nativane_gtk::attach(&scene.ui.app, host, &area).unwrap();
        let (_, item) = scene.give(host, "Host");
        let user = scene.user();
        scene.right_click(&user, host);
        scene.wait_for_menu(host);
        user.press(ESCAPE);
        scene.wait_for_no_menu(host);

        let click = gtk4::GestureClick::new();
        click.set_button(gdk::BUTTON_SECONDARY);
        let uses = std::rc::Rc::new(std::cell::Cell::new(0));
        let counts = uses.clone();
        click.connect_pressed(move |click, _, _, _| {
            counts.set(counts.get() + 1);
            click.set_state(gtk4::EventSequenceState::Claimed);
        });
        area.add_controller(click);
        scene.right_click(&user, host);
        wait_until("the click", || uses.get() == 1);
        scene.ui.settle();
        assert!(scene.open_at(host).is_none());
        scene.ui.app.destroy(item).unwrap();
    });
}

#[test]
fn an_open_one_follows_changes_and_goes_with_its_node_and_its_window() {
    gtk_test(|| {
        let scene = Scene::new();
        let (menu, item) = scene.give(scene.button, "One");
        let user = scene.user();
        let focus = scene.focus_on(scene.input);
        scene.right_click(&user, scene.button);
        scene.wait_for_menu(scene.button);
        let two = scene.ui.add(menu, WidgetKind::MenuItem, &[titled("Two")]);
        scene.ui.listen(two, EventKind::Click);
        scene.ui.app.destroy(item).unwrap();
        scene.ui.settle();
        let popover = scene.open_at(scene.button).unwrap();
        let entries = find(popover.upcast_ref(), "GtkModelButton", &mut Vec::new());
        assert_eq!(entries.len(), 1);
        // The one that had the focus is gone, and the next one has it.
        user.press(RETURN);
        scene.expect_clicks(&[two]);

        scene.right_click(&user, scene.button);
        scene.wait_for_menu(scene.button);
        scene.ui.app.destroy(scene.button).unwrap();
        scene.ui.settle();
        assert_eq!(scene.focus(), Some(focus));

        scene.give(scene.column, "Column");
        scene.ui.settle();
        scene.right_click(&user, scene.column);
        scene.wait_for_menu(scene.column);
        let popover = scene.open_at(scene.column).unwrap().downgrade();
        let owner = scene.ui.window(200.0, 100.0);
        scene.ui.app.destroy(scene.window).unwrap();
        scene.ui.settle();
        wait_until("the menu to be gone", || popover.upgrade().is_none());
        assert_eq!(scene.ui.app.roots(), [owner]);
    });
}

#[test]
fn the_focus_comes_back_however_the_node_leaves_its_window() {
    gtk_test(|| {
        type Leave = fn(&Scene);
        let ways: [(&str, Leave); 4] = [
            ("the node", |scene| {
                scene.ui.app.detach(scene.button).unwrap();
            }),
            ("what is around it", |scene| {
                let row = scene.ui.app.parent(scene.button).unwrap().unwrap();
                scene.ui.app.detach(row).unwrap();
            }),
            ("moved", |scene| {
                scene.ui.app.append(scene.column, scene.button).unwrap();
            }),
            ("hidden", |scene| {
                scene.ui.set(scene.button, PropertyId::Visible, false);
            }),
        ];
        for (way, leave) in ways {
            let scene = Scene::new();
            let row = scene.ui.add(scene.column, WidgetKind::Row, &[]);
            scene.ui.app.append(row, scene.button).unwrap();
            scene.give(scene.button, "One");
            let user = scene.user();
            let focus = scene.focus_on(scene.input);
            scene.right_click(&user, scene.button);
            scene.wait_for_menu(scene.button);
            leave(&scene);
            scene.ui.settle();
            assert!(scene.open_at(scene.button).is_none(), "{way}");
            assert_eq!(scene.focus(), Some(focus), "{way}");
        }
    });
}

#[test]
fn a_menu_goes_with_the_row_of_a_list_and_with_its_table() {
    gtk_test(|| {
        let scene = Scene::new();
        scene.ui.set(scene.window, PropertyId::Height, px(400.0));
        let kind = WidgetKind::Button;
        let (list, records) = list_in(&scene.ui, scene.column, 30, 40.0, kind, None);
        let user = scene.user();
        let focus = scene.focus_on(scene.input);
        let row = records.row(1);
        let (_, item) = scene.give(row.row, "Row");
        scene.give(list, "List");
        scene.ui.settle();
        // The Checkbox is in the row, so its menu opens and not that of the List.
        scene.right_click(&user, row.check);
        scene.wait_for_menu(row.row);
        user.press(RETURN);
        scene.wait_for_no_menu(row.row);
        scene.expect_clicks(&[item]);
        scene.right_click(&user, row.check);
        scene.wait_for_menu(row.row);
        // All its rows are others now.
        records.first.set(100);
        scene.ui.app.reset_records(list, 30).unwrap();
        scene.ui.settle();
        assert!(scene.ui.app.kind(row.row).is_err());
        assert_eq!(scene.focus(), Some(focus.clone()));

        scene.right_click(&user, records.row(101).check);
        scene.wait_for_menu(list);
        scene.ui.app.detach(list).unwrap();
        scene.ui.settle();
        assert_eq!(scene.focus(), Some(focus.clone()));

        let (table, _) = scene.table(3);
        scene.give(table, "Table");
        scene.ui.settle();
        scene.focus_on(scene.input);
        scene
            .ui
            .set(table, PropertyId::Selection, Strings::from_iter(["n1"]));
        scene.ui.settle();
        scene.right_click_row(&user, table, 1);
        scene.wait_for_menu(table);
        assert!(scene.has_focus(table));
        scene.ui.app.detach(table).unwrap();
        scene.ui.settle();
        // The click had given the focus to the row, which is gone.
        assert_eq!(scene.focus(), None);
    });
}

#[test]
fn a_dialog_that_closes_takes_its_open_menu_along() {
    gtk_test(|| {
        let scene = Scene::new();
        let owner = scene.user();
        let focus = scene.focus_on(scene.input);
        let dialog = scene.ui.app.create(WidgetKind::Dialog).unwrap();
        scene.ui.set(dialog, PropertyId::Title, "dialog");
        let set = [titled("Go")];
        let button = scene.ui.add(dialog, WidgetKind::Button, &set);
        let (menu, _) = scene.give(button, "One");
        scene.ui.app.open(dialog, scene.window).unwrap();
        scene.ui.settle();
        let gtk = scene.ui.gtk_window(dialog);
        let user = User::at(&gtk);
        user.right_click(&gtk, &scene.ui.widget::<gtk4::Widget>(button));
        scene.wait_for_menu(button);
        scene.ui.app.close(dialog).unwrap();
        scene.ui.settle();
        assert!(scene.ui.app.kind(menu).is_err());
        drop(owner);
        let user = User::at(&scene.gtk());
        scene.ui.settle();
        assert_eq!(scene.focus(), Some(focus));
        // And the next one opens.
        scene.give(scene.button, "Next");
        scene.ui.settle();
        scene.right_click(&user, scene.button);
        scene.wait_for_menu(scene.button);
    });
}

#[test]
fn the_edge_of_a_text_input_does_not_open_the_menu_around_it() {
    gtk_test(|| {
        let scene = Scene::new();
        scene.give(scene.column, "Outer");
        let user = scene.user();
        let entry: gtk4::Entry = scene.ui.widget(scene.input);
        let text = entry.delegate().and_downcast::<gtk4::Text>().unwrap();
        // The text has a border around it on all sides, which belongs to the entry.
        let (inner, bounds) = (
            text.compute_bounds(&entry).unwrap(),
            entry.compute_bounds(&entry).unwrap(),
        );
        assert!(bounds.x() < inner.x() - 4.0, "{bounds:?} {inner:?}");
        let middle = bounds.height() / 2.0;
        let places = [(2.0, middle), (bounds.width() - 2.0, middle)];
        for place in places {
            user.right_click_at(&scene.gtk(), &entry, place);
            scene.ui.settle();
            assert!(scene.open_at(scene.column).is_none(), "{place:?}");
        }
        // One that is disabled is passed over, as any other control.
        scene.ui.set(scene.input, PropertyId::Enabled, false);
        scene.ui.settle();
        scene.right_click(&user, scene.input);
        scene.wait_for_menu(scene.column);
        user.press(ESCAPE);
        scene.wait_for_no_menu(scene.column);

        // Its own opens at the edge too.
        scene.ui.set(scene.input, PropertyId::Enabled, true);
        scene.give(scene.input, "Own");
        scene.ui.settle();
        user.right_click_at(&scene.gtk(), &entry, places[0]);
        scene.wait_for_menu(scene.input);
    });
}

#[test]
fn a_row_waits_for_its_change_also_while_a_handler_runs_a_loop() {
    gtk_test(|| {
        let scene = Scene::new();
        let ui = &scene.ui;
        ui.set(scene.window, PropertyId::Height, px(400.0));
        let (table, _) = scene.table(3);
        let (_, item) = scene.give(table, "Delete");
        ui.set(item, PropertyId::Visible, false);
        scene.give(scene.column, "Outer");
        let app = ui.app.clone();
        ui.app
            .set_handler(table, EventKind::Change, move |_| {
                app.set(item, PropertyId::Visible, true).unwrap();
            })
            .unwrap();
        let user = std::rc::Rc::new(scene.user());
        let row = scene.row(table, 1);
        let poster = ui.app.poster();
        let (gtk, clicks) = (scene.gtk(), user.clone());
        let is_open = {
            let column: gtk4::Widget = ui.widget(scene.column);
            let table: gtk4::Widget = ui.widget(table);
            move || {
                [&column, &table]
                    .iter()
                    .any(|widget| menu_in(widget).is_some())
            }
        };
        let opened = std::rc::Rc::new(std::cell::Cell::new(None));
        let early = opened.clone();
        ui.app
            .set_handler(scene.button, EventKind::Click, move |_| {
                clicks.right_click(&gtk, &row);
                let context = gtk4::glib::MainContext::default();
                let is_selected = || {
                    let flags = row.state_flags();
                    flags.contains(gtk4::StateFlags::SELECTED)
                };
                while !is_selected() {
                    context.iteration(true);
                }
                // The turn that this asks for is refused, and has come by the second of these.
                poster.post(|_| {}).unwrap();
                let idle = std::rc::Rc::new(std::cell::Cell::new(0));
                let counts = idle.clone();
                gtk4::glib::idle_add_local(move || {
                    counts.set(counts.get() + 1);
                    gtk4::glib::ControlFlow::from(counts.get() < 3)
                });
                while idle.get() < 3 {
                    context.iteration(true);
                }
                early.set(Some(is_open()));
            })
            .unwrap();
        ui.app.perform(scene.button, &Action::Click).unwrap();
        wait_until("the handler", || opened.get().is_some());
        assert_eq!(opened.get(), Some(false));
        scene.wait_for_menu(table);
        assert!(scene.open_at(scene.column).is_none());
    });
}

#[test]
fn a_right_click_on_a_bar_of_a_table_is_for_the_bar() {
    gtk_test(|| {
        let scene = Scene::new();
        let ui = &scene.ui;
        ui.set(scene.window, PropertyId::Height, px(400.0));
        let (table, _) = scene.table(1000);
        scene.give(table, "Delete");
        let user = scene.user();
        let widget: gtk4::Widget = ui.widget(table);
        let bar = find(&widget, "GtkScrollbar", &mut Vec::new());
        let bar = bar.iter().find(|bar| bar.height() > bar.width()).unwrap();
        let bounds = bar.compute_bounds(&widget).unwrap();
        let place = (
            bounds.x() + bounds.width() - 2.0,
            bounds.y() + bounds.height() * 0.7,
        );
        user.right_click_at(&scene.gtk(), &widget, place);
        ui.settle();
        assert!(scene.open_at(table).is_none());
        assert_eq!(ui.take_events(), []);
    });
}

#[test]
fn a_right_click_on_a_header_selects_none() {
    gtk_test(|| {
        let scene = Scene::new();
        let ui = &scene.ui;
        let (table, _) = scene.table(3);
        scene.give(table, "Delete");
        let user = scene.user();
        let widget: gtk4::Widget = ui.widget(table);
        let header = find(&widget, "ColumnViewTitle", &mut Vec::new())[0].clone();
        user.right_click(&scene.gtk(), &header);
        scene.wait_for_menu(table);
        user.press(ESCAPE);
        scene.wait_for_no_menu(table);
        assert_eq!(ui.take_events(), []);
    });
}

#[test]
fn a_long_press_opens_it_too() {
    gtk_test(|| {
        let scene = Scene::new();
        scene.give(scene.button, "One");
        let user = scene.user();
        let widget: gtk4::Widget = scene.ui.widget(scene.button);
        let controllers = widget.observe_controllers();
        let all = (0..controllers.n_items()).filter_map(|place| controllers.item(place));
        let mut all = all.filter_map(|one| one.downcast::<gtk4::GestureLongPress>().ok());
        let press = all.next().expect("one that listens for it");
        // The X server of the tests has no finger.
        press.emit_by_name::<()>("pressed", &[&5.0, &5.0]);
        scene.wait_for_menu(scene.button);
        user.press(ESCAPE);
        scene.wait_for_no_menu(scene.button);
    });
}

#[test]
fn a_slider_keeps_its_value_and_the_focus_its_place() {
    gtk_test(|| {
        let scene = Scene::new();
        let set = [
            (PropertyId::Number, 50.0.into()),
            (PropertyId::Width, px(200.0)),
        ];
        let slider = scene.ui.add(scene.column, WidgetKind::Slider, &set);
        scene.ui.listen(slider, EventKind::Change);
        let user = scene.user();
        let focus = scene.focus_on(scene.input);
        let widget: gtk4::Widget = scene.ui.widget(slider);
        for owner in [scene.column, slider] {
            scene.give(owner, "One");
            scene.ui.settle();
            for x in [20.0, 100.0, 180.0] {
                let place = (x, widget.height() as f32 / 2.0);
                user.right_click_at(&scene.gtk(), &widget, place);
                scene.wait_for_menu(owner);
                user.press(ESCAPE);
                scene.wait_for_no_menu(owner);
                assert_eq!(scene.ui.take_events(), [], "at {x}");
                assert_eq!(scene.focus(), Some(focus.clone()), "at {x}");
            }
        }
    });
}

#[test]
fn the_menu_key_opens_at_the_row_and_only_after_the_widget_in_a_native_host() {
    gtk_test(|| {
        let scene = Scene::new();
        let ui = &scene.ui;
        ui.set(scene.window, PropertyId::Height, px(500.0));
        let (table, _) = scene.table(3);
        scene.give(table, "Delete");
        let set = [
            (PropertyId::Width, px(80.0)),
            (PropertyId::Height, px(40.0)),
        ];
        let host = ui.add(scene.column, WidgetKind::NativeHost, &set);
        let area = gtk4::DrawingArea::new();
        area.set_focusable(true);
        nativane_gtk::attach(&ui.app, host, &area).unwrap();
        scene.give(host, "Host");
        let user = scene.user();
        scene.focus_on(table);
        user.press(DOWN);
        ui.settle();
        user.press(DOWN);
        ui.settle();
        let row = scene.focus().unwrap();
        user.shift_press(F10);
        scene.wait_for_menu(table);
        let widget: gtk4::Widget = ui.widget(table);
        let (_, rect) = scene.open_at(table).unwrap().pointing_to();
        let bounds = row.compute_bounds(&widget).unwrap();
        assert_eq!(rect.y(), (bounds.y() + bounds.height()) as i32);
        user.press(ESCAPE);
        scene.wait_for_no_menu(table);
        assert_eq!(scene.focus(), Some(row));

        area.grab_focus();
        ui.settle();
        user.shift_press(F10);
        scene.wait_for_menu(host);
        user.press(ESCAPE);
        scene.wait_for_no_menu(host);
        assert!(area.has_focus());
        let uses = std::rc::Rc::new(std::cell::Cell::new(0));
        let counts = uses.clone();
        let keys = gtk4::EventControllerKey::new();
        keys.connect_key_pressed(move |_, _, _, _| {
            counts.set(counts.get() + 1);
            gtk4::glib::Propagation::Stop
        });
        area.add_controller(keys);
        user.shift_press(F10);
        // Shift and F10.
        wait_until("the keys", || uses.get() == 2);
        ui.settle();
        assert!(scene.open_at(host).is_none());
    });
}

#[test]
fn a_menu_that_waits_for_a_turn_gives_way_to_the_next_one() {
    gtk_test(|| {
        let scene = Scene::new();
        let ui = &scene.ui;
        ui.set(scene.window, PropertyId::Height, px(400.0));
        let (table, _) = scene.table(3);
        scene.give(table, "First");
        let second = ui.add(scene.column, WidgetKind::Button, &[titled("Other")]);
        scene.give(second, "Second");
        let user = std::rc::Rc::new(scene.user());
        let row = scene.row(table, 1);
        let (gtk, clicks) = (scene.gtk(), user.clone());
        let other: gtk4::Widget = ui.widget(second);
        let is_done = std::rc::Rc::new(std::cell::Cell::new(false));
        let done = is_done.clone();
        ui.app
            .set_handler(scene.button, EventKind::Click, move |_| {
                clicks.right_click(&gtk, &row);
                let context = gtk4::glib::MainContext::default();
                while !row.state_flags().contains(gtk4::StateFlags::SELECTED) {
                    context.iteration(true);
                }
                // Its menu opens at once, before the turn that the row waits for.
                clicks.right_click(&gtk, &other);
                while menu_in(&other).is_none() {
                    context.iteration(true);
                }
                done.set(true);
            })
            .unwrap();
        ui.app.perform(scene.button, &Action::Click).unwrap();
        wait_until("the handler", || is_done.get());
        ui.settle();
        assert!(scene.open_at(table).is_none(), "the one that waited");
        assert!(scene.open_at(second).is_some());
    });
}

#[test]
fn the_focus_that_the_handler_of_an_item_sets_stays() {
    gtk_test(|| {
        let scene = Scene::new();
        let ui = &scene.ui;
        let (_, item) = scene.give(scene.column, "Rename");
        let (app, input) = (ui.app.clone(), scene.input);
        ui.app
            .set_handler(item, EventKind::Click, move |_| app.focus(input).unwrap())
            .unwrap();
        let user = scene.user();
        scene.focus_on(scene.button);
        user.press(MENU);
        scene.wait_for_menu(scene.column);
        // A turn that is asked for by now runs the handler before the menu has closed.
        ui.app.poster().post(|_| {}).unwrap();
        assert!(scene.focus().unwrap().activate(), "the entry");
        scene.wait_for_no_menu(scene.column);
        assert!(scene.has_focus(scene.input));
    });
}

#[test]
fn a_grid_and_what_is_in_it_have_menus_of_their_own() {
    gtk_test(|| {
        let scene = Scene::new();
        let ui = &scene.ui;
        ui.set(scene.window, PropertyId::Height, px(400.0));
        let set = [(PropertyId::Columns, 2.0.into())];
        let grid = ui.add(scene.column, WidgetKind::Grid, &set);
        let [name, value] =
            ["Name", "Value"].map(|title| ui.add(grid, WidgetKind::Label, &[titled(title)]));
        let button = ui.add(grid, WidgetKind::Button, &[titled("Go")]);
        scene.give(scene.column, "Outer");
        scene.give(grid, "Grid");
        scene.give(name, "Cell");
        let user = scene.user();
        let expect = |node: NodeId| {
            scene.wait_for_menu(node);
            user.press(ESCAPE);
            scene.wait_for_no_menu(node);
        };
        scene.right_click(&user, name);
        expect(name);
        scene.right_click(&user, value);
        expect(grid);
        // The cell after the last one is empty.
        let widget: gtk4::Widget = ui.widget(grid);
        let bounds = |node| {
            let inner: gtk4::Widget = ui.widget(node);
            inner.compute_bounds(&widget).unwrap()
        };
        let (above, beside) = (bounds(value), bounds(button));
        let place = (
            above.x() + above.width() / 2.0,
            beside.y() + beside.height() / 2.0,
        );
        user.right_click_at(&scene.gtk(), &widget, place);
        expect(grid);
        scene.focus_on(button);
        user.press(MENU);
        expect(grid);
    });
}

/// The tabs, the page and the keys belong to the Tabs, whose menu opens there.
#[test]
fn the_menu_of_tabs_opens_on_a_tab_on_a_page_and_with_the_key() {
    gtk_test(|| {
        let scene = Scene::new();
        let ui = &scene.ui;
        let tabs = ui.add(scene.column, WidgetKind::Tabs, &[]);
        let pages = ["One", "Two"].map(|name| {
            let tab = ui.add(tabs, WidgetKind::Tab, &[titled(name)]);
            (tab, ui.add(tab, WidgetKind::Label, &[titled(name)]))
        });
        ui.listen(tabs, EventKind::Change);
        let (_, item) = scene.give(tabs, "Close");
        let user = scene.user();
        let page: gtk4::Widget = ui.widget(pages[1].0);
        let notebook = ui.widget::<gtk4::Widget>(tabs).first_child();
        let notebook = notebook.and_downcast::<gtk4::Notebook>().unwrap();
        let tab = notebook.tab_label(&page).unwrap();
        for place in [tab, ui.widget(pages[0].1)] {
            user.right_click(&scene.gtk(), &place);
            scene.wait_for_menu(tabs);
            user.press(RETURN);
            scene.expect_clicks(&[item]);
            scene.wait_for_no_menu(tabs);
        }
        scene.focus_on(tabs);
        user.press(MENU);
        scene.wait_for_menu(tabs);
        user.press(ESCAPE);
        scene.wait_for_no_menu(tabs);
        assert!(scene.has_focus(tabs));
        // No click has chosen the other page.
        assert_eq!(ui.app.shown_page(tabs), Ok(Some(pages[0].0)));
        assert_eq!(ui.take_events(), []);
    });
}

/// While a menu is open, the application shows another page: the focus was on the one that
/// goes, wherever the menu belongs to.
#[test]
fn the_tabs_have_the_focus_of_a_page_that_goes_while_a_menu_is_open() {
    gtk_test(|| {
        for place in ["the window", "the Tabs", "the page"] {
            let scene = Scene::new();
            let ui = &scene.ui;
            let tabs = ui.add(scene.column, WidgetKind::Tabs, &[]);
            let pages = ["One", "Two"].map(|name| {
                let tab = ui.add(tabs, WidgetKind::Tab, &[titled(name)]);
                let page = ui.add(tab, WidgetKind::Column, &[]);
                let label = ui.add(page, WidgetKind::Label, &[titled(name)]);
                (page, label, ui.add(page, WidgetKind::TextInput, &[]))
            });
            let (page, label, input) = pages[0];
            let owner = match place {
                "the window" => scene.column,
                "the Tabs" => tabs,
                _ => page,
            };
            let clicked = match place {
                "the window" => scene.button,
                _ => label,
            };
            scene.give(owner, "Close");
            let user = scene.user();
            for (before, after) in [(input, tabs), (scene.input, scene.input)] {
                ui.set(tabs, PropertyId::Value, "One");
                scene.focus_on(before);
                scene.right_click(&user, clicked);
                scene.wait_for_menu(owner);
                ui.set(tabs, PropertyId::Value, "Two");
                ui.settle();
                assert!(
                    scene.has_focus(after),
                    "{place}, {before:?}, the menu is open"
                );
                if scene.open_at(owner).is_some() {
                    user.press(ESCAPE);
                }
                scene.wait_for_no_menu(owner);
                assert!(scene.has_focus(after), "{place}, {before:?}");
            }
        }
    });
}
