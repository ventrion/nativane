//! Dialogs as windows of GTK: what has the keyboard, what is in front, and what
//! a key does.

use std::cell::Cell;
use std::rc::Rc;

use gtk4::glib;
use gtk4::prelude::*;
use nativane_core::{EventKind, NodeId, PropertyId, Value, WidgetKind};

use crate::support::{Ui, gtk_test, text, wait_until};
use crate::x11::{DOWN, ESCAPE, LEFT, RETURN, SPACE, User};

/// A window with a text input and a button.
struct Scene {
    ui: Ui,
    window: NodeId,
    input: NodeId,
    button: NodeId,
}

impl Scene {
    /// Not on the screen before the first [`Scene::settle`].
    fn new() -> Scene {
        let ui = Ui::new();
        let window = ui.window(300., 200.);
        ui.set(window, PropertyId::Title, "owner");
        let column = ui.add(window, WidgetKind::Column, &[]);
        let input = ui.add(column, WidgetKind::TextInput, &[]);
        let button = ui.add(
            column,
            WidgetKind::Button,
            &[(PropertyId::Text, text("below"))],
        );
        ui.listen(button, EventKind::Click);
        Scene {
            ui,
            window,
            input,
            button,
        }
    }

    /// An open Dialog with a Column, and the Column.
    fn dialog(&self, title: &str) -> (NodeId, NodeId) {
        let (dialog, column) = self.unopened(title);
        self.ui.app.open(dialog, self.window).unwrap();
        (dialog, column)
    }

    fn unopened(&self, title: &str) -> (NodeId, NodeId) {
        let dialog = self.ui.app.create(WidgetKind::Dialog).unwrap();
        self.ui.set(dialog, PropertyId::Title, title);
        let column = self.ui.add(dialog, WidgetKind::Column, &[]);
        (dialog, column)
    }

    fn button(&self, parent: NodeId, label: &str, is_primary: bool) -> NodeId {
        let set = [
            (PropertyId::Text, text(label)),
            (PropertyId::Primary, is_primary.into()),
        ];
        let button = self.ui.add(parent, WidgetKind::Button, &set);
        self.ui.listen(button, EventKind::Click);
        button
    }

    fn focused(&self, node: NodeId) -> bool {
        let observed = self.ui.app.observe(node).unwrap();
        observed.is_some_and(|observed| observed.focused)
    }

    fn is_shown(&self, node: NodeId) -> bool {
        self.ui.app.observe(node).unwrap().is_some()
    }

    fn clicked(&self) -> Vec<NodeId> {
        let events = self.ui.take_events().into_iter();
        let clicks = events.filter(|(_, kind, _)| *kind == EventKind::Click);
        clicks.map(|(node, ..)| node).collect()
    }

    /// Waits for a click on `node`, and finds no other event before it.
    #[track_caller]
    fn wait_for_click(&self, node: NodeId) {
        let mut events = Vec::new();
        wait_until("a click", || {
            events.extend(self.ui.take_events());
            !events.is_empty()
        });
        assert_eq!(events, [(node, EventKind::Click, None)]);
    }
}

#[test]
fn a_dialog_is_a_modal_window_over_its_owner() {
    gtk_test(|| {
        let scene = Scene::new();
        let other = scene.ui.window(100., 100.);
        let (dialog, column) = scene.dialog("New name");
        let save = scene.button(column, "Save", true);
        scene.ui.settle();
        let [window, over, other] = [scene.window, dialog, other].map(|n| scene.ui.gtk_window(n));
        assert!(over.is_visible() && over.is_modal());
        assert_eq!(over.transient_for(), Some(window.clone()));
        assert_eq!(over.title().as_deref(), Some("New name"));
        assert_eq!(over.accessible_role(), gtk4::AccessibleRole::Dialog);
        assert_eq!(over.group(), window.group());
        // A modal window blocks its group, so other windows are in another.
        assert_ne!(over.group(), other.group());

        let save: gtk4::Button = scene.ui.widget(save);
        assert!(save.has_css_class("suggested-action"));
        // The core finds the button that Enter presses, not GTK.
        assert_eq!(over.default_widget(), None);
        assert!(
            !scene
                .ui
                .widget::<gtk4::Button>(scene.button)
                .has_css_class("suggested-action")
        );
    });
}

