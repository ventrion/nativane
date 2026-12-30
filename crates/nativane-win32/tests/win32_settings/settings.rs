//! The settings of the session that a test chooses, each taken back.

use std::cell::Cell;
use std::time::Instant;

use nativane_win32::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use nativane_win32::windows::Win32::Graphics::Gdi::{COLOR_BTNFACE, GetSysColor};
use nativane_win32::windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_DWORD, RRF_RT_REG_DWORD, RegDeleteKeyValueW, RegGetValueW,
    RegSetKeyValueW,
};
use nativane_win32::windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use nativane_win32::windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging::{self as wm, NONCLIENTMETRICSW};
use nativane_win32::windows::core::{BOOL, PCWSTR, PWSTR, w};

use crate::support::{PATIENCE, Ui, alone, send, thread};

/// Has the user choose dark applications, while it lives.
struct Dark {
    before: Option<u32>,
}

const PERSONALIZE: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
const LIGHT: PCWSTR = w!("AppsUseLightTheme");

impl Dark {
    fn new() -> Dark {
        let (mut value, mut size) = (0_u32, size_of::<u32>() as u32);
        // SAFETY: the names are static, and the number and its size are there for
        // the call to write into.
        let found = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                PERSONALIZE,
                LIGHT,
                RRF_RT_REG_DWORD,
                None,
                Some((&raw mut value).cast()),
                Some(&mut size),
            )
        };
        write_light(0);
        Dark {
            before: found.is_ok().then_some(value),
        }
    }
}

impl Drop for Dark {
    fn drop(&mut self) {
        match self.before {
            Some(value) => write_light(value),
            // SAFETY: the names are static.
            None => {
                let _ = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, PERSONALIZE, LIGHT) };
            }
        }
    }
}

fn write_light(value: u32) {
    let size = size_of::<u32>() as u32;
    let data = Some((&raw const value).cast());
    // SAFETY: the names are static, and the number lives until the call returns.
    let written = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            PERSONALIZE,
            LIGHT,
            REG_DWORD.0,
            data,
            size,
        )
    };
    written.ok().unwrap();
}

/// Other sizes and fonts of what Windows draws while this lives, as a user may choose
/// them. Nothing is written into the profile, so Windows announces nothing.
pub struct Metrics(NONCLIENTMETRICSW);

