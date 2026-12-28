//! Messages as windows of Windows: what is in them, their size, and what answers them.

use nativane_core::{Action, Answer, EventKind, NodeId, PropertyId, WidgetKind};
use nativane_win32::windows::Win32::Foundation::{HWND, RECT};
use nativane_win32::windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
};
use nativane_win32::windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation};
use nativane_win32::windows::Win32::UI::Controls::EM_GETFIRSTVISIBLELINE;
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, IsWindowEnabled, VK_ESCAPE, VK_NEXT, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB,
};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;

use crate::common::layout::rescale;
use crate::common::message::{ask, button, buttons, parts};
use crate::support::{Ui, content, handled, outer, send};
use crate::user::{bring_to_front, click, hold, press, release};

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

/// A window with a button that has the focus.
fn owner(ui: &Ui) -> (NodeId, NodeId) {
    let below = ui.text(WidgetKind::Button, "Delete...");
    ui.listen(below, EventKind::Click);
    let (window, _) = ui.window(&[below]);
    ui.set(window, PropertyId::Title, "Notes");
    ui.length(window, PropertyId::Width, 400.0);
    ui.length(window, PropertyId::Height, 300.0);
    ui.settle();
    bring_to_front(ui, window);
    handled(ui.app.focus(below));
    ui.settle();
    (window, below)
}

#[track_caller]
fn expect(ui: &Ui, message: NodeId, answer: EventKind) {
    let events = ui.events(1);
    let events: Vec<_> = events
        .iter()
        .map(|(node, kind, _)| (*node, *kind))
        .collect();
    assert_eq!(events, [(message, answer)]);
    assert!(ui.app.parent(message).is_err(), "it is gone");
}

/// Lets what waits arrive, and finds no answer.
#[track_caller]
fn expect_none(ui: &Ui) {
    // A key that the window has no use for comes after those before it.
    ui.settle();
    assert_eq!(ui.take_events(), []);
}

fn focused() -> HWND {
    // SAFETY: takes nothing.
    unsafe { GetFocus() }
}

fn is_enabled(window: HWND) -> bool {
    // SAFETY: takes a handle.
    unsafe { IsWindowEnabled(window) }.as_bool()
}

fn is_marked(button: HWND) -> bool {
    // SAFETY: takes a handle.
    let style = unsafe { wm::GetWindowLongPtrW(button, wm::GWL_STYLE) };
    style & wm::BS_TYPEMASK as isize == wm::BS_DEFPUSHBUTTON as isize
}

fn can_be_closed(window: HWND) -> bool {
    // SAFETY: takes handles, valid or not.
    let state = unsafe {
        let menu = wm::GetSystemMenu(window, false);
        wm::GetMenuState(menu, wm::SC_CLOSE, wm::MF_BYCOMMAND)
    };
    state & wm::MF_GRAYED.0 == 0
}

