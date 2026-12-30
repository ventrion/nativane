//! What the user does, what the application does to controls, and the focus.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::prelude::*;
use nativane_core::{
    Action, ActionError, AlignSelf, EventKind, NodeId, Op, PropertyId, Value, WidgetKind,
};

use crate::support::{Ui, gtk_test, px, text, wait_until};
use crate::x11::{BACKSPACE, CONTROL, DEAD_ACUTE, LEFT, RETURN, TAB, User};

/// A window with a title, which the simulated user needs, and a column.
fn form(ui: &Ui) -> (NodeId, NodeId) {
    let window = ui.window(400.0, 300.0);
    ui.set(window, PropertyId::Title, "Form");
    (window, ui.add(window, WidgetKind::Column, &[]))
}

#[test]
fn typing_and_the_enter_key_are_reported() {
    gtk_test(|| {
        let ui = Ui::new();
        let (window, column) = form(&ui);
        let input = ui.add(column, WidgetKind::TextInput, &[]);
        ui.listen(input, EventKind::Change);
        ui.listen(input, EventKind::Submit);
        ui.settle();
        let entry: gtk4::Entry = ui.widget(input);
        entry.grab_focus();
        let user = User::at(&ui.gtk_window(window));
        user.type_text("Hi!");
        user.press(BACKSPACE);
        user.press(RETURN);
        wait_until("the submit", || {
            ui.events
                .borrow()
                .iter()
                .any(|e| e.kind == EventKind::Submit)
        });
        let changes = |value| (input, EventKind::Change, Some(text(value)));
        assert_eq!(
            ui.take_events(),
            [
                changes("H"),
                changes("Hi"),
                changes("Hi!"),
                changes("Hi"),
                (input, EventKind::Submit, None),
            ]
        );
        assert_eq!(ui.value(input, PropertyId::Value), text("Hi"));
        ui.settle();
    });
}

#[test]
fn the_pointer_clicks_buttons_and_check_boxes() {
    gtk_test(|| {
        let ui = Ui::new();
        let (window, column) = form(&ui);
        let button = ui.add(
            column,
            WidgetKind::Button,
            &[(PropertyId::Text, text("Push"))],
        );
        let check = ui.add(
            column,
            WidgetKind::Checkbox,
            &[(PropertyId::Text, text("On"))],
        );
        ui.listen(button, EventKind::Click);
        ui.listen(check, EventKind::Change);
        ui.settle();
        let gtk = ui.gtk_window(window);
        let user = User::at(&gtk);
        user.click(&gtk, &ui.widget::<gtk4::Button>(button));
        user.click(&gtk, &ui.widget::<gtk4::CheckButton>(check));
        wait_until("both events", || ui.events.borrow().len() == 2);
        assert_eq!(
            ui.take_events(),
            [
                (button, EventKind::Click, None),
                (check, EventKind::Change, Some(true.into())),
            ]
        );
        assert_eq!(ui.value(check, PropertyId::Checked), Value::Bool(true));
    });
}

#[test]
fn changes_by_the_application_are_not_reported() {
    gtk_test(|| {
        let ui = Ui::new();
        let (_, column) = form(&ui);
        let input = ui.add(
            column,
            WidgetKind::TextInput,
            &[(PropertyId::Value, text("start"))],
        );
        let check = ui.add(
            column,
            WidgetKind::Checkbox,
            &[(PropertyId::Checked, true.into())],
        );
        ui.listen(input, EventKind::Change);
        ui.listen(check, EventKind::Change);
        ui.settle();
        for value in ["other", "", "again\0with a zero"] {
            ui.set(input, PropertyId::Value, value);
            ui.set(check, PropertyId::Checked, value.is_empty());
            ui.settle();
        }
        let entry: gtk4::Entry = ui.widget(input);
        assert_eq!(entry.text(), "again\u{fffd}with a zero");
        // A platform may tell of a change long after it was made.
        entry.emit_by_name::<()>("changed", &[]);
        ui.widget::<gtk4::CheckButton>(check)
            .emit_by_name::<()>("toggled", &[]);
        ui.settle();
        assert_eq!(ui.take_events(), []);
        assert_eq!(
            ui.value(input, PropertyId::Value),
            text("again\0with a zero")
        );
    });
}

