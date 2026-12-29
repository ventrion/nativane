//! The TextArea: what the user types, what the application writes, where it stays
//! scrolled to, its keys and its size.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::prelude::*;
use nativane_core::{Action, EventKind, NodeId, PropertyId, Value, WidgetKind};

use crate::support::{Ui, gtk_test, key_presses, px, text, wait_until};
use crate::x11::{
    CONTROL, DEAD_ACUTE, DOWN, END, ESCAPE, F7, HOME, LEFT, PAGE_DOWN, RETURN, SHIFT, TAB, UP, User,
};

/// A window with a title, which the simulated user needs, a column and a TextArea.
struct Scene {
    ui: Ui,
    window: NodeId,
    column: NodeId,
    area: NodeId,
}

fn view_of(ui: &Ui, area: NodeId) -> gtk4::TextView {
    let area: gtk4::Widget = ui.widget(area);
    let scrolled = area.first_child().and_downcast::<gtk4::ScrolledWindow>();
    scrolled.unwrap().child().and_downcast().unwrap()
}

impl Scene {
    fn new(value: &str) -> Scene {
        let ui = Ui::new();
        let window = ui.window(300.0, 300.0);
        ui.set(window, PropertyId::Title, "Notes");
        let column = ui.add(window, WidgetKind::Column, &[]);
        let area = ui.add(
            column,
            WidgetKind::TextArea,
            &[(PropertyId::Value, text(value))],
        );
        ui.listen(area, EventKind::Change);
        ui.settle();
        Scene {
            ui,
            window,
            column,
            area,
        }
    }

    fn view(&self) -> gtk4::TextView {
        view_of(&self.ui, self.area)
    }

    fn shown(&self) -> String {
        let buffer = self.view().buffer();
        let (start, end) = buffer.bounds();
        buffer.text(&start, &end, true).into()
    }

    fn put_caret(&self, at: i32) {
        self.view().grab_focus();
        let buffer = self.view().buffer();
        buffer.place_cursor(&buffer.iter_at_offset(at));
    }

    fn caret(&self) -> i32 {
        self.view().buffer().cursor_position()
    }

    fn place(&self) -> f64 {
        self.view().vadjustment().unwrap().value()
    }

    fn write(&self, value: &str) {
        self.ui.set(self.area, PropertyId::Value, value);
        self.ui.settle();
        assert_eq!(self.shown(), value);
    }

    /// The values of the changes that were heard of.
    fn changes(&self) -> Vec<String> {
        let events = self.ui.take_events().into_iter();
        let values = events.map(|(_, _, value)| match value {
            Some(Value::String(text)) => text,
            other => panic!("{other:?}"),
        });
        values.collect()
    }

    fn user(&self) -> User {
        User::at(&self.ui.gtk_window(self.window))
    }

    fn wait_for(&self, value: &str) {
        wait_until("the text", || {
            self.ui.value(self.area, PropertyId::Value) == text(value)
        });
        self.ui.settle();
        assert_eq!(self.shown(), value);
    }
}

fn lines(count: usize) -> String {
    (0..count).map(|line| format!("line {line}\n")).collect()
}

#[test]
fn typing_and_enter_make_lines_and_each_is_one_change() {
    gtk_test(|| {
        let scene = Scene::new("");
        scene.put_caret(0);
        let user = scene.user();
        user.type_text("a");
        user.press(RETURN);
        user.type_text("b");
        scene.wait_for("a\nb");
        assert_eq!(scene.changes(), ["a", "a\n", "a\nb"]);

        // Typed over a selection, which GTK takes out first, and says so.
        let buffer = scene.view().buffer();
        buffer.select_range(&buffer.start_iter(), &buffer.end_iter());
        user.type_text("c");
        scene.wait_for("c");
        assert_eq!(scene.changes(), ["c"]);
        user.chord(&[CONTROL], u32::from('z'));
        user.chord(&[CONTROL], u32::from('z'));
        scene.wait_for("a\nb");
    });
}

/// The core makes `\n` of what is pasted, and the caret stays behind it.
#[test]
fn a_paste_has_line_feeds_alone() {
    gtk_test(|| {
        let scene = Scene::new("xy");
        let user = scene.user();
        scene.put_caret(1);
        scene.view().clipboard().set_text("a\r\nb\rc\nd");
        scene.view().emit_by_name::<()>("paste-clipboard", &[]);
        wait_until("the paste", || scene.shown().len() > 2);
        scene.ui.settle();
        scene.wait_for("xa\nb\nc\ndy");
        assert_eq!(scene.changes(), ["xa\nb\nc\ndy"]);
        assert_eq!(scene.caret(), 8);
        user.type_text("e");
        scene.wait_for("xa\nb\nc\ndey");
    });
}

