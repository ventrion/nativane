//! The window of a ScrollView: its scroll bar, the wheel and the keys that scroll.

use nativane_core::ScrollAxis;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{DrawFocusRect, HDC};
use windows::Win32::System::SystemServices::{MK_CONTROL, MK_SHIFT};
use windows::Win32::UI::Controls::SetScrollInfo;
use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetKeyState, ReleaseCapture, VK_CONTROL, VK_DOWN, VK_END, VK_HOME, VK_LEFT,
    VK_MENU, VK_NEXT, VK_PRIOR, VK_RIGHT, VK_SHIFT, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging as wm;

use super::host::{first_tab_stop_in, has_style};
use super::{Taken, client_size, contains, focus, restyle};

/// Where the user wants a ScrollView to go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Way {
    /// So many lines forwards, or back if it is negative.
    Line(i32),
    /// The same with what is in view.
    Page(i32),
    Start,
    End,
    /// Where the thumb of the bar is.
    Thumb,
}

impl Way {
    /// What a bar says of what the user does with it.
    pub(super) fn of_bar(code: u32) -> Option<Way> {
        // Those of a horizontal one have the same numbers.
        Some(match wm::SCROLLBAR_COMMAND(code as i32) {
            wm::SB_LINEUP => Way::Line(-1),
            wm::SB_LINEDOWN => Way::Line(1),
            wm::SB_PAGEUP => Way::Page(-1),
            wm::SB_PAGEDOWN => Way::Page(1),
            wm::SB_THUMBPOSITION | wm::SB_THUMBTRACK => Way::Thumb,
            wm::SB_TOP => Way::Start,
            wm::SB_BOTTOM => Way::End,
            _ => return None,
        })
    }
}

/// A key that scrolls, where no control has a use for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ScrollKey {
    pub axis: ScrollAxis,
    pub way: Way,
}

impl Taken {
    /// Whether Tab was pressed, with whatever else.
    pub fn is_tab(&self) -> bool {
        self.0.message == wm::WM_KEYDOWN && self.0.wParam.0 == usize::from(VK_TAB.0)
    }

    /// Whether a key was pressed that scrolls, and none of those with it that give
    /// it another meaning.
    pub fn scroll_key(&self) -> Option<ScrollKey> {
        let (axis, way) = [
            (VK_UP, ScrollAxis::Vertical, Way::Line(-1)),
            (VK_DOWN, ScrollAxis::Vertical, Way::Line(1)),
            (VK_LEFT, ScrollAxis::Horizontal, Way::Line(-1)),
            (VK_RIGHT, ScrollAxis::Horizontal, Way::Line(1)),
            (VK_PRIOR, ScrollAxis::Vertical, Way::Page(-1)),
            (VK_NEXT, ScrollAxis::Vertical, Way::Page(1)),
            (VK_HOME, ScrollAxis::Vertical, Way::Start),
            (VK_END, ScrollAxis::Vertical, Way::End),
        ]
        .into_iter()
        .find(|(key, ..)| self.0.wParam.0 == usize::from(key.0))
        .map(|(_, axis, way)| (axis, way))?;
        let mut others = [VK_CONTROL, VK_SHIFT, VK_MENU].into_iter();
        // SAFETY: takes a number.
        let is_held = others.any(|key| unsafe { GetKeyState(key.0.into()) } < 0);
        (self.0.message == wm::WM_KEYDOWN && !is_held).then_some(ScrollKey { axis, way })
    }
}

/// Along which axis a message of the wheel is to scroll, and how many steps
/// forwards. Touchpads and some wheels send parts of a step. With Ctrl it is for
/// making things larger, which nobody here does.
pub(super) fn wheel(message: u32, keys: u32, amount: u32) -> Option<(ScrollAxis, f64)> {
    if keys & MK_CONTROL.0 != 0 {
        return None;
    }
    let steps = f64::from(amount as u16 as i16) / f64::from(wm::WHEEL_DELTA);
    let is_sideways = message == wm::WM_MOUSEHWHEEL;
    Some(if is_sideways {
        // To the right is positive, and so is away from the user.
        (ScrollAxis::Horizontal, steps)
    } else if keys & MK_SHIFT.0 != 0 {
        (ScrollAxis::Horizontal, -steps)
    } else {
        (ScrollAxis::Vertical, -steps)
    })
}

/// How many pixels a step of the wheel is, as the user has set it, for a line and a
/// page of this length.
pub(crate) fn wheel_distance(axis: ScrollAxis, line: i32, page: i32) -> i32 {
    let what = match axis {
        ScrollAxis::Vertical => wm::SPI_GETWHEELSCROLLLINES,
        ScrollAxis::Horizontal => wm::SPI_GETWHEELSCROLLCHARS,
    };
    let mut lines = 3_u32;
    let none = wm::SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
    // SAFETY: the number is there for the call to write into.
    let _ = unsafe { wm::SystemParametersInfoW(what, 0, Some((&raw mut lines).cast()), none) };
    // The largest number stands for a page. More than that nobody could follow.
    let lines = i32::try_from(lines).unwrap_or(i32::MAX);
    lines.saturating_mul(line).min(page)
}

/// The width of a vertical scroll bar, and the height of a horizontal one.
pub(crate) fn bar_sizes(dpi: u32) -> (i32, i32) {
    // SAFETY: takes numbers only.
    unsafe {
        (
            GetSystemMetricsForDpi(wm::SM_CXVSCROLL, dpi),
            GetSystemMetricsForDpi(wm::SM_CYHSCROLL, dpi),
        )
    }
}

