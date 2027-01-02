//! The calls of Windows, behind safe functions that decide nothing. All
//! `unsafe` code of the crate is in this module.
//!
//! A window handle that is no longer valid does no harm: Windows refuses it. So
//! the functions take any, and those that cannot fail in a way that matters
//! return nothing.
//!
//! Most of them send messages, and so call [`window::handle`](crate::window::handle)
//! before they return. Nothing may be borrowed then.
#![allow(unsafe_code)]

mod area;
mod automation;
mod check;
mod class;
mod clipboard;
mod edit;
mod embedded;
mod files;
mod host;
#[cfg(feature = "host-input")]
pub(crate) mod host_input;
mod image;
mod looks;
mod menu;
mod names;
mod picture;
mod radio;
mod range;
mod select;
mod switch;
mod table;
mod tabs;
mod text;
mod view;

use std::collections::HashSet;
use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, GetUpdateRect, InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MapWindowPoints, MonitorFromWindow, RDW_ALLCHILDREN, RDW_ERASE, RDW_INVALIDATE, RDW_UPDATENOW,
    RedrawWindow,
};
use windows::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, GetDpiForWindow, GetSystemMetricsForDpi,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetActiveWindow, GetCapture, GetDoubleClickTime, GetFocus, GetKeyState,
    IsWindowEnabled, ReleaseCapture, SetActiveWindow, SetFocus, VK_CONTROL, VK_ESCAPE, VK_LWIN,
    VK_MENU, VK_RETURN, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging as wm;
use windows::core::PCWSTR;

pub(crate) use area::{
    Scrolled, copy_selection, draw_border, draw_dark_lines, is_changing, is_on_bar, put_caret,
    scroll_back, scrolled, value as area_value, write as write_area,
};
pub(crate) use automation::Numbers;
use check::is_themed;
pub(crate) use check::{
    CheckState, box_size, check_state, draw_check, draw_radio, is_checked, set_checked,
};
pub(crate) use class::{
    ASK_FOR_PARTS, Class, Composition, DRAWN, Message, SliderPart, Sort, create_control,
    create_free_control, create_shown, create_window, draw_when_disabled, mark_as_default, post,
    start_timer, stop_timer, take_panic,
};
pub(crate) use clipboard::Clipboard;
pub(crate) use edit::{
    allow_long_texts, caret, content, draw_dark, drop_composition, end_composition, move_caret,
    set_placeholder,
};
pub use embedded::SIZE_CHANGED;
pub(crate) use embedded::{
    Watch, color_behind, create_shell, draw_behind, has_windows_the_keys, is_dark_color,
    is_enabled_within, is_in_a_window, is_shell, owner, tell_size_changed, window_around,
};
pub(crate) use files::{OpenFiles, Wish, wait_for};
pub(crate) use host::{
    class_name, fill, first_tab_stop, follow_content, has_font, is_child, is_in_no_window,
    is_own_window, keep_place, leave_content, parent, tab_stop_in, take_font, take_out,
};
pub(crate) use image::{Picture, Scaled, decode, decode_beside, draw_image};
pub(crate) use looks::{
    Colors, Styles, Theme, add_styles, be_aware_of_the_scale, darken, high_contrast, wants_dark,
};
pub(crate) use menu::{
    Entry, EntryKind, EntryState, Handle as MenuHandle, Popup, Press, add_bar, bar_height,
    can_edit, change_entry, clear_bar, close_menu, close_menu_in, color_menu, command, draw_bar,
    draw_below_bar, draw_entry, edit, entry_size, grow_when_restored, insert_entry, open_menu,
    remove_bar, remove_entry, shown_keys,
};
pub(crate) use names::Names;
pub(crate) use picture::{Pixels, copy, print, print_minimized};
pub(crate) use radio::{
    append_radio, arrange_radios, is_focusing_radio, mark_radios, radio_stop, radio_target, radios,
    set_radio_stop,
};
pub(crate) use range::{
    PROGRESS_STEPS, color_progress, position, run_progress, set_position, set_positions,
    set_progress, set_thumb_length,
};
pub(crate) use select::{
    choose, chosen, close_list, draw_option, fill as fill_list, fit_list, is_interrupted, is_open,
    move_list, select_width_around, set_select_height, style_list,
};
pub(crate) use switch::{draw_primary, draw_separator, draw_slider_part, draw_toggle, toggle_size};
pub(crate) use table::{
    ASK_FOR_HEADINGS, ASK_FOR_ROWS, HEADING_MARGIN, HeaderPart, Heading, NOT_FOUND, Notice,
    click_heading, color_table, draw_behind_headings, draw_heading, dress_table, has_selection,
    header, heading_area, is_heading_dragged, is_selected, prepare_table, quietly, redraw_row,
    row_at, rows_in_view, select_all_rows, select_rows, selected_rows, set_column_width,
    set_columns, set_heading, set_multiple, set_row_count, show_focused_row, show_row,
    table_heights, takes_all_rows,
};
pub(crate) use tabs::{
    TabText, TabWay, choose_tab, chosen_tab, draw_tab_arrows, draw_tabs, leave_room, page_color,
    reveal_tab, set_tab_padding, set_tabs, show_page, stop_at_tabs, tabs_insets, tabs_width,
    turn_to_tab,
};
pub(crate) use text::{
    Font, FontKey, draw_line, draw_text, font_key, ideal_size, line_height, menu_font, set_margins,
    text_size, widest, zero_width,
};
pub(crate) use view::{
    Bar, Release, ScrollKey, Way, bar_sizes, cut, draw_focus, frame_anew, is_held, is_shift_held,
    is_tab_stop, next_tab_stop, place_ring, release_mouse, scroll_all_in, set_axis, set_bar,
    set_stop, set_tab_stop, show_ring, shows_focus, tab_to, thumb, wheel_distance,
};

