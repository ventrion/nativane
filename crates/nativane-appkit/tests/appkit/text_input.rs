//! What the user writes, and rule 5 of the architecture document.

use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

use nativane_appkit::objc2_app_kit::{
    NSAccessibilityUnignoredDescendant, NSEventModifierFlags, NSEventType, NSPasteboard,
    NSPasteboardTypeString, NSTextField, NSTextInputClient, NSTextView,
    NSTextViewDidChangeSelectionNotification, NSWritingDirection,
};
use nativane_core::{Action, ActionError, Application, EventKind, NodeId, PropertyId, WidgetKind};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::sel;
use objc2_foundation::{
    NSDictionary, NSNotFound, NSNotificationCenter, NSRange, NSString,
    NSUndoManagerDidUndoChangeNotification, NSValue,
};

use crate::support::{Key, RETURN, SPACE, Seen, TAB, Ui, handled, platform, press_in_menu};

crate::tests![
    typing_and_return_are_reported,
    keys_that_are_no_text_change_nothing,
    changes_by_the_application_are_not_reported,
    a_new_value_keeps_the_caret_and_drops_the_selection,
    typing_goes_on_where_it_was_after_a_handler_rewrites,
    what_the_control_has_already_is_not_written,
    a_composition_is_no_text_yet,
    a_composition_ends_when_the_application_writes_another_text,
    a_composition_ends_when_the_user_does_something_else,
    undo_takes_back_what_the_user_did_alone,
    a_text_written_into_a_field_without_the_focus_cannot_be_taken_back,
    a_text_an_agent_writes_without_the_focus_is_taken_back_as_a_whole,
    notifications_of_other_threads_are_none_of_the_backend,
    pasted_line_breaks_become_spaces,
    a_text_from_assistive_software_is_reported,
    another_program_can_write_a_text,
    every_text_can_be_written_and_edited,
    a_text_begins_at_the_left,
    actions_work_with_and_without_the_focus,
    what_was_typed_stays_when_the_focus_goes,
];

const NONE: NSEventModifierFlags = NSEventModifierFlags::empty();
const LEFT: Key = Key("\u{f702}", 123);
const RIGHT: Key = Key("\u{f703}", 124);
const ESCAPE: Key = Key("\u{1b}", 53);
const BACKSPACE: Key = Key("\u{7f}", 51);

fn input(ui: &Ui, value: &str) -> NodeId {
    let input = ui.node(WidgetKind::TextInput, &[(PropertyId::Value, value.into())]);
    ui.set(input, PropertyId::AccessibleLabel, "Text");
    input
}

/// A window with a text input that has the focus, and notes its changes.
fn focused(value: &str) -> (Ui, NodeId, NodeId) {
    let ui = Ui::new();
    let input = input(&ui, value);
    let (window, _) = ui.window(&[input]);
    ui.listen(input, EventKind::Change);
    ui.listen(input, EventKind::Submit);
    handled(ui.app.focus(input));
    ui.settle();
    (ui, window, input)
}

pub fn change(node: NodeId, value: &str) -> Seen {
    (node, EventKind::Change, Some(value.into()))
}

fn field(ui: &Ui, input: NodeId) -> Retained<NSTextField> {
    ui.view(input).downcast().unwrap()
}

/// The editor of a text input that has the focus.
#[track_caller]
pub fn editor(ui: &Ui, input: NodeId) -> Retained<NSTextView> {
    let editor = field(ui, input).currentEditor().expect("the focus");
    editor.downcast().unwrap()
}

/// What the control shows, with what is composed.
pub fn shown(ui: &Ui, input: NodeId) -> String {
    match field(ui, input).currentEditor() {
        Some(editor) => editor.string().to_string(),
        None => field(ui, input).stringValue().to_string(),
    }
}

/// Counted in UTF-16 units.
pub fn selection(ui: &Ui, input: NodeId) -> Range<usize> {
    let range = NSTextInputClient::selectedRange(&*editor(ui, input));
    range.location..range.location + range.length
}

pub fn select(ui: &Ui, input: NodeId, range: Range<usize>) {
    editor(ui, input).setSelectedRange(NSRange::new(range.start, range.len()));
}

