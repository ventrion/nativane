//! The control of a NativeHost, and the window of the application in it.

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetStockObject, SYSTEM_FONT};
use windows::Win32::System::Ole::OCM__BASE;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging as wm;
use windows::core::{PCWSTR, w};

use super::Area;
use super::class::{Message, module, tell};

/// The messages with which a control asks or tells the window that it is in.
const FOR_THE_PARENT: [u32; 16] = [
    wm::WM_COMMAND,
    wm::WM_NOTIFY,
    wm::WM_HSCROLL,
    wm::WM_VSCROLL,
    wm::WM_DRAWITEM,
    wm::WM_MEASUREITEM,
    wm::WM_DELETEITEM,
    wm::WM_COMPAREITEM,
    wm::WM_VKEYTOITEM,
    wm::WM_CHARTOITEM,
    wm::WM_PARENTNOTIFY,
    wm::WM_CTLCOLOREDIT,
    wm::WM_CTLCOLORLISTBOX,
    wm::WM_CTLCOLORBTN,
    wm::WM_CTLCOLORSCROLLBAR,
    wm::WM_CTLCOLORSTATIC,
];

/// The control of a NativeHost. What the content tells it is none of its business,
/// and the application has no part in it. So it gives the content each of these
/// messages back, as the containers of ActiveX controls do: with `OCM__BASE` added
/// to its number. What it leaves without an answer gets that of any window of the
/// backend.
pub(super) unsafe extern "system" fn procedure(
    host: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: with what this function was called with. What the message points to is
    // there until this returns.
    unsafe {
        if FOR_THE_PARENT.contains(&message)
            && let Ok(content) = wm::GetWindow(host, wm::GW_CHILD)
        {
            let returned = OCM__BASE + message;
            let answer = wm::SendMessageW(content, returned, Some(wparam), Some(lparam));
            if answer.0 != 0 {
                return answer;
            }
        }
        super::class::procedure(host, message, wparam, lparam)
    }
}

/// Has the backend told of what happens to the content of a NativeHost, until
/// [`leave_content`].
pub(crate) fn follow_content(window: HWND) {
    // SAFETY: the procedure is a function of this module. It takes itself out when
    // the window goes.
    let _ = unsafe { SetWindowSubclass(window, Some(content_procedure), CONTENT, 0) };
}

pub(crate) fn leave_content(window: HWND) {
    // SAFETY: takes a handle, valid or not, and does nothing if it is not there.
    let _ = unsafe { RemoveWindowSubclass(window, Some(content_procedure), CONTENT) };
}

const CONTENT: usize = 1;

unsafe extern "system" fn content_procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    match message {
        wm::WM_WINDOWPOSCHANGING => {
            // SAFETY: the message points to this, which nobody else uses until this
            // returns.
            if let Some(place) = unsafe { (lparam.0 as *mut wm::WINDOWPOS).as_mut() } {
                tell(window, Message::Placing(place));
            }
        }
        wm::WM_NCDESTROY => {
            tell(window, Message::Gone);
            leave_content(window);
        }
        _ => {}
    }
    // SAFETY: with what this function was called with.
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}

/// Keeps a window where it is, and as large. Returns the size that was asked for,
/// if any.
pub(crate) fn keep_place(place: &mut wm::WINDOWPOS) -> Option<(i32, i32)> {
    let size = (!place.flags.contains(wm::SWP_NOSIZE)).then_some((place.cx, place.cy));
    place.flags |= wm::SWP_NOSIZE | wm::SWP_NOMOVE;
    size
}

/// Whether this is a window of this thread.
pub(crate) fn is_own_window(window: HWND) -> bool {
    // SAFETY: takes a handle, valid or not. The answer is 0 for one that is not.
    unsafe { wm::GetWindowThreadProcessId(window, None) == GetCurrentThreadId() }
}

pub(crate) fn is_child(window: HWND) -> bool {
    has_style(window, wm::WS_CHILD)
}

