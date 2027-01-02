//! Keyboard and mouse input like that of a user.
//!
//! Windows of other programs come and go on the CI runner, and an input that was
//! sent once is now and then lost. So each waits until it can reach the test, and
//! one whose effect a test waits for is sent again until it has arrived, but not
//! where a second one would be counted.

use std::time::{Duration, Instant};

use nativane_core::NodeId;
use nativane_win32::windows::Win32::Foundation::{HWND, POINT};
use nativane_win32::windows::Win32::System::Threading::GetCurrentProcessId;
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetCapture, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC, MOUSE_EVENT_FLAGS,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
    MOUSEEVENTF_WHEEL, MOUSEINPUT, MapVirtualKeyW, SendInput, VIRTUAL_KEY, VK_DELETE, VK_F24,
    VK_LBUTTON, VK_PRIOR, VK_RMENU,
};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;

use crate::support::{PATIENCE, Ui, desktop, outer};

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

/// Waits, on any thread, until this is so. No messages are answered.
#[track_caller]
pub fn wait_until(what: &str, mut is_so: impl FnMut() -> bool) {
    let since = Instant::now();
    while !is_so() {
        assert!(since.elapsed() < PATIENCE, "never: {what}, {}", desktop());
        std::thread::yield_now();
    }
}

/// Sends an input, and again each second until it has had its effect. `send` is
/// told whether it was sent before.
#[track_caller]
pub fn send_until(what: &str, mut send: impl FnMut(bool), mut is_done: impl FnMut() -> bool) {
    send(false);
    let mut sent = Instant::now();
    wait_until(what, || {
        if is_done() {
            return true;
        }
        if sent.elapsed() > Duration::from_secs(1) {
            println!("sent again for {what}, {}", desktop());
            send(true);
            sent = Instant::now();
        }
        false
    });
}

fn is_ours(window: HWND) -> bool {
    let mut process = 0;
    // SAFETY: takes a handle, and a place for the answer. The other takes nothing.
    unsafe {
        wm::GetWindowThreadProcessId(window, Some(&mut process));
        process == GetCurrentProcessId()
    }
}

/// Moves the pointer there, and waits until it is there and over a window that
/// `is_wanted`: what the mouse does next goes to that window.
#[track_caller]
fn point_at(what: &str, place: POINT, is_wanted: impl Fn(HWND) -> bool) {
    wait_until(what, || {
        // SAFETY: takes numbers.
        let _ = unsafe { wm::SetCursorPos(place.x, place.y) };
        let mut now = POINT::default();
        // SAFETY: takes a place for the answer, and then a point.
        let (read, under) = unsafe { (wm::GetCursorPos(&mut now), wm::WindowFromPoint(place)) };
        read.is_ok() && now == place && is_wanted(under)
    });
}

/// Waits until a window of the test is in front, which gets what is typed.
#[track_caller]
fn wait_for_the_front() {
    // SAFETY: takes nothing.
    wait_until("a window of the test is in front", || {
        is_ours(unsafe { wm::GetForegroundWindow() })
    });
}

/// Presses and releases a key, with these held.
#[track_caller]
pub fn press(held: &[VIRTUAL_KEY], key: VIRTUAL_KEY) {
    wait_for_the_front();
    stroke(held, key);
}

fn stroke(held: &[VIRTUAL_KEY], key: VIRTUAL_KEY) {
    let down = held.iter().map(|key| keyboard(*key, false));
    let up = held.iter().rev().map(|key| keyboard(*key, true));
    let own = [keyboard(key, false), keyboard(key, true)];
    inject(&down.chain(own).chain(up).collect::<Vec<_>>());
}

/// Presses a key that stays down, so many times, as the keyboard repeats it. Not sent
/// again if it gets lost, as a second one would be one of those.
#[track_caller]
pub fn hold(key: VIRTUAL_KEY, times: usize) {
    wait_for_the_front();
    inject(&vec![keyboard(key, false); times]);
}

/// Holds a key until this is dropped.
pub struct HeldKey(VIRTUAL_KEY);

impl HeldKey {
    #[track_caller]
    pub fn new(key: VIRTUAL_KEY) -> HeldKey {
        hold(key, 1);
        HeldKey(key)
    }
}

impl Drop for HeldKey {
    fn drop(&mut self) {
        release(self.0);
    }
}

/// Holds the left button of the mouse until this is dropped, as above.
pub struct HeldButton;

impl HeldButton {
    #[track_caller]
    pub fn new() -> HeldButton {
        press_button(true);
        HeldButton
    }
}

impl Drop for HeldButton {
    fn drop(&mut self) {
        press_button(false);
    }
}

/// Lets go of the left button in any case as this is dropped. A test that fails would leave it
/// to the next one.
pub struct ButtonUp;

