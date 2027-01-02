//! The current look of the controls, dark or light, and the scale.

use std::cell::Cell;
use std::mem;
use std::sync::OnceLock;

use windows::Win32::Foundation::{COLORREF, HANDLE, HWND, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    COLOR_BTNFACE, COLOR_BTNTEXT, COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT,
    COLOR_WINDOW, COLOR_WINDOWTEXT, CreateSolidBrush, DeleteObject, FillRect, GetSysColor, HBRUSH,
    HDC, SYS_COLOR_INDEX, SetBkColor, SetTextColor,
};
use windows::Win32::System::ApplicationInstallationAndServicing::{
    ACTCTXW, ActivateActCtx, CreateActCtxW, DeactivateActCtx, GetCurrentActCtx, ReleaseActCtx,
};
use windows::Win32::System::LibraryLoader::LoadLibraryW;
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD, RegGetValueW,
};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::System::WindowsProgramming::{
    ACTCTX_FLAG_ASSEMBLY_DIRECTORY_VALID, ACTCTX_FLAG_RESOURCE_NAME_VALID,
};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::Controls::SetWindowTheme;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::{BOOL, Error, PCWSTR, Result, w};

use super::{Area, CheckState, wide};

/// The number of the manifest in `shell32.dll` that asks for version 6 of the
/// Common Controls (ADR 0017).
const MANIFEST: usize = 124;

/// What gives new controls the current look, version 6 of the Common Controls.
/// Without it Windows gives them that of Windows 2000.
///
/// There is one context for the process, which is never released: a window keeps
/// the one that it was made under, and gets it with each message, also a window of
/// the program that outlives the application.
#[derive(Clone, Copy)]
pub(crate) struct Styles(HANDLE);

/// That context, as a number.
static CONTEXT: OnceLock<usize> = OnceLock::new();

impl Styles {
    /// An application that asks for this version itself, in a manifest, gets the
    /// same from this.
    pub fn new() -> Result<Styles> {
        if let Some(&made) = CONTEXT.get() {
            return Ok(Styles(HANDLE(made as *mut _)));
        }
        let mut directory = [0; 300];
        // SAFETY: the slice is there for the call to write into.
        let length = unsafe { GetSystemDirectoryW(Some(&mut directory)) } as usize;
        let directory = directory.get(..length).filter(|name| !name.is_empty());
        let directory = String::from_utf16_lossy(directory.ok_or_else(Error::from_thread)?);
        let source = wide(&format!("{directory}\\shell32.dll"));
        let directory = wide(&directory);
        let context = ACTCTXW {
            cbSize: size_of::<ACTCTXW>() as u32,
            dwFlags: ACTCTX_FLAG_RESOURCE_NAME_VALID | ACTCTX_FLAG_ASSEMBLY_DIRECTORY_VALID,
            lpSource: PCWSTR(source.as_ptr()),
            lpAssemblyDirectory: PCWSTR(directory.as_ptr()),
            // A number in place of a name, as `MAKEINTRESOURCE` makes it.
            lpResourceName: PCWSTR(std::ptr::without_provenance(MANIFEST)),
            ..Default::default()
        };
        // SAFETY: `context` says how large it is and what of it is there. Its
        // texts end with a zero and live until the call returns.
        let styles = Styles(unsafe { CreateActCtxW(&context) }?);
        // Another thread may have made one meanwhile, which is the same and stays
        // too.
        // The classes of its controls are there once the library is loaded, and the
        // context says which version of it that is. It stays loaded.
        let active = styles.activate();
        // SAFETY: the name is static, and the library is one of Windows.
        let library = unsafe { LoadLibraryW(w!("comctl32.dll")) };
        drop(active);
        library?;
        let kept = *CONTEXT.get_or_init(|| styles.0.0 as usize);
        Ok(Styles(HANDLE(kept as *mut _)))
    }

