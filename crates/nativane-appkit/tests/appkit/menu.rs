//! The Menus of a Window in the one bar of the application, and their keys.
//!
//! The windows are behind those of others, so AppKit itself brings them no key: a test asks
//! those whom it asks, in its order.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::OnceLock;

use nativane_appkit::attach;
use nativane_appkit::objc2_app_kit::{
    NSAccessibility, NSApplication, NSControlStateValueOn, NSEvent, NSEventModifierFlags, NSMenu,
    NSMenuItem, NSTextInputClient, NSTextView, NSView, NSWindow, NSWindowDidBecomeMainNotification,
};
use nativane_core::{
    Action, ActionError, EnumValue, EventKind, MenuRole, NodeId, PropertyId, Value, WidgetKind,
};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Imp, Sel};
use objc2::{ClassType, DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_foundation::{
    NSNotificationCenter, NSPoint, NSProcessInfo, NSRange, NSRect, NSSize, NSString,
};

use crate::support::{
    Key, RETURN, SPACE, Test, Ui, handled, is_tracking, key_events, main_thread, platform,
    press_in_menu, questions_to_the_clipboard,
};
use crate::table::{changed, files};
use crate::text_input::{change, compose, editor};

crate::tests![
    the_bar_shows_the_menus_of_the_window_in_front,
    the_bar_takes_nothing_from_the_window,
    the_bar_of_the_program_comes_back,
    entries_have_the_texts_of_the_application_or_the_platform,
    items_for_the_application_are_in_its_menu,
    lines_without_a_use_go_with_the_item_that_is_moved,
    a_menu_changes_while_it_is_open,
    a_shortcut_chooses_once_whatever_has_the_focus,
    a_shortcut_is_what_the_key_types,
    a_key_of_macos_is_the_application_s_if_it_wants_it,
    a_composition_keeps_its_keys,
    the_editing_roles_act_on_the_text_with_the_focus,
    the_editing_keys_work_whatever_the_bar_has,
    an_editing_role_has_the_keys_that_the_application_gives_it,
    a_key_asks_nothing_of_the_clipboard,
    select_all_is_for_a_table_with_several_rows,
    a_bar_behind_a_dialog_does_nothing,
    a_view_of_the_application_gets_its_keys_first,
    entries_are_named_for_a_screen_reader,
    quit_asks_the_windows_and_all_can_go_at_any_time,
    the_keys_of_a_menu_reach_an_application_in_front,
];

pub const CHILDREN: &[Test] = &[("use_menus_in_front", use_menus_in_front)];

const NONE: NSEventModifierFlags = NSEventModifierFlags::empty();
const COMMAND: NSEventModifierFlags = NSEventModifierFlags::Command;
const SHIFT: NSEventModifierFlags = NSEventModifierFlags::Shift;
const OPTION: NSEventModifierFlags = NSEventModifierFlags::Option;

const S: Key = Key("s", 1);
const DELETE: Key = Key("\u{7f}", 51);
const FORWARD: Key = Key("\u{f728}", 117);
const F5: Key = Key("\u{f708}", 96);
const UP: Key = Key("\u{f700}", 126);
const DOWN: Key = Key("\u{f701}", 125);

pub fn role(role: MenuRole) -> (PropertyId, Value) {
    (PropertyId::Role, Value::Enum(EnumValue::MenuRole(role)))
}

pub fn keys(text: &str) -> (PropertyId, Value) {
    (PropertyId::Shortcut, text.into())
}

pub fn titled(title: &str) -> (PropertyId, Value) {
    (PropertyId::Text, title.into())
}

/// A window of 300 by 200 with a TextInput and the Menu "File".
pub struct Scene {
    pub ui: Ui,
    pub window: NodeId,
    pub column: NodeId,
    pub input: NodeId,
    pub file: NodeId,
}

impl Scene {
    pub fn new() -> Scene {
        let ui = Ui::new();
        let input = ui.node(WidgetKind::TextInput, &[]);
        ui.listen(input, EventKind::Change);
        let (window, column) = ui.window(&[input]);
        ui.length(window, PropertyId::Width, 300.0);
        ui.length(window, PropertyId::Height, 200.0);
        let file = ui.node(WidgetKind::Menu, &[titled("File")]);
        ui.app.append(window, file).unwrap();
        Scene {
            ui,
            window,
            column,
            input,
            file,
        }
    }

    pub fn add(&self, to: NodeId, kind: WidgetKind, set: &[(PropertyId, Value)]) -> NodeId {
        let node = self.ui.node(kind, set);
        self.ui.app.append(to, node).unwrap();
        node
    }

    pub fn item(&self, menu: NodeId, set: &[(PropertyId, Value)]) -> NodeId {
        let item = self.add(menu, WidgetKind::MenuItem, set);
        self.ui.listen(item, EventKind::Click);
        item
    }

    pub fn focus(&self, node: NodeId) {
        handled(self.ui.app.focus(node));
        self.ui.settle();
        assert!(self.ui.is_focused(node));
    }

    /// Which items were chosen, once this many were.
    #[track_caller]
    pub fn chosen(&self, count: usize) -> Vec<NodeId> {
        self.ui.events(count).iter().map(|event| event.0).collect()
    }

    /// Has a key go down in a window as in one in front.
    pub fn press(&self, window: NodeId, held: NSEventModifierFlags, key: Key) {
        self.press_so(window, held, key, false);
    }

    fn press_so(&self, window: NodeId, held: NSEventModifierFlags, key: Key, repeats: bool) {
        let native = self.ui.native(window);
        let [down, _] = key_events(native.windowNumber(), held, key, repeats);
        send(&native, &down);
    }

    /// Presses a key and expects that nothing is chosen.
    #[track_caller]
    pub fn press_in_vain(&self, window: NodeId, held: NSEventModifierFlags, key: Key) {
        self.press(window, held, key);
        self.ui.pass();
        self.ui.settle();
        let events = self.ui.take_events();
        let clicks = events.iter().filter(|event| event.1 == EventKind::Click);
        assert_eq!(clicks.count(), 0);
    }

    fn value(&self) -> String {
        match self.ui.value(self.input, PropertyId::Value) {
            Value::String(text) => text,
            other => panic!("{other:?}"),
        }
    }
}

/// Asks those whom AppKit asks for a key: the window in front, the bar, and what has the
/// focus.
fn send(window: &NSWindow, event: &NSEvent) {
    // It does not ask for one that types something.
    let held = COMMAND | NSEventModifierFlags::Control | OPTION;
    let first = event.charactersIgnoringModifiers().unwrap().to_string();
    let is_asked = event.modifierFlags().intersects(held) || first.starts_with(|c| c >= '\u{f700}');
    if is_asked && (window.performKeyEquivalent(event) || bar().performKeyEquivalent(event)) {
        return;
    }
    window.sendEvent(event);
}

fn bar() -> Retained<NSMenu> {
    platform().mainMenu().expect("a bar")
}

pub fn entries(menu: &NSMenu) -> Vec<Retained<NSMenuItem>> {
    let shown = menu.itemArray().to_vec().into_iter();
    shown.filter(|item| !item.isHidden()).collect()
}

/// The texts of a menu, with `-` for a line.
pub fn texts(menu: &NSMenu) -> Vec<String> {
    let text = |item: &Retained<NSMenuItem>| match item.isSeparatorItem() {
        true => "-".into(),
        false => item.title().to_string(),
    };
    entries(menu).iter().map(text).collect()
}

/// The texts of the bar, without that of the application.
fn shown() -> Vec<String> {
    texts(&bar()).split_off(1)
}

/// The menu with this text in the bar.
#[track_caller]
pub fn menu(text: &str) -> Retained<NSMenu> {
    let bar = bar();
    let place = entries(&bar)
        .into_iter()
        .find(|item| item.title().to_string() == text);
    place.expect("the menu").submenu().unwrap()
}

/// That of the application.
pub fn own_menu() -> Retained<NSMenu> {
    entries(&bar())[0].submenu().unwrap()
}

#[track_caller]
fn entry(menu: &NSMenu, text: &str) -> Retained<NSMenuItem> {
    let mut entries = entries(menu).into_iter();
    let found = entries.find(|item| item.title().to_string() == text);
    found.unwrap_or_else(|| panic!("no {text}"))
}

/// The entries that the user could choose, once the menu is open.
pub fn enabled(menu: &NSMenu) -> Vec<String> {
    match menu.delegate() {
        // SAFETY: the delegate of the backend has the method.
        Some(delegate) => unsafe { msg_send![&*delegate, menuNeedsUpdate: menu] },
        None => menu.update(),
    }
    let enabled = entries(menu).into_iter().filter(|item| item.isEnabled());
    let enabled = enabled.filter(|item| !item.isSeparatorItem());
    enabled.map(|item| item.title().to_string()).collect()
}

/// Chooses an entry as the mouse does.
fn choose(menu: &NSMenu, text: &str) {
    let index = menu.indexOfItem(&entry(menu, text));
    menu.performActionForItemAtIndex(index);
}

/// What AppKit says when the user turns to a window.
pub fn turn_to(window: &NSWindow) {
    let center = NSNotificationCenter::defaultCenter();
    // SAFETY: the name is a constant of AppKit, with the object that it has with it.
    unsafe { center.postNotificationName_object(NSWindowDidBecomeMainNotification, Some(window)) };
}

fn the_bar_shows_the_menus_of_the_window_in_front() {
    let scene = Scene::new();
    let ui = &scene.ui;
    scene.item(scene.file, &[titled("Save")]);
    let view = scene.add(scene.window, WidgetKind::Menu, &[titled("View")]);
    ui.settle();
    // What macOS has stays, at its usual place.
    assert_eq!(shown(), ["File", "Edit", "View", "Window"]);
    let (plain, _) = ui.window(&[]);
    ui.length(plain, PropertyId::Height, 100.0);
    ui.settle();
    assert_eq!(shown(), ["Edit", "Window"]);
    turn_to(&ui.native(scene.window));
    assert_eq!(shown(), ["File", "Edit", "View", "Window"]);
    turn_to(&ui.native(plain));
    assert_eq!(shown(), ["Edit", "Window"]);
    // The next one is in front once it is hidden.
    ui.set(plain, PropertyId::Visible, false);
    ui.settle();
    assert_eq!(shown(), ["File", "Edit", "View", "Window"]);

    // They follow the tree.
    ui.set(scene.file, PropertyId::Visible, false);
    ui.set(view, PropertyId::Text, "Look_&\nat");
    ui.settle();
    assert_eq!(shown(), ["Look_& at", "Edit", "Window"]);
    ui.set(scene.file, PropertyId::Visible, true);
    ui.app.insert(scene.window, view, 0).unwrap();
    ui.settle();
    assert_eq!(shown(), ["Look_& at", "Edit", "File", "Window"]);
    // The title is what the bar draws.
    assert_eq!(menu("Look_& at").title().to_string(), "Look_& at");
    ui.app.destroy(view).unwrap();
    ui.settle();
    assert_eq!(shown(), ["File", "Edit", "Window"]);
    // One of the program itself, or none, has no Menus.
    // SAFETY: nobody closes it, which would release it.
    turn_to(&*unsafe { NSWindow::new(main_thread()) });
    assert_eq!(shown(), ["Edit", "Window"]);
    turn_to(&ui.native(scene.window));
    assert_eq!(shown(), ["File", "Edit", "Window"]);
    ui.app.destroy(scene.window).unwrap();
    ui.settle();
    assert_eq!(shown(), ["Edit", "Window"]);
}

fn the_bar_takes_nothing_from_the_window() {
    let scene = Scene::new();
    let ui = &scene.ui;
    ui.settle();
    let frame = ui.native(scene.window).frame();
    let is_as_before = || {
        assert_eq!(ui.content(scene.window), (300.0, 200.0));
        assert_eq!(ui.observe(scene.column).window_frame.height, 200.0);
        assert_eq!(ui.native(scene.window).frame(), frame);
    };
    is_as_before();
    // A Separator in a Menu is no control in the window.
    let line = scene.add(scene.file, WidgetKind::Separator, &[]);
    ui.settle();
    is_as_before();
    assert!(ui.appkit.view(line).is_none());
    for node in [scene.file, line] {
        assert_eq!(ui.app.observe(node).unwrap(), None);
    }
    // In the window it is one, and not when it is back.
    ui.app.append(scene.column, line).unwrap();
    ui.settle();
    assert!(!ui.view(line).isHiddenOrHasHiddenAncestor());
    assert_eq!(texts(&menu("File")), [""; 0]);
    let seen = ui.observe(line).window_frame;
    assert_eq!(seen.width, ui.observe(scene.column).window_frame.width);
    assert!(seen.height > 0.0 && seen.y > 0.0, "{seen:?}");
    ui.app.append(scene.file, line).unwrap();
    ui.settle();
    assert!(ui.view(line).isHiddenOrHasHiddenAncestor());
    assert_eq!(texts(&menu("File")), ["-"]);
    assert_eq!(ui.app.observe(line).unwrap(), None);
    ui.set(scene.file, PropertyId::Visible, false);
    ui.settle();
    is_as_before();
}

/// A program that has made a bar itself has it while no Window with Menus is in front.
fn the_bar_of_the_program_comes_back() {
    let scene = Scene::new();
    let ui = &scene.ui;
    ui.set(scene.file, PropertyId::Visible, false);
    ui.settle();
    let before = bar();
    let own = NSMenu::new(main_thread());
    platform().setMainMenu(Some(&own));
    ui.set(scene.file, PropertyId::Visible, true);
    ui.settle();
    let with_menus = shown();
    ui.set(scene.file, PropertyId::Visible, false);
    ui.settle();
    let after = bar();
    platform().setMainMenu(Some(&before));
    assert_eq!(with_menus, ["File", "Edit", "Window"]);
    assert_eq!(after, own);
}

fn entries_have_the_texts_of_the_application_or_the_platform() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let more = scene.add(scene.file, WidgetKind::Menu, &[titled("More")]);
    scene.item(more, &[titled("Inner")]);
    scene.add(scene.file, WidgetKind::Separator, &[]);
    let set = [titled("Save_&\r\nall"), keys("Ctrl+Alt+Shift+S")];
    let save = scene.item(scene.file, &set);
    let off = scene.item(
        scene.file,
        &[titled("Off"), (PropertyId::Enabled, false.into())],
    );
    let hidden = scene.item(
        scene.file,
        &[titled("Hidden"), (PropertyId::Visible, false.into())],
    );
    ui.settle();
    let file = menu("File");
    assert_eq!(texts(&file), ["More", "-", "Save_& all", "Off"]);
    assert_eq!(enabled(&file), ["More", "Save_& all"]);
    let shown = entry(&file, "Save_& all");
    // The capital letter stands for Shift.
    assert_eq!(shown.keyEquivalent().to_string(), "S");
    assert_eq!(shown.keyEquivalentModifierMask(), COMMAND | OPTION);
    // The mark is the application's alone.
    ui.set(save, PropertyId::Checked, true);
    ui.settle();
    assert_eq!(shown.state(), NSControlStateValueOn);
    choose(&file, "Save_& all");
    assert_eq!(scene.chosen(1), [save]);
    assert_eq!(shown.state(), NSControlStateValueOn);
    ui.set(save, PropertyId::Checked, false);
    ui.set(save, PropertyId::Shortcut, "");
    ui.set(off, PropertyId::Enabled, true);
    ui.set(hidden, PropertyId::Visible, true);
    ui.settle();
    assert_ne!(shown.state(), NSControlStateValueOn);
    assert_eq!(shown.keyEquivalent().to_string(), "");
    assert_eq!(enabled(&file), ["More", "Save_& all", "Off", "Hidden"]);
    ui.set(more, PropertyId::Enabled, false);
    ui.settle();
    assert_eq!(enabled(&file), ["Save_& all", "Off", "Hidden"]);

    // The roles have a text and keys, unless the application says others, and no mark.
    for text in ["", "Take back"] {
        let set = [
            titled(text),
            role(MenuRole::Undo),
            (PropertyId::Checked, true.into()),
        ];
        scene.item(more, &set);
    }
    scene.item(more, &[role(MenuRole::Redo), keys("Ctrl+R")]);
    scene.item(more, &[role(MenuRole::Copy)]);
    scene.item(more, &[role(MenuRole::SelectAll)]);
    ui.settle();
    let more = entry(&file, "More").submenu().unwrap();
    let expected = ["Inner", "Undo", "Take back", "Redo", "Copy", "Select All"];
    assert_eq!(texts(&more), expected);
    let keys = entries(&more).into_iter();
    let keys: Vec<_> = keys.map(|item| item.keyEquivalent().to_string()).collect();
    assert_eq!(keys, ["", "z", "z", "r", "c", "a"]);
    assert_ne!(entry(&more, "Undo").state(), NSControlStateValueOn);
    // A Menu with "Copy" is in the place of "Edit".
    assert_eq!(self::shown(), ["File", "Window"]);
}