const WHERE_IT_IS: NSRange = NSRange {
    location: NSNotFound as usize,
    length: 0,
};

/// Does what an input method does with each key: shows what it has so far.
pub fn compose(ui: &Ui, input: NodeId, text: &str) {
    let caret = NSRange::new(text.encode_utf16().count(), 0);
    let text = NSString::from_str(text);
    let editor = editor(ui, input);
    // SAFETY: the text is a string.
    unsafe {
        NSTextInputClient::setMarkedText_selectedRange_replacementRange(
            &*editor,
            &text,
            caret,
            WHERE_IT_IS,
        );
    }
}

/// Does what an input method does when a word is chosen, and a key without one.
pub fn insert(ui: &Ui, input: NodeId, text: &str) {
    let editor = editor(ui, input);
    // SAFETY: the text is a string.
    unsafe {
        let text = NSString::from_str(text);
        NSTextInputClient::insertText_replacementRange(&*editor, &text, WHERE_IT_IS);
    }
}

/// What is composed, as a part of what is shown.
pub fn composed(ui: &Ui, input: NodeId) -> Option<Range<usize>> {
    let editor = editor(ui, input);
    let range = NSTextInputClient::markedRange(&*editor);
    NSTextInputClient::hasMarkedText(&*editor)
        .then_some(range.location..range.location + range.length)
}

/// Has the application give an input what this makes of each text of the user. Counts
/// how often.
pub fn rewrite(ui: &Ui, input: NodeId, how: fn(&str) -> String) -> Rc<Cell<usize>> {
    let handled = Rc::new(Cell::new(0));
    let count = Rc::clone(&handled);
    let app = ui.app.downgrade();
    let handler = move |event: &nativane_core::Event| {
        let Some(nativane_core::Value::String(typed)) = &event.value else {
            return;
        };
        let app = app.upgrade().unwrap();
        app.set(event.node, PropertyId::Value, how(typed)).unwrap();
        count.set(count.get() + 1);
    };
    ui.app
        .set_handler(input, EventKind::Change, handler)
        .unwrap();
    handled
}

/// Takes back what the user did last, as Command and Z do.
pub fn undo(ui: &Ui, input: NodeId) {
    // SAFETY: the action takes the sender.
    let is_done = unsafe { editor(ui, input).tryToPerform_with(sel!(undo:), None) };
    assert!(is_done);
}

/// Does again what was taken back.
fn redo(ui: &Ui, input: NodeId) {
    // SAFETY: the action takes the sender.
    let is_done = unsafe { editor(ui, input).tryToPerform_with(sel!(redo:), None) };
    assert!(is_done);
}

fn typing_and_return_are_reported() {
    let (ui, window, input) = focused("");
    ui.press(window, NONE, Key("a", 0));
    ui.press(window, NONE, Key("é", 14));
    ui.press(window, NONE, RETURN);
    ui.press(window, NONE, SPACE);
    ui.press(window, NONE, BACKSPACE);
    // On the keypad.
    ui.press(window, NONE, Key("\u{3}", 76));
    let submit = (input, EventKind::Submit, None);
    let expected = [
        change(input, "a"),
        change(input, "aé"),
        submit.clone(),
        change(input, "aé "),
        change(input, "aé"),
        submit,
    ];
    assert_eq!(ui.events(6), expected);
    // Neither has ended the edit or selected the text.
    assert_eq!(selection(&ui, input), 2..2);
    assert_eq!(ui.value(input, PropertyId::Value), "aé".into());
}

fn keys_that_are_no_text_change_nothing() {
    let ui = Ui::new();
    let [first, second] = [input(&ui, "abc"), input(&ui, "def")];
    let (window, _) = ui.window(&[first, second]);
    ui.listen(first, EventKind::Change);
    handled(ui.app.focus(first));
    ui.settle();
    select(&ui, first, 1..2);
    ui.press(window, NONE, ESCAPE);
    ui.settle();
    assert_eq!(shown(&ui, first), "abc");
    assert!(ui.is_focused(first));
    ui.press(window, NONE, TAB);
    ui.settle();
    assert!(ui.is_focused(second));
    // As everywhere in macOS, Tab selects the text of the field that it goes to.
    assert_eq!(selection(&ui, second), 0..3);
    assert_eq!(ui.take_events(), []);
}

