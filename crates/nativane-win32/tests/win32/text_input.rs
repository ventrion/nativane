//! What the user writes, and rule 5 of the architecture document.

use std::cell::Cell;
use std::rc::Rc;

use nativane_core::{Action, EventKind, NodeId, PropertyId, Value, WidgetKind};
use nativane_win32::windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use nativane_win32::windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use nativane_win32::windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock,
};
use nativane_win32::windows::Win32::System::Ole::CF_UNICODETEXT;
use nativane_win32::windows::Win32::UI::Controls::EM_UNDO;
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_A, VK_BACK, VK_CONTROL, VK_LEFT, VK_RETURN, VK_SHIFT, VK_V, VK_Z,
};
use nativane_win32::windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;

use crate::support::{Ui, content, handled, insert, post, select, selection, send};
use crate::user::{bring_to_front, press, type_text};

fn input(ui: &Ui, value: &str) -> NodeId {
    let input = ui.node(WidgetKind::TextInput, &[(PropertyId::Value, value.into())]);
    ui.set(input, PropertyId::AccessibleLabel, "Text");
    input
}

pub fn change(node: NodeId, value: &str) -> (NodeId, EventKind, Option<Value>) {
    (node, EventKind::Change, Some(value.into()))
}

/// Has the application give an input what this makes of each text of the user.
/// Counts how often.
pub fn rewrite(ui: &Ui, input: NodeId, how: fn(&str) -> String) -> Rc<Cell<usize>> {
    let handled = Rc::new(Cell::new(0));
    let count = Rc::clone(&handled);
    let app = ui.app.downgrade();
    let handler = move |event: &nativane_core::Event| {
        let Some(Value::String(typed)) = &event.value else {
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

#[test]
fn typing_and_enter_are_reported() {
    let ui = Ui::new();
    let input = input(&ui, "ab");
    let (window, _) = ui.window(&[input]);
    ui.listen(input, EventKind::Change);
    ui.listen(input, EventKind::Submit);
    ui.settle();
    bring_to_front(&ui, window);
    handled(ui.app.focus(input));
    ui.settle();
    // What the application has written is before the caret.
    type_text("c");
    assert_eq!(ui.events(1), [change(input, "abc")]);
    press(&[], VK_RETURN);
    assert_eq!(ui.events(1), [(input, EventKind::Submit, None)]);
    // A key that is held is one Enter.
    let control = ui.handle(input);
    post(control, wm::WM_KEYDOWN, VK_RETURN.0.into(), 1 << 30);
    type_text("d");
    assert_eq!(ui.events(1), [change(input, "abcd")]);
    assert_eq!(content(control), "abcd");

    // Windows gives a control the halves of such a character one by one, and
    // nobody should see one alone.
    type_text("🙂");
    assert_eq!(ui.events(1), [change(input, "abcd🙂")]);
    press(&[], VK_BACK);
    assert_eq!(ui.events(1), [change(input, "abcd")]);
    press(&[VK_CONTROL], VK_A);
    type_text("x");
    assert_eq!(ui.events(1), [change(input, "x")]);
}

#[test]
fn ctrl_and_backspace_delete_a_word() {
    let ui = Ui::new();
    let input = input(&ui, "one two");
    let (window, _) = ui.window(&[input]);
    ui.settle();
    bring_to_front(&ui, window);
    handled(ui.app.focus(input));
    ui.settle();
    let control = ui.handle(input);
    let after = |expected: &str| {
        press(&[VK_CONTROL], VK_BACK);
        type_text("!");
        ui.wait_for("the letter", || content(control).contains('!'));
        assert_eq!(content(control), expected);
        press(&[], VK_BACK);
        ui.wait_for("no letter", || !content(control).contains('!'));
    };
    after("one !");
    after("!");
    ui.set(input, PropertyId::Value, "one two  ");
    ui.settle();
    after("one !");
    // Only what is selected, if anything is.
    ui.set(input, PropertyId::Value, "one two");
    ui.settle();
    select(control, 1, 2);
    after("o!e two");
}

#[test]
fn changes_by_the_application_are_not_reported() {
    let ui = Ui::new();
    let input = input(&ui, "start");
    let checkbox = ui.node(WidgetKind::Checkbox, &[(PropertyId::Checked, true.into())]);
    let (window, _) = ui.window(&[input, checkbox]);
    ui.listen(input, EventKind::Change);
    ui.listen(checkbox, EventKind::Change);
    ui.settle();
    let control = ui.handle(input);
    assert_eq!(content(control), "start");
    assert_eq!(send(ui.handle(checkbox), wm::BM_GETCHECK, 0, 0), 1);
    for value in ["other", "", "again\0with a zero"] {
        ui.set(input, PropertyId::Value, value);
        ui.set(checkbox, PropertyId::Checked, value.is_empty());
        ui.settle();
    }
    assert_eq!(content(control), "again\u{fffd}with a zero");
    // Somebody tells of a change long after it was made.
    let (what, control) = ((wm::EN_CHANGE << 16) as usize, control.0 as isize);
    send(ui.handle(window), wm::WM_COMMAND, what, control);
    let checkbox = ui.handle(checkbox).0 as isize;
    send(ui.handle(window), wm::WM_COMMAND, 0, checkbox);
    ui.settle();
    assert_eq!(ui.take_events(), []);
    assert_eq!(
        ui.value(input, PropertyId::Value),
        "again\0with a zero".into()
    );
}

#[test]
fn a_new_value_keeps_the_caret_and_drops_the_selection() {
    let ui = Ui::new();
    let input = input(&ui, "");
    let (window, _) = ui.window(&[input]);
    ui.settle();
    handled(ui.app.focus(input));
    ui.settle();
    let control = ui.handle(input);
    // The old value, where the user began to select and where the caret is, the
    // new value and where the caret is then. Windows counts UTF-16 units.
    let cases = [
        ("abcdef", (6, 6), "ab", 2),
        ("ééé", (3, 3), "éééééé", 6),
        ("abcdef", (2, 2), "xyzxyzxyz", 2),
        ("abcdef", (4, 4), "ab", 2),
        ("abcdef", (1, 4), "ABCDEFGH", 4),
        ("abcdef", (1, 6), "ABCDEFGH", 8),
        // Two units each, so the caret is behind one character.
        ("🙂🙂", (2, 2), "abc", 1),
        ("abc", (1, 1), "🙂🙂", 2),
        // An accent is a character of its own.
        ("e\u{301}x", (2, 2), "abcd", 2),
        (
            "a\u{5d0}\u{5d1}c",
            (3, 3),
            "\u{5d0}\u{5d1}\u{5d2}\u{5d3}",
            3,
        ),
    ];
    for (old, (from, caret), new, expected) in cases {
        ui.set(input, PropertyId::Value, old);
        ui.settle();
        select(control, from, caret);
        ui.set(input, PropertyId::Value, new);
        ui.settle();
        let case = (old, from, caret, new);
        assert_eq!(content(control), new, "{case:?}");
        assert_eq!(selection(control), (expected, expected), "{case:?}");
    }

    // With the keys, the caret can be at the beginning of the selection.
    bring_to_front(&ui, window);
    for (from, keys, expected) in [(4, 3, 1), (6, 6, 0), (5, 1, 4)] {
        ui.set(input, PropertyId::Value, "abcdef");
        ui.settle();
        select(control, from, from);
        for _ in 0..keys {
            press(&[VK_SHIFT], VK_LEFT);
        }
        ui.wait_for("the selection", || selection(control) == (expected, from));
        ui.set(input, PropertyId::Value, "ABCDEFGH");
        ui.settle();
        assert_eq!(selection(control), (expected, expected), "{from}");
    }
}

/// Has a text input rewrite what is typed into it, starting with a value and the
/// caret at a position. Gives the text and the caret after the keys.
fn typed_into(value: &str, caret: usize, keys: &str, how: fn(&str) -> String) -> (String, usize) {
    let ui = Ui::new();
    let input = input(&ui, value);
    let (window, _) = ui.window(&[input]);
    let handled = rewrite(&ui, input, how);
    ui.settle();
    bring_to_front(&ui, window);
    ui.app.focus(input).unwrap();
    ui.settle();
    let control = ui.handle(input);
    select(control, caret, caret);
    for (done, key) in keys.chars().enumerate() {
        type_text(&key.to_string());
        ui.wait_for("the handler", || handled.get() > done);
        ui.settle();
    }
    let text = content(control);
    assert_eq!(ui.value(input, PropertyId::Value), text.as_str().into());
    let (start, end) = selection(control);
    assert_eq!(start, end);
    (text, end)
}

#[test]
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
/// happens to the control else leaves the caret and the selection.
#[test]
fn what_the_control_has_already_is_not_written() {
    let ui = Ui::new();
    let input = input(&ui, "abcdef");
    let label = ui.text(WidgetKind::Label, "above");
    let (window, column) = ui.window(&[label, input]);
    let confirmed = rewrite(&ui, input, str::to_owned);
    ui.settle();
    handled(ui.app.focus(input));
    ui.settle();
    let control = ui.handle(input);
    select(control, 3, 3);
    insert(control, "X");
    ui.wait_for("the handler", || confirmed.get() == 1);
    ui.settle();
    assert_eq!(selection(control), (4, 4));
    select(control, 1, 3);
    ui.set(input, PropertyId::Placeholder, "hint");
    ui.set(input, PropertyId::AccessibleLabel, "Another");
    ui.set(label, PropertyId::Text, "one\ntwo");
    ui.length(input, PropertyId::Width, 200.0);
    let moved = ui.app.create(WidgetKind::Row).unwrap();
    handled(ui.app.append(column, moved));
    handled(ui.app.append(moved, input));
    ui.length(window, PropertyId::Width, 400.0);
    ui.settle();
    assert_eq!(selection(control), (1, 3));
    assert!(ui.is_focused(input));
    // The user can still take back what was typed.
    send(control, EM_UNDO, 0, 0);
    ui.wait_for("the handler", || confirmed.get() == 2);
    assert_eq!(content(control), "abcdef");
}

/// What the application has written is not taken back by Ctrl+Z: the user has not
/// done it, and the text before may be one that the application does not allow.
#[test]
fn undo_takes_back_what_the_user_did_alone() {
    let ui = Ui::new();
    let input = input(&ui, "ab");
    let (window, _) = ui.window(&[input]);
    ui.listen(input, EventKind::Change);
    ui.settle();
    bring_to_front(&ui, window);
    handled(ui.app.focus(input));
    ui.settle();
    type_text("c");
    assert_eq!(ui.events(1), [change(input, "abc")]);
    press(&[VK_CONTROL], VK_Z);
    assert_eq!(ui.events(1), [change(input, "ab")]);
    type_text("d");
    assert_eq!(ui.events(1), [change(input, "abd")]);
    ui.set(input, PropertyId::Value, "written");
    ui.settle();
    press(&[VK_CONTROL], VK_Z);
    type_text("!");
    assert_eq!(ui.events(1), [change(input, "written!")]);
}

pub fn copy(text: &str) {
    let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
    // SAFETY: the memory is as large as the text, and belongs to the clipboard once
    // it has it. The clipboard is closed.
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, 2 * text.len()).unwrap();
        let place = GlobalLock(memory).cast::<u16>();
        place.copy_from_nonoverlapping(text.as_ptr(), text.len());
        let _ = GlobalUnlock(memory);
        // Another process may look at it just now.
        while OpenClipboard(None).is_err() {
            std::thread::yield_now();
        }
        EmptyClipboard().unwrap();
        SetClipboardData(CF_UNICODETEXT.0.into(), Some(HANDLE(memory.0))).unwrap();
        CloseClipboard().unwrap();
    }
}

/// A TextInput has one line. The control of Windows would drop everything from the
/// first line break on.
#[test]
fn line_breaks_are_taken_out_of_what_is_pasted() {
    let ui = Ui::new();
    let input = input(&ui, "a\r\nb");
    let (window, _) = ui.window(&[input]);
    ui.listen(input, EventKind::Change);
    ui.settle();
    bring_to_front(&ui, window);
    handled(ui.app.focus(input));
    ui.settle();
    let control = ui.handle(input);
    assert_eq!(content(control), "ab");
    for (pasted, expected) in [
        ("x\r\ny", "axyb"),
        ("1\n\n2\n", "a12b"),
        ("plain", "aplainb"),
    ] {
        // The control forgets what could be undone.
        for value in ["", "ab"] {
            ui.set(input, PropertyId::Value, value);
            ui.settle();
        }
        select(control, 1, 1);
        copy(pasted);
        press(&[VK_CONTROL], VK_V);
        assert_eq!(ui.events(1), [change(input, expected)], "{pasted:?}");
        press(&[VK_CONTROL], VK_Z);
        assert_eq!(ui.events(1), [change(input, "ab")], "{pasted:?}");
    }
    ui.set(input, PropertyId::Value, "a1234b");
    ui.settle();
    // It replaces the selection, and nothing is left if it had only line breaks.
    copy("\r\n");
    select(control, 1, 5);
    press(&[VK_CONTROL], VK_V);
    assert_eq!(ui.events(1), [change(input, "ab")]);
    type_text("-");
    assert_eq!(ui.events(1), [change(input, "a-b")]);

    let action = Action::SetValue("e\r\nf\ng".into());
    ui.app.perform(input, &action).unwrap();
    ui.settle();
    assert_eq!(ui.take_events(), [change(input, "efg")]);
    assert_eq!(content(control), "efg");
}

/// Windows lets a user type no more than 32,767 letters, unless told otherwise.
#[test]
fn a_long_text_can_be_edited() {
    let ui = Ui::new();
    let long = "0123456789".repeat(10_000);
    let input = input(&ui, &long);
    let label = ui.text(WidgetKind::Label, &long);
    let button = ui.text(WidgetKind::Button, &long);
    let (window, _) = ui.window(&[input, label, button]);
    ui.listen(input, EventKind::Change);
    ui.settle();
    bring_to_front(&ui, window);
    handled(ui.app.focus(input));
    ui.settle();
    type_text("x");
    assert_eq!(ui.events(1), [change(input, &format!("{long}x"))]);
    assert_eq!(
        ui.observe(input).content_size.width,
        ui.observe(input).frame.width
    );
}

/// A text that nobody edits shows its beginning. Once the application gives the
/// input the focus, typing goes on behind it, unless the user was there before.
#[test]
fn the_caret_is_behind_the_text_when_the_application_gives_the_focus() {
    let ui = Ui::new();
    let input = input(&ui, "written");
    let button = ui.text(WidgetKind::Button, "Other");
    ui.window(&[input, button]);
    ui.settle();
    let control = ui.handle(input);
    assert_eq!(selection(control), (0, 0));
    handled(ui.app.focus(input));
    ui.settle();
    assert_eq!(selection(control), (7, 7));
    select(control, 2, 2);
    for node in [button, input] {
        handled(ui.app.focus(node));
        ui.settle();
    }
    assert_eq!(selection(control), (2, 2));
}

const COMMIT: usize = 5;

/// Does what an input method does: when its control loses the focus or gets another
/// text, it puts in what it has composed so far. Once.
unsafe extern "system" fn commit(
    control: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    on: usize,
) -> LRESULT {
    if message as usize == on {
        // SAFETY: the procedure is there, and is replaced by itself.
        unsafe { SetWindowSubclass(control, Some(commit), COMMIT, 0) }.unwrap();
        insert(control, " committed");
    }
    // SAFETY: with what this function was called with.
    unsafe { DefSubclassProc(control, message, wparam, lparam) }
}

#[test]
fn input_that_a_change_to_the_control_itself_causes_is_pushed_afterwards() {
    let ui = Ui::new();
    let row = ui.app.create(WidgetKind::Row).unwrap();
    let names = ["hidden", "disabled", "removed", "elsewhere", "rewritten"];
    let inputs = names.map(|name| input(&ui, name));
    let other = ui.text(WidgetKind::Label, "Another window");
    let (_, elsewhere) = ui.window(&[other]);
    // The last one is active, and has the focus.
    let (_, column) = ui.window(&inputs);
    handled(ui.app.append(column, row));
    ui.settle();
    for (case, input) in names.into_iter().zip(inputs) {
        ui.listen(input, EventKind::Change);
        handled(ui.app.focus(input));
        ui.settle();
        let control = ui.handle(input);
        let on = if case == "rewritten" {
            // When the caret has been put behind the new text.
            nativane_win32::windows::Win32::UI::Controls::EM_SCROLLCARET
        } else {
            wm::WM_KILLFOCUS
        };
        // SAFETY: the procedure is a function of this module.
        unsafe { SetWindowSubclass(control, Some(commit), COMMIT, on as usize) }.unwrap();
        match case {
            "hidden" => ui.set(input, PropertyId::Visible, false),
            "disabled" => ui.set(input, PropertyId::Enabled, false),
            "removed" => handled(ui.app.detach(input)),
            "elsewhere" => handled(ui.app.append(elsewhere, input)),
            _ => ui.set(input, PropertyId::Value, "newer"),
        }
        ui.settle();
        let written = if case == "rewritten" { "newer" } else { case };
        let expected = format!("{written} committed");
        assert_eq!(content(control), expected, "{case}");
        assert_eq!(ui.take_events(), [change(input, &expected)], "{case}");
        let value = ui.value(input, PropertyId::Value);
        assert_eq!(value, expected.as_str().into(), "{case}");
    }
}

/// A text control tells the window that it was made in, also when it is in
/// another since, and that one can be gone.
#[test]
fn a_control_that_has_left_a_window_that_is_closed_is_still_heard() {
    let ui = Ui::new();
    let input = input(&ui, "");
    let checkbox = ui.text(WidgetKind::Checkbox, "Check");
    let button = ui.text(WidgetKind::Button, "Button");
    ui.listen(input, EventKind::Change);
    ui.listen(checkbox, EventKind::Change);
    ui.listen(button, EventKind::Click);
    let (first, _) = ui.window(&[input, checkbox, button]);
    ui.settle();
    let label = ui.text(WidgetKind::Label, "Another window");
    let (_, second) = ui.window(&[label]);
    ui.settle();
    for node in [input, checkbox, button] {
        handled(ui.app.append(second, node));
    }
    ui.settle();
    handled(ui.app.close(first));
    ui.settle();
    insert(ui.handle(input), "x");
    send(ui.handle(checkbox), wm::BM_CLICK, 0, 0);
    send(ui.handle(button), wm::BM_CLICK, 0, 0);
    ui.settle();
    let expected = [
        change(input, "x"),
        (checkbox, EventKind::Change, Some(true.into())),
        (button, EventKind::Click, None),
    ];
    assert_eq!(ui.take_events(), expected);
    assert_eq!(ui.value(input, PropertyId::Value), "x".into());
}

#[test]
fn a_caret_can_be_moved_with_the_keys() {
    let ui = Ui::new();
    let first = input(&ui, "ab");
    let second = input(&ui, "");
    let (window, _) = ui.window(&[first, second]);
    ui.listen(first, EventKind::Change);
    ui.settle();
    bring_to_front(&ui, window);
    handled(ui.app.focus(first));
    ui.settle();
    // The arrow keys do not leave it, unlike those of a button.
    press(&[], VK_LEFT);
    press(&[], VK_LEFT);
    press(&[], VK_LEFT);
    type_text("-");
    assert_eq!(ui.events(1), [change(first, "-ab")]);
    assert!(ui.is_focused(first));
}