#[test]
fn a_value_the_control_has_already_leaves_the_caret_alone() {
    gtk_test(|| {
        let ui = Ui::new();
        let (_, column) = form(&ui);
        let input = ui.add(
            column,
            WidgetKind::TextInput,
            &[(PropertyId::Value, text("abcdef"))],
        );
        ui.settle();
        let entry: gtk4::Entry = ui.widget(input);
        entry.set_position(3);
        // The core sends a value only when it differs from what it believes
        // the control to have; here it is added to a batch.
        ui.tap.extra.borrow_mut().push(Op::Set {
            node: input,
            property: PropertyId::Value,
            value: text("abcdef"),
        });
        ui.set(input, PropertyId::Placeholder, "hint");
        ui.settle();
        assert!(ui.tap.extra.borrow().is_empty());
        assert_eq!(entry.position(), 3);
    });
}

#[test]
fn a_handler_that_confirms_the_value_keeps_the_caret() {
    gtk_test(|| {
        let ui = Ui::new();
        let (window, column) = form(&ui);
        let input = ui.add(
            column,
            WidgetKind::TextInput,
            &[(PropertyId::Value, text("ac"))],
        );
        let app = ui.app.downgrade();
        ui.app
            .set_handler(input, EventKind::Change, move |event| {
                let value = event.value.clone().unwrap();
                let app = app.upgrade().unwrap();
                app.set(event.node, PropertyId::Value, value).unwrap();
            })
            .unwrap();
        ui.settle();
        let entry: gtk4::Entry = ui.widget(input);
        entry.grab_focus_without_selecting();
        entry.set_position(2);
        let user = User::at(&ui.gtk_window(window));
        user.press(LEFT);
        user.type_text("b");
        wait_until("the letter", || {
            ui.value(input, PropertyId::Value) == text("abc")
        });
        ui.settle();
        assert_eq!(entry.position(), 2);
    });
}

/// Has a text input rewrite what is typed into it, starting with a value and
/// the caret at a position. Gives the text and the caret after the keys.
fn typed_into(value: &str, caret: i32, keys: &str, rewrite: fn(&str) -> String) -> (String, i32) {
    let ui = Ui::new();
    let (window, column) = form(&ui);
    let input = ui.add(
        column,
        WidgetKind::TextInput,
        &[(PropertyId::Value, text(value))],
    );
    let handled = Rc::new(Cell::new(0));
    let count = Rc::clone(&handled);
    let app = ui.app.downgrade();
    ui.app
        .set_handler(input, EventKind::Change, move |event| {
            let Some(Value::String(typed)) = &event.value else {
                return;
            };
            let app = app.upgrade().unwrap();
            app.set(event.node, PropertyId::Value, text(&rewrite(typed)))
                .unwrap();
            count.set(count.get() + 1);
        })
        .unwrap();
    ui.settle();
    let entry: gtk4::Entry = ui.widget(input);
    entry.grab_focus_without_selecting();
    entry.set_position(caret);
    let user = User::at(&ui.gtk_window(window));
    for (done, key) in keys.chars().enumerate() {
        user.press(u32::from(key));
        wait_until("the handler", || handled.get() > done);
        ui.settle();
    }
    assert_eq!(ui.value(input, PropertyId::Value), text(&entry.text()));
    (entry.text().into(), entry.position())
}

fn result(text: &str, caret: i32) -> (String, i32) {
    (text.to_owned(), caret)
}

