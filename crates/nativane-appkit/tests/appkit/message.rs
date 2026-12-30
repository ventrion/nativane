//! Messages as sheets of AppKit: what is in them, their size, and what answers them.

use nativane_appkit::objc2_app_kit::{
    NSAccessibility, NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua,
    NSAppearanceNameDarkAqua, NSButton, NSEventModifierFlags, NSEventType, NSImageView, NSScreen,
    NSScrollView, NSTextField, NSView, NSWindow, NSWindowStyleMask,
};
use nativane_core::{Action, Answer, EventKind, NodeId, PropertyId, WidgetKind};
use objc2::rc::Retained;
use objc2_foundation::{NSPoint, NSRect};

use crate::support::{
    Buttons, ESCAPE, Front, Key, RETURN, SPACE, SilentIcons, TAB, Test, Ui, click_event, handled,
    in_its_own_process, main_thread, platform,
};

crate::tests![
    a_message_is_a_sheet_built_like_an_alert,
    a_click_answers_once,
    an_action_goes_through_the_button,
    enter_and_escape_answer_as_the_core_says,
    a_key_that_is_held_down_answers_nothing,
    a_message_that_is_open_shows_every_change,
    a_button_that_goes_hands_its_keys_to_nobody,
    a_long_text_can_be_read_in_dark_mode,
    the_buttons_of_a_long_message_are_on_the_screen,
    a_message_over_a_window_low_on_the_screen_is_in_reach,
    messages_keep_the_order_of_sheets,
    a_screen_reader_is_told_the_question,
    a_double_click_presses_no_button_that_has_come_since,
    a_double_click_presses_no_button_that_was_uncovered,
    a_message_does_not_wait_for_its_icon,
];

const NONE: NSEventModifierFlags = NSEventModifierFlags::empty();

const ALL: [(PropertyId, &str); 5] = [
    (PropertyId::Title, "Save \u{201c}R&D_<b>\u{201d}?"),
    (
        PropertyId::Text,
        "It is lost && gone otherwise.\nAll of it.",
    ),
    (PropertyId::Confirm, "Save R&D"),
    (PropertyId::Reject, "Don't save"),
    (PropertyId::Cancel, "Cancel"),
];

/// A window with a button.
fn owner(ui: &Ui) -> (NodeId, NodeId) {
    let below = ui.text(WidgetKind::Button, "Delete...");
    ui.listen(below, EventKind::Click);
    let (window, _) = ui.window(&[below]);
    ui.length(window, PropertyId::Width, 400.0);
    ui.length(window, PropertyId::Height, 300.0);
    ui.settle();
    (window, below)
}

/// Opens a Message with these properties, whose answers are noted.
fn ask(ui: &Ui, window: NodeId, properties: &[(PropertyId, &str)]) -> NodeId {
    let message = ui.app.create(WidgetKind::Message).unwrap();
    for (property, value) in properties {
        ui.set(message, *property, *value);
    }
    for kind in [EventKind::Confirm, EventKind::Reject, EventKind::Cancel] {
        ui.listen(message, kind);
    }
    ui.app.open(message, window).unwrap();
    ui.settle();
    message
}

#[track_caller]
fn expect(ui: &Ui, node: NodeId, kind: EventKind) {
    let events = ui.events(1);
    let events: Vec<_> = events
        .iter()
        .map(|(node, kind, _)| (*node, *kind))
        .collect();
    assert_eq!(events, [(node, kind)]);
}

#[track_caller]
fn expect_none(ui: &Ui) {
    ui.settle();
    assert_eq!(ui.take_events(), []);
}

/// What is to be seen in the window of a Message.
fn parts<T: objc2::DowncastTarget>(window: &NSWindow) -> Vec<Retained<T>> {
    let views = window.contentView().unwrap().subviews();
    let shown = views.iter().filter(|view| !view.isHidden());
    shown.filter_map(|view| view.downcast::<T>().ok()).collect()
}

fn labels(window: &NSWindow) -> Vec<String> {
    let buttons = parts::<NSButton>(window);
    buttons.iter().map(|b| b.title().to_string()).collect()
}

#[track_caller]
fn button(ui: &Ui, message: NodeId, label: &str) -> Retained<NSButton> {
    let mut all = parts::<NSButton>(&ui.native(message)).into_iter();
    let found = all.find(|button| button.title().to_string() == label);
    found.unwrap_or_else(|| panic!("no {label}"))
}