fn has_style(window: HWND, style: wm::WINDOW_STYLE) -> bool {
    // SAFETY: takes a handle, valid or not.
    let styles = unsafe { wm::GetWindowLongPtrW(window, wm::GWL_STYLE) };
    styles as u32 & style.0 == style.0
}

/// What a window is in. For one in no window it is what Windows has for all of
/// these, and for a handle that is not valid none.
pub(crate) fn parent(window: HWND) -> HWND {
    // SAFETY: takes a handle, valid or not.
    unsafe { wm::GetAncestor(window, wm::GA_PARENT) }
}

/// Whether a child window has `HWND_MESSAGE` for its parent.
pub(crate) fn is_in_no_window(window: HWND) -> bool {
    // Windows does not tell, but another one has the same parent.
    // SAFETY: the class is one of Windows, and the text is static. The window is
    // destroyed once.
    unsafe {
        let other = wm::CreateWindowExW(
            wm::WINDOW_EX_STYLE(0),
            w!("Static"),
            PCWSTR::null(),
            wm::WS_CHILD,
            0,
            0,
            0,
            0,
            Some(wm::HWND_MESSAGE),
            None,
            Some(module()),
            None,
        );
        other.is_ok_and(|other| {
            let nowhere = parent(other);
            let _ = wm::DestroyWindow(other);
            parent(window) == nowhere
        })
    }
}

/// Takes a window out of the one that it is in. It stays alive, and is not seen.
pub(crate) fn take_out(window: HWND) {
    // SAFETY: takes handles, valid or not.
    let _ = unsafe { wm::SetParent(window, Some(wm::HWND_MESSAGE)) };
}

/// Gives the content of a NativeHost the whole place.
pub(crate) fn fill(window: HWND, place: Area) {
    let Area {
        x,
        y,
        width,
        height,
    } = place;
    let flags = wm::SWP_NOZORDER | wm::SWP_NOACTIVATE;
    // SAFETY: takes a handle, valid or not, and numbers.
    let _ = unsafe { wm::SetWindowPos(window, None, x, y, width, height, flags) };
}

/// Whether a window has a font of its own. Without one it is that of Windows 3, which
/// some classes say and others do not.
pub(crate) fn has_font(window: HWND) -> bool {
    // SAFETY: the message has no pointers, and the font is one of Windows.
    unsafe {
        let font = wm::SendMessageW(window, wm::WM_GETFONT, None, None).0;
        font != 0 && font != GetStockObject(SYSTEM_FONT).0 as isize
    }
}

/// Takes away the font that a window was given.
pub(crate) fn take_font(window: HWND) {
    // SAFETY: the message has no pointers.
    unsafe { wm::SendMessageW(window, wm::WM_SETFONT, None, None) };
}

/// The name of the class of a window.
pub(crate) fn class_name(window: HWND) -> String {
    // The longest name that Windows allows, and a zero.
    let mut name = [0; 257];
    // SAFETY: the slice is there for the call to write into.
    let length = unsafe { wm::GetClassNameW(window, &mut name) };
    let length = usize::try_from(length).unwrap_or(0);
    String::from_utf16_lossy(name.get(..length).unwrap_or_default())
}

/// A window, or the first one in it, that says that it takes the focus. What is
/// hidden or disabled is passed over with all that is in it.
pub(crate) fn first_tab_stop(window: HWND) -> Option<HWND> {
    if !has_style(window, wm::WS_VISIBLE) || has_style(window, wm::WS_DISABLED) {
        return None;
    }
    if has_style(window, wm::WS_TABSTOP) {
        return Some(window);
    }
    // SAFETY: takes a handle, valid or not.
    let mut next = unsafe { wm::GetWindow(window, wm::GW_CHILD) }.ok();
    while let Some(child) = next {
        if let Some(found) = first_tab_stop(child) {
            return Some(found);
        }
        // SAFETY: takes a handle, valid or not.
        next = unsafe { wm::GetWindow(child, wm::GW_HWNDNEXT) }.ok();
    }
    None
}
