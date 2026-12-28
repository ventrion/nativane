//! Context menus with real clicks and keys: what opens them, and what they leave. GTK
//! gives the focus to the first entry of a menu that opens.

use gtk4::gdk;
use gtk4::prelude::*;
use nativane_core::{
    EnumValue, EventKind, MenuRole, NodeId, PropertyId, Strings, Value, WidgetKind,
};

use crate::support::{Ui, gtk_test, px, text, wait_until};
use crate::table::Names;
use crate::x11::{ESCAPE, F10, RETURN, User};

const MENU: u32 = 0xff67;

struct Scene {
    ui: Ui,
    window: NodeId,
    column: NodeId,
    input: NodeId,
    button: NodeId,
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
        let widget: gtk4::Widget = self.ui.widget(node);
        let mut children = std::iter::successors(widget.first_child(), WidgetExt::next_sibling);
        let menu = children.find_map(|child| child.downcast::<gtk4::PopoverMenu>().ok());
        menu.filter(|menu| menu.is_mapped())
    }

    #[track_caller]
    fn wait_for_menu(&self, node: NodeId) {
        wait_until("the menu to open", || self.open_at(node).is_some());
        self.ui.settle();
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
        ui.app.set_records(table, 3, names).unwrap();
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
        let popover = scene.open_at(table).unwrap();
        let entries = find(popover.upcast_ref(), "GtkModelButton", &mut Vec::new());
        assert_eq!(entries.len(), 2, "what the handler has changed is there");
        user.press(ESCAPE);
        scene.wait_for_no_menu(table);

        // One that is selected keeps the others, and so does the room below the rows.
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
        scene.ui.app.destroy(scene.window).unwrap();
        scene.ui.settle();
    });
}