#[test]
fn a_message_is_built_like_a_task_dialog() {
    let ui = Ui::new();
    let (window, _) = owner(&ui);
    let message = ask(&ui, window, &ALL);
    ui.settle();
    let (handle, below) = (ui.handle(message), ui.handle(window));
    // SAFETY: takes a handle.
    let above = unsafe { wm::GetWindow(handle, wm::GW_OWNER) };
    assert_eq!(above.unwrap(), below);
    assert!(!is_enabled(below));
    assert_eq!(content(handle), "Notes");
    ui.set(window, PropertyId::Title, "Notes 2");
    ui.settle();
    assert_eq!(content(handle), "Notes 2");
    // The user cannot give it another size, only move it.
    // SAFETY: takes a handle.
    let style = unsafe { wm::GetWindowLongPtrW(handle, wm::GWL_STYLE) } as u32;
    assert_eq!(style & wm::WS_THICKFRAME.0, 0);
    assert_eq!(style & wm::WS_CAPTION.0, wm::WS_CAPTION.0);

    let parts = parts(handle);
    let texts: Vec<_> = parts.iter().map(|(_, text, _)| text.as_str()).collect();
    // Doubled, an `&` is shown as one in a button. The texts show each.
    let wanted = [ALL[0].1, ALL[1].1, "Save R&&D", "Don't save", "Cancel"];
    assert_eq!(texts, wanted);
    // From the top down, then along the strip, which ends at the right.
    let places: Vec<RECT> = parts.iter().map(|(_, _, place)| *place).collect();
    assert!(places[0].bottom < places[1].top && places[1].bottom < places[2].top);
    for pair in places[2..].windows(2) {
        assert_eq!(pair[0].top, pair[1].top);
        assert_eq!(pair[1].left - pair[0].right, 7);
    }
    let inside = outer(handle);
    for place in &places {
        assert!(inside.left < place.left && place.right < inside.right);
        assert!(inside.top < place.top && place.bottom < inside.bottom);
    }
    assert_eq!(places[4].right, places[0].right);

    assert_eq!(focused(), button(handle, "Save R&&D"));
    assert!(is_marked(focused()));
    assert!(!is_marked(button(handle, "Cancel")));
    press(&[], VK_TAB);
    ui.wait_for("Tab", || focused() == button(handle, "Don't save"));
    assert!(is_marked(focused()) && is_marked(button(handle, "Save R&&D")));
    press(&[], VK_RIGHT);
    ui.wait_for("an arrow", || focused() == button(handle, "Cancel"));
    press(&[], VK_TAB);
    ui.wait_for("the first", || focused() == button(handle, "Save R&&D"));
    press(&[VK_SHIFT], VK_TAB);
    ui.wait_for("the last", || focused() == button(handle, "Cancel"));

    // As large as the inspection says, and in its picture.
    let size = ui.observe(message).frame;
    let picture = ui.picture(message);
    assert_eq!(picture.len() as f64, size.height);
    assert_eq!(picture[0].len() as f64, size.width);
    assert!(ui.app.close(message).is_err());
    ui.app.destroy(message).unwrap();
    ui.settle();
    assert_eq!(ui.take_events(), []);
    assert!(is_enabled(below));
}

#[test]
fn a_click_answers_once() {
    let ui = Ui::new();
    let (window, below) = owner(&ui);
    let answers = [
        ("Save R&&D", EventKind::Confirm),
        ("Don't save", EventKind::Reject),
        ("Cancel", EventKind::Cancel),
    ];
    for (label, answer) in answers {
        let message = ask(&ui, window, &ALL);
        ui.settle();
        bring_to_front(&ui, message);
        click(button(ui.handle(message), label), 2);
        expect(&ui, message, answer);
        assert!(ui.is_focused(below), "the focus is back");
    }
    // What the inspection asks for goes through the button.
    let message = ask(&ui, window, &ALL[..3]);
    ui.settle();
    let missing = ui.app.perform(message, &Action::Answer(Answer::Cancel));
    assert!(missing.is_err());
    ui.app
        .perform(message, &Action::Answer(Answer::Confirm))
        .unwrap();
    expect(&ui, message, EventKind::Confirm);
}

#[test]
fn enter_and_escape_answer_as_the_core_says() {
    let ui = Ui::new();
    let (window, _) = owner(&ui);
    let [title, text, confirm, reject, cancel] = ALL;

    let message = ask(&ui, window, &ALL);
    ui.settle();
    press(&[], VK_RETURN);
    expect(&ui, message, EventKind::Confirm);
    let message = ask(&ui, window, &ALL);
    ui.settle();
    press(&[], VK_TAB);
    press(&[], VK_RETURN);
    expect(&ui, message, EventKind::Reject);
    let message = ask(&ui, window, &ALL);
    ui.settle();
    press(&[], VK_TAB);
    press(&[], VK_SPACE);
    expect(&ui, message, EventKind::Reject);

    for (answers, escape) in [
        (
            &[title, confirm, reject, cancel][..],
            Some(EventKind::Cancel),
        ),
        (&[title, text, confirm], Some(EventKind::Confirm)),
        (&[text, confirm, reject], None),
    ] {
        let message = ask(&ui, window, answers);
        ui.settle();
        assert_eq!(can_be_closed(ui.handle(message)), escape.is_some());
        press(&[], VK_ESCAPE);
        if let Some(answer) = escape {
            expect(&ui, message, answer);
        } else {
            press(&[], VK_TAB);
            let reject = button(ui.handle(message), "Don't save");
            ui.wait_for("a key after it", || focused() == reject);
            send(ui.handle(message), wm::WM_CLOSE, 0, 0);
            expect_none(&ui);
            press(&[], VK_RETURN);
            expect(&ui, message, EventKind::Reject);
        }
    }
    // The button of the frame.
    let message = ask(&ui, window, &ALL);
    ui.settle();
    let close = wm::SC_CLOSE as usize;
    send(ui.handle(message), wm::WM_SYSCOMMAND, close, 0);
    expect(&ui, message, EventKind::Cancel);
}

