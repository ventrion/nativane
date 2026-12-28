//! What the tests of scrolling.rs share between the two programs.

use crate::support::{Ui, handled};
use nativane_core::{Align, NodeId, PropertyId, Value, WidgetKind};
use nativane_win32::windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;

pub fn px(pixels: f64) -> Value {
    nativane_core::Length::px(pixels).unwrap().into()
}

/// A Window of 300 x 200 that a ScrollView fills, with a Column of Buttons, each
/// 50 high.
pub struct List {
    pub window: NodeId,
    pub view: NodeId,
    pub column: NodeId,
    pub buttons: Vec<NodeId>,
}

pub fn list(ui: &Ui, count: usize) -> List {
    let view = ui.app.create(WidgetKind::ScrollView).unwrap();
    let column = ui.node(
        WidgetKind::Column,
        &[(PropertyId::Align, Align::Stretch.into())],
    );
    let buttons = (0..count).map(|index| {
        let button = ui.text(WidgetKind::Button, &format!("Button {index}"));
        ui.set(button, PropertyId::Height, px(50.0));
        handled(ui.app.append(column, button));
        button
    });
    let buttons = buttons.collect();
    handled(ui.app.append(view, column));
    let window = window_of(ui, view);
    List {
        window,
        view,
        column,
        buttons,
    }
}

/// A Window of 300 x 200 that a node fills.
pub fn window_of(ui: &Ui, node: NodeId) -> NodeId {
    let size = [
        (PropertyId::Width, px(300.0)),
        (PropertyId::Height, px(200.0)),
    ];
    let window = ui.node(WidgetKind::Window, &size);
    handled(ui.app.append(window, node));
    window
}

pub fn bar_width() -> i32 {
    // SAFETY: takes numbers.
    unsafe { GetSystemMetricsForDpi(wm::SM_CXVSCROLL, 96) }
}
