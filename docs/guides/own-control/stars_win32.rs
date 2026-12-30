//! The rating on Windows: a trackbar that is drawn in another way. So it has the keys, and
//! screen readers know what it is and can set it. To call Windows is `unsafe`.
#![allow(unsafe_code)]

use std::rc::Rc;
use std::sync::OnceLock;

use nativane::NativeHost;
use nativane::win32::{HostContent, control, windows};

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, COLOR_GRAYTEXT, COLOR_HOTLIGHT, COLOR_WINDOWTEXT, DrawFocusRect, EndPaint,
    FillRect, GetSysColor, GetTextColor, HBRUSH, HDC, InvalidateRect, PAINTSTRUCT,
};
use windows::Win32::Graphics::GdiPlus as gdi;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::Accessibility::{CAccPropServices, IAccPropServices, PROPID_ACC_NAME};
use windows::Win32::UI::Controls::{
    BPBF_COMPATIBLEBITMAP, BeginBufferedPaint, EndBufferedPaint, TBS_DOWNISLEFT, TBS_NOTICKS,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetFocus, GetKeyState, IsWindowEnabled, SetFocus, VK_CONTROL,
};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, DefWindowProcW, GetClientRect, GetParent, IsWindowVisible, KillTimer,
    OBJID_CLIENT, SPI_GETCLIENTAREAANIMATION, SendMessageW, SetTimer, SystemParametersInfoW,
    UISF_HIDEFOCUS, WINDOW_STYLE, WM_CTLCOLORSTATIC, WM_ERASEBKGND, WM_KEYDOWN, WM_KILLFOCUS,
    WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_MOUSEWHEEL, WM_NCDESTROY, WM_PAINT, WM_PRINTCLIENT,
    WM_QUERYUISTATE, WM_SETFOCUS, WM_TIMER, WM_UPDATEUISTATE, WM_USER, WS_TABSTOP,
};
use windows::core::{BOOL, PCWSTR};

/// Messages of a trackbar.
const TBM_GETPOS: u32 = WM_USER;
const TBM_SETPOS: u32 = WM_USER + 5;
const TBM_SETRANGE: u32 = WM_USER + 6;
const TBM_SETPAGESIZE: u32 = WM_USER + 21;

/// What the rest of the application has of the control.
#[derive(Clone)]
pub struct Stars(Option<HWND>);

impl Stars {
    // snippet: widget
    /// `on_change` is called when the user has changed the value.
    pub fn new(name: &str, on_change: impl Fn(u32) + 'static) -> Stars {
        let styles = WS_TABSTOP | WINDOW_STYLE(TBS_NOTICKS | TBS_DOWNISLEFT);
        // In logical pixels. The application sees an error of this among its others.
        let Ok(window) = control("msctls_trackbar32", "", styles, 5.0 * 28.0 - 4.0, 24.0) else {
            return Stars(None);
        };
        send(window, TBM_SETRANGE, 0, 5 << 16);
        send(window, TBM_SETPAGESIZE, 0, 1);
        let own = Box::into_raw(Box::new(Own {
            value: 0,
            filled: 0.0,
            is_filling: false,
            last_picture: 0,
            on_change: Rc::new(on_change),
        }));
        // SAFETY: the procedure frees `own` with the last message of the window.
        unsafe {
            let _ = SetWindowSubclass(window, Some(procedure), 1, own as usize);
        }
        set_name(window, name);
        Stars(Some(window))
    }
    // end: widget

    pub fn put_into(&self, host: NativeHost) {
        if let Some(window) = self.0 {
            host.content(window);
        }
    }

    // snippet: value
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
    // end: value
}

fn send(window: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: takes numbers, and a handle, valid or not.
    unsafe { SendMessageW(window, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))).0 }
}

// snippet: widget
/// What belongs to the window, and goes with it.
struct Own {
    value: u32,
    /// How many stars are filled just now, while that changes.
    filled: f64,
    is_filling: bool,
    last_picture: u64,
    on_change: Rc<dyn Fn(u32)>,
}

