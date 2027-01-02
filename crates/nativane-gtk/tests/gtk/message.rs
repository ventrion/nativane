//! Messages as windows of GTK: what they look like, and what keys and the
//! pointer do with them.

use std::cell::Cell;
use std::rc::Rc;

use gtk4::glib;
use gtk4::prelude::*;
use nativane_core::{
    Action, ActionError, AlignSelf, Answer, EventKind, NodeId, PropertyId, WidgetKind,
};

use crate::support::{Ui, gtk_test, key_presses, text, wait_until};
use crate::x11::{ESCAPE, LEFT, PAGE_DOWN, RETURN, SPACE, TAB, User};

/// A window with a button under which the buttons of a Message can be.
struct Scene {
    ui: Ui,
    window: NodeId,
    button: NodeId,
}

impl Scene {
    fn new() -> Scene {
        let ui = Ui::new();
        let window = ui.window(300., 200.);
        ui.set(window, PropertyId::Title, "owner");
        let column = ui.add(window, WidgetKind::Column, &[]);
        let button = ui.add(
            column,
            WidgetKind::Button,
            &[(PropertyId::Text, text("Delete\u{2026}"))],
        );
        ui.listen(button, EventKind::Click);
        ui.settle();
        Scene { ui, window, button }
    }

    /// An open Message with these buttons, "confirm" always among them.
    fn message(&self, buttons: &[Answer]) -> NodeId {
        let message = self.ui.app.create(WidgetKind::Message).unwrap();
        self.ui.set(message, PropertyId::Title, "Delete the file?");
        self.ui
            .set(message, PropertyId::Confirm, name(Answer::Confirm));
        for answer in buttons {
            self.ui.set(message, answer.property(), name(*answer));
        }
        for answer in Answer::ALL {
            self.ui.listen(message, answer.event());
        }
        self.ui.app.open(message, self.window).unwrap();
        self.ui.settle();
        message
    }

    fn is_open(&self, message: NodeId) -> bool {
        self.ui.app.roots().contains(&message)
    }

    fn answered(&self) -> Vec<(NodeId, EventKind)> {
        let events = self.ui.take_events().into_iter();
        events.map(|(node, kind, _)| (node, kind)).collect()
    }

    /// Waits for one event.
    #[track_caller]
    fn wait_for(&self, node: NodeId, kind: EventKind) {
        let mut events = Vec::new();
        wait_until("an event", || {
            events.extend(self.answered());
            !events.is_empty()
        });
        assert_eq!(events, [(node, kind)]);
    }
}

fn name(answer: Answer) -> &'static str {
    match answer {
        Answer::Confirm => "Delete",
        Answer::Reject => "Move to trash",
        Answer::Cancel => "Keep",
    }
}

/// All widgets of a kind below a widget, in the order in which they are.
fn all<W: IsA<gtk4::Widget>>(widget: &gtk4::Widget) -> Vec<W> {
    let mut found = Vec::new();
    let children = std::iter::successors(widget.first_child(), WidgetExt::next_sibling);
    for child in children {
        match child.downcast::<W>() {
            Ok(wanted) => found.push(wanted),
            Err(other) => found.extend(all::<W>(&other)),
        }
    }
    found
}

/// The buttons that the window of a Message shows.
fn buttons(window: &gtk4::Window) -> Vec<gtk4::Button> {
    let buttons = all::<gtk4::Button>(&window.child().unwrap()).into_iter();
    buttons.filter(|button| button.is_visible()).collect()
}

fn button(window: &gtk4::Window, label: &str) -> gtk4::Button {
    let mut buttons = buttons(window).into_iter();
    let found = buttons.find(|button| button.label().as_deref() == Some(label));
    found.unwrap_or_else(|| panic!("no button {label}"))
}

