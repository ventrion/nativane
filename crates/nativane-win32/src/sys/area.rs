//! The text control of a TextArea: an `EDIT` with several lines. It has CR LF between
//! them, and counts in UTF-16 units.

use std::cell::Cell;

use nativane_core::ScrollAxis;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    DT_EXPANDTABS, DT_NOCLIP, DT_NOPREFIX, DT_SINGLELINE, DrawTextW, ExcludeClipRect, GetWindowDC,
    HDC, HFONT, InvalidateRect, OffsetRect, ReleaseDC, SelectObject, SetBkMode, TRANSPARENT,
};
use windows::Win32::UI::Controls::{
    EM_GETFIRSTVISIBLELINE, EM_GETLINECOUNT, EM_GETRECT, EM_LINEFROMCHAR, EM_LINEINDEX,
    EM_LINELENGTH, EM_LINESCROLL, EM_POSFROMCHAR, EM_REPLACESEL, EM_SETSEL, EM_UNDO,
};
use windows::Win32::UI::Input::KeyboardAndMouse::VK_RETURN;
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging as wm;
use windows::core::PCWSTR;

use super::class::{Message, tell};
use super::edit::{
    clipboard_text, content, delete_word, drop_composition, replace_selection, selection, send,
    text_message,
};
use super::text::font_height;
use super::view::{bar_of, wheel};
use super::{Font, Theme, is_enabled, set_text};

const LINE_FEED: u16 = 0x0a;
const RETURN: u16 = 0x0d;

/// A text with CR LF for each line break, whichever it has. `None` if it is so already.
fn with_line_breaks(text: &[u16]) -> Option<Vec<u16>> {
    let mut before = 0;
    let is_right = text.iter().enumerate().all(|(place, unit)| {
        let is_after_return = before == RETURN;
        before = *unit;
        match *unit {
            LINE_FEED => is_after_return,
            RETURN => text.get(place + 1) == Some(&LINE_FEED),
            _ => true,
        }
    });
    if is_right {
        return None;
    }
    let mut lines = Vec::with_capacity(text.len() + text.len() / 16);
    let mut units = text.iter().copied().peekable();
    while let Some(unit) = units.next() {
        match unit {
            RETURN => {
                units.next_if_eq(&LINE_FEED);
                lines.extend([RETURN, LINE_FEED]);
            }
            LINE_FEED => lines.extend([RETURN, LINE_FEED]),
            _ => lines.push(unit),
        }
    }
    Some(lines)
}

/// A text of the core as the control has it.
fn as_held(text: &str) -> Vec<u16> {
    let text: Vec<u16> = text.encode_utf16().collect();
    with_line_breaks(&text).unwrap_or(text)
}

/// Where a place in a text is in another one that replaces it: as many characters from
/// the start, or at the end if it was there. A line break is one character.
fn same_character(old: &[u16], place: usize, new: &[u16]) -> usize {
    let before = match old.get(..place) {
        Some(before) if place < old.len() => before,
        _ => return new.len(),
    };
    // The one before a line feed does not count.
    let is_character = |character: &Result<char, _>| !matches!(character, Ok('\r'));
    let decode = |text: &[u16]| char::decode_utf16(text.to_vec());
    let mut left = decode(before).filter(is_character).count();
    let mut place = 0;
    for character in decode(new) {
        if left == 0 {
            break;
        }
        left -= usize::from(is_character(&character));
        place += character.map_or(1, char::len_utf16);
    }
    place
}

/// Where the beginning of a line is in a text that replaces another one. A line that is
/// in both stays the same one. For one within what has changed it is that with the same
/// number, or the last, and as far in it if the control has broken the line, or at its end.
fn same_line(old: &[u16], line: usize, new: &[u16]) -> usize {
    let same = |(a, b): &(&u16, &u16)| a == b;
    let start = old.iter().zip(new).take_while(same).count();
    let rest = old.len().min(new.len()) - start;
    let ends = old.iter().rev().zip(new.iter().rev()).take(rest);
    let after = ends.take_while(same).count();
    if line <= start {
        line
    } else if line + after >= old.len() {
        line + new.len() - old.len()
    } else {
        let is_break = |unit: &u16| *unit == LINE_FEED;
        let before = &old[..line];
        let number = before.iter().filter(|unit| is_break(unit)).count();
        let within = before.iter().rev().take_while(|unit| !is_break(unit));
        let within = within.count();
        let breaks = new.iter().enumerate().filter(|(_, unit)| is_break(unit));
        let last = breaks.take(number).last();
        let start = last.map_or(0, |(place, _)| place + 1);
        let length = new[start..].iter().take_while(|unit| **unit != RETURN);
        start + within.min(length.count())
    }
}

