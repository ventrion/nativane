//! What the tests of resize.rs share between the two programs.

use crate::support::{Ui, is_dragging, post, thread};
use crate::user::bring_to_front;
use nativane_core::{Align, NodeId, PropertyId, WidgetKind};
use nativane_win32::windows::Win32::Foundation::HWND;
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::VK_RETURN;
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use std::time::{Duration, Instant};

pub const WORDS: &str = "words that fit in one line only if the window is wide enough for them";

/// A window with a text that wraps, and a button below it.
pub fn wrapping(ui: &Ui) -> (NodeId, NodeId, NodeId) {
    let label = ui.text(WidgetKind::Label, WORDS);
    let button = ui.text(WidgetKind::Button, "Below");
    let (window, column) = ui.window(&[label, button]);
    ui.set(column, PropertyId::Align, Align::Stretch);
    ui.length(window, PropertyId::Width, 200.0);
    ui.settle();
    (window, label, button)
}

/// Does something while the user drags the border of a window. The loop is that of
/// Windows then, and `during` runs on a thread of its own. It gets a function that
/// sends a key to the window. Afterwards the user lets go.
pub fn drag(ui: &Ui, window: NodeId, during: impl FnOnce(&dyn Fn(u16)) + Send + 'static) {
    let (own, handle) = (thread(), ui.handle(window));
    // The size is changed only of a window in front, which an earlier test may or
    // may not leave to this one.
    bring_to_front(ui, window);
    // "Size" in the menu of the window: the arrow keys move the border.
    post(handle, wm::WM_SYSCOMMAND, wm::SC_SIZE as usize, 0);
    let handle = handle.0 as isize;
    std::thread::spawn(move || {
        until(|| is_dragging(own));
        let key = |key: u16| post(HWND(handle as *mut _), wm::WM_KEYDOWN, key.into(), 1);
        // Else the test would not end.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| during(&key)));
        key(VK_RETURN.0);
        result.unwrap();
    });
}

/// Waits on another thread.
#[track_caller]
pub fn until(is_done: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !is_done() {
        assert!(Instant::now() < deadline, "it does not happen");
        std::thread::yield_now();
    }
}
