//! The tests of resize.rs that change a setting of the session.

use crate::common::resize::*;
use crate::support::{Ui, client, is_dragging, outer, thread};
use crate::user::bring_to_front;
use nativane_core::Application;
use nativane_win32::windows::Win32::Foundation::HWND;
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::VK_RIGHT;
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::windows::core::BOOL;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

/// Has windows show their content while they are dragged, and not only an outline,
/// as Windows Server does by default. Not beyond the test.
struct FullDrag(BOOL);

impl FullDrag {
    fn new() -> FullDrag {
        let mut before = BOOL::from(true);
        let flags = wm::SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
        let place = Some((&raw mut before).cast());
        // SAFETY: `before` is there for the call to write into.
        unsafe { wm::SystemParametersInfoW(wm::SPI_GETDRAGFULLWINDOWS, 0, place, flags) }.unwrap();
        FullDrag::set(true);
        FullDrag(before)
    }

    fn set(is_full: bool) {
        let flags = wm::SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
        let is_full = is_full.into();
        // SAFETY: takes a number.
        let _ =
            unsafe { wm::SystemParametersInfoW(wm::SPI_SETDRAGFULLWINDOWS, is_full, None, flags) };
    }
}

impl Drop for FullDrag {
    fn drop(&mut self) {
        FullDrag::set(self.0.as_bool());
    }
}

/// Neither the layout nor the turns wait for the user to let go of the border.
#[test]
fn the_interface_goes_on_while_the_user_drags_the_border() {
    let ui = Ui::new();
    let _full = FullDrag::new();
    let (window, label, _) = wrapping(&ui);
    bring_to_front(&ui, window);
    let before = outer(ui.handle(window));
    let (own, handle, poster) = (thread(), ui.handle(window).0 as isize, ui.app.poster());
    let is_over = Arc::new(AtomicBool::new(false));
    let done = Arc::clone(&is_over);
    drag(&ui, window, move |key| {
        for _ in 0..6 {
            key(VK_RIGHT.0);
        }
        // Turns run in the loop of Windows, and the text is as wide as the window
        // is by then.
        let width = Arc::new(AtomicI32::new(0));
        until(|| {
            let seen = Arc::clone(&width);
            seen.store(0, Ordering::SeqCst);
            let look = move |app: &Application| {
                assert!(is_dragging(own));
                let now = client(HWND(handle as *mut _)).0;
                let text = app.observe(label).unwrap().unwrap().frame;
                assert_eq!(text.width, f64::from(now));
                seen.store(now, Ordering::SeqCst);
            };
            poster.post(look).unwrap();
            until(|| width.load(Ordering::SeqCst) > 0);
            width.load(Ordering::SeqCst) > 210
        });
        done.store(true, Ordering::SeqCst);
    });
    ui.wait_for("the drag ends", || {
        is_over.load(Ordering::SeqCst) && !is_dragging(own)
    });
    ui.settle();
    let after = outer(ui.handle(window));
    assert!(after.right - after.left > before.right - before.left);
    assert_eq!(after.left, before.left);
}
