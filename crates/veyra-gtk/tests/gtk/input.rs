//! What the user does, what the application does to controls, and the focus.

use std::cell::RefCell;
use std::rc::Rc;

use gtk4::prelude::*;
use veyra_core::{
    Action, ActionError, AlignSelf, EventKind, NodeId, Op, PropertyId, Value, WidgetKind,
};

use crate::support::{Ui, gtk_test, px, text, wait_until};
use crate::x11::{BACKSPACE, DEAD_ACUTE, LEFT, RETURN, TAB, User};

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