/// What one sees of a view, in its window, counted from the top.
fn seen(view: &NSView) -> NSRect {
    view.alignmentRectForFrame(view.frame())
}

fn bottom(area: NSRect) -> f64 {
    area.origin.y + area.size.height
}

fn has_focus(window: &NSWindow, view: &NSView) -> bool {
    let focus = window.firstResponder();
    focus.is_some_and(|focus| std::ptr::addr_eq(&*focus, view))
}

/// Waits until clicks reach a window, and forgets what else they did.
#[track_caller]
fn wait_for_mouse(ui: &Ui, window: NodeId) {
    wait_for_mouse_with(ui, window, |_| {});
}

/// The same, and says how many events came with it.
#[track_caller]
fn wait_for_mouse_with(ui: &Ui, window: NodeId, look: impl FnOnce(usize)) {
    ui.wait_for_mouse(window);
    ui.settle();
    look(ui.take_events().len());
}

fn middle(view: &NSView) -> NSPoint {
    let size = view.bounds().size;
    view.convertPoint_toView(NSPoint::new(size.width / 2.0, size.height / 2.0), None)
}

/// Clicks on a view as the `count`th click in a row, the way that of a user comes.
fn click(view: &NSView, count: isize) {
    let number = view.window().unwrap().windowNumber();
    for kind in [NSEventType::LeftMouseDown, NSEventType::LeftMouseUp] {
        let event = click_event(number, kind, middle(view), NONE, count);
        platform().postEvent_atStart(&event, false);
    }
}

fn a_message_is_a_sheet_built_like_an_alert() {
    let ui = Ui::new();
    let (window, _) = owner(&ui);
    let message = ask(&ui, window, &ALL);
    let native = ui.native(message);
    assert_eq!(native.sheetParent(), Some(ui.native(window)));
    assert!(native.isVisible());
    // The user cannot give it another size.
    assert!(!native.styleMask().contains(NSWindowStyleMask::Resizable));

    let lines = parts::<NSTextField>(&native);
    let texts: Vec<_> = lines.iter().map(|l| l.stringValue().to_string()).collect();
    assert_eq!(texts, [ALL[0].1, ALL[1].1]);
    assert_eq!(labels(&native), ["Save R&D", "Don't save", "Cancel"]);
    assert_eq!(parts::<NSImageView>(&native).len(), 1);

    // From the top down, with nothing over another one or at the edge.
    let mut places: Vec<NSRect> = parts::<NSImageView>(&native)
        .iter()
        .map(|i| i.frame())
        .collect();
    places.extend(lines.iter().map(|line| seen(line)));
    let buttons = parts::<NSButton>(&native);
    places.extend(buttons.iter().map(|button| seen(button)));
    let size = native.contentView().unwrap().frame().size;
    for pair in places.windows(2) {
        assert!(bottom(pair[0]) < pair[1].origin.y, "{places:?}");
    }
    for place in &places {
        assert!(place.origin.x >= 10.0 && place.origin.x + place.size.width <= size.width - 10.0);
    }
    assert_eq!(bottom(places[5]) + 16.0, size.height);
    // Two lines and one.
    assert!(places[2].size.height > 1.5 * places[1].size.height);
    let observed = ui.observe(message);
    assert_eq!(observed.frame.width, size.width);
    assert_eq!(observed.frame.height, size.height);

    // The one that confirms has the colour of a default button.
    let keys: Vec<_> = buttons
        .iter()
        .map(|b| b.keyEquivalent().to_string())
        .collect();
    assert_eq!(keys, ["\r", "", ""]);
    // Without the setting "Keyboard navigation" no button gets the focus.
    let has_navigation = platform().isFullKeyboardAccessEnabled();
    assert_eq!(has_focus(&native, &buttons[0]), has_navigation);
    if has_navigation {
        for next in [&buttons[2], &buttons[1], &buttons[0]] {
            ui.press(message, NONE, TAB);
            assert!(has_focus(&native, next));
        }
    }

    // Two short ones are side by side, the one that confirms at the right.
    ui.set(message, PropertyId::Reject, "");
    ui.settle();
    assert_eq!(labels(&native), ["Save R&D", "Cancel"]);
    let [confirm, cancel] = ["Save R&D", "Cancel"].map(|b| seen(&button(&ui, message, b)));
    assert_eq!(confirm.origin.y, cancel.origin.y);
    assert_eq!(confirm.size, cancel.size);
    assert_eq!(cancel.origin.x + cancel.size.width + 8.0, confirm.origin.x);
}

