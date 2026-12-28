//! The controls of a Slider and a ProgressBar: the trackbar and the progress bar
//! of the Common Controls.

use nativane_core::SliderMove;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Controls::{
    ICC_BAR_CLASSES, ICC_PROGRESS_CLASS, INITCOMMONCONTROLSEX, InitCommonControlsEx,
    PBM_SETBARCOLOR, PBM_SETBKCOLOR, PBM_SETMARQUEE, PBM_SETPOS, PBM_SETRANGE32, PBS_MARQUEE,
    SetWindowTheme, TBM_SETLINESIZE, TBM_SETPAGESIZE, TBM_SETPOS, TBM_SETRANGEMAX, TBM_SETRANGEMIN,
    TBM_SETTHUMBLENGTH,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_CONTROL, VK_DOWN, VK_END, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RIGHT, VK_UP,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging as wm;
use windows::core::{PCWSTR, w};

use super::class::{Message, tell};
use super::restyle;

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
/// light window, and the plain one takes colours.
pub(crate) fn color_progress(bar: HWND, colors: Option<(COLORREF, COLORREF)>) {
    let plain = colors.map(|_| w!("")).unwrap_or(PCWSTR::null());
    // SAFETY: the names are static, or there is none.
    let _ = unsafe { SetWindowTheme(bar, plain, plain) };
    if let Some((filled, empty)) = colors {
        send(bar, PBM_SETBARCOLOR, 0, filled.0 as isize);
        send(bar, PBM_SETBKCOLOR, 0, empty.0 as isize);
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

/// The keys of a trackbar, which Windows has move the other way for some and
/// which cannot go to a maximum between two steps: the backend moves it.
pub(super) unsafe extern "system" fn slider_procedure(
    slider: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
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
        if message == wm::WM_NCDESTROY {
            let _ = RemoveWindowSubclass(slider, Some(slider_procedure), id);
        }
        DefSubclassProc(slider, message, wparam, lparam)
    }
}
