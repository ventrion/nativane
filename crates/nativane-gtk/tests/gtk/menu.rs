//! The Menus of a Window: what GTK shows, and what real keys and clicks do, which the
//! conformance suite cannot see.

use std::process::Command;

use gtk4::prelude::*;
use gtk4::{gdk, gio};
use nativane_core::{
    Action, ActionError, EnumValue, EventKind, Length, MenuRole, NodeId, PropertyId, Value,
    WidgetKind,
};

use crate::appearance::{has, is_related};
use crate::support::{Ui, gtk_test, px, text, wait_until};
use crate::x11::{ALT, CONTROL, DELETE, DOWN, ESCAPE, F10, RETURN, RIGHT, SHIFT, User};

const UP: u32 = 0xff52;

fn role(role: MenuRole) -> (PropertyId, Value) {
    (PropertyId::Role, Value::Enum(EnumValue::MenuRole(role)))
}

fn keys(text: &str) -> (PropertyId, Value) {
    (PropertyId::Shortcut, text.into())
}

fn titled(title: &str) -> (PropertyId, Value) {
    (PropertyId::Text, text(title))
}

/// A window of 300 by 200 with a TextInput and the Menu "File".
struct Scene {
    ui: Ui,
    window: NodeId,
    column: NodeId,
    input: NodeId,
    file: NodeId,
}

impl Scene {
    fn new() -> Scene {
        let ui = Ui::new();
        let window = ui.window(300.0, 200.0);
        ui.set(window, PropertyId::Title, "menus");
        let column = ui.add(window, WidgetKind::Column, &[]);
        let input = ui.add(column, WidgetKind::TextInput, &[]);
        let file = ui.add(window, WidgetKind::Menu, &[titled("File")]);
        Scene {
            ui,
            window,
            column,
            input,
            file,
        }
    }

    fn item(&self, menu: NodeId, set: &[(PropertyId, Value)]) -> NodeId {
        let item = self.ui.add(menu, WidgetKind::MenuItem, set);
        self.ui.listen(item, EventKind::Click);
        item
    }

    fn user(&self) -> User {
        self.ui.settle();
        User::at(&self.ui.gtk_window(self.window))
    }

    fn bar(&self) -> Option<gtk4::PopoverMenuBar> {
        let place = self.ui.gtk_window(self.window).child().unwrap();
        place.first_child().and_downcast()
    }

    /// The entries of the bar.
    fn menus(&self) -> Vec<gtk4::Widget> {
        self.bar().iter().flat_map(children).collect()
    }

    /// The entries of the menu at a place in the bar.
    fn entries(&self, menu: usize) -> Vec<gtk4::Widget> {
        let mut found = Vec::new();
        buttons(popover(&self.menus()[menu]).upcast_ref(), &mut found);
        found
    }

    fn open(&self, user: &User, menu: usize) {
        let entry = &self.menus()[menu];
        user.click(&self.ui.gtk_window(self.window), entry);
        let popover = popover(entry);
        wait_until("the menu to open", || popover.is_mapped());
        self.ui.settle();
    }

    /// Moves the window away under the mouse. With the mouse on an entry of the bar,
    /// GTK opens the menu of this one again and again when a key opens another one,
    /// at least without a window manager.
    fn leave(&self, user: &User) {
        user.move_to(&self.ui.gtk_window(self.window), 100, 100);
        self.ui.settle();
    }

    fn is_open(&self, menu: usize) -> bool {
        popover(&self.menus()[menu]).is_mapped()
    }

    /// Which items were chosen, once this many were.
    #[track_caller]
    fn chosen(&self, count: usize) -> Vec<NodeId> {
        wait_until("a click", || self.ui.events.borrow().len() >= count);
        self.ui.settle();
        self.ui.take_events().iter().map(|event| event.0).collect()
    }

    fn entry(&self) -> gtk4::Text {
        let entry: gtk4::Entry = self.ui.widget(self.input);
        entry.delegate().and_downcast().unwrap()
    }

    fn focus(&self) -> Option<gtk4::Widget> {
        gtk4::prelude::GtkWindowExt::focus(&self.ui.gtk_window(self.window))
    }

