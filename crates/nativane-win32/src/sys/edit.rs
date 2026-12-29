//! The text control of a TextInput, and what that of a TextArea has in common with it.
//! They count in UTF-16 units.

use std::cell::RefCell;

use windows::Win32::Foundation::{HGLOBAL, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    DT_NOPREFIX, DT_SINGLELINE, DrawTextW, GetDC, HDC, OPAQUE, ReleaseDC, SelectObject, SetBkMode,
};
use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::UI::Controls::{
    EM_GETCARETINDEX, EM_GETRECT, EM_GETSEL, EM_POSFROMCHAR, EM_REPLACESEL, EM_SCROLLCARET,
    EM_SETCUEBANNER, EM_SETLIMITTEXT, EM_SETSEL,
};
use windows::Win32::UI::Input::Ime::{
    CPS_COMPLETE, CS_INSERTCHAR, ImmGetContext, ImmNotifyIME, ImmReleaseContext, NI_COMPOSITIONSTR,
};
use windows::Win32::UI::WindowsAndMessaging::{
    self as wm, GetWindowTextLengthW, GetWindowTextW, HideCaret, SendMessageW, ShowCaret,
};

use super::class::{Composition, Message, tell};
use super::{Font, wide};

/// Sends a message without pointers.
pub(super) fn send(control: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: the callers give no pointers.
    unsafe { SendMessageW(control, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))) }.0
}

/// What is in the control.
pub(crate) fn content(control: HWND) -> Vec<u16> {
    // SAFETY: takes a handle, valid or not.
    let length = unsafe { GetWindowTextLengthW(control) };
    let mut text = vec![0; usize::try_from(length).unwrap_or(0) + 1];
    // SAFETY: the slice is there for the call to write into.
    let length = unsafe { GetWindowTextW(control, &mut text) };
    text.truncate(usize::try_from(length).unwrap_or(0));
    text
}

/// Lets a text be as long as Windows can have it. The user could type no more
/// than 32,767 units otherwise.
pub(crate) fn allow_long_texts(control: HWND) {
    const LONGEST: usize = 0x7fff_fffe;
    send(control, EM_SETLIMITTEXT, LONGEST, 0);
}

/// The start and the end of the selection, the same without one.
pub(super) fn selection(control: HWND) -> (usize, usize) {
    let (mut start, mut end) = (0_u32, 0_u32);
    let places = (&raw mut start as usize, &raw mut end as isize);
    // SAFETY: both numbers are there for the control to write into.
    unsafe {
        let (start, end) = (WPARAM(places.0), LPARAM(places.1));
        SendMessageW(control, EM_GETSEL, Some(start), Some(end));
    }
    (start as usize, end as usize)
}

/// Where the caret is, which is at one end of the selection.
pub(crate) fn caret(control: HWND) -> usize {
    let (start, end) = selection(control);
    if start == end {
        return end;
    }
    // Windows knows the message from version 1809 on. Before, the answer is 0.
    let caret = usize::try_from(send(control, EM_GETCARETINDEX, 0, 0));
    if caret == Ok(start) { start } else { end }
}

/// Puts the caret somewhere, without a selection, and scrolls the text to it.
pub(crate) fn move_caret(control: HWND, place: usize) {
    let place = place as isize;
    send(control, EM_SETSEL, place as usize, place);
    send(control, EM_SCROLLCARET, 0, 0);
}

/// Shows this while the control has no text, also when it has the focus.
pub(crate) fn set_placeholder(control: HWND, text: &str) {
    let text = wide(text);
    let place = Some(LPARAM(text.as_ptr() as isize));
    // SAFETY: the text ends with a zero and lives until the call returns.
    unsafe { SendMessageW(control, EM_SETCUEBANNER, Some(WPARAM(1)), place) };
}

/// Draws on a text control after it has drawn itself, whose caret is not damaged.
fn draw_above_caret(control: HWND, draw: impl FnOnce(HDC)) {
    // SAFETY: take a handle, valid or not. The context is given back once, and the
    // caret is shown again if it was hidden.
    unsafe {
        let is_hidden = HideCaret(Some(control)).is_ok();
        let context = GetDC(Some(control));
        draw(context);
        ReleaseDC(Some(control), context);
        if is_hidden {
            let _ = ShowCaret(Some(control));
        }
    }
}

/// Writes over what a text control has drawn, in the colours that the context has:
/// this text, or its own if there is none. Windows takes colours for a placeholder
/// and for a text that is disabled which cannot be read on a dark background.
pub(crate) fn draw_dark(control: HWND, context: HDC, text: Option<&str>, font: &Font) {
    let mut text = text.map_or_else(|| content(control), |text| text.encode_utf16().collect());
    if text.is_empty() {
        return;
    }
    let mut area = RECT::default();
    let place = Some(LPARAM(&raw mut area as isize));
    // SAFETY: the rectangle is there for the control to write into.
    unsafe { SendMessageW(control, EM_GETRECT, None, place) };
    // The first letter is further left if the text is scrolled.
    let start = send(control, EM_POSFROMCHAR, 0, 0);
    if start != -1 {
        area.left = i32::from(start as i16);
    }
    let format = DT_SINGLELINE | DT_NOPREFIX;
    // SAFETY: the text is as long as the slice says, and the format does not let the
    // call change it. The rectangle lives until it returns, and the context gets
    // back the font that it had.
    unsafe {
        let before = SelectObject(context, font.object());
        SetBkMode(context, OPAQUE);
        DrawTextW(context, &mut text, &mut area, format);
        SelectObject(context, before);
    }
}