fn items_for_the_application_are_in_its_menu() {
    let scene = Scene::new();
    let ui = &scene.ui;
    ui.settle();
    let name = NSProcessInfo::processInfo().processName();
    let usual = texts(&own_menu());
    let about = format!("About {name}");
    let quit = format!("Quit {name}");
    assert_eq!((&usual[0], usual.last()), (&about, Some(&quit)));
    assert!(!usual.contains(&"Settings…".into()));

    scene.item(scene.file, &[titled("Save")]);
    let own_quit = scene.item(scene.file, &[role(MenuRole::Quit), titled("Leave")]);
    let second = scene.item(scene.file, &[role(MenuRole::Quit)]);
    let help = scene.add(scene.window, WidgetKind::Menu, &[titled("Help")]);
    let own_about = scene.item(help, &[role(MenuRole::About)]);
    let settings = scene.item(help, &[role(MenuRole::Settings)]);
    ui.settle();
    // The first one with a role is there, and a Menu that has nothing else goes.
    assert_eq!(texts(&menu("File")), ["Save".to_owned(), quit.clone()]);
    assert_eq!(shown(), ["File", "Edit", "Window"]);
    let own = own_menu();
    let mut expected = usual.clone();
    expected.splice(2..2, ["Settings…".into(), "-".into()]);
    *expected.last_mut().unwrap() = "Leave".into();
    assert_eq!(texts(&own), expected);
    let keys = entry(&own, "Settings…").keyEquivalent().to_string();
    assert_eq!(keys, ",");
    for (text, item) in [(&*about, own_about), ("Settings…", settings)] {
        assert!(enabled(&own).contains(&text.into()));
        choose(&own, text);
        assert_eq!(scene.chosen(1), [item]);
    }
    scene.press(scene.window, COMMAND, Key(",", 43));
    assert_eq!(scene.chosen(1), [settings]);
    ui.set(settings, PropertyId::Enabled, false);
    ui.settle();
    assert!(!enabled(&own).contains(&"Settings…".into()));

    // What macOS has comes back for one that goes.
    ui.set(help, PropertyId::Visible, false);
    ui.app.destroy(own_quit).unwrap();
    ui.app.destroy(second).unwrap();
    ui.settle();
    assert_eq!(texts(&own), usual);
    assert_eq!(texts(&menu("File")), ["Save"]);
}