fn changes_by_the_application_are_not_reported() {
    let ui = Ui::new();
    let [held, other] = [input(&ui, "one"), input(&ui, "one")];
    ui.window(&[held, other]);
    for node in [held, other] {
        ui.listen(node, EventKind::Change);
    }
    handled(ui.app.focus(held));
    ui.settle();
    for text in ["two", "", "three 🙂"] {
        for node in [held, other] {
            ui.set(node, PropertyId::Value, text);
            ui.settle();
            assert_eq!(shown(&ui, node), text);
        }
    }
    assert_eq!(selection(&ui, held), 8..8);
    // The control itself has it too, for whoever reads it from there.
    assert_eq!(field(&ui, held).stringValue().to_string(), "three 🙂");
    // Nor is what comes of it when the focus goes.
    handled(ui.app.focus(other));
    ui.settle();
    assert_eq!(shown(&ui, held), "three 🙂");
    assert_eq!(ui.take_events(), []);
}

fn a_new_value_keeps_the_caret_and_drops_the_selection() {
    let (ui, window, input) = focused("");
    // The old value, where the user began to select and where the caret is, the
    // new value and where the caret is then. AppKit counts UTF-16 units.
    let cases = [
        ("abcdef", 6, 6, "ab", 2),
        ("ééé", 3, 3, "éééééé", 6),
        ("abcdef", 2, 2, "xyzxyzxyz", 2),
        ("abcdef", 4, 4, "ab", 2),
        ("abcdef", 1, 4, "ABCDEFGH", 4),
        ("abcdef", 1, 6, "ABCDEFGH", 8),
        // Two units each, so the caret is behind one character.
        ("🙂🙂", 2, 2, "abc", 1),
        ("abc", 1, 1, "🙂🙂", 2),
        // An accent is a character of its own.
        ("e\u{301}x", 2, 2, "abcd", 2),
        ("a\u{5d0}\u{5d1}c", 3, 3, "\u{5d0}\u{5d1}\u{5d2}\u{5d3}", 3),
        // With the keys, the caret can be at the beginning of the selection.
        ("abcdef", 4, 1, "ABCDEFGH", 1),
        ("abcdef", 6, 0, "ABCDEFGH", 0),
        ("abcdef", 5, 4, "ABCDEFGH", 4),
    ];
    for (old, from, caret, new, expected) in cases {
        ui.set(input, PropertyId::Value, old);
        ui.settle();
        select(&ui, input, from..from);
        let (keys, key) = match caret > from {
            true => (caret - from, RIGHT),
            false => (from - caret, LEFT),
        };
        for _ in 0..keys {
            ui.press(window, NSEventModifierFlags::Shift, key);
        }
        let case = (old, from, caret, new);
        let selected = from.min(caret)..from.max(caret);
        assert_eq!(selection(&ui, input), selected, "{case:?}");
        ui.set(input, PropertyId::Value, new);
        ui.settle();
        assert_eq!(shown(&ui, input), new, "{case:?}");
        assert_eq!(selection(&ui, input), expected..expected, "{case:?}");
    }
    // Over the place where the selection began, to the other side and back.
    for (keys, expected) in [([LEFT, RIGHT, RIGHT], 4), ([RIGHT, LEFT, LEFT], 2)] {
        ui.set(input, PropertyId::Value, "abcdef");
        ui.settle();
        select(&ui, input, 3..3);
        for key in keys {
            ui.press(window, NSEventModifierFlags::Shift, key);
        }
        ui.set(input, PropertyId::Value, "ABCDEFGH");
        ui.settle();
        assert_eq!(selection(&ui, input), expected..expected);
    }
}

/// Has a text input rewrite what is typed into it, starting with a value and the caret
/// at a position. Gives the text and the caret after the keys.
fn typed_into(value: &str, caret: usize, keys: &str, how: fn(&str) -> String) -> (String, usize) {
    let (ui, _, input) = focused(value);
    let handled = rewrite(&ui, input, how);
    select(&ui, input, caret..caret);
    for (done, key) in keys.chars().enumerate() {
        insert(&ui, input, &key.to_string());
        ui.wait_for("the handler", || handled.get() > done);
        ui.settle();
    }
    let text = shown(&ui, input);
    assert_eq!(ui.value(input, PropertyId::Value), text.as_str().into());
    let caret = selection(&ui, input);
    assert!(caret.is_empty());
    (text, caret.end)
}