    /// Has the current look for all that this thread makes from now on, also what
    /// the library of an extension makes by itself, which is called past this one.
    /// For an application that has the thread to itself.
    ///
    /// It is not ended, as Windows wants contexts ended in the reverse order, which
    /// an application cannot know of: it may end within a window procedure. It is
    /// not begun where something else is active either, such as within one, which
    /// would then end before this.
    pub fn keep(&self) {
        thread_local! {
            static IS_KEPT: Cell<bool> = const { Cell::new(false) };
        }
        if !IS_KEPT.get() && !is_any_active() {
            mem::forget(self.activate());
            IS_KEPT.set(true);
        }
    }

    /// What this thread makes until the result is dropped has this look.
    pub fn activate(&self) -> Active {
        let mut cookie = 0;
        // SAFETY: the context lives as long as `self`, and Windows counts who
        // uses it besides.
        let is_active = unsafe { ActivateActCtx(Some(self.0), &mut cookie) }.is_ok();
        Active(is_active.then_some(cookie))
    }
}

/// Whether a context is active on this thread.
fn is_any_active() -> bool {
    let mut context = HANDLE::default();
    // SAFETY: writes a handle, which counts as one more use of the context.
    if unsafe { GetCurrentActCtx(&mut context) }.is_err() || context.0.is_null() {
        return false;
    }
    // SAFETY: gives up that use.
    unsafe { ReleaseActCtx(context) };
    true
}

/// See [`Styles::activate`]. It is dropped on the thread that made it, in the
/// reverse order.
pub(crate) struct Active(Option<usize>);

impl Drop for Active {
    fn drop(&mut self) {
        if let Some(cookie) = self.0 {
            // SAFETY: the cookie is that of the last activation on this thread.
            let _ = unsafe { DeactivateActCtx(0, cookie) };
        }
    }
}

/// Has Windows tell the scale of each monitor to the windows of this thread,
/// instead of enlarging their pictures. Only for this thread, as the process may
/// have other windows. Returns what the thread was before.
pub(crate) fn be_aware_of_the_scale() -> Result<DPI_AWARENESS_CONTEXT> {
    // SAFETY: takes a constant.
    let before =
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    if before.is_invalid() {
        return Err(Error::from_thread());
    }
    Ok(before)
}

thread_local! {
    /// How many [`Awareness`] of this thread hold, and what it was before the first.
    static HOLDING: Cell<(usize, DPI_AWARENESS_CONTEXT)> = Cell::default();
}

/// One application's claim on the awareness of its thread. As long as one of the thread
/// holds, it is aware of the scale of each monitor; the last to let go, or to be dropped,
/// gives the thread back what it had. Windows that are still there keep their own.
#[derive(Default)]
pub(crate) struct Awareness {
    is_held: Cell<bool>,
}

impl Awareness {
    pub fn hold(&self) -> Result<()> {
        let before = be_aware_of_the_scale()?;
        if !self.is_held.replace(true) {
            // Fails only while the thread ends, which needs nothing back.
            let _ = HOLDING.try_with(|holding| {
                let (count, first) = holding.get();
                holding.set((count + 1, if count == 0 { before } else { first }));
            });
        }
        Ok(())
    }

    pub fn let_go(&self) {
        if !self.is_held.replace(false) {
            return;
        }
        let _ = HOLDING.try_with(|holding| {
            let (count, first) = holding.get();
            holding.set((count - 1, first));
            if count == 1 {
                // SAFETY: takes what Windows has returned on this thread.
                unsafe { SetThreadDpiAwarenessContext(first) };
            }
        });
    }
}

impl Drop for Awareness {
    fn drop(&mut self) {
        self.let_go();
    }
}

/// Whether the user has chosen dark applications.
pub(crate) fn wants_dark() -> bool {
    let mut is_light = 1_u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: the names are static, and the number and its size are there for the
    // call to write into.
    let found = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut is_light).cast()),
            Some(&mut size),
        )
    };
    found.is_ok() && is_light == 0
}

