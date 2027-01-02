//! The control of a Select: a combo box whose text cannot be edited
//! (`CBS_DROPDOWNLIST`). Its list is a window of its own, above all others.

use std::cell::Cell;
use std::thread::LocalKey;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CLR_INVALID, CreateSolidBrush, DeleteObject, FillRect, GetDC, GetPixel, HDC, ReleaseDC,
    SetBkMode, TRANSPARENT,
};
use windows::Win32::UI::Controls::{
    CB_SETMINVISIBLE, COMBOBOXINFO, GetComboBoxInfo, SetWindowTheme,
};
use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging as wm;
use windows::core::{PCWSTR, w};

use super::class::tell;
use super::{Area, Font, Message, wide, work_area};

/// What a combo box has around its text, above and below in all, in physical
/// pixels at every scale: its own border and that of the text.
const AROUND: i32 = 6;

/// The highest field that Windows knows for the text of a combo box.
const HIGHEST: i32 = 255;

/// The most options that an open list shows at once, as Windows has it.
const MOST_SHOWN: i32 = 30;

fn send(combo: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: none of the callers sends a pointer that is not valid until the
    // call returns. Windows refuses a handle that is none.
    unsafe { wm::SendMessageW(combo, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))) }.0
}

/// Gives the control its options, none of which is chosen then. The control tells
/// nobody.
pub(crate) fn fill<'a>(combo: HWND, options: impl Iterator<Item = &'a str>) {
    send(combo, wm::CB_RESETCONTENT, 0, 0);
    for option in options {
        let option = wide(option);
        // The control copies the text.
        send(combo, wm::CB_ADDSTRING, 0, option.as_ptr() as isize);
    }
}

/// The place of the option that the control shows, if it shows one.
pub(crate) fn chosen(combo: HWND) -> Option<usize> {
    usize::try_from(send(combo, wm::CB_GETCURSEL, 0, 0)).ok()
}

/// Has the control show an option, or nothing. The control tells nobody.
pub(crate) fn choose(combo: HWND, option: Option<usize>) {
    if chosen(combo) != option {
        send(combo, wm::CB_SETCURSEL, option.unwrap_or(usize::MAX), 0);
    }
}

pub(crate) fn is_open(combo: HWND) -> bool {
    send(combo, wm::CB_GETDROPPEDSTATE, 0, 0) != 0
}

/// Closes the list as if the user had left it.
pub(crate) fn close_list(combo: HWND) {
    if is_open(combo) {
        send(combo, wm::CB_SHOWDROPDOWN, 0, 0);
    }
}