    fn focus_input(&self) {
        self.ui.app.focus(self.input).unwrap();
        self.ui.settle();
        assert_eq!(self.focus(), Some(self.entry().upcast()));
    }
}

fn children(widget: &impl IsA<gtk4::Widget>) -> Vec<gtk4::Widget> {
    std::iter::successors(widget.first_child(), WidgetExt::next_sibling).collect()
}

fn popover(entry: &gtk4::Widget) -> gtk4::Popover {
    let mut children = children(entry).into_iter();
    children.find_map(|child| child.downcast().ok()).unwrap()
}

/// The entries in a menu, without those of the menus in it.
fn buttons(widget: &gtk4::Widget, found: &mut Vec<gtk4::Widget>) {
    for child in children(widget) {
        if child.type_().name() == "GtkModelButton" {
            found.push(child);
        } else if !child.is::<gtk4::Popover>() {
            buttons(&child, found);
        }
    }
}

/// The texts of an entry: its own, and its keys.
fn texts(entry: &gtk4::Widget) -> Vec<String> {
    let labels = children(entry).into_iter();
    let labels = labels.filter_map(|child| child.downcast::<gtk4::Label>().ok());
    labels.map(|label| label.text().into()).collect()
}

fn count_of(widget: &gtk4::Widget, css_name: &str) -> usize {
    let below = children(widget).into_iter();
    let own = usize::from(widget.css_name() == css_name && widget.get_visible());
    own + below.map(|child| count_of(&child, css_name)).sum::<usize>()
}

/// What GTK shows of the box of an entry: whether there is one, and whether it is checked.
fn mark(entry: &gtk4::Widget) -> Option<bool> {
    let is_checked = entry.property::<bool>("active");
    (count_of(entry, "check") > 0).then_some(is_checked)
}

#[test]
fn the_bar_takes_nothing_from_the_content() {
    gtk_test(|| {
        let scene = Scene::new();
        let ui = &scene.ui;
        ui.settle();
        let gtk = ui.gtk_window(scene.window);
        let height = scene.bar().unwrap().height();
        assert!(height > 10);
        assert_eq!(ui.content_size(scene.window), [300, 200]);
        assert_eq!((gtk.width(), gtk.height()), (300, 200 + height));
        ui.assert_shown(scene.window, scene.input, 0.0);
        let seen = ui.app.observe(scene.window).unwrap().unwrap();
        assert_eq!((seen.frame.width, seen.frame.height), (300.0, 200.0));
        let seen = ui.app.observe(scene.input).unwrap().unwrap();
        assert_eq!((seen.window_frame.x, seen.window_frame.y), (0.0, 0.0));

        // Without a bar, the window is lower, and the content is as before.
        for is_visible in [false, true] {
            ui.set(scene.file, PropertyId::Visible, is_visible);
            ui.settle();
            assert_eq!(scene.bar().is_some(), is_visible);
            assert_eq!(ui.content_size(scene.window), [300, 200]);
            assert_eq!(gtk.height() > 200, is_visible);
        }
        let resize = Action::Resize {
            width: Some(320.0),
            height: Some(180.0),
        };
        ui.app.perform(scene.window, &resize).unwrap();
        ui.settle();
        assert_eq!(ui.content_size(scene.window), [320, 180]);
        ui.set(scene.window, PropertyId::Width, px(280.0));
        ui.set(scene.window, PropertyId::Height, px(150.0));
        ui.set(scene.file, PropertyId::Visible, false);
        ui.settle();
        assert_eq!(ui.content_size(scene.window), [280, 150]);
        assert_eq!(gtk.height(), 150);
        ui.assert_placed(scene.window, &[scene.column, scene.input]);
    });
}

#[test]
fn a_window_is_as_wide_as_its_bar() {
    gtk_test(|| {
        let scene = Scene::new();
        let ui = &scene.ui;
        ui.set(scene.window, PropertyId::Width, px(60.0));
        let wide = "A menu whose text is wide";
        ui.add(scene.window, WidgetKind::Menu, &[titled(wide)]);
        ui.settle();
        let [width, height] = ui.content_size(scene.window);
        assert!(width > 100, "{width}");
        assert_eq!(width, scene.bar().unwrap().width());
        assert_eq!(height, 200);
        ui.assert_placed(scene.window, &[scene.column, scene.input]);
    });
}