#[test]
fn a_value_of_the_application_keeps_the_caret_and_is_not_reported() {
    gtk_test(|| {
        let scene = Scene::new("one\ntwo");
        scene.put_caret(5);
        let buffer = scene.view().buffer();
        buffer.select_range(&buffer.iter_at_offset(5), &buffer.iter_at_offset(2));
        // The same: not even the selection goes.
        scene.ui.set(scene.area, PropertyId::Value, "one\r\ntwo");
        scene.ui.settle();
        assert_eq!(
            buffer
                .selection_bounds()
                .map(|(a, b)| (a.offset(), b.offset())),
            Some((2, 5))
        );

        scene.write("zero\none\ntwo");
        assert_eq!((scene.caret(), buffer.has_selection()), (5, false));
        // At the end it stays at the end, and one past it goes there.
        scene.put_caret(12);
        scene.write("zero\none\ntwo\néa");
        assert_eq!(scene.caret(), 15);
        scene.put_caret(9);
        scene.write("ze");
        assert_eq!(scene.caret(), 2);
        assert_eq!(scene.changes(), Vec::<String>::new());
    });
}

/// The steps before a value of the application were about another text.
#[test]
fn undo_ends_at_a_value_of_the_application() {
    gtk_test(|| {
        let scene = Scene::new("");
        let user = scene.user();
        scene.view().grab_focus();
        user.type_text("ab");
        scene.wait_for("ab");
        scene.write("abc");
        user.chord(&[CONTROL], u32::from('z'));
        user.press(LEFT);
        wait_until("the caret", || scene.caret() < 3);
        assert_eq!(scene.shown(), "abc");
        // What the user does from here on can be.
        user.type_text("d");
        scene.wait_for("abdc");
        user.chord(&[CONTROL], u32::from('z'));
        scene.wait_for("abc");
    });
}

#[test]
fn it_stays_scrolled_where_it_was_when_the_application_writes() {
    gtk_test(|| {
        let scene = Scene::new(&lines(300));
        scene.put_caret(0);
        let down = scene.view().vadjustment().unwrap();
        let start = scene.view().buffer().start_iter();
        let line_height = f64::from(scene.view().iter_location(&start).height());
        wait_until("the lines", || down.upper() >= 300.0 * line_height);
        down.set_value(1234.0);
        scene.ui.settle();
        let long = lines(300);
        // What is below the view, in it and above it differs, or nothing is as it was. With
        // lines above it, GTK is off by the margin of the text.
        for (value, moved, tolerance) in [
            (format!("{long}more\n"), 0.0, 0.5),
            (long.replace("line 74\n", "another 74\n"), 0.0, 0.5),
            (
                format!("first\nsecond\n{long}"),
                2.0 * line_height,
                line_height / 2.0,
            ),
            (long.to_uppercase(), 0.0, 0.5),
            (long.replace("line", "a new line"), 0.0, 0.5),
        ] {
            scene.write(&value);
            wait_until("the lines", || down.upper() >= 300.0 * line_height);
            scene.ui.settle();
            let off = (scene.place() - 1234.0 - moved).abs();
            assert!(off <= tolerance, "{off} off {:?}", &value[..10]);
            assert_eq!(scene.caret(), 0);
            scene.write(&long);
            wait_until("the lines", || down.upper() >= 300.0 * line_height);
            down.set_value(1234.0);
            scene.ui.settle();
        }
        // As far as there is still something there.
        scene.write("short");
        wait_until("the top", || scene.place() == 0.0);
    });
}

/// All of a line that begins above the view and is broken into many becomes another one.
#[test]
fn a_long_line_that_is_replaced_stays_scrolled() {
    gtk_test(|| {
        let scene = Scene::new(&"word ".repeat(1000));
        let down = scene.view().vadjustment().unwrap();
        wait_until("the lines", || down.upper() > 600.0);
        let height = down.upper();
        down.set_value(200.0);
        scene.ui.settle();
        scene.write(&"WORD ".repeat(1000));
        wait_until("the lines", || down.upper() >= height);
        scene.ui.settle();
        assert_eq!(scene.place(), 200.0);
    });
}