fn typing_goes_on_where_it_was_after_a_handler_rewrites() {
    let result = |text: &str, caret| (text.to_owned(), caret);
    let capitals = str::to_uppercase;
    assert_eq!(typed_into("", 0, "abc", capitals), result("ABC", 3));
    assert_eq!(typed_into("XY", 1, "ab", capitals), result("XABY", 3));
    // The caret keeps its distance from the start, also where what was before it is
    // gone.
    let digits = |typed: &str| typed.chars().filter(char::is_ascii_digit).collect();
    assert_eq!(typed_into("12", 2, "x3", digits), result("123", 3));
    assert_eq!(typed_into("12345", 2, "x6", digits), result("123645", 4));
}

/// The core sends a value only if it differs, and so does the backend: whatever
/// happens to the control else leaves the caret, the selection and a composition.
fn what_the_control_has_already_is_not_written() {
    let ui = Ui::new();
    let input = input(&ui, "abcdef");
    let label = ui.text(WidgetKind::Label, "above");
    let (window, column) = ui.window(&[label, input]);
    let confirmed = rewrite(&ui, input, str::to_owned);
    handled(ui.app.focus(input));
    ui.settle();
    select(&ui, input, 3..3);
    insert(&ui, input, "X");
    ui.wait_for("the handler", || confirmed.get() == 1);
    ui.settle();
    assert_eq!(selection(&ui, input), 4..4);
    let everything_else = |text: &str, width: f64| {
        ui.set(input, PropertyId::Placeholder, text);
        ui.set(input, PropertyId::AccessibleLabel, text);
        ui.set(label, PropertyId::Text, format!("one\n{text}"));
        ui.length(input, PropertyId::Width, width);
        let moved = ui.app.create(WidgetKind::Row).unwrap();
        handled(ui.app.append(column, moved));
        handled(ui.app.append(moved, input));
        ui.length(window, PropertyId::Width, 2.0 * width);
        ui.settle();
    };
    select(&ui, input, 1..3);
    everything_else("first", 200.0);
    assert_eq!(selection(&ui, input), 1..3);
    assert!(ui.is_focused(input));
    // The user can still take back what was typed.
    undo(&ui, input);
    ui.wait_for("the handler", || confirmed.get() == 2);
    assert_eq!(shown(&ui, input), "abcdef");
    select(&ui, input, 2..2);
    compose(&ui, input, "ni");
    everything_else("second", 250.0);
    assert_eq!(composed(&ui, input), Some(2..4));
    assert_eq!(shown(&ui, input), "abnicdef");
}

/// The application gets a text when the input method gives it, as with GTK.
fn a_composition_is_no_text_yet() {
    let (ui, _, input) = focused("abcdef");
    select(&ui, input, 3..3);
    for text in ["n", "ni", "nih", "niha"] {
        compose(&ui, input, text);
        ui.settle();
        assert_eq!(shown(&ui, input), format!("abc{text}def"));
        assert_eq!(ui.value(input, PropertyId::Value), "abcdef".into());
    }
    assert_eq!(ui.take_events(), []);
    let refused = ui.app.perform(input, &Action::Submit);
    assert!(matches!(refused, Err(ActionError::Failed(_))));
    insert(&ui, input, "你好");
    assert_eq!(ui.events(1), [change(input, "abc你好def")]);
    assert_eq!(selection(&ui, input), 5..5);
    // Given up.
    compose(&ui, input, "x");
    compose(&ui, input, "");
    ui.settle();
    assert_eq!(shown(&ui, input), "abc你好def");
    assert_eq!(ui.take_events(), []);
    // What was selected is gone with the first key.
    select(&ui, input, 3..5);
    compose(&ui, input, "z");
    assert_eq!(ui.events(1), [change(input, "abcdef")]);
    assert_eq!(composed(&ui, input), Some(3..4));
    insert(&ui, input, "z");
    assert_eq!(ui.events(1), [change(input, "abczdef")]);
}

