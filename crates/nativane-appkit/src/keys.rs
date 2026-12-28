//! Shortcuts as AppKit has them: how a menu shows one, and whether a key is meant by it.

use nativane_core::{Key, MenuRole, Shortcut};
use objc2::rc::Retained;
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSMenuItem};
use objc2_foundation::NSString;

use crate::sys;

/// The keys that a menu shows for a role.
pub(crate) fn of_role(role: MenuRole) -> Option<Shortcut> {
    let key = match role {
        MenuRole::None | MenuRole::About => return None,
        MenuRole::Settings => ',',
        MenuRole::Quit => 'Q',
        MenuRole::Undo | MenuRole::Redo => 'Z',
        MenuRole::Cut => 'X',
        MenuRole::Copy => 'C',
        MenuRole::Paste => 'V',
        MenuRole::SelectAll => 'A',
    };
    Some(Shortcut {
        ctrl: true,
        alt: false,
        shift: role == MenuRole::Redo,
        key: Key::Character(key),
    })
}

/// Whether macOS has these keys in "Edit".
pub(crate) fn is_of_edit(shortcut: Shortcut) -> bool {
    let all = MenuRole::ALL.iter();
    let mut edits = all.filter(|role| sys::edit_of(**role).is_some());
    edits.any(|role| of_role(*role) == Some(shortcut))
}

/// The characters that AppKit has for a key with a name. The first is the one that a menu
/// shows.
fn characters(key: Key) -> &'static [char] {
    match key {
        Key::Character(_) | Key::Function(_) => &[],
        Key::Plus => &['+'],
        Key::Minus => &['-'],
        // Backward, as a key says and a menu has it, and forward.
        Key::Delete => &['\u{8}', '\u{7f}', '\u{f728}'],
        // And that of the number pad.
        Key::Enter => &['\r', '\u{3}'],
        Key::Up => &['\u{f700}'],
        Key::Down => &['\u{f701}'],
        Key::Left => &['\u{f702}'],
        Key::Right => &['\u{f703}'],
        Key::Home => &['\u{f729}'],
        Key::End => &['\u{f72b}'],
        Key::PageUp => &['\u{f72c}'],
        Key::PageDown => &['\u{f72d}'],
    }
}

fn function(number: u8) -> Option<char> {
    // F1 is U+F704.
    char::from_u32(0xf703 + u32::from(number))
}

/// The key equivalent of an entry, with the keys that are held with it.
pub(crate) fn equivalent(shortcut: Option<Shortcut>) -> (String, NSEventModifierFlags) {
    let mut held = NSEventModifierFlags::empty();
    let Some(shortcut) = shortcut else {
        return (String::new(), NSEventModifierFlags::Command);
    };
    held.set(NSEventModifierFlags::Command, shortcut.ctrl);
    held.set(NSEventModifierFlags::Option, shortcut.alt);
    held.set(NSEventModifierFlags::Shift, shortcut.shift);
    let key = match shortcut.key {
        // A capital letter stands for Shift. AppKit does not see it with a small one.
        Key::Character(letter) if shortcut.shift && letter.is_ascii_alphabetic() => {
            held.remove(NSEventModifierFlags::Shift);
            Some(letter)
        }
        Key::Character(character) => Some(character.to_ascii_lowercase()),
        Key::Function(number) => function(number),
        key => characters(key).first().copied(),
    };
    (key.map(String::from).unwrap_or_default(), held)
}

/// Has an entry show these keys, and AppKit choose it with them.
pub(crate) fn show(item: &NSMenuItem, key: &str, held: NSEventModifierFlags) {
    if item.keyEquivalent().to_string() != key {
        item.setKeyEquivalent(&NSString::from_str(key));
    }
    if item.keyEquivalentModifierMask() != held {
        item.setKeyEquivalentModifierMask(held);
    }
}

fn only(text: Option<Retained<NSString>>) -> Option<char> {
    let text = text?.to_string();
    let mut characters = text.chars();
    characters.next().filter(|_| characters.next().is_none())
}

/// The letter that a key stands for while Command is held. Some layouts have others then:
/// a Russian one those of a Latin keyboard, and one kind of Dvorak those of the usual one.
fn letter(event: &NSEvent) -> Option<char> {
    let is_plain = !event.modifierFlags().contains(NSEventModifierFlags::Option);
    let with_command = || event.charactersByApplyingModifiers(NSEventModifierFlags::Command);
    let typed = only(event.characters()).filter(|typed| is_plain && typed.is_ascii_alphabetic());
    let typed = typed.or_else(|| only(with_command()));
    typed.map(|typed| typed.to_ascii_uppercase())
}

/// Whether a key that goes down, with what is held, is this shortcut: by what it types in
/// the layout of the keyboard.
pub(crate) fn fits(event: &NSEvent, shortcut: Shortcut) -> bool {
    let flags = event.modifierFlags();
    let is_held = |flag| flags.contains(flag);
    if is_held(NSEventModifierFlags::Control)
        || is_held(NSEventModifierFlags::Command) != shortcut.ctrl
        || is_held(NSEventModifierFlags::Option) != shortcut.alt
    {
        return false;
    }
    let shift = is_held(NSEventModifierFlags::Shift);
    // What it types with nothing but Shift.
    let Some(typed) = only(event.charactersIgnoringModifiers()) else {
        return false;
    };
    match shortcut.key {
        // Some keyboards need Shift for them, and that of the US has `=` below `+`.
        Key::Plus => typed == '+' || typed == '=' && !shift,
        Key::Minus => typed == '-',
        Key::Character(digit) if digit.is_ascii_digit() => {
            let none = NSEventModifierFlags::empty();
            let plain = match shift {
                true => only(event.charactersByApplyingModifiers(none)),
                false => Some(typed),
            };
            if plain == Some(digit) {
                shift == shortcut.shift
            } else {
                // One that needs Shift for the digit.
                typed == digit && !shortcut.shift
            }
        }
        Key::Character(',') => typed == ',' && !shift,
        Key::Character(wanted) => shift == shortcut.shift && letter(event) == Some(wanted),
        Key::Function(number) => shift == shortcut.shift && function(number) == Some(typed),
        key => shift == shortcut.shift && characters(key).contains(&typed),
    }
}
