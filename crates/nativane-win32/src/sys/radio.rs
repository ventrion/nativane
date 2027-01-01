//! The radio buttons of a RadioGroup, which are alone in a window of their own, so
//! that Windows takes them for one group and knows nothing of another RadioGroup.
//!
//! They are not buttons that mark themselves: Windows sends the click of such a one
//! also when it gets the focus. What is marked is the backend's to say.

use std::cell::Cell;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, SetFocus, VK_DOWN, VK_LEFT, VK_RIGHT, VK_UP,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging as wm;

use super::class::button_procedure;
use super::{is_checked, is_modified, notify_click, parent, set_checked};

thread_local! {
    static IS_FOCUSING: Cell<bool> = const { Cell::new(false) };
}

/// Whether a radio button is being told that it has the focus. A click that it
/// sends then is none of the user's.
pub(crate) fn is_focusing_radio() -> bool {
    IS_FOCUSING.get()
}

/// The buttons of a group, in their order.
pub(crate) fn radios(group: HWND) -> Vec<HWND> {
    // SAFETY: take handles, valid or not.
    let first = unsafe { wm::GetWindow(group, wm::GW_CHILD) }.ok();
    let next = |button: &HWND| unsafe { wm::GetWindow(*button, wm::GW_HWNDNEXT) }.ok();
    std::iter::successors(first, next).collect()
}

/// Puts a button that is new behind those that a group has. The first one begins
/// the group for Windows.
pub(crate) fn append_radio(button: HWND) {
    let flags = wm::SWP_NOMOVE | wm::SWP_NOSIZE | wm::SWP_NOACTIVATE;
    // SAFETY: the calls take a handle, valid or not, and numbers.
    unsafe {
        let _ = wm::SetWindowPos(button, Some(wm::HWND_BOTTOM), 0, 0, 0, 0, flags);
        if wm::GetWindow(button, wm::GW_HWNDPREV).is_err() {
            let style = wm::GetWindowLongPtrW(button, wm::GWL_STYLE);
            wm::SetWindowLongPtrW(button, wm::GWL_STYLE, style | wm::WS_GROUP.0 as isize);
        }
    }
}

/// Where Tab enters a group: the chosen button, or the first.
pub(crate) fn radio_target(group: HWND) -> Option<HWND> {
    let all = radios(group);
    let chosen = all.iter().copied().find(|button| is_checked(*button));
    chosen.or_else(|| all.first().copied())
}

/// The button of a group that has the focus, or else where Tab enters it.
pub(crate) fn radio_stop(group: HWND) -> Option<HWND> {
    // SAFETY: takes no argument.
    let focus = unsafe { GetFocus() };
    let is_in = !focus.is_invalid() && parent(focus) == group;
    is_in.then_some(focus).or_else(|| radio_target(group))
}

/// Has Tab stop at one button of a group only: at the one with the focus, so that it
/// leaves the group from there, or else at [`radio_target`]. `leaving` is one that
/// is about to lose the focus.
pub(crate) fn set_radio_stop(group: HWND, leaving: Option<HWND>) {
    // SAFETY: takes no argument.
    let focus = unsafe { GetFocus() };
    let is_in = !focus.is_invalid() && parent(focus) == group && Some(focus) != leaving;
    let stop = is_in.then_some(focus).or_else(|| radio_target(group));
    for button in radios(group) {
        // SAFETY: the calls take a handle, valid or not, and numbers.
        unsafe {
            let style = wm::GetWindowLongPtrW(button, wm::GWL_STYLE);
            let bit = wm::WS_TABSTOP.0 as isize;
            let new = style & !bit | if Some(button) == stop { bit } else { 0 };
            if new != style {
                wm::SetWindowLongPtrW(button, wm::GWL_STYLE, new);
            }
        }
    }
}

/// Marks one button of a group, or none. None of them tells anybody.
pub(crate) fn mark_radios(group: HWND, chosen: Option<usize>) {
    for (place, button) in radios(group).into_iter().enumerate() {
        if is_checked(button) != (Some(place) == chosen) {
            set_checked(button, Some(place) == chosen);
        }
    }
    set_radio_stop(group, None);
}

/// Puts the buttons of a group one below the other, each as wide as the group.
pub(crate) fn arrange_radios(group: HWND, row: i32, gap: i32) {
    let (width, _) = super::client_size(group);
    for (place, button) in (0..).zip(radios(group)) {
        let flags = wm::SWP_NOZORDER | wm::SWP_NOACTIVATE | wm::SWP_NOCOPYBITS;
        let top = place * (row + gap);
        // SAFETY: takes handles, valid or not, and numbers.
        let _ = unsafe { wm::SetWindowPos(button, None, 0, top, width, row, flags) };
    }
}

/// The arrows choose the button before or behind the one with the focus, and go
/// around at the ends, as in a dialog of Windows.
pub(super) unsafe extern "system" fn radio_procedure(
    button: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    super::class::note_look(button, message);
    let key = wparam.0 as u16;
    let way = match message {
        wm::WM_KEYDOWN if key == VK_UP.0 || key == VK_LEFT.0 => Some(false),
        wm::WM_KEYDOWN if key == VK_DOWN.0 || key == VK_RIGHT.0 => Some(true),
        _ => None,
    };
    if let Some(forward) = way.filter(|_| !is_modified()) {
        let all = radios(parent(button));
        if let Some(place) = all.iter().position(|one| *one == button) {
            let step = if forward { 1 } else { all.len() - 1 };
            let next = all[(place + step) % all.len()];
            // SAFETY: takes a handle, valid or not.
            let _ = unsafe { SetFocus(Some(next)) };
            notify_click(next);
        }
        return LRESULT(0);
    }
    // SAFETY: the calls get what this function was called with.
    unsafe {
        match message {
            wm::WM_GETDLGCODE => {
                let code = wm::DLGC_WANTARROWS | wm::DLGC_RADIOBUTTON | wm::DLGC_BUTTON;
                return LRESULT(code as isize);
            }
            wm::WM_SETFOCUS => {
                IS_FOCUSING.set(true);
                let answer = button_procedure(button, message, wparam, lparam, id, data);
                IS_FOCUSING.set(false);
                return answer;
            }
            wm::WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(button, Some(radio_procedure), id);
                return DefSubclassProc(button, message, wparam, lparam);
            }
            _ => {}
        }
        button_procedure(button, message, wparam, lparam, id, data)
    }
}