/// No input method goes on in a text that somebody else has changed.
fn a_composition_ends_when_the_application_writes_another_text() {
    let (ui, _, input) = focused("abcdef");
    for (caret, new, expected) in [
        (3, "UVWXYZ", 3),
        (6, "longer than before", 18),
        (4, "é", 1),
        (2, "", 0),
    ] {
        ui.set(input, PropertyId::Value, "abcdef");
        ui.settle();
        select(&ui, input, caret..caret);
        compose(&ui, input, "ni");
        // The text that it has already leaves it alone.
        ui.set(input, PropertyId::Value, "abcdef");
        ui.settle();
        assert_eq!(composed(&ui, input), Some(caret..caret + 2));
        ui.set(input, PropertyId::Value, new);
        ui.settle();
        assert_eq!(shown(&ui, input), new);
        assert_eq!(composed(&ui, input), None, "{new:?}");
        assert_eq!(selection(&ui, input), expected..expected, "{new:?}");
        assert_eq!(ui.value(input, PropertyId::Value), new.into());
        assert_eq!(ui.take_events(), []);
    }
    // The next one works, also if its handler writes another text.
    let handled = rewrite(&ui, input, |typed| format!("<{typed}>"));
    compose(&ui, input, "h");
    insert(&ui, input, "好");
    ui.wait_for("the handler", || handled.get() == 1);
    ui.settle();
    assert_eq!(shown(&ui, input), "<好>");
    compose(&ui, input, "x");
    // Behind the whole text, where it was before.
    assert_eq!(composed(&ui, input), Some(3..4));
}

/// What the user sees in the text is in it when the application is told of a click.
fn a_composition_ends_when_the_user_does_something_else() {
    let ui = Ui::new();
    let [first, second] = [input(&ui, ""), input(&ui, "")];
    let button = ui.text(WidgetKind::Button, "Send");
    let checkbox = ui.text(WidgetKind::Checkbox, "Copy to me");
    let (window, _) = ui.window(&[first, second, button, checkbox]);
    for node in [first, second, checkbox] {
        ui.listen(node, EventKind::Change);
    }
    ui.listen(button, EventKind::Click);
    handled(ui.app.focus(first));
    ui.settle();
    compose(&ui, first, "안");
    ui.wait_for_mouse(window);
    ui.mouse(window, NSEventType::LeftMouseDown, ui.middle(button));
    ui.mouse(window, NSEventType::LeftMouseUp, ui.middle(button));
    let click = (button, EventKind::Click, None);
    assert_eq!(ui.events(2), [change(first, "안"), click]);
    assert_eq!(composed(&ui, first), None);
    compose(&ui, first, "녕");
    ui.app.perform(checkbox, &Action::Toggle).unwrap();
    let toggle = (checkbox, EventKind::Change, Some(true.into()));
    assert_eq!(ui.events(2), [change(first, "안녕"), toggle]);
    // Another one gets the focus.
    compose(&ui, first, "!");
    handled(ui.app.focus(second));
    assert_eq!(ui.events(1), [change(first, "안녕!")]);
    assert!(ui.is_focused(second));
    // Hidden by the application, in the middle of it.
    compose(&ui, second, "x");
    ui.set(second, PropertyId::Visible, false);
    assert_eq!(ui.events(1), [change(second, "x")]);
    assert_eq!(shown(&ui, second), "x");
}

/// What the application has written is not taken back by Command and Z: the user has
/// not done it, and the text before may be one that the application does not allow.
fn a_text_written_into_a_field_without_the_focus_cannot_be_taken_back() {
    let (ui, window, input) = focused("ab");
    select(&ui, input, 2..2);
    insert(&ui, input, "c");
    assert_eq!(ui.events(1), [change(input, "abc")]);
    ui.native(window).makeFirstResponder(None);
    ui.settle();
    ui.set(input, PropertyId::Value, "written");
    ui.settle();
    handled(ui.app.focus(input));
    ui.settle();
    // SAFETY: the action takes the sender. There may be nothing to take back.
    unsafe { editor(&ui, input).tryToPerform_with(sel!(undo:), None) };
    ui.settle();
    assert_eq!(shown(&ui, input), "written");
    assert_eq!(ui.take_events(), []);
}