/// Whether the user has chosen a contrast theme, whose colours all controls have.
pub(crate) fn high_contrast() -> bool {
    let mut contrast = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    // SAFETY: `contrast` says how large it is, and is there for the call to write
    // into.
    let is_known = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            contrast.cbSize,
            Some((&raw mut contrast).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    is_known.is_ok() && contrast.dwFlags.contains(HCF_HIGHCONTRASTON)
}

/// Makes the title bar of a window dark or light.
pub(crate) fn darken(window: HWND, is_dark: bool) {
    let is_dark = BOOL::from(is_dark);
    // SAFETY: the attribute is a `BOOL` that lives until the call returns. An
    // older Windows does not know it and refuses.
    let _ = unsafe {
        DwmSetWindowAttribute(
            window,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const is_dark).cast(),
            size_of::<BOOL>() as u32,
        )
    };
}

/// Gives a control the dark look, as far as this Windows has one for it, or the
/// normal one.
pub(crate) fn add_styles(control: HWND, is_input: bool, is_dark: bool) {
    let theme = match (is_dark, is_input) {
        (false, _) => PCWSTR::null(),
        (true, false) => w!("DarkMode_Explorer"),
        // That of the text fields of a file dialog. With the other one the border
        // is white.
        (true, true) => w!("DarkMode_CFD"),
    };
    // SAFETY: the name is static, or there is none.
    let _ = unsafe { SetWindowTheme(control, theme, PCWSTR::null()) };
}

/// A colour by its red, green and blue, as Windows holds it.
const fn rgb(red: u8, green: u8, blue: u8) -> COLORREF {
    COLORREF(red as u32 | (green as u32) << 8 | (blue as u32) << 16)
}

/// A colour that is this much of one, and the rest of another.
fn mix(of: COLORREF, share: f64, with: COLORREF) -> COLORREF {
    let part = |shift: u32| {
        let (of, with) = ((of.0 >> shift) & 0xff, (with.0 >> shift) & 0xff);
        let mixed = f64::from(of) * share + f64::from(with) * (1.0 - share);
        (mixed.round() as u32 & 0xff) << shift
    };
    COLORREF(part(0) | part(8) | part(16))
}

/// The shade of the user's accent colour that the switches in the settings of
/// Windows have: a dark one where the look is light, a light one where it is
/// dark. That of a new Windows if it says none.
fn accent(is_dark: bool) -> COLORREF {
    // Eight shades of four bytes each, red first, from the lightest on.
    let mut shades = [0_u8; 32];
    let mut size = shades.len() as u32;
    // SAFETY: the names are static, and the bytes and their number are there for
    // the call to write into.
    let found = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent"),
            w!("AccentPalette"),
            RRF_RT_REG_BINARY,
            None,
            Some(shades.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if found.is_err() || size < 20 {
        return if is_dark {
            rgb(0x4c, 0xc2, 0xff)
        } else {
            rgb(0x00, 0x67, 0xc0)
        };
    }
    // The second lightest, and the first that is darker than the colour itself.
    let from = if is_dark { 4 } else { 16 };
    rgb(shades[from], shades[from + 1], shades[from + 2])
}

/// The colours of the parts of a switch.
pub(super) struct SwitchColors {
    pub track: COLORREF,
    pub border: COLORREF,
    pub knob: COLORREF,
}

/// The colours of the parts of a trackbar.
pub(super) struct SliderColors {
    pub channel: COLORREF,
    /// `None` leaves the thumb to Windows.
    pub thumb: Option<COLORREF>,
}

/// The colours of a window and of the text in it.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Colors {
    text: COLORREF,
    /// That of a text that is disabled, and of a placeholder.
    disabled: COLORREF,
    background: COLORREF,
    /// Behind the text of a TextInput.
    field: COLORREF,
    /// What a switch that is on has, outside a contrast theme.
    accent: COLORREF,
    is_dark: bool,
    is_contrast: bool,
}

impl Colors {
    /// That of the border of a TextArea where it is dark: Windows has a dark border and dark
    /// scroll bars for a text field, but not both at once.
    pub fn field_border(&self) -> Option<COLORREF> {
        self.is_dark.then_some(rgb(0x9b, 0x9b, 0x9b))
    }