#[test]
fn a_key_that_is_held_down_answers_nothing() {
    let ui = Ui::new();
    let (window, below) = owner(&ui);
    // The same key opens it, and is still down when it is there.
    hold(VK_RETURN, 1);
    assert_eq!(ui.events(1)[0].0, below);
    for key in [VK_RETURN, VK_SPACE, VK_ESCAPE] {
        if key != VK_RETURN {
            hold(key, 1);
            ui.settle();
        }
        let message = ask(&ui, window, &ALL);
        ui.settle();
        let save = button(ui.handle(message), "Save R&&D");
        ui.wait_for("the message", || focused() == save);
        hold(key, 3);
        release(key);
        // Something that arrives after it.
        press(&[], VK_TAB);
        let reject = button(ui.handle(message), "Don't save");
        ui.wait_for("a key after it", || focused() == reject);
        expect_none(&ui);
        press(&[], key);
        let answer = match key {
            VK_ESCAPE => EventKind::Cancel,
            _ => EventKind::Reject,
        };
        expect(&ui, message, answer);
        ui.settle();
        ui.take_events();
    }
}

#[test]
fn a_message_that_is_open_shows_every_change() {
    let ui = Ui::new();
    let (window, _) = owner(&ui);
    let message = ask(&ui, window, &[(PropertyId::Title, "Again?")]);
    ui.settle();
    let handle = ui.handle(message);
    assert_eq!(buttons(handle), ["OK"]);
    let before = outer(handle);
    ui.set(message, PropertyId::Reject, "No");
    ui.set(message, PropertyId::Confirm, "Delete (5)");
    ui.settle();
    assert_eq!(buttons(handle), ["Delete (5)", "No"]);
    assert_eq!(focused(), button(handle, "Delete (5)"));
    assert_eq!(outer(handle), before, "there was room");

    // The button with the focus goes.
    press(&[], VK_TAB);
    ui.wait_for("Tab", || focused() == button(handle, "No"));
    ui.set(message, PropertyId::Reject, "");
    ui.settle();
    assert_eq!(buttons(handle), ["Delete (5)"]);
    assert_eq!(focused(), button(handle, "Delete (5)"));

    let long = "Delete all that is in this folder now and for good, as I know best";
    ui.set(message, PropertyId::Confirm, long);
    ui.set(message, PropertyId::Text, "one\ntwo\nthree\nfour");
    ui.settle();
    let after = outer(handle);
    assert_eq!((after.left, after.top), (before.left, before.top));
    assert!(after.right > before.right && after.bottom > before.bottom + 40);
    ui.set(message, PropertyId::Title, "");
    ui.settle();
    let texts: Vec<_> = parts(handle).into_iter().map(|part| part.1).collect();
    assert_eq!(texts, ["one\ntwo\nthree\nfour", long]);

    ui.set(message, PropertyId::Visible, false);
    ui.settle();
    assert!(is_enabled(ui.handle(window)));
    ui.set(message, PropertyId::Visible, true);
    ui.settle();
    press(&[], VK_RETURN);
    expect(&ui, message, EventKind::Confirm);
}

