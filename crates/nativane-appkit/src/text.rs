//! The text of a TextInput: rule 5 of section 3 of the architecture document.
//!
//! While a field has the focus, its text, caret and selection are those of an editor
//! that it has from its window. That counts in UTF-16 units. What an input method
//! composes is in the text of the editor, but marked, and not yet what the user has
//! written: the core gets it once it is accepted.

use objc2::rc::Retained;
use objc2_app_kit::{NSTextField, NSTextView};
use objc2_foundation::{NSRange, NSString};

use crate::sys::{self, TextField};

/// The editor of a field that has the focus.
fn editor(field: &NSTextField) -> Option<Retained<NSTextView>> {
    field.currentEditor()?.downcast::<NSTextView>().ok()
}

/// What the user has written, in UTF-16 units.
fn written(field: &NSTextField) -> Vec<u16> {
    let Some(editor) = editor(field) else {
        return sys::units(&field.stringValue());
    };
    let mut text = sys::units(&editor.string());
    if let Some(marked) = sys::marked(&editor)
        && marked.end <= text.len()
    {
        text.drain(marked);
    }
    text
}

/// What the user has written.
pub(crate) fn content(field: &NSTextField) -> String {
    String::from_utf16_lossy(&written(field))
}

/// Whether an input method is composing in the field.
pub(crate) fn is_composing(field: &NSTextField) -> bool {
    editor(field).is_some_and(|editor| sys::marked(&editor).is_some())
}

/// Makes what an input method is composing a part of what the user has written.
pub(crate) fn accept(field: &NSTextField) {
    if let Some(editor) = editor(field) {
        sys::accept_marked(&editor);
    }
}

/// Writes a text of the application, if the field has another one.
pub(crate) fn write(field: &TextField, new: &str) {
    let old = written(field);
    if old.iter().copied().eq(new.encode_utf16()) {
        return;
    }
    let string = NSString::from_str(new);
    let Some(editor) = editor(field) else {
        field.setStringValue(&string);
        // What the user has done before was with another text.
        field.forget_undo();
        return;
    };
    let selected = sys::selected(&editor);
    let mut place = match field.is_caret_first() {
        true => selected.start,
        false => selected.end,
    };
    let marked = sys::marked(&editor);
    if let Some(marked) = &marked {
        // Where it is in what the user has written.
        place -= place.clamp(marked.start, marked.end) - marked.start;
    }
    let caret = caret_after(&old, place, new);
    let last = |text: &[u16], end: usize| text.get(..end)?.last().copied();
    let units: Vec<u16> = new.encode_utf16().collect();
    // Any change of the text ends a composition. The input method for Korean marks
    // nothing, and replaces the character before the caret with each key.
    if marked.is_some() || last(&old, place) != last(&units, caret) {
        sys::begin_anew(&editor);
    }
    editor.setString(&string);
    editor.setSelectedRange(NSRange::new(caret, 0));
    // The user has not done this, and the text before may be one that the
    // application does not allow.
    field.forget_undo();
}

/// Replaces the text as the user does who selects all of it and types. The field tells
/// so, unless it has that text already.
pub(crate) fn type_in(field: &TextField, new: &str) {
    // AppKit would make spaces of these.
    let new = &new.replace(['\r', '\n'], "");
    if written(field).iter().copied().eq(new.encode_utf16()) {
        return;
    }
    accept(field);
    let string = NSString::from_str(new);
    if let Some(editor) = editor(field) {
        let all = NSRange::new(0, editor.string().length());
        // Not `insertText`, after which AppKit may correct the spelling.
        if editor.shouldChangeTextInRange_replacementString(all, Some(&string)) {
            editor.replaceCharactersInRange_withString(all, &string);
            editor.didChangeText();
        }
    } else {
        replace(field, &string);
    }
}

/// Replaces the whole text as the user does, and notes this itself as one step of Undo,
/// not the editor. That is for a field without the focus, which has none, and for that
/// step when it is taken back or done again. What the user has typed before stays, and
/// applies to the text as it was then.
pub(crate) fn replace(field: &TextField, new: &NSString) {
    let Some(window) = field.window() else {
        return;
    };
    accept(field);
    field.note_undo();
    if let Some(editor) = editor(field) {
        // Not as `type_in` does: what the editor notes while a step is taken back
        // does not fit the text.
        editor.setString(new);
        editor.didChangeText();
    } else {
        field.setStringValue(new);
        field.tell_change(&window);
    }
}

/// Where the caret goes when a new text replaces the old one, both counted in UTF-16
/// units, while the rule counts in characters.
fn caret_after(old: &[u16], caret: usize, new: &str) -> usize {
    let before = match old.get(..caret) {
        Some(before) if caret < old.len() => before,
        _ => return new.encode_utf16().count(),
    };
    // The core has removed the line breaks that the user has put in.
    let characters = char::decode_utf16(before.iter().copied())
        .filter(|character| !matches!(character, Ok('\r' | '\n')))
        .count();
    new.chars().take(characters).map(char::len_utf16).sum()
}
