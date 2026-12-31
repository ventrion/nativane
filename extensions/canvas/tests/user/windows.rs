//! A user with a mouse, a keyboard and a screen reader at a program of Windows, which knows no
//! difference to a real one.
// Each test takes what it needs.
#![allow(dead_code, unsafe_code)]

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, POINT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEINPUT, SendInput, VIRTUAL_KEY,
    VK_DOWN, VK_END, VK_F24, VK_HOME, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB,
    VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging as wm;
use windows::core::BOOL;

#[path = "windows_reader.rs"]
pub mod reader;

/// What a screen reader gets of a part.
#[derive(Clone, Debug, PartialEq)]
pub struct Heard {
    pub name: String,
    pub role: String,
    pub is_chosen: bool,
    pub is_enabled: bool,
    pub size: [i32; 2],
}

#[derive(Clone, Copy, PartialEq)]
pub enum Key {
    Left,
    Up,
    Right,
    Down,
    Home,
    End,
    Space,
    Enter,
    Tab,
    ShiftTab,
}

pub struct User(HWND);

/// The window of a process that is shown.
pub fn window_of(process: u32) -> Option<HWND> {
    unsafe extern "system" fn look(window: HWND, data: LPARAM) -> BOOL {
        // SAFETY: `data` is the pair below, which lives until the search ends.
        unsafe {
            let search = &mut *(data.0 as *mut (u32, Option<HWND>));
            let mut owner = 0;
            wm::GetWindowThreadProcessId(window, Some(&mut owner));
            if owner == search.0 && wm::IsWindowVisible(window).as_bool() {
                search.1 = Some(window);
            }
            BOOL::from(search.1.is_none())
        }
    }
    let mut search = (process, None);
    // SAFETY: as above. It is an error that the search was ended.
    let _ = unsafe { wm::EnumWindows(Some(look), LPARAM((&raw mut search) as isize)) };
    search.1
}

fn key(key: VIRTUAL_KEY, is_up: bool) -> INPUT {
    let mut flags = Default::default();
    if [VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN, VK_HOME, VK_END].contains(&key) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if is_up {
        flags |= KEYEVENTF_KEYUP;
    }
    let ki = KEYBDINPUT {
        wVk: key,
        dwFlags: flags,
        ..Default::default()
    };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki },
    }
}

fn inject(inputs: &[INPUT]) {
    // SAFETY: the slice has as many as it says, each of this size.
    let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
    assert_eq!(sent as usize, inputs.len(), "another one has the input");
}

fn button(is_down: bool) {
    let flags = match is_down {
        true => MOUSEEVENTF_LEFTDOWN,
        false => MOUSEEVENTF_LEFTUP,
    };
    let mi = MOUSEINPUT {
        dwFlags: flags,
        ..Default::default()
    };
    inject(&[INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi },
    }]);
}

impl User {
    /// At the window of this process, which gets the keys from now on.
    pub fn at(process: u32) -> User {
        // SAFETY: takes a constant.
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let window = window_of(process).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        // SAFETY: the calls take handles and numbers.
        unsafe {
            let flags = wm::SWP_NOMOVE | wm::SWP_NOSIZE;
            // Above those of others, which come to the front when they like.
            wm::SetWindowPos(window, Some(wm::HWND_TOPMOST), 0, 0, 0, 0, flags).unwrap();
            let mut asked = None;
            while wm::GetForegroundWindow() != window {
                assert!(Instant::now() < deadline, "it does not come to the front");
                if asked.is_none_or(|asked: Instant| asked.elapsed() > Duration::from_secs(1)) {
                    // Only who has had the last input may do it.
                    inject(&[key(VK_F24, false), key(VK_F24, true)]);
                    let _ = wm::SetForegroundWindow(window);
                    asked = Some(Instant::now());
                }
                std::thread::yield_now();
            }
        }
        User(window)
    }

    fn move_to(&self, at: [f64; 2]) {
        // SAFETY: the calls take a handle and numbers, and write into `place`.
        unsafe {
            let scale = f64::from(GetDpiForWindow(self.0)) / 96.0;
            let [x, y] = at.map(|length| (length * scale).round() as i32);
            let mut place = POINT { x, y };
            let _ = ClientToScreen(self.0, &mut place);
            wm::SetCursorPos(place.x, place.y).unwrap();
        }
    }

    /// Clicks at a place in the content of the window. How high that is, Windows knows.
    pub fn click(&self, at: [f64; 2], height: f64) {
        self.hold(at, height);
        self.let_go(at, height);
    }

    pub fn hold(&self, at: [f64; 2], _: f64) {
        self.move_to(at);
        button(true);
    }

    pub fn let_go(&self, at: [f64; 2], _: f64) {
        self.move_to(at);
        button(false);
    }

    pub fn press(&self, which: Key) {
        let code = match which {
            Key::Left => VK_LEFT,
            Key::Up => VK_UP,
            Key::Right => VK_RIGHT,
            Key::Down => VK_DOWN,
            Key::Home => VK_HOME,
            Key::End => VK_END,
            Key::Space => VK_SPACE,
            Key::Enter => VK_RETURN,
            Key::Tab | Key::ShiftTab => VK_TAB,
        };
        let mut all = vec![key(code, false), key(code, true)];
        if which == Key::ShiftTab {
            all.insert(0, key(VK_SHIFT, false));
            all.push(key(VK_SHIFT, true));
        }
        inject(&all);
    }
}