/// Whether a place of the screen is on a scroll bar of a control.
pub(crate) fn is_on_bar(control: HWND, (x, y): (i32, i32)) -> bool {
    let place = (y as u16 as isize) << 16 | x as u16 as isize;
    let part = u32::try_from(send(control, wm::WM_NCHITTEST, 0, place));
    matches!(part, Ok(wm::HTVSCROLL | wm::HTHSCROLL))
}

/// How far a control is scrolled.
#[derive(Clone, Copy)]
pub(crate) struct Scrolled {
    /// The first character of the first line in view.
    line: usize,
    /// In the unit that Windows has for this.
    sideways: i32,
}

fn number(answer: isize) -> usize {
    usize::try_from(answer).unwrap_or(0)
}

fn first_line(control: HWND) -> usize {
    number(send(control, EM_GETFIRSTVISIBLELINE, 0, 0))
}

/// How many lines there are, and how many of them the control has room for.
fn lines(control: HWND) -> (usize, usize) {
    let mut area = RECT::default();
    let place = Some(LPARAM(&raw mut area as isize));
    // SAFETY: the rectangle is there for the control to write into.
    unsafe { wm::SendMessageW(control, EM_GETRECT, None, place) };
    let font = HFONT(send(control, wm::WM_GETFONT, 0, 0) as *mut _);
    let room = (area.bottom - area.top) / font_height(font).max(1);
    let count = number(send(control, EM_GETLINECOUNT, 0, 0));
    (count, usize::try_from(room).unwrap_or(0).max(1))
}

/// Where the bar at the bottom is, and how far it goes. Both are 0 where there is none.
fn sideways(control: HWND) -> (i32, i32) {
    // Windows has numbers for a bar that is not there, too.
    if style(control) & wm::WS_HSCROLL.0 == 0 {
        return (0, 0);
    }
    let mut info = wm::SCROLLINFO {
        cbSize: size_of::<wm::SCROLLINFO>() as u32,
        fMask: wm::SIF_POS | wm::SIF_PAGE | wm::SIF_RANGE,
        ..Default::default()
    };
    let bar = bar_of(ScrollAxis::Horizontal);
    // SAFETY: `info` says how large it is, and is there for the call to write into.
    if unsafe { wm::GetScrollInfo(control, bar, &mut info) }.is_err() {
        return (0, 0);
    }
    let page = i32::try_from(info.nPage).unwrap_or(i32::MAX);
    (info.nPos, (info.nMax + 1 - page).max(0))
}

pub(crate) fn scrolled(control: HWND) -> Scrolled {
    let first = send(control, EM_LINEINDEX, first_line(control), 0);
    Scrolled {
        line: number(first),
        sideways: sideways(control).0,
    }
}

/// Scrolls a control to where it was, as far down as its text goes now.
pub(crate) fn scroll_back(control: HWND, to: Scrolled) {
    let line = number(send(control, EM_LINEFROMCHAR, to.line, 0));
    let (count, room) = lines(control);
    let line = line.min(count.saturating_sub(room));
    let way = line as isize - first_line(control) as isize;
    send(control, EM_LINESCROLL, 0, way);
    // The message has 16 bits for the place.
    if let Ok(place) = u16::try_from(to.sideways)
        && sideways(control).0 != to.sideways
    {
        let place = usize::from(place) << 16 | wm::SB_THUMBPOSITION.0 as usize;
        send(control, wm::WM_HSCROLL, place, 0);
    }
}

fn style(control: HWND) -> u32 {
    // SAFETY: takes a handle, valid or not.
    unsafe { wm::GetWindowLongPtrW(control, wm::GWL_STYLE) as u32 }
}

/// Runs what would have the control paint in between, and has it paint once. That it is
/// shown is a part of what Windows changes for this, so not with one that is hidden.
fn painted_once(control: HWND, work: impl FnOnce()) {
    if style(control) & wm::WS_VISIBLE.0 == 0 {
        return work();
    }
    send(control, wm::WM_SETREDRAW, 0, 0);
    work();
    send(control, wm::WM_SETREDRAW, 1, 0);
    // SAFETY: takes a handle, valid or not.
    let _ = unsafe { InvalidateRect(Some(control), None, true) };
}

