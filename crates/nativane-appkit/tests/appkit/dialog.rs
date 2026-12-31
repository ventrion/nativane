//! Dialogs as sheets of AppKit: what is over what, what has the focus, and what a key
//! does.

use std::cell::Cell;
use std::rc::Rc;

use nativane_appkit::attach;
use nativane_appkit::objc2_app_kit::{
    NSAccessibility, NSButton, NSEventModifierFlags, NSNormalWindowLevel, NSTextField, NSView,
    NSWindow,
};
use nativane_core::{Action, EventKind, NodeId, PropertyId, Strings, WidgetKind};
use objc2::rc::Retained;
use objc2_foundation::NSString;

use crate::support::{
    ESCAPE, Key, RETURN, SPACE, Ui, counter, handled, is_on_screen, key_events, main_thread,
    others_behind, platform, press_in_menu,
};

crate::tests![
    a_dialog_is_a_sheet_with_its_title,
    the_content_keeps_its_size_with_another_title,
    a_later_dialog_is_a_sheet_of_the_one_before,
    dialogs_come_up_and_go_with_their_window,
    the_focus_goes_to_the_first_control_and_back,
    return_presses_the_primary_button_where_no_control_takes_it,
    a_key_that_is_held_down_counts_once,
    escape_asks_to_close_a_dialog_and_never_a_window,
    a_view_of_the_application_keeps_return,
    every_primary_button_has_the_colour,
    a_dialog_may_be_larger_than_its_window,
    a_minimized_window_comes_back_with_a_dialog,
    a_window_with_a_dialog_stays_behind_those_of_others,
    quit_in_the_menu_asks_no_dialog,
    quit_in_the_menu_leaves_a_window_with_a_sheet,
    quit_in_the_menu_leaves_the_dialog_that_the_question_opens,
    a_window_that_is_hidden_keeps_its_sheets,
    a_dialog_goes_from_the_middle_and_comes_back,
    the_application_quits_and_destroys_with_a_dialog_open,
];

const NONE: NSEventModifierFlags = NSEventModifierFlags::empty();
const ENTER: Key = Key("\u{3}", 76);

/// A window with a text input and a button.
struct Scene {
    ui: Ui,
    window: NodeId,
    input: NodeId,
    button: NodeId,
}

impl Scene {
    /// Not on the screen before it settles.
    fn new() -> Scene {
        let ui = Ui::new();
        let input = ui.node(WidgetKind::TextInput, &[]);
        let button = ui.text(WidgetKind::Button, "below");
        ui.listen(button, EventKind::Click);
        let (window, _) = ui.window(&[input, button]);
        ui.length(window, PropertyId::Width, 400.0);
        ui.length(window, PropertyId::Height, 300.0);
        Scene {
            ui,
            window,
            input,
            button,
        }
    }

    fn unopened(&self, title: &str, children: &[NodeId]) -> NodeId {
        let dialog = self.ui.app.create(WidgetKind::Dialog).unwrap();
        self.ui.set(dialog, PropertyId::Title, title);
        let column = self.ui.app.create(WidgetKind::Column).unwrap();
        for child in children {
            self.ui.app.append(column, *child).unwrap();
        }
        self.ui.app.append(dialog, column).unwrap();
        dialog
    }

    fn dialog(&self, title: &str, children: &[NodeId]) -> NodeId {
        let dialog = self.unopened(title, children);
        self.ui.app.open(dialog, self.window).unwrap();
        dialog
    }

    fn button(&self, label: &str, is_primary: bool) -> NodeId {
        let button = self.ui.text(WidgetKind::Button, label);
        self.ui.set(button, PropertyId::Primary, is_primary);
        self.ui.listen(button, EventKind::Click);
        button
    }

    /// Waits for this event, and finds no other one.
    #[track_caller]
    fn expect(&self, node: NodeId, kind: EventKind) {
        let events = self.ui.events(1);
        let events: Vec<_> = events
            .iter()
            .map(|(node, kind, _)| (*node, *kind))
            .collect();
        assert_eq!(events, [(node, kind)]);
    }