fn lines_without_a_use_go_with_the_item_that_is_moved() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let file = scene.file;
    let line = || scene.add(file, WidgetKind::Separator, &[]);
    line();
    scene.item(file, &[titled("Save")]);
    line();
    let quit = scene.item(file, &[role(MenuRole::Quit)]);
    line();
    scene.item(file, &[titled("Print")]);
    line();
    let about = scene.item(file, &[role(MenuRole::About)]);
    ui.settle();
    // The first one had no use before.
    assert_eq!(texts(&menu("File")), ["-", "Save", "-", "Print"]);
    ui.set(quit, PropertyId::Role, MenuRole::None);
    ui.set(quit, PropertyId::Text, "Close");
    ui.set(about, PropertyId::Role, MenuRole::None);
    ui.settle();
    let expected = ["-", "Save", "-", "Close", "-", "Print", "-", ""];
    assert_eq!(texts(&menu("File")), expected);
}

/// Opens a menu over a window, as nobody can open the bar of an application in the
/// background, and calls `step` again and again until it is closed.
fn while_open(scene: &Scene, menu: &Retained<NSMenu>, mut step: impl FnMut()) {
    let content = scene.ui.native(scene.window).contentView().unwrap();
    let (open, is_closed) = (menu.clone(), Rc::new(Cell::new(false)));
    let own = Rc::clone(&is_closed);
    let opener = Cell::new(Some(move || {
        open.popUpMenuPositioningItem_atLocation_inView(None, NSPoint::ZERO, Some(&content));
        own.set(true);
    }));
    let timer = crate::support::repeat(move || {
        if let Some(open) = opener.take() {
            open();
        }
    });
    let is_open = Cell::new(false);
    scene.ui.wait_for("the menu closes", || {
        if is_tracking() && !is_closed.get() {
            is_open.set(true);
            step();
        }
        is_closed.get()
    });
    timer.invalidate();
    assert!(is_open.get());
}