    /// Those of a progress bar where its look has no good ones: of what is filled
    /// and of what is not.
    pub fn progress(&self) -> Option<(COLORREF, COLORREF)> {
        self.is_dark.then_some((self.accent, self.field))
    }

    /// Those of the dialogs of Windows, or dark ones, as Windows has none to ask
    /// for.
    pub fn new(is_dark: bool) -> Colors {
        // SAFETY: takes a constant.
        let of = |index: SYS_COLOR_INDEX| COLORREF(unsafe { GetSysColor(index) });
        if is_dark {
            Colors {
                text: COLORREF(0x00ff_ffff),
                disabled: COLORREF(0x00a0_a0a0),
                background: COLORREF(0x0020_2020),
                field: COLORREF(0x0038_3838),
                accent: accent(true),
                is_dark,
                is_contrast: false,
            }
        } else {
            Colors {
                text: of(COLOR_BTNTEXT),
                disabled: of(COLOR_GRAYTEXT),
                background: of(COLOR_BTNFACE),
                field: of(COLOR_WINDOW),
                accent: accent(false),
                is_dark,
                is_contrast: high_contrast(),
            }
        }
    }
}

impl Colors {
    pub(super) fn text(&self) -> COLORREF {
        self.text
    }

    pub(super) fn background(&self) -> COLORREF {
        self.background
    }

    pub(super) fn is_contrast(&self) -> bool {
        self.is_contrast
    }

    /// What is behind the rows of a Table, and their texts.
    pub(super) fn table(&self, is_enabled: bool) -> (COLORREF, COLORREF) {
        if !is_enabled {
            return (self.background, self.disabled);
        }
        if self.is_dark {
            // That of the windows of folders.
            return (rgb(0x19, 0x19, 0x19), self.text);
        }
        // SAFETY: takes a constant.
        (
            self.field,
            COLORREF(unsafe { GetSysColor(COLOR_WINDOWTEXT) }),
        )
    }

    /// What is behind a selected row where it is dark, without the focus.
    pub(super) fn selected_row(&self) -> COLORREF {
        rgb(0x3d, 0x3d, 0x3d)
    }

    /// What is behind a heading of a Table where it is dark, and the line after it.
    pub(super) fn heading(&self, state: CheckState) -> (COLORREF, COLORREF) {
        let ground = if state.is_pressed {
            rgb(0x4a, 0x4a, 0x4a)
        } else if state.is_hot {
            rgb(0x43, 0x43, 0x43)
        } else {
            self.background
        };
        (ground, rgb(0x63, 0x63, 0x63))
    }

    /// What is behind a tab where it is dark that is not chosen.
    pub(super) fn tab(&self, state: CheckState) -> COLORREF {
        if state.is_hot || state.is_pressed {
            rgb(0x43, 0x43, 0x43)
        } else {
            rgb(0x2d, 0x2d, 0x2d)
        }
    }

    /// The edge of the tabs and of the page where it is dark.
    pub(super) fn tab_line(&self) -> COLORREF {
        rgb(0x63, 0x63, 0x63)
    }

    /// Those of a trackbar where Windows has none that fit: it draws a white
    /// channel where it is dark, and in a contrast theme one that is hardly seen.
    pub(super) fn slider(&self, state: CheckState) -> Option<SliderColors> {
        if !self.is_dark && !self.is_contrast {
            return None;
        }
        // The dim parts of a switch that is off.
        let switch = self.switch(
            false,
            CheckState {
                is_hot: false,
                is_pressed: false,
                ..state
            },
        );
        let thumb = if state.is_disabled {
            Some(switch.knob)
        } else if self.is_contrast {
            let is_touched = state.is_hot || state.is_pressed;
            // SAFETY: takes a constant.
            let mark = COLORREF(unsafe { GetSysColor(COLOR_HIGHLIGHT) });
            Some(if is_touched { self.text } else { mark })
        } else {
            None
        };
        Some(SliderColors {
            channel: switch.border,
            thumb,
        })
    }