    /// Gives a node the focus and presses a key there, which causes this event alone.
    #[track_caller]
    fn press_in(&self, dialog: NodeId, node: NodeId, key: Key, expected: (NodeId, EventKind)) {
        handled(self.ui.app.focus(node));
        self.ui.settle();
        assert!(self.ui.is_focused(node));
        self.ui.press(dialog, NONE, key);
        self.expect(expected.0, expected.1);
    }

    /// The window that a Dialog is a sheet of.
    fn below(&self, dialog: NodeId) -> Option<Retained<NSWindow>> {
        self.ui.native(dialog).sheetParent()
    }

    #[track_caller]
    fn expect_sheets(&self, expected: &[NodeId]) {
        let mut below = self.ui.native(self.window);
        for dialog in expected {
            assert_eq!(self.below(*dialog).as_deref(), Some(&*below));
            below = self.ui.native(*dialog);
            assert!(below.isVisible());
        }
        assert_eq!(below.attachedSheet(), None);
    }
}

/// The title in the window of a Dialog.
fn heading(ui: &Ui, dialog: NodeId) -> Retained<NSTextField> {
    let around = ui.native(dialog).contentView().unwrap();
    let found = around
        .subviews()
        .iter()
        .find_map(|view: Retained<NSView>| view.downcast::<NSTextField>().ok());
    found.unwrap()
}

fn a_dialog_is_a_sheet_with_its_title() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let save = scene.button("Save", true);
    let dialog = scene.dialog("New name", &[save]);
    ui.length(dialog, PropertyId::Width, 300.0);
    ui.length(dialog, PropertyId::Height, 200.0);
    ui.settle();
    scene.expect_sheets(&[dialog]);
    let native = ui.native(dialog);
    // For VoiceOver, which reads it as the name of the sheet.
    let name = || native.accessibilityLabel().unwrap().to_string();
    assert_eq!(name(), "New name");
    ui.set(dialog, PropertyId::AccessibleLabel, "Another one");
    ui.settle();
    assert_eq!(name(), "Another one");
    ui.set(dialog, PropertyId::AccessibleLabel, "");
    ui.settle();
    assert_eq!(name(), "New name");
    let title = heading(ui, dialog);
    assert_eq!(title.stringValue().to_string(), "New name");
    // Above the content, whose size is that of the node.
    let seen = ui.observe(dialog).window_frame;
    assert_eq!(
        (seen.x, seen.y, seen.width, seen.height),
        (0.0, 0.0, 300.0, 200.0)
    );
    let around = native.contentView().unwrap().frame().size;
    let height = title.frame().size.height;
    assert_eq!(around.width, 300.0);
    assert!(height > 10.0 && around.height > 200.0 + height);
    assert!(title.frame().origin.y >= 200.0);
    let picture = ui.picture(dialog);
    let scale = native.backingScaleFactor() as usize;
    assert_eq!(
        (picture[0].len(), picture.len()),
        (300 * scale, 200 * scale)
    );
    // The button is at the top of the content.
    let place = ui.observe(save).window_frame;
    assert_eq!((place.x, place.y), (0.0, 0.0));
    // Nothing of this took the keyboard of the user.
    assert!(!platform().isActive());
}

fn the_content_keeps_its_size_with_another_title() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let dialog = scene.dialog("", &[scene.button("ok", false)]);
    ui.length(dialog, PropertyId::Width, 300.0);
    ui.length(dialog, PropertyId::Height, 150.0);
    ui.settle();
    let size = |node| {
        let seen = ui.observe(node).frame;
        (seen.width, seen.height)
    };
    let high = || ui.native(dialog).contentView().unwrap().frame().size.height;
    assert_eq!((size(dialog), high()), ((300.0, 150.0), 150.0));
    ui.set(dialog, PropertyId::Title, "With one");
    ui.settle();
    assert_eq!(size(dialog), (300.0, 150.0));
    assert!(high() > 160.0);
    ui.app
        .perform(
            dialog,
            &Action::Resize {
                width: Some(350.0),
                height: Some(180.0),
            },
        )
        .unwrap();
    ui.settle();
    assert_eq!(size(dialog), (350.0, 180.0));
    ui.set(dialog, PropertyId::Title, "");
    ui.settle();
    assert_eq!((size(dialog), high()), ((350.0, 180.0), 180.0));
    // A long one does not make it wider, and is cut off.
    ui.set(dialog, PropertyId::Title, "word ".repeat(100));
    ui.settle();
    assert_eq!(size(dialog), (350.0, 180.0));
    assert!(heading(ui, dialog).frame().size.width < 350.0);
}