/// What an agent does is an edit of the user, also where the field has no editor.
fn a_text_an_agent_writes_without_the_focus_is_taken_back_as_a_whole() {
    let (ui, window, input) = focused("ab");
    select(&ui, input, 2..2);
    insert(&ui, input, "cd");
    assert_eq!(ui.events(1), [change(input, "abcd")]);
    ui.native(window).makeFirstResponder(None);
    ui.settle();
    for text in ["by an agent", "and again"] {
        ui.app
            .perform(input, &Action::SetValue(text.into()))
            .unwrap();
        assert_eq!(ui.events(1), [change(input, text)]);
    }
    handled(ui.app.focus(input));
    ui.settle();
    // One step for each, then those of what was typed before.
    for text in ["by an agent", "abcd", "ab"] {
        undo(&ui, input);
        assert_eq!(ui.events(1), [change(input, text)]);
        assert_eq!(shown(&ui, input), text);
    }
    for text in ["abcd", "by an agent", "and again"] {
        redo(&ui, input);
        assert_eq!(ui.events(1), [change(input, text)]);
        assert_eq!(shown(&ui, input), text);
    }
    // What is typed after that is a step of its own.
    select(&ui, input, 9..9);
    insert(&ui, input, "!");
    assert_eq!(ui.events(1), [change(input, "and again!")]);
    for text in ["and again", "by an agent"] {
        undo(&ui, input);
        assert_eq!(ui.events(1), [change(input, text)]);
    }
}

fn notifications_of_other_threads_are_none_of_the_backend() {
    let (ui, _, input) = focused("abcd");
    select(&ui, input, 1..3);
    let editor = editor(&ui, input);
    // Somebody takes something back on a thread of their own.
    let post_undone = || {
        let center = NSNotificationCenter::defaultCenter();
        // SAFETY: a constant of the system, and no object.
        unsafe {
            center.postNotificationName_object(NSUndoManagerDidUndoChangeNotification, None);
        }
    };
    // The same for the selection, of the editor that has the focus here.
    let number = std::ptr::from_ref::<NSTextView>(&editor).expose_provenance();
    let post_selected = move || {
        let center = NSNotificationCenter::defaultCenter();
        let key = NSString::from_str("NSOldSelectedCharacterRange");
        // SAFETY: a range is a plain value.
        let value = unsafe { NSValue::valueWithRange(NSRange::new(3, 0)) };
        let info = NSDictionary::from_slices(&[&*key], &[value.as_ref() as &AnyObject]);
        // SAFETY: a constant of the system. The editor lives as long as the test,
        // which waits for this thread.
        unsafe {
            let editor = &*std::ptr::with_exposed_provenance::<AnyObject>(number);
            center.postNotificationName_object_userInfo(
                NSTextViewDidChangeSelectionNotification,
                Some(editor),
                Some(info.cast_unchecked()),
            );
        }
    };
    // A change that the editor has not told of, which the backend finds if it looks.
    editor.setString(&NSString::from_str("abcde"));
    select(&ui, input, 1..3);
    ui.pass();
    assert_eq!(ui.take_events(), []);
    std::thread::scope(|scope| {
        scope.spawn(post_undone);
    });
    ui.pass();
    assert_eq!(ui.take_events(), [], "the fields were looked at");
    // On this thread it does look.
    post_undone();
    assert_eq!(ui.events(1), [change(input, "abcde")]);
    // Which end of the selection the caret is at stays as it was.
    std::thread::scope(|scope| {
        scope.spawn(post_selected);
    });
    ui.set(input, PropertyId::Value, "abcdef");
    ui.settle();
    assert_eq!(selection(&ui, input), 3..3);
}