/// Writes another text into a control, which stays scrolled where it was. Returns where
/// the caret belongs now. `None` if it has the text already. A letter that is composed in
/// the old text is in the new one or not, as the application wants.
pub(crate) fn write(control: HWND, text: &str, is_composed: bool) -> Option<usize> {
    let (old, new) = (content(control), as_held(text));
    if old == new {
        return None;
    }
    let caret = same_character(&old, super::caret(control), &new);
    let mut place = scrolled(control);
    place.line = same_line(&old, place.line, &new);
    if is_composed {
        // Windows takes the letter out of the old text, so not before it is read.
        drop_composition(control);
    }
    painted_once(control, || {
        set_text(control, text);
        scroll_back(control, place);
    });
    Some(caret)
}

/// Puts the caret somewhere, without a selection. The control stays scrolled as it is.
pub(crate) fn put_caret(control: HWND, place: usize) {
    send(control, EM_SETSEL, place, place as isize);
}

/// Selects in a control what is selected in another one with the same text.
pub(crate) fn copy_selection(from: HWND, to: HWND) {
    let (start, end) = selection(from);
    send(to, EM_SETSEL, start, end as isize);
}

/// What is in the control, with a line feed between the lines.
pub(crate) fn value(content: &[u16]) -> String {
    String::from_utf16_lossy(content).replace("\r\n", "\n")
}

/// Writes over the lines in view, in the colours that the context has. Windows has a
/// colour for a text that is disabled which cannot be read on a dark background.
pub(crate) fn draw_dark_lines(control: HWND, context: HDC, font: &Font) {
    let text = content(control);
    let (count, room) = lines(control);
    let first = first_line(control);
    // SAFETY: the texts are as long as the slices say, and the format does not let the
    // calls change them. The rectangle lives until they return, and the context gets
    // back the font that it had.
    unsafe {
        let before = SelectObject(context, font.object());
        SetBkMode(context, TRANSPARENT);
        // The last one may be in view in part.
        for line in first..count.min(first + room + 1) {
            let start = number(send(control, EM_LINEINDEX, line, 0));
            let length = number(send(control, EM_LINELENGTH, start, 0));
            let place = send(control, EM_POSFROMCHAR, start, 0);
            let Some(shown) = text.get(start..start + length) else {
                break;
            };
            if place == -1 || shown.is_empty() {
                continue;
            }
            let (left, top) = (place as i16, (place >> 16) as i16);
            let mut area = RECT {
                left: left.into(),
                top: top.into(),
                ..Default::default()
            };
            let format = DT_SINGLELINE | DT_NOPREFIX | DT_EXPANDTABS | DT_NOCLIP;
            DrawTextW(context, &mut shown.to_vec(), &mut area, format);
        }
        SelectObject(context, before);
    }
}

/// Draws the border of a control: a line of this colour, and the rest as its background.
pub(crate) fn draw_border(control: HWND, dpi: u32, theme: &Theme, color: COLORREF) {
    let (beside, above) = super::input_border(dpi);
    let (beside, above) = (beside / 2, above / 2);
    // SAFETY: take a handle, valid or not, and `area` is there for the call to write
    // into. The context is given back once.
    unsafe {
        let mut area = RECT::default();
        if wm::GetWindowRect(control, &mut area).is_err() {
            return;
        }
        let _ = OffsetRect(&mut area, -area.left, -area.top);
        let context = GetWindowDC(Some(control));
        let (right, bottom) = (area.right - beside, area.bottom - above);
        ExcludeClipRect(context, beside, above, right, bottom);
        theme.fill(context, area, color);
        let (right, bottom) = (area.right - 1, area.bottom - 1);
        let inner = RECT {
            left: 1,
            top: 1,
            right,
            bottom,
        };
        theme.fill(context, inner, theme.field(is_enabled(control)));
        ReleaseDC(Some(control), context);
    }
}

thread_local! {
    /// What the wheel has turned sideways that is less than a character, and where.
    static REST: Cell<(isize, f64)> = const { Cell::new((0, 0.0)) };
}