#[test]
fn a_maximized_window_keeps_its_size() {
    gtk_test(|| {
        let scene = Scene::new();
        let ui = &scene.ui;
        ui.set(scene.file, PropertyId::Visible, false);
        ui.settle();
        let gtk = ui.gtk_window(scene.window);
        User::maximize(&gtk);
        ui.settle();
        let height = gtk.height();
        ui.set(scene.file, PropertyId::Visible, true);
        ui.settle();
        assert_eq!(gtk.height(), height);
        let bar = scene.bar().unwrap().height();
        assert_eq!(ui.content_size(scene.window)[1], height - bar);
    });
}

#[test]
fn entries_have_the_texts_of_the_application_or_the_platform() {
    gtk_test(|| {
        let scene = Scene::new();
        let ui = &scene.ui;
        let separator = || ui.add(scene.file, WidgetKind::Separator, &[]);
        separator();
        let save = [titled("Save_as\n&more"), keys("Ctrl+Shift+S")];
        scene.item(scene.file, &save);
        let hidden = scene.item(scene.file, &[titled("Hidden")]);
        ui.set(hidden, PropertyId::Visible, false);
        separator();
        separator();
        scene.item(scene.file, &[role(MenuRole::Settings)]);
        let quit = [role(MenuRole::Quit), titled("Leave")];
        scene.item(scene.file, &quit);
        separator();
        let wrap = scene.item(scene.file, &[titled("Wrap")]);
        let more = ui.add(scene.file, WidgetKind::Menu, &[titled("More")]);
        let inner = scene.item(more, &[role(MenuRole::Redo)]);
        let nothing = ui.add(scene.window, WidgetKind::Menu, &[titled("_Off")]);
        ui.set(nothing, PropertyId::Enabled, false);
        separator();
        let user = scene.user();
        scene.open(&user, 0);

        let entries = scene.entries(0);
        let shown: Vec<_> = entries.iter().map(texts).collect();
        assert_eq!(
            shown,
            [
                vec!["Save_as &more", "Shift+Ctrl+S"],
                vec!["Preferences", "Ctrl+,"],
                vec!["Leave", "Ctrl+Q"],
                vec!["Wrap"],
                vec!["More"],
            ]
        );
        let mut inside = Vec::new();
        buttons(popover(&entries[4]).upcast_ref(), &mut inside);
        assert_eq!(texts(&inside[0]), ["Redo", "Shift+Ctrl+Z"]);
        let lines = |scene: &Scene| count_of(popover(&scene.menus()[0]).upcast_ref(), "separator");
        assert_eq!(lines(&scene), 2);
        let menus = scene.menus();
        assert_eq!(texts(&menus[1]), ["_Off"]);
        assert!(menus[0].is_sensitive() && !menus[1].is_sensitive());

        // It changes while it is open, and stays open.
        assert_eq!(mark(&entries[3]), None);
        ui.set(wrap, PropertyId::Checked, true);
        ui.set(hidden, PropertyId::Visible, true);
        ui.set(more, PropertyId::Enabled, false);
        ui.settle();
        let entries = scene.entries(0);
        assert_eq!(texts(&entries[1]), ["Hidden"]);
        assert_eq!(mark(&entries[4]), Some(true));
        assert!(entries[4].is_sensitive() && !entries[5].is_sensitive());
        ui.set(wrap, PropertyId::Checked, false);
        ui.app.destroy(quit_of(&scene)).unwrap();
        ui.app.destroy(inner).unwrap();
        ui.app.insert(scene.file, wrap, 0).unwrap();
        ui.settle();
        let entries = scene.entries(0);
        assert_eq!(texts(&entries[0]), ["Wrap"]);
        assert_eq!(mark(&entries[0]), Some(false));
        assert_eq!(entries.len(), 5);
        assert!(scene.is_open(0));
        assert_eq!(ui.take_events(), []);
    });
}

fn quit_of(scene: &Scene) -> NodeId {
    let children = scene.ui.app.children(scene.file).unwrap().into_iter();
    let mut items = children.filter(|child| {
        scene.ui.app.kind(*child) == Ok(WidgetKind::MenuItem)
            && scene.ui.value(*child, PropertyId::Text) == text("Leave")
    });
    items.next().unwrap()
}