#[test]
fn a_dialog_that_is_opened_before_its_owner_is_shown_comes_up_with_it() {
    gtk_test(|| {
        let scene = Scene::new();
        let (first, column) = scene.dialog("first");
        scene.button(column, "ok", false);
        let (second, over) = scene.unopened("second");
        let top = scene.button(over, "ok", false);
        scene.ui.app.open(second, first).unwrap();
        scene.ui.settle();
        assert!(scene.ui.gtk_window(first).is_visible());
        assert!(scene.ui.gtk_window(second).is_visible());
        assert!(scene.focused(top));
    });
}

#[test]
fn the_focus_goes_to_the_first_control_and_back() {
    gtk_test(|| {
        let scene = Scene::new();
        scene.ui.settle();
        scene.ui.app.focus(scene.input).unwrap();
        scene.ui.settle();
        assert!(scene.focused(scene.input));

        let (dialog, column) = scene.dialog("Delete");
        let cancel = scene.button(column, "Cancel", false);
        let delete = scene.button(column, "Delete", true);
        scene.ui.settle();
        assert!(scene.focused(delete) && !scene.focused(cancel));
        // Its window keeps it, and the keyboard does not reach it.
        assert!(!scene.focused(scene.input));
        scene.ui.app.close(dialog).unwrap();
        scene.ui.settle();
        assert!(scene.focused(scene.input));

        // A text input before the buttons takes the focus.
        let (_, column) = scene.dialog("Rename");
        let name = scene.ui.add(column, WidgetKind::TextInput, &[]);
        scene.button(column, "Rename", true);
        scene.ui.settle();
        assert!(scene.focused(name));

        // So does a widget of the application.
        let (_, column) = scene.dialog("Native");
        let host = scene.ui.add(column, WidgetKind::NativeHost, &[]);
        let entry = gtk4::Entry::new();
        nativane_gtk::attach(&scene.ui.app, host, &entry).unwrap();
        scene.button(column, "ok", true);
        scene.ui.settle();
        assert!(scene.focused(host));
    });
}

#[test]
fn enter_presses_the_primary_button_where_no_control_takes_it() {
    gtk_test(|| {
        let scene = Scene::new();
        let (dialog, column) = scene.dialog("keys");
        let checkbox = scene.ui.add(column, WidgetKind::Checkbox, &[]);
        let toggle = scene.ui.add(column, WidgetKind::Toggle, &[]);
        let slider = scene.ui.add(column, WidgetKind::Slider, &[]);
        let input = scene.ui.add(column, WidgetKind::TextInput, &[]);
        let cancel = scene.button(column, "Cancel", false);
        let ok = scene.button(column, "OK", true);
        for node in [checkbox, toggle, slider] {
            scene.ui.listen(node, EventKind::Change);
        }
        scene.ui.settle();
        let window = scene.ui.gtk_window(dialog);
        let user = User::at(&window);
        for node in [checkbox, toggle, slider, input] {
            scene.ui.app.focus(node).unwrap();
            scene.ui.settle();
            user.press(RETURN);
            scene.wait_for_click(ok);
        }
        // A click of GTK, not an edit, is all that came of it.
        assert_eq!(scene.ui.value(checkbox, PropertyId::Checked), false.into());
        assert_eq!(scene.ui.value(toggle, PropertyId::Checked), false.into());

        gtk4::prelude::GtkWindowExt::set_focus(&window, None::<&gtk4::Widget>);
        user.press(RETURN);
        scene.wait_for_click(ok);

        // A button presses itself.
        scene.ui.app.focus(cancel).unwrap();
        scene.ui.settle();
        user.press(RETURN);
        scene.wait_for_click(cancel);

        // With another key it is not Enter.
        scene.ui.app.focus(checkbox).unwrap();
        scene.ui.settle();
        let seen = presses(&window);
        user.shift_press(RETURN);
        // Shift, and Enter with it.
        wait_until("the keys", || seen.get() >= 2);
        scene.ui.settle();
        assert_eq!(scene.ui.take_events(), []);
        user.press(RETURN);
        scene.wait_for_click(ok);
    });
}