#[test]
fn typing_goes_on_where_it_was_after_a_handler_rewrites_in_capitals() {
    gtk_test(|| {
        let capitals = str::to_uppercase;
        assert_eq!(typed_into("", 0, "abc", capitals), result("ABC", 3));
        assert_eq!(typed_into("XY", 1, "ab", capitals), result("XABY", 3));
        // Characters, not bytes.
        assert_eq!(typed_into("é", 1, "ab", capitals), result("ÉAB", 3));
    });
}

#[test]
fn typing_goes_on_where_it_was_after_a_handler_filters() {
    gtk_test(|| {
        let digits = |typed: &str| typed.chars().filter(char::is_ascii_digit).collect();
        assert_eq!(typed_into("12", 2, "x3", digits), result("123", 3));
        // The caret keeps its distance from the start, also where what was
        // before it is gone.
        assert_eq!(typed_into("12345", 2, "x6", digits), result("123645", 4));
    });
}

#[test]
fn typing_goes_on_where_it_was_after_a_handler_formats() {
    gtk_test(|| {
        let thousands = |typed: &str| {
            let digits: Vec<char> = typed.chars().filter(char::is_ascii_digit).collect();
            let mut grouped = String::new();
            for (index, digit) in digits.iter().enumerate() {
                if index > 0 && (digits.len() - index).is_multiple_of(3) {
                    grouped.push(',');
                }
                grouped.push(*digit);
            }
            grouped
        };
        assert_eq!(typed_into("123", 3, "45", thousands), result("12,345", 6));
        assert_eq!(typed_into("134", 1, "2", thousands), result("1,234", 2));
    });
}

/// Does what Ctrl+V does in the entry with this text in the clipboard.
fn paste(entry: &gtk4::Entry, clipboard: &str) {
    entry.clipboard().set_text(clipboard);
    let delegate = entry.delegate().unwrap();
    delegate.emit_by_name::<()>("paste-clipboard", &[]);
}

/// A TextInput has one line. GTK would hold and show a line break, so the
/// entry gets the value the core has.
#[test]
fn a_text_input_holds_no_line_breaks() {
    gtk_test(|| {
        let ui = Ui::new();
        let (_, column) = form(&ui);
        let input = ui.add(
            column,
            WidgetKind::TextInput,
            &[
                (PropertyId::Value, text("a\r\nb")),
                (PropertyId::Placeholder, text("c\nd\r")),
            ],
        );
        ui.listen(input, EventKind::Change);
        ui.settle();
        let entry: gtk4::Entry = ui.widget(input);
        assert_eq!(entry.text(), "ab");
        assert_eq!(entry.placeholder_text().as_deref(), Some("cd"));
        let changed = |value| [(input, EventKind::Change, Some(text(value)))];

        // The user pastes at the end.
        entry.grab_focus_without_selecting();
        entry.set_position(2);
        paste(&entry, "x\ny");
        wait_until("the paste", || entry.text() == "abxy");
        ui.settle();
        assert_eq!(ui.take_events(), changed("abxy"));
        assert_eq!(entry.position(), 4);

        // Line breaks alone change nothing, but leave the entry as well.
        let edits = Rc::new(Cell::new(0));
        let count = Rc::clone(&edits);
        entry.connect_changed(move |_| count.set(count.get() + 1));
        paste(&entry, "\r\n");
        wait_until("the paste", || edits.get() > 0);
        ui.settle();
        assert_eq!(ui.take_events(), []);
        assert_eq!(entry.text(), "abxy");

        let action = Action::SetValue(text("e\nf"));
        ui.app.perform(input, &action).unwrap();
        ui.settle();
        assert_eq!(ui.take_events(), changed("ef"));
        assert_eq!(ui.value(input, PropertyId::Value), text("ef"));
        assert_eq!(entry.text(), "ef");
    });
}