#[test]
fn a_click_chooses_an_item_and_the_focus_comes_back() {
    gtk_test(|| {
        let scene = Scene::new();
        let ui = &scene.ui;
        ui.set(scene.input, PropertyId::Value, "some text");
        let save = scene.item(scene.file, &[titled("Save")]);
        let wrap = [titled("Wrap"), (PropertyId::Checked, true.into())];
        let wrap = scene.item(scene.file, &wrap);
        let more = ui.add(scene.file, WidgetKind::Menu, &[titled("More")]);
        let inner = scene.item(more, &[titled("Inner")]);
        let user = scene.user();
        scene.focus_input();
        scene.entry().select_region(2, 5);
        let gtk = ui.gtk_window(scene.window);
        for (index, item) in [(0, save), (1, wrap)] {
            scene.open(&user, 0);
            user.click(&gtk, &scene.entries(0)[index]);
            assert_eq!(scene.chosen(1), [item]);
            // `checked` is for the application to change.
            assert_eq!(mark(&scene.entries(0)[1]), Some(true));
            if scene.is_open(0) {
                user.press(ESCAPE);
            }
            wait_until("the focus", || {
                scene.focus() == Some(scene.entry().upcast())
            });
            assert_eq!(scene.entry().selection_bounds(), Some((2, 5)));
        }
        // With the keys: down to "More", into it, and Enter. The mouse is elsewhere, as
        // the entry under it is the current one.
        let column: gtk4::Widget = ui.widget(scene.column);
        user.point(&gtk, &column);
        user.press(F10);
        wait_until("the menu", || scene.is_open(0));
        ui.settle();
        user.press(DOWN);
        user.press(DOWN);
        user.press(RETURN);
        let more = popover(&scene.entries(0)[2]);
        wait_until("the menu in the menu", || more.is_mapped());
        ui.settle();
        user.press(RETURN);
        assert_eq!(scene.chosen(1), [inner]);
        wait_until("the focus", || {
            scene.focus() == Some(scene.entry().upcast())
        });
        assert!(!scene.is_open(0));
        user.press(F10);
        wait_until("the menu", || scene.is_open(0));
        user.press(ESCAPE);
        wait_until("the focus", || {
            scene.focus() == Some(scene.entry().upcast())
        });
        assert_eq!(ui.take_events(), []);
    });
}

#[test]
fn a_shortcut_chooses_once_whatever_has_the_focus() {
    gtk_test(|| {
        let scene = Scene::new();
        let ui = &scene.ui;
        let save = scene.item(scene.file, &[titled("Save"), keys("Ctrl+S")]);
        let all = scene.item(scene.file, &[titled("Save all"), keys("Ctrl+Shift+S")]);
        let delete = scene.item(scene.file, &[titled("Delete"), keys("Delete")]);
        let up = scene.item(scene.file, &[titled("Up"), keys("Ctrl+Up")]);
        let fifth = scene.item(scene.file, &[titled("5"), keys("Ctrl+Shift+5")]);
        let far = scene.item(scene.file, &[titled("Far"), keys("Alt+Enter")]);
        let view = ui.add(scene.column, WidgetKind::ScrollView, &[]);
        ui.set(view, PropertyId::Height, px(50.0));
        let tall = [(PropertyId::Height, px(500.0))];
        let inside = ui.add(view, WidgetKind::Column, &tall);
        let button = ui.add(inside, WidgetKind::Button, &[titled("Button")]);
        ui.listen(button, EventKind::Click);
        let user = scene.user();
        gtk4::prelude::GtkWindowExt::set_focus(&ui.gtk_window(scene.window), gtk4::Widget::NONE);
        user.chord(&[CONTROL], u32::from('s'));
        assert_eq!(scene.chosen(1), [save]);
        user.chord(&[CONTROL, SHIFT], u32::from('s'));
        user.chord(&[CONTROL, SHIFT], u32::from('5'));
        user.chord(&[ALT], RETURN);
        assert_eq!(scene.chosen(3), [all, fifth, far]);

        // Before the ScrollView, which would scroll, and nothing repeats.
        ui.app.focus(button).unwrap();
        ui.settle();
        user.while_held(CONTROL, || {
            user.hold(UP);
            wait_until("a click", || !ui.events.borrow().is_empty());
            user.hold(UP);
            user.hold(UP);
            user.release(UP);
        });
        user.press(DELETE);
        assert_eq!(scene.chosen(2), [up, delete]);

        // The TextInput keeps what it needs.
        ui.set(scene.input, PropertyId::Value, "ab");
        scene.focus_input();
        scene.entry().set_position(0);
        user.press(DELETE);
        wait_until("the character to go", || scene.entry().text() == "b");
        user.chord(&[CONTROL], UP);
        user.chord(&[CONTROL], u32::from('s'));
        assert_eq!(scene.chosen(1), [save]);
        assert_eq!(scene.entry().text(), "b");

        ui.set(save, PropertyId::Enabled, false);
        ui.settle();
        user.chord(&[CONTROL], u32::from('s'));
        ui.set(scene.file, PropertyId::Visible, false);
        ui.settle();
        user.chord(&[CONTROL, SHIFT], u32::from('s'));
        ui.settle();
        ui.set(scene.file, PropertyId::Visible, true);
        ui.settle();
        user.chord(&[CONTROL, SHIFT], u32::from('s'));
        assert_eq!(scene.chosen(1), [all]);

        // Also while a menu is open, which closes.
        scene.open(&user, 0);
        user.chord(&[CONTROL, SHIFT], u32::from('s'));
        assert_eq!(scene.chosen(1), [all]);
        wait_until("the menu to close", || !scene.is_open(0));
        wait_until("the focus", || {
            scene.focus() == Some(scene.entry().upcast())
        });
    });
}