#[test]
fn a_select_keeps_enter_and_escape_while_its_list_is_open() {
    gtk_test(|| {
        let scene = Scene::new();
        let (dialog, column) = scene.dialog("choice");
        let options = Value::Strings(["A4", "Letter"].map(String::from).into());
        let set = [
            (PropertyId::Options, options),
            (PropertyId::Value, text("A4")),
        ];
        let select = scene.ui.add(column, WidgetKind::Select, &set);
        let ok = scene.button(column, "OK", true);
        scene.ui.listen(select, EventKind::Change);
        scene.ui.listen(dialog, EventKind::CloseRequested);
        scene.ui.settle();
        // The first control, which is one in the widget of the node.
        assert!(scene.focused(select));
        let user = User::at(&scene.ui.gtk_window(dialog));
        let is_open = || is_list_open(&scene.ui, select);

        // Closed, it takes neither.
        user.press(RETURN);
        scene.wait_for_click(ok);
        assert!(!is_open());
        let asked = [(dialog, EventKind::CloseRequested, None)];
        let next = || {
            let mut events = Vec::new();
            wait_until("an event", || {
                events.extend(scene.ui.take_events());
                !events.is_empty()
            });
            scene.ui.settle();
            events.extend(scene.ui.take_events());
            events
        };
        user.press(ESCAPE);
        assert_eq!(next(), asked);

        // Open, it takes both, and the next key goes to the Dialog again.
        user.press(SPACE);
        wait_until("the list", is_open);
        scene.ui.settle();
        user.press(ESCAPE);
        wait_until("the list to close", || !is_open());
        user.press(ESCAPE);
        assert_eq!(next(), asked);
        user.press(SPACE);
        wait_until("the list", is_open);
        scene.ui.settle();
        user.press(DOWN);
        user.press(RETURN);
        let choice = Some(Value::from("Letter"));
        assert_eq!(next(), [(select, EventKind::Change, choice)]);
        assert!(!is_open());
        user.press(RETURN);
        scene.wait_for_click(ok);
    });
}

fn is_list_open(ui: &Ui, select: NodeId) -> bool {
    let widget: gtk4::Widget = ui.widget(select);
    let button = widget.first_child().unwrap();
    let list: gtk4::Popover = button.last_child().unwrap().downcast().unwrap();
    list.is_visible()
}

#[test]
fn a_text_input_with_a_handler_keeps_enter() {
    gtk_test(|| {
        let scene = Scene::new();
        let (dialog, column) = scene.dialog("submit");
        let input = scene.ui.add(column, WidgetKind::TextInput, &[]);
        scene.ui.listen(input, EventKind::Submit);
        scene.button(column, "OK", true);
        scene.ui.settle();
        let user = User::at(&scene.ui.gtk_window(dialog));
        user.press(RETURN);
        let mut events = Vec::new();
        wait_until("the submit", || {
            events.extend(scene.ui.take_events());
            !events.is_empty()
        });
        assert_eq!(events, [(input, EventKind::Submit, None)]);
    });
}

/// How often the window has been told that a key is down.
fn presses(window: &gtk4::Window) -> Rc<Cell<usize>> {
    let count = Rc::new(Cell::new(0));
    let keys = gtk4::EventControllerKey::new();
    keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let counted = Rc::clone(&count);
    keys.connect_key_pressed(move |_, _, _, _| {
        counted.set(counted.get() + 1);
        glib::Propagation::Proceed
    });
    window.add_controller(keys);
    count
}

#[test]
fn a_key_that_is_held_down_counts_once() {
    gtk_test(|| {
        let scene = Scene::new();
        let column = scene.ui.app.parent(scene.button).unwrap().unwrap();
        let primary = scene.button(column, "primary", true);
        let checkbox = scene.ui.add(column, WidgetKind::Checkbox, &[]);
        scene.ui.listen(checkbox, EventKind::Change);
        scene.ui.settle();
        let window = scene.ui.gtk_window(scene.window);
        let user = User::at(&window);
        let seen = presses(&window);
        for node in [checkbox, scene.input] {
            scene.ui.app.focus(node).unwrap();
            scene.ui.settle();
            seen.set(0);
            user.hold(RETURN);
            wait_until("the key to repeat", || seen.get() >= 3);
            user.release(RETURN);
            // Once more, to have something to wait for after the repeats.
            user.press(SPACE);
            user.press(RETURN);
            let mut events = Vec::new();
            let clicks = |events: &[(NodeId, EventKind, Option<_>)]| {
                events.iter().filter(|e| e.0 == primary).count()
            };
            wait_until("the second click", || {
                events.extend(scene.ui.take_events());
                clicks(&events) >= 2
            });
            scene.ui.settle();
            events.extend(scene.ui.take_events());
            assert_eq!(clicks(&events), 2, "{node:?}");
        }
    });
}