/// Counts how often one key goes down in a window.
fn presses_of(window: &gtk4::Window, wanted: gtk4::gdk::Key) -> Rc<Cell<usize>> {
    let count = Rc::new(Cell::new(0));
    let keys = gtk4::EventControllerKey::new();
    keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let counted = Rc::clone(&count);
    keys.connect_key_pressed(move |_, key, _, _| {
        counted.set(counted.get() + usize::from(key == wanted));
        glib::Propagation::Proceed
    });
    window.add_controller(keys);
    count
}

/// Counts the buttons of the pointer that have come up in a window.
fn releases(window: &gtk4::Window) -> Rc<Cell<usize>> {
    let count = Rc::new(Cell::new(0));
    let events = gtk4::EventControllerLegacy::new();
    events.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let counted = Rc::clone(&count);
    events.connect_event(move |_, event| {
        if event.event_type() == gtk4::gdk::EventType::ButtonRelease {
            counted.set(counted.get() + 1);
        }
        glib::Propagation::Proceed
    });
    window.add_controller(events);
    count
}

/// Counts the motions of the pointer in a window.
fn motions(window: &gtk4::Window) -> Rc<Cell<usize>> {
    let count = Rc::new(Cell::new(0));
    let motion = gtk4::EventControllerMotion::new();
    let counted = Rc::clone(&count);
    motion.connect_motion(move |_, _, _| counted.set(counted.get() + 1));
    window.add_controller(motion);
    count
}

/// Takes long over a double click, so that a slow machine does not decide what
/// is one, until it goes.
struct LongDoubleClick(i32);

impl LongDoubleClick {
    fn new() -> LongDoubleClick {
        let settings = gtk4::Settings::default().unwrap();
        let before = settings.gtk_double_click_time();
        settings.set_gtk_double_click_time(60_000);
        LongDoubleClick(before)
    }
}

impl Drop for LongDoubleClick {
    fn drop(&mut self) {
        let settings = gtk4::Settings::default().unwrap();
        settings.set_gtk_double_click_time(self.0);
    }
}

#[test]
fn a_message_is_a_modal_window_of_our_own_like_that_of_gtk() {
    gtk_test(|| {
        let scene = Scene::new();
        let message = scene.ui.app.create(WidgetKind::Message).unwrap();
        // Shown as they are: no markup, and no letter of a shortcut.
        scene
            .ui
            .set(message, PropertyId::Title, "Delete R&D_plan <b>2</b>?");
        scene
            .ui
            .set(message, PropertyId::Text, "It is gone.\n&lt; __stays__");
        scene.ui.set(message, PropertyId::Confirm, "_Delete & go");
        scene.ui.set(message, PropertyId::Reject, "Trash");
        scene.ui.set(message, PropertyId::Cancel, "Keep");
        scene.ui.app.open(message, scene.window).unwrap();
        scene.ui.settle();

        let window = scene.ui.gtk_window(message);
        assert_eq!(window.accessible_role(), gtk4::AccessibleRole::AlertDialog);
        assert!(window.is_mapped() && window.is_modal() && !window.is_resizable());
        assert_eq!(
            window.transient_for(),
            Some(scene.ui.gtk_window(scene.window))
        );
        assert_eq!(window.title().unwrap(), "Delete R&D_plan <b>2</b>?");
        // What the window is dragged by.
        assert!(window.titlebar().unwrap().is::<gtk4::WindowHandle>());
        let shown: Vec<_> = buttons(&window).iter().filter_map(|b| b.label()).collect();
        // In the order of GTK: the one that confirms at the end.
        assert_eq!(shown, ["Keep", "Trash", "_Delete & go"]);
        assert!(buttons(&window).iter().all(|b| !b.uses_underline()));
        // Not those in the buttons.
        let said = window.child().unwrap().first_child().unwrap();
        // No view that scrolls around them: Orca would not find the text there.
        assert!(said.is::<gtk4::Box>() && said.is_visible());
        let labels = all::<gtk4::Label>(&said);
        let [title, told] = &labels[..] else {
            panic!("a title and a text, not {}", labels.len());
        };
        assert_eq!(title.text(), "Delete R&D_plan <b>2</b>?");
        assert_eq!(told.text(), "It is gone.\n&lt; __stays__");
        assert!(title.has_css_class("title") && !title.uses_markup() && !told.uses_markup());
        assert_eq!(
            gtk4::prelude::GtkWindowExt::focus(&window),
            Some(button(&window, "_Delete & go").upcast())
        );
        // The title and the text are its name and description.
        let labelled =
            || gtk4::test_accessible_has_relation(&window, gtk4::AccessibleRelation::LabelledBy);
        // What is read of the description is in `tests/reader.rs`.
        let described =
            || gtk4::test_accessible_has_property(&window, gtk4::AccessibleProperty::Description);
        assert!(labelled() && described());
        scene
            .ui
            .set(message, PropertyId::AccessibleLabel, "Delete a file");
        scene
            .ui
            .set(message, PropertyId::AccessibleDescription, "For good");
        scene.ui.set(message, PropertyId::Title, "Really?");
        scene.ui.settle();
        assert!(!labelled() && described());
    });
}

