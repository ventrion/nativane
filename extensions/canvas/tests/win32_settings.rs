//! The canvas while the user changes the settings of Windows: dark applications, a contrast
//! theme and no animations. A program of its own, as they hold for the whole session. Each is
//! taken back.
#![cfg(all(windows, feature = "widget"))]
#![allow(clippy::unwrap_used, unsafe_code)]

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use nativane::App;
use nativane_canvas::{Color, Rect, canvas};
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::Graphics::Gdi::{
    COLOR_BTNFACE, COLOR_BTNTEXT, COLOR_GRAYTEXT, COLOR_HIGHLIGHT, CreateCompatibleBitmap,
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetPixel, GetSysColor, ReleaseDC,
    SYS_COLOR_INDEX, SelectObject,
};
use windows::Win32::Storage::Xps::{PW_CLIENTONLY, PrintWindow};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_DWORD, RRF_RT_REG_DWORD, RegDeleteKeyValueW, RegGetValueW,
    RegSetKeyValueW,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging as wm;
use windows::core::{BOOL, PCWSTR, PWSTR, w};

/// Does this when it goes, also after a failure.
struct Later<F: FnMut()>(F);

impl<F: FnMut()> Drop for Later<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

const PLACE: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
const LIGHT: PCWSTR = w!("AppsUseLightTheme");

fn is_light() -> Option<u32> {
    let (mut value, mut size) = (0_u32, size_of::<u32>() as u32);
    let into = Some((&raw mut value).cast());
    let (key, kind) = (HKEY_CURRENT_USER, RRF_RT_REG_DWORD);
    // SAFETY: the names are constants, and the number and its size are there for the call.
    let found = unsafe { RegGetValueW(key, PLACE, LIGHT, kind, None, into, Some(&mut size)) };
    found.is_ok().then_some(value)
}

fn set_light(value: Option<u32>) {
    let size = size_of::<u32>() as u32;
    let key = HKEY_CURRENT_USER;
    // SAFETY: the names are constants, and the number lives until the call returns.
    let _ = unsafe {
        match &value {
            Some(value) => {
                let from = Some((&raw const *value).cast());
                RegSetKeyValueW(key, PLACE, LIGHT, REG_DWORD.0, from, size)
            }
            None => RegDeleteKeyValueW(key, PLACE, LIGHT),
        }
    };
}

fn contrast(action: wm::SYSTEM_PARAMETERS_INFO_ACTION, value: &mut HIGHCONTRASTW) {
    let how = match action {
        wm::SPI_SETHIGHCONTRAST => wm::SPIF_SENDCHANGE,
        _ => Default::default(),
    };
    let size = value.cbSize;
    // SAFETY: it says how large it is, and lives until the call returns.
    let done =
        unsafe { wm::SystemParametersInfoW(action, size, Some((&raw mut *value).cast()), how) };
    done.unwrap();
}

fn animate(is_on: bool) {
    let value = usize::from(is_on) as *mut std::ffi::c_void;
    let action = wm::SPI_SETCLIENTAREAANIMATION;
    // SAFETY: this setting takes the truth value in the place of the pointer.
    unsafe { wm::SystemParametersInfoW(action, 0, Some(value), Default::default()) }.unwrap();
}

fn is_animated() -> bool {
    let mut is_on = BOOL::default();
    let (action, into) = (wm::SPI_GETCLIENTAREAANIMATION, (&raw mut is_on).cast());
    // SAFETY: the setting is a `BOOL`, which lives until the call returns.
    unsafe { wm::SystemParametersInfoW(action, 0, Some(into), Default::default()) }.unwrap();
    is_on.as_bool()
}

fn turn() {
    let mut message = wm::MSG::default();
    // SAFETY: writes into `message`, and passes it on.
    unsafe {
        while wm::PeekMessageW(&mut message, None, 0, 0, wm::PM_REMOVE).as_bool() {
            wm::DispatchMessageW(&message);
        }
    }
}

#[track_caller]
fn wait_until(what: &str, mut is_so: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !is_so() {
        assert!(Instant::now() < deadline, "waited in vain for {what}");
        turn();
        std::thread::yield_now();
    }
}

/// Tells the windows of this thread that the user has changed settings.
fn announce() {
    unsafe extern "system" fn tell(window: HWND, _: LPARAM) -> BOOL {
        // SAFETY: the message has no pointers.
        unsafe { wm::SendMessageW(window, wm::WM_SETTINGCHANGE, None, None) };
        true.into()
    }
    // SAFETY: the function keeps nothing.
    let _ = unsafe { wm::EnumThreadWindows(GetCurrentThreadId(), Some(tell), LPARAM(0)) };
    turn();
}

fn system(index: SYS_COLOR_INDEX) -> u32 {
    // SAFETY: takes a constant.
    unsafe { GetSysColor(index) }
}