#[test]
fn a_held_key_presses_no_button_again() {
    gtk_test(|| {
        let scene = Scene::new();
        scene.ui.settle();
        let window = scene.ui.gtk_window(scene.window);
        for key in [RETURN, SPACE] {
            // Held on a button, it presses once, though GTK would press it
            // again and again.
            let user = User::at(&window);
            scene.ui.app.focus(scene.button).unwrap();
            scene.ui.settle();
            let seen = presses(&window);
            user.hold(key);
            wait_until("the key to repeat for a while", || seen.get() >= 20);
            user.release(key);
            scene.ui.settle();
            assert_eq!(scene.clicked(), [scene.button], "{key:#x}");

            // Nor does it press one of the Dialog that opens meanwhile.
            user.hold(key);
            scene.wait_for_click(scene.button);
            let (dialog, column) = scene.dialog("alert");
            let cancel = scene.button(column, "Cancel", false);
            let delete = scene.button(column, "Delete", true);
            scene.ui.settle();
            assert!(scene.focused(delete));
            let over = scene.ui.gtk_window(dialog);
            let user = User::at(&over);
            let seen = presses(&over);
            wait_until("the key to repeat there", || seen.get() >= 20);
            user.release(key);
            scene.ui.settle();
            assert_eq!(scene.clicked(), [], "{key:#x}");
            // One that starts there does.
            user.press(key);
            scene.wait_for_click(delete);
            assert_ne!(cancel, delete);
            scene.ui.app.close(dialog).unwrap();
            scene.ui.settle();
        }
    });
}

#[test]
fn a_release_that_goes_to_another_program_does_not_cost_the_next_enter() {
    gtk_test(|| {
        let scene = Scene::new();
        let column = scene.ui.app.parent(scene.button).unwrap().unwrap();
        let primary = scene.button(column, "primary", true);
        scene.ui.settle();
        let window = scene.ui.gtk_window(scene.window);
        let user = User::at(&window);
        gtk4::prelude::GtkWindowExt::set_focus(&window, None::<&gtk4::Widget>);
        user.hold(RETURN);
        scene.wait_for_click(primary);
        user.go_elsewhere();
        user.release(RETURN);
        wait_until("the window to be left", || !window.is_active());

        let user = User::at(&window);
        gtk4::prelude::GtkWindowExt::set_focus(&window, None::<&gtk4::Widget>);
        // Something in between; only the last key can repeat.
        user.press(LEFT);
        user.press(RETURN);
        scene.wait_for_click(primary);
    });
}

#[test]
fn escape_asks_to_close_a_dialog_and_never_a_window() {
    gtk_test(|| {
        let scene = Scene::new();
        scene.ui.listen(scene.window, EventKind::CloseRequested);
        scene.ui.settle();
        let user = User::at(&scene.ui.gtk_window(scene.window));
        user.press(ESCAPE);
        // Something that arrives after it.
        scene.ui.app.focus(scene.button).unwrap();
        scene.ui.settle();
        user.press(RETURN);
        scene.wait_for_click(scene.button);

        let (dialog, column) = scene.dialog("escape");
        let input = scene.ui.add(column, WidgetKind::TextInput, &[]);
        let checkbox = scene.ui.add(column, WidgetKind::Checkbox, &[]);
        scene.ui.listen(dialog, EventKind::CloseRequested);
        scene.ui.settle();
        let window = scene.ui.gtk_window(dialog);
        let user = User::at(&window);
        let seen = presses(&window);
        for node in [input, checkbox] {
            scene.ui.app.focus(node).unwrap();
            scene.ui.settle();
            // Held down, it asks once.
            seen.set(0);
            user.hold(ESCAPE);
            wait_until("the key to repeat", || seen.get() >= 3);
            user.release(ESCAPE);
            let mut events = Vec::new();
            wait_until("the request", || {
                events.extend(scene.ui.take_events());
                !events.is_empty()
            });
            scene.ui.settle();
            events.extend(scene.ui.take_events());
            assert_eq!(events, [(dialog, EventKind::CloseRequested, None)]);
        }
        // Without a handler it closes, and the focus is back.
        scene
            .ui
            .app
            .remove_handler(dialog, EventKind::CloseRequested)
            .unwrap();
        user.press(ESCAPE);
        wait_until("the dialog to go", || {
            scene.ui.app.roots() == [scene.window]
        });
        scene.ui.settle();
        assert!(scene.focused(scene.button));
    });
}