fn a_later_dialog_is_a_sheet_of_the_one_before() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let inputs = [(); 3].map(|()| ui.node(WidgetKind::TextInput, &[]));
    let first = scene.dialog("first", &[inputs[0]]);
    ui.settle();
    let second = scene.dialog("second", &[inputs[1]]);
    ui.settle();
    scene.expect_sheets(&[first, second]);
    assert!(ui.is_focused(inputs[1]) && !ui.is_focused(inputs[0]));
    let over = scene.unopened("over the first", &[inputs[2]]);
    ui.app.open(over, first).unwrap();
    ui.settle();
    scene.expect_sheets(&[first, second, over]);
    // The first one is hidden, and so is the one over it.
    ui.set(first, PropertyId::Visible, false);
    ui.settle();
    scene.expect_sheets(&[second]);
    assert!(!ui.native(first).isVisible() && !ui.native(over).isVisible());
    assert!(ui.is_focused(inputs[1]));
    ui.set(first, PropertyId::Visible, true);
    ui.settle();
    scene.expect_sheets(&[first, second, over]);
    assert!(ui.is_focused(inputs[2]));
    ui.app.close(over).unwrap();
    ui.app.close(first).unwrap();
    ui.settle();
    scene.expect_sheets(&[second]);
    assert!(ui.is_focused(inputs[1]));
    ui.app.close(second).unwrap();
    ui.settle();
    scene.expect_sheets(&[]);
}

fn dialogs_come_up_and_go_with_their_window() {
    let scene = Scene::new();
    let ui = &scene.ui;
    ui.set(scene.window, PropertyId::Visible, false);
    let first = scene.dialog("first", &[scene.button("one", false)]);
    let second = scene.dialog("second", &[scene.button("two", false)]);
    ui.settle();
    assert!(!ui.native(first).isVisible() && ui.app.observe(first).unwrap().is_none());
    ui.set(scene.window, PropertyId::Visible, true);
    ui.settle();
    scene.expect_sheets(&[first, second]);
    ui.set(scene.window, PropertyId::Visible, false);
    ui.settle();
    let natives = [scene.window, first, second].map(|node| ui.native(node));
    assert!(!natives.iter().any(|native| native.isVisible()));
    ui.set(scene.window, PropertyId::Visible, true);
    ui.settle();
    scene.expect_sheets(&[first, second]);
    // With all that is over it.
    ui.app.close(scene.window).unwrap();
    ui.settle();
    assert_eq!(ui.app.roots(), []);
    assert!(!natives.iter().any(|native| native.isVisible()));
}

fn the_focus_goes_to_the_first_control_and_back() {
    let scene = Scene::new();
    let ui = &scene.ui;
    ui.settle();
    handled(ui.app.focus(scene.input));
    ui.settle();
    assert!(ui.is_focused(scene.input));
    // Without the setting "Keyboard navigation" no button gets it, and Return presses
    // the primary one all the same.
    let has_navigation = platform().isFullKeyboardAccessEnabled();
    let (cancel, delete) = (scene.button("Cancel", false), scene.button("Delete", true));
    let dialog = scene.dialog("Delete", &[cancel, delete]);
    ui.settle();
    assert_eq!(ui.is_focused(delete), has_navigation);
    assert!(!ui.is_focused(cancel) && !ui.is_focused(scene.input));
    ui.press(dialog, NONE, RETURN);
    scene.expect(delete, EventKind::Click);
    ui.app.close(dialog).unwrap();
    ui.settle();
    assert!(ui.is_focused(scene.input));

    let off = ui.node(
        WidgetKind::TextInput,
        &[(PropertyId::Enabled, false.into())],
    );
    let name = ui.node(WidgetKind::TextInput, &[]);
    let dialog = scene.dialog("Rename", &[off, name, scene.button("Rename", true)]);
    ui.settle();
    assert!(ui.is_focused(name));
    ui.set(dialog, PropertyId::Visible, false);
    ui.settle();
    assert!(ui.is_focused(scene.input));

    // A field of the application takes it, too.
    let host = ui.node(WidgetKind::NativeHost, &[]);
    attach(
        &ui.app,
        host,
        &NSTextField::textFieldWithString(&NSString::new(), main_thread()),
    )
    .unwrap();
    scene.dialog("Native", &[host, scene.button("ok", true)]);
    ui.settle();
    assert!(ui.is_focused(host));
}