/// The buffer of GTK holds 65,535 bytes. A TextInput holds what it is given, as on the
/// other platforms.
#[test]
fn a_text_input_holds_a_long_text() {
    gtk_test(|| {
        let ui = Ui::new();
        let (window, column) = form(&ui);
        let input = ui.add(column, WidgetKind::TextInput, &[]);
        ui.listen(input, EventKind::Change);
        // Two bytes for a letter, so that bytes and characters differ.
        let long = "\u{e9}".repeat(40_000);
        ui.set(input, PropertyId::Value, long.as_str());
        ui.settle();
        let entry: gtk4::Entry = ui.widget(input);
        assert_eq!(entry.text().len(), long.len());
        assert_eq!(ui.value(input, PropertyId::Value), text(&long));

        entry.grab_focus_without_selecting();
        entry.set_position(-1);
        let user = User::at(&ui.gtk_window(window));
        user.type_text("Z");
        wait_until("the letter", || entry.text().ends_with('Z'));
        ui.settle();
        let typed = format!("{long}Z");
        assert_eq!(
            ui.take_events(),
            [(input, EventKind::Change, Some(text(&typed)))]
        );
        assert_eq!(entry.text(), typed.as_str());

        // What is pasted is kept as well.
        ui.set(input, PropertyId::Value, "");
        ui.settle();
        paste(&entry, &long);
        wait_until("the paste", || !entry.text().is_empty());
        ui.settle();
        assert_eq!(entry.text().len(), long.len());
        assert_eq!(ui.value(input, PropertyId::Value), text(&long));
    });
}

#[test]
fn typing_goes_on_behind_a_paste_that_had_line_breaks() {
    gtk_test(|| {
        let ui = Ui::new();
        let (window, column) = form(&ui);
        let input = ui.add(column, WidgetKind::TextInput, &[]);
        ui.settle();
        let entry: gtk4::Entry = ui.widget(input);
        entry.grab_focus_without_selecting();
        let user = User::at(&ui.gtk_window(window));
        let edits = Rc::new(Cell::new(0));
        let count = Rc::clone(&edits);
        entry.connect_changed(move |_| count.set(count.get() + 1));
        // What is pasted between "a" and "bcdef", and what typing gives then.
        let cases = [
            ("x\n", "axZbcdef"),
            ("\n", "aZbcdef"),
            ("x\r\ny", "axyZbcdef"),
        ];
        for (clipboard, expected) in cases {
            ui.set(input, PropertyId::Value, "abcdef");
            ui.settle();
            entry.set_position(1);
            edits.set(0);
            paste(&entry, clipboard);
            wait_until("the paste", || edits.get() > 0);
            ui.settle();
            user.type_text("Z");
            wait_until("the letter", || entry.text().contains('Z'));
            ui.settle();
            assert_eq!(entry.text(), expected, "{clipboard:?}");
        }
    });
}

#[test]
fn a_new_value_keeps_the_caret_and_drops_the_selection() {
    gtk_test(|| {
        let ui = Ui::new();
        let (_, column) = form(&ui);
        let input = ui.add(column, WidgetKind::TextInput, &[]);
        ui.settle();
        let entry: gtk4::Entry = ui.widget(input);
        // The old value, the selection from its anchor to the caret, the new
        // value and where the caret is then.
        let cases = [
            ("abcdef", (6, 6), "ab", 2),
            ("ééé", (3, 3), "éééééé", 6),
            ("abcdef", (2, 2), "xyzxyzxyz", 2),
            ("abcdef", (4, 4), "ab", 2),
            ("abcdef", (1, 4), "ABCDEFGH", 4),
            ("abcdef", (1, 6), "ABCDEFGH", 8),
        ];
        for (old, (anchor, caret), new, expected) in cases {
            ui.set(input, PropertyId::Value, old);
            ui.settle();
            entry.select_region(anchor, caret);
            ui.set(input, PropertyId::Value, new);
            ui.settle();
            let case = (old, anchor, caret, new);
            assert_eq!(entry.position(), expected, "{case:?}");
            assert_eq!(entry.selection_bounds(), None, "{case:?}");
        }
    });
}