fn bar_of(axis: ScrollAxis) -> wm::SCROLLBAR_CONSTANTS {
    match axis {
        ScrollAxis::Vertical => wm::SB_VERT,
        ScrollAxis::Horizontal => wm::SB_HORZ,
    }
}

/// Gives a view the bar for this axis, and only that.
pub(crate) fn set_axis(view: HWND, axis: ScrollAxis) {
    let (own, other) = match axis {
        ScrollAxis::Vertical => (wm::WS_VSCROLL, ScrollAxis::Horizontal),
        ScrollAxis::Horizontal => (wm::WS_HSCROLL, ScrollAxis::Vertical),
    };
    // As long as the other one has something to scroll, Windows shows it again with
    // the next call for this one.
    let nothing = wm::SCROLLINFO {
        cbSize: size_of::<wm::SCROLLINFO>() as u32,
        fMask: wm::SIF_RANGE | wm::SIF_PAGE | wm::SIF_POS,
        ..Default::default()
    };
    // SAFETY: `nothing` says how large it is.
    unsafe { SetScrollInfo(view, bar_of(other), &nothing, false) };
    restyle(view, wm::WS_VSCROLL.0 | wm::WS_HSCROLL.0, own.0);
    frame_anew(view);
}

/// What a scroll bar shows, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Bar {
    /// Where the content ends.
    pub end: i32,
    /// How much of it is in view.
    pub page: i32,
    pub position: i32,
}

/// Has the bar show this. It is there also if there is nothing to scroll.
pub(crate) fn set_bar(view: HWND, axis: ScrollAxis, bar: Bar) {
    let info = wm::SCROLLINFO {
        cbSize: size_of::<wm::SCROLLINFO>() as u32,
        fMask: wm::SIF_RANGE | wm::SIF_PAGE | wm::SIF_POS | wm::SIF_DISABLENOSCROLL,
        nMin: 0,
        nMax: (bar.end - 1).max(0),
        nPage: bar.page.max(0).cast_unsigned(),
        nPos: bar.position,
        ..Default::default()
    };
    // SAFETY: `info` says how large it is.
    unsafe { SetScrollInfo(view, bar_of(axis), &info, true) };
}

/// Where the user has the thumb of the bar, or else where it is.
pub(crate) fn thumb(view: HWND, axis: ScrollAxis) -> Option<i32> {
    let mut info = wm::SCROLLINFO {
        cbSize: size_of::<wm::SCROLLINFO>() as u32,
        fMask: wm::SIF_TRACKPOS,
        ..Default::default()
    };
    // SAFETY: `info` says how large it is, and is there for the call to write into.
    let found = unsafe { wm::GetScrollInfo(view, bar_of(axis), &mut info) };
    found.is_ok().then_some(info.nTrackPos)
}

/// Has Windows ask again how much of a window its bar takes.
pub(crate) fn frame_anew(view: HWND) {
    let flags = wm::SWP_NOMOVE | wm::SWP_NOSIZE | wm::SWP_NOZORDER;
    let flags = flags | wm::SWP_NOACTIVATE | wm::SWP_FRAMECHANGED;
    // SAFETY: takes a handle, valid or not, and numbers.
    let _ = unsafe { wm::SetWindowPos(view, None, 0, 0, 0, 0, flags) };
}

/// Ends what the user is dragging in a control, or with it.
pub(crate) fn release_mouse(control: HWND) {
    // SAFETY: take nothing.
    unsafe {
        if contains(control, GetCapture()) {
            let _ = ReleaseCapture();
        }
    }
}

/// Whether Tab stops at a view itself, which it does if nothing in it takes the
/// focus. Else it goes into it.
pub(crate) fn set_tab_stop(view: HWND, can_scroll: bool) {
    let has_stop = first_tab_stop_in(view).is_some();
    let is_stop = can_scroll && !has_stop;
    let set = |which, bit: u32, is_on: bool| {
        // SAFETY: takes a handle, valid or not, and numbers.
        unsafe {
            let now = wm::GetWindowLongPtrW(view, which);
            let new = now & !(bit as isize) | if is_on { bit as isize } else { 0 };
            if now != new {
                wm::SetWindowLongPtrW(view, which, new);
            }
        }
    };
    set(wm::GWL_STYLE, wm::WS_TABSTOP.0, is_stop);
    set(wm::GWL_EXSTYLE, wm::WS_EX_CONTROLPARENT.0, !is_stop);
}

/// Whether the focus of a window can be seen: Windows shows it once the user has
/// touched the keyboard.
pub(crate) fn shows_focus(window: HWND) -> bool {
    // SAFETY: the message has no pointers.
    let hidden = unsafe { wm::SendMessageW(window, wm::WM_QUERYUISTATE, None, None) }.0;
    focus() == window && hidden as u32 & wm::UISF_HIDEFOCUS == 0
}

/// Draws the dotted line of the focus along the edge of a view.
pub(crate) fn draw_focus(context: HDC, view: HWND) {
    let (right, bottom) = client_size(view);
    let area = RECT {
        right,
        bottom,
        ..Default::default()
    };
    // SAFETY: the context is valid while the view is being drawn.
    let _ = unsafe { DrawFocusRect(context, &area) };
}

pub(crate) fn is_tab_stop(view: HWND) -> bool {
    has_style(view, wm::WS_TABSTOP)
}
