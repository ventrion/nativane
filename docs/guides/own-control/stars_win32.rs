//! The rating on Windows: a trackbar that is drawn in another way. So it has the keys, and
//! screen readers know what it is and can set it. To call Windows is `unsafe`.
#![allow(unsafe_code)]

use std::rc::Rc;
use std::sync::OnceLock;

use nativane::NativeHost;
use nativane::win32::{HostContent, control, windows};

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    COLOR_GRAYTEXT, COLOR_HOTLIGHT, COLOR_WINDOWTEXT, DrawFocusRect, FillRect, GetSysColor,
    GetTextColor, HBRUSH, HDC, InvalidateRect,
};
use windows::Win32::Graphics::GdiPlus as gdi;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Accessibility::{CAccPropServices, IAccPropServices, PROPID_ACC_NAME};
use windows::Win32::UI::Controls::{
    CDDS_PREPAINT, CDRF_SKIPDEFAULT, NM_CUSTOMDRAW, NMCUSTOMDRAW, TBS_DOWNISLEFT, TBS_NOTICKS,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetFocus, IsWindowEnabled, SetFocus,
};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, DefWindowProcW, GetClientRect, GetParent, OBJID_CLIENT, SendMessageW,
    UISF_HIDEFOCUS, WINDOW_STYLE, WM_CTLCOLORSTATIC, WM_HSCROLL, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_MOUSEWHEEL, WM_NCDESTROY, WM_NOTIFY, WM_QUERYUISTATE, WM_USER, WS_TABSTOP,
};
use windows::core::PCWSTR;

// snippet: control
/// Messages of a trackbar.
const TBM_GETPOS: u32 = WM_USER;
const TBM_SETPOS: u32 = WM_USER + 5;
const TBM_SETRANGE: u32 = WM_USER + 6;
const TBM_SETPAGESIZE: u32 = WM_USER + 21;
/// What a control tells its parent comes back to it, with this added.
const OCM_BASE: u32 = 0x2000;

/// What the rest of the application has of the control.
#[derive(Clone)]
pub struct Stars(Option<HWND>);

/// What belongs to the window, and goes with it.
struct Own {
    /// What `on_change` has been told, or `show` has set.
    value: u32,
    on_change: Rc<dyn Fn(u32)>,
}

impl Stars {
    /// `on_change` is called when the user has changed the value.
    pub fn new(name: &str, on_change: impl Fn(u32) + 'static) -> Stars {
        let styles = WS_TABSTOP | WINDOW_STYLE(TBS_NOTICKS | TBS_DOWNISLEFT);
        let Ok(window) = control("msctls_trackbar32", "", styles, 136.0, 24.0) else {
            return Stars(None);
        };
        send(window, TBM_SETRANGE, 0, 5 << 16);
        send(window, TBM_SETPAGESIZE, 0, 1);
        let on_change = Rc::new(on_change);
        let own = Box::into_raw(Box::new(Own {
            value: 0,
            on_change,
        }));
        let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
        // SAFETY: the procedure frees `own` with the last message of the window. The name
        // ends with a zero and lives until the call returns.
        unsafe {
            let _ = SetWindowSubclass(window, Some(procedure), 1, own as usize);
            if let Ok(names) = CoCreateInstance::<_, IAccPropServices>(
                &CAccPropServices,
                None,
                CLSCTX_INPROC_SERVER,
            ) {
                let object = OBJID_CLIENT.0 as u32;
                let name = PCWSTR(name.as_ptr());
                let _ = names.SetHwndPropStr(window, object, CHILDID_SELF, PROPID_ACC_NAME, name);
            }
        }
        Stars(Some(window))
    }

    pub fn put_into(&self, host: NativeHost) {
        if let Some(window) = self.0 {
            host.content(window);
        }
    }

    /// Shows a value, without a call of `on_change`.
    pub fn show(&self, value: u32) {
        if let Some(window) = self.0 {
            send(window, SHOW, value as usize, 0);
        }
    }

    /// Windows disables only the host around it, and draws nothing again.
    pub fn enable(&self, on: bool) {
        if let Some(window) = self.0 {
            // SAFETY: takes a handle, valid or not.
            unsafe {
                let _ = EnableWindow(window, on);
                let _ = InvalidateRect(Some(window), None, false);
            }
        }
    }
}

/// A message of our own, beyond those of a trackbar.
const SHOW: u32 = WM_USER + 0x200;