/// The steps before a value of the application were about another text.
#[test]
fn undo_ends_at_a_value_of_the_application() {
    gtk_test(|| {
        let ui = Ui::new();
        let (window, column) = form(&ui);
        let input = ui.add(column, WidgetKind::TextInput, &[]);
        ui.settle();
        let entry: gtk4::Entry = ui.widget(input);
        entry.grab_focus_without_selecting();
        let user = User::at(&ui.gtk_window(window));
        let wait_for = |value: &str| {
            wait_until("the text", || {
                ui.value(input, PropertyId::Value) == text(value)
            });
            ui.settle();
            assert_eq!(entry.text(), value);
        };
        user.type_text("ab");
        wait_for("ab");
        for value in ["abc", "other", ""] {
            ui.set(input, PropertyId::Value, value);
            ui.settle();
            user.chord(&[CONTROL], u32::from('z'));
            // It has arrived when this has, and is one step of its own.
            user.type_text("d");
            wait_for(&format!("{value}d"));
            user.chord(&[CONTROL], u32::from('z'));
            wait_for(value);
        }
    });
}

#[test]
fn input_that_a_change_to_the_control_itself_causes_is_pushed_afterwards() {
    gtk_test(|| {
        let ui = Ui::new();
        let (_, column) = form(&ui);
        let row = ui.add(column, WidgetKind::Row, &[]);
        // An input method commits its text when the control is hidden,
        // disabled, loses the focus, is taken off the screen or has its caret
        // moved.
        let names = [
            "hidden",
            "disabled",
            "unfocused",
            "moved",
            "removed",
            "rewritten",
        ];
        let cases = names.map(|case| {
            let input = ui.add(
                column,
                WidgetKind::TextInput,
                &[(PropertyId::Value, text(case))],
            );
            ui.listen(input, EventKind::Change);
            (case, input)
        });
        ui.settle();
        for (case, input) in cases {
            let entry: gtk4::Entry = ui.widget(input);
            let is_done = Cell::new(false);
            let commit = move |entry: &gtk4::Entry| {
                if !is_done.replace(true) {
                    entry.insert_text(" committed", &mut -1);
                }
            };
            match case {
                "hidden" => {
                    entry.connect_visible_notify(commit);
                    ui.set(input, PropertyId::Visible, false);
                }
                "disabled" => {
                    entry.connect_sensitive_notify(commit);
                    ui.set(input, PropertyId::Enabled, false);
                }
                "unfocused" => {
                    let focus = gtk4::EventControllerFocus::new();
                    let weak = entry.downgrade();
                    focus.connect_leave(move |_| commit(&weak.upgrade().unwrap()));
                    entry.add_controller(focus);
                    assert!(entry.grab_focus());
                    ui.set(input, PropertyId::Enabled, false);
                }
                "rewritten" => {
                    // Once the caret is behind the new value of five letters.
                    entry.connect_cursor_position_notify(move |entry| {
                        if entry.position() == 5 {
                            commit(entry);
                        }
                    });
                    ui.set(input, PropertyId::Value, "newer");
                }
                "moved" => {
                    entry.connect_unmap(commit);
                    ui.app.insert(row, input, 0).unwrap();
                }
                _ => {
                    entry.connect_unmap(commit);
                    ui.app.detach(input).unwrap();
                }
            }
            ui.settle();
            let written = if case == "rewritten" { "newer" } else { case };
            let committed = format!("{written} committed");
            let expected = text(&committed);
            assert_eq!(entry.text(), committed, "{case}");
            assert_eq!(
                ui.take_events(),
                [(input, EventKind::Change, Some(expected.clone()))],
                "{case}"
            );
            assert_eq!(ui.value(input, PropertyId::Value), expected, "{case}");
        }
    });
}