fn a_menu_changes_while_it_is_open() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let save = scene.item(scene.file, &[titled("Save")]);
    let print = scene.item(scene.file, &[titled("Print")]);
    ui.settle();
    let file = menu("File");
    let mut done = 0;
    while_open(&scene, &file, || match done {
        0 => {
            ui.set(save, PropertyId::Visible, false);
            ui.set(print, PropertyId::Text, "Print all");
            done = 1;
        }
        1 if texts(&file) == ["Print all"] => {
            press_in_menu(NONE, DOWN);
            done = 2;
        }
        2 if file.highlightedItem().is_some() => {
            // Held down, it counts once: neither in the menu nor in the window.
            for repeats in [true, true, true, false] {
                let [down, _] = key_events(0, NONE, RETURN, repeats);
                platform().postEvent_atStart(&down, true);
            }
            done = 3;
        }
        _ => {}
    });
    assert_eq!(scene.chosen(1), [print]);
    ui.pass();
    ui.settle();
    assert_eq!(ui.take_events(), []);
    // One that goes closes.
    let mut is_gone = false;
    while_open(&scene, &file, || {
        if !std::mem::replace(&mut is_gone, true) {
            ui.app.destroy(scene.file).unwrap();
        }
    });
    ui.settle();
    assert_eq!(shown(), ["Edit", "Window"]);
}

