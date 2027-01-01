//! A page of an application that exists already: the window, its list and its loop are those
//! of any program of Win32, and the page "Appearance" comes from Nativane.

use std::cell::Cell;

use nativane::win32::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use nativane::win32::windows::Win32::Graphics::Gdi::{COLOR_WINDOW, CreateFontIndirectW, HBRUSH};
use nativane::win32::windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
    SystemParametersInfoForDpi,
};
use nativane::win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane::win32::windows::core::{Result, w};
use nativane::win32::{EmbeddedWindow, SIZE_CHANGED, sizes};
use nativane::{App, RunError, Running};

use crate::page::appearance;

/// The pages, in the order of the list.
#[derive(Clone, Copy, Default)]
struct Parts {
    list: HWND,
    general: HWND,
    appearance: HWND,
}

thread_local! {
    static PARTS: Cell<Parts> = Cell::default();
}

pub fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    // Most programs say this in their manifest.
    // SAFETY: takes a constant.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }?;
    let window = create_window()?;
    // The page ends with the window.
    let _running = add_appearance(window)?;
    // SAFETY: the message is there for the calls, and the others take a handle.
    unsafe {
        choose(1);
        let _ = wm::ShowWindow(window, wm::SW_SHOWNORMAL);
        let mut message = wm::MSG::default();
        while wm::GetMessageW(&mut message, None, 0, 0).as_bool() {
            // Tab goes into the page and out of it, as among the controls of the window.
            if !wm::IsDialogMessageW(window, &message).as_bool() {
                let _ = wm::TranslateMessage(&message);
                wm::DispatchMessageW(&message);
            }
        }
    }
    Ok(())
}

// snippet: embedded-win32
/// Adds the page that Nativane shows.
fn add_appearance(window: HWND) -> std::result::Result<Running, RunError> {
    App::new("dev.nativane.Embedded").start(|ui| {
        let page = appearance(ui).widget();
        // SAFETY: takes handles.
        unsafe { wm::SetParent(page, Some(window)) }?;
        PARTS.set(Parts {
            appearance: page,
            ..PARTS.get()
        });
        Ok(())
    })
}

/// Gives the list its place, and the pages theirs: in `WM_SIZE`, and in a `WM_NOTIFY` with
/// `SIZE_CHANGED`, when the page needs another size than before.
fn arrange(window: HWND) {
    let Parts {
        list,
        general,
        appearance,
    } = PARTS.get();
    // SAFETY: takes handles, valid or not, and numbers. The rectangle is there for the call.
    unsafe {
        let mut area = Default::default();
        let _ = wm::GetClientRect(window, &mut area);
        let side = 160 * GetDpiForWindow(window) as i32 / 96;
        let _ = wm::MoveWindow(list, 0, 0, side, area.bottom, true);
        // What does not fit is cut off, so the page is never lower than it has to be.
        let width = area.right - side;
        let height = area.bottom.max(sizes(appearance, Some(width)).least.1);
        for page in [general, appearance] {
            let _ = wm::MoveWindow(page, side, 0, width, height, true);
        }
    }
}
// end: embedded-win32

/// Shows a page and chooses it in the list.
fn choose(page: usize) {
    let parts = PARTS.get();
    // SAFETY: takes handles, valid or not.
    unsafe {
        wm::SendMessageW(parts.list, wm::LB_SETCURSEL, Some(WPARAM(page)), None);
        for (number, window) in [parts.general, parts.appearance].into_iter().enumerate() {
            let is_shown = number == page;
            let how = if is_shown { wm::SW_SHOW } else { wm::SW_HIDE };
            let _ = wm::ShowWindow(window, how);
        }
    }
}

/// The window with its list and its own page, not shown yet.
fn create_window() -> Result<HWND> {
    // SAFETY: the names are static, the procedure is the one below, and the list takes the
    // texts before the calls return.
    unsafe {
        let class = wm::WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hCursor: wm::LoadCursorW(None, wm::IDC_ARROW)?,
            hbrBackground: HBRUSH((COLOR_WINDOW.0 + 1) as usize as *mut _),
            lpszClassName: w!("Preferences"),
            ..Default::default()
        };
        wm::RegisterClassW(&class);
        let place = wm::CW_USEDEFAULT;
        let window = wm::CreateWindowExW(
            Default::default(),
            class.lpszClassName,
            w!("Preferences"),
            wm::WS_OVERLAPPEDWINDOW | wm::WS_CLIPCHILDREN,
            place,
            place,
            560,
            320,
            None,
            None,
            None,
            None,
        )?;
        // Sizes are in pixels of the screen, whose scale the window knows once it is there.
        let scale = GetDpiForWindow(window);
        let [width, height] = [560, 320].map(|size| size * scale as i32 / 96);
        let keep = wm::SWP_NOMOVE | wm::SWP_NOZORDER | wm::SWP_NOACTIVATE;
        wm::SetWindowPos(window, None, 0, 0, width, height, keep)?;
        let mut look = wm::NONCLIENTMETRICSW {
            cbSize: size_of::<wm::NONCLIENTMETRICSW>() as u32,
            ..Default::default()
        };
        let what = wm::SPI_GETNONCLIENTMETRICS.0;
        let to = Some((&raw mut look).cast());
        SystemParametersInfoForDpi(what, look.cbSize, to, 0, scale)?;
        // The controls have it until the process ends.
        let font = CreateFontIndirectW(&look.lfMessageFont);
        let child = |class, text, style| {
            let style = wm::WS_CHILD | style;
            let window = Some(window);
            let none = Default::default();
            let made = wm::CreateWindowExW(
                none, class, text, style, 0, 0, 0, 0, window, None, None, None,
            );
            made.inspect(|made| {
                let font = Some(WPARAM(font.0 as usize));
                wm::SendMessageW(*made, wm::WM_SETFONT, font, None);
            })
        };
        let style = (wm::LBS_NOTIFY | wm::LBS_NOINTEGRALHEIGHT) as u32;
        let style = wm::WINDOW_STYLE(style) | wm::WS_VISIBLE | wm::WS_TABSTOP | wm::WS_BORDER;
        let list = child(w!("ListBox"), w!(""), style)?;
        for page in [w!("General"), w!("Appearance")] {
            let text = Some(LPARAM(page.as_ptr() as isize));
            wm::SendMessageW(list, wm::LB_ADDSTRING, None, text);
        }
        let general = child(w!("Static"), w!("A page of Win32"), Default::default())?;
        PARTS.set(Parts {
            list,
            general,
            ..Default::default()
        });
        Ok(window)
    }
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let parts = PARTS.get();
    // SAFETY: with what this function was called with, and what `WM_NOTIFY` points to is
    // there until this returns.
    unsafe {
        match message {
            wm::WM_SIZE => arrange(window),
            wm::WM_NOTIFY => {
                let header =
                    lparam.0 as *const nativane::win32::windows::Win32::UI::Controls::NMHDR;
                if (*header).code == SIZE_CHANGED {
                    arrange(window);
                }
            }
            wm::WM_COMMAND if lparam.0 == parts.list.0 as isize => {
                if (wparam.0 >> 16) as u32 == wm::LBN_SELCHANGE {
                    let chosen = wm::SendMessageW(parts.list, wm::LB_GETCURSEL, None, None);
                    choose(chosen.0 as usize);
                }
            }
            wm::WM_DESTROY => wm::PostQuitMessage(0),
            _ => return wm::DefWindowProcW(window, message, wparam, lparam),
        }
    }
    LRESULT(0)
}
