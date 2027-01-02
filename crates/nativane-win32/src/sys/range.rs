//! The controls of a Slider and a ProgressBar: the trackbar and the progress bar
//! of the Common Controls.

use nativane_core::SliderMove;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Controls::{
    CLR_DEFAULT, ICC_BAR_CLASSES, ICC_PROGRESS_CLASS, INITCOMMONCONTROLSEX, InitCommonControlsEx,
    PBM_SETBARCOLOR, PBM_SETBKCOLOR, PBM_SETMARQUEE, PBM_SETPOS, PBM_SETRANGE32, PBS_MARQUEE,
    SetWindowTheme, TBM_SETLINESIZE, TBM_SETPAGESIZE, TBM_SETPOS, TBM_SETRANGEMAX, TBM_SETRANGEMIN,
    TBM_SETTHUMBLENGTH,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_CONTROL, VK_DOWN, VK_END, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RIGHT, VK_UP,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging as wm;
use windows::core::{PCWSTR, w};

use super::class::{Message, tell};
use super::{automation, is_themed, restyle};

/// Which the `windows` crate does not have.
const TBM_GETPOS: u32 = wm::WM_USER;

/// The positions of a progress bar.
pub(crate) const PROGRESS_STEPS: u32 = 10_000;

/// Has the classes of both registered, within the activation context that is
/// active.
pub(super) fn register() {
    let classes = INITCOMMONCONTROLSEX {
        dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_BAR_CLASSES | ICC_PROGRESS_CLASS,
    };
    // SAFETY: the structure says its size. Registering twice changes nothing.
    let _ = unsafe { InitCommonControlsEx(&classes) };
}

fn send(control: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    let (wparam, lparam) = (Some(WPARAM(wparam)), Some(LPARAM(lparam)));
    // SAFETY: none of the messages sent here has a pointer.
    unsafe { wm::SendMessageW(control, message, wparam, lparam) }.0
}

/// Gives a trackbar `positions` above 0, where an arrow moves by `line` of them
/// and a page by `page`.
pub(crate) fn set_positions(slider: HWND, positions: u32, line: u32, page: u32) {
    send(slider, TBM_SETRANGEMIN, 0, 0);
    send(slider, TBM_SETRANGEMAX, 1, positions as isize);
    send(slider, TBM_SETLINESIZE, 0, line as isize);
    send(slider, TBM_SETPAGESIZE, 0, page as isize);
}

pub(crate) fn position(slider: HWND) -> u32 {
    send(slider, TBM_GETPOS, 0, 0) as u32
}

pub(crate) fn set_position(slider: HWND, position: u32) {
    send(slider, TBM_SETPOS, 1, position as isize);
}

/// Gives a progress bar these colours, of what is filled and of what is not, or
/// without them those of its look. The dark look of Windows for it is one for a
/// light window, and the plain one takes colours. That one has a white edge, which
/// goes.
pub(crate) fn color_progress(bar: HWND, colors: Option<(COLORREF, COLORREF)>) {
    // SAFETY: the names are static, or there is none, and the procedure is a
    // function of this module that takes itself out when the bar goes.
    unsafe {
        let is_known = RemoveWindowSubclass(bar, Some(edge_procedure), 1).as_bool();
        if colors.is_some() || is_known {
            let is_plain = usize::from(colors.is_some());
            let _ = SetWindowSubclass(bar, Some(edge_procedure), 1, is_plain);
            let name = colors.map(|_| w!("")).unwrap_or(PCWSTR::null());
            let _ = SetWindowTheme(bar, name, name);
        }
    }
    // Those of the system where it has no look, as in a contrast theme.
    let default = COLORREF(CLR_DEFAULT as u32);
    let (filled, empty) = colors.unwrap_or((default, default));
    send(bar, PBM_SETBARCOLOR, 0, filled.0 as isize);
    send(bar, PBM_SETBKCOLOR, 0, empty.0 as isize);
}

/// Sees to the edge of a progress bar that is or was dark, whenever its look has
/// changed. A bar without a look gives itself one, but does not do that again in a
/// contrast theme once it was taken away.
unsafe extern "system" fn edge_procedure(
    bar: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    is_plain: usize,
) -> LRESULT {
    const EDGE: u32 = wm::WS_EX_STATICEDGE.0;
    // SAFETY: the calls get what this function was called with, and numbers.
    unsafe {
        let answer = DefSubclassProc(bar, message, wparam, lparam);
        match message {
            wm::WM_THEMECHANGED => {
                let has_edge = is_plain == 0 && !is_themed(bar);
                let now = wm::GetWindowLongPtrW(bar, wm::GWL_EXSTYLE) & !(EDGE as isize);
                let new = now | if has_edge { EDGE as isize } else { 0 };
                wm::SetWindowLongPtrW(bar, wm::GWL_EXSTYLE, new);
                let flags = wm::SWP_NOMOVE | wm::SWP_NOSIZE | wm::SWP_NOZORDER;
                let flags = flags | wm::SWP_NOACTIVATE | wm::SWP_FRAMECHANGED;
                // Only now does Windows look at it.
                let _ = wm::SetWindowPos(bar, None, 0, 0, 0, 0, flags);
            }
            wm::WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(bar, Some(edge_procedure), id);
            }
            _ => {}
        }
        answer
    }
}