#[test]
fn a_text_with_the_focus_can_be_disabled_and_typed_into_again() {
    gtk_test(|| {
        let ui = Ui::new();
        let (window, column) = form(&ui);
        let row = ui.add(column, WidgetKind::Row, &[]);
        let input = ui.add(row, WidgetKind::TextInput, &[]);
        let other = ui.add(column, WidgetKind::Button, &[]);
        ui.settle();
        let entry: gtk4::Entry = ui.widget(input);
        let gtk_window = ui.gtk_window(window);
        let focus = || gtk4::prelude::GtkWindowExt::focus(&gtk_window);
        let user = User::at(&gtk_window);

        // What does not contain the focus leaves it where it is.
        assert!(entry.grab_focus_without_selecting());
        let before = focus();
        ui.set(other, PropertyId::Enabled, false);
        ui.settle();
        assert_eq!(focus(), before);

        // The input itself, and a container of it.
        for (disabled, typed) in [(input, "a"), (row, "ab")] {
            let app = ui.app.downgrade();
            ui.app
                .set_handler(input, EventKind::Submit, move |_| {
                    let app = app.upgrade().unwrap();
                    app.set(disabled, PropertyId::Enabled, false).unwrap();
                })
                .unwrap();
            assert!(entry.grab_focus_without_selecting());
            entry.set_position(-1);
            user.type_text(&typed[typed.len() - 1..]);
            user.press(RETURN);
            wait_until("the handler", || {
                ui.value(disabled, PropertyId::Enabled) == false.into()
            });
            ui.settle();
            assert_eq!(focus(), None);
            assert_eq!(ui.value(input, PropertyId::Value), text(typed));
            ui.set(disabled, PropertyId::Enabled, true);
            ui.settle();
        }
        assert!(entry.grab_focus_without_selecting());
        entry.set_position(-1);
        user.type_text("c");
        wait_until("the letter", || {
            ui.value(input, PropertyId::Value) == text("abc")
        });
    });
}

#[test]
fn a_preedit_survives_changes_around_it() {
    gtk_test(|| {
        let ui = Ui::new();
        let (window, column) = form(&ui);
        let label = ui.add(column, WidgetKind::Label, &[]);
        let input = ui.add(
            column,
            WidgetKind::TextInput,
            &[(PropertyId::Value, text("x"))],
        );
        ui.settle();
        let entry: gtk4::Entry = ui.widget(input);
        entry.grab_focus_without_selecting();
        entry.set_position(1);
        let inner = entry.delegate().and_downcast::<gtk4::Text>().unwrap();
        let preedit = Rc::new(RefCell::new(String::new()));
        let seen = Rc::clone(&preedit);
        inner.connect_preedit_changed(move |_, now| *seen.borrow_mut() = now.to_owned());
        let user = User::at(&ui.gtk_window(window));
        user.press(DEAD_ACUTE);
        wait_until("the composition", || !preedit.borrow().is_empty());

        ui.set(label, PropertyId::Text, "a line that pushes the input down");
        ui.set(input, PropertyId::Placeholder, "hint");
        ui.set(input, PropertyId::AccessibleLabel, "Word");
        ui.settle();
        ui.resize(window, 500, 300);
        wait_until("the new size", || ui.content_size(window)[0] == 500);
        ui.settle();
        assert!(!preedit.borrow().is_empty(), "the composition is gone");
        user.type_text("e");
        wait_until("the composed letter", || {
            ui.value(input, PropertyId::Value) == text("xé")
        });
    });
}