fn a_shortcut_chooses_once_whatever_has_the_focus() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let button = ui.text(WidgetKind::Button, "OK");
    let select = ui.node(WidgetKind::Select, &[]);
    let slider = ui.node(WidgetKind::Slider, &[]);
    for node in [button, select, slider] {
        ui.app.append(scene.column, node).unwrap();
    }
    let item = |shortcut: &str| scene.item(scene.file, &[titled(shortcut), keys(shortcut)]);
    let [save, delete, refresh, up, page] =
        ["Ctrl+S", "Delete", "F5", "Alt+Up", "Ctrl+PageDown"].map(item);
    ui.settle();
    ui.set(scene.input, PropertyId::Value, "abc");
    let window = scene.window;
    for node in [button, scene.input, select, slider] {
        scene.focus(node);
        scene.press(window, COMMAND, S);
        assert_eq!(scene.chosen(1), [save]);
        scene.press(window, NONE, F5);
        assert_eq!(scene.chosen(1), [refresh]);
        // The keys of its own are the control's.
        if node == slider || node == button {
            for key in [DELETE, FORWARD] {
                scene.press(window, NONE, key);
                assert_eq!(scene.chosen(1), [delete]);
            }
            scene.press(window, OPTION, UP);
            assert_eq!(scene.chosen(1), [up]);
        }
        if node == select || node == scene.input {
            scene.press_in_vain(window, OPTION, UP);
        }
        if node != slider && node != select {
            scene.press(window, COMMAND, Key("\u{f72d}", 121));
            assert_eq!(scene.chosen(1), [page]);
        }
    }
    // The text loses a character, and the item is not chosen.
    scene.focus(scene.input);
    editor(ui, scene.input).setSelectedRange(NSRange::new(3, 0));
    scene.press(window, NONE, DELETE);
    assert_eq!(ui.events(1), [change(scene.input, "ab")]);

    // One that is held chooses once, and does nothing more when the focus moves on.
    scene.focus(button);
    let input = scene.input;
    let app = ui.app.downgrade();
    let moves = move |_: &_| handled(app.upgrade().unwrap().focus(input));
    handled(ui.app.set_handler(delete, EventKind::Click, moves));
    scene.press(window, NONE, DELETE);
    ui.wait_for("the focus moves", || ui.is_focused(input));
    for _ in 0..3 {
        scene.press_so(window, NONE, DELETE, true);
    }
    ui.settle();
    assert_eq!((scene.value(), ui.take_events()), ("ab".into(), vec![]));
    scene.press(window, NONE, DELETE);
    assert_eq!(ui.events(1).len(), 1);
    scene.press(window, COMMAND, S);
    (0..3).for_each(|_| scene.press_so(window, COMMAND, S, true));
    assert_eq!(scene.chosen(1), [save]);

    // What cannot be operated is not chosen, and the next one with the keys is.
    let second = item("Ctrl+S");
    ui.set(save, PropertyId::Enabled, false);
    ui.settle();
    scene.press(window, COMMAND, S);
    assert_eq!(scene.chosen(1), [second]);
    ui.set(scene.file, PropertyId::Enabled, false);
    ui.settle();
    scene.press_in_vain(window, COMMAND, S);
    ui.set(scene.file, PropertyId::Enabled, true);
    ui.set(scene.file, PropertyId::Visible, false);
    ui.settle();
    scene.press_in_vain(window, COMMAND, S);
}

fn a_shortcut_is_what_the_key_types() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let item = |shortcut: &str| scene.item(scene.file, &[titled(shortcut), keys(shortcut)]);
    let [plus, minus, one, enter, save_as] = [
        "Ctrl+Plus",
        "Ctrl+Minus",
        "Ctrl+1",
        "Alt+Enter",
        "Ctrl+Shift+S",
    ]
    .map(item);
    ui.settle();
    let window = scene.window;
    for (held, key, item) in [
        (COMMAND, Key("=", 24), plus),
        (COMMAND | SHIFT, Key("+", 24), plus),
        (
            COMMAND | NSEventModifierFlags::NumericPad,
            Key("+", 69),
            plus,
        ),
        (COMMAND, Key("-", 27), minus),
        (COMMAND, Key("1", 18), one),
        (
            COMMAND | NSEventModifierFlags::NumericPad,
            Key("1", 83),
            one,
        ),
        // Of a keyboard on which the digit needs Shift.
        (COMMAND | SHIFT, Key("1", 0xff), one),
        (OPTION, RETURN, enter),
        (OPTION, Key("\u{3}", 76), enter),
        (COMMAND | SHIFT, Key("S", 1), save_as),
        (COMMAND | SHIFT | NSEventModifierFlags::CapsLock, S, save_as),
    ] {
        scene.press(window, held, key);
        assert_eq!(scene.chosen(1), [item], "{:?} {held:?}", key.0);
    }
    for (held, key) in [
        (COMMAND, S),
        (COMMAND | SHIFT | OPTION, S),
        (COMMAND | SHIFT | NSEventModifierFlags::Control, S),
        // That is Shift and 0 on a German keyboard.
        (COMMAND | SHIFT, Key("=", 29)),
        (NONE, RETURN),
        (NONE, Key("1", 18)),
    ] {
        scene.press_in_vain(window, held, key);
    }
}

fn a_key_of_macos_is_the_application_s_if_it_wants_it() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let key_of_close = || entry(&menu("Window"), "Close").keyEquivalent().to_string();
    let close = scene.item(scene.file, &[titled("Close tab"), keys("Ctrl+W")]);
    ui.listen(scene.window, EventKind::CloseRequested);
    ui.settle();
    scene.press(scene.window, COMMAND, Key("w", 13));
    assert_eq!(scene.chosen(1), [close]);
    // The menu does not have it twice.
    assert_eq!(key_of_close(), "");
    ui.set(close, PropertyId::Visible, false);
    ui.settle();
    assert_eq!(key_of_close(), "w");
}

fn a_composition_keeps_its_keys() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let save = scene.item(scene.file, &[titled("Save"), keys("Ctrl+S")]);
    ui.settle();
    scene.focus(scene.input);
    compose(ui, scene.input, "ni");
    scene.press_in_vain(scene.window, COMMAND, S);
    // The mouse ends it, as everywhere, and the item finds the text.
    choose(&menu("File"), "Save");
    assert_eq!(
        ui.events(2),
        [change(scene.input, "ni"), (save, EventKind::Click, None)]
    );
    scene.press(scene.window, COMMAND, S);
    assert_eq!(scene.chosen(1), [save]);
}

fn the_editing_roles_act_on_the_text_with_the_focus() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let item = |role_of| {
        let item = scene.add(scene.file, WidgetKind::MenuItem, &[role(role_of)]);
        ui.listen(item, EventKind::Click);
        item
    };
    let [undo, redo, all] = [MenuRole::Undo, MenuRole::Redo, MenuRole::SelectAll].map(item);
    ui.set(scene.input, PropertyId::Value, "abc");
    let button = ui.text(WidgetKind::Button, "OK");
    ui.app.append(scene.column, button).unwrap();
    ui.settle();
    ui.native(scene.window).makeFirstResponder(None);
    let file = menu("File");
    assert_eq!(enabled(&file), [""; 0]);
    let refused = ui.app.perform(all, &Action::Click);
    assert_eq!(refused, Err(ActionError::Disabled));

    scene.focus(scene.input);
    assert_eq!(enabled(&file), ["Select All"]);
    let editor = editor(ui, scene.input);
    editor.setSelectedRange(NSRange::new(1, 0));
    choose(&file, "Select All");
    let selected = || NSTextInputClient::selectedRange(&*editor);
    assert_eq!(selected(), NSRange::new(0, 3));
    // SAFETY: the text is a string.
    unsafe { editor.insertText_replacementRange(&NSString::from_str("x"), selected()) };
    assert_eq!(ui.events(1), [change(scene.input, "x")]);
    assert_eq!(enabled(&file), ["Undo", "Select All"]);
    // AppKit writes no text of its own into it.
    choose(&file, "Undo");
    assert_eq!(ui.events(1), [change(scene.input, "abc")]);
    assert_eq!(enabled(&file), ["Redo", "Select All"]);
    // The inspection does the same, and no handler hears of it.
    ui.app.perform(redo, &Action::Click).unwrap();
    assert_eq!(ui.events(1), [change(scene.input, "x")]);
    ui.app.perform(undo, &Action::Click).unwrap();
    assert_eq!(ui.events(1), [change(scene.input, "abc")]);
    assert_eq!(
        ui.app.perform(undo, &Action::Click),
        Err(ActionError::Disabled)
    );
    assert!(ui.is_focused(scene.input));
}