fn undo_takes_back_what_the_user_did_alone() {
    let (ui, _, input) = focused("ab");
    select(&ui, input, 2..2);
    insert(&ui, input, "c");
    assert_eq!(ui.events(1), [change(input, "abc")]);
    undo(&ui, input);
    assert_eq!(ui.events(1), [change(input, "ab")]);
    insert(&ui, input, "d");
    assert_eq!(ui.events(1), [change(input, "abd")]);
    ui.set(input, PropertyId::Value, "written");
    ui.settle();
    undo(&ui, input);
    ui.settle();
    assert_eq!(shown(&ui, input), "written");
    assert_eq!(ui.take_events(), []);
    insert(&ui, input, "!");
    assert_eq!(ui.events(1), [change(input, "written!")]);
    undo(&ui, input);
    assert_eq!(ui.events(1), [change(input, "written")]);
    // Also what an agent has done is that of a user.
    ui.app
        .perform(input, &Action::SetValue("by an agent".into()))
        .unwrap();
    assert_eq!(ui.events(1), [change(input, "by an agent")]);
    undo(&ui, input);
    assert_eq!(ui.events(1), [change(input, "written")]);
}

/// VoiceOver and dictation write a text like this.
fn a_text_from_assistive_software_is_reported() {
    let ui = Ui::new();
    let [held, other] = [input(&ui, ""), input(&ui, "")];
    ui.window(&[held, other]);
    for node in [held, other] {
        ui.listen(node, EventKind::Change);
    }
    handled(ui.app.focus(held));
    ui.settle();
    for node in [held, other] {
        // What AppKit tells of the control: its cell, or its editor.
        // SAFETY: a view takes part in the accessibility, and the value of a text is a
        // string.
        unsafe {
            let told = NSAccessibilityUnignoredDescendant(&ui.view(node)).unwrap();
            println!("told of {}", told.class().name().to_string_lossy());
            let text = NSString::from_str("spoken");
            let () = objc2::msg_send![&*told, setAccessibilityValue: &*text];
        }
        ui.settle();
        assert_eq!(shown(&ui, node), "spoken", "{:?}", node == held);
        assert_eq!(ui.take_events(), [change(node, "spoken")]);
    }
    assert!(ui.is_focused(held));
}

/// The same from outside. macOS asks the user whether a program may do that.
fn another_program_can_write_a_text() {
    let ui = Ui::new();
    let [held, other] = [input(&ui, ""), input(&ui, "")];
    let (window, _) = ui.window(&[held, other]);
    // Another program may still see the window of an earlier test.
    ui.set(window, PropertyId::Title, "From outside");
    for node in [held, other] {
        ui.listen(node, EventKind::Change);
    }
    handled(ui.app.focus(held));
    ui.settle();
    for (index, node) in [held, other].into_iter().enumerate() {
        let script = format!(
            "tell application \"System Events\" to tell (first process whose unix id is {}) \
             to set value of text field {} of window \"From outside\" to \"from outside\"",
            std::process::id(),
            index + 1
        );
        let mut script = std::process::Command::new("osascript")
            .args(["-e", &script])
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        ui.wait_for("the script", || script.try_wait().unwrap().is_some());
        let output = script.wait_with_output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{errors}");
        assert_eq!(ui.events(1), [change(node, "from outside")]);
    }
}

/// As in every field of macOS.
fn pasted_line_breaks_become_spaces() {
    let (ui, _, input) = focused("[]");
    let board = NSPasteboard::generalPasteboard();
    // SAFETY: a constant of the system.
    let kind = unsafe { NSPasteboardTypeString };
    let before = board.stringForType(kind);
    for (text, expected, caret) in [
        // A line break of Windows is two of them for AppKit.
        ("one\r\ntwo\nthree\n", "[one  two three ]", 16),
        ("\n", "[ ]", 2),
        ("a\tb  c", "[a\tb  c]", 7),
    ] {
        ui.set(input, PropertyId::Value, "[]");
        ui.settle();
        select(&ui, input, 1..1);
        board.clearContents();
        board.setString_forType(&NSString::from_str(text), kind);
        // SAFETY: the action takes the sender.
        unsafe { editor(&ui, input).paste(None) };
        ui.settle();
        assert_eq!(shown(&ui, input), expected, "{text:?}");
        assert_eq!(ui.value(input, PropertyId::Value), expected.into());
        assert_eq!(selection(&ui, input), caret..caret, "{text:?}");
    }
    board.clearContents();
    if let Some(before) = before {
        board.setString_forType(&before, kind);
    }
}