/// The keyboard of a country while this lives.
struct Keyboard;

impl Keyboard {
    fn of(layout: &str) -> Keyboard {
        let set = Command::new("setxkbmap").args(["-layout", layout]).status();
        assert!(set.unwrap().success());
        Keyboard
    }
}

impl Drop for Keyboard {
    fn drop(&mut self) {
        let _ = Command::new("setxkbmap").args(["-layout", "us"]).status();
    }
}

#[test]
fn a_shortcut_is_the_letter_of_the_keyboard() {
    gtk_test(|| {
        let scene = Scene::new();
        let ui = &scene.ui;
        let item = |shortcut| scene.item(scene.file, &[titled(shortcut), keys(shortcut)]);
        let [close, first, plus, minus, last] =
            ["Ctrl+W", "Ctrl+1", "Ctrl+Plus", "Ctrl+Minus", "Ctrl+Alt+Y"].map(item);
        let user = scene.user();
        let press = |held: &[u32], key: char, item: Option<NodeId>| {
            user.chord(held, u32::from(key));
            // It comes after whatever the key before has done.
            user.chord(&[CONTROL], u32::from('w'));
            let expected: Vec<_> = item.into_iter().chain([close]).collect();
            assert_eq!(scene.chosen(expected.len()), expected, "{held:?} {key}");
        };
        press(&[CONTROL], '1', Some(first));
        press(&[CONTROL], '=', Some(plus));
        press(&[CONTROL, SHIFT], '=', Some(plus));
        press(&[CONTROL], '-', Some(minus));
        press(&[CONTROL, SHIFT], '1', None);
        // Of the number pad.
        user.chord(&[CONTROL], 0xffab);
        user.chord(&[CONTROL], 0xffad);
        assert_eq!(scene.chosen(2), [plus, minus]);
        drop(user);

        for layout in ["de", "fr"] {
            let _keyboard = Keyboard::of(layout);
            let display = gdk::Display::default().unwrap();
            let places = |key: gdk::Key| {
                let places = display.map_keyval(key).unwrap_or_default();
                places.iter().map(|p| p.keycode()).collect::<Vec<_>>()
            };
            // The key that is `y` in America, and `z` in Germany.
            let is_there = || match layout {
                "de" => places(gdk::Key::z).contains(&29),
                _ => places(gdk::Key::a).contains(&24),
            };
            wait_until("the keyboard", is_there);
            // It asks the server which key has which letter.
            let user = User::at(&ui.gtk_window(scene.window));
            let press = |held: &[u32], key: char, item: Option<NodeId>| {
                user.chord(held, u32::from(key));
                user.chord(&[CONTROL], u32::from('w'));
                let expected: Vec<_> = item.into_iter().chain([close]).collect();
                let what = format!("{layout}: {held:?} {key}");
                assert_eq!(scene.chosen(expected.len()), expected, "{what}");
            };
            press(&[CONTROL, ALT], 'y', Some(last));
            press(&[CONTROL], '-', Some(minus));
            if layout == "de" {
                press(&[CONTROL], '1', Some(first));
                press(&[CONTROL], '+', Some(plus));
                // Types `=`, and has nothing to do with `+` here.
                press(&[CONTROL, SHIFT], '0', None);
            } else {
                // A digit needs Shift.
                press(&[CONTROL, SHIFT], '&', Some(first));
                press(&[CONTROL], '&', None);
                press(&[CONTROL], '=', Some(plus));
                press(&[CONTROL, SHIFT], '=', Some(plus));
            }
        }
    });
}