fn return_presses_the_primary_button_where_no_control_takes_it() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let options: Strings = ["A4", "Letter"].into_iter().collect();
    let select = ui.node(
        WidgetKind::Select,
        &[
            (PropertyId::Options, options.into()),
            (PropertyId::Value, "A4".into()),
        ],
    );
    let kinds = [WidgetKind::Checkbox, WidgetKind::Toggle, WidgetKind::Slider];
    let [checkbox, toggle, slider] = kinds.map(|kind| ui.node(kind, &[]));
    let input = ui.node(WidgetKind::TextInput, &[]);
    let (cancel, ok) = (scene.button("Cancel", false), scene.button("OK", true));
    let controls = [checkbox, toggle, slider, select, input];
    for control in controls {
        ui.listen(control, EventKind::Change);
    }
    let children: Vec<_> = controls.into_iter().chain([cancel, ok]).collect();
    let dialog = scene.dialog("keys", &children);
    ui.settle();
    let click = |button| (button, EventKind::Click);
    for control in controls {
        scene.press_in(dialog, control, RETURN, click(ok));
        scene.press_in(dialog, control, ENTER, click(ok));
    }
    // On nothing.
    ui.native(dialog).makeFirstResponder(None);
    ui.press(dialog, NONE, RETURN);
    scene.expect(ok, EventKind::Click);
    // A button presses itself.
    scene.press_in(dialog, cancel, RETURN, click(cancel));
    scene.press_in(dialog, ok, RETURN, click(ok));
    // With another key it is not Enter.
    handled(ui.app.focus(checkbox));
    ui.settle();
    ui.press(dialog, NSEventModifierFlags::Shift, RETURN);
    ui.press(dialog, NSEventModifierFlags::Command, RETURN);
    ui.settle();
    assert_eq!(ui.take_events(), []);
    // A text input with a handler for it keeps the key.
    ui.listen(input, EventKind::Submit);
    ui.settle();
    scene.press_in(dialog, input, RETURN, (input, EventKind::Submit));
}

/// Return on "Delete..." opens a Dialog, and the key is still down.
fn a_key_that_is_held_down_counts_once() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let (cancel, delete) = (scene.button("Cancel", false), scene.button("Delete", true));
    let input = ui.node(WidgetKind::TextInput, &[]);
    let dialog = scene.unopened("Delete", &[cancel, delete, input]);
    ui.settle();
    handled(ui.app.focus(scene.button));
    ui.settle();
    ui.press(scene.window, NONE, RETURN);
    scene.expect(scene.button, EventKind::Click);
    ui.app.open(dialog, scene.window).unwrap();
    ui.settle();
    ui.listen(input, EventKind::Submit);
    for node in [delete, cancel, input] {
        handled(ui.app.focus(node));
        ui.settle();
        ui.hold(dialog, RETURN, 3);
        if node != input {
            ui.hold(dialog, SPACE, 3);
        }
        ui.settle();
        assert_eq!(ui.take_events(), []);
    }
    ui.native(dialog).makeFirstResponder(None);
    ui.hold(dialog, RETURN, 3);
    ui.settle();
    assert_eq!(ui.take_events(), []);
    scene.press_in(dialog, input, RETURN, (input, EventKind::Submit));
    scene.press_in(dialog, delete, RETURN, (delete, EventKind::Click));
}