/// A message and a timer of our own, beyond those of a trackbar.
const SHOW: u32 = WM_USER + 0x200;
const FILLING: usize = 0x51;

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    own: usize,
) -> LRESULT {
    let own = own as *mut Own;
    // SAFETY: the calls get what this function was called with. `Stars::new` has made
    // `own`, only this thread uses it, and no reference to it is held over a call.
    unsafe {
        if take_input(window, own, message, wparam, lparam) {
            return LRESULT(0);
        }
        match message {
            SHOW => show(window, own, wparam.0 as u32),
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                draw(window, BeginPaint(window, &mut paint), (*own).filled);
                let _ = EndPaint(window, &paint);
            }
            // For a picture of the window.
            WM_PRINTCLIENT => draw(window, HDC(wparam.0 as *mut _), (*own).filled),
            WM_ERASEBKGND => return LRESULT(1),
            WM_TIMER if wparam.0 == FILLING => fill_more(window, own),
            WM_NCDESTROY => {
                drop(Box::from_raw(own));
                return DefSubclassProc(window, message, wparam, lparam);
            }
            _ => {
                let result = DefSubclassProc(window, message, wparam, lparam);
                // The line around it comes or goes.
                if matches!(message, WM_SETFOCUS | WM_KILLFOCUS | WM_UPDATEUISTATE) {
                    let _ = InvalidateRect(Some(window), None, false);
                }
                // The trackbar may have moved, by a key or a screen reader.
                let place = DefSubclassProc(window, TBM_GETPOS, WPARAM(0), LPARAM(0));
                choose(window, own, place.0 as i32);
                return result;
            }
        }
    }
    LRESULT(0)
}
// end: widget

// snippet: value
/// # Safety
/// `own` is that of the window, here and below.
unsafe fn show(window: HWND, own: *mut Own, value: u32) {
    // SAFETY: the caller sees to it.
    unsafe {
        (*own).value = value;
        DefSubclassProc(window, TBM_SETPOS, WPARAM(1), LPARAM(value as isize));
        fill(window, own);
    }
}

/// The user wants this value.
unsafe fn choose(window: HWND, own: *mut Own, wanted: i32) {
    let wanted = wanted.clamp(0, 5) as u32;
    // SAFETY: the caller sees to it. The function lives on if it destroys the window.
    unsafe {
        if wanted != (*own).value {
            let on_change = Rc::clone(&(*own).on_change);
            show(window, own, wanted);
            on_change(wanted);
        }
    }
}
// end: value

// snippet: input
/// Whether the message was for the control and not for the trackbar.
unsafe fn take_input(
    window: HWND,
    own: *mut Own,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> bool {
    // SAFETY: the caller sees to it.
    unsafe {
        match message {
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                let _ = SetFocus(Some(window));
                let x = i32::from(lparam.0 as i16) * 96 / GetDpiForWindow(window) as i32;
                choose(window, own, x / 28 + 1);
            }
            // '0' to '5'. The trackbar has the arrows, and Home and End.
            WM_KEYDOWN
                if (0x30..=0x35).contains(&wparam.0) && GetKeyState(VK_CONTROL.0.into()) >= 0 =>
            {
                choose(window, own, wparam.0 as i32 - 0x30);
            }
            // The wheel scrolls what is around the control and does not change it.
            WM_MOUSEWHEEL => {
                DefWindowProcW(window, message, wparam, lparam);
            }
            _ => return false,
        }
    }
    true
}
// end: input

// snippet: names
/// That it is a slider, and its value, a screen reader gets from the trackbar.
fn set_name(window: HWND, name: &str) {
    let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
    // SAFETY: the name ends with a zero and lives until the call returns.
    unsafe {
        if let Ok(names) =
            CoCreateInstance::<_, IAccPropServices>(&CAccPropServices, None, CLSCTX_INPROC_SERVER)
        {
            let (object, name) = (OBJID_CLIENT.0 as u32, PCWSTR(name.as_ptr()));
            let _ = names.SetHwndPropStr(window, object, CHILDID_SELF, PROPID_ACC_NAME, name);
        }
    }
}
// end: names

// snippet: animation
/// Fills the stars one after the other, each in 40 ms. The timer ends once `value` is
/// reached.
unsafe fn fill_more(window: HWND, own: *mut Own) {
    // SAFETY: the caller sees to it.
    unsafe {
        let now = GetTickCount64();
        let step = (now - (*own).last_picture) as f64 / 40.0;
        let rest = f64::from((*own).value) - (*own).filled;
        (*own).last_picture = now;
        // Exactly the value at the end, which a sum would miss by a hair.
        (*own).filled = f64::from((*own).value) - (rest - rest.clamp(-step, step));
        (*own).is_filling = rest.abs() > step;
        if !(*own).is_filling {
            let _ = KillTimer(Some(window), FILLING);
        }
        let _ = InvalidateRect(Some(window), None, false);
    }
}

