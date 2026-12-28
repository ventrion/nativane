//! The tests of menu.rs that change a setting of the session.

use nativane_core::{NodeId, PropertyId};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    ACTIVATE_KEYBOARD_LAYOUT_FLAGS, ActivateKeyboardLayout, GetKeyboardLayout, HKL, KLF_ACTIVATE,
    LoadKeyboardLayoutW, UnloadKeyboardLayout, VIRTUAL_KEY, VK_CONTROL, VK_E, VK_MENU,
    VK_OEM_MINUS, VK_OEM_PLUS, VK_SHIFT, VK_W, VK_Y,
};
use nativane_win32::windows::core::{PCWSTR, w};

use crate::common::menu::*;
use crate::support::content;
use crate::user::press;

/// The keyboard of a country while this lives.
struct Keyboard {
    before: HKL,
    own: HKL,
}

impl Keyboard {
    fn of(name: PCWSTR) -> Keyboard {
        // SAFETY: the name ends with a zero.
        unsafe {
            let before = GetKeyboardLayout(0);
            let own = LoadKeyboardLayoutW(name, KLF_ACTIVATE).unwrap();
            ActivateKeyboardLayout(own, ACTIVATE_KEYBOARD_LAYOUT_FLAGS(0)).unwrap();
            Keyboard { before, own }
        }
    }
}

impl Drop for Keyboard {
    fn drop(&mut self) {
        // SAFETY: takes the handles that Windows has given.
        unsafe {
            let _ = ActivateKeyboardLayout(self.before, ACTIVATE_KEYBOARD_LAYOUT_FLAGS(0));
            if self.own != self.before {
                let _ = UnloadKeyboardLayout(self.own);
            }
        }
    }
}

/// Keys that are held, one that is pressed, and what they choose.
type Stroke<'a> = (&'a [VIRTUAL_KEY], VIRTUAL_KEY, Option<NodeId>);

const ZERO: VIRTUAL_KEY = VIRTUAL_KEY(b'0' as u16);
const ONE: VIRTUAL_KEY = VIRTUAL_KEY(b'1' as u16);
const SIX: VIRTUAL_KEY = VIRTUAL_KEY(b'6' as u16);

#[test]
fn a_shortcut_is_the_letter_of_the_keyboard() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let item = |shortcut| scene.item(scene.file, &[titled(shortcut), keys(shortcut)]);
    let [close, first, plus, minus, last, euro] = [
        "Ctrl+W",
        "Ctrl+1",
        "Ctrl+Plus",
        "Ctrl+Minus",
        "Ctrl+Alt+Y",
        "Ctrl+Alt+E",
    ]
    .map(item);
    let all: &[(PCWSTR, &[Stroke])] = &[
        (
            w!("00000409"),
            &[
                (&[VK_CONTROL], ONE, Some(first)),
                (&[VK_CONTROL, VK_SHIFT], ONE, None),
                (&[VK_CONTROL], VK_OEM_PLUS, Some(plus)),
                (&[VK_CONTROL, VK_SHIFT], VK_OEM_PLUS, Some(plus)),
                (&[VK_CONTROL, VK_MENU], VK_E, Some(euro)),
            ],
        ),
        (
            w!("00000407"),
            &[
                (&[VK_CONTROL], ONE, Some(first)),
                (&[VK_CONTROL], VK_OEM_PLUS, Some(plus)),
                // Types `=`, and has nothing to do with `+` here.
                (&[VK_CONTROL, VK_SHIFT], ZERO, None),
                (&[VK_CONTROL], VK_OEM_MINUS, Some(minus)),
                (&[VK_CONTROL, VK_MENU], VK_Y, Some(last)),
            ],
        ),
        (
            w!("0000040c"),
            &[
                // A digit needs Shift.
                (&[VK_CONTROL, VK_SHIFT], ONE, Some(first)),
                (&[VK_CONTROL], ONE, None),
                (&[VK_CONTROL], SIX, Some(minus)),
                (&[VK_CONTROL], VK_OEM_PLUS, Some(plus)),
                (&[VK_CONTROL, VK_SHIFT], VK_OEM_PLUS, Some(plus)),
            ],
        ),
    ];
    scene.show();
    for (keyboard, strokes) in all {
        let _keyboard = Keyboard::of(*keyboard);
        for (held, key, item) in *strokes {
            press(held, *key);
            // It comes after whatever the key before has done.
            press(&[VK_CONTROL], VK_W);
            let expected: Vec<_> = item.iter().copied().chain([close]).collect();
            // SAFETY: the name ends with a zero.
            let name = unsafe { keyboard.to_string() }.unwrap();
            let what = format!("{name}: {held:?} {key:?}");
            assert_eq!(scene.chosen(expected.len()), expected, "{what}");
        }
    }

    // AltGr, which is Ctrl and Alt, and a letter.
    let _keyboard = Keyboard::of(w!("00000407"));
    press(&[VK_CONTROL, VK_MENU], VK_E);
    assert_eq!(scene.chosen(1), [euro]);
    scene.focus_input();
    press(&[VK_CONTROL, VK_MENU], VK_E);
    press(&[VK_CONTROL, VK_MENU], VK_Y);
    assert_eq!(scene.chosen(1), [last]);
    assert_eq!(content(scene.control()), "€");
    // The names of the keys are those of the keyboard.
    ui.set(close, PropertyId::Text, "Close");
    ui.settle();
    assert_eq!(scene.bar().menu(0).entry(0).0, "Close\tStrg+W");
}
