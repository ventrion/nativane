//! Fonts, and how large a text is as the controls draw it.

use windows::Win32::Foundation::{HWND, LPARAM, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BACKGROUND_MODE, CreateCompatibleDC, CreateFontIndirectW, DRAW_TEXT_FORMAT, DT_CALCRECT,
    DT_END_ELLIPSIS, DT_EXPANDTABS, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, DeleteDC,
    DeleteObject, DrawTextW, FW_SEMIBOLD, GetCharWidth32W, GetDC, GetTextExtentPoint32W,
    GetTextMetricsW, HDC, HFONT, HGDIOBJ, LOGFONTW, ReleaseDC, SelectObject, SetBkMode,
    TEXTMETRICW, TRANSPARENT,
};
use windows::Win32::UI::Controls::{BCM_GETIDEALSIZE, BCM_SETTEXTMARGIN};
use windows::Win32::UI::HiDpi::{GetSystemMetricsForDpi, SystemParametersInfoForDpi};
use windows::Win32::UI::WindowsAndMessaging::{
    NONCLIENTMETRICSW, SM_CYMENU, SPI_GETNONCLIENTMETRICS, SendMessageW, WM_SETFONT,
};

use super::Area;

/// What tells one font from another.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct FontKey(LOGFONTW);

/// The font that the user has chosen for messages, at a scale.
pub(crate) fn font_key(dpi: u32) -> FontKey {
    FontKey(metrics(dpi).lfMessageFont)
}

/// The font that the user has chosen for menus, and the height of a line of a menu bar,
/// both at 96 dpi.
pub(crate) fn menu_font() -> (FontKey, i32) {
    // SAFETY: takes numbers only.
    let line = unsafe { GetSystemMetricsForDpi(SM_CYMENU, 96) };
    (FontKey(metrics(96).lfMenuFont), line)
}

fn metrics(dpi: u32) -> NONCLIENTMETRICSW {
    let mut metrics = NONCLIENTMETRICSW {
        cbSize: size_of::<NONCLIENTMETRICSW>() as u32,
        ..Default::default()
    };
    // SAFETY: `metrics` says how large it is, and is there for the call to write
    // into. If it fails, the font is one without a name, for which Windows takes
    // another.
    let _ = unsafe {
        SystemParametersInfoForDpi(
            SPI_GETNONCLIENTMETRICS.0,
            metrics.cbSize,
            Some((&raw mut metrics).cast()),
            0,
            dpi,
        )
    };
    metrics
}

impl FontKey {
    /// That of the main instruction of a task dialog, which is a third larger.
    pub fn larger(&self) -> FontKey {
        let mut font = self.0;
        font.lfHeight = font.lfHeight * 4 / 3;
        FontKey(font)
    }

    /// That of a heading.
    pub fn semibold(&self) -> FontKey {
        let mut font = self.0;
        font.lfWeight = FW_SEMIBOLD.0 as i32;
        FontKey(font)
    }
}

pub(crate) struct Font(HFONT);

impl Font {
    pub fn new(key: &FontKey) -> Font {
        // SAFETY: the description lives until the call returns.
        Font(unsafe { CreateFontIndirectW(&key.0) })
    }

    /// Has a control draw with it. It has to live as long as the control does, or
    /// until it gets another one.
    pub fn give_to(&self, control: HWND) {
        let font = Some(WPARAM(self.0.0 as usize));
        // SAFETY: the message has no pointers. A control does not free its font.
        unsafe { SendMessageW(control, WM_SETFONT, font, Some(LPARAM(1))) };
    }

    pub(super) fn object(&self) -> HGDIOBJ {
        self.0.into()
    }

    /// Does something with a context that writes with this font on the screen.
    fn with_context<T>(&self, work: impl FnOnce(HDC) -> T) -> T {
        // SAFETY: the context is given back once, with the font that it had.
        unsafe {
            let context = GetDC(None);
            let before = SelectObject(context, self.0.into());
            let result = work(context);
            SelectObject(context, before);
            ReleaseDC(None, context);
            result
        }
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        // SAFETY: made by `new`, and deleted once.
        let _ = unsafe { DeleteObject(self.0.into()) };
    }
}

/// The height of a line.
pub(crate) fn line_height(font: &Font) -> i32 {
    font.with_context(height)
}

/// The same of the font that a control has.
pub(super) fn font_height(font: HFONT) -> i32 {
    // SAFETY: the context is given back once, with the font that it had.
    unsafe {
        let context = GetDC(None);
        let before = SelectObject(context, font.into());
        let height = height(context);
        SelectObject(context, before);
        ReleaseDC(None, context);
        height
    }
}

fn height(context: HDC) -> i32 {
    let mut metrics = TEXTMETRICW::default();
    // SAFETY: `metrics` is there for the call to write into.
    let _ = unsafe { GetTextMetricsW(context, &mut metrics) };
    metrics.tmHeight
}

/// The width of the digit 0.
pub(crate) fn zero_width(font: &Font) -> i32 {
    font.with_context(|context| {
        let mut width = 0;
        // SAFETY: `width` is there for the call to write into, as there is one
        // character.
        let _ = unsafe { GetCharWidth32W(context, '0'.into(), '0'.into(), &mut width) };
        width
    })
}