fn send(window: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: takes numbers, and a handle, valid or not.
    unsafe { SendMessageW(window, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))).0 }
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    own: usize,
) -> LRESULT {
    const NOTIFY: u32 = OCM_BASE + WM_NOTIFY;
    const SCROLL: u32 = OCM_BASE + WM_HSCROLL;
    let own = own as *mut Own;
    // SAFETY: the calls get what this function was called with. `Stars::new` has made
    // `own`, only this thread uses it, and no reference to it is held over a call.
    unsafe {
        match message {
            SHOW => {
                (*own).value = wparam.0 as u32;
                send(window, TBM_SETPOS, 1, wparam.0 as isize);
            }
            WM_LBUTTONDOWN => {
                let _ = SetFocus(Some(window));
                let x = i32::from(lparam.0 as i16) * 96 / GetDpiForWindow(window) as i32;
                choose(window, own, (x / 28 + 1).clamp(0, 5) as u32);
            }
            // '0' to '5'. The trackbar has the arrows, and Home and End.
            WM_KEYDOWN if (0x30..=0x35).contains(&wparam.0) => {
                choose(window, own, wparam.0 as u32 - 0x30);
            }
            // The trackbar has moved, by a key or a screen reader.
            SCROLL => choose(window, own, send(window, TBM_GETPOS, 0, 0) as u32),
            // The wheel scrolls what is around the control and does not change it.
            WM_MOUSEWHEEL => return DefWindowProcW(window, message, wparam, lparam),
            NOTIFY => {
                let draws = &*(lparam.0 as *const NMCUSTOMDRAW);
                if draws.hdr.code != NM_CUSTOMDRAW || draws.dwDrawStage != CDDS_PREPAINT {
                    return DefSubclassProc(window, message, wparam, lparam);
                }
                draw(window, draws.hdc, (*own).value);
                return LRESULT(CDRF_SKIPDEFAULT as isize);
            }
            WM_NCDESTROY => {
                drop(Box::from_raw(own));
                return DefSubclassProc(window, message, wparam, lparam);
            }
            _ => return DefSubclassProc(window, message, wparam, lparam),
        }
    }
    LRESULT(0)
}

/// The user wants this value.
///
/// # Safety
/// `own` is that of the window.
unsafe fn choose(window: HWND, own: *mut Own, wanted: u32) {
    // SAFETY: the caller sees to it. The function lives on if it destroys the window.
    unsafe {
        if wanted != (*own).value {
            let on_change = Rc::clone(&(*own).on_change);
            send(window, SHOW, wanted as usize, 0);
            on_change(wanted);
        }
    }
}
// end: control

// snippet: drawing
/// Draws five stars of 24 by 24, 28 from one to the next, in logical pixels, with GDI+,
/// as GDI has no smooth edges.
fn draw(window: HWND, context: HDC, value: u32) {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        let input = gdi::GdiplusStartupInput {
            GdiplusVersion: 1,
            ..Default::default()
        };
        let mut token = 0;
        // SAFETY: both live until the call returns. It stays started until the program ends.
        unsafe { gdi::GdiplusStartup(&mut token, &input, std::ptr::null_mut()) };
    });
    // SAFETY: takes handles that are valid, and places that live until each call returns.
    // What GDI+ makes is deleted once. What it cannot make is null, which it refuses.
    unsafe {
        let mut area = RECT::default();
        let _ = GetClientRect(window, &mut area);
        // The background of the window around it, also if that is dark.
        if let Ok(host) = GetParent(window) {
            let (own, on) = (LPARAM(window.0 as isize), WPARAM(context.0 as usize));
            let background = SendMessageW(host, WM_CTLCOLORSTATIC, Some(on), Some(own));
            FillRect(context, &area, HBRUSH(background.0 as *mut _));
        }
        // Two colours that are right with a contrast theme as well.
        let color = match IsWindowEnabled(window).as_bool() {
            true => COLOR_HOTLIGHT,
            false => COLOR_GRAYTEXT,
        };
        let [mut red, mut green, mut blue, _] = GetSysColor(color).to_le_bytes();
        // Windows has no colours for a dark application: there the text has another one
        // than elsewhere, and the stars are half as far from white.
        if IsWindowEnabled(window).as_bool()
            && GetTextColor(context) != COLORREF(GetSysColor(COLOR_WINDOWTEXT))
        {
            [red, green, blue] = [red, green, blue].map(|part| part / 2 + 128);
        }
        let color = u32::from_be_bytes([255, red, green, blue]);
        let scale = GetDpiForWindow(window) as f32 / 96.0;

        let (mut graphics, mut pen) = (std::ptr::null_mut(), std::ptr::null_mut());
        let mut brush = std::ptr::null_mut();
        gdi::GdipCreateFromHDC(context, &mut graphics);
        gdi::GdipSetSmoothingMode(graphics, gdi::SmoothingModeAntiAlias);
        gdi::GdipCreatePen1(color, 1.5 * scale, gdi::UnitPixel, &mut pen);
        gdi::GdipSetPenLineJoin(pen, gdi::LineJoinRound);
        gdi::GdipCreateSolidFill(color, &mut brush);
        for star in 0..5 {
            let corners: [gdi::PointF; 10] = std::array::from_fn(|corner| {
                // The first one is at the top, and each second one further inside.
                let angle = (corner as f32 * 36.0 - 90.0).to_radians();
                let radius = if corner % 2 == 0 { 10.5 } else { 4.8 };
                gdi::PointF {
                    X: scale * (28.0 * star as f32 + 12.0 + radius * angle.cos()),
                    Y: scale * (12.6 + radius * angle.sin()),
                }
            });
            if star < value {
                let (corners, winding) = (corners.as_ptr(), gdi::FillModeWinding);
                gdi::GdipFillPolygon(graphics, brush.cast(), corners, 10, winding);
            }
            gdi::GdipDrawPolygon(graphics, pen, corners.as_ptr(), 10);
        }
        gdi::GdipDeleteBrush(brush.cast());
        gdi::GdipDeletePen(pen);
        gdi::GdipDeleteGraphics(graphics);

        // Windows hides it until the user takes the keyboard.
        let hides = send(window, WM_QUERYUISTATE, 0, 0) as u32 & UISF_HIDEFOCUS != 0;
        if GetFocus() == window && !hides {
            let _ = DrawFocusRect(context, &area);
        }
    }
}
// end: drawing