#[test]
fn what_changes_while_a_message_is_open_is_shown_at_once() {
    gtk_test(|| {
        let scene = Scene::new();
        let message = scene.message(&[Answer::Cancel]);
        let window = scene.ui.gtk_window(message);
        let narrow = window.width();
        let height = window.height();
        scene
            .ui
            .set(message, PropertyId::Confirm, "Delete it now and for good");
        scene.ui.set(message, PropertyId::Text, "?\n".repeat(5));
        scene.ui.settle();
        assert!(window.width() > narrow + 100, "{}", window.width());
        assert!(window.height() > height + 60, "{}", window.height());

        // The focus does not go on to another button than the one that confirms.
        button(&window, "Keep").grab_focus();
        scene.ui.set(message, PropertyId::Cancel, "");
        scene.ui.set(message, PropertyId::Confirm, "Delete (5)");
        scene.ui.settle();
        assert_eq!(buttons(&window).len(), 1);
        assert_eq!(
            gtk4::prelude::GtkWindowExt::focus(&window),
            Some(button(&window, "Delete (5)").upcast())
        );

        // A long text scrolls, and the buttons stay on the screen.
        scene
            .ui
            .set(message, PropertyId::Text, "line\n".repeat(200));
        scene.ui.settle();
        let confirm = button(&window, "Delete (5)");
        let bounds = confirm.compute_bounds(&window).unwrap();
        assert!(window.height() < 700, "{}", window.height());
        assert!(bounds.y() + bounds.height() <= window.height() as f32);
    });
}

#[test]
fn the_keyboard_scrolls_a_long_text_and_enter_still_confirms() {
    gtk_test(|| {
        let scene = Scene::new();
        let message = scene.message(&[Answer::Cancel]);
        let window = scene.ui.gtk_window(message);
        let content = window.child().unwrap();
        let [scrolled] = &all::<gtk4::ScrolledWindow>(&content)[..] else {
            panic!("one view that scrolls");
        };
        // A short text is nothing to go to.
        assert!(!scrolled.is_focusable());
        scene
            .ui
            .set(message, PropertyId::Text, "line\n".repeat(200));
        scene.ui.settle();
        let user = User::at(&window);
        let focus = || gtk4::prelude::GtkWindowExt::focus(&window);
        let confirm = focus().unwrap();
        // Before the first button comes the text.
        let back_to_the_text = || {
            user.shift_press(TAB);
            wait_until("the focus on the other button", || {
                focus().is_some_and(|f| f != confirm && f.is::<gtk4::Button>())
            });
            user.shift_press(TAB);
            wait_until("the focus on the text", || {
                focus() == Some(scrolled.clone().upcast())
            });
        };
        back_to_the_text();
        assert_eq!(scrolled.vadjustment().value(), 0.0);
        user.press(PAGE_DOWN);
        wait_until("the text to scroll", || {
            scrolled.vadjustment().value() > 0.0
        });

        // A text that has become short leaves the focus on a button.
        scene.ui.set(message, PropertyId::Text, "short");
        wait_until("the focus to leave the text", || {
            focus() == Some(confirm.clone())
        });
        assert!(!scrolled.is_focusable());

        scene
            .ui
            .set(message, PropertyId::Text, "line\n".repeat(200));
        scene.ui.settle();
        back_to_the_text();
        user.press(RETURN);
        scene.wait_for(message, EventKind::Confirm);
    });
}