#[test]
fn a_composition_survives_changes_around_it_and_ends_with_a_new_value() {
    gtk_test(|| {
        let scene = Scene::new("x\n");
        scene.put_caret(2);
        let preedit = Rc::new(RefCell::new(String::new()));
        let seen = Rc::clone(&preedit);
        let view = scene.view();
        view.connect_preedit_changed(move |_, now| *seen.borrow_mut() = now.to_owned());
        let user = scene.user();
        user.press(DEAD_ACUTE);
        wait_until("the composition", || !preedit.borrow().is_empty());
        scene
            .ui
            .set(scene.area, PropertyId::AccessibleLabel, "Word");
        scene.ui.set(scene.area, PropertyId::Value, "x\r\n");
        scene.ui.set(scene.area, PropertyId::Height, px(150.0));
        scene.ui.settle();
        assert!(!preedit.borrow().is_empty(), "the composition is gone");
        user.type_text("e");
        scene.wait_for("x\né");
        assert_eq!(scene.changes(), ["x\né"]);

        // As in a TextInput the new value wins.
        user.press(DEAD_ACUTE);
        wait_until("the composition", || !preedit.borrow().is_empty());
        scene.write("new\n");
        assert_eq!(preedit.borrow().as_str(), "");
        user.type_text("e");
        scene.wait_for("new\ne");
    });
}

/// The Enter that ends a composition is not the item's that has the same keys.
#[test]
fn an_input_method_that_composes_keeps_enter() {
    gtk_test(|| {
        let scene = Scene::new("");
        let ui = &scene.ui;
        let menu = ui.add(scene.window, WidgetKind::Menu, &[]);
        let keys = [(PropertyId::Shortcut, text("Ctrl+Shift+Enter"))];
        let send = ui.add(menu, WidgetKind::MenuItem, &keys);
        ui.listen(send, EventKind::Click);
        ui.settle();
        scene.put_caret(0);
        let preedit = Rc::new(RefCell::new(String::new()));
        let seen = Rc::clone(&preedit);
        let view = scene.view();
        view.connect_preedit_changed(move |_, now| *seen.borrow_mut() = now.to_owned());
        let user = scene.user();
        // The number of a character, for as long as Ctrl and Shift are held.
        user.while_held(CONTROL, || {
            user.while_held(SHIFT, || {
                user.press(u32::from('u'));
                wait_until("the composition", || !preedit.borrow().is_empty());
                user.press(u32::from('e'));
                user.press(u32::from('9'));
                user.press(RETURN);
                scene.wait_for("é");
            });
        });
        assert_eq!(scene.changes(), ["é"]);
        user.chord(&[CONTROL, SHIFT], RETURN);
        wait_until("the item", || {
            !ui.app.is_turn_requested() && ui.take_events() == [(send, EventKind::Click, None)]
        });
        assert_eq!(scene.shown(), "é");
    });
}

/// Tab leaves it on both sides. Page Down, Home and End are the text's, and come before
/// a shortcut, as do all that move the caret.
#[test]
fn tab_leaves_it_and_the_keys_of_the_text_stay() {
    gtk_test(|| {
        let scene = Scene::new(&lines(100));
        let ui = &scene.ui;
        let after = ui.add(
            scene.column,
            WidgetKind::Button,
            &[(PropertyId::Text, text("After"))],
        );
        let menu = ui.add(
            scene.window,
            WidgetKind::Menu,
            &[(PropertyId::Text, text("Go"))],
        );
        let item = |keys: &str| {
            let set = [(PropertyId::Shortcut, text(keys))];
            let item = ui.add(menu, WidgetKind::MenuItem, &set);
            ui.listen(item, EventKind::Click);
            item
        };
        let taken = [
            "Ctrl+Home",
            "Ctrl+End",
            "Alt+PageDown",
            "Ctrl+PageDown",
            "Alt+Up",
        ];
        taken.into_iter().for_each(|keys| {
            item(keys);
        });
        let send = item("Ctrl+Enter");
        // GTK would hide the caret with it.
        let check = item("F7");
        scene.put_caret(0);
        ui.settle();
        let user = scene.user();
        user.press(PAGE_DOWN);
        wait_until("a page", || scene.caret() > 20);
        user.press(END);
        user.chord(&[CONTROL], HOME);
        wait_until("the start", || scene.caret() == 0);
        user.press(DOWN);
        user.press(END);
        wait_until("the end of the line", || scene.caret() == 13);
        user.chord(&[crate::x11::ALT], UP);
        user.chord(&[CONTROL], PAGE_DOWN);
        user.chord(&[CONTROL], END);
        wait_until("the end", || {
            scene.caret() == scene.view().buffer().char_count()
        });
        assert_eq!(ui.take_events(), []);
        user.chord(&[CONTROL], RETURN);
        wait_until("the item", || {
            !ui.app.is_turn_requested() && ui.take_events() == [(send, EventKind::Click, None)]
        });
        user.press(F7);
        wait_until("the item", || {
            !ui.app.is_turn_requested() && ui.take_events() == [(check, EventKind::Click, None)]
        });
        assert!(scene.view().is_cursor_visible());
        assert_eq!(scene.shown(), lines(100));

        let has_focus = |node| ui.gtk.widget(node).unwrap().has_focus();
        user.press(TAB);
        wait_until("the button", || has_focus(after));
        user.shift_press(TAB);
        wait_until("the text", || scene.view().has_focus());
        assert_eq!(scene.shown(), lines(100));
    });
}

