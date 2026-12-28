//! Messages, and what is in their windows.

use nativane_core::{EventKind, NodeId, PropertyId, WidgetKind};
use nativane_win32::windows::Win32::Foundation::{HWND, RECT};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;

use crate::support::{Ui, content, outer};

/// Opens a Message with these properties, whose answers are noted.
pub fn ask(ui: &Ui, window: NodeId, properties: &[(PropertyId, &str)]) -> NodeId {
    let message = ui.app.create(WidgetKind::Message).unwrap();
    for (property, value) in properties {
        ui.set(message, *property, *value);
    }
    for kind in [EventKind::Confirm, EventKind::Reject, EventKind::Cancel] {
        ui.listen(message, kind);
    }
    ui.app.open(message, window).unwrap();
    message
}

/// What is to be seen in a window, in the order of Tab: each control, its text and
/// its place on the screen.
pub fn parts(window: HWND) -> Vec<(HWND, String, RECT)> {
    // SAFETY: takes a handle, valid or not.
    let mut next = unsafe { wm::GetWindow(window, wm::GW_CHILD) }.ok();
    let mut parts = Vec::new();
    while let Some(part) = next {
        // SAFETY: take a handle, valid or not.
        unsafe {
            if wm::IsWindowVisible(part).as_bool() {
                parts.push((part, content(part), outer(part)));
            }
            next = wm::GetWindow(part, wm::GW_HWNDNEXT).ok();
        }
    }
    parts
}

/// The labels of the buttons that are there.
pub fn buttons(window: HWND) -> Vec<String> {
    let parts = parts(window).into_iter();
    let buttons = parts.filter(|(part, ..)| {
        let mut class = [0; 16];
        // SAFETY: takes a handle, valid or not, and a buffer to write into.
        let length = unsafe { wm::GetClassNameW(*part, &mut class) };
        String::from_utf16_lossy(&class[..length as usize]) == "Button"
    });
    buttons.map(|(_, label, _)| label).collect()
}

/// The control with this text.
#[track_caller]
pub fn button(window: HWND, label: &str) -> HWND {
    let parts = parts(window);
    let found = parts.iter().find(|(_, text, _)| text == label);
    found.unwrap_or_else(|| panic!("no {label} in {parts:?}")).0
}