#[test]
fn buttons_that_are_too_wide_side_by_side_are_one_below_the_other() {
    gtk_test(|| {
        let scene = Scene::new();
        let message = scene.message(&[Answer::Reject, Answer::Cancel]);
        let window = scene.ui.gtk_window(message);
        // The texts of the buttons and where they are, in the order of Tab.
        let places = || {
            let places = buttons(&window).into_iter().map(|button| {
                let bounds = button.compute_bounds(&window).unwrap();
                (button.label().unwrap(), bounds.x(), bounds.y())
            });
            places.collect::<Vec<_>>()
        };
        let are_side_by_side = |confirm: &str| {
            let places = places();
            let shown: Vec<_> = places.iter().map(|(label, ..)| label.as_str()).collect();
            assert_eq!(shown, ["Keep", "Move to trash", confirm]);
            assert!(
                places
                    .windows(2)
                    .all(|p| p[0].1 < p[1].1 && p[0].2 == p[1].2),
                "{places:?}"
            );
        };
        are_side_by_side("Delete");

        let long = "Delete the file and every copy of it that there is, for good and all";
        scene.ui.set(message, PropertyId::Confirm, long);
        scene.ui.settle();
        assert!(window.width() <= 600, "{}", window.width());
        // As GNOME has them: the one that confirms at the top.
        let below = places();
        let shown: Vec<_> = below.iter().map(|(label, ..)| label.as_str()).collect();
        assert_eq!(shown, [long, "Move to trash", "Keep"]);
        assert!(
            below
                .windows(2)
                .all(|p| p[0].1 == p[1].1 && p[0].2 < p[1].2),
            "{below:?}"
        );

        scene.ui.set(message, PropertyId::Confirm, "Delete");
        scene.ui.settle();
        are_side_by_side("Delete");
    });
}

#[test]
fn tab_and_shift_tab_go_around_the_buttons() {
    gtk_test(|| {
        let scene = Scene::new();
        for buttons in [&[Answer::Reject, Answer::Cancel][..], &[Answer::Cancel]] {
            let message = scene.message(buttons);
            let window = scene.ui.gtk_window(message);
            let user = User::at(&window);
            let focus = || {
                let focus = gtk4::prelude::GtkWindowExt::focus(&window);
                focus.and_downcast::<gtk4::Button>()?.label()
            };
            let shown: Vec<_> = self::buttons(&window)
                .iter()
                .filter_map(|button| button.label())
                .collect();
            let first = focus().unwrap();
            let start = shown.iter().position(|label| *label == first).unwrap();
            for (step, back) in [(1, false), (shown.len() - 1, true)] {
                gtk4::prelude::GtkWindowExt::set_focus(
                    &window,
                    Some(&self::button(&window, &first)),
                );
                let mut at = start;
                for _ in 0..=shown.len() {
                    at = (at + step) % shown.len();
                    if back {
                        user.shift_press(TAB);
                    } else {
                        user.press(TAB);
                    }
                    wait_until("the focus on the next button", || {
                        focus().as_ref() == Some(&shown[at])
                    });
                }
            }
            user.press(ESCAPE);
            scene.wait_for(message, EventKind::Cancel);
        }
    });
}