#[test]
fn enter_in_a_dialog_is_a_new_line_and_escape_closes_it() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(300.0, 200.0);
        let dialog = ui.app.create(WidgetKind::Dialog).unwrap();
        ui.set(dialog, PropertyId::Title, "Notes");
        let column = ui.add(dialog, WidgetKind::Column, &[]);
        let area = ui.add(column, WidgetKind::TextArea, &[]);
        let save = ui.add(
            column,
            WidgetKind::Button,
            &[(PropertyId::Primary, true.into())],
        );
        ui.listen(save, EventKind::Click);
        ui.listen(dialog, EventKind::Closed);
        ui.app.open(dialog, window).unwrap();
        ui.settle();
        let view = view_of(&ui, area);
        view.grab_focus();
        let user = User::at(&ui.gtk_window(dialog));
        // One that is held down goes on, as any key that types.
        user.press(RETURN);
        user.press(RETURN);
        wait_until("two lines", || {
            ui.value(area, PropertyId::Value) == text("\n\n")
        });
        assert_eq!(ui.take_events(), []);
        user.press(ESCAPE);
        wait_until("the end", || {
            ui.take_events() == [(dialog, EventKind::Closed, None)]
        });
    });
}

#[test]
fn it_has_the_size_of_four_lines_and_then_that_of_its_frame() {
    gtk_test(|| {
        let scene = Scene::new("");
        let ui = &scene.ui;
        let input = ui.add(scene.column, WidgetKind::TextInput, &[]);
        ui.settle();
        let [_, _, width, height] = ui.place(scene.window, scene.area);
        assert_eq!(width, ui.place(scene.window, input)[2]);
        // Four lines are in view, and no fifth.
        let shows = |count: usize| {
            scene.write(&"x\n".repeat(count - 1));
            let down = scene.view().vadjustment().unwrap();
            down.upper() <= down.page_size()
        };
        assert!(shows(4));
        assert!(!shows(5));
        scene.write(&lines(200));
        ui.set(scene.area, PropertyId::Wrap, false);
        ui.settle();
        let place = ui.place(scene.window, scene.area);
        assert_eq!([place[2], place[3]], [width, height]);
        ui.assert_placed(scene.window, &[scene.area, input]);

        // Lower than a line, narrower than a letter and nothing at all.
        for (width, height) in [
            (200.0, 10.0),
            (200.0, 3.0),
            (4.0, 60.0),
            (0.0, 0.0),
            (250.0, 150.0),
        ] {
            ui.set(scene.area, PropertyId::Width, px(width));
            ui.set(scene.area, PropertyId::Height, px(height));
            ui.settle();
            ui.assert_placed(scene.window, &[scene.area, input]);
            let area: gtk4::Widget = ui.widget(scene.area);
            assert_eq!((area.width(), area.height()), (width as i32, height as i32));
            assert_eq!(area.overflow(), gtk4::Overflow::Hidden);
        }
    });
}

#[test]
fn a_long_line_wraps_or_scrolls_sideways() {
    gtk_test(|| {
        let scene = Scene::new(&"word ".repeat(60));
        let across = scene.view().hadjustment().unwrap();
        let is_wide = || across.upper() > across.page_size() + 100.0;
        assert!(!is_wide());
        scene.ui.set(scene.area, PropertyId::Wrap, false);
        scene.ui.settle();
        wait_until("one line", is_wide);
        // Also a word that is longer than the line is broken.
        scene.write(&"word".repeat(60));
        scene.ui.set(scene.area, PropertyId::Wrap, true);
        scene.ui.settle();
        wait_until("several lines", || !is_wide());
    });
}

