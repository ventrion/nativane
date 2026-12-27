//! The current look of the controls, dark or light, and the scale.

use windows::Win32::Foundation::{COLORREF, HANDLE, HWND, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    COLOR_BTNFACE, COLOR_BTNTEXT, COLOR_GRAYTEXT, COLOR_WINDOW, CreateSolidBrush, DeleteObject,
    FillRect, GetSysColor, HBRUSH, HDC, SYS_COLOR_INDEX, SetBkColor, SetTextColor,
};
use windows::Win32::System::ApplicationInstallationAndServicing::{
    ACTCTXW, ActivateActCtx, CreateActCtxW, DeactivateActCtx, ReleaseActCtx,
};
use windows::Win32::System::LibraryLoader::LoadLibraryW;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::System::WindowsProgramming::{
    ACTCTX_FLAG_ASSEMBLY_DIRECTORY_VALID, ACTCTX_FLAG_RESOURCE_NAME_VALID,
};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::Controls::SetWindowTheme;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::{BOOL, Error, PCWSTR, Result, w};

use super::{Area, wide};

/// The number of the manifest in `shell32.dll` that asks for version 6 of the
/// Common Controls (ADR 0017).
const MANIFEST: usize = 124;

/// What gives new controls the current look, version 6 of the Common Controls.
/// Without it Windows gives them that of Windows 2000.
pub(crate) struct Styles(HANDLE);

impl Styles {
    /// An application that asks for this version itself, in a manifest, gets the
    /// same from this.
    pub fn new() -> Result<Styles> {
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
        // The classes of its controls are there once the library is loaded, and the
        // context says which version of it that is. It stays loaded.
        let active = styles.activate();
        // SAFETY: the name is static, and the library is one of Windows.
        let library = unsafe { LoadLibraryW(w!("comctl32.dll")) };
        drop(active);
        library.map(|_| styles)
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

impl Drop for Styles {
    fn drop(&mut self) {
        // SAFETY: made by `new`, and released once.
        unsafe { ReleaseActCtx(self.0) };
    }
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
/// have other windows.
pub(crate) fn be_aware_of_the_scale() -> Result<()> {
    // SAFETY: takes a constant.
    let before =
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    if before.is_invalid() {
        return Err(Error::from_thread());
    }
    Ok(())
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

/// The colours of a window and of the text in it.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Colors {
    text: COLORREF,
    /// That of a text that is disabled, and of a placeholder.
    disabled: COLORREF,
    background: COLORREF,
    /// Behind the text of a TextInput.
    field: COLORREF,
}

impl Colors {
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
            }
        } else {
            Colors {
                text: of(COLOR_BTNTEXT),
                disabled: of(COLOR_GRAYTEXT),
                background: of(COLOR_BTNFACE),
                field: of(COLOR_WINDOW),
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
        let colors = Colors::new(is_dark);
        // SAFETY: takes a number.
        let brush = |color| unsafe { CreateSolidBrush(color) };
        Theme {
            is_dark,
            colors,
            brush: brush(colors.background),
            field_brush: brush(colors.field),
        }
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
