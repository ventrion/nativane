//! The tests of host_input.rs that need another layout of the keyboard.

use nativane_core::ActionError;
use nativane_win32::control;
use nativane_win32::windows::Win32::UI::WindowsAndMessaging::{WINDOW_STYLE, WS_TABSTOP};
use nativane_win32::windows::core::w;

use crate::common::host_input::*;
use crate::menu::Keyboard;
use crate::support::{content, select};

/// Ctrl+C is a shortcut by the number of its key, whatever that types.
#[test]
fn no_layout_has_a_key_for_the_clipboard() {
    let form = Form::new();
    let field = control("Edit", "selected", WS_TABSTOP, 200.0, 60.0).unwrap();
    form.attach(field);
    form.input(&press(20.0, 10.0)).unwrap();
    // Cyrillic, Greek, Dvorak and German.
    for layout in [
        w!("00000419"),
        w!("00000408"),
        w!("00010409"),
        w!("00000407"),
    ] {
        let _keyboard = Keyboard::of(layout);
        select(field, 0, 8);
        for key in ["Ctrl+C", "Ctrl+X", "Ctrl+V", "Ctrl+Shift+C", "Shift+Delete"] {
            let result = form.input(&keys(&[key]));
            let Err(ActionError::NotPossible(why)) = result else {
                panic!("{key}: {result:?}");
            };
            assert!(why.contains("clipboard"), "{why}");
        }
        // Cyrillic letters on the keys of C and V.
        for key in ["Ctrl+с", "Ctrl+м"] {
            let result = form.input(&keys(&[key]));
            assert!(
                matches!(result, Err(ActionError::NotPossible(_))),
                "{key}: {result:?}"
            );
        }
        assert_eq!(content(field), "selected");
        // A shortcut with the letter that the key has in the Latin alphabet.
        form.input(&keys(&["Ctrl+A"])).unwrap();
    }
}

/// No letter, but on the key of C.
#[test]
fn a_sign_on_the_key_of_a_letter_is_no_way_to_copy() {
    let form = Form::new();
    let field = control("Edit", "selected", WS_TABSTOP, 200.0, 60.0).unwrap();
    form.attach(field);
    form.input(&press(20.0, 10.0)).unwrap();
    // That of the United States with AltGr.
    let _keyboard = Keyboard::of(w!("00020409"));
    form.input(&text("©")).unwrap();
    let why = form.refusal(&keys(&["Ctrl+©"]));
    assert!(why.contains("clipboard"), "{why}");
}

/// A key that types with AltGr, one that waits for another, and letters of another script.
#[test]
fn a_text_is_typed_with_every_layout() {
    let form = Form::new();
    let style = WS_TABSTOP | WINDOW_STYLE(0);
    for layout in [w!("00000407"), w!("00000419"), w!("00000409")] {
        let _keyboard = Keyboard::of(layout);
        let field = control("Edit", "", style, 200.0, 60.0).unwrap();
        form.attach(field);
        form.input(&press(20.0, 10.0)).unwrap();
        let wanted = "aZ1 @€{^´é ж ü 😀";
        form.input(&text(wanted)).unwrap();
        assert_eq!(content(field), wanted);
    }
}