fn escape_asks_to_close_a_dialog_and_never_a_window() {
    let scene = Scene::new();
    let ui = &scene.ui;
    ui.listen(scene.window, EventKind::CloseRequested);
    ui.settle();
    for node in [scene.input, scene.button] {
        handled(ui.app.focus(node));
        ui.settle();
        ui.press(scene.window, NONE, ESCAPE);
    }
    ui.settle();
    assert_eq!(ui.take_events(), []);

    let input = ui.node(WidgetKind::TextInput, &[]);
    let checkbox = ui.node(WidgetKind::Checkbox, &[]);
    let host = ui.node(WidgetKind::NativeHost, &[]);
    let own = NSTextField::textFieldWithString(&NSString::new(), main_thread());
    attach(&ui.app, host, &own).unwrap();
    let dialog = scene.dialog("escape", &[input, checkbox, host]);
    ui.listen(dialog, EventKind::CloseRequested);
    ui.settle();
    let asked = (dialog, EventKind::CloseRequested);
    for node in [input, checkbox, host] {
        scene.press_in(dialog, node, ESCAPE, asked);
        ui.hold(dialog, ESCAPE, 2);
        ui.settle();
        assert_eq!(ui.take_events(), []);
    }
    ui.app.perform(dialog, &Action::Close).unwrap();
    scene.expect(asked.0, asked.1);
}

fn a_view_of_the_application_keeps_return() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let host = ui.node(WidgetKind::NativeHost, &[]);
    let own = NSTextField::textFieldWithString(&NSString::new(), main_thread());
    attach(&ui.app, host, &own).unwrap();
    let ok = scene.button("OK", true);
    let dialog = scene.dialog("native", &[host, ok]);
    ui.settle();
    assert!(ui.is_focused(host));
    ui.press(dialog, NONE, RETURN);
    ui.settle();
    assert_eq!(ui.take_events(), []);
    // What AppKit asks all views for a key that one with the focus has left over: a
    // default button would answer.
    let native = ui.native(dialog);
    let [down, _] = key_events(native.windowNumber(), NONE, RETURN, false);
    assert!(!native.performKeyEquivalent(&down));
    ui.settle();
    assert_eq!(ui.take_events(), []);
}

/// The colour comes with the key equivalent. AppKit would leave it to one of several.
fn every_primary_button_has_the_colour() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let buttons = ["One", "Two", "Three"].map(|label| scene.button(label, label != "Two"));
    let dialog = scene.dialog("buttons", &buttons);
    ui.settle();
    let colored = || {
        let native = |button| ui.view(button).downcast::<NSButton>().unwrap();
        buttons.map(|button| native(button).keyEquivalent().to_string() == "\r")
    };
    assert_eq!(colored(), [true, false, true]);
    let four = scene.button("Four", true);
    let column = ui.app.parent(buttons[0]).unwrap().unwrap();
    ui.app.insert(column, four, 0).unwrap();
    ui.settle();
    assert_eq!(colored(), [true, false, true]);
    ui.set(buttons[0], PropertyId::Primary, false);
    ui.set(buttons[1], PropertyId::Primary, true);
    ui.settle();
    assert_eq!(colored(), [false, true, true]);
    for button in [four, buttons[1], buttons[2]] {
        ui.set(button, PropertyId::Primary, false);
    }
    ui.settle();
    assert_eq!(colored(), [false; 3]);
    assert!(ui.native(dialog).defaultButtonCell().is_none());
}

fn a_dialog_may_be_larger_than_its_window() {
    let scene = Scene::new();
    let ui = &scene.ui;
    ui.length(scene.window, PropertyId::Width, 200.0);
    ui.length(scene.window, PropertyId::Height, 100.0);
    let dialog = scene.dialog("large", &[scene.button("ok", false)]);
    ui.length(dialog, PropertyId::Width, 500.0);
    ui.length(dialog, PropertyId::Height, 300.0);
    ui.settle();
    scene.expect_sheets(&[dialog]);
    let seen = ui.observe(dialog).frame;
    assert_eq!((seen.width, seen.height), (500.0, 300.0));
    let (over, below) = (ui.native(dialog).frame(), ui.native(scene.window).frame());
    let middle = |frame: objc2_foundation::NSRect| frame.origin.x + frame.size.width / 2.0;
    assert!((middle(over) - middle(below)).abs() <= 1.0);
    let seen = ui.observe(scene.window).frame;
    assert_eq!((seen.width, seen.height), (200.0, 100.0));
}

