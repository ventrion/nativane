//! Tabs with a page for each name, for the tests of both programs.

use nativane_core::{EventKind, NodeId, WidgetKind};
use nativane_win32::windows::Win32::Foundation::{HWND, POINT, RECT};
use nativane_win32::windows::Win32::Graphics::Gdi::ClientToScreen;
use nativane_win32::windows::Win32::UI::Controls::{
    TCM_GETCURSEL, TCM_GETITEMCOUNT, TCM_GETITEMRECT,
};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::windows::core::w;

use crate::support::{Ui, send};

/// A page, the label on it and its text field.
#[derive(Clone, Copy)]
pub struct Page {
    pub tab: NodeId,
    pub label: NodeId,
    pub input: NodeId,
}

/// Tabs that note their changes.
pub fn tabs(ui: &Ui, names: &[&str]) -> (NodeId, Vec<Page>) {
    let node = ui.app.create(WidgetKind::Tabs).unwrap();
    ui.listen(node, EventKind::Change);
    let pages = names.iter().map(|name| {
        let tab = ui.text(WidgetKind::Tab, name);
        let column = ui.app.create(WidgetKind::Column).unwrap();
        let label = ui.text(WidgetKind::Label, "Some words");
        let input = ui.app.create(WidgetKind::TextInput).unwrap();
        for child in [label, input] {
            ui.app.append(column, child).unwrap();
        }
        ui.app.append(tab, column).unwrap();
        ui.app.append(node, tab).unwrap();
        Page { tab, label, input }
    });
    let pages = pages.collect();
    (node, pages)
}

/// Where the tab at a place is in its control.
pub fn tab_rect(control: HWND, tab: usize) -> RECT {
    let mut area = RECT::default();
    let found = send(control, TCM_GETITEMRECT, tab, &raw mut area as isize);
    assert_eq!(found, 1, "there is no tab {tab}");
    area
}

/// The middle of a tab on the screen.
pub fn middle_of_tab(control: HWND, tab: usize) -> POINT {
    let area = tab_rect(control, tab);
    let mut place = POINT {
        x: (area.left + area.right) / 2,
        y: (area.top + area.bottom) / 2,
    };
    // SAFETY: the place is there for the call to write into.
    let _ = unsafe { ClientToScreen(control, &mut place) };
    place
}

pub fn count(control: HWND) -> isize {
    send(control, TCM_GETITEMCOUNT, 0, 0)
}

pub fn chosen(control: HWND) -> isize {
    send(control, TCM_GETCURSEL, 0, 0)
}

/// The buttons that Windows adds where the tabs have no room.
pub fn arrows(control: HWND) -> Option<HWND> {
    // SAFETY: take handles, valid or not, and a static name.
    unsafe {
        let arrows = wm::FindWindowExW(Some(control), None, w!("msctls_updown32"), None);
        arrows
            .ok()
            .filter(|arrows| wm::IsWindowVisible(*arrows).as_bool())
    }
}
