//! The tests of message.rs that change a setting of the session.

use nativane_core::{NodeId, PropertyId, WidgetKind};
use nativane_win32::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use nativane_win32::windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::windows::core::BOOL;

use crate::common::looks::{contrast, luminance};
use crate::common::message::{ask, button, buttons, parts};
use crate::support::{Ui, outer, thread};

fn question(ui: &Ui) -> NodeId {
    let (window, _) = ui.window(&[ui.text(WidgetKind::Label, "below")]);
    let message = ask(
        ui,
        window,
        &[
            (PropertyId::Title, "Save the changes?"),
            (PropertyId::Text, "They are lost otherwise."),
            (PropertyId::Confirm, "Save it"),
            (PropertyId::Cancel, "Cancel"),
        ],
    );
    ui.settle();
    message
}

/// What is behind each part, from the title to the last button, and how well it can
/// be read.
fn looks(ui: &Ui, message: NodeId) -> Vec<([u8; 3], f64)> {
    let handle = ui.handle(message);
    let picture = ui.picture(message);
    let all = parts(handle);
    // The frame is not in the picture. Both have the margin on the left.
    let (whole, size) = (outer(handle), ui.observe(message).frame);
    let border = (whole.right - whole.left - size.width as i32) / 2;
    let top = whole.bottom - border - size.height as i32;
    let look = |place: nativane_win32::windows::Win32::Foundation::RECT| {
        let rows = (place.top - top) as usize..(place.bottom - top) as usize;
        let left = (place.left - whole.left - border) as usize;
        let columns = left + 3..left + (place.right - place.left) as usize - 3;
        contrast(&picture[rows], columns)
    };
    all.iter().map(|part| look(part.2)).collect()
}

#[test]
fn a_message_can_be_read_in_dark_mode() {
    let ui = Ui::dark();
    let message = question(&ui);
    let looks = looks(&ui, message);
    for (ground, ratio) in &looks {
        assert!(*ratio > 4.5, "{looks:?}");
        // The button that confirms has a light colour, as a primary one.
        let is_light = luminance(*ground) > 0.2;
        assert_eq!(is_light, *ground == looks[2].0, "{looks:?}");
    }
    // The user chooses the other look while it is open.
    ui.choose_dark(false);
    ui.wait_for("the light look", || {
        ui.settle();
        self::looks(&ui, message)[0].0 == [255; 3]
    });
    for (ground, ratio) in self::looks(&ui, message) {
        assert!(luminance(ground) > 0.7 && ratio > 4.5, "{ground:?} {ratio}");
    }
    // And then a contrast theme.
    ui.choose_contrast(true);
    ui.wait_for("the contrast theme", || {
        ui.settle();
        luminance(self::looks(&ui, message)[0].0) < 0.1
    });
    for (ground, ratio) in self::looks(&ui, message) {
        assert!(luminance(ground) < 0.1 && ratio > 7.0, "{ground:?} {ratio}");
    }
}

#[test]
fn a_message_can_be_read_in_a_contrast_theme() {
    let ui = Ui::high_contrast();
    let message = question(&ui);
    for (ground, ratio) in looks(&ui, message) {
        assert!(luminance(ground) < 0.1 && ratio > 7.0, "{ground:?} {ratio}");
    }
}

/// The width and height of each button of a Message.
fn button_sizes(ui: &Ui, message: NodeId) -> Vec<(i32, i32)> {
    let handle = ui.handle(message);
    let labels = buttons(handle);
    let places = labels.iter().map(|label| outer(button(handle, label)));
    places
        .map(|place| (place.right - place.left, place.bottom - place.top))
        .collect()
}

/// The texts are as long as buttons that are wider than the least.
fn long_question(ui: &Ui) -> NodeId {
    let (window, _) = ui.window(&[ui.text(WidgetKind::Label, "below")]);
    let message = ask(
        ui,
        window,
        &[
            (PropertyId::Text, "They are lost otherwise."),
            (PropertyId::Confirm, "Save all of the changes"),
            (PropertyId::Cancel, "Go back to the changes"),
        ],
    );
    ui.settle();
    message
}

/// The window that the backend never shows, which Windows tells of a change of the settings.
fn hub() -> HWND {
    unsafe extern "system" fn find(window: HWND, found: LPARAM) -> BOOL {
        let mut class = [0; 32];
        // SAFETY: takes a handle and a buffer to write into.
        let length = unsafe { wm::GetClassNameW(window, &mut class) };
        // SAFETY: takes a handle.
        let style = unsafe { wm::GetWindowLongPtrW(window, wm::GWL_EXSTYLE) };
        let is_tool = style as u32 & wm::WS_EX_TOOLWINDOW.0 != 0;
        if is_tool && String::from_utf16_lossy(&class[..length as usize]) == "Nativane.Window" {
            // SAFETY: the caller has given its own handle, which lives until all are asked.
            unsafe { *(found.0 as *mut HWND) = window };
        }
        true.into()
    }
    let mut found = HWND::default();
    let place = LPARAM(&raw mut found as isize);
    // SAFETY: the handle lives until the call returns.
    let _ = unsafe { wm::EnumThreadWindows(thread(), Some(find), place) };
    assert!(!found.is_invalid());
    found
}

/// Lets only the news of another theme through.
unsafe extern "system" fn only_the_theme(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    match message {
        wm::WM_SETTINGCHANGE | wm::WM_SYSCOLORCHANGE => LRESULT(0),
        // SAFETY: with what this function was called with.
        _ => unsafe { DefSubclassProc(window, message, wparam, lparam) },
    }
}

/// Windows says more than once that a contrast theme was chosen, and each time the Message
/// is measured. Here it is told once, so what it measures then counts.
#[test]
fn an_open_message_has_the_sizes_of_a_new_one_after_a_change_of_theme() {
    let ui = Ui::new();
    let message = long_question(&ui);
    let before = button_sizes(&ui, message);
    // SAFETY: the procedure is a function that keeps nothing.
    assert!(unsafe { SetWindowSubclass(hub(), Some(only_the_theme), 1, 0) }.as_bool());
    ui.choose_contrast(true);
    ui.wait_for("the contrast theme", || {
        ui.settle();
        luminance(looks(&ui, message)[0].0) < 0.1
    });
    let changed = button_sizes(&ui, message);
    ui.app.destroy(message).unwrap();
    ui.settle();
    let new = long_question(&ui);
    let sizes = button_sizes(&ui, new);
    // Else this shows nothing.
    assert_ne!(before, sizes);
    assert_eq!(changed, sizes);
}