impl Drop for ButtonUp {
    fn drop(&mut self) {
        press_button(false);
    }
}

pub fn release(key: VIRTUAL_KEY) {
    inject(&[keyboard(key, true)]);
}

/// Types a text, whatever the keyboard has keys for.
#[track_caller]
pub fn type_text(text: &str) {
    wait_for_the_front();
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

/// Presses or releases keys one after the other, as a keyboard says it, with the place of each
/// key on it.
pub fn strike(keys: &[(VIRTUAL_KEY, bool)]) {
    let inputs = keys.iter().map(|(key, is_up)| {
        let mut input = keyboard(*key, *is_up);
        // SAFETY: takes a number. The input is one of the keyboard.
        unsafe {
            let ki = &mut input.Anonymous.ki;
            ki.wScan = MapVirtualKeyW(key.0.into(), MAPVK_VK_TO_VSC) as u16;
            if (VK_PRIOR.0..=VK_DELETE.0).contains(&key.0) || *key == VK_RMENU {
                ki.dwFlags |= KEYEVENTF_EXTENDEDKEY;
            }
        }
        input
    });
    inject(&inputs.collect::<Vec<_>>());
}

/// Presses a button of the mouse where the pointer is, or lets it go.
pub fn button(is_right: bool, is_down: bool) {
    let button = if is_right { RIGHT } else { LEFT };
    inject(&[mouse(button[usize::from(!is_down)], 0)]);
}

/// Turns the wheel by one step towards the user where the pointer is.
pub fn turn_wheel() {
    inject(&[mouse(MOUSEEVENTF_WHEEL, -120)]);
}

pub fn middle(window: HWND) -> POINT {
    let place = outer(window);
    POINT {
        x: (place.left + place.right) / 2,
        y: (place.top + place.bottom) / 2,
    }
}

/// Clicks in the middle of a control, so many times, as fast as can be.
#[track_caller]
pub fn click(control: HWND, times: usize) {
    let place = middle(control);
    point_at("nothing covers the control", place, |under| {
        under == control
    });
    inject_clicks(LEFT, &[], place, times);
}

/// Clicks somewhere on the screen, on a window of the test.
#[track_caller]
pub fn click_at(place: POINT) {
    click_with(&[], place, 1);
}

/// Clicks so many times somewhere on a window of the test, with these keys held.
#[track_caller]
pub fn click_with(held: &[VIRTUAL_KEY], place: POINT, times: usize) {
    point_at("a window of the test is there", place, is_ours);
    inject_clicks(LEFT, held, place, times);
}

/// Clicks on a window of the test that another thread handles, which this one does not
/// see arrive.
#[track_caller]
pub fn click_elsewhere(place: POINT) {
    point_at("a window of the test is there", place, is_ours);
    inject(&LEFT.map(|flags| mouse(flags, 0)));
}

/// Clicks with the right button somewhere on a window of the test.
#[track_caller]
pub fn right_click_at(place: POINT) {
    point_at("a window of the test is there", place, is_ours);
    inject_clicks(RIGHT, &[], place, 1);
}

fn mouse(flags: MOUSE_EVENT_FLAGS, data: i32) -> INPUT {
    let mi = MOUSEINPUT {
        dwFlags: flags,
        mouseData: data.cast_unsigned(),
        ..Default::default()
    };
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi },
    }
}

/// Whether a button of the mouse waits in the queue of this thread.
pub fn is_a_button_waiting() -> bool {
    // SAFETY: takes a constant.
    let waiting = unsafe { wm::GetQueueStatus(wm::QS_MOUSEBUTTON) } >> 16;
    waiting & wm::QS_MOUSEBUTTON.0 != 0
}

type Button = [MOUSE_EVENT_FLAGS; 2];
const LEFT: Button = [MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP];
const RIGHT: Button = [MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP];

#[track_caller]
fn inject_clicks(button: Button, held: &[VIRTUAL_KEY], place: POINT, times: usize) {
    let one = button.map(|flags| mouse(flags, 0));
    let clicks = std::iter::repeat_n(one, times).flatten();
    let down = held.iter().map(|key| keyboard(*key, false));
    let up = held.iter().rev().map(|key| keyboard(*key, true));
    let clicks: Vec<_> = down.chain(clicks).chain(up).collect();
    // On the CI runner the window of the terminal comes to the front when it likes,
    // and a click at that moment gets lost.
    let send = |is_again| {
        if is_again {
            point_at("the place of the click", place, is_ours);
        }
        inject(&clicks);
    };
    send_until("a click arrives", send, is_a_button_waiting);
}