/// The colours of the picture of a window, at the middle of each of the first six squares.
fn colors(window: HWND) -> [u32; 6] {
    // SAFETY: the calls take handles that live until they return. What they make is deleted
    // once.
    unsafe {
        let screen = GetDC(None);
        let bitmap = CreateCompatibleBitmap(screen, 60, 10);
        let context = CreateCompatibleDC(Some(screen));
        let before = SelectObject(context, bitmap.into());
        assert!(PrintWindow(window, context, PW_CLIENTONLY).as_bool());
        let colors = [0, 1, 2, 3, 4, 5].map(|at| GetPixel(context, at * 10 + 5, 5).0);
        SelectObject(context, before);
        let _ = DeleteDC(context);
        let _ = DeleteObject(bitmap.into());
        ReleaseDC(None, screen);
        colors
    }
}

#[test]
fn it_follows_the_settings_without_another_drawing() {
    let light_before = is_light();
    let _light = Later(move || set_light(light_before));
    set_light(Some(1));
    let (drawn, last) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0.0)));
    let (count, way) = (Rc::clone(&drawn), Rc::clone(&last));
    let mut made = None;
    let running = App::new("dev.nativane.Settings")
        .on_error(|error| panic!("{error}"))
        .start(|ui| {
            let (value, is_enabled) = (ui.state(0.0), ui.state(true));
            let new = canvas(ui, value, move |pen, value| {
                count.set(count.get() + 1);
                way.set(pen.glide("way", *value, 0.2));
                let own = Color::Own(0xff_0000, 0x00_ff00);
                let roles = [Color::Accent, Color::Text, Color::Muted, Color::Background];
                let all = roles.into_iter().chain([Color::Separator, own]);
                for (at, color) in all.enumerate() {
                    let frame = Rect::new(at as f64 * 10.0, 0.0, 10.0, 10.0);
                    pen.fill(color).rect(frame);
                }
            });
            new.enabled(is_enabled);
            let main = ui.window().title("Settings").width(300).height(200);
            main.child(new);
            made = Some((value, is_enabled));
        })
        .unwrap();
    let (value, is_enabled) = made.unwrap();
    // SAFETY: the text is a constant.
    let find = || unsafe { wm::FindWindowW(None, w!("Settings")) }.ok();
    // SAFETY: takes a handle.
    let is_there = |of: HWND| unsafe { wm::IsWindowVisible(of) }.as_bool();
    wait_until("the window", || find().is_some_and(is_there));
    let window = find().unwrap();
    turn();
    drawn.set(0);

    let light = colors(window);
    let [_, text, muted, back, line, own] = light;
    let expected = [COLOR_BTNTEXT, COLOR_GRAYTEXT, COLOR_BTNFACE].map(system);
    assert_eq!(([text, muted, back], own), (expected, 0x0000_00ff));
    assert_ne!(line, back);

    set_light(Some(0));
    announce();
    let dark = colors(window);
    let expected = [
        0x00ff_ffff,
        0x00a0_a0a0,
        0x0020_2020,
        0x0050_5050,
        0x0000_ff00,
    ];
    assert_eq!(dark[1..], expected);
    assert_ne!(dark[0], light[0]);
    set_light(Some(1));
    announce();
    assert_eq!(colors(window), light);

    {
        let mut before = HIGHCONTRASTW {
            cbSize: size_of::<HIGHCONTRASTW>() as u32,
            ..Default::default()
        };
        contrast(wm::SPI_GETHIGHCONTRAST, &mut before);
        let mut on = before;
        on.dwFlags |= HCF_HIGHCONTRASTON;
        let scheme = w!("High Contrast Black");
        on.lpszDefaultScheme = PWSTR(scheme.as_ptr().cast_mut());
        let face = system(COLOR_BTNFACE);
        let _contrast = Later(move || {
            contrast(wm::SPI_SETHIGHCONTRAST, &mut before);
            let since = Instant::now();
            while system(COLOR_BTNFACE) != face && since.elapsed() < Duration::from_secs(20) {
                turn();
            }
        });
        contrast(wm::SPI_SETHIGHCONTRAST, &mut on);
        // Windows announces it late, and in parts.
        let expected = || {
            let [chosen, text, gray, back] = [
                COLOR_HIGHLIGHT,
                COLOR_BTNTEXT,
                COLOR_GRAYTEXT,
                COLOR_BTNFACE,
            ]
            .map(system);
            // It is a dark one.
            [chosen, text, gray, back, text, 0x0000_ff00]
        };
        wait_until("the theme", || {
            system(COLOR_BTNFACE) != face && colors(window) == expected()
        });
        is_enabled.set(false);
        wait_until("the disabled look", || {
            let (gray, back) = (system(COLOR_GRAYTEXT), system(COLOR_BTNFACE));
            colors(window)[..5] == [gray, gray, gray, back, gray]
        });
        is_enabled.set(true);
    }
    wait_until("the look before", || colors(window) == light);
    assert_eq!(drawn.get(), 0, "all without another drawing");

    // On its way, and at the end at once.
    let was_animated = is_animated();
    let _animations = Later(move || animate(was_animated));
    animate(true);
    value.set(1.0);
    wait_until("the end of the way", || last.get() == 1.0);
    assert!(drawn.take() > 3);
    animate(false);
    value.set(2.0);
    wait_until("the new state", || drawn.get() > 0);
    assert_eq!((last.get(), drawn.get()), (2.0, 1));
    running.quit();
    wait_until("the end", || find().is_none());
}