    /// Those of a switch: of the settings of Windows, light or dark, and the
    /// system colours in a contrast theme.
    pub(super) fn switch(&self, is_on: bool, state: CheckState) -> SwitchColors {
        let colors = |track, border, knob| SwitchColors {
            track,
            border,
            knob,
        };
        let is_touched = state.is_hot || state.is_pressed;
        if self.is_contrast {
            // SAFETY: takes a constant.
            let of = |index: SYS_COLOR_INDEX| COLORREF(unsafe { GetSysColor(index) });
            let (mark, on_mark) = (of(COLOR_HIGHLIGHT), of(COLOR_HIGHLIGHTTEXT));
            return match (state.is_disabled, is_on) {
                (true, false) => colors(self.background, self.disabled, self.disabled),
                (true, true) => colors(self.disabled, self.disabled, self.background),
                (false, false) if is_touched => colors(self.background, mark, mark),
                (false, false) => colors(self.background, self.text, self.text),
                (false, true) if is_touched => colors(on_mark, mark, mark),
                (false, true) => colors(mark, mark, on_mark),
            };
        }
        let gray = |level| rgb(level, level, level);
        let pick = |light: u8, dark: u8| gray(if self.is_dark { dark } else { light });
        match (state.is_disabled, is_on) {
            (true, false) => colors(self.background, pick(0xc3, 0x45), pick(0xa0, 0x5c)),
            (true, true) => {
                let track = pick(0xc3, 0x43);
                colors(track, track, pick(0xff, 0xa7))
            }
            (false, false) => {
                let track = if state.is_pressed {
                    pick(0xdc, 0x3c)
                } else if state.is_hot {
                    pick(0xeb, 0x34)
                } else {
                    pick(0xf7, 0x27)
                };
                colors(track, pick(0x85, 0x9a), pick(0x5d, 0xcf))
            }
            (false, true) => {
                let share = if state.is_pressed {
                    0.8
                } else if state.is_hot {
                    0.9
                } else {
                    1.0
                };
                let track = mix(self.accent, share, self.background);
                colors(track, track, pick(0xff, 0x00))
            }
        }
    }
}

/// Paints with [`Colors`].
pub(crate) struct Theme {
    pub is_dark: bool,
    pub colors: Colors,
    brush: HBRUSH,
    field_brush: HBRUSH,
}

impl Theme {
    pub fn new(is_dark: bool) -> Theme {
        Theme::with(Colors::new(is_dark))
    }

    /// The same on a page of Tabs, which Windows gives another colour. `window` is any.
    pub fn of_page(is_dark: bool, window: HWND) -> Theme {
        let mut colors = Colors::new(is_dark);
        if !is_dark && !colors.is_contrast {
            colors.background = super::page_color(window).unwrap_or(colors.background);
        }
        Theme::with(colors)
    }

    /// The same with the background of the window around an embedded Window.
    pub fn on(is_dark: bool, background: COLORREF) -> Theme {
        let mut colors = Colors::new(is_dark);
        colors.background = background;
        Theme::with(colors)
    }

    fn with(colors: Colors) -> Theme {
        // SAFETY: takes a number.
        let brush = |color| unsafe { CreateSolidBrush(color) };
        Theme {
            is_dark: colors.is_dark,
            colors,
            brush: brush(colors.background),
            field_brush: brush(colors.field),
        }
    }

    /// That of the background, which lives as long as the theme.
    pub(super) fn brush(&self) -> HBRUSH {
        self.brush
    }

    /// Fills an area with the background, and has a text on it look disabled.
    pub fn prepare_disabled(&self, context: HDC, area: Area) {
        self.erase(context, area);
        self.color(context);
        self.color_disabled(context);
    }

    /// Has a text look disabled, or like a hint.
    pub fn color_disabled(&self, context: HDC) {
        // SAFETY: Windows refuses a context that is none.
        unsafe { SetTextColor(context, self.colors.disabled) };
    }

