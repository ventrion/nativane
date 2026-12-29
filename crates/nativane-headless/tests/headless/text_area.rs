//! The TextArea: its line breaks, its size and its keys.

use std::cell::RefCell;
use std::rc::Rc;

use nativane_core::{
    Action, EnumValue, EventKind, MenuRole, NodeId, PropertyId, Rect, Shortcut, Value, WidgetKind,
};

use crate::support::{Ui, text};

/// The values of the change events of a node.
fn changes(ui: &Ui, node: NodeId) -> Rc<RefCell<Vec<Value>>> {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&seen);
    let note = move |event: &nativane_core::Event| log.borrow_mut().extend(event.value.clone());
    ui.app.set_handler(node, EventKind::Change, note).unwrap();
    seen
}

/// Whoever writes a line break, and however: what the core has, what the control
/// shows and what the application hears is `\n`.
#[test]
fn a_line_break_is_one_line_feed_whoever_writes_it() {
    let ui = Ui::new();
    let window = ui.window(400., 300.);
    let area = ui.add(
        window,
        WidgetKind::TextArea,
        &[(PropertyId::Value, "a\r\nb\rc\nd\n\r\n".into())],
    );
    let changes = changes(&ui, area);
    ui.run();
    let both = || {
        let control = ui.headless.control(area).unwrap();
        let shown = control.value(PropertyId::Value).cloned().unwrap();
        assert_eq!(ui.app.property(area, PropertyId::Value).unwrap(), shown);
        shown
    };
    assert_eq!(both(), "a\nb\nc\nd\n\n".into());

    let enter = |typed: &str| {
        let action = Action::SetValue(typed.into());
        ui.app.perform(area, &action).unwrap();
        ui.run();
        changes.take()
    };
    assert_eq!(enter("e\r\n\rf"), ["e\n\nf".into()]);
    assert_eq!(both(), "e\n\nf".into());
    // The same text, written in another way, is no change.
    assert_eq!(enter("e\r\r\nf"), []);
    assert_eq!(both(), "e\n\nf".into());
}

#[test]
fn it_is_four_lines_high_whatever_is_in_it() {
    let ui = Ui::new();
    let window = ui.window(400., 300.);
    let column = ui.add(window, WidgetKind::Column, &[]);
    let input = ui.add(column, WidgetKind::TextInput, &[]);
    let area = ui.add(column, WidgetKind::TextArea, &[]);
    let frame = |node| {
        ui.run();
        ui.headless.control(node).unwrap().frame
    };
    let natural = Rect {
        x: 0.,
        y: 24.,
        width: frame(input).width,
        height: 72.,
    };
    assert_eq!(frame(area), natural);
    let long = "a long line that goes on and on\n".repeat(50);
    for (property, value) in [
        (PropertyId::Value, Value::from(long.as_str())),
        (PropertyId::Wrap, false.into()),
    ] {
        ui.app.set(area, property, value).unwrap();
        assert_eq!(frame(area), natural, "{property:?}");
    }
    ui.app.set(area, PropertyId::Grow, 1.0).unwrap();
    assert_eq!(frame(area).height, 276.);
}

/// Enter starts a new line, also in a Dialog, whose primary button it presses from
/// anywhere else, and Escape closes the Dialog.
#[test]
fn enter_is_a_new_line_and_no_answer() {
    let ui = Ui::new();
    let window = ui.window(400., 300.);
    let dialog = ui.app.create(WidgetKind::Dialog).unwrap();
    let column = ui.add(dialog, WidgetKind::Column, &[]);
    let area = ui.add(column, WidgetKind::TextArea, &[]);
    let save = ui.add(column, WidgetKind::Button, &[text("Save")]);
    let pressed = Rc::new(RefCell::new(Vec::new()));
    for (node, event) in [(save, EventKind::Click), (dialog, EventKind::Closed)] {
        let log = Rc::clone(&pressed);
        let note = move |_: &_| log.borrow_mut().push(event);
        ui.app.set_handler(node, event, note).unwrap();
    }
    ui.app.set(save, PropertyId::Primary, true).unwrap();
    ui.app.open(dialog, window).unwrap();
    let changes = changes(&ui, area);
    ui.run();
    ui.app.perform(area, &Action::Focus).unwrap();
    ui.headless.press_enter(dialog);
    ui.run();
    ui.headless.press_enter(dialog);
    ui.run();
    assert_eq!(changes.take(), ["\n".into(), "\n\n".into()]);
    assert_eq!(pressed.take(), []);
    ui.headless.press_escape(dialog);
    ui.run();
    assert_eq!(pressed.take(), [EventKind::Closed]);
}

/// Keys that move the caret or delete are its own, whatever is held with them; with
/// Enter only the plain one is.
#[test]
fn it_keeps_the_keys_of_the_text() {
    let keeps = |keys: &str| {
        let keys: Shortcut = keys.parse().unwrap();
        WidgetKind::TextArea.keeps(&keys)
    };
    for keys in [
        "Delete",
        "Ctrl+Home",
        "Ctrl+End",
        "Alt+Up",
        "Ctrl+Shift+Left",
        "Ctrl+PageUp",
        "Alt+PageDown",
    ] {
        assert!(keeps(keys), "{keys}");
    }
    for keys in ["Ctrl+S", "F5", "Ctrl+Plus", "Ctrl+Enter"] {
        assert!(!keeps(keys), "{keys}");
    }
}

#[test]
fn the_editing_items_of_a_menu_work_in_it() {
    let ui = Ui::new();
    let window = ui.window(400., 300.);
    let menu = ui.add(window, WidgetKind::Menu, &[text("Edit")]);
    let item = |role: MenuRole| {
        let role = (PropertyId::Role, Value::Enum(EnumValue::MenuRole(role)));
        ui.add(menu, WidgetKind::MenuItem, &[role])
    };
    let [all, cut, paste] = [MenuRole::SelectAll, MenuRole::Cut, MenuRole::Paste].map(item);
    let area = ui.add(
        window,
        WidgetKind::TextArea,
        &[(PropertyId::Value, "a\nb".into())],
    );
    let changes = changes(&ui, area);
    ui.run();
    ui.app.perform(area, &Action::Focus).unwrap();
    for item in [all, cut, paste, paste] {
        ui.app.perform(item, &Action::Click).unwrap();
        ui.run();
    }
    assert_eq!(
        changes.take(),
        ["".into(), "a\nb".into(), "a\nba\nb".into()]
    );
}