/// Turns the wheel by one step towards the user, with the pointer in the middle of a
/// control, and returns when the step is in the queue of this thread.
#[track_caller]
pub fn turn_wheel_over(control: HWND) {
    let place = middle(control);
    let send = |_| {
        point_at("the pointer is over the control", place, is_ours);
        inject(&[mouse(MOUSEEVENTF_WHEEL, -120)]);
    };
    let has_arrived = || {
        let mut message = wm::MSG::default();
        let wheel = wm::WM_MOUSEWHEEL;
        // SAFETY: the message is there for the call to write into, and stays in
        // the queue.
        unsafe { wm::PeekMessageW(&mut message, None, wheel, wheel, wm::PM_NOREMOVE) }.as_bool()
    };
    send_until("the wheel arrives", send, has_arrived);
}

/// Presses the left button of the mouse at a place of the screen, on a window of the test, and
/// returns when that is in the queue of this thread.
#[track_caller]
pub fn press_at(place: POINT) {
    let send = |is_again| {
        point_at("where the button goes down", place, is_ours);
        if is_again {
            inject(&[mouse(MOUSEEVENTF_LEFTUP, 0)]);
        }
        inject(&[mouse(MOUSEEVENTF_LEFTDOWN, 0)]);
    };
    send_until("the press arrives", send, is_a_button_waiting);
}

/// Presses the mouse at the first of these places of the screen, moves it through
/// the others and lets go. `wait` is called at each place, with its number, and
/// runs the loop until what is there has happened: the loop must run while the
/// button is down, or the moves are lost.
#[track_caller]
pub fn drag(ui: &Ui, places: &[(i32, i32)], mut wait: impl FnMut(usize)) {
    for (index, &(x, y)) in places.iter().enumerate() {
        if index == 0 {
            press_at(POINT { x, y });
        } else {
            move_pointer(x, y);
        }
        wait(index);
    }
    let release = || inject(&[mouse(MOUSEEVENTF_LEFTUP, 0)]);
    release();
    let mut sent = Instant::now();
    ui.wait_for("the button", || {
        // SAFETY: takes nothing.
        let is_up = unsafe { GetCapture() }.is_invalid();
        // Releasing what is up does nothing.
        if !is_up && sent.elapsed() > Duration::from_secs(1) {
            release();
            sent = Instant::now();
        }
        is_up
    });
    ui.settle();
}

pub fn move_pointer(x: i32, y: i32) {
    // SAFETY: takes numbers.
    unsafe { wm::SetCursorPos(x, y) }.unwrap();
}

/// Presses the left button of the mouse where the pointer is, which is over a
/// window of the test, or lets it go.
#[track_caller]
pub fn press_button(is_down: bool) {
    if is_down {
        wait_until("the pointer is over a window of the test", || {
            let mut place = POINT::default();
            // SAFETY: takes a place for the answer, and then a point.
            unsafe { wm::GetCursorPos(&mut place).is_ok() && is_ours(wm::WindowFromPoint(place)) }
        });
    }
    let flags = if is_down {
        MOUSEEVENTF_LEFTDOWN
    } else {
        MOUSEEVENTF_LEFTUP
    };
    inject(&[mouse(flags, 0)]);
}

/// Whether the left button is held, whoever has heard of it.
pub fn is_button_down() -> bool {
    // SAFETY: takes a number.
    unsafe { GetAsyncKeyState(VK_LBUTTON.0.into()) < 0 }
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
    bring_window_to_front(ui.handle(window), |what, is_done| {
        ui.wait_for(what, is_done)
    });
    ui.settle();
}

/// The same with any window of the test. `wait` runs the loop until something is so.
pub fn bring_window_to_front(handle: HWND, wait: impl FnOnce(&str, &mut dyn FnMut() -> bool)) {
    move_the_pointer_away();
    let come = || {
        stroke(&[], VK_F24);
        // SAFETY: takes a handle.
        let _ = unsafe { wm::SetForegroundWindow(handle) };
    };
    come();
    let flags = wm::SWP_NOMOVE | wm::SWP_NOSIZE;
    // SAFETY: takes a handle and numbers.
    unsafe { wm::SetWindowPos(handle, Some(wm::HWND_TOPMOST), 0, 0, 0, 0, flags) }.unwrap();
    let mut asked = Instant::now();
    wait("the window is in front", &mut || {
        // SAFETY: takes nothing.
        let is_in_front = unsafe { wm::GetForegroundWindow() } == handle;
        if !is_in_front && asked.elapsed() > Duration::from_secs(1) {
            come();
            asked = Instant::now();
        }
        is_in_front
    });
    // Another window that comes to the front between a press and a release of the
    // mouse would end the click. This holds until the user acts elsewhere.
    // SAFETY: takes a constant.
    let _ = unsafe { wm::LockSetForegroundWindow(wm::LSFW_LOCK) };
}