#[test]
fn enter_confirms_and_presses_the_button_that_has_the_focus() {
    gtk_test(|| {
        let scene = Scene::new();
        for (focus, kind) in [
            (None, EventKind::Confirm),
            (Some(Answer::Confirm), EventKind::Confirm),
            (Some(Answer::Reject), EventKind::Reject),
            (Some(Answer::Cancel), EventKind::Cancel),
        ] {
            let message = scene.message(&[Answer::Reject, Answer::Cancel]);
            let window = scene.ui.gtk_window(message);
            let user = User::at(&window);
            let target = focus.map(|answer| button(&window, name(answer)));
            gtk4::prelude::GtkWindowExt::set_focus(&window, target.as_ref());
            user.press(RETURN);
            scene.wait_for(message, kind);
            assert!(!scene.is_open(message));
        }
    });
}

#[test]
fn escape_cancels_confirms_or_does_nothing() {
    gtk_test(|| {
        let scene = Scene::new();
        let cases: [(&[Answer], Option<EventKind>); 4] = [
            (&[], Some(EventKind::Confirm)),
            (&[Answer::Cancel], Some(EventKind::Cancel)),
            (&[Answer::Reject], None),
            (&[Answer::Reject, Answer::Cancel], Some(EventKind::Cancel)),
        ];
        for (buttons, kind) in cases {
            let message = scene.message(buttons);
            let window = scene.ui.gtk_window(message);
            let user = User::at(&window);
            let seen = key_presses(&window);
            user.press(ESCAPE);
            wait_until("the key", || seen.get() >= 1);
            if let Some(kind) = kind {
                scene.wait_for(message, kind);
            } else {
                scene.ui.settle();
                assert_eq!(scene.answered(), [], "{buttons:?}");
                user.press(RETURN);
                scene.wait_for(message, EventKind::Confirm);
            }
        }
    });
}

#[test]
fn a_key_that_was_down_before_a_message_opened_does_not_answer_it() {
    gtk_test(|| {
        let scene = Scene::new();
        for key in [RETURN, SPACE, ESCAPE] {
            let window = scene.ui.gtk_window(scene.window);
            let user = User::at(&window);
            scene.ui.app.focus(scene.button).unwrap();
            scene.ui.settle();
            let below = key_presses(&window);
            user.hold(key);
            // The key is to have arrived before the message opens: one that is still
            // on its way then is for the message.
            wait_until("the key", || below.get() >= 1);
            // Escape does not press the button, which opens the message here.
            if key != ESCAPE {
                scene.wait_for(scene.button, EventKind::Click);
            }
            let message = scene.message(&[Answer::Cancel]);
            let over = scene.ui.gtk_window(message);
            let seen = key_presses(&over);
            let user = User::at(&over);
            wait_until("the key to repeat", || seen.get() >= 3);
            // Also with the focus on another button.
            button(&over, "Keep").grab_focus();
            let repeats = seen.get();
            // GTK clicks a button some time after the key that pressed it: long
            // enough for the repeats that follow.
            wait_until("the key to repeat", || {
                seen.get() >= repeats + 12 || !scene.is_open(message)
            });
            scene.ui.settle();
            assert_eq!(scene.answered(), [], "{key:#x}");
            user.release(key);
            // Something in between; only the last key can repeat. It is waited for as
            // itself: repeats of the other key can still be on their way.
            let lefts = presses_of(&over, gtk4::gdk::Key::Left);
            user.press(LEFT);
            wait_until("the key", || lefts.get() >= 1);
            button(&over, "Delete").grab_focus();
            user.press(if key == ESCAPE { RETURN } else { key });
            scene.wait_for(message, EventKind::Confirm);
        }
    });
}

