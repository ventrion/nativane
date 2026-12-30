//! What the windows show.

// Tests of other kinds take them from here.
#[allow(unused_imports)]
pub use crate::common::looks::{contrast, luminance};

use nativane_core::{PropertyId, WidgetKind};

use crate::support::{Ui, outer};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;

/// Without the current version of the Common Controls a button cannot tell its
/// size and has square corners.
#[test]
fn buttons_have_the_current_look() {
    let ui = Ui::new();
    let button = ui.text(WidgetKind::Button, "Button");
    ui.length(button, PropertyId::Width, 90.0);
    ui.window(&[button]);
    ui.settle();
    let frame = ui.observe(button).frame;
    assert!(frame.height > 18.0 && frame.height < 40.0, "{frame:?}");
    let picture = ui.picture(button);
    // The corner is not painted, the edge next to it is.
    assert_ne!(picture[0][0], picture[picture.len() / 2][1]);
    // The old look has a white edge at the top left and a dark one at the right.
    let row = &picture[picture.len() / 2];
    assert_eq!(row[1], row[row.len() - 2]);
}

/// Windows composes a window for the screen a moment after it has opened, and the
/// picture must not depend on that.
#[test]
fn the_first_picture_of_a_window_is_complete() {
    let ui = Ui::new();
    let mut first = None;
    for _ in 0..15 {
        let label = ui.text(WidgetKind::Label, "The same in each");
        let (window, _) = ui.window(&[label]);
        ui.settle();
        let picture = ui.picture(window);
        assert!(*first.get_or_insert_with(|| picture.clone()) == picture);
        assert_ne!(picture[picture.len() - 1][0], [0; 3]);
    }
}

#[test]
fn a_covered_window_can_be_looked_at() {
    let ui = Ui::new();
    let label = ui.text(WidgetKind::Label, "In the window behind");
    let (behind, _) = ui.window(&[label]);
    ui.settle();
    let before = ui.picture(behind);
    let (front, _) = ui.window(&[]);
    ui.length(front, PropertyId::Width, 600.0);
    ui.length(front, PropertyId::Height, 400.0);
    ui.settle();
    let place = outer(ui.handle(behind));
    let flags = wm::SWP_NOSIZE;
    let (x, y) = (place.left - 50, place.top - 50);
    // SAFETY: takes a handle and numbers.
    unsafe { wm::SetWindowPos(ui.handle(front), Some(wm::HWND_TOP), x, y, 0, 0, flags) }.unwrap();
    ui.settle();
    assert!(ui.picture(behind) == before);
    // Also what has changed since it was covered.
    ui.set(label, PropertyId::Text, "In the window BEHIND");
    ui.settle();
    assert!(ui.picture(behind) != before);
}
