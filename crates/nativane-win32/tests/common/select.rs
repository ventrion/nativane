//! What the tests of select.rs share between the two programs.

use crate::support::{Ui, content, send};
use nativane_core::{EventKind, NodeId, PropertyId, Strings, WidgetKind};
use nativane_win32::windows::Win32::Foundation::{HWND, RECT};
use nativane_win32::windows::Win32::UI::Controls::{COMBOBOXINFO, GetComboBoxInfo};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY;
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;

pub fn select(ui: &Ui, options: &[&str], value: &str) -> NodeId {
    let node = ui.node(
        WidgetKind::Select,
        &[
            (PropertyId::Options, list(options).into()),
            (PropertyId::Value, value.into()),
        ],
    );
    ui.listen(node, EventKind::Change);
    node
}

/// The text in the closed control, and the place of its option.
pub fn shown(ui: &Ui, node: NodeId) -> (String, isize) {
    let combo = ui.handle(node);
    (content(combo), send(combo, wm::CB_GETCURSEL, 0, 0))
}

pub fn is_open(ui: &Ui, node: NodeId) -> bool {
    send(ui.handle(node), wm::CB_GETDROPPEDSTATE, 0, 0) != 0
}

pub fn open(ui: &Ui, node: NodeId) {
    send(ui.handle(node), wm::CB_SHOWDROPDOWN, 1, 0);
    assert!(is_open(ui, node));
}

/// Presses a key in the control, whatever window is in front.
pub fn key(ui: &Ui, node: NodeId, key: VIRTUAL_KEY) {
    send(ui.handle(node), wm::WM_KEYDOWN, key.0.into(), 1);
}

pub fn info(combo: HWND) -> COMBOBOXINFO {
    let mut info = COMBOBOXINFO {
        cbSize: size_of::<COMBOBOXINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` says how large it is, and is there for the call to write into.
    unsafe { GetComboBoxInfo(combo, &mut info) }.unwrap();
    info
}

pub fn size(area: RECT) -> (i32, i32) {
    (area.right - area.left, area.bottom - area.top)
}

pub fn list(options: &[&str]) -> Strings {
    options.iter().copied().collect()
}