fn a_click_answers_once() {
    let ui = Ui::new();
    let (window, _) = owner(&ui);
    let all = [
        (0, EventKind::Confirm),
        (1, EventKind::Reject),
        (2, EventKind::Cancel),
    ];
    for (index, answer) in all {
        let message = ask(&ui, window, &ALL);
        let pressed = parts::<NSButton>(&ui.native(message)).remove(index);
        wait_for_mouse(&ui, message);
        click(&pressed, 1);
        click(&pressed, 2);
        expect(&ui, message, answer);
        expect_none(&ui);
        assert!(ui.app.parent(message).is_err(), "it is gone");
        assert_eq!(ui.native(window).attachedSheet(), None);
    }
}

fn an_action_goes_through_the_button() {
    let ui = Ui::new();
    let (window, below) = owner(&ui);
    let message = ask(&ui, window, &ALL[..3]);
    let answer = |answer| ui.app.perform(message, &Action::Answer(answer));
    assert!(answer(Answer::Reject).is_err());
    assert!(ui.app.perform(below, &Action::Click).is_err());
    // It is that of the button: without it nobody is told.
    let confirm = button(&ui, message, "Save R&D");
    let target = confirm.target();
    // SAFETY: there is no target that could be gone.
    unsafe { confirm.setTarget(None) };
    let own = confirm.action();
    // SAFETY: a button without an action does nothing.
    unsafe { confirm.setAction(None) };
    assert!(answer(Answer::Confirm).is_err());
    // SAFETY: those that it had.
    unsafe {
        confirm.setTarget(target.as_deref());
        confirm.setAction(own);
    }
    assert_eq!(ui.take_events(), []);
    answer(Answer::Confirm).unwrap();
    expect(&ui, message, EventKind::Confirm);
}

fn enter_and_escape_answer_as_the_core_says() {
    let ui = Ui::new();
    let (window, _) = owner(&ui);
    let (confirm, reject, cancel) = (ALL[2], ALL[3], ALL[4]);
    let enter = Key("\u{3}", 76);
    let cases: [(&[_], Key, Option<EventKind>); 8] = [
        (&[confirm], RETURN, Some(EventKind::Confirm)),
        (&[confirm], ESCAPE, Some(EventKind::Confirm)),
        (&[confirm, reject], enter, Some(EventKind::Confirm)),
        (&[confirm, reject], ESCAPE, None),
        (&[confirm, cancel], RETURN, Some(EventKind::Confirm)),
        (&[confirm, cancel], ESCAPE, Some(EventKind::Cancel)),
        (&[confirm, reject, cancel], RETURN, Some(EventKind::Confirm)),
        (&[confirm, reject, cancel], ESCAPE, Some(EventKind::Cancel)),
    ];
    for (properties, key, answer) in cases {
        let message = ask(&ui, window, properties);
        // The focus of a button is another matter.
        ui.native(message).makeFirstResponder(None);
        ui.press(message, NONE, key);
        match answer {
            Some(answer) => {
                expect(&ui, message, answer);
                assert!(ui.app.parent(message).is_err());
            }
            None => {
                expect_none(&ui);
                ui.app.destroy(message).unwrap();
                ui.settle();
            }
        }
    }
    // A button that has the focus presses itself.
    let message = ask(&ui, window, &ALL);
    let reject = button(&ui, message, "Don't save");
    ui.native(message).makeFirstResponder(Some(&reject));
    ui.press(message, NONE, RETURN);
    expect(&ui, message, EventKind::Reject);
    // With another key it is not Enter.
    let message = ask(&ui, window, &ALL);
    for held in [NSEventModifierFlags::Shift, NSEventModifierFlags::Command] {
        ui.press(message, held, RETURN);
    }
    expect_none(&ui);
}