/// The window that `NSApplication` says has the keyboard.
static KEY: OnceLock<Imp> = OnceLock::new();
thread_local! {
    static KEY_WINDOW: RefCell<Option<Retained<NSWindow>>> = const { RefCell::new(None) };
}

/// Has this process alone take a window for the one with the keyboard, for as long as this
/// is there. The keys of the user go on to where they go.
struct Keyboard(());

impl Keyboard {
    fn of(window: &Retained<NSWindow>) -> Keyboard {
        extern "C-unwind" fn key_window(app: *mut AnyObject, name: Sel) -> *mut NSWindow {
            if let Some(window) = KEY_WINDOW.with_borrow(Clone::clone) {
                return Retained::autorelease_return(window);
            }
            // SAFETY: the method that was there before, with what this was called with.
            unsafe {
                let own: extern "C-unwind" fn(*mut AnyObject, Sel) -> *mut NSWindow =
                    std::mem::transmute(*KEY.get().unwrap());
                own(app, name)
            }
        }
        KEY.get_or_init(|| {
            let name = sel!(keyWindow);
            let class = NSApplication::class();
            let method = class.instance_method(name).unwrap();
            let own = method.implementation();
            // SAFETY: the method has this signature, and this is for the process alone.
            unsafe {
                let new = key_window as extern "C-unwind" fn(*mut AnyObject, Sel) -> *mut NSWindow;
                let new = std::mem::transmute::<
                    extern "C-unwind" fn(*mut AnyObject, Sel) -> *mut NSWindow,
                    Imp,
                >(new);
                let class = std::ptr::from_ref(class).cast_mut();
                objc2::ffi::class_replaceMethod(class, name, new, c"@@:".as_ptr());
            }
            own
        });
        KEY_WINDOW.set(Some(window.clone()));
        Keyboard(())
    }
}

impl Drop for Keyboard {
    fn drop(&mut self) {
        KEY_WINDOW.set(None);
    }
}

fn the_editing_keys_work_whatever_the_bar_has() {
    let scene = Scene::new();
    let ui = &scene.ui;
    ui.set(scene.input, PropertyId::Value, "abc");
    // In the place of "Edit", with nothing that could select or undo.
    scene.item(scene.file, &[role(MenuRole::Copy)]);
    let set = [
        role(MenuRole::SelectAll),
        (PropertyId::Enabled, false.into()),
    ];
    scene.item(scene.file, &set);
    ui.settle();
    assert_eq!(shown(), ["File", "Window"]);
    scene.focus(scene.input);
    let _keyboard = Keyboard::of(&ui.native(scene.window));
    let editor = editor(ui, scene.input);
    let selected = || NSTextInputClient::selectedRange(&*editor);
    editor.setSelectedRange(NSRange::new(1, 0));
    scene.press(scene.window, COMMAND, Key("a", 0));
    assert_eq!(selected(), NSRange::new(0, 3));
    // SAFETY: the text is a string.
    unsafe { editor.insertText_replacementRange(&NSString::from_str("x"), selected()) };
    assert_eq!(ui.events(1), [change(scene.input, "x")]);
    scene.press(scene.window, COMMAND, Key("z", 6));
    assert_eq!(ui.events(1), [change(scene.input, "abc")]);
}

/// As the mouse does, and no handler hears of it.
fn an_editing_role_has_the_keys_that_the_application_gives_it() {
    const R: Key = Key("r", 15);
    const E: Key = Key("e", 14);
    let scene = Scene::new();
    let ui = &scene.ui;
    ui.set(scene.input, PropertyId::Value, "abc");
    let undo = scene.item(scene.file, &[role(MenuRole::Undo), keys("Ctrl+E")]);
    scene.item(scene.file, &[role(MenuRole::Redo), keys("Ctrl+R")]);
    scene.item(scene.file, &[role(MenuRole::SelectAll), keys("F5")]);
    ui.settle();
    scene.focus(scene.input);
    let editor = editor(ui, scene.input);
    let selected = || NSTextInputClient::selectedRange(&*editor);
    editor.setSelectedRange(NSRange::new(1, 0));
    scene.press(scene.window, NONE, F5);
    assert_eq!(selected(), NSRange::new(0, 3));
    // Held down, it counts once.
    editor.setSelectedRange(NSRange::new(2, 0));
    scene.press_so(scene.window, NONE, F5, true);
    assert_eq!(selected(), NSRange::new(2, 0));
    scene.press(scene.window, NONE, F5);
    // SAFETY: the text is a string.
    unsafe { editor.insertText_replacementRange(&NSString::from_str("x"), selected()) };
    assert_eq!(ui.events(1), [change(scene.input, "x")]);
    scene.press(scene.window, COMMAND, E);
    assert_eq!(ui.events(1), [change(scene.input, "abc")]);
    // There is nothing more to undo.
    scene.press_in_vain(scene.window, COMMAND, E);
    scene.press(scene.window, COMMAND, R);
    assert_eq!(ui.events(1), [change(scene.input, "x")]);
    ui.set(undo, PropertyId::Enabled, false);
    ui.settle();
    scene.press_in_vain(scene.window, COMMAND, E);
    assert_eq!(scene.value(), "x");
}