impl Metrics {
    pub fn choose(how: impl FnOnce(&mut NONCLIENTMETRICSW)) -> Metrics {
        let mut before = NONCLIENTMETRICSW {
            cbSize: size_of::<NONCLIENTMETRICSW>() as u32,
            ..Default::default()
        };
        // SAFETY: it says how large it is, and is there for the call to write into.
        let read = unsafe {
            wm::SystemParametersInfoW(
                wm::SPI_GETNONCLIENTMETRICS,
                before.cbSize,
                Some((&raw mut before).cast()),
                wm::SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        };
        read.unwrap();
        let mut other = before;
        how(&mut other);
        // Made before the choice, so that it is taken back whatever follows.
        let chosen = Metrics(before);
        choose_metrics(&other);
        chosen
    }
}

impl Drop for Metrics {
    fn drop(&mut self) {
        choose_metrics(&self.0);
    }
}

fn choose_metrics(metrics: &NONCLIENTMETRICSW) {
    // SAFETY: it says how large it is, and is there until the call returns.
    let written = unsafe {
        wm::SystemParametersInfoW(
            wm::SPI_SETNONCLIENTMETRICS,
            metrics.cbSize,
            Some((&raw const *metrics).cast_mut().cast()),
            wm::SPIF_SENDCHANGE,
        )
    };
    written.unwrap();
}

/// Has the user choose a contrast theme, while it lives.
struct Contrast {
    before: HIGHCONTRASTW,
    /// The colour of a button before.
    face: u32,
    _listener: Listener,
}

/// A window that nobody sees, which is told when Windows has done with a contrast
/// theme. It changes the look of the controls a moment after the colours, draws
/// nothing right in between, and writes the choice of dark applications that
/// belongs to the theme. The last it announces, after `WM_THEMECHANGED`, is a new
/// setting of the name `WindowsThemeElement`. A test that goes on before that has
/// the rest come in the middle of it.
struct Listener(HWND);

thread_local! {
    static ANNOUNCED: Cell<u32> = const { Cell::new(0) };
}

unsafe extern "system" fn count_announced(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if message == wm::WM_SETTINGCHANGE && lparam.0 != 0 {
        // SAFETY: what is not zero is the name of the setting, which is there
        // while the message is.
        let name = unsafe { PCWSTR(lparam.0 as *const u16).to_string() };
        if name.is_ok_and(|name| name == "WindowsThemeElement") {
            ANNOUNCED.set(ANNOUNCED.get() + 1);
        }
    }
    // SAFETY: with what this function was called with.
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}

impl Listener {
    fn new() -> Listener {
        let (style, class) = (wm::WS_POPUP, w!("Static"));
        let extended = wm::WINDOW_EX_STYLE(0);
        // SAFETY: the class is one of Windows, the names are static, and the
        // procedure is a function that keeps nothing.
        unsafe {
            let window = wm::CreateWindowExW(
                extended, class, None, style, 0, 0, 0, 0, None, None, None, None,
            )
            .unwrap();
            assert!(SetWindowSubclass(window, Some(count_announced), 1, 0).as_bool());
            Listener(window)
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        // SAFETY: made by `new`, on this thread.
        let _ = unsafe { wm::DestroyWindow(self.0) };
    }
}

impl Contrast {
    fn new() -> Contrast {
        let mut before = HIGHCONTRASTW {
            cbSize: size_of::<HIGHCONTRASTW>() as u32,
            ..Default::default()
        };
        // SAFETY: `before` says how large it is, and is there for the call to
        // write into.
        let read = unsafe {
            wm::SystemParametersInfoW(
                wm::SPI_GETHIGHCONTRAST,
                before.cbSize,
                Some((&raw mut before).cast()),
                wm::SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        };
        read.unwrap();
        let face = button_face();
        let mut on = before;
        on.dwFlags |= HCF_HIGHCONTRASTON;
        let scheme = w!("High Contrast Black");
        on.lpszDefaultScheme = PWSTR(scheme.as_ptr().cast_mut());
        // Made before the choice, so that it is taken back whatever follows.
        let contrast = Contrast {
            before,
            face,
            _listener: Listener::new(),
        };
        let announced = ANNOUNCED.get();
        choose(&on);
        wait_for_look("that of the theme", |now| {
            now != face && ANNOUNCED.get() != announced
        });
        contrast
    }
}

impl Drop for Contrast {
    fn drop(&mut self) {
        let announced = ANNOUNCED.get();
        choose(&self.before);
        let face = self.face;
        wait_for_look("as before", |now| {
            now == face && ANNOUNCED.get() != announced
        });
    }
}

/// Answers what Windows has sent to this thread.
fn answer() {
    let mut message = wm::MSG::default();
    // SAFETY: the message is there for the calls.
    unsafe {
        while wm::PeekMessageW(&mut message, None, 0, 0, wm::PM_REMOVE).as_bool() {
            wm::DispatchMessageW(&message);
        }
    }
    std::thread::yield_now();
}

fn choose(contrast: &HIGHCONTRASTW) {
    // SAFETY: it says how large it is, and its name lives until the call returns.
    let written = unsafe {
        wm::SystemParametersInfoW(
            wm::SPI_SETHIGHCONTRAST,
            contrast.cbSize,
            Some((&raw const *contrast).cast_mut().cast()),
            wm::SPIF_SENDCHANGE,
        )
    };
    written.unwrap();
}

fn button_face() -> u32 {
    // SAFETY: takes a constant.
    unsafe { GetSysColor(COLOR_BTNFACE) }
}

/// Answers what Windows sends, until this is so for the colour of a button.
fn wait_for_look(what: &str, is_so: impl Fn(u32) -> bool) {
    let deadline = Instant::now() + PATIENCE;
    while !is_so(button_face()) {
        let now = button_face();
        if Instant::now() > deadline {
            // No panic while a test fails, which would end the process.
            if std::thread::panicking() {
                eprintln!("gave up waiting for the look {what}: {now:06x}");
                return;
            }
            panic!("never {what}: {now:06x}");
        }
        answer();
    }
}

/// The procedure with which the windows of this thread are told of new settings.
unsafe extern "system" fn tell_settings(window: HWND, _: LPARAM) -> BOOL {
    send(window, wm::WM_SETTINGCHANGE, 0, 0);
    true.into()
}

impl Ui {
    /// Has the user choose dark or light applications while this one runs, which
    /// was started as [`dark`](Self::dark).
    pub fn choose_dark(&self, is_dark: bool) {
        assert!(self.dark.is_some(), "nobody would take the choice back");
        write_light(u32::from(!is_dark));
        self.announce_settings();
    }

    /// Tells the windows of this thread that the user has changed settings, as Windows
    /// does for what it writes into the profile of the user.
    pub fn announce_settings(&self) {
        // SAFETY: the procedure is a function that keeps nothing.
        let _ = unsafe { wm::EnumThreadWindows(thread(), Some(tell_settings), LPARAM(0)) };
        self.settle();
    }

    /// Has the user choose a contrast theme while this one runs, or the look before
    /// again.
    pub fn choose_contrast(&self, is_on: bool) {
        // The one before goes first, as each takes its choice back.
        drop(self.contrast.take());
        if is_on {
            self.contrast.replace(Some(Box::new(Contrast::new())));
        }
        self.settle();
    }

    /// One in a contrast theme.
    pub fn high_contrast() -> Ui {
        let serial = alone();
        let contrast = Box::new(Contrast::new());
        Ui::start(serial, None, Some(contrast))
    }

    /// One whose windows are dark.
    pub fn dark() -> Ui {
        let serial = alone();
        let dark = Box::new(Dark::new());
        Ui::start(serial, Some(dark), None)
    }
}