/// At its end the wheel is not for the view around it, but it is where there is nothing
/// to scroll, and where the TextArea is disabled, which GTK then passes over.
#[test]
fn the_wheel_scrolls_the_text_and_else_the_view_around_it() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(300.0, 200.0);
        ui.set(window, PropertyId::Title, "Notes");
        let outer = ui.add(window, WidgetKind::ScrollView, &[]);
        let column = ui.add(outer, WidgetKind::Column, &[]);
        let size = [
            (PropertyId::Width, px(280.0)),
            (PropertyId::Height, px(500.0)),
            (PropertyId::Value, text(&lines(200))),
        ];
        let area = ui.add(column, WidgetKind::TextArea, &size);
        let below = [(PropertyId::Height, px(300.0))];
        ui.add(column, WidgetKind::Button, &below);
        ui.settle();
        let around = ui.widget::<gtk4::ScrolledWindow>(outer).vadjustment();
        let inside = view_of(&ui, area).vadjustment().unwrap();
        wait_until("the lines", || inside.upper() > 2000.0);
        let turns = Rc::new(Cell::new(0));
        let wheel = gtk4::EventControllerScroll::new(gtk4::EventControllerScrollFlags::VERTICAL);
        wheel.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let turned = Rc::clone(&turns);
        wheel.connect_scroll(move |_, _, _| {
            turned.set(turned.get() + 1);
            gtk4::glib::Propagation::Proceed
        });
        ui.gtk_window(window).add_controller(wheel);
        let user = User::at(&ui.gtk_window(window));
        user.point(&ui.gtk_window(window), &ui.gtk_window(window));
        user.turn_wheel();
        wait_until("the text to scroll", || inside.value() > 0.0);
        let end = inside.upper() - inside.page_size();
        inside.set_value(end);
        ui.settle();
        turns.set(0);
        for _ in 0..3 {
            user.turn_wheel();
        }
        wait_until("the wheel", || turns.get() >= 3);
        ui.settle();
        assert_eq!((inside.value(), around.value()), (end, 0.0));

        ui.set(area, PropertyId::Enabled, false);
        ui.settle();
        user.turn_wheel();
        wait_until("the view to scroll", || around.value() > 0.0);
        assert_eq!(inside.value(), end);
        around.set_value(0.0);
        ui.set(area, PropertyId::Enabled, true);
        ui.set(area, PropertyId::Value, "short");
        ui.settle();
        user.turn_wheel();
        wait_until("the view to scroll", || around.value() > 0.0);
    });
}

#[test]
fn a_disabled_one_takes_neither_the_focus_nor_keys() {
    gtk_test(|| {
        let scene = Scene::new("a");
        let user = scene.user();
        let presses = key_presses(&scene.ui.gtk_window(scene.window));
        scene.put_caret(1);
        scene.ui.settle();
        scene.ui.set(scene.area, PropertyId::Enabled, false);
        scene.ui.settle();
        assert!(!scene.view().has_focus());
        assert!(scene.ui.app.perform(scene.area, &Action::Focus).is_err());
        let action = Action::SetValue(text("b"));
        assert!(scene.ui.app.perform(scene.area, &action).is_err());
        user.type_text("x");
        wait_until("the key", || presses.get() == 1);
        scene.ui.settle();
        assert_eq!(scene.shown(), "a");
        assert_eq!(scene.changes(), Vec::<String>::new());
    });
}

#[test]
fn an_action_writes_several_lines_and_is_one_change() {
    gtk_test(|| {
        let scene = Scene::new("old\ntext");
        let action = Action::SetValue(text("new\r\nold\ntext"));
        scene.ui.app.perform(scene.area, &action).unwrap();
        scene.wait_for("new\nold\ntext");
        assert_eq!(scene.changes(), ["new\nold\ntext"]);
        scene.ui.app.perform(scene.area, &Action::Focus).unwrap();
        scene.ui.settle();
        assert!(scene.view().has_focus());
        assert!(scene.ui.app.observe(scene.area).unwrap().unwrap().focused);
    });
}

#[test]
fn assistive_technology_is_told_its_name_and_that_it_has_lines() {
    gtk_test(|| {
        use gtk4::{AccessibleProperty, AccessibleRole};
        let scene = Scene::new("a\nb");
        let view = scene.view();
        assert_eq!(view.accessible_role(), AccessibleRole::TextBox);
        assert!(gtk4::test_accessible_has_property(
            &view,
            AccessibleProperty::MultiLine
        ));
        assert!(!gtk4::test_accessible_has_property(
            &view,
            AccessibleProperty::Label
        ));
        scene
            .ui
            .set(scene.area, PropertyId::AccessibleLabel, "Notes");
        scene
            .ui
            .set(scene.area, PropertyId::AccessibleDescription, "For you");
        scene.ui.settle();
        for property in [AccessibleProperty::Label, AccessibleProperty::Description] {
            assert!(gtk4::test_accessible_has_property(&view, property));
        }
    });
}