#[test]
fn input_during_a_call_of_the_core_is_pushed_afterwards() {
    gtk_test(|| {
        let ui = Ui::new();
        let (_, column) = form(&ui);
        let label = ui.add(column, WidgetKind::Label, &[]);
        let button = ui.add(column, WidgetKind::Button, &[]);
        let input = ui.add(column, WidgetKind::TextInput, &[]);
        ui.listen(button, EventKind::Click);
        ui.listen(input, EventKind::Change);
        ui.settle();
        // The user acts while `apply` writes the label.
        let button_widget: gtk4::Button = ui.widget(button);
        let entry: gtk4::Entry = ui.widget(input);
        ui.widget::<gtk4::Label>(label)
            .connect_label_notify(move |_| {
                button_widget.emit_clicked();
                entry.set_text("typed");
            });
        ui.set(label, PropertyId::Text, "now");
        ui.settle();
        assert_eq!(
            ui.take_events(),
            [
                (button, EventKind::Click, None),
                // The content the control has by then, once.
                (input, EventKind::Change, Some(text("typed"))),
            ]
        );
    });
}

#[test]
fn tab_follows_the_tree_and_not_the_positions() {
    gtk_test(|| {
        let ui = Ui::new();
        let (window, column) = form(&ui);
        let row = ui.add(column, WidgetKind::Row, &[]);
        let left = ui.add(row, WidgetKind::Column, &[]);
        let right = ui.add(row, WidgetKind::Column, &[]);
        let button = |parent, name| {
            ui.add(
                parent,
                WidgetKind::Button,
                &[(PropertyId::Text, text(name))],
            )
        };
        let a = button(left, "a");
        let b = button(left, "b");
        let c = ui.add(
            right,
            WidgetKind::TextInput,
            &[(PropertyId::Width, px(100.0))],
        );
        let d = ui.add(
            right,
            WidgetKind::Checkbox,
            &[(PropertyId::Text, text("d"))],
        );
        ui.settle();
        // Inserted last, first in the tree.
        let first = ui.app.create(WidgetKind::Button).unwrap();
        ui.app.insert(left, first, 0).unwrap();
        ui.settle();
        let user = User::at(&ui.gtk_window(window));
        let focused = |node: NodeId| ui.app.observe(node).unwrap().unwrap().focused;
        ui.app.perform(first, &Action::Focus).unwrap();
        for node in [a, b, c, d, first] {
            user.press(TAB);
            wait_until("the next control", || focused(node));
        }
        for node in [d, c, b] {
            user.shift_press(TAB);
            wait_until("the previous control", || focused(node));
        }
    });
}

#[test]
fn tab_goes_along_a_row_even_where_the_next_control_is_higher() {
    gtk_test(|| {
        let ui = Ui::new();
        let (window, column) = form(&ui);
        let row = ui.add(column, WidgetKind::Row, &[(PropertyId::Height, px(200.0))]);
        let button = |align: AlignSelf| {
            let properties = [(PropertyId::AlignSelf, align.into())];
            ui.add(row, WidgetKind::Button, &properties)
        };
        // GTK's own order goes from the top down.
        let low = button(AlignSelf::End);
        let high = button(AlignSelf::Start);
        button(AlignSelf::End);
        ui.settle();
        let user = User::at(&ui.gtk_window(window));
        let focused = |node: NodeId| ui.app.observe(node).unwrap().unwrap().focused;
        ui.app.perform(low, &Action::Focus).unwrap();
        user.press(TAB);
        wait_until("the next control", || focused(high));
    });
}