#[test]
fn a_dialog_follows_its_visibility_and_that_of_its_owner() {
    gtk_test(|| {
        let scene = Scene::new();
        let (dialog, column) = scene.dialog("follows");
        let ok = scene.button(column, "ok", false);
        scene.ui.settle();
        let window = scene.ui.gtk_window(dialog);
        let expect = |is_shown: bool| {
            scene.ui.settle();
            assert_eq!(window.is_visible(), is_shown);
            assert_eq!(scene.is_shown(ok), is_shown);
            assert_eq!(scene.focused(ok), is_shown);
        };
        expect(true);
        scene.ui.set(dialog, PropertyId::Visible, false);
        expect(false);
        scene.ui.set(dialog, PropertyId::Visible, true);
        expect(true);
        scene.ui.set(scene.window, PropertyId::Visible, false);
        expect(false);
        scene.ui.set(scene.window, PropertyId::Visible, true);
        expect(true);
        scene.ui.app.close(scene.window).unwrap();
        wait_until("both to go", || scene.ui.app.roots().is_empty());
    });
}

#[test]
fn a_dialog_that_is_shown_again_stays_behind_the_later_ones() {
    gtk_test(|| {
        let scene = Scene::new();
        scene.ui.settle();
        let (first, column) = scene.dialog("first");
        let in_first = scene.button(column, "in the first one", false);
        let (second, column) = scene.dialog("second");
        let in_second = scene.button(column, "in the second one", false);
        scene.ui.settle();
        scene.ui.set(first, PropertyId::Visible, false);
        scene.ui.settle();
        scene.ui.set(first, PropertyId::Visible, true);
        scene.ui.settle();
        let [earlier, later] = [first, second].map(|n| scene.ui.gtk_window(n));
        let user = User::at(&later);
        wait_until("the later one to be on top", || {
            user.is_above(&later, &earlier)
        });
        assert!(scene.focused(in_second) && !scene.focused(in_first));
        // And it gets the pointer, which the grab of the earlier one would
        // keep from it.
        user.click(&later, &scene.ui.widget::<gtk4::Button>(in_second));
        scene.wait_for_click(in_second);

        scene.ui.app.close(second).unwrap();
        scene.ui.settle();
        assert!(scene.focused(in_first));
    });
}

#[test]
fn other_windows_go_on_while_a_dialog_is_open() {
    gtk_test(|| {
        let scene = Scene::new();
        let other = scene.ui.window(200., 100.);
        scene.ui.set(other, PropertyId::Title, "other");
        let elsewhere = scene.button(other, "elsewhere", false);
        let (dialog, column) = scene.dialog("modal");
        scene.button(column, "ok", false);
        scene.ui.settle();
        let [dialog, other] = [dialog, other].map(|n| scene.ui.gtk_window(n));
        let user = User::at(&dialog);
        // Out from under the others.
        user.move_to(&other, 700, 500);
        let user = User::at(&other);
        user.click(&other, &scene.ui.widget::<gtk4::Button>(elsewhere));
        scene.wait_for_click(elsewhere);
    });
}

#[test]
fn a_dialog_is_resized_and_pictured_like_a_window() {
    gtk_test(|| {
        let scene = Scene::new();
        let (dialog, column) = scene.dialog("size");
        scene.ui.set(
            column,
            PropertyId::Padding,
            nativane_core::Value::Insets(nativane_core::Insets::new(20., 20., 20., 20.).unwrap()),
        );
        let ok = scene.button(column, "ok", true);
        scene.ui.settle();
        let resize = nativane_core::Action::Resize {
            width: Some(400.),
            height: Some(300.),
        };
        scene.ui.app.perform(dialog, &resize).unwrap();
        wait_until("the new size", || {
            scene.ui.content_size(dialog) == [400, 300]
        });
        scene.ui.settle();
        for node in [dialog, ok] {
            wait_until("the picture", || {
                scene.ui.app.request_drawing(dialog).unwrap();
                scene.ui.app.capture(node).is_ok()
            });
        }
    });
}