/// A rectangle in physical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Area {
    pub fn contains(&self, (x, y): (i32, i32)) -> bool {
        let is_in = |place: i32, start: i32, length: i32| (start..start + length).contains(&place);
        is_in(x, self.x, self.width) && is_in(y, self.y, self.height)
    }

    /// It, as it is seen from a place in the same window.
    pub fn seen_from(self, (x, y): (i32, i32)) -> Area {
        Area {
            x: self.x - x,
            y: self.y - y,
            ..self
        }
    }

    /// What is just large enough for both.
    pub fn around(self, other: Area) -> Area {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        Area {
            x,
            y,
            width: (self.x + self.width).max(other.x + other.width) - x,
            height: (self.y + self.height).max(other.y + other.height) - y,
        }
    }

    /// The part of it in another one. Its size is 0 or negative if it lies beside it.
    pub fn within(&self, other: Area) -> Area {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        Area {
            x,
            y,
            width: (self.x + self.width).min(other.x + other.width) - x,
            height: (self.y + self.height).min(other.y + other.height) - y,
        }
    }
}

impl From<RECT> for Area {
    fn from(rect: RECT) -> Area {
        Area {
            x: rect.left,
            y: rect.top,
            width: rect.right - rect.left,
            height: rect.bottom - rect.top,
        }
    }
}

/// A text for Windows, which ends it at the first zero.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

// -------------------------------------------------------------- windows -----

pub(crate) fn destroy(window: HWND) {
    // SAFETY: takes a handle, valid or not.
    let _ = unsafe { wm::DestroyWindow(window) };
}

/// The windows right in another one, from the top.
pub(crate) fn children(window: HWND) -> Vec<HWND> {
    // SAFETY: take handles, valid or not.
    let first = unsafe { wm::GetWindow(window, wm::GW_CHILD) }.ok();
    let next = |child: &HWND| unsafe { wm::GetWindow(*child, wm::GW_HWNDNEXT) }.ok();
    std::iter::successors(first, next).collect()
}

pub(crate) fn set_text(window: HWND, text: &str) {
    let text = wide(text);
    // SAFETY: the text ends with a zero and lives until the call returns.
    let _ = unsafe { wm::SetWindowTextW(window, PCWSTR(text.as_ptr())) };
}

pub(crate) fn dpi(window: HWND) -> u32 {
    // SAFETY: takes a handle, valid or not.
    let dpi = unsafe { GetDpiForWindow(window) };
    if dpi == 0 { 96 } else { dpi }
}

pub(crate) fn client_size(window: HWND) -> (i32, i32) {
    let mut area = RECT::default();
    // SAFETY: `area` is there for the call to write into.
    let _ = unsafe { wm::GetClientRect(window, &mut area) };
    (area.right, area.bottom)
}

/// Where a window is on the screen.
pub(crate) fn place_on_screen(window: HWND) -> Area {
    let mut area = RECT::default();
    // SAFETY: `area` is there for the call to write into.
    let _ = unsafe { wm::GetWindowRect(window, &mut area) };
    area.into()
}

