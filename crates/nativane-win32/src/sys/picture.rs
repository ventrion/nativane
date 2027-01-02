//! What a window shows, as pixels.

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, GdiFlush, HDC, SelectObject,
};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PW_CLIENTONLY, PrintWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    PRF_CHILDREN, PRF_CLIENT, PRF_ERASEBKGND, PW_RENDERFULLCONTENT, SendMessageW, WM_ERASEBKGND,
    WM_PRINT,
};

/// The pixels of a picture, line after line from the top, each blue, green, red
/// and one byte without a meaning.
pub(crate) struct Pixels {
    pub width: i32,
    pub bytes: Vec<u8>,
}

/// The content area of a window, whatever covers it: Windows has it and its controls
/// draw into the picture. What draws with the graphics card is missing in it.
pub(crate) fn print(window: HWND, size: (i32, i32)) -> Option<Pixels> {
    draw(size, |context| {
        // SAFETY: takes handles; the context is valid.
        unsafe { PrintWindow(window, context, PW_CLIENTONLY) }.as_bool()
    })
}

/// The content area of a window as Windows has composed it for the screen, whatever
/// covers it. `None` if that is black everywhere, as it is for a moment after a
/// window was opened (ADR 0017).
pub(crate) fn copy(window: HWND, size: (i32, i32)) -> Option<Pixels> {
    let flags = PRINT_WINDOW_FLAGS(PW_CLIENTONLY.0 | PW_RENDERFULLCONTENT);
    let try_once = || {
        // What was drawn last is there once this returns.
        // SAFETY: takes nothing.
        let _ = unsafe { DwmFlush() };
        let pixels = draw(size, |context| {
            // SAFETY: takes handles; the context is valid.
            unsafe { PrintWindow(window, context, flags) }.as_bool()
        });
        pixels.filter(|pixels| {
            let mut all = pixels.bytes.as_chunks::<4>().0.iter();
            all.any(|[blue, green, red, _]| [*blue, *green, *red] != [0; 3])
        })
    };
    try_once().or_else(try_once)
}

/// The same as [`print`] of a window that is minimized, and so has no content area
/// for Windows.
pub(crate) fn print_minimized(window: HWND, size: (i32, i32)) -> Option<Pixels> {
    let what = (PRF_CLIENT | PRF_CHILDREN | PRF_ERASEBKGND) as isize;
    draw(size, |context| {
        let context = Some(WPARAM(context.0 as usize));
        // SAFETY: the messages have no pointers, and the context is valid.
        unsafe {
            // The other one does not ask a minimized window for its background.
            SendMessageW(window, WM_ERASEBKGND, context, None);
            SendMessageW(window, WM_PRINT, context, Some(LPARAM(what)));
        }
        true
    })
}

/// The pixels of what `work` draws. `None` if it returns `false`, or if there is
/// no memory for a picture of this size.
fn draw((width, height): (i32, i32), work: impl FnOnce(HDC) -> bool) -> Option<Pixels> {
    let length = usize::try_from(width).ok()? * usize::try_from(height).ok()? * 4;
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            // Negative for lines from the top.
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: the bitmap has `length` bytes at `start`: four for each pixel, so
    // that lines need no filling. They are valid until it is deleted, and read
    // after GDI has written them. Each object is freed once.
    unsafe {
        let mut start = std::ptr::null_mut();
        let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut start, None, 0).ok()?;
        let context = CreateCompatibleDC(None);
        let before = SelectObject(context, bitmap.into());
        let is_drawn = work(context);
        let _ = GdiFlush();
        let bytes = (is_drawn && !start.is_null())
            .then(|| std::slice::from_raw_parts(start.cast::<u8>(), length).to_vec());
        SelectObject(context, before);
        let _ = DeleteDC(context);
        let _ = DeleteObject(bitmap.into());
        Some(Pixels {
            width,
            bytes: bytes?,
        })
    }
}