/// Return on "Delete..." opens a Message, and the key is still down.
fn a_key_that_is_held_down_answers_nothing() {
    let ui = Ui::new();
    let (window, below) = owner(&ui);
    handled(ui.app.focus(below));
    ui.settle();
    ui.press(window, NONE, RETURN);
    expect(&ui, below, EventKind::Click);
    let message = ask(&ui, window, &ALL);
    let native = ui.native(message);
    // As in a window that has the keyboard, in which a button takes Space.
    let _front = Front::new(&ui, window);
    let watched = Buttons::new(&button(&ui, message, "Cancel"));
    // With the focus where it is at first, too.
    let keys = [RETURN, SPACE, ESCAPE];
    keys.into_iter().for_each(|key| ui.hold(message, key, 3));
    for label in ["Save R&D", "Don't save", "Cancel"] {
        native.makeFirstResponder(Some(&button(&ui, message, label)));
        keys.into_iter().for_each(|key| ui.hold(message, key, 3));
    }
    native.makeFirstResponder(None);
    keys.into_iter().for_each(|key| ui.hold(message, key, 3));
    expect_none(&ui);
    assert_eq!(watched.take_spaces(), 0);
    ui.press(message, NONE, RETURN);
    expect(&ui, message, EventKind::Confirm);
    ui.settle();
    assert!(ui.is_focused(below));
    // A first Space is not held down, and the button gets it. Whether macOS then
    // presses it is for macOS to say, which does not on a locked screen.
    let message = ask(&ui, window, &ALL);
    let reject = button(&ui, message, "Don't save");
    ui.native(message).makeFirstResponder(Some(&reject));
    ui.hold(message, SPACE, 3);
    assert_eq!(watched.take_spaces(), 0);
    ui.press(message, NONE, SPACE);
    assert_eq!(watched.take_spaces(), 1);
}

fn a_message_that_is_open_shows_every_change() {
    let ui = Ui::new();
    let (window, _) = owner(&ui);
    let message = ask(&ui, window, &[(PropertyId::Confirm, "Delete (5)")]);
    let native = ui.native(message);
    let before = native.frame();
    assert_eq!(labels(&native), ["Delete (5)"]);
    assert!(parts::<NSTextField>(&native).is_empty());

    ui.set(message, PropertyId::Title, "Delete it?");
    ui.set(message, PropertyId::Text, "one\ntwo\nthree\nfour");
    let long = "Delete it now and for good, as I know best";
    ui.set(message, PropertyId::Confirm, long);
    ui.set(message, PropertyId::Cancel, "Keep");
    ui.settle();
    assert_eq!(labels(&native), [long, "Keep"]);
    let texts = parts::<NSTextField>(&native);
    let texts: Vec<_> = texts.iter().map(|l| l.stringValue().to_string()).collect();
    assert_eq!(texts, ["Delete it?", "one\ntwo\nthree\nfour"]);
    let after = native.frame();
    assert!(after.size.width > before.size.width && after.size.height > before.size.height);
    // How high it hangs is for AppKit to say, and it stays in the middle.
    let middle = |area: NSRect| area.origin.x + area.size.width / 2.0;
    assert!((middle(before) - middle(after)).abs() <= 1.0);
    // The whole label is there.
    let confirm = button(&ui, message, long);
    assert!(seen(&confirm).size.width >= confirm.intrinsicContentSize().width);

    ui.set(message, PropertyId::Cancel, "");
    ui.set(message, PropertyId::Confirm, "OK");
    ui.set(message, PropertyId::Text, "");
    ui.set(message, PropertyId::Title, "");
    ui.settle();
    assert_eq!(native.frame().size, before.size);
    ui.press(message, NONE, ESCAPE);
    expect(&ui, message, EventKind::Confirm);
}