/// AppKit shows a sheet only with its window.
fn a_minimized_window_comes_back_with_a_dialog() {
    let scene = Scene::new();
    let ui = &scene.ui;
    ui.settle();
    let native = ui.native(scene.window);
    native.miniaturize(None);
    ui.wait_for("the window to go", || native.isMiniaturized());
    let dialog = scene.dialog("over it", &[scene.button("ok", false)]);
    ui.settle();
    ui.wait_for("the window", || !native.isMiniaturized());
    scene.expect_sheets(&[dialog]);
}

fn a_window_with_a_dialog_stays_behind_those_of_others() {
    let scene = Scene::new();
    let ui = &scene.ui;
    ui.settle();
    let dialog = scene.dialog("behind", &[scene.button("ok", false)]);
    ui.settle();
    for node in [scene.window, dialog] {
        let number = ui.native(node).windowNumber();
        // The window server hears of it a little later.
        ui.wait_for("it is on the screen, behind the others", || {
            is_on_screen(number) && others_behind(number) == 0
        });
    }
    assert!(!platform().isActive());
    // Without a sheet the window is where it was, still behind.
    ui.app.close(dialog).unwrap();
    ui.settle();
    let native = ui.native(scene.window);
    assert_eq!(native.level(), NSNormalWindowLevel);
    let number = native.windowNumber();
    ui.wait_for("it is behind the others", || {
        is_on_screen(number) && others_behind(number) == 0
    });
}

/// Has a Window stay open when it is asked to close, and counts the questions.
fn refuse(ui: &Ui, window: NodeId) -> Rc<Cell<u32>> {
    let (asked, count) = counter();
    let handler = move |_: &_| count();
    handled(
        ui.app
            .set_handler(window, EventKind::CloseRequested, handler),
    );
    asked
}

/// A Dialog that nobody has opened, or that is hidden, is not what the user wants to
/// end with the application.
fn quit_in_the_menu_asks_no_dialog() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let asked = refuse(ui, scene.window);
    let unopened = scene.unopened("later", &[scene.button("one", false)]);
    let hidden = scene.dialog("hidden", &[scene.button("two", false)]);
    ui.set(hidden, PropertyId::Visible, false);
    ui.listen(unopened, EventKind::Closed);
    ui.listen(hidden, EventKind::Closed);
    ui.settle();
    press_in_menu(NSEventModifierFlags::Command, Key("q", 12));
    ui.wait_for("the question", || asked.get() == 1);
    ui.settle();
    assert_eq!(ui.take_events(), []);
    ui.app.open(unopened, scene.window).unwrap();
    ui.set(hidden, PropertyId::Visible, true);
    ui.settle();
    scene.expect_sheets(&[hidden, unopened]);
}

fn quit_in_the_menu_leaves_a_window_with_a_sheet() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let asked = refuse(ui, scene.window);
    // AppKit asks nobody then, also no Window without a sheet.
    let (other, _) = ui.window(&[]);
    let other_asked = refuse(ui, other);
    let dialog = scene.dialog("in front", &[scene.button("ok", false)]);
    ui.listen(dialog, EventKind::Closed);
    ui.settle();
    platform().terminate(None);
    ui.pass();
    ui.settle();
    assert_eq!((asked.get(), other_asked.get()), (0, 0));
    assert_eq!(ui.take_events(), []);
    scene.expect_sheets(&[dialog]);
}

/// "Save the changes?" is what the user is to see.
fn quit_in_the_menu_leaves_the_dialog_that_the_question_opens() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let dialog = scene.unopened("Save?", &[scene.button("ok", false)]);
    ui.listen(dialog, EventKind::Closed);
    let window = scene.window;
    let asked = Rc::new(Cell::new(0));
    let count = Rc::clone(&asked);
    let app = ui.app.clone();
    let handler = move |_: &_| {
        count.set(count.get() + 1);
        handled(app.open(dialog, window));
    };
    handled(
        ui.app
            .set_handler(window, EventKind::CloseRequested, handler),
    );
    ui.settle();
    press_in_menu(NSEventModifierFlags::Command, Key("q", 12));
    ui.wait_for("the question", || asked.get() == 1);
    ui.settle();
    assert_eq!(ui.take_events(), []);
    scene.expect_sheets(&[dialog]);
    // It holds the application.
    handled(ui.app.remove_handler(window, EventKind::CloseRequested));
}