thread_local! {
    /// What an input method puts in while it is told to end, which the control does not
    /// get then.
    static ENDED: RefCell<Option<Vec<u16>>> = const { RefCell::new(None) };
}

/// What both text controls tell the backend: that they have drawn themselves, that the user
/// asks for a menu, and what an input method does. `None` if the message is about something else, or if the control is
/// still to get it.
pub(super) fn text_message(
    control: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    default: impl FnOnce() -> LRESULT,
) -> Option<LRESULT> {
    match message {
        wm::WM_PAINT => {
            let answer = default();
            draw_above_caret(control, |context| {
                tell(control, Message::DrawnInput(context));
            });
            return Some(answer);
        }
        wm::WM_PRINTCLIENT => {
            let answer = default();
            tell(control, Message::DrawnInput(HDC(wparam.0 as *mut _)));
            return Some(answer);
        }
        // Else it opens its own, which has Cut, Copy and Paste, or that of its scroll bar.
        wm::WM_CONTEXTMENU
            if tell(
                control,
                Message::MenuAsked(super::menu::place_asked(lparam)),
            )
            .is_some() =>
        {
            return Some(LRESULT(0));
        }
        wm::WM_IME_CHAR if is_ending(wparam) => return Some(LRESULT(0)),
        wm::WM_IME_STARTCOMPOSITION => {
            tell(control, Message::Composing(Composition::Beside));
        }
        wm::WM_IME_COMPOSITION if lparam.0 as u32 & CS_INSERTCHAR != 0 => {
            tell(control, Message::Composing(Composition::Within));
        }
        wm::WM_IME_ENDCOMPOSITION => {
            let answer = default();
            tell(control, Message::Composing(Composition::None));
            return Some(answer);
        }
        _ => {}
    }
    None
}

/// Keeps a letter of an input method that is told to end.
fn is_ending(letter: WPARAM) -> bool {
    ENDED.with_borrow_mut(|ended| {
        let Some(ended) = ended else {
            return false;
        };
        ended.push(letter.0 as u16);
        true
    })
}

/// Has an input method end what it composes in a control, which gets nothing of it, and
/// returns that. To cancel it (`CPS_CANCEL`) is not enough: the one for Korean goes on
/// with the same letter.
pub(crate) fn drop_composition(control: HWND) -> Vec<u16> {
    ENDED.set(Some(Vec::new()));
    // SAFETY: the context is given back once, and Windows refuses one that is none.
    unsafe {
        let context = ImmGetContext(control);
        let _ = ImmNotifyIME(context, NI_COMPOSITIONSTR, CPS_COMPLETE, 0);
        let _ = ImmReleaseContext(control, context);
    }
    ENDED.take().unwrap_or_default()
}

/// Has an input method end what it composes beside the text of a control, which has it at
/// once. Windows would type it, which comes later.
pub(crate) fn end_composition(control: HWND) {
    let mut text = drop_composition(control);
    if !text.is_empty() {
        text.push(0);
        replace_selection(control, &text);
    }
}

/// Deletes what is selected, or else from the caret back to the beginning of the
/// word before it, where Ctrl and the left arrow key go.
pub(super) fn delete_word(control: HWND) {
    let (start, end) = selection(control);
    if start == end {
        let text = content(control);
        let before = text.get(..end).unwrap_or_default();
        let is_space = |unit: &u16| char::from_u32((*unit).into()).is_some_and(char::is_whitespace);
        let word = before.iter().rposition(|unit| !is_space(unit));
        let word = word.map(|last| before[..last].iter().rposition(is_space));
        let start = word.flatten().map_or(0, |space| space + 1);
        send(control, EM_SETSEL, start, end as isize);
    }
    replace_selection(control, &[0]);
}

/// Replaces the selection as the user does, who can undo it. The text ends with a
/// zero.
pub(super) fn replace_selection(control: HWND, text: &[u16]) {
    let place = Some(LPARAM(text.as_ptr() as isize));
    // SAFETY: the callers end the text with a zero, and it lives until the call
    // returns.
    unsafe { SendMessageW(control, EM_REPLACESEL, Some(WPARAM(1)), place) };
}

/// Pastes a text without its line breaks. The control itself would drop
/// everything from the first one on. Returns whether there was such a text; any
/// other is left to the control.
pub(super) fn paste_as_one_line(control: HWND) -> bool {
    const BREAKS: [u16; 2] = [0x0a, 0x0d];
    let Some(mut text) = clipboard_text(control) else {
        return false;
    };
    if !text.iter().any(|unit| BREAKS.contains(unit)) {
        return false;
    }
    text.retain(|unit| !BREAKS.contains(unit));
    text.push(0);
    replace_selection(control, &text);
    true
}

pub(super) fn clipboard_text(control: HWND) -> Option<Vec<u16>> {
    // SAFETY: the clipboard is closed once if it was opened. The memory belongs to
    // it, has the size that Windows says, and is copied before that.
    unsafe {
        OpenClipboard(Some(control)).ok()?;
        let text = GetClipboardData(CF_UNICODETEXT.0.into())
            .ok()
            .and_then(|data| {
                let memory = HGLOBAL(data.0);
                let start = GlobalLock(memory).cast::<u16>();
                if start.is_null() {
                    return None;
                }
                let units = std::slice::from_raw_parts(start, GlobalSize(memory) / 2);
                let text = units
                    .iter()
                    .copied()
                    .take_while(|unit| *unit != 0)
                    .collect();
                let _ = GlobalUnlock(memory);
                Some(text)
            });
        let _ = CloseClipboard();
        text
    }
}