fn a_button_that_goes_hands_its_keys_to_nobody() {
    let ui = Ui::new();
    let (window, _) = owner(&ui);
    let message = ask(&ui, window, &ALL);
    let native = ui.native(message);
    let _front = Front::new(&ui, window);
    // With "Keyboard navigation", AppKit hands the focus of what is hidden to the
    // next button.
    let watched = Buttons::new(&button(&ui, message, "Cancel"));
    native.makeFirstResponder(Some(&button(&ui, message, "Don't save")));
    // One that changes keeps it.
    ui.set(message, PropertyId::Reject, "Don't (3)");
    ui.settle();
    assert!(has_focus(&native, &button(&ui, message, "Don't (3)")));
    ui.set(message, PropertyId::Reject, "");
    ui.settle();
    ui.press(message, NONE, SPACE);
    expect_none(&ui);
    ui.press(message, NONE, RETURN);
    expect(&ui, message, EventKind::Confirm);

    // The same for a text that scrolls, and no longer needs to.
    let long = "A long line of words. ".repeat(2000);
    let message = ask(&ui, window, &ALL);
    ui.set(message, PropertyId::Text, long.as_str());
    ui.settle();
    let native = ui.native(message);
    let field = parts::<NSScrollView>(&native).remove(0);
    let inside = field.documentView().unwrap();
    assert!(native.makeFirstResponder(Some(&inside)));
    ui.set(message, PropertyId::Text, "short");
    ui.settle();
    let focus = native.firstResponder().unwrap();
    assert!(std::ptr::addr_eq(&*focus, &*native), "{focus:?}");
    ui.press(message, NONE, SPACE);
    assert_eq!(watched.take_spaces(), 0);
    expect_none(&ui);
    ui.press(message, NONE, RETURN);
    expect(&ui, message, EventKind::Confirm);
}

fn a_long_text_can_be_read_in_dark_mode() {
    let ui = Ui::new();
    let (window, _) = owner(&ui);
    let text = "A long line of words. ".repeat(2000);
    let message = ask(&ui, window, &ALL);
    ui.set(message, PropertyId::Text, text.as_str());
    ui.settle();
    let native = ui.native(message);
    // SAFETY: constants of the system.
    let names = unsafe { [NSAppearanceNameAqua, NSAppearanceNameDarkAqua] };
    for (name, is_dark) in names.into_iter().zip([false, true]) {
        let appearance = NSAppearance::appearanceNamed(name);
        native.setAppearance(appearance.as_deref());
        ui.settle();
        let field = parts::<NSScrollView>(&native).remove(0);
        let place = field.frame();
        let picture = ui.picture(message);
        // Pixels for a point.
        let scale = picture.len() as f64 / native.contentView().unwrap().frame().size.height;
        let pixel = |length: f64| (length * scale) as usize;
        let rows = pixel(place.origin.y + 2.0)..pixel(bottom(place) - 2.0);
        let columns = pixel(place.origin.x + 2.0)..pixel(place.origin.x + place.size.width - 30.0);
        let light = |pixel: &[u8; 3]| pixel.iter().map(|part| u16::from(*part)).sum::<u16>() / 3;
        let inside: Vec<u16> = picture[rows]
            .iter()
            .flat_map(|row| row[columns.clone()].iter().map(light))
            .collect();
        // Most of it is between the letters.
        let mut all = inside.clone();
        all.sort_unstable();
        let ground = all[all.len() / 2];
        assert_eq!(ground < 100, is_dark, "{ground}");
        let contrast = inside.iter().map(|light| light.abs_diff(ground)).max();
        assert!(contrast > Some(120), "{is_dark}: {contrast:?}");
    }
}

fn the_buttons_of_a_long_message_are_on_the_screen() {
    let ui = Ui::new();
    let (window, _) = owner(&ui);
    let text = "A long line of words. ".repeat(2000);
    let wide = "wide ".repeat(400);
    let message = ask(
        &ui,
        window,
        &[
            (PropertyId::Title, &wide),
            (PropertyId::Text, &text),
            (PropertyId::Confirm, &wide),
            (PropertyId::Reject, "No"),
            (PropertyId::Cancel, "Cancel"),
        ],
    );
    let native = ui.native(message);
    let screen = ui.native(window).screen();
    let screen = screen.or_else(|| NSScreen::mainScreen(main_thread()));
    let room = screen.unwrap().visibleFrame();
    let frame = native.frame();
    // Its window has less room below the title than that.
    assert!(frame.size.height > 0.8 * room.size.height);
    assert!(frame.origin.y >= room.origin.y && frame.origin.x >= room.origin.x);
    assert!(frame.size.width <= room.size.width && frame.size.height <= room.size.height);
    let size = native.contentView().unwrap().frame().size;
    for button in parts::<NSButton>(&native) {
        let place = seen(&button);
        assert!(place.origin.x >= 0.0 && place.origin.x + place.size.width <= size.width);
        assert!(place.origin.y >= 0.0 && bottom(place) <= size.height);
    }
    // The text is all there, and the user can scroll it but not change it.
    let fields = parts::<NSScrollView>(&native);
    let [field] = fields.as_slice() else {
        panic!("{} views", fields.len());
    };
    let inside = field.documentView().unwrap();
    assert!(inside.frame().size.height > field.frame().size.height);
    native.makeFirstResponder(Some(&inside));
    ui.press(message, NONE, Key("x", 7));
    ui.press(message, NONE, SPACE);
    expect_none(&ui);
    // Escape and Return are not for it.
    ui.press(message, NONE, ESCAPE);
    expect(&ui, message, EventKind::Cancel);

    // Without need nothing scrolls.
    let message = ask(&ui, window, &ALL);
    assert!(parts::<NSScrollView>(&ui.native(message)).is_empty());
    ui.set(message, PropertyId::Text, text.as_str());
    ui.settle();
    assert_eq!(parts::<NSScrollView>(&ui.native(message)).len(), 1);
    ui.set(message, PropertyId::Text, "short");
    ui.settle();
    assert!(parts::<NSScrollView>(&ui.native(message)).is_empty());
}