/// Does with the wheel what the control does not do itself. `None` leaves it to that.
fn turn_wheel(control: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    let (keys, amount) = (wparam.0 as u32 & 0xffff, (wparam.0 >> 16) as u32);
    let (axis, steps) = wheel(message, keys, amount)?;
    let (at, most) = match axis {
        ScrollAxis::Horizontal => {
            let (at, most) = sideways(control);
            (at.max(0) as usize, most as usize)
        }
        ScrollAxis::Vertical => {
            let (count, room) = lines(control);
            (first_line(control), count.saturating_sub(room))
        }
    };
    if at == 0 && most == 0 {
        // On to what is around it, as every window does with it that has no use for it.
        // SAFETY: with what the control was called with.
        return Some(unsafe { wm::DefWindowProcW(control, message, wparam, lparam) });
    }
    let is_at_end = if steps < 0.0 { at == 0 } else { at >= most };
    match axis {
        _ if is_at_end => {}
        ScrollAxis::Vertical => return None,
        ScrollAxis::Horizontal => {
            let (before, rest) = REST.get();
            let own = control.0 as isize;
            let rest = if before == own { rest } else { 0.0 };
            let characters = f64::from(super::wheel_distance(axis, 1, i32::MAX));
            let distance = steps * characters + rest;
            REST.set((own, distance.fract()));
            let distance = distance as isize;
            send(control, EM_LINESCROLL, distance as usize, 0);
        }
    }
    Some(LRESULT(0))
}

thread_local! {
    /// The control in which something is being done, and whether it has told of a change.
    static CHANGING: Cell<Option<(isize, bool)>> = const { Cell::new(None) };
}

/// Whether a control that tells of a change will do so again when all of it is done.
pub(crate) fn is_changing(control: HWND) -> bool {
    let own = control.0 as isize;
    let is_so = CHANGING.get().is_some_and(|(changing, _)| changing == own);
    if is_so {
        CHANGING.set(Some((own, true)));
    }
    is_so
}

/// Has a control tell once of what is one change for the user. With several lines it does
/// so twice when something is typed over a selection, first without either.
fn told_once(control: HWND, work: impl FnOnce() -> LRESULT) -> LRESULT {
    let own = control.0 as isize;
    if CHANGING.get().is_some_and(|(changing, _)| changing == own) {
        return work();
    }
    let before = CHANGING.replace(Some((own, false)));
    let answer = work();
    if CHANGING.replace(before) == Some((own, true)) {
        tell_of_change(control);
    }
    answer
}

fn tell_of_change(control: HWND) {
    let what = WPARAM((wm::EN_CHANGE as usize) << 16);
    let from = Some(LPARAM(control.0 as isize));
    // SAFETY: the message has the handle of the control, as Windows gives it.
    unsafe { wm::SendMessageW(super::parent(control), wm::WM_COMMAND, Some(what), from) };
}

/// Has a message with a text get one with the line breaks of the control.
///
/// # Safety
///
/// `text` is that of a `WM_SETTEXT` or an `EM_REPLACESEL`.
unsafe fn corrected(text: LPARAM) -> Option<Vec<u16>> {
    let text = PCWSTR(text.0 as *const u16);
    if text.is_null() {
        return None;
    }
    // SAFETY: by the contract of this function, it ends with a zero.
    let mut lines = with_line_breaks(unsafe { text.as_wide() })?;
    lines.push(0);
    Some(lines)
}

/// Pastes a text with other line breaks than the control knows. Returns whether there
/// was one; any other is left to the control.
fn paste(control: HWND) -> bool {
    let lines = clipboard_text(control).and_then(|text| with_line_breaks(&text));
    let Some(mut lines) = lines else {
        return false;
    };
    lines.push(0);
    replace_selection(control, &lines);
    true
}

/// What a text control with several lines does differently than Windows has it: which
/// line breaks it takes, that Tab leaves it, that the wheel moves nothing else at the end
/// of the text, and that it says of every new text that it has one.
pub(super) unsafe extern "system" fn area_procedure(
    control: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    super::class::note_look(control, message);
    let work = || received(control, message, wparam, lparam, id);
    match message {
        wm::WM_CHAR | wm::WM_PASTE | wm::WM_UNDO | EM_UNDO | EM_REPLACESEL => {
            told_once(control, work)
        }
        _ => work(),
    }
}