/// It is in another process, and only a menu that opens has to know what there is.
fn a_key_asks_nothing_of_the_clipboard() {
    let scene = Scene::new();
    let ui = &scene.ui;
    // With "Copy", the bar has no "Edit" of macOS, which asks at each key by itself.
    let roles = [MenuRole::Copy, MenuRole::Paste, MenuRole::SelectAll];
    for role_of in roles {
        scene.item(scene.file, &[role(role_of)]);
    }
    let own = scene.item(scene.file, &[titled("Own"), keys("Ctrl+J")]);
    ui.settle();
    scene.focus(scene.input);
    let _keyboard = Keyboard::of(&ui.native(scene.window));
    // Up to macOS 26 AppKit asks for it by itself, once for each action.
    let nobody = sel!(nobodyHasThisAction:);
    questions_to_the_clipboard();
    // SAFETY: nothing has a method of this name.
    unsafe { platform().sendAction_to_from(nobody, None, None) };
    let of_an_action = questions_to_the_clipboard();
    assert!(of_an_action <= 1);
    let native = ui.native(scene.window);
    for (held, key) in [(COMMAND, Key("u", 32)), (COMMAND, Key("j", 38)), (NONE, F5)] {
        let [down, _] = key_events(native.windowNumber(), held, key, false);
        bar().performKeyEquivalent(&down);
    }
    assert_eq!(questions_to_the_clipboard(), of_an_action);
    assert_eq!(scene.chosen(1), [own]);
    // Nor when it is one of an editing role.
    questions_to_the_clipboard();
    scene.press(scene.window, COMMAND, Key("a", 0));
    // That of the menu, and that of the text.
    assert_eq!(questions_to_the_clipboard(), 2 * of_an_action);
    // The user is about to see it.
    assert!(!enabled(&menu("File")).is_empty());
    assert!(questions_to_the_clipboard() > 0);
}

fn select_all_is_for_a_table_with_several_rows() {
    let ui = Ui::new();
    let files = files(&ui, 3, 300.0, 200.0);
    let edit = ui.node(WidgetKind::Menu, &[titled("Edit")]);
    let all = ui.node(WidgetKind::MenuItem, &[role(MenuRole::SelectAll)]);
    ui.app.append(edit, all).unwrap();
    ui.app.append(files.window, edit).unwrap();
    ui.app.focus(files.node).unwrap();
    ui.settle();
    let click = || ui.app.perform(all, &Action::Click);
    assert_eq!(click(), Err(ActionError::Disabled));
    ui.set(files.node, PropertyId::Multiple, true);
    ui.settle();
    assert_eq!(click(), Ok(()));
    assert_eq!(ui.events(1), [changed(files.node, &["k0", "k1", "k2"])]);
}

fn a_bar_behind_a_dialog_does_nothing() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let save = scene.item(scene.file, &[titled("Save"), keys("Ctrl+S")]);
    let delete = scene.item(scene.file, &[titled("Remove"), keys("Delete")]);
    scene.item(scene.file, &[role(MenuRole::Settings)]);
    scene.item(scene.file, &[role(MenuRole::SelectAll)]);
    let dialog = ui.app.create(WidgetKind::Dialog).unwrap();
    let field = ui.node(WidgetKind::TextInput, &[(PropertyId::Value, "abc".into())]);
    ui.app.append(dialog, field).unwrap();
    ui.listen(field, EventKind::Change);
    ui.settle();
    ui.native(scene.window).makeFirstResponder(None);
    let file = menu("File");
    assert_eq!(enabled(&file), ["Save", "Remove"]);
    ui.app.open(dialog, scene.window).unwrap();
    ui.settle();
    // The bar is that of its owner, also when AppKit tells of the Dialog.
    turn_to(&ui.native(dialog));
    assert_eq!(shown(), ["File", "Edit", "Window"]);
    assert_eq!(enabled(&file), ["Select All"]);
    assert!(!enabled(&own_menu()).contains(&"Settings…".into()));
    for window in [dialog, scene.window] {
        scene.press_in_vain(window, COMMAND, S);
    }
    // The editing goes on in it.
    let editor = editor(ui, field);
    editor.setSelectedRange(NSRange::new(1, 0));
    choose(&file, "Select All");
    let selected = NSTextInputClient::selectedRange(&*editor);
    assert_eq!(selected, NSRange::new(0, 3));
    editor.setSelectedRange(NSRange::new(3, 0));
    scene.press(dialog, NONE, FORWARD);
    scene.press(dialog, NONE, DELETE);
    assert_eq!(ui.events(1), [change(field, "ab")]);

    ui.app.close(dialog).unwrap();
    ui.settle();
    ui.native(scene.window).makeFirstResponder(None);
    assert_eq!(enabled(&file), ["Save", "Remove"]);
    scene.press(scene.window, COMMAND, S);
    assert_eq!(scene.chosen(1), [save]);
    scene.press(scene.window, NONE, DELETE);
    assert_eq!(scene.chosen(1), [delete]);
}

define_class!(
    /// A view that takes Command and S, and tells of the keys that it gets otherwise.
    // SAFETY: `NSView` has no requirements for these methods, and there is no `Drop`.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = RefCell<Vec<u16>>]
    struct Keys;

    impl Keys {
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> bool {
            event.keyCode() == S.1
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            self.ivars().borrow_mut().push(event.keyCode());
            if event.keyCode() != UP.1 {
                // SAFETY: with what this method was called with.
                unsafe { msg_send![super(self), keyDown: event] }
            }
        }
    }
);