fn every_text_can_be_written_and_edited() {
    let (ui, _, input) = focused("");
    let long = "0123456789".repeat(10_000);
    for text in [
        "a\0b",
        "👩‍👩‍👧 e\u{301} \u{1f1e9}\u{1f1ea}",
        "\u{5e9}\u{5dc}\u{5d5}\u{5dd} abc",
        &long,
    ] {
        ui.set(input, PropertyId::Value, text);
        ui.settle();
        assert_eq!(shown(&ui, input), text);
        insert(&ui, input, "x");
        assert_eq!(ui.events(1), [change(input, &format!("{text}x"))]);
        let frame = ui.observe(input).frame;
        assert!(frame.width == 160.0 && frame.height < 40.0, "{frame:?}");
    }
}

fn a_text_begins_at_the_left() {
    let (ui, _, input) = focused("\u{5e9}\u{5dc}");
    let editor = editor(&ui, input);
    let direction = editor.baseWritingDirection();
    assert_eq!(direction, NSWritingDirection::LeftToRight);
}

/// They go through the control, and leave the focus and the window where they are.
fn actions_work_with_and_without_the_focus() {
    let ui = Ui::new();
    let [held, other] = [input(&ui, ""), input(&ui, "")];
    ui.window(&[held, other]);
    for node in [held, other] {
        ui.listen(node, EventKind::Change);
        ui.listen(node, EventKind::Submit);
    }
    handled(ui.app.focus(held));
    ui.settle();
    for node in [other, held] {
        for text in ["grüße 🙂", "\"quoted\" -- teh (c)", ""] {
            let set = Action::SetValue(text.into());
            ui.app.perform(node, &set).unwrap();
            assert_eq!(ui.events(1), [change(node, text)]);
            assert_eq!(shown(&ui, node), text);
            // The one that it has is no change.
            ui.app.perform(node, &set).unwrap();
            ui.settle();
            assert_eq!(ui.take_events(), []);
        }
        ui.app.perform(node, &Action::Submit).unwrap();
        assert_eq!(ui.events(1), [(node, EventKind::Submit, None)]);
        assert!(ui.is_focused(held) && !ui.is_focused(other));
    }
    assert!(!platform().isActive());
}

fn what_was_typed_stays_when_the_focus_goes() {
    let (ui, window, input) = focused("abc");
    let app: &Application = &ui.app;
    insert(&ui, input, "typed");
    assert_eq!(ui.events(1), [change(input, "typed")]);
    ui.native(window).makeFirstResponder(None);
    ui.settle();
    assert_eq!(shown(&ui, input), "typed");
    // Written while it had the focus, and nothing typed after that.
    handled(app.focus(input));
    ui.settle();
    ui.set(input, PropertyId::Value, "written");
    ui.settle();
    ui.native(window).makeFirstResponder(None);
    ui.settle();
    assert_eq!(shown(&ui, input), "written");
    assert_eq!(ui.take_events(), []);
}

/// The keys for the clipboard are those of the menu "Edit". Runs in front of all others,
/// in a process of its own.
pub fn use_the_edit_menu() {
    let (ui, window, input) = focused("abc");
    let native = ui.native(window);
    ui.wait_for("the window has the keyboard", || native.isKeyWindow());
    let command = NSEventModifierFlags::Command;
    let key = |key: Key| press_in_menu(command, key);
    key(Key("a", 0));
    ui.wait_for("all is selected", || selection(&ui, input) == (0..3));
    key(Key("x", 7));
    assert_eq!(ui.events(1), [change(input, "")]);
    key(Key("v", 9));
    assert_eq!(ui.events(1), [change(input, "abc")]);
    key(Key("a", 0));
    ui.wait_for("all is selected", || selection(&ui, input) == (0..3));
    key(Key("c", 8));
    key(Key("v", 9));
    key(Key("v", 9));
    assert_eq!(ui.events(1), [change(input, "abcabc")]);
    key(Key("z", 6));
    assert_eq!(ui.events(1), [change(input, "abc")]);
    press_in_menu(command | NSEventModifierFlags::Shift, Key("Z", 6));
    assert_eq!(ui.events(1), [change(input, "abcabc")]);
}