fn a_message_over_a_window_low_on_the_screen_is_in_reach() {
    let ui = Ui::new();
    let (window, _) = owner(&ui);
    let below = ui.native(window);
    let screen = below.screen();
    let screen = screen.or_else(|| NSScreen::mainScreen(main_thread()));
    let room = screen.unwrap().visibleFrame();
    below.setFrameOrigin(NSPoint::new(room.origin.x + 300.0, room.origin.y - 200.0));
    let message = ask(&ui, window, &ALL);
    assert!(below.frame().origin.y < room.origin.y);
    let is_in_reach = || ui.native(message).frame().origin.y >= room.origin.y;
    assert!(is_in_reach());
    ui.set(message, PropertyId::Text, "one more line\n".repeat(12));
    ui.settle();
    assert!(is_in_reach());
}

fn messages_keep_the_order_of_sheets() {
    let ui = Ui::new();
    let (window, _) = owner(&ui);
    let (other, _) = owner(&ui);
    let dialog = ui.app.create(WidgetKind::Dialog).unwrap();
    ui.app
        .append(dialog, ui.text(WidgetKind::Label, "x"))
        .unwrap();
    ui.app.open(dialog, window).unwrap();
    let message = ask(&ui, window, &ALL);
    let elsewhere = ask(&ui, other, &ALL);
    let native = |node| ui.native(node);
    // The later one is in front, whatever it was opened over.
    assert_eq!(native(message).sheetParent(), Some(native(dialog)));
    assert_eq!(native(elsewhere).sheetParent(), Some(native(other)));
    ui.app.close(dialog).unwrap();
    ui.settle();
    assert_eq!(native(message).sheetParent(), Some(native(window)));
    ui.set(message, PropertyId::Visible, false);
    ui.settle();
    assert_eq!(native(window).attachedSheet(), None);
    ui.set(message, PropertyId::Visible, true);
    ui.settle();
    assert_eq!(native(message).sheetParent(), Some(native(window)));
    // In any order.
    ui.press(message, NONE, RETURN);
    expect(&ui, message, EventKind::Confirm);
    ui.press(elsewhere, NONE, ESCAPE);
    expect(&ui, elsewhere, EventKind::Cancel);
    // One that is taken back tells nobody, nor one that goes with its window.
    let message = ask(&ui, window, &ALL);
    ui.app.destroy(message).unwrap();
    ui.settle();
    assert_eq!(native(window).attachedSheet(), None);
    ask(&ui, window, &ALL);
    ui.app.close(window).unwrap();
    expect_none(&ui);
}

fn a_screen_reader_is_told_the_question() {
    let ui = Ui::new();
    let (window, _) = owner(&ui);
    let message = ask(&ui, window, &ALL);
    let native = ui.native(message);
    let name = || native.accessibilityLabel().unwrap().to_string();
    let help = || native.accessibilityHelp().unwrap().to_string();
    assert_eq!((name().as_str(), help().as_str()), (ALL[0].1, ALL[1].1));
    ui.set(message, PropertyId::AccessibleLabel, "Unsaved");
    ui.set(message, PropertyId::AccessibleDescription, "Two files");
    ui.settle();
    assert_eq!((name().as_str(), help().as_str()), ("Unsaved", "Two files"));
    ui.set(message, PropertyId::AccessibleLabel, "");
    ui.set(message, PropertyId::Title, "Really?");
    ui.settle();
    assert_eq!(name(), "Really?");
    // The icon says nothing.
    let icons = parts::<NSImageView>(&native);
    assert!(!icons[0].isAccessibilityElement());
}

