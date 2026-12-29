//! Copying a text for other programs and reading theirs. None of this touches the clipboard
//! of the user: the applications here have one of this process, as `NATIVANE_BACKGROUND`
//! asks for it, and what is asked for that of the user finds another one, see
//! [`crate::support::use_a_clipboard_of_its_own`].

use std::cell::RefCell;
use std::rc::Rc;

use nativane_core::WidgetKind;
use objc2::rc::Retained;
use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
use objc2_foundation::{NSData, NSString};

use crate::support::{Test, Ui, handled, in_its_own_process, questions_to_the_clipboard};

crate::tests![
    an_application_pastes_what_it_has_copied,
    another_program_gets_what_was_copied,
    the_text_of_another_program_is_pasted,
    something_else_or_nothing_is_an_empty_text,
    an_application_of_the_user_has_the_clipboard_of_the_user,
];

/// Those that need a clipboard of macOS.
pub const WITH_A_SERVER: &[&str] = &[
    "another_program_gets_what_was_copied",
    "the_text_of_another_program_is_pasted",
    "something_else_or_nothing_is_an_empty_text",
    "an_application_of_the_user_has_the_clipboard_of_the_user",
];

pub const CHILDREN: &[Test] = &[("use_that_of_the_user", use_that_of_the_user)];

/// The one of this process.
fn own() -> Retained<NSPasteboard> {
    let name = format!("dev.nativane.{}", std::process::id());
    NSPasteboard::pasteboardWithName(&NSString::from_str(&name))
}

fn text_on(board: &NSPasteboard) -> Option<Retained<NSString>> {
    // SAFETY: a constant of AppKit.
    board.stringForType(unsafe { NSPasteboardTypeString })
}

fn give(text: &NSString) {
    let board = own();
    board.clearContents();
    // SAFETY: a constant of AppKit.
    assert!(board.setString_forType(text, unsafe { NSPasteboardTypeString }));
}

fn paste(ui: &Ui) -> String {
    let pasted: Rc<RefCell<Vec<String>>> = Rc::default();
    let note = Rc::clone(&pasted);
    let paste = move |text| note.borrow_mut().push(text);
    handled(ui.app.paste_text(paste));
    assert!(pasted.borrow().is_empty());
    ui.wait_for("the answer", || !pasted.borrow().is_empty());
    let mut pasted = pasted.take();
    assert_eq!(pasted.len(), 1);
    pasted.remove(0)
}

/// Also in a process for which macOS has none.
fn an_application_pastes_what_it_has_copied() {
    let ui = Ui::new();
    for text in ["a\nb\u{1F600}", "", "last"] {
        handled(ui.app.copy_text(text));
        assert_eq!(paste(&ui), text);
    }
    ui.settle();
}

fn another_program_gets_what_was_copied() {
    let ui = Ui::new();
    let users = NSPasteboard::generalPasteboard();
    users.clearContents();
    // SAFETY: a constant of AppKit.
    let kind = unsafe { NSPasteboardTypeString };
    assert!(users.setString_forType(&NSString::from_str("of the user"), kind));
    let long = "0123456789 \u{e4}\u{1F600}\n".repeat(600_000);
    for text in ["https://example.org/?a=1", "a\n\nb\u{1F600}\n", &long, ""] {
        handled(ui.app.copy_text(text));
        assert!(paste(&ui) == text, "in the application");
        let found = text_on(&own()).map(|text| text.to_string());
        assert!(
            found.unwrap_or_default() == text,
            "in another program, of {} bytes",
            text.len()
        );
    }
    ui.settle();
    // AppKit itself asks for that one, up to macOS 26 whenever the loop starts.
    assert_eq!(text_on(&users).unwrap().to_string(), "of the user");
    users.clearContents();
}

fn the_text_of_another_program_is_pasted() {
    let ui = Ui::new();
    give(&NSString::from_str("a\r\nb\rc\n\0\u{1F600}"));
    assert_eq!(paste(&ui), "a\nb\nc\n\u{1F600}");
    let units = [0x61, 0xd83d, 0x62];
    // SAFETY: the units are there for the call, which copies them.
    let half = unsafe {
        let start = std::ptr::NonNull::from(&units).cast();
        NSString::initWithCharacters_length(objc2::AnyThread::alloc(), start, units.len())
    };
    give(&half);
    // Up to macOS 26 such a text is lost on its way to the clipboard.
    let there = text_on(&own()).map_or(0, |text| text.length());
    let expected = if there == 0 { "" } else { "a\u{fffd}b" };
    assert_eq!(paste(&ui), expected);
    ui.settle();
}

fn something_else_or_nothing_is_an_empty_text() {
    let ui = Ui::new();
    give(&NSString::from_str("a text"));
    let board = own();
    board.clearContents();
    let kind = NSString::from_str("dev.nativane.no-text");
    assert!(board.setData_forType(Some(&NSData::with_bytes(b"no text")), &kind));
    assert_eq!(paste(&ui), "");
    board.clearContents();
    assert_eq!(paste(&ui), "");
    ui.settle();
}

fn an_application_of_the_user_has_the_clipboard_of_the_user() {
    in_its_own_process("use_that_of_the_user", true);
}

fn use_that_of_the_user() {
    {
        let ui = Ui::new();
        let field = ui.node(WidgetKind::TextInput, &[]);
        ui.window(&[field]);
        ui.settle();
        // Only now, so that nothing comes to the front.
        // SAFETY: this process does nothing else at this moment.
        unsafe { std::env::remove_var("NATIVANE_BACKGROUND") };
        handled(ui.app.copy_text("for the user"));
        assert_eq!(paste(&ui), "for the user");
        assert!(questions_to_the_clipboard() > 0);
        handled(ui.app.copy_text("of the end"));
        ui.app.quit();
        nativane_appkit::run_application(&ui.app, &ui.appkit).unwrap();
    }
    let found = text_on(&NSPasteboard::generalPasteboard());
    assert_eq!(found.unwrap().to_string(), "of the end");
}