/// Each sheet that goes up or down takes a third of a second, in which nothing else
/// happens, so those of a window that is hidden stay where they are.
fn a_window_that_is_hidden_keeps_its_sheets() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let inputs = [(); 3].map(|()| ui.node(WidgetKind::TextInput, &[]));
    let dialogs = [0, 1, 2].map(|i| scene.dialog("sheet", &[inputs[i]]));
    ui.settle();
    let natives = dialogs.map(|node| ui.native(node));
    handled(ui.app.focus(inputs[2]));
    ui.settle();
    ui.set(scene.window, PropertyId::Visible, false);
    ui.settle();
    assert!(natives.iter().all(|native| !native.isVisible()));
    assert!(natives.iter().all(|native| native.sheetParent().is_some()));
    assert!(ui.app.observe(dialogs[0]).unwrap().is_none());
    assert!(ui.app.observe(inputs[2]).unwrap().is_none());
    // What happens to one meanwhile holds once the window is back.
    ui.set(dialogs[1], PropertyId::Visible, false);
    let later = scene.dialog("later", &[scene.button("ok", false)]);
    ui.settle();
    assert!(natives[1].sheetParent().is_none());
    assert!(!ui.native(later).isVisible());
    ui.set(scene.window, PropertyId::Visible, true);
    ui.settle();
    scene.expect_sheets(&[dialogs[0], dialogs[2], later]);
    assert!(ui.app.observe(dialogs[0]).unwrap().is_some());
}

fn a_dialog_goes_from_the_middle_and_comes_back() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let inputs = [(); 3].map(|()| ui.node(WidgetKind::TextInput, &[]));
    let dialogs = [0, 1, 2].map(|i| scene.dialog("sheet", &[inputs[i]]));
    ui.settle();
    for gone in 0..3 {
        ui.set(dialogs[gone], PropertyId::Visible, false);
        ui.settle();
        let left: Vec<_> = dialogs
            .into_iter()
            .filter(|d| *d != dialogs[gone])
            .collect();
        scene.expect_sheets(&left);
        assert!(!ui.native(dialogs[gone]).isVisible());
        assert!(ui.native(dialogs[gone]).sheetParent().is_none());
        ui.set(dialogs[gone], PropertyId::Visible, true);
        ui.settle();
        scene.expect_sheets(&dialogs);
        assert!(ui.is_focused(inputs[2]));
    }
}

fn the_application_quits_and_destroys_with_a_dialog_open() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let first = scene.dialog("first", &[scene.button("one", false)]);
    let second = scene.dialog("second", &[scene.button("two", false)]);
    for node in [scene.window, first, second] {
        ui.listen(node, EventKind::Closed);
    }
    // Keeps the application going.
    let (other, _) = ui.window(&[]);
    ui.length(other, PropertyId::Height, 100.0);
    ui.settle();
    let natives = [scene.window, first, second].map(|node| ui.native(node));
    handled(ui.app.destroy(scene.window));
    ui.settle();
    assert_eq!(ui.take_events(), []);
    assert_eq!(ui.app.roots(), [other]);
    assert!(!natives.iter().any(|native| native.isVisible()));
    assert!(natives.iter().all(|native| native.sheetParent().is_none()));

    let scene = Scene::new();
    let ui = &scene.ui;
    let first = scene.dialog("first", &[scene.button("one", false)]);
    let second = scene.dialog("second", &[scene.button("two", false)]);
    for node in [scene.window, first, second] {
        ui.listen(node, EventKind::Closed);
    }
    ui.settle();
    let natives = [scene.window, first, second].map(|node| ui.native(node));
    ui.app.quit();
    let closed = ui.events(3);
    let closed: Vec<NodeId> = closed.iter().map(|(node, ..)| *node).collect();
    assert_eq!(closed, [second, first, scene.window]);
    ui.wait_for("the end", || ui.app.is_finished());
    assert!(!natives.iter().any(|native| native.isVisible()));
}
