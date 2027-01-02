//! The control of a NativeHost, and the window of the application in it.

use std::cell::{Cell, RefCell};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetStockObject, SYSTEM_FONT};
use windows::Win32::System::Ole::OCM__BASE;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Controls::{COMPAREITEMSTRUCT, DELETEITEMSTRUCT, DRAWITEMSTRUCT, NMHDR};
use windows::Win32::UI::HiDpi::{
    AreDpiAwarenessContextsEqual, GetThreadDpiAwarenessContext, GetWindowDpiAwarenessContext,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging as wm;
use windows::core::{PCWSTR, Result, w};

use super::Area;
use super::class::{HOST_CLASS, Message, RELAY_CLASS, module, register, tell};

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

thread_local! {
    static RELAY: Cell<Option<HWND>> = const { Cell::new(None) };
    /// What the relay is passing on now, and to whom.
    static PASSING: RefCell<Vec<(Told, HWND)>> = const { RefCell::new(Vec::new()) };
}

/// A message of a control for its parent: its number, its `wParam` and whom it is
/// from. A control that passes it on keeps these.
type Told = (u32, usize, HWND);

/// The window in which controls for the application are made. Text fields and most
/// of the common controls tell the window that they were made in, also when they
/// are in another since. This one is never seen, lasts as long as the thread, and
/// passes on what it is told.
pub(super) fn relay() -> Result<HWND> {
    // SAFETY: take a handle, valid or not, and nothing.
    let is_usable = |relay: HWND| unsafe {
        // One of before the thread was told of the scale cannot be a parent of
        // controls that are made now.
        let own = wm::IsWindow(Some(relay)).as_bool();
        let scale = GetWindowDpiAwarenessContext(relay);
        own && AreDpiAwarenessContextsEqual(scale, GetThreadDpiAwarenessContext()).as_bool()
    };
    if let Some(relay) = RELAY.get().filter(|relay| is_usable(*relay)) {
        return Ok(relay);
    }
    register()?;
    // SAFETY: the class is registered, and its name and the title are static.
    let relay = unsafe {
        wm::CreateWindowExW(
            wm::WINDOW_EX_STYLE(0),
            RELAY_CLASS,
            w!(""),
            wm::WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(wm::HWND_MESSAGE),
            None,
            Some(module()),
            None,
        )
    }?;
    RELAY.set(Some(relay));
    Ok(relay)
}

/// Sends what a control tells to the window that the control is in now, as a
/// control does that asks for its parent. A NativeHost gives it back to the
/// content.
///
/// A combo box or a toolbar passes on what it gets from what is in it, to the
/// window that it was made in, which is this one again. Then it goes to the window
/// around it, or the two would send it to and fro without end.
pub(super) unsafe extern "system" fn relay_procedure(
    relay: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: with what this function was called with, so that what the message
    // points to is there until this returns.
    unsafe {
        // A text field with more lines asks for this on Escape.
        if message == wm::WM_CLOSE {
            return LRESULT(0);
        }
        if let Some(control) = sender(message, lparam) {
            let told = (message, wparam.0, control);
            let mut parent = wm::GetAncestor(control, wm::GA_PARENT);
            while has_passed_on(told, parent) {
                parent = wm::GetAncestor(parent, wm::GA_PARENT);
            }
            // While it is in no window it is in one of Windows, of another thread.
            if parent != relay && is_own_window(parent) {
                PASSING.with_borrow_mut(|passing| passing.push((told, parent)));
                let answer = wm::SendMessageW(parent, message, Some(wparam), Some(lparam));
                PASSING.with_borrow_mut(Vec::pop);
                return answer;
            }
        }
        wm::DefWindowProcW(relay, message, wparam, lparam)
    }
}

/// Whether a window that was sent this has sent it on to the relay. A NativeHost
/// never does, so what comes again while one is told is new.
fn has_passed_on(told: Told, window: HWND) -> bool {
    let is_under_way = PASSING.with_borrow(|passing| passing.contains(&(told, window)));
    // SAFETY: the name is static, and ends with a zero.
    let host = unsafe { HOST_CLASS.as_wide() };
    is_under_way && !class_name(window).encode_utf16().eq(host.iter().copied())
}

/// The control that a message for its parent is from.
///
/// # Safety
///
/// The arguments are those of a window procedure, so that what the message says
/// is a pointer is one that is valid until the procedure returns.
unsafe fn sender(message: u32, lparam: LPARAM) -> Option<HWND> {
    let pointer = lparam.0 as *const std::ffi::c_void;
    // SAFETY: by the contract of this function.
    let control = unsafe {
        match message {
            wm::WM_NOTIFY => pointer.cast::<NMHDR>().as_ref()?.hwndFrom,
            wm::WM_DRAWITEM => pointer.cast::<DRAWITEMSTRUCT>().as_ref()?.hwndItem,
            wm::WM_COMPAREITEM => pointer.cast::<COMPAREITEMSTRUCT>().as_ref()?.hwndItem,
            wm::WM_DELETEITEM => pointer.cast::<DELETEITEMSTRUCT>().as_ref()?.hwndItem,
            // These have none.
            wm::WM_MEASUREITEM | wm::WM_PARENTNOTIFY => return None,
            _ if FOR_THE_PARENT.contains(&message) => HWND(lparam.0 as *mut _),
            _ => return None,
        }
    };
    (!control.is_invalid()).then_some(control)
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

pub(super) fn has_style(window: HWND, style: wm::WINDOW_STYLE) -> bool {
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
    tab_stop(window, false)
}

/// The same, or the last one.
pub(crate) fn tab_stop(window: HWND, is_last: bool) -> Option<HWND> {
    if !has_style(window, wm::WS_VISIBLE) || has_style(window, wm::WS_DISABLED) {
        return None;
    }
    if has_style(window, wm::WS_TABSTOP) {
        return Some(window);
    }
    tab_stop_in(window, is_last)
}

/// The first window in another, or the last, that says that it takes the focus.
pub(crate) fn tab_stop_in(window: HWND, is_last: bool) -> Option<HWND> {
    // SAFETY: takes handles, valid or not.
    let step = |from, way| unsafe { wm::GetWindow(from, way) }.ok();
    let (end, way) = match is_last {
        true => (wm::GW_HWNDLAST, wm::GW_HWNDPREV),
        false => (wm::GW_HWNDFIRST, wm::GW_HWNDNEXT),
    };
    let mut next = step(window, wm::GW_CHILD).and_then(|child| step(child, end));
    while let Some(child) = next {
        if let Some(found) = tab_stop(child, is_last) {
            return Some(found);
        }
        next = step(child, way);
    }
    None
}