fn a_view_of_the_application_gets_its_keys_first() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let item = |shortcut: &str| scene.item(scene.file, &[titled(shortcut), keys(shortcut)]);
    let [_save, _delete, refresh, print, _up] =
        ["Ctrl+S", "Delete", "F5", "Ctrl+P", "Alt+Up"].map(item);
    let host = ui.app.create(WidgetKind::NativeHost).unwrap();
    ui.app.append(scene.column, host).unwrap();
    let view = Keys::alloc(main_thread()).set_ivars(RefCell::default());
    let area = NSRect::new(NSPoint::ZERO, NSSize::new(80.0, 30.0));
    // SAFETY: the initializer of `NSView`.
    let view: Retained<Keys> = unsafe { msg_send![super(view), initWithFrame: area] };
    attach(&ui.app, host, &view).unwrap();
    ui.settle();
    scene.focus(host);
    let window = scene.window;
    scene.press_in_vain(window, COMMAND, S);
    // Those that it keeps, whether it has a use for them or not.
    scene.press_in_vain(window, NONE, DELETE);
    scene.press_in_vain(window, OPTION, UP);
    assert_eq!(view.ivars().take(), [DELETE.1, UP.1]);
    // Those that it leaves are for the Menus, once.
    scene.press(window, NONE, F5);
    (0..2).for_each(|_| scene.press_so(window, NONE, F5, true));
    assert_eq!(scene.chosen(1), [refresh]);
    assert_eq!(view.ivars().take(), [F5.1]);
    scene.press(window, COMMAND, Key("p", 35));
    assert_eq!(scene.chosen(1), [print]);

    // A text gives on what is no text and no command that it knows.
    let text = NSTextView::initWithFrame(NSTextView::alloc(main_thread()), area);
    attach(&ui.app, host, &text).unwrap();
    ui.settle();
    scene.focus(host);
    let run = item("F7");
    ui.settle();
    scene.press(window, NONE, Key("\u{f70a}", 98));
    assert_eq!(scene.chosen(1), [run]);
    scene.press(window, COMMAND, S);
    assert_eq!(scene.chosen(1).len(), 1);
}

fn entries_are_named_for_a_screen_reader() {
    let scene = Scene::new();
    let ui = &scene.ui;
    ui.set(scene.file, PropertyId::AccessibleLabel, "All files");
    let set = [
        titled("Save"),
        (PropertyId::AccessibleLabel, "Save the file".into()),
        (PropertyId::AccessibleDescription, "Writes it".into()),
    ];
    let save = scene.item(scene.file, &set);
    ui.settle();
    let label = |item: &NSMenuItem| item.accessibilityLabel().map(|name| name.to_string());
    assert_eq!(label(&entry(&bar(), "File")).as_deref(), Some("All files"));
    let item = entry(&menu("File"), "Save");
    assert_eq!(label(&item).as_deref(), Some("Save the file"));
    let help = item.accessibilityHelp().map(|text| text.to_string());
    assert_eq!(help.as_deref(), Some("Writes it"));
    // Without a name it is the text again.
    ui.set(save, PropertyId::AccessibleLabel, "");
    ui.settle();
    assert_ne!(label(&item).as_deref(), Some("Save the file"));
}

fn quit_asks_the_windows_and_all_can_go_at_any_time() {
    let scene = Scene::new();
    let ui = &scene.ui;
    ui.listen(scene.window, EventKind::CloseRequested);
    let quit = scene.item(scene.file, &[role(MenuRole::Quit)]);
    ui.settle();
    scene.press(scene.window, COMMAND, Key("q", 12));
    let asked = [(scene.window, EventKind::CloseRequested, None)];
    assert_eq!(ui.events(1), asked);
    ui.app.perform(quit, &Action::Click).unwrap();
    assert_eq!(ui.events(1), asked);

    // An item that destroys all, itself too.
    let away = scene.item(scene.file, &[titled("Away")]);
    let window = scene.window;
    let app = ui.app.downgrade();
    let destroy = move |_: &_| app.upgrade().unwrap().destroy(window).unwrap();
    handled(ui.app.set_handler(away, EventKind::Click, destroy));
    ui.settle();
    let file = menu("File");
    let entry = entry(&file, "Away");
    choose(&file, "Away");
    ui.wait_for("the window goes", || ui.app.roots().is_empty());
    assert_eq!(shown(), ["Edit", "Window"]);
    // What AppKit still holds tells nobody.
    assert!(entry.target().is_none() && file.delegate().is_none());
}

/// Everything goes through AppKit only in an application in front.
fn the_keys_of_a_menu_reach_an_application_in_front() {
    crate::support::in_its_own_process("use_menus_in_front", false);
}

fn use_menus_in_front() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let save = scene.item(scene.file, &[titled("Save"), keys("Ctrl+S")]);
    let refresh = scene.item(scene.file, &[titled("Refresh"), keys("F5")]);
    scene.item(scene.file, &[titled("Remove"), keys("Delete")]);
    // In the place of "Edit".
    let set = [role(MenuRole::Copy), (PropertyId::Enabled, false.into())];
    scene.item(scene.file, &set);
    ui.set(scene.input, PropertyId::Value, "abc");
    ui.settle();
    let native = ui.native(scene.window);
    ui.wait_for("the window has the keyboard", || native.isKeyWindow());
    assert_eq!(shown(), ["File", "Window"]);
    scene.focus(scene.input);
    let press = |held, key| {
        for event in key_events(native.windowNumber(), held, key, false) {
            platform().postEvent_atStart(&event, false);
        }
    };
    press(COMMAND, S);
    assert_eq!(scene.chosen(1), [save]);
    press(NONE, F5);
    assert_eq!(scene.chosen(1), [refresh]);
    let editor = editor(ui, scene.input);
    editor.setSelectedRange(NSRange::new(3, 0));
    press(NONE, FORWARD);
    press(NONE, DELETE);
    assert_eq!(ui.events(1), [change(scene.input, "ab")]);
    press(COMMAND, Key("a", 0));
    let selected = || NSTextInputClient::selectedRange(&*editor);
    ui.wait_for("all is selected", || selected() == NSRange::new(0, 2));
    press(COMMAND, Key("c", 8));
    press(COMMAND, Key("v", 9));
    press(COMMAND, Key("v", 9));
    assert_eq!(ui.events(1), [change(scene.input, "abab")]);
    // The bar is there for the window alone that has it.
    press(NONE, SPACE);
    assert_eq!(ui.events(1), [change(scene.input, "abab ")]);
}
