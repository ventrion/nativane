//! What the tests of layout.rs share between the two programs.

use crate::support::{Ui, client, outer, send};
use nativane_core::NodeId;
use nativane_win32::windows::Win32::UI::WindowsAndMessaging::WM_DPICHANGED;

/// Windows shows the window on a monitor with another scale: this is what it sends.
pub fn rescale(ui: &Ui, window: NodeId, dpi: u32) {
    let handle = ui.handle(window);
    let mut place = outer(handle);
    // The window still has the frame of its true scale.
    let around = (
        place.right - place.left - client(handle).0,
        place.bottom - place.top - client(handle).1,
    );
    let mut size = nativane_win32::windows::Win32::Foundation::SIZE::default();
    let wanted = send(handle, 740, dpi as usize, &raw mut size as isize);
    assert_eq!(wanted, 1, "it says how large it wants to be");
    let pixels = |length: f64| (length * f64::from(dpi) / 96.0).round() as i32;
    let content = ui.observe(window).frame;
    place.right = place.left + pixels(content.width) + around.0;
    place.bottom = place.top + pixels(content.height) + around.1;
    // The frame has another scale too, so this is only about the same.
    assert!((place.right - place.left - size.cx).abs() < 20, "{size:?}");
    assert!((place.bottom - place.top - size.cy).abs() < 60, "{size:?}");
    let both = (dpi | dpi << 16) as usize;
    send(handle, WM_DPICHANGED, both, &raw const place as isize);
}