#[test]
fn hidden_and_disabled_containers_cover_their_controls() {
    gtk_test(|| {
        let ui = Ui::new();
        let (window, column) = form(&ui);
        let group = ui.add(column, WidgetKind::Column, &[]);
        let button = ui.add(group, WidgetKind::Button, &[(PropertyId::Text, text("In"))]);
        let after = ui.add(
            column,
            WidgetKind::Button,
            &[(PropertyId::Text, text("After"))],
        );
        ui.listen(button, EventKind::Click);
        ui.listen(after, EventKind::Click);
        ui.set(group, PropertyId::Enabled, false);
        ui.settle();
        let widget: gtk4::Button = ui.widget(button);
        assert!(!widget.is_sensitive());
        assert_eq!(
            ui.app.perform(button, &Action::Click),
            Err(ActionError::Disabled)
        );
        let gtk = ui.gtk_window(window);
        let user = User::at(&gtk);
        user.click(&gtk, &widget);
        user.click(&gtk, &ui.widget::<gtk4::Button>(after));
        wait_until("the second click", || !ui.events.borrow().is_empty());
        assert_eq!(ui.take_events(), [(after, EventKind::Click, None)]);

        ui.set(group, PropertyId::Enabled, true);
        ui.set(group, PropertyId::Visible, false);
        ui.settle();
        assert!(!widget.is_mapped());
        assert_eq!(ui.app.observe(button).unwrap(), None);
        assert_eq!(ui.place(window, after)[1], 0.0);
        ui.set(group, PropertyId::Visible, true);
        ui.settle();
        ui.assert_placed(window, &[button, after]);
        assert!(ui.place(window, button)[3] > 0.0);
    });
}

#[test]
fn actions_go_through_the_controls() {
    gtk_test(|| {
        let ui = Ui::new();
        let (window, column) = form(&ui);
        let label = ui.add(column, WidgetKind::Label, &[]);
        let button = ui.add(column, WidgetKind::Button, &[]);
        let check = ui.add(column, WidgetKind::Checkbox, &[]);
        let input = ui.add(
            column,
            WidgetKind::TextInput,
            &[(PropertyId::Value, text("old"))],
        );
        ui.listen(button, EventKind::Click);
        ui.listen(check, EventKind::Change);
        ui.listen(input, EventKind::Change);
        ui.listen(input, EventKind::Submit);
        ui.listen(window, EventKind::CloseRequested);
        ui.settle();
        let perform = |node, action| {
            ui.app.perform(node, &action).unwrap();
            ui.settle();
            ui.take_events()
        };
        let changed = |node, value: Value| vec![(node, EventKind::Change, Some(value))];

        assert_eq!(
            perform(button, Action::Click),
            [(button, EventKind::Click, None)]
        );
        assert_eq!(perform(check, Action::Click), changed(check, true.into()));
        assert_eq!(perform(check, Action::Toggle), changed(check, false.into()));
        assert!(!ui.widget::<gtk4::CheckButton>(check).is_active());
        let new = Action::SetValue(text("new"));
        assert_eq!(perform(input, new.clone()), changed(input, text("new")));
        assert_eq!(ui.widget::<gtk4::Entry>(input).text(), "new");
        assert_eq!(perform(input, new), []);
        assert_eq!(
            perform(input, Action::Submit),
            [(input, EventKind::Submit, None)]
        );
        assert_eq!(perform(input, Action::Focus), []);
        assert!(ui.app.observe(input).unwrap().unwrap().focused);
        assert_eq!(
            perform(window, Action::Close),
            [(window, EventKind::CloseRequested, None)]
        );
        assert!(ui.gtk_window(window).is_visible(), "it stays open");
        assert_eq!(
            ui.app.perform(label, &Action::Click),
            Err(ActionError::Unsupported)
        );
        assert!(matches!(
            ui.app.perform(input, &Action::SetValue(true.into())),
            Err(ActionError::Failed(_))
        ));
    });
}

#[test]
fn the_close_button_asks_and_leaves_the_window_open() {
    gtk_test(|| {
        let ui = Ui::new();
        let (window, _) = form(&ui);
        ui.listen(window, EventKind::CloseRequested);
        ui.settle();
        let gtk = ui.gtk_window(window);
        let user = User::at(&gtk);
        user.close(&gtk);
        wait_until("the request", || !ui.events.borrow().is_empty());
        ui.settle();
        assert!(gtk.is_visible());
        assert_eq!(ui.app.roots(), [window]);

        ui.app
            .remove_handler(window, EventKind::CloseRequested)
            .unwrap();
        user.close(&gtk);
        wait_until("the end", || ui.app.is_finished());
        assert!(!gtk.is_visible());
    });
}