/// In which way a `STATIC` draws its text.
fn format_of(wraps: bool) -> DRAW_TEXT_FORMAT {
    let format = DT_NOPREFIX | DT_EXPANDTABS;
    if wraps { format | DT_WORDBREAK } else { format }
}

/// Draws a text like a `STATIC`, in the colours that the context has.
pub(crate) fn draw_text(context: HDC, font: &Font, text: &str, wraps: bool, area: Area) {
    let mut text: Vec<u16> = text.encode_utf16().collect();
    if text.is_empty() {
        return;
    }
    let mut place = RECT {
        left: area.x,
        top: area.y,
        right: area.x + area.width,
        bottom: area.y + area.height,
    };
    // SAFETY: the text is as long as the slice says, and the format does not let
    // the call change it. The context gets back the font that it had.
    unsafe {
        let before = SelectObject(context, font.0.into());
        DrawTextW(context, &mut text, &mut place, format_of(wraps));
        SelectObject(context, before);
    }
}

/// Draws a text in one line in the middle of an area, with an ellipsis if it is too
/// long, in the colours that the context has.
pub(crate) fn draw_line(context: HDC, font: &Font, text: &str, area: Area) {
    let mut text: Vec<u16> = text.encode_utf16().collect();
    if text.is_empty() {
        return;
    }
    let mut place = RECT {
        left: area.x,
        top: area.y,
        right: area.x + area.width,
        bottom: area.y + area.height,
    };
    let format = DT_NOPREFIX | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS;
    // SAFETY: the text is as long as the slice says, and the format does not let
    // the call change it. The context gets back what it had.
    unsafe {
        let before = SelectObject(context, font.0.into());
        let mode = SetBkMode(context, TRANSPARENT);
        DrawTextW(context, &mut text, &mut place, format);
        SetBkMode(context, BACKGROUND_MODE(mode as u32));
        SelectObject(context, before);
    }
}

/// The size of a text in lines of at most this width, or that break only at a
/// line break. A word that is wider makes the text wider. It is asked for in the
/// way in which a `STATIC` draws it.
pub(crate) fn text_size(font: &Font, text: &str, width: Option<i32>) -> (i32, i32) {
    let mut text: Vec<u16> = text.encode_utf16().collect();
    if text.is_empty() {
        return (0, 0);
    }
    let format = DT_CALCRECT | format_of(width.is_some());
    let mut area = RECT {
        right: width.unwrap_or(0),
        ..Default::default()
    };
    font.with_context(|context| {
        // SAFETY: the text is as long as the slice says, and the format does not
        // let the call change it. `area` is there for the call to write into.
        unsafe { DrawTextW(context, &mut text, &mut area, format) };
        let mut height = area.bottom;
        if let Some(width) = width.filter(|width| *width < area.right) {
            // From the word on that is wider, the call has broken the lines at the
            // width of that word. Only drawing breaks all at the width given.
            let mut narrow = RECT {
                right: width,
                bottom: height,
                ..Default::default()
            };
            // SAFETY: as above. The context has no place to draw on but one pixel.
            height = unsafe {
                let nowhere = CreateCompatibleDC(Some(context));
                let before = SelectObject(nowhere, font.0.into());
                let height = DrawTextW(nowhere, &mut text, &mut narrow, format & !DT_CALCRECT);
                SelectObject(nowhere, before);
                let _ = DeleteDC(nowhere);
                height
            };
        }
        (area.right, height)
    })
}

/// The width of the widest of these texts, each in one line.
pub(crate) fn widest<'a>(font: &Font, texts: impl Iterator<Item = &'a str>) -> i32 {
    font.with_context(|context| {
        let widths = texts.map(|text| {
            let text: Vec<u16> = text.encode_utf16().collect();
            let mut size = SIZE::default();
            // SAFETY: the text is as long as the slice says, and `size` is there for
            // the call to write into.
            let _ = unsafe { GetTextExtentPoint32W(context, &text, &mut size) };
            size.cx
        });
        widths.max().unwrap_or(0)
    })
}

/// The space beside the text of a button.
pub(crate) fn set_margins(button: HWND, margin: i32) {
    let margins = RECT {
        left: margin,
        right: margin,
        ..Default::default()
    };
    let place = LPARAM(&raw const margins as isize);
    // SAFETY: `margins` is there for the button to read. Windows checks that the
    // window is one, and any other does not know this message.
    unsafe { SendMessageW(button, BCM_SETTEXTMARGIN, None, Some(place)) };
}

/// The size that a button wants to have for its text.
pub(crate) fn ideal_size(button: HWND) -> Option<(i32, i32)> {
    let mut size = SIZE::default();
    let place = LPARAM(&raw mut size as isize);
    // SAFETY: `size` is there for the button to write into. Windows checks that
    // the window is one, and any other does not know this message.
    let is_known = unsafe { SendMessageW(button, BCM_GETIDEALSIZE, None, Some(place)) };
    (is_known.0 != 0).then_some((size.cx, size.cy))
}