#[test]
fn the_editing_roles_act_on_the_text_with_the_focus() {
    gtk_test(|| {
        let scene = Scene::new();
        let ui = &scene.ui;
        ui.listen(scene.input, EventKind::Change);
        ui.set(scene.input, PropertyId::Value, "some text");
        let edit = ui.add(scene.window, WidgetKind::Menu, &[titled("Edit")]);
        let roles = [
            MenuRole::Cut,
            MenuRole::Copy,
            MenuRole::Paste,
            MenuRole::SelectAll,
            MenuRole::Undo,
        ];
        let items = roles.map(|it| scene.item(edit, &[role(it)]));
        let [cut, copy, paste, all, undo] = items;
        let is_enabled = |scene: &Scene| {
            let entries = scene.entries(1);
            entries.iter().map(|e| e.is_sensitive()).collect::<Vec<_>>()
        };
        let click = |item| ui.app.perform(item, &Action::Click);
        let user = scene.user();
        gdk::Display::default()
            .unwrap()
            .clipboard()
            .set_content(gdk::ContentProvider::NONE)
            .unwrap();
        gtk4::prelude::GtkWindowExt::set_focus(&ui.gtk_window(scene.window), gtk4::Widget::NONE);
        for item in items {
            assert_eq!(click(item), Err(ActionError::Disabled));
        }
        scene.open(&user, 1);
        assert_eq!(is_enabled(&scene), [false; 5]);
        user.press(ESCAPE);
        wait_until("the menu to close", || !scene.is_open(1));

        scene.focus_input();
        scene.entry().select_region(0, 0);
        assert_eq!(click(copy), Err(ActionError::Disabled));
        assert_eq!(click(undo), Err(ActionError::Disabled));
        scene.open(&user, 1);
        assert_eq!(is_enabled(&scene), [false, false, false, true, true]);
        let gtk = ui.gtk_window(scene.window);
        user.click(&gtk, &scene.entries(1)[3]);
        wait_until("the selection", || {
            scene.entry().selection_bounds() == Some((0, 9))
        });
        wait_until("the focus", || {
            scene.focus() == Some(scene.entry().upcast())
        });
        scene.open(&user, 1);
        assert_eq!(is_enabled(&scene), [true, true, false, true, true]);
        user.click(&gtk, &scene.entries(1)[0]);
        wait_until("the text to go", || scene.entry().text().is_empty());
        ui.settle();
        click(paste).unwrap();
        wait_until("the text to come", || scene.entry().text() == "some text");
        ui.settle();
        click(undo).unwrap();
        ui.settle();
        assert_eq!(scene.entry().text(), "");
        let changes = ["", "some text", ""].map(|value| Some(text(value)));
        let events = ui.take_events();
        assert!(events.iter().all(|(node, ..)| *node == scene.input));
        assert_eq!(events.into_iter().map(|e| e.2).collect::<Vec<_>>(), changes);
        assert_eq!(click(all), Err(ActionError::Disabled));

        // The keys work without an item, and with one that is disabled.
        ui.set(scene.input, PropertyId::Value, "more");
        ui.set(edit, PropertyId::Enabled, false);
        ui.settle();
        user.chord(&[CONTROL], u32::from('a'));
        user.chord(&[CONTROL], u32::from('x'));
        wait_until("the text to go", || scene.entry().text().is_empty());
        assert_eq!(click(cut), Err(ActionError::Disabled));
    });
}