fn received(control: HWND, message: u32, wparam: WPARAM, lparam: LPARAM, id: usize) -> LRESULT {
    const ENTER: usize = VK_RETURN.0 as usize;
    /// What Ctrl makes with A, with I, with Enter and with Backspace.
    const ALL: usize = 0x01;
    const TAB: usize = 0x09;
    const CONTROL_ENTER: usize = 0x0a;
    const DELETE: usize = 0x7f;
    // SAFETY: the calls get what this function was called with, or a text that ends with
    // a zero and lives until they return.
    let default = |wparam: WPARAM, lparam: LPARAM| unsafe {
        DefSubclassProc(control, message, wparam, lparam)
    };
    match message {
        // The control itself would want Tab too, have Tab select all of its text, and
        // close a dialog with Escape.
        wm::WM_GETDLGCODE => {
            let enter = if wparam.0 == ENTER {
                wm::DLGC_WANTMESSAGE
            } else {
                0
            };
            return LRESULT((wm::DLGC_WANTARROWS | wm::DLGC_WANTCHARS | enter) as isize);
        }
        wm::WM_CHAR if wparam.0 == CONTROL_ENTER => return default(WPARAM(ENTER), lparam),
        wm::WM_CHAR if wparam.0 == ALL => {
            send(control, EM_SETSEL, 0, -1);
            return LRESULT(0);
        }
        wm::WM_CHAR if wparam.0 == TAB => return LRESULT(0),
        wm::WM_CHAR if wparam.0 == DELETE => {
            delete_word(control);
            return LRESULT(0);
        }
        wm::WM_PASTE if paste(control) => return LRESULT(0),
        // SAFETY: they have a text.
        wm::WM_SETTEXT | EM_REPLACESEL => unsafe {
            let lines = corrected(lparam);
            let lines = lines.as_ref();
            let answer = default(
                wparam,
                lines.map_or(lparam, |lines| LPARAM(lines.as_ptr() as isize)),
            );
            if message == wm::WM_SETTEXT {
                // Windows does so only for a control with one line.
                tell_of_change(control);
            }
            return answer;
        },
        wm::WM_MOUSEWHEEL | wm::WM_MOUSEHWHEEL => {
            if let Some(answer) = turn_wheel(control, message, wparam, lparam) {
                return answer;
            }
        }
        wm::WM_NCPAINT => {
            let answer = default(wparam, lparam);
            tell(control, Message::BorderDrawn);
            return answer;
        }
        // SAFETY: takes out what `create_control` has put there.
        wm::WM_NCDESTROY => unsafe {
            let _ = RemoveWindowSubclass(control, Some(area_procedure), id);
        },
        _ => {
            let answer = text_message(control, message, wparam, lparam, || default(wparam, lparam));
            if let Some(answer) = answer {
                return answer;
            }
        }
    }
    default(wparam, lparam)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn each_line_break_becomes_that_of_windows() {
        for (text, expected) in [
            ("a\nb\rc\r\nd", Some("a\r\nb\r\nc\r\nd")),
            ("\n\n\r", Some("\r\n\r\n\r\n")),
            ("\r\r\n", Some("\r\n\r\n")),
            ("a\r\nb\r\n", None),
            ("", None),
        ] {
            assert_eq!(
                with_line_breaks(&units(text)),
                expected.map(units),
                "{text:?}"
            );
        }
    }

    #[test]
    fn a_place_stays_as_many_characters_from_the_start() {
        // The old text up to the place and behind it, and the same of the new one.
        for (old, new) in [
            (["a\r\nb", "c"], ["🙂\r\nb", "\r\nc"]),
            (["a\r\n", "b"], ["ab", "c\r\n"]),
            (["a", "\r\nb"], ["\r\n", "a"]),
            (["", "b"], ["", "a"]),
            (["long", " text"], ["ab", ""]),
            (["ab", ""], ["a longer one", ""]),
        ] {
            let (all, place) = (units(&old.concat()), units(old[0]).len());
            let found = same_character(&all, place, &units(&new.concat()));
            assert_eq!(found, units(new[0]).len(), "{old:?} {new:?}");
        }
    }

    #[test]
    fn a_line_stays_the_same_one() {
        for (old, new) in [
            (["a\r\n", "b\r\nc"], ["x\r\na\r\n", "b\r\nc"]),
            (["a\r\nb\r\n", "c"], ["b\r\n", "c"]),
            (["a\r\n", "b"], ["a\r\n", "b\r\nmore"]),
            (["ab\r\ncd\r\n", "ef"], ["AB\r\nCD\r\n", "EF"]),
            (["ab\r\ncd\r\n", "ef"], ["AB\r\n", "CD"]),
            (["ab\r\n", "cd"], ["", "short"]),
            // Within a long line, that the control has broken.
            (["ab\r\nlong ", "line"], ["AB\r\nLONG ", "LINE"]),
            (["ab\r\nlong ", "line"], ["AB\r\nLO", "\r\nLINE"]),
            (["long ", "line"], ["LON", ""]),
        ] {
            let (all, place) = (units(&old.concat()), units(old[0]).len());
            let found = same_line(&all, place, &units(&new.concat()));
            assert_eq!(found, units(new[0]).len(), "{old:?} {new:?}");
        }
    }
}