fn info(combo: HWND) -> Option<COMBOBOXINFO> {
    let mut info = COMBOBOXINFO {
        cbSize: size_of::<COMBOBOXINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` says how large it is, and is there for the call to write into.
    unsafe { GetComboBoxInfo(combo, &mut info) }.ok()?;
    Some(info)
}

/// Makes the list that is about to open wide enough for its options, and so long
/// that it has room above or below the control: Windows does not make it shorter.
pub(crate) fn fit_list(combo: HWND, width: i32) {
    let border = 2 * metric(combo, wm::SM_CXEDGE);
    let bar = metric(combo, wm::SM_CXVSCROLL);
    let height = send(combo, wm::CB_GETITEMHEIGHT, 0, 0) as i32;
    let mut shown = MOST_SHOWN;
    let mut width = width + 2 * border + bar;
    if let Some(screen) = work_area(combo) {
        let control = super::place_on_screen(combo);
        let above = control.y - screen.y;
        let below = screen.y + screen.height - control.y - control.height;
        shown = shown
            .min((above.max(below) - border) / height.max(1))
            .max(1);
        width = width.min(screen.width);
    }
    send(combo, wm::CB_SETDROPPEDWIDTH, width as usize, 0);
    send(combo, CB_SETMINVISIBLE, shown as usize, 0);
}

fn metric(combo: HWND, index: wm::SYSTEM_METRICS_INDEX) -> i32 {
    // SAFETY: takes numbers only.
    unsafe { GetSystemMetricsForDpi(index, super::dpi(combo)) }
}

/// Moves the list, if it is open, as far as the control was moved. Windows leaves
/// it where it is.
pub(crate) fn move_list(combo: HWND, (x, y): (i32, i32)) {
    if !is_open(combo) {
        return;
    }
    if let Some(list) = info(combo).map(|info| info.hwndList) {
        let place = super::place_on_screen(list);
        let flags = wm::SWP_NOSIZE | wm::SWP_NOZORDER | wm::SWP_NOACTIVATE;
        // SAFETY: takes a handle, valid or not, and numbers.
        let _ = unsafe { wm::SetWindowPos(list, None, place.x + x, place.y + y, 0, 0, flags) };
    }
}

/// What a combo box has beside its text at a scale, with its arrow.
pub(crate) fn select_width_around(dpi: u32) -> i32 {
    // SAFETY: takes a number.
    let arrow = unsafe { GetSystemMetricsForDpi(wm::SM_CXVSCROLL, dpi) };
    arrow + AROUND + 4 * dpi.div_ceil(96) as i32
}

/// Gives the control a height, which it does not take from its window: that is as
/// high as its text wants to be. The text is at the top of a higher one.
pub(crate) fn set_select_height(combo: HWND, height: i32) {
    let height = height.max(0);
    // SAFETY: the procedure is a function of this module. It takes itself out when
    // the control goes. To put it there again only changes the height.
    unsafe {
        let _ = SetWindowSubclass(combo, Some(select_procedure), 1, height as usize);
        if let Some(info) = info(combo) {
            let combo = combo.0 as usize;
            let _ = SetWindowSubclass(info.hwndList, Some(list_procedure), 1, combo);
        }
    }
    keep_height(combo, height);
}

fn keep_height(combo: HWND, height: i32) {
    let text = (height - AROUND).clamp(1, HIGHEST);
    // The field itself, and not an option in the list.
    send(combo, wm::CB_SETITEMHEIGHT, usize::MAX, text as isize);
}

/// Gives the list the dark look or the normal one, which is that of its scroll bar.
pub(crate) fn style_list(combo: HWND, is_dark: bool) {
    let theme = match is_dark {
        true => w!("DarkMode_Explorer"),
        false => PCWSTR::null(),
    };
    if let Some(info) = info(combo) {
        // SAFETY: the name is static, or there is none.
        let _ = unsafe { SetWindowTheme(info.hwndList, theme, PCWSTR::null()) };
    }
}

/// Writes over the option that a closed Select has drawn, in the colour that the
/// context has.
pub(crate) fn draw_option(combo: HWND, context: HDC, text: &str, font: &Font) {
    let Some(area) = info(combo).map(|info| info.rcItem) else {
        return;
    };
    // SAFETY: the brush is deleted once, and lives until the area is filled. The
    // context is that of the control.
    unsafe {
        let ground = GetPixel(context, area.right - 1, area.top + 1);
        // Where that pixel is not to be drawn on, as off the screen, it has no
        // colour, and the text stays as Windows has it.
        if ground.0 == CLR_INVALID {
            return;
        }
        let brush = CreateSolidBrush(ground);
        FillRect(context, &area, brush);
        let _ = DeleteObject(brush.into());
        SetBkMode(context, TRANSPARENT);
    }
    // Where Windows has it, at every scale and however high the field is.
    let place = Area {
        x: area.left + 1,
        y: area.top + 1,
        width: area.right - area.left - 1,
        height: area.bottom - area.top - 1,
    };
    super::draw_text(context, font, text, false, place);
}

thread_local! {
    static IS_INTERRUPTED: Cell<bool> = const { Cell::new(false) };
    static IS_IN_COMBO: Cell<bool> = const { Cell::new(false) };
}

/// Whether Windows takes the mouse from a list, as when its window is minimized. It
/// tells then that the user has taken the option that the arrow keys have reached.
pub(crate) fn is_interrupted() -> bool {
    IS_INTERRUPTED.get()
}

/// Sets a flag of this thread, while it lives.
struct Raised {
    flag: &'static LocalKey<Cell<bool>>,
    before: bool,
}

impl Raised {
    fn new(flag: &'static LocalKey<Cell<bool>>) -> Raised {
        Raised {
            flag,
            before: flag.replace(true),
        }
    }
}

impl Drop for Raised {
    fn drop(&mut self) {
        self.flag.set(self.before);
    }
}

/// Notes in the list of a Select when that is [interrupted](is_interrupted), and
/// when a tool selects an option of it. Its combo box is `combo`.
unsafe extern "system" fn list_procedure(
    list: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    combo: usize,
) -> LRESULT {
    let interrupts = matches!(message, wm::WM_CANCELMODE | wm::WM_CAPTURECHANGED);
    let _interruption = interrupts.then(|| Raised::new(&IS_INTERRUPTED));
    // SAFETY: the calls get what this function was called with.
    unsafe {
        // From another thread and not by way of the combo box, only a tool sends
        // this, as a screen reader does to select an item. Windows tells nobody of it,
        // so the control would show what the application does not know.
        if message == wm::LB_SETCURSEL && wm::InSendMessage().as_bool() && !IS_IN_COMBO.get() {
            let answer = DefSubclassProc(list, message, wparam, lparam);
            tell(HWND(combo as *mut _), Message::Selected);
            return answer;
        }
        if message == wm::WM_NCDESTROY {
            let _ = RemoveWindowSubclass(list, Some(list_procedure), id);
        }
        DefSubclassProc(list, message, wparam, lparam)
    }
}

/// What a combo box does differently than Windows has it: the wheel changes nothing
/// while its list is closed, and it is as high as the frame of its node, which is
/// `height`.
pub(super) unsafe extern "system" fn select_procedure(
    combo: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    height: usize,
) -> LRESULT {
    super::class::note_look(combo, message);
    let _within = Raised::new(&IS_IN_COMBO);
    // SAFETY: the calls get what this function was called with, and what a message
    // points to is there until this returns.
    unsafe {
        match message {
            // On to what is around it, as every window does with it that has no use
            // for it.
            wm::WM_MOUSEWHEEL | wm::WM_MOUSEHWHEEL if !is_open(combo) => {
                return wm::DefWindowProcW(combo, message, wparam, lparam);
            }
            wm::WM_WINDOWPOSCHANGING => {
                if let Some(place) = (lparam.0 as *mut wm::WINDOWPOS).as_mut()
                    && !place.flags.contains(wm::SWP_NOSIZE)
                {
                    place.cy = height as i32;
                }
            }
            // The control computes its height anew. An open list would keep the look or
            // the font that it had.
            wm::WM_SIZE | wm::WM_SETFONT | wm::WM_THEMECHANGED => {
                if message != wm::WM_SIZE {
                    close_list(combo);
                }
                let answer = DefSubclassProc(combo, message, wparam, lparam);
                keep_height(combo, height as i32);
                return answer;
            }
            // The control does not fill a frame that is higher than it can be.
            wm::WM_ERASEBKGND if height as i32 > AROUND + HIGHEST => {
                tell(combo, Message::Erase(HDC(wparam.0 as *mut _)));
                return LRESULT(1);
            }
            wm::WM_CANCELMODE | wm::WM_CAPTURECHANGED => {
                let _interruption = Raised::new(&IS_INTERRUPTED);
                return DefSubclassProc(combo, message, wparam, lparam);
            }
            // The text of one that is disabled may need another colour.
            wm::WM_PAINT | wm::WM_PRINTCLIENT if !super::is_enabled(combo) => {
                let answer = DefSubclassProc(combo, message, wparam, lparam);
                if message == wm::WM_PRINTCLIENT {
                    tell(combo, Message::DrawnInput(HDC(wparam.0 as *mut _)));
                } else {
                    let context = GetDC(Some(combo));
                    tell(combo, Message::DrawnInput(context));
                    ReleaseDC(Some(combo), context);
                }
                return answer;
            }
            wm::WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(combo, Some(select_procedure), id);
            }
            _ => {}
        }
        DefSubclassProc(combo, message, wparam, lparam)
    }
}