#[test]
fn a_bar_behind_a_dialog_does_nothing() {
    gtk_test(|| {
        let scene = Scene::new();
        let ui = &scene.ui;
        let save = scene.item(scene.file, &[titled("Save"), keys("Ctrl+S")]);
        let user = scene.user();
        scene.open(&user, 0);
        let dialog = ui.app.create(WidgetKind::Dialog).unwrap();
        ui.set(dialog, PropertyId::Title, "dialog");
        ui.set(dialog, PropertyId::Width, px(100.0));
        ui.set(dialog, PropertyId::Height, px(50.0));
        let input = ui.add(dialog, WidgetKind::TextInput, &[]);
        ui.app.open(dialog, scene.window).unwrap();
        ui.settle();
        wait_until("the menu to close", || !scene.is_open(0));
        // The user goes to the window behind it.
        let gtk = ui.gtk_window(scene.window);
        let front = ui.gtk_window(dialog);
        user.move_to(&front, 600, 400);
        let _ = User::at(&gtk);
        user.click(&gtk, &scene.menus()[0]);
        user.press(F10);
        user.chord(&[CONTROL], u32::from('s'));
        // All of it has arrived when this has.
        let user = User::at(&front);
        user.type_text("x");
        let entry: gtk4::Entry = ui.widget(input);
        wait_until("the letter", || entry.text().ends_with('x'));
        ui.settle();
        assert!(!scene.is_open(0));
        assert_eq!(ui.take_events(), []);
        ui.app.destroy(dialog).unwrap();
        ui.settle();
        let user = User::at(&gtk);
        user.chord(&[CONTROL], u32::from('s'));
        assert_eq!(scene.chosen(1), [save]);
    });
}

#[test]
fn a_widget_of_the_application_gets_its_keys_first() {
    gtk_test(|| {
        let scene = Scene::new();
        let ui = &scene.ui;
        let item = |shortcut| scene.item(scene.file, &[titled(shortcut), keys(shortcut)]);
        let [save, bold, _enter] = ["Ctrl+S", "Ctrl+B", "Ctrl+Enter"].map(item);
        let copy = scene.item(scene.file, &[role(MenuRole::Copy)]);
        let host = ui.add(scene.column, WidgetKind::NativeHost, &[]);
        let view = gtk4::TextView::new();
        nativane_gtk::attach(&ui.app, host, &view).unwrap();
        let own = gtk4::ShortcutController::new();
        let is_bold = std::rc::Rc::new(std::cell::Cell::new(false));
        let bold_now = std::rc::Rc::clone(&is_bold);
        own.add_shortcut(gtk4::Shortcut::new(
            gtk4::ShortcutTrigger::parse_string("<Control>b"),
            Some(gtk4::CallbackAction::new(move |_, _| {
                bold_now.set(true);
                gtk4::glib::Propagation::Stop
            })),
        ));
        view.add_controller(own);
        let user = scene.user();
        ui.app.focus(host).unwrap();
        ui.settle();
        user.type_text("ab");
        user.chord(&[CONTROL], u32::from('b'));
        user.chord(&[CONTROL], RETURN);
        user.chord(&[CONTROL], u32::from('s'));
        assert_eq!(scene.chosen(1), [save]);
        assert!(is_bold.get());
        let click = |item| ui.app.perform(item, &Action::Click);
        assert_eq!(click(copy), Err(ActionError::Disabled));
        let buffer = view.buffer();
        buffer.select_range(&buffer.start_iter(), &buffer.end_iter());
        click(copy).unwrap();
        let clipboard = gdk::Display::default().unwrap().clipboard();
        let copied = std::rc::Rc::new(std::cell::RefCell::new(None));
        let read = std::rc::Rc::clone(&copied);
        clipboard.read_text_async(gio::Cancellable::NONE, move |found| {
            *read.borrow_mut() = found.ok().flatten();
        });
        wait_until("the clipboard", || copied.borrow().is_some());
        assert!(copied.borrow().as_deref().unwrap().starts_with("ab"));
        let _ = bold;
    });
}

