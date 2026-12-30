//! The text of a TextInput and of a TextArea: rule 5 of section 3 of the architecture
//! document.
//!
//! A TextArea has a text view of its own. While a field of one line has the focus, its text, caret and selection are those of an editor
//! that it has from its window. That counts in UTF-16 units. What an input method
//! composes is in the text of the editor, but marked, and not yet what the user has
//! written: the core gets it once it is accepted.

use objc2::rc::Retained;
use objc2_app_kit::{NSTextField, NSTextView};
use objc2_foundation::{NSRange, NSString};

use crate::controls::Native;
use crate::sys::{self, AreaView, TextField};

/// The editor of a field that has the focus.
fn editor(field: &NSTextField) -> Option<Retained<NSTextView>> {
    field.currentEditor()?.downcast::<NSTextView>().ok()
}

/// What the user has written, in UTF-16 units.
fn written(field: &NSTextField) -> Vec<u16> {
    let Some(editor) = editor(field) else {
        return sys::units(&field.stringValue());
    };
    written_in(&editor)
}

/// The same for the editor of a field, or for the text of a TextArea.
fn written_in(editor: &NSTextView) -> Vec<u16> {
    let mut text = sys::units(&editor.string());
    if let Some(marked) = sys::marked(editor)
        && marked.end <= text.len()
    {
        text.drain(marked);
    }
    text
}

/// What the user has written into a TextArea.
pub(crate) fn content_of_area(area: &AreaView) -> String {
    String::from_utf16_lossy(&written_in(area))
}

/// What the user has written.
pub(crate) fn content(field: &NSTextField) -> String {
    String::from_utf16_lossy(&written(field))
}

/// Whether an input method is composing in the text of a control.
pub(crate) fn is_composing_in(native: &Native) -> bool {
    match native {
        Native::TextInput(field) => is_composing(field),
        Native::TextArea(frame) => sys::marked(frame.area()).is_some(),
        _ => false,
    }
}

/// Makes that a part of what the user has written.
pub(crate) fn accept_in(native: &Native) {
    match native {
        Native::TextInput(field) => accept(field),
        Native::TextArea(frame) => sys::accept_marked(frame.area()),
        _ => {}
    }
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
    let place = place_in_written(&editor, field.caret().place(&editor));
    let caret = caret_after(&old, place, new, false);
    end_composition(&editor, &old[..place.min(old.len())], new, caret);
    editor.setString(&string);
    editor.setSelectedRange(NSRange::new(caret, 0));
    // The user has not done this, and the text before may be one that the
    // application does not allow.
    field.forget_undo();
}

/// Where a place in a text with what is composed is in what the user has written.
fn place_in_written(editor: &NSTextView, place: usize) -> usize {
    sys::marked(editor).map_or(place, |marked| {
        place - (place.clamp(marked.start, marked.end) - marked.start)
    })
}

/// Has an input method begin anew before a text of the application is written, if it
/// would go on in what is no longer there: the text up to the caret, and that up to
/// `caret` in the new one.
fn end_composition(editor: &NSTextView, before: &[u16], new: &str, caret: usize) {
    let last = caret
        .checked_sub(1)
        .and_then(|last| new.encode_utf16().nth(last));
    // Any change of the text ends a composition. The input method for Korean marks
    // nothing, and replaces the character before the caret with each key.
    if sys::marked(editor).is_some() || before.last().copied() != last {
        sys::begin_anew(editor);
    }
}

/// Writes a text of the application into a TextArea, if it has another one. It stays
/// scrolled where it was.
pub(crate) fn write_area(area: &AreaView, new: &str) {
    let old = written_in(area);
    let units: Vec<u16> = new.encode_utf16().collect();
    if old == units {
        return;
    }
    let place = place_in_written(area, area.caret().place(area));
    let caret = caret_after(&old, place, new, true);
    let (line, below) = area.first_line();
    let line = same_line(&old, place_in_written(area, line), &units);
    end_composition(area, &old[..place.min(old.len())], new, caret);
    if sys::marked(area).is_some() || old.is_empty() || units.is_empty() {
        area.setString(&NSString::from_str(new));
    } else {
        // Else AppKit would lay out all of it again.
        let (range, part) = change(&old, &units);
        area.put(range, &String::from_utf16_lossy(part));
    }
    area.setSelectedRange(NSRange::new(caret, 0));
    area.forget_undo();
    area.show_first(line, below);
}

