//! What a window shows, as pixels.

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, GdiFlush, HDC, SelectObject,
};
use windows::Win32::Storage::Xps::{PW_CLIENTONLY, PrintWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    PRF_CHILDREN, PRF_CLIENT, PRF_ERASEBKGND, SendMessageW, WM_PRINT,
};

/// The pixels of a picture, line after line from the top, each blue, green, red
/// and one byte without a meaning.
pub(crate) struct Pixels {
    pub width: i32,
    pub bytes: Vec<u8>,
}

/// The content area of a window, whatever covers it: Windows has it and its controls
/// draw into the picture. With `PW_RENDERFULLCONTENT` it would copy what is on the
/// screen, which is black for a moment after a window was opened (ADR 0017).
pub(crate) fn print(window: HWND, size: (i32, i32)) -> Option<Pixels> {
    draw(size, |context| {
        // SAFETY: takes handles; the context is valid.
        unsafe { PrintWindow(window, context, PW_CLIENTONLY) }.as_bool()
    })
}

/// The same of a window that is minimized, and so has no content area for Windows.
pub(crate) fn print_minimized(window: HWND, size: (i32, i32)) -> Option<Pixels> {
    let what = (PRF_CLIENT | PRF_CHILDREN | PRF_ERASEBKGND) as isize;
    draw(size, |context| {
        let context = Some(WPARAM(context.0 as usize));
        // SAFETY: the message has no pointers, and the context is valid.
        unsafe { SendMessageW(window, WM_PRINT, context, Some(LPARAM(what))) };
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