#[test]
fn entries_are_named_for_assistive_technology() {
    gtk_test(|| {
        let scene = Scene::new();
        let ui = &scene.ui;
        let label = (PropertyId::AccessibleLabel, text("Write to the disk"));
        let description = (PropertyId::AccessibleDescription, text("All of it"));
        scene.item(scene.file, &[titled("Save_x"), label, description]);
        let named = scene.item(scene.file, &[titled("Plain"), keys("Ctrl+P")]);
        ui.set(scene.file, PropertyId::AccessibleLabel, "Files");
        let user = scene.user();
        scene.open(&user, 0);
        let entries = scene.entries(0);
        use gtk4::{AccessibleProperty as P, AccessibleRelation as R};
        assert!(has(&scene.menus()[0], P::Label, c"Files"));
        assert!(has(&entries[0], P::Label, c"Write to the disk"));
        assert!(has(&entries[0], P::Description, c"All of it"));
        assert!(!is_related(&entries[0], R::LabelledBy));
        assert!(is_related(&entries[1], R::LabelledBy));
        ui.set(named, PropertyId::AccessibleLabel, "Later");
        ui.settle();
        assert!(has(&scene.entries(0)[1], P::Label, c"Later"));
    });
}

#[test]
fn a_menu_may_have_nothing_in_it() {
    gtk_test(|| {
        let scene = Scene::new();
        let ui = &scene.ui;
        let more = ui.add(scene.window, WidgetKind::Menu, &[titled("More")]);
        let inner = scene.item(more, &[titled("Inner")]);
        let user = scene.user();
        scene.focus_input();
        scene.open(&user, 1);
        scene.leave(&user);
        user.press(RIGHT);
        wait_until("the menu with nothing", || scene.is_open(0));
        ui.settle();
        user.press(RIGHT);
        wait_until("the other menu", || scene.is_open(1));
        user.press(ESCAPE);
        wait_until("the focus", || {
            scene.focus() == Some(scene.entry().upcast())
        });
        // What is in it goes while it is open.
        scene.open(&user, 1);
        ui.set(inner, PropertyId::Visible, false);
        ui.settle();
        ui.set(inner, PropertyId::Visible, true);
        ui.settle();
        user.press(ESCAPE);
        wait_until("the focus", || {
            scene.focus() == Some(scene.entry().upcast())
        });
    });
}

#[test]
fn quit_asks_the_windows_and_changing_menus_ends_nothing() {
    gtk_test(|| {
        let scene = Scene::new();
        let ui = &scene.ui;
        let quit = scene.item(scene.file, &[role(MenuRole::Quit)]);
        ui.listen(scene.window, EventKind::CloseRequested);
        let user = scene.user();
        user.chord(&[CONTROL], u32::from('q'));
        assert_eq!(scene.chosen(1), [scene.window]);
        // The entry of the bar goes while its menu is open and the mouse is on it.
        scene.focus_input();
        scene.open(&user, 0);
        ui.set(scene.file, PropertyId::Text, "Other");
        ui.settle();
        assert_eq!(texts(&scene.menus()[0]), ["Other"]);
        assert_eq!(scene.focus(), Some(scene.entry().upcast()));
        user.nudge();
        scene.open(&user, 0);
        user.press(ESCAPE);
        wait_until("the menu to close", || !scene.is_open(0));
        let help = ui.add(scene.window, WidgetKind::Menu, &[titled("Help")]);
        ui.app.insert(scene.window, help, 0).unwrap();
        ui.app.append(help, quit).unwrap();
        ui.settle();
        assert_eq!(texts(&scene.menus()[0]), ["Help"]);
        scene.leave(&user);
        user.press(F10);
        wait_until("the menu", || scene.is_open(0));
        user.press(RIGHT);
        wait_until("the other menu", || scene.is_open(1) && !scene.is_open(0));
        ui.app.destroy(help).unwrap();
        ui.app.destroy(scene.file).unwrap();
        ui.settle();
        assert!(scene.bar().is_none());
        user.chord(&[CONTROL], u32::from('q'));
        ui.settle();
        assert_eq!(ui.take_events(), []);
        assert_eq!(
            ui.value(scene.window, PropertyId::Width),
            Length::px(300.0).unwrap().into()
        );
    });
}