/// The one place where two texts differ: what goes out of the old one, and what the new
/// one has there. Neither begins or ends within a character.
fn change<'a>(old: &[u16], new: &'a [u16]) -> (NSRange, &'a [u16]) {
    let same = |(a, b): &(&u16, &u16)| a == b;
    let is_second = |unit: Option<&u16>| unit.is_some_and(|unit| (0xdc00..0xe000).contains(unit));
    let mut start = old.iter().zip(new).take_while(same).count();
    if is_second(old.get(start)) || is_second(new.get(start)) {
        start -= usize::from(start > 0);
    }
    let rest = old.len().min(new.len()) - start;
    let ends = old.iter().rev().zip(new.iter().rev()).take(rest);
    let mut after = ends.take_while(same).count();
    if is_second(old.get(old.len() - after)) {
        after -= 1;
    }
    let range = NSRange::new(start, old.len() - after - start);
    (range, &new[start..new.len() - after])
}

/// Where the beginning of a line is in a text that replaces another one. A line that is
/// in both stays the same one. For one within what has changed it is that with the same
/// number, or the last, and as far in it if the control has broken the line, or at its end.
fn same_line(old: &[u16], line: usize, new: &[u16]) -> usize {
    const LINE_FEED: u16 = 0x0a;
    let (range, _) = change(old, new);
    let line = line.min(old.len());
    if line <= range.location {
        return line;
    }
    if line >= range.location + range.length {
        return line + new.len() - old.len();
    }
    let before = &old[..line];
    let is_break = |unit: &u16| *unit == LINE_FEED;
    let number = before.iter().filter(|unit| is_break(unit)).count();
    let within = before.iter().rev().take_while(|unit| !is_break(unit));
    let within = within.count();
    let breaks = new.iter().enumerate().filter(|(_, unit)| is_break(unit));
    let last = breaks.take(number).last();
    let start = last.map_or(0, |(place, _)| place + 1);
    let length = new[start..].iter().take_while(|unit| !is_break(unit));
    start + within.min(length.count())
}

/// A text as the core has it in a TextArea.
pub(crate) fn with_line_feeds(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// Puts a text in place of what is selected, as a paste does.
pub(crate) fn insert(area: &AreaView, text: &str) {
    let selected = sys::selected(area);
    let range = NSRange::new(selected.start, selected.len());
    replace_as_user(area, range, text);
}

/// The same with all of the text, unless the TextArea has that already.
pub(crate) fn type_in_area(area: &AreaView, new: &str) {
    let new = with_line_feeds(new);
    if written_in(area).iter().copied().eq(new.encode_utf16()) {
        return;
    }
    sys::accept_marked(area);
    replace_as_user(area, NSRange::new(0, area.string().length()), &new);
}

/// Replaces a part of a text as the user does, who can take it back. Not `insertText`,
/// after which AppKit may correct the spelling.
fn replace_as_user(editor: &NSTextView, range: NSRange, new: &str) {
    let string = NSString::from_str(new);
    if editor.shouldChangeTextInRange_replacementString(range, Some(&string)) {
        editor.replaceCharactersInRange_withString(range, &string);
        editor.didChangeText();
    }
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
        replace_as_user(&editor, all, new);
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
fn caret_after(old: &[u16], caret: usize, new: &str, has_lines: bool) -> usize {
    let before = match old.get(..caret) {
        Some(before) if caret < old.len() => before,
        _ => return new.encode_utf16().count(),
    };
    let before = with_line_feeds(&String::from_utf16_lossy(before));
    // The core has removed the line breaks that the user has put into one line.
    let is_there = |character: &char| has_lines || *character != '\n';
    let characters = before.chars().filter(is_there).count();
    new.chars().take(characters).map(char::len_utf16).sum()
}
