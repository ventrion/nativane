//! What the tests of text_area.rs share between the two programs.

use nativane_core::{NodeId, PropertyId, WidgetKind};
use nativane_win32::windows::Win32::UI::Controls::{EM_GETFIRSTVISIBLELINE, EM_LINESCROLL};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;

use crate::support::{Ui, send};

pub fn lines(count: usize) -> String {
    (0..count).map(|line| format!("line {line}\n")).collect()
}

/// A TextArea with a name and this text.
pub fn area(ui: &Ui, value: &str) -> NodeId {
    let area = ui.node(WidgetKind::TextArea, &[(PropertyId::Value, value.into())]);
    ui.set(area, PropertyId::AccessibleLabel, "Notes");
    area
}

/// The number of the first line in view.
pub fn first_line(ui: &Ui, area: NodeId) -> isize {
    send(ui.handle(area), EM_GETFIRSTVISIBLELINE, 0, 0)
}

/// Scrolls it as the user does, so that this line is the first in view.
pub fn scroll_to_line(ui: &Ui, area: NodeId, line: isize) {
    let way = line - first_line(ui, area);
    send(ui.handle(area), EM_LINESCROLL, 0, way);
    assert_eq!(first_line(ui, area), line);
}

/// Whether the bar of one side has anywhere to go.
pub fn can_scroll(ui: &Ui, area: NodeId, bar: wm::SCROLLBAR_CONSTANTS) -> bool {
    // SAFETY: takes a handle, valid or not.
    let style = unsafe { wm::GetWindowLongPtrW(ui.handle(area), wm::GWL_STYLE) } as u32;
    let is_there = match bar {
        wm::SB_HORZ => style & wm::WS_HSCROLL.0 != 0,
        _ => style & wm::WS_VSCROLL.0 != 0,
    };
    let mut info = wm::SCROLLINFO {
        cbSize: size_of::<wm::SCROLLINFO>() as u32,
        fMask: wm::SIF_PAGE | wm::SIF_RANGE,
        ..Default::default()
    };
    // SAFETY: `info` says how large it is, and is there for the call to write into.
    let found = unsafe { wm::GetScrollInfo(ui.handle(area), bar, &mut info) };
    is_there && found.is_ok() && info.nMax >= info.nPage as i32
}