    /// Fills a thin area as a dim line.
    pub(super) fn fill_line(&self, context: HDC, area: RECT) {
        self.fill(context, area, rgb(0x50, 0x50, 0x50));
    }

    /// What is behind the text of a text field where it is dark.
    pub(super) fn field(&self, is_enabled: bool) -> COLORREF {
        if is_enabled {
            self.colors.field
        } else {
            self.colors.background
        }
    }

    /// Fills an area with a colour.
    pub(super) fn fill(&self, context: HDC, area: RECT, color: COLORREF) {
        // SAFETY: the brush is deleted once, and Windows refuses a context that
        // is none.
        unsafe {
            let brush = CreateSolidBrush(color);
            FillRect(context, &area, brush);
            let _ = DeleteObject(brush.into());
        }
    }

    /// Fills an area with the background.
    pub fn erase(&self, context: HDC, area: Area) {
        let area = RECT {
            left: area.x,
            top: area.y,
            right: area.x + area.width,
            bottom: area.y + area.height,
        };
        // SAFETY: the brush lives as long as `self`. Windows refuses a context
        // that is none.
        unsafe { FillRect(context, &area, self.brush) };
    }

    /// The answer to a control that asks for its colours: sets that of the text,
    /// and returns the brush for the rest.
    pub fn color(&self, context: HDC) -> isize {
        // SAFETY: Windows refuses a context that is none.
        unsafe {
            SetTextColor(context, self.colors.text);
            SetBkColor(context, self.colors.background);
        }
        self.brush.0 as isize
    }

    /// The same for a text in a Message, which is on the colour of a text field: that
    /// of its question, or that of the text below.
    pub fn color_message(&self, context: HDC, is_title: bool) -> isize {
        let is_plain = self.is_dark || self.colors.is_contrast;
        let color = match (is_title, self.is_dark) {
            // That of a main instruction in the guidelines of Windows.
            (true, _) if !is_plain => rgb(0x00, 0x33, 0x99),
            (_, true) => self.colors.text,
            // SAFETY: takes a constant.
            (_, false) => COLORREF(unsafe { GetSysColor(COLOR_WINDOWTEXT) }),
        };
        // SAFETY: Windows refuses a context that is none.
        unsafe {
            SetTextColor(context, color);
            SetBkColor(context, self.colors.field);
        }
        self.field_brush.0 as isize
    }

    /// Fills the background of a Message: that of its texts, a line, and below that
    /// the strip with the buttons.
    pub fn erase_message(&self, context: HDC, (width, height): (i32, i32), strip: i32) {
        let part = |top, bottom| RECT {
            left: 0,
            top,
            right: width,
            bottom,
        };
        self.fill(context, part(0, strip), self.colors.field);
        self.fill(context, part(strip, height), self.colors.background);
        let line = match (self.is_dark, self.colors.is_contrast) {
            (true, _) => rgb(0x50, 0x50, 0x50),
            (_, true) => self.colors.text,
            _ => rgb(0xdf, 0xdf, 0xdf),
        };
        self.fill(context, part(strip, strip + 1), line);
    }

    /// The same for a TextInput. Windows has the right ones itself where it is
    /// light, also for one that is disabled.
    pub fn color_input(&self, context: HDC, is_enabled: bool) -> Option<isize> {
        if !self.is_dark {
            return None;
        }
        if !is_enabled {
            return Some(self.color(context));
        }
        // SAFETY: Windows refuses a context that is none.
        unsafe {
            SetTextColor(context, self.colors.text);
            SetBkColor(context, self.colors.field);
        }
        Some(self.field_brush.0 as isize)
    }
}

impl Drop for Theme {
    fn drop(&mut self) {
        // SAFETY: made by `new`, and deleted once. No control keeps it: each asks
        // whenever it draws.
        unsafe {
            let _ = DeleteObject(self.brush.into());
            let _ = DeleteObject(self.field_brush.into());
        }
    }
}