#[test]
fn the_second_click_of_a_double_click_answers_no_message_that_it_has_not_seen() {
    gtk_test(|| {
        let _long = LongDoubleClick::new();
        let scene = Scene::new();
        // The button of the window reaches to where "Delete" of a Message will
        // be; without a window manager every window is in the same corner.
        scene
            .ui
            .set(scene.button, PropertyId::Height, crate::support::px(200.));
        scene
            .ui
            .set(scene.button, PropertyId::AlignSelf, AlignSelf::Stretch);
        scene.ui.settle();
        let window = scene.ui.gtk_window(scene.window);
        let user = User::at(&window);

        let message = scene.message(&[Answer::Cancel]);
        let over = scene.ui.gtk_window(message);
        user.point(&over, &button(&over, "Delete"));

        scene.ui.app.destroy(message).unwrap();
        scene.ui.settle();
        WidgetExt::display(&window).sync();
        user.nudge();

        let released = releases(&window);
        user.click_again();
        scene.wait_for(scene.button, EventKind::Click);
        assert_eq!(released.get(), 1);
        // A handler may move the focus: that is no action of the user.
        scene.ui.app.focus(scene.button).unwrap();
        scene.ui.settle();
        let message = scene.message(&[Answer::Cancel]);
        let over = scene.ui.gtk_window(message);
        let released = releases(&over);
        // A hand that double clicks does not stay quite still, and GTK needs a
        // motion to know that the pointer is over the button.
        user.nudge();
        user.click_again();
        wait_until("the second click", || released.get() == 1);
        scene.ui.settle();
        assert_eq!(scene.answered(), []);

        // A third one neither.
        user.click_again();
        wait_until("the third click", || released.get() == 2);
        scene.ui.settle();
        assert_eq!(scene.answered(), []);

        // One who has moved the pointer has seen it.
        let moved = motions(&over);
        user.point(&over, &button(&over, "Keep"));
        // GTK makes one motion of those that arrive together.
        wait_until("the motion", || moved.get() > 0);
        user.click(&over, &button(&over, "Delete"));
        scene.wait_for(message, EventKind::Confirm);
    });
}

#[test]
fn the_second_click_of_a_double_click_presses_nothing_below_a_message() {
    gtk_test(|| {
        let _long = LongDoubleClick::new();
        let scene = Scene::new();
        scene
            .ui
            .set(scene.button, PropertyId::Height, crate::support::px(200.));
        scene
            .ui
            .set(scene.button, PropertyId::AlignSelf, AlignSelf::Stretch);
        scene.ui.settle();
        let window = scene.ui.gtk_window(scene.window);
        let message = scene.message(&[Answer::Cancel]);
        let over = scene.ui.gtk_window(message);
        let user = User::at(&over);
        user.click(&over, &button(&over, "Delete"));
        scene.wait_for(message, EventKind::Confirm);
        // As `on_confirm` may put the focus back where the input is wanted.
        scene.ui.app.focus(scene.button).unwrap();
        scene.ui.settle();

        let released = releases(&window);
        user.nudge();
        user.click_again();
        wait_until("the second click", || released.get() == 1);
        scene.ui.settle();
        assert_eq!(scene.answered(), []);

        // Within one window, two clicks are two clicks.
        user.press(LEFT);
        user.click_again();
        user.click_again();
        wait_until("both clicks", || released.get() == 3);
        let mut events = Vec::new();
        wait_until("two clicks", || {
            events.extend(scene.answered());
            events.len() == 2
        });
    });
}

#[test]
fn the_inspection_presses_only_a_button_that_is_shown() {
    gtk_test(|| {
        let scene = Scene::new();
        let message = scene.message(&[Answer::Cancel]);
        scene.ui.set(message, PropertyId::Visible, false);
        scene.ui.settle();
        assert_eq!(scene.ui.app.observe(message).unwrap(), None);
        let press = Action::Answer(Answer::Cancel);
        let refused = scene.ui.app.perform(message, &press);
        assert!(matches!(refused, Err(ActionError::Hidden)), "{refused:?}");
        scene.ui.set(message, PropertyId::Visible, true);
        scene.ui.settle();
        let observed = scene.ui.app.observe(message).unwrap().unwrap();
        let window = scene.ui.gtk_window(message);
        assert_eq!(observed.frame.width, f64::from(window.width()));
        assert!(observed.frame.height > 50.0);
        scene.ui.app.perform(message, &press).unwrap();
        scene.wait_for(message, EventKind::Cancel);
    });
}