/// Where a control is in the content area of its window.
pub(crate) fn place_in(window: HWND, control: HWND) -> Area {
    let area = place_on_screen(control);
    let mut corner = [POINT {
        x: area.x,
        y: area.y,
    }];
    // SAFETY: the slice is there for the call to write into.
    unsafe { MapWindowPoints(None, Some(window), &mut corner) };
    Area {
        x: corner[0].x,
        y: corner[0].y,
        ..area
    }
}

/// Where the content area of a window is on the screen.
pub(crate) fn content_on_screen(window: HWND) -> Area {
    let (width, height) = client_size(window);
    let mut corner = [POINT::default()];
    // SAFETY: the slice is there for the call to write into.
    unsafe { MapWindowPoints(Some(window), None, &mut corner) };
    Area {
        x: corner[0].x,
        y: corner[0].y,
        width,
        height,
    }
}

/// A place on the screen as one in the content area of a window, if it is there.
pub(crate) fn place_in_content(window: HWND, place: (i32, i32)) -> Option<(i32, i32)> {
    let content = content_on_screen(window);
    let is_in = content.contains(place);
    is_in.then(|| (place.0 - content.x, place.1 - content.y))
}

/// The part of the screen of a window that no task bar covers.
pub(crate) fn work_area(window: HWND) -> Option<Area> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` says how large it is, and is there for the call to write
    // into.
    let is_known = unsafe {
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(monitor, &mut info)
    };
    is_known.as_bool().then(|| info.rcWork.into())
}

/// What the frame of a window adds to the size of its content area.
pub(crate) fn decoration(class: Class, dpi: u32) -> (i32, i32) {
    let mut area = RECT::default();
    let (style, extended) = class.styles();
    // SAFETY: `area` is there for the call to write into.
    let _ = unsafe { AdjustWindowRectExForDpi(&mut area, style, false, extended, dpi) };
    (area.right - area.left, area.bottom - area.top)
}

/// What the border of a text control adds to its width and height.
pub(crate) fn input_border(dpi: u32) -> (i32, i32) {
    // SAFETY: takes numbers only.
    unsafe {
        (
            2 * GetSystemMetricsForDpi(wm::SM_CXEDGE, dpi),
            2 * GetSystemMetricsForDpi(wm::SM_CYEDGE, dpi),
        )
    }
}

/// The smallest window, with its frame, that Windows lets a user make.
pub(crate) fn least_window(dpi: u32) -> (i32, i32) {
    // SAFETY: takes numbers only.
    unsafe {
        (
            GetSystemMetricsForDpi(wm::SM_CXMINTRACK, dpi),
            GetSystemMetricsForDpi(wm::SM_CYMINTRACK, dpi),
        )
    }
}

/// Gives a window with its frame a size, and a place if there is one.
pub(crate) fn size_window(window: HWND, place: Option<(i32, i32)>, (width, height): (i32, i32)) {
    let (x, y) = place.unwrap_or_default();
    let mut flags = wm::SWP_NOZORDER | wm::SWP_NOACTIVATE;
    if place.is_none() {
        flags |= wm::SWP_NOMOVE;
    }
    // SAFETY: takes a handle, valid or not, and numbers.
    let _ = unsafe { wm::SetWindowPos(window, None, x, y, width, height, flags) };
}

/// The size with its frame that a maximized or minimized window has once it is
/// restored.
pub(crate) fn size_when_restored(window: HWND, (width, height): (i32, i32)) {
    place_when_restored(window, |normal| {
        normal.right = normal.left + width;
        normal.bottom = normal.top + height;
    });
}

/// Changes where a maximized or minimized window goes once it is restored. A hidden one
/// stays hidden, and one that is behind others stays there.
fn place_when_restored(window: HWND, change: impl FnOnce(&mut RECT)) {
    let mut placement = wm::WINDOWPLACEMENT {
        length: size_of::<wm::WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    // SAFETY: `placement` says how large it is, and is there for the calls.
    unsafe {
        if wm::GetWindowPlacement(window, &mut placement).is_ok() {
            change(&mut placement.rcNormalPosition);
            // What it answers would show a hidden window, and activate one.
            let shown = if is_visible(window) {
                wm::SW_SHOWNA
            } else {
                wm::SW_HIDE
            };
            placement.showCmd = shown.0 as u32;
            let _ = wm::SetWindowPlacement(window, &placement);
        }
    }
}

/// Shows a window and activates it, or hides it.
pub(crate) fn show(window: HWND, is_shown: bool, is_first: bool) {
    let how = match (is_shown, is_first) {
        (true, true) => wm::SW_SHOWNORMAL,
        (true, false) => wm::SW_SHOW,
        (false, _) => wm::SW_HIDE,
    };
    // SAFETY: takes a handle, valid or not.
    let _ = unsafe { wm::ShowWindow(window, how) };
}

pub(crate) fn is_visible(window: HWND) -> bool {
    // SAFETY: takes a handle, valid or not.
    unsafe { wm::IsWindowVisible(window) }.as_bool()
}

pub(crate) fn is_minimized(window: HWND) -> bool {
    // SAFETY: takes a handle, valid or not.
    unsafe { wm::IsIconic(window) }.as_bool()
}

pub(crate) fn is_maximized(window: HWND) -> bool {
    // SAFETY: takes a handle, valid or not.
    unsafe { wm::IsZoomed(window) }.as_bool()
}

/// The user asks to close a window, as its button and Alt+F4 do.
pub(crate) fn ask_to_close(window: HWND) {
    let how = WPARAM(wm::SC_CLOSE as usize);
    // SAFETY: the message has no pointers.
    unsafe { wm::SendMessageW(window, wm::WM_SYSCOMMAND, Some(how), None) };
}

/// Whether the button of a window that closes it can be clicked.
pub(crate) fn allow_close(window: HWND, is_allowed: bool) {
    let state = if is_allowed {
        wm::MF_ENABLED
    } else {
        wm::MF_GRAYED
    };
    // SAFETY: takes a handle, valid or not. The menu belongs to the window.
    unsafe {
        let menu = wm::GetSystemMenu(window, false);
        let _ = wm::EnableMenuItem(menu, wm::SC_CLOSE, wm::MF_BYCOMMAND | state);
    }
}

/// Makes a window belong to another one: it is above that, and not in the task bar.
pub(crate) fn set_owner(window: HWND, owner: HWND) {
    // SAFETY: takes handles, valid or not. For a window that is in no other, this is
    // its owner.
    unsafe { wm::SetWindowLongPtrW(window, wm::GWLP_HWNDPARENT, owner.0 as isize) };
}

/// The window at the end of the owners of one. That of a window without one is itself.
pub(crate) fn root_owner(window: HWND) -> HWND {
    // SAFETY: takes a handle, valid or not.
    unsafe { wm::GetAncestor(window, wm::GA_ROOTOWNER) }
}

/// Where a window of this size, with its frame, is over the middle of another one, or
/// of the screen if that is not to be seen, and on the free part of the screen, if it
/// has room there.
pub(crate) fn place_over(owner: HWND, (width, height): (i32, i32)) -> (i32, i32) {
    let below = place_on_screen(owner);
    let free = work_area(owner).unwrap_or(below);
    let is_seen = is_visible(owner) && !is_minimized(owner);
    let around = if is_seen { below } else { free };
    let place = (
        around.x + (around.width - width) / 2,
        around.y + (around.height - height) / 2,
    );
    (
        place.0.min(free.x + free.width - width).max(free.x),
        place.1.min(free.y + free.height - height).max(free.y),
    )
}

/// Shows a window, and leaves the keyboard where it is.
pub(crate) fn show_behind(window: HWND) {
    // SAFETY: takes a handle, valid or not.
    let _ = unsafe { wm::ShowWindow(window, wm::SW_SHOWNA) };
}

/// Puts a window directly behind another one.
pub(crate) fn place_behind(window: HWND, above: HWND) {
    let flags = wm::SWP_NOMOVE | wm::SWP_NOSIZE | wm::SWP_NOACTIVATE | wm::SWP_NOOWNERZORDER;
    // SAFETY: takes handles, valid or not, and numbers.
    let _ = unsafe { wm::SetWindowPos(window, Some(above), 0, 0, 0, 0, flags) };
}

/// Gives the keyboard to a window, or has it get that once the user comes back to the
/// application.
pub(crate) fn activate(window: HWND) {
    // SAFETY: takes a handle, valid or not.
    let _ = unsafe { SetActiveWindow(window) };
}

/// The same, and also brings it in front of the windows of other programs. Windows allows it
/// as the last input was for this one.
pub(crate) fn bring_to_front(window: HWND) {
    // SAFETY: takes a handle, valid or not.
    let _ = unsafe { wm::SetForegroundWindow(window) };
}

/// Ends what the user does with a mouse button that is held in a control of a window.
pub(crate) fn end_drag_in(window: HWND) {
    // SAFETY: take nothing.
    unsafe {
        if contains(window, GetCapture()) {
            let _ = ReleaseCapture();
        }
    }
}

// ------------------------------------------------------------- controls -----

/// Whether a window has the keyboard, or gets it once the user comes back to the
/// application. That of an embedded Window has it with the one around it.
pub(crate) fn has_keyboard(window: HWND) -> bool {
    let active = active_window();
    !active.is_invalid() && active == top(window)
}

/// Whether two handles are the same, or the second is inside the first.
pub(crate) fn contains(window: HWND, inner: HWND) -> bool {
    // SAFETY: takes handles, valid or not.
    window == inner || unsafe { wm::IsChild(window, inner) }.as_bool()
}

/// The window that a control is in, however deep.
pub(crate) fn top(control: HWND) -> HWND {
    // SAFETY: takes a handle, valid or not.
    unsafe { wm::GetAncestor(control, wm::GA_ROOT) }
}

/// The first of a handle, its parent and so on for which there is an answer.
pub(crate) fn find_above<T>(control: HWND, find: impl Fn(HWND) -> Option<T>) -> Option<T> {
    let mut next = Some(control);
    while let Some(window) = next.filter(|window| !window.is_invalid()) {
        if let Some(found) = find(window) {
            return Some(found);
        }
        // SAFETY: takes a handle, valid or not.
        next = unsafe { wm::GetParent(window) }.ok();
    }
    None
}

/// Moves a control into another window, where it is above all others.
pub(crate) fn move_into(control: HWND, window: HWND) {
    // SAFETY: takes handles, valid or not.
    let _ = unsafe { wm::SetParent(control, Some(window)) };
    copy_cues(control, window);
}

/// Whether a control shows the focus follows its window: Windows does not show it
/// before the user has touched the keyboard.
pub(crate) fn copy_cues(control: HWND, window: HWND) {
    const ALL: usize = (wm::UISF_HIDEFOCUS | wm::UISF_HIDEACCEL) as usize;
    let change = |what: u32, flags: usize| {
        let change = WPARAM(what as usize | flags << 16);
        // SAFETY: the message has no pointers.
        unsafe { wm::SendMessageW(control, wm::WM_UPDATEUISTATE, Some(change), None) };
    };
    // SAFETY: the message has no pointers.
    let hidden = unsafe { wm::SendMessageW(window, wm::WM_QUERYUISTATE, None, None) }.0 as usize;
    change(wm::UIS_SET, hidden & ALL);
    change(wm::UIS_CLEAR, !hidden & ALL);
}

pub(crate) fn enable(control: HWND, is_enabled: bool) {
    // SAFETY: takes a handle, valid or not.
    let _ = unsafe { EnableWindow(control, is_enabled) };
}

pub(crate) fn is_enabled(control: HWND) -> bool {
    // SAFETY: takes a handle, valid or not.
    unsafe { IsWindowEnabled(control) }.as_bool()
}

/// Where a control goes in its window, and whether it is shown.
#[derive(Clone, Copy)]
pub(crate) struct Move {
    pub control: HWND,
    pub inside: HWND,
    pub place: Area,
    pub is_resized: bool,
    pub is_visible: bool,
}

/// Moves controls, those that are next to each other in one step, so that nothing in
/// between is seen. Windows can do that only with controls of the same window.
pub(crate) fn place(moves: &[Move]) {
    let mut moves = moves.to_vec();
    // Those of a ScrollView come after it, and stay so.
    let mut windows: Vec<HWND> = Vec::new();
    for one in &moves {
        if !windows.contains(&one.inside) {
            windows.push(one.inside);
        }
    }
    moves.sort_by_key(|one| windows.iter().position(|window| *window == one.inside));
    moves
        .chunk_by(|one, next| one.inside == next.inside)
        .for_each(place_together);
}

fn place_together(moves: &[Move]) {
    let flags_of = |one: &Move| {
        let mut flags = wm::SWP_NOZORDER | wm::SWP_NOACTIVATE;
        if one.is_resized {
            // A Label breaks its lines anew.
            flags |= wm::SWP_NOCOPYBITS;
        }
        flags
            | if one.is_visible {
                wm::SWP_SHOWWINDOW
            } else {
                wm::SWP_HIDEWINDOW
            }
    };
    let together = || {
        // SAFETY: the handle goes from one call to the next, and is not used
        // again after one has failed, which has freed it.
        unsafe {
            let mut all = wm::BeginDeferWindowPos(moves.len() as i32).ok()?;
            for one in moves {
                let Area {
                    x,
                    y,
                    width,
                    height,
                } = one.place;
                let flags = flags_of(one);
                let next = wm::DeferWindowPos(all, one.control, None, x, y, width, height, flags);
                all = next.ok()?;
            }
            wm::EndDeferWindowPos(all).ok()
        }
    };
    if moves.is_empty() || together().is_some() {
        return;
    }
    for one in moves {
        let Area {
            x,
            y,
            width,
            height,
        } = one.place;
        // SAFETY: takes a handle, valid or not, and numbers.
        let _ = unsafe { wm::SetWindowPos(one.control, None, x, y, width, height, flags_of(one)) };
    }
}

/// Whether a window is directly behind another one, or in front of all.
pub(crate) fn is_after(window: HWND, before: Option<HWND>) -> bool {
    // SAFETY: takes a handle, valid or not.
    unsafe { wm::GetWindow(window, wm::GW_HWNDPREV) }.ok() == before
}

/// Puts a window behind another one in the same, or in front of all.
pub(crate) fn put_after(window: HWND, before: Option<HWND>) {
    let flags = wm::SWP_NOMOVE | wm::SWP_NOSIZE | wm::SWP_NOACTIVATE;
    let after = before.unwrap_or(wm::HWND_TOP);
    // SAFETY: takes handles, valid or not, and numbers.
    let _ = unsafe { wm::SetWindowPos(window, Some(after), 0, 0, 0, 0, flags) };
}

/// Puts the controls of a window into this order, which is that of Tab. Others that are in
/// it, such as rows that are still to be destroyed, are passed over.
pub(crate) fn order(window: HWND, controls: &[HWND]) {
    let known: HashSet<isize> = controls.iter().map(|one| one.0 as isize).collect();
    let mut before = None;
    for &control in controls {
        // SAFETY: take handles, valid or not, and numbers.
        unsafe {
            let mut next = match before {
                Some(before) => wm::GetWindow(before, wm::GW_HWNDNEXT),
                None => wm::GetWindow(window, wm::GW_CHILD),
            };
            while let Ok(other) = next
                && !known.contains(&(other.0 as isize))
            {
                next = wm::GetWindow(other, wm::GW_HWNDNEXT);
            }
            if next != Ok(control) {
                put_after(control, before);
            }
        }
        before = Some(control);
    }
}

/// Changes these bits of the style of a control, which looks at them whenever it
/// draws.
fn restyle(control: HWND, bits: u32, to: u32) {
    // SAFETY: the calls take a handle, valid or not, and numbers.
    unsafe {
        let now = wm::GetWindowLongPtrW(control, wm::GWL_STYLE);
        let new = now & !(bits as isize) | to as isize;
        wm::SetWindowLongPtrW(control, wm::GWL_STYLE, new);
    }
    repaint(control);
}

/// Whether a button shows the line breaks in its text.
pub(crate) fn show_lines(button: HWND, has_lines: bool) {
    let bit = wm::BS_MULTILINE as u32;
    restyle(button, bit, if has_lines { bit } else { 0 });
}

/// Whether a Label breaks its lines.
pub(crate) fn style_label(label: HWND, wraps: bool) {
    restyle(label, class::LABEL_KIND, class::label_kind(wraps));
}

/// Has a text control do what it does when the user presses Enter.
pub(crate) fn press_enter(control: HWND) {
    let key = Some(WPARAM(VK_RETURN.0.into()));
    // SAFETY: the message has no pointers.
    unsafe { wm::SendMessageW(control, wm::WM_KEYDOWN, key, None) };
}

/// Clicks a button that has the focus. Any other takes it, and brings its window to
/// the front.
pub(crate) fn click(button: HWND) {
    // SAFETY: the message has no pointers.
    unsafe { wm::SendMessageW(button, wm::BM_CLICK, None, None) };
}

/// Has a button tell its window that it was clicked, as it does after a click.
/// Returns whether it can be clicked at all.
pub(crate) fn notify_click(button: HWND) -> bool {
    notify(button, wm::BN_CLICKED)
}

/// Has a control tell its window something, as it does after the user has operated
/// it. Returns whether the user can.
fn notify(control: HWND, what: u32) -> bool {
    // SAFETY: take handles, valid or not. The message carries that of the control,
    // as its documentation says.
    unsafe {
        let Ok(window) = wm::GetParent(control) else {
            return false;
        };
        let is_enabled = IsWindowEnabled(control).as_bool();
        if is_enabled {
            let what = WPARAM((what << 16) as usize);
            let control = LPARAM(control.0 as isize);
            wm::SendMessageW(window, wm::WM_COMMAND, Some(what), Some(control));
        }
        is_enabled
    }
}

/// Chooses an option of a Select and has it tell its window, as after a click in the
/// list. Returns whether it can be operated at all.
pub(crate) fn take_option(combo: HWND, option: usize) -> bool {
    let can_be = is_enabled(combo);
    if can_be {
        close_list(combo);
        choose(combo, Some(option));
        notify(combo, wm::CBN_SELCHANGE);
    }
    can_be
}

/// Changes the mark of a Checkbox and has it tell its window, as after a click.
/// Returns whether it can be clicked at all.
pub(crate) fn toggle(checkbox: HWND) -> bool {
    let can_be = is_enabled(checkbox);
    if can_be {
        set_checked(checkbox, !is_checked(checkbox));
        notify_click(checkbox);
    }
    can_be
}

// ---------------------------------------------------------------- focus -----

/// The window of this thread that has the keyboard, or gets it once the user
/// comes back to the application.
pub(crate) fn active_window() -> HWND {
    // SAFETY: takes nothing.
    unsafe { GetActiveWindow() }
}

pub(crate) fn focus() -> HWND {
    // SAFETY: takes nothing.
    unsafe { GetFocus() }
}

pub(crate) fn set_focus(window: HWND) {
    // SAFETY: takes a handle, valid or not.
    let _ = unsafe { SetFocus(Some(window)) };
}

// -------------------------------------------------------------- drawing -----

/// Has a window or a control draw itself again when its turn comes.
pub(crate) fn repaint(window: HWND) {
    // SAFETY: takes a handle, valid or not.
    let _ = unsafe { InvalidateRect(Some(window), None, true) };
}

/// The same with all that is in it.
pub(crate) fn repaint_all(window: HWND) {
    let flags = RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN;
    // SAFETY: takes a handle, valid or not.
    let _ = unsafe { RedrawWindow(Some(window), None, None, flags) };
}

/// Draws at once what a window and all that is in it have still to draw.
pub(crate) fn draw_now(window: HWND) {
    // SAFETY: takes a handle, valid or not.
    let _ = unsafe { RedrawWindow(Some(window), None, None, RDW_UPDATENOW | RDW_ALLCHILDREN) };
}

/// Whether a window and all that is in it have nothing left to draw, not looking
/// into what `is_host` says is the control of a NativeHost.
pub(crate) fn is_drawn(window: HWND, is_host: &dyn Fn(HWND) -> bool) -> bool {
    // SAFETY: takes a handle and no rectangle.
    if unsafe { GetUpdateRect(window, None, false) }.as_bool() {
        return false;
    }
    if is_host(window) {
        return true;
    }
    // SAFETY: takes a handle, valid or not.
    let mut next = unsafe { wm::GetWindow(window, wm::GW_CHILD) }.ok();
    while let Some(child) = next {
        if !is_drawn(child, is_host) {
            return false;
        }
        // SAFETY: takes a handle, valid or not.
        next = unsafe { wm::GetWindow(child, wm::GW_HWNDNEXT) }.ok();
    }
    true
}

// ------------------------------------------------------------- messages -----

/// The keys that a window itself has a use for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Key {
    Enter,
    Escape,
}

/// Whether a key is held that gives others another meaning.
pub(crate) fn is_modified() -> bool {
    let keys = [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN];
    // SAFETY: takes a number.
    keys.iter()
        .any(|key| unsafe { GetKeyState(key.0.into()) } < 0)
}

/// A press of the left button of the mouse.
#[derive(Clone, Copy)]
pub(crate) struct Click {
    pub target: HWND,
    /// On the button of the frame that closes the window.
    pub is_on_close: bool,
    /// Of the messages, in milliseconds.
    pub time: u32,
    pub at: (i32, i32),
}

/// How long after a click another one is the second of a double click, and how
/// far from it that may be: the width and height of an area around it.
pub(crate) fn double_click() -> (u32, (i32, i32)) {
    // SAFETY: take nothing, and constants.
    unsafe {
        let area = (
            wm::GetSystemMetrics(wm::SM_CXDOUBLECLK),
            wm::GetSystemMetrics(wm::SM_CYDOUBLECLK),
        );
        (GetDoubleClickTime(), area)
    }
}

/// What a loop has taken out of the queue of the thread.
pub(crate) struct Taken(wm::MSG);

/// The next message that waits, if any.
pub(crate) fn next_message() -> Option<Taken> {
    let mut message = wm::MSG::default();
    // SAFETY: `message` is there for the call to write into.
    let is_there = unsafe { wm::PeekMessageW(&mut message, None, 0, 0, wm::PM_REMOVE) };
    is_there.as_bool().then_some(Taken(message))
}

/// Returns once there is a message that [`next_message`] has not seen yet, or after this time.
///
/// This is `WaitMessage` with a time. Like that it does not return for what the thread has seen
/// and left in the queue. With `MWMO_INPUTAVAILABLE` it would, and the loop could not sleep for
/// as long as something is left there.
pub(crate) fn wait(timeout: Option<Duration>) {
    // A little more than asked for, or who waits for a moment would go round until it comes.
    let whole = |timeout: Duration| timeout.as_micros().div_ceil(1000);
    use windows::Win32::System::Threading::INFINITE;
    let timeout = timeout.map_or(INFINITE, |timeout| {
        u32::try_from(whole(timeout)).unwrap_or(INFINITE - 1)
    });
    // SAFETY: there are no handles.
    unsafe {
        wm::MsgWaitForMultipleObjectsEx(None, timeout, wm::QS_ALLINPUT, wm::MWMO_NONE);
    }
}

impl Taken {
    /// Somebody has called `PostQuitMessage`.
    pub fn is_quit(&self) -> bool {
        self.0.message == wm::WM_QUIT
    }

    /// Whether [`post`] has put it there for this window.
    pub fn was_posted_to(&self, window: HWND, message: u32) -> bool {
        self.0.hwnd == window && self.0.message == class::POSTED + message
    }

    /// The control that a key was pressed or released in.
    pub fn key_target(&self) -> Option<HWND> {
        let keys = wm::WM_KEYFIRST..=wm::WM_KEYLAST;
        (keys.contains(&self.0.message) && !self.0.hwnd.is_invalid()).then_some(self.0.hwnd)
    }

    /// Which of these keys was pressed, and whether it was up before.
    pub fn key(&self) -> Option<(Key, bool)> {
        const ENTER: usize = VK_RETURN.0 as usize;
        const ESCAPE: usize = VK_ESCAPE.0 as usize;
        let key = match self.0.wParam.0 {
            _ if self.0.message != wm::WM_KEYDOWN => return None,
            ENTER => Key::Enter,
            ESCAPE => Key::Escape,
            _ => return None,
        };
        Some((key, self.0.lParam.0 & (1 << 30) == 0))
    }

    /// Whether a control says that it takes this key, as the dialogs of Windows ask.
    pub fn is_wanted_by(&self, control: HWND) -> bool {
        let message = LPARAM(&raw const self.0 as isize);
        let key = Some(self.0.wParam);
        // SAFETY: the message is there until the call returns.
        let answer =
            unsafe { wm::SendMessageW(control, wm::WM_GETDLGCODE, key, Some(message)) }.0 as u32;
        answer & (wm::DLGC_WANTALLKEYS | wm::DLGC_WANTMESSAGE) != 0
    }

    /// Lets Windows do with a key what it does in a dialog: Tab moves the focus.
    /// Returns whether that was all.
    pub fn is_for_dialog(&self, window: HWND) -> bool {
        // SAFETY: takes a handle, valid or not, and a message.
        unsafe { wm::IsDialogMessageW(window, &self.0) }.as_bool()
    }

    /// A press of the left button of the mouse that is for one of the windows.
    /// Windows calls the second of two fast ones a double click only where both
    /// are in one window.
    pub fn click(&self) -> Option<Click> {
        const CLOSE: usize = wm::HTCLOSE as usize;
        let is_on_close = match self.0.message {
            wm::WM_LBUTTONDOWN | wm::WM_LBUTTONDBLCLK => false,
            wm::WM_NCLBUTTONDOWN | wm::WM_NCLBUTTONDBLCLK => self.0.wParam.0 == CLOSE,
            _ => return None,
        };
        (!self.0.hwnd.is_invalid()).then_some(Click {
            target: self.0.hwnd,
            is_on_close,
            time: self.0.time,
            at: (self.0.pt.x, self.0.pt.y),
        })
    }

    /// Where on the screen the pointer is, if it has moved.
    pub fn pointer(&self) -> Option<(i32, i32)> {
        let moves = [wm::WM_MOUSEMOVE, wm::WM_NCMOUSEMOVE];
        moves
            .contains(&self.0.message)
            .then_some((self.0.pt.x, self.0.pt.y))
    }

    /// Whether a key has gone down.
    pub fn is_key_press(&self) -> bool {
        [wm::WM_KEYDOWN, wm::WM_SYSKEYDOWN].contains(&self.0.message)
    }

    pub fn dispatch(&self) {
        // SAFETY: the message comes from the queue of this thread, unchanged.
        unsafe {
            let _ = wm::TranslateMessage(&self.0);
            wm::DispatchMessageW(&self.0);
        }
    }
}