/// Has a row of clicks begin in a window, beside its controls. It gets the event itself,
/// as macOS sends none to a window behind a sheet.
fn begin_clicks(ui: &Ui, window: NodeId) {
    let native = ui.native(window);
    let (down, up) = (NSEventType::LeftMouseDown, NSEventType::LeftMouseUp);
    for kind in [down, up] {
        let place = NSPoint::new(200.0, 20.0);
        native.sendEvent(&click_event(native.windowNumber(), kind, place, NONE, 1));
    }
}

/// Finds that a later click of a row on this button does nothing.
#[track_caller]
fn expect_astray(ui: &Ui, window: NodeId, button: &NSView, count: isize) {
    click(button, count);
    // It has arrived when one after it has.
    wait_for_mouse_with(ui, window, |events| assert_eq!(events, 0));
}

/// The first click opens it, and the second falls on what has come up there.
fn a_double_click_presses_no_button_that_has_come_since() {
    let ui = Ui::new();
    let (window, _) = owner(&ui);
    let delete = ui.text(WidgetKind::Button, "Delete");
    ui.listen(delete, EventKind::Click);
    let dialog = ui.app.create(WidgetKind::Dialog).unwrap();
    ui.app.append(dialog, delete).unwrap();
    let message = ask(&ui, window, &ALL);
    // It takes clicks by now.
    wait_for_mouse(&ui, message);
    let confirm = button(&ui, message, "Save R&D");
    for count in [2, 3] {
        begin_clicks(&ui, window);
        expect_astray(&ui, message, &confirm, count);
    }
    // A first one again.
    click(&confirm, 1);
    expect(&ui, message, EventKind::Confirm);

    ui.app.open(dialog, window).unwrap();
    ui.settle();
    wait_for_mouse(&ui, dialog);
    begin_clicks(&ui, window);
    expect_astray(&ui, dialog, &ui.view(delete), 2);
    // After a key, too, whatever macOS counts.
    begin_clicks(&ui, window);
    ui.press(dialog, NONE, TAB);
    click(&ui.view(delete), 2);
    expect(&ui, delete, EventKind::Click);
    // In the same window each click counts.
    click(&ui.view(delete), 3);
    expect(&ui, delete, EventKind::Click);
}

/// The first click answers it, and the second falls on what was below.
fn a_double_click_presses_no_button_that_was_uncovered() {
    let ui = Ui::new();
    let (window, below) = owner(&ui);
    wait_for_mouse(&ui, window);
    let message = ask(&ui, window, &ALL);
    wait_for_mouse(&ui, message);
    click(&button(&ui, message, "Cancel"), 1);
    expect(&ui, message, EventKind::Cancel);
    ui.settle();
    expect_astray(&ui, window, &ui.view(below), 2);
    click(&ui.view(below), 1);
    expect(&ui, below, EventKind::Click);
}

/// On some Macs the service for icons never answers, and whoever asks waits for good.
/// In a process of its own, as one that has waited once does not ask again.
fn a_message_does_not_wait_for_its_icon() {
    in_its_own_process("show_without_the_icon", true);
}

pub const CHILDREN: &[Test] = &[("show_without_the_icon", show_without_the_icon)];

fn show_without_the_icon() {
    let ui = Ui::new();
    let (window, _) = owner(&ui);
    let silent = SilentIcons::new();
    let message = ask(&ui, window, &ALL);
    assert!(!silent.was_asked_on_main());
    let native = ui.native(message);
    assert!(native.isVisible());
    let icon = parts::<NSImageView>(&native).remove(0);
    assert!(icon.image().is_none());
    assert_eq!(labels(&native), ["Save R&D", "Don't save", "Cancel"]);

    // It comes when the service answers after all.
    silent.answer();
    ui.wait_for("the icon", || icon.image().is_some());
    ui.app
        .perform(message, &Action::Answer(Answer::Confirm))
        .unwrap();
    expect(&ui, message, EventKind::Confirm);
}