#[test]
fn nothing_is_left_of_a_message() {
    gtk_test(|| {
        let scene = Scene::new();
        let windows = || gtk4::Window::list_toplevels().len();
        let before = windows();
        let ends: [fn(&Scene, NodeId); 3] = [
            |scene, message| {
                let press = Action::Answer(Answer::Confirm);
                scene.ui.app.perform(message, &press).unwrap();
                scene.wait_for(message, EventKind::Confirm);
            },
            |scene, message| scene.ui.app.destroy(message).unwrap(),
            |scene, _| scene.ui.app.close(scene.window).unwrap(),
        ];
        for end in ends {
            let message = scene.message(&[Answer::Reject, Answer::Cancel]);
            let window = scene.ui.gtk_window(message).downgrade();
            assert_eq!(windows(), before + 1);
            end(&scene, message);
            wait_until("the window to go", || window.upgrade().is_none());
        }
    });
}

/// The labels of the title and of the text.
fn said(window: &gtk4::Window) -> [gtk4::Label; 2] {
    let child = window.child().unwrap();
    let mut labels = all::<gtk4::Label>(&child).into_iter();
    [labels.next().unwrap(), labels.next().unwrap()]
}

/// The lines of a label, as they are shown.
fn lines(label: &gtk4::Label) -> Vec<String> {
    let layout = label.layout();
    let shown = layout.text();
    let lines = layout.lines_readonly().into_iter();
    lines
        .map(|line| {
            let start = usize::try_from(line.start_index()).unwrap();
            let length = usize::try_from(line.length()).unwrap();
            shown[start..start + length].trim_end().to_owned()
        })
        .collect()
}

#[test]
fn it_is_as_wide_as_its_text_and_not_only_as_its_buttons() {
    gtk_test(|| {
        let scene = Scene::new();
        let message = scene.message(&[Answer::Cancel]);
        let window = scene.ui.gtk_window(message);
        let [title, text] = said(&window);
        let written = |heading: &str, detail: &str| {
            scene.ui.set(message, PropertyId::Title, heading);
            scene.ui.set(message, PropertyId::Text, detail);
            scene.ui.settle();
        };

        // A short question is one line, whatever the buttons take.
        written("Delete report.txt?", "The file cannot be restored.");
        assert_eq!(lines(&title), ["Delete report.txt?"]);
        assert_eq!(lines(&text), ["The file cannot be restored."]);

        // A long one wraps between words, at a width that can be read.
        let long = "The report of the third quarter has changes that are not saved \
                    yet, and closing it now loses all that was written since this morning. ";
        written(long.trim_end(), &long.repeat(2));
        for label in [&title, &text] {
            let shown = lines(label);
            assert!(shown.len() > 1, "{shown:?}");
            let words: Vec<_> = shown.iter().flat_map(|l| l.split_whitespace()).collect();
            let wanted: Vec<_> = label
                .label()
                .split_whitespace()
                .map(str::to_owned)
                .collect();
            assert_eq!(words, wanted, "a word is broken");
        }
        assert!(window.width() < 900, "{}", window.width());

        // A title without a detail.
        written("Save the changes to the document?", "");
        assert_eq!(lines(&title), ["Save the changes to the document?"]);

        // A word that is longer than a line is broken rather than cut off.
        written(&"a".repeat(200), "");
        assert!(lines(&title).len() > 1);
        assert!(window.width() < 900, "{}", window.width());
    });
}

/// Three buttons one below the other do not make the text narrower.
#[test]
fn with_three_buttons_the_title_is_one_line() {
    gtk_test(|| {
        let scene = Scene::new();
        let message = scene.message(&Answer::ALL);
        scene
            .ui
            .set(message, PropertyId::Title, "Delete report.txt?");
        scene.ui.settle();
        let [title, _] = said(&scene.ui.gtk_window(message));
        assert_eq!(lines(&title), ["Delete report.txt?"]);
    });
}