unsafe fn fill(window: HWND, own: *mut Own) {
    let mut is_animated = BOOL(0);
    // SAFETY: the caller sees to it, and the answer goes to a place of its type.
    unsafe {
        let place = Some((&raw mut is_animated).cast());
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, place, Default::default());
        // Not before it is seen, and not if the user has switched animations off.
        if !is_animated.as_bool() || !IsWindowVisible(window).as_bool() {
            (*own).filled = (*own).value.into();
            let _ = InvalidateRect(Some(window), None, false);
        } else if !(*own).is_filling {
            (*own).is_filling = true;
            (*own).last_picture = GetTickCount64();
            SetTimer(Some(window), FILLING, 15, None);
        }
    }
}
// end: animation

// snippet: colors
/// The colour for the stars, once the window has set those of `context`: red, green and blue.
fn color_of(window: HWND, context: HDC) -> [u8; 3] {
    // SAFETY: takes handles that are valid.
    unsafe {
        let is_enabled = IsWindowEnabled(window).as_bool();
        // Two that are right with a contrast theme as well.
        let color = match is_enabled {
            true => COLOR_HOTLIGHT,
            false => COLOR_GRAYTEXT,
        };
        let [red, green, blue, _] = GetSysColor(color).to_le_bytes();
        // Windows has no colours for a dark application: there the text has another one
        // than elsewhere, and the stars are half as far from white.
        if is_enabled && GetTextColor(context) != COLORREF(GetSysColor(COLOR_WINDOWTEXT)) {
            return [red, green, blue].map(|part| part / 2 + 128);
        }
        [red, green, blue]
    }
}
// end: colors

// snippet: drawing
fn draw(window: HWND, context: HDC, filled: f64) {
    // SAFETY: takes handles that are valid, and places that live until each call returns.
    unsafe {
        let (mut area, mut picture) = (RECT::default(), HDC::default());
        let _ = GetClientRect(window, &mut area);
        // First beside the screen, or it would flicker.
        let buffer = BeginBufferedPaint(context, &area, BPBF_COMPATIBLEBITMAP, None, &mut picture);
        // The background of the window around it, also if that is dark.
        if let Ok(host) = GetParent(window) {
            let background = send(
                host,
                WM_CTLCOLORSTATIC,
                picture.0 as usize,
                window.0 as isize,
            );
            FillRect(picture, &area, HBRUSH(background as *mut _));
        }
        draw_stars(window, picture, filled);
        // Windows hides it until the user takes the keyboard.
        let hides = send(window, WM_QUERYUISTATE, 0, 0) as u32 & UISF_HIDEFOCUS != 0;
        if GetFocus() == window && !hides {
            let _ = DrawFocusRect(picture, &area);
        }
        let _ = EndBufferedPaint(buffer, true);
    }
}

/// Draws five stars of 24 by 24, 28 from one to the next, in logical pixels, with GDI+,
/// as GDI has no smooth edges.
fn draw_stars(window: HWND, context: HDC, filled: f64) {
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
    let [red, green, blue] = color_of(window, context);
    let color = |alpha: u8| u32::from_be_bytes([alpha, red, green, blue]);
    // SAFETY: takes handles that are valid, and places that live until each call returns.
    // What GDI+ makes is deleted once. What it cannot make is null, which it refuses.
    unsafe {
        let scale = GetDpiForWindow(window) as f32 / 96.0;
        let (mut graphics, mut pen) = (std::ptr::null_mut(), std::ptr::null_mut());
        gdi::GdipCreateFromHDC(context, &mut graphics);
        gdi::GdipSetSmoothingMode(graphics, gdi::SmoothingModeAntiAlias);
        gdi::GdipCreatePen1(color(255), 1.5 * scale, gdi::UnitPixel, &mut pen);
        gdi::GdipSetPenLineJoin(pen, gdi::LineJoinRound);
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
            // One that is just being filled is seen through.
            let inside = color((255.0 * (filled - f64::from(star)).clamp(0.0, 1.0)) as u8);
            let mut brush = std::ptr::null_mut();
            gdi::GdipCreateSolidFill(inside, &mut brush);
            let winding = gdi::FillModeWinding;
            gdi::GdipFillPolygon(graphics, brush.cast(), corners.as_ptr(), 10, winding);
            gdi::GdipDrawPolygon(graphics, pen, corners.as_ptr(), 10);
            gdi::GdipDeleteBrush(brush.cast());
        }
        gdi::GdipDeletePen(pen);
        gdi::GdipDeleteGraphics(graphics);
    }
}
// end: drawing