/// The length of the thumb in physical pixels, which the trackbar does not give
/// the scale of its window.
pub(crate) fn set_thumb_length(slider: HWND, length: i32) {
    send(slider, TBM_SETTHUMBLENGTH, length as usize, 0);
}

/// Shows a part of [`PROGRESS_STEPS`] of a progress bar, or, without one, has it
/// be one that runs, which [`run_progress`] starts.
pub(crate) fn set_progress(bar: HWND, position: Option<u32>) {
    let style = if position.is_none() { PBS_MARQUEE } else { 0 };
    // Stopped before the style goes, which would keep the timer.
    if position.is_some() {
        run_progress(bar, false);
    }
    restyle(bar, PBS_MARQUEE, style);
    if let Some(position) = position {
        send(bar, PBM_SETRANGE32, 0, PROGRESS_STEPS as isize);
        send(bar, PBM_SETPOS, position as usize, 0);
    }
}

/// Starts or stops what runs, which it does with a timer.
pub(crate) fn run_progress(bar: HWND, is_running: bool) {
    send(bar, PBM_SETMARQUEE, usize::from(is_running), 0);
}

/// What a trackbar does not do as a Slider: its keys, which Windows has move the
/// other way for some and which cannot go to a maximum between two steps, so the
/// backend moves it; the wheel; and what it says to UI Automation.
pub(super) unsafe extern "system" fn slider_procedure(
    slider: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    super::class::note_look(slider, message);
    let way = [
        (VK_LEFT, SliderMove::Back),
        (VK_DOWN, SliderMove::Back),
        (VK_RIGHT, SliderMove::Forward),
        (VK_UP, SliderMove::Forward),
        (VK_NEXT, SliderMove::PageBack),
        (VK_PRIOR, SliderMove::PageForward),
        (VK_HOME, SliderMove::Start),
        (VK_END, SliderMove::End),
    ]
    .into_iter()
    .find(|(key, _)| wparam.0 == usize::from(key.0))
    .map(|(_, way)| way);
    // SAFETY: the calls get what this function was called with.
    unsafe {
        let is_key = message == wm::WM_KEYDOWN || message == wm::WM_KEYUP;
        if is_key
            && let Some(way) = way
            && GetKeyState(VK_CONTROL.0.into()) >= 0
        {
            if message == wm::WM_KEYDOWN {
                tell(slider, Message::Step(way));
            }
            return LRESULT(0);
        }
        match message {
            // Scrolling past a Slider is not to move it. Windows hands the wheel to
            // the window around, and from there on.
            wm::WM_MOUSEWHEEL | wm::WM_MOUSEHWHEEL => {
                return wm::DefWindowProcW(slider, message, wparam, lparam);
            }
            wm::WM_GETOBJECT if automation::is_asked(lparam) => {
                if let Some(answer) = tell(slider, Message::Asked(wparam, lparam)) {
                    return LRESULT(answer);
                }
            }
            wm::WM_DESTROY => automation::forget(slider),
            wm::WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(slider, Some(slider_procedure), id);
            }
            _ if message == automation::choose_message() => {
                return LRESULT(tell(slider, Message::Chosen).unwrap_or(0));
            }
            _ => {}
        }
        DefSubclassProc(slider, message, wparam, lparam)
    }
}
