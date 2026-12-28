//! Keyboard and mouse input like that of a user.

use std::time::{Duration, Instant};

use nativane_core::NodeId;
use nativane_win32::windows::Win32::Foundation::{HWND, POINT};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_WHEEL, MOUSEINPUT,
    SendInput, VIRTUAL_KEY, VK_F24,
};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;

use crate::support::{Ui, desktop, outer};

fn keyboard(key: VIRTUAL_KEY, is_up: bool) -> INPUT {
    let ki = KEYBDINPUT {
        wVk: key,
        dwFlags: if is_up {
            KEYEVENTF_KEYUP
        } else {
            Default::default()
        },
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
    assert_eq!(
        sent as usize,
        inputs.len(),
        "another process holds the input"
    );
}

/// Presses and releases a key, with these held.
pub fn press(held: &[VIRTUAL_KEY], key: VIRTUAL_KEY) {
    let down = held.iter().map(|key| keyboard(*key, false));
    let up = held.iter().rev().map(|key| keyboard(*key, true));
    let own = [keyboard(key, false), keyboard(key, true)];
    inject(&down.chain(own).chain(up).collect::<Vec<_>>());
}

/// Types a text, whatever the keyboard has keys for.
pub fn type_text(text: &str) {
    let inputs = text.encode_utf16().flat_map(|unit| {
        [false, true].map(|is_up| {
            let mut input = keyboard(VIRTUAL_KEY(0), is_up);
            // SAFETY: the input is one of the keyboard.
            let key = unsafe { &mut input.Anonymous.ki };
            key.wScan = unit;
            key.dwFlags |= KEYEVENTF_UNICODE;
            input
        })
    });
    inject(&inputs.collect::<Vec<_>>());
}

/// Clicks in the middle of a control, so many times, as fast as can be.
pub fn click(control: HWND, times: usize) {
    let place = outer(control);
    let middle = POINT {
        x: (place.left + place.right) / 2,
        y: (place.top + place.bottom) / 2,
    };
    // SAFETY: takes numbers.
    unsafe { wm::SetCursorPos(middle.x, middle.y) }.unwrap();
    // SAFETY: takes a point.
    let under = unsafe { wm::WindowFromPoint(middle) };
    assert_eq!(under, control, "something covers the control");
    inject_clicks(times);
}

/// Clicks somewhere on the screen.
pub fn click_at(place: POINT) {
    // SAFETY: takes numbers.
    unsafe { wm::SetCursorPos(place.x, place.y) }.unwrap();
    inject_clicks(1);
}

fn inject_clicks(times: usize) {
    let mouse = |flags| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let one = [mouse(MOUSEEVENTF_LEFTDOWN), mouse(MOUSEEVENTF_LEFTUP)];
    let clicks: Vec<_> = std::iter::repeat_n(one, times).flatten().collect();
    // On the CI runner the window of the terminal comes to the front when it likes,
    // and a click at that moment gets lost.
    for _ in 0..5 {
        inject(&clicks);
        let since = Instant::now();
        while since.elapsed() < Duration::from_secs(1) {
            // SAFETY: takes a constant.
            let waiting = unsafe { wm::GetQueueStatus(wm::QS_MOUSEBUTTON) } >> 16;
            if waiting & wm::QS_MOUSEBUTTON.0 != 0 {
                return;
            }
            std::thread::yield_now();
        }
        println!("a click got lost, {}", desktop());
    }
    panic!("no click arrives");
}

/// Turns the wheel by one step towards the user, with the pointer in the middle of a
/// control.
pub fn turn_wheel_over(control: HWND) {
    let place = outer(control);
    let (x, y) = (
        (place.left + place.right) / 2,
        (place.top + place.bottom) / 2,
    );
    // SAFETY: takes numbers.
    unsafe { wm::SetCursorPos(x, y) }.unwrap();
    let mi = MOUSEINPUT {
        dwFlags: MOUSEEVENTF_WHEEL,
        mouseData: (-120_i32).cast_unsigned(),
        ..Default::default()
    };
    inject(&[INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi },
    }]);
}

/// Presses the mouse at the first of these places of the screen, moves it through
/// the others and lets go. `wait` is called at each place, with its number, and
/// runs the loop until what is there has happened: the loop must run while the
/// button is down, or the moves are lost.
#[track_caller]
pub fn drag(ui: &Ui, places: &[(i32, i32)], mut wait: impl FnMut(usize)) {
    let button = |flags| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    for (index, &(x, y)) in places.iter().enumerate() {
        // SAFETY: takes numbers.
        unsafe { wm::SetCursorPos(x, y) }.unwrap();
        if index == 0 {
            inject(&[button(MOUSEEVENTF_LEFTDOWN)]);
        }
        wait(index);
    }
    inject(&[button(MOUSEEVENTF_LEFTUP)]);
    // SAFETY: takes nothing.
    ui.wait_for("the button", || unsafe { GetCapture() }.is_invalid());
    ui.settle();
}

pub fn move_pointer(x: i32, y: i32) {
    // SAFETY: takes numbers.
    unsafe { wm::SetCursorPos(x, y) }.unwrap();
}

/// Presses the left button of the mouse where the pointer is, or lets it go.
pub fn press_button(is_down: bool) {
    let flags = if is_down {
        MOUSEEVENTF_LEFTDOWN
    } else {
        MOUSEEVENTF_LEFTUP
    };
    inject(&[INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: flags,
                ..Default::default()
            },
        },
    }]);
}

/// A button below the pointer looks different.
pub fn move_the_pointer_away() {
    // SAFETY: takes numbers.
    unsafe { wm::SetCursorPos(0, 0) }.unwrap();
}

/// Real input goes to the window in front. Windows lets only a process come there
/// that has had the last input, so this one makes some. The window stays above
/// those of others, as a terminal of the CI runner comes to the front when it
/// likes, and would get the clicks.
pub fn bring_to_front(ui: &Ui, window: NodeId) {
    let handle = ui.handle(window);
    move_the_pointer_away();
    press(&[], VK_F24);
    // SAFETY: takes a handle.
    let _ = unsafe { wm::SetForegroundWindow(handle) };
    let flags = wm::SWP_NOMOVE | wm::SWP_NOSIZE;
    // SAFETY: takes a handle and numbers.
    unsafe { wm::SetWindowPos(handle, Some(wm::HWND_TOPMOST), 0, 0, 0, 0, flags) }.unwrap();
    // SAFETY: takes nothing.
    ui.wait_for(
        "the window is in front",
        || unsafe { wm::GetForegroundWindow() } == handle,
    );
    // Another window that comes to the front between a press and a release of the
    // mouse would end the click. This holds until the user acts elsewhere.
    // SAFETY: takes a constant.
    let _ = unsafe { wm::LockSetForegroundWindow(wm::LSFW_LOCK) };
    ui.settle();
}
