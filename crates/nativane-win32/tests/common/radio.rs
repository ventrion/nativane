//! A RadioGroup and its buttons, for the tests of both programs.

use nativane_core::{EventKind, NodeId, PropertyId, Strings, Value, WidgetKind};
use nativane_win32::windows::Win32::Foundation::HWND;
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;

use crate::support::{Ui, content, send};

/// One with these options and this value, which notes its changes.
pub fn radio_group(ui: &Ui, options: &[&str], value: &str) -> NodeId {
    let properties = [
        (PropertyId::Options, Value::from(strings(options))),
        (PropertyId::Value, Value::from(value)),
    ];
    let node = ui.node(WidgetKind::RadioGroup, &properties);
    ui.listen(node, EventKind::Change);
    node
}

pub fn strings(options: &[&str]) -> Strings {
    options.iter().copied().collect()
}

/// The buttons of a group, in their order.
pub fn buttons(ui: &Ui, node: NodeId) -> Vec<HWND> {
    // SAFETY: take handles, valid or not.
    let first = unsafe { wm::GetWindow(ui.handle(node), wm::GW_CHILD) }.ok();
    let next = |button: &HWND| unsafe { wm::GetWindow(*button, wm::GW_HWNDNEXT) }.ok();
    std::iter::successors(first, next).collect()
}

/// The texts of the marked buttons.
pub fn marked(ui: &Ui, node: NodeId) -> Vec<String> {
    let buttons = buttons(ui, node).into_iter();
    buttons
        .filter(|button| send(*button, wm::BM_GETCHECK, 0, 0) == 1)
        .map(content)
        .collect()
}

/// The text of the button of a group with the focus.
pub fn focused(ui: &Ui, node: NodeId) -> Option<String> {
    // SAFETY: takes no argument.
    let focus = unsafe { GetFocus() };
    let is_in = buttons(ui, node).contains(&focus);
    is_in.then(|| content(focus))
}