/// What does not fit on the screen: a text scrolls, and buttons are below each other.
#[test]
fn the_buttons_of_a_long_message_are_on_the_screen() {
    let ui = Ui::new();
    let (window, _) = owner(&ui);
    let text = "A long line of words. ".repeat(900) + &"x".repeat(2000);
    let message = ask(&ui, window, &ALL);
    ui.set(message, PropertyId::Text, text.as_str());
    ui.set(message, PropertyId::Reject, "Do not save it ".repeat(20));
    ui.settle();
    let handle = ui.handle(message);
    let (whole, parts) = (outer(handle), parts(handle));
    // SAFETY: takes a constant.
    let screen = unsafe {
        let of = |index| wm::GetSystemMetrics(index);
        (of(wm::SM_CXSCREEN), of(wm::SM_CYSCREEN))
    };
    assert!(whole.left >= 0 && whole.top >= 0, "{whole:?}");
    assert!(
        whole.right <= screen.0 && whole.bottom <= screen.1,
        "{whole:?}"
    );
    for (_, _, place) in &parts {
        assert!(place.right < whole.right && place.bottom < whole.bottom);
    }
    let field = parts[1].0;
    assert_eq!(content(field), text);
    let is_scrolled = || {
        let mut from = 0;
        // SAFETY: takes a handle, and a place for the answer.
        unsafe {
            let lines = wm::SendMessageW(field, EM_GETFIRSTVISIBLELINE, None, None);
            from += lines.0;
        }
        from > 0
    };
    assert!(!is_scrolled());
    // The user reaches it with Tab, scrolls, and goes on.
    press(&[VK_SHIFT], VK_TAB);
    ui.wait_for("the text", || focused() == field);
    press(&[], VK_NEXT);
    ui.wait_for("a page further", is_scrolled);
    press(&[], VK_TAB);
    ui.wait_for("the buttons", || focused() == button(handle, "Save R&&D"));
    press(&[VK_SHIFT], VK_TAB);
    ui.wait_for("the text again", || focused() == field);
    press(&[], VK_RETURN);
    expect(&ui, message, EventKind::Confirm);

    // Short again, it is a text like any other.
    let message = ask(&ui, window, &ALL);
    ui.set(message, PropertyId::Text, text.as_str());
    ui.settle();
    ui.set(message, PropertyId::Text, "short");
    ui.settle();
    assert!(outer(ui.handle(message)).bottom - outer(ui.handle(message)).top < 250);
    assert_eq!(
        crate::common::message::parts(ui.handle(message))[1].1,
        "short"
    );
}

#[test]
fn a_message_follows_the_scale() {
    let ui = Ui::new();
    let (window, _) = owner(&ui);
    let message = ask(&ui, window, &ALL);
    ui.settle();
    let handle = ui.handle(message);
    let (before, small) = (ui.observe(message).frame, outer(button(handle, "Cancel")));
    rescale(&ui, message, 192);
    ui.settle();
    let (after, large) = (ui.observe(message).frame, outer(button(handle, "Cancel")));
    // Texts are not exactly twice as wide.
    assert!((after.width - before.width).abs() < 20.0, "{after:?}");
    assert!((after.height - before.height).abs() < 10.0, "{after:?}");
    assert_eq!(large.right - large.left, 2 * (small.right - small.left));
    press(&[], VK_RETURN);
    expect(&ui, message, EventKind::Confirm);
}

#[test]
fn messages_over_two_windows_are_answered_in_any_order() {
    let ui = Ui::new();
    let (first, _) = owner(&ui);
    let (second, _) = owner(&ui);
    let [one, other] = [first, second].map(|window| ask(&ui, window, &ALL));
    ui.settle();
    bring_to_front(&ui, one);
    press(&[], VK_RETURN);
    expect(&ui, one, EventKind::Confirm);
    // The first is done with while the other is still there.
    assert!(is_enabled(ui.handle(first)) && !is_enabled(ui.handle(second)));
    // One that goes with its window has no answer.
    let last = ask(&ui, first, &ALL);
    ui.settle();
    ui.app.destroy(first).unwrap();
    ui.settle();
    assert!(ui.app.parent(last).is_err());
    ui.app.quit();
    ui.wait_for("the end", || ui.app.is_finished());
    assert!(ui.app.parent(other).is_err());
    assert_eq!(ui.take_events(), []);
}

#[test]
fn a_screen_reader_is_told_the_question() {
    let ui = Ui::new();
    let (window, _) = owner(&ui);
    let message = ask(&ui, window, &ALL);
    ui.settle();
    // SAFETY: the calls of COM are made on this thread, for windows that are there.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap();
        let handle = ui.handle(message);
        let name = |window| {
            let element = automation.ElementFromHandle(window).unwrap();
            element.CurrentName().unwrap()
        };
        assert_eq!(name(handle), ALL[0].1);
        let names: Vec<_> = parts(handle).iter().map(|part| name(part.0)).collect();
        assert_eq!(names, ALL.map(|(_, text)| text));
        ui.set(message, PropertyId::AccessibleLabel, "Before you go");
        ui.settle();
        assert_eq!(name(handle), "Before you go");
    }
}
