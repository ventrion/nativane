//! The switch of a Toggle, which is a check box that is drawn here, and the line
//! of a Separator.

// Tests of other kinds take them from here.
#[allow(unused_imports)]
pub use crate::common::toggle::system;
use crate::common::toggle::*;
use nativane_core::{EventKind, NodeId, PropertyId, Value, WidgetKind};
use nativane_win32::windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use nativane_win32::windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomationTogglePattern, ToggleState_Off, ToggleState_On,
    UIA_CheckBoxControlTypeId, UIA_TogglePatternId,
};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::VK_SPACE;
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;

use crate::support::{Ui, send};
use crate::user::{bring_to_front, click, move_the_pointer_away, press};

fn change(node: NodeId, is_on: bool) -> (NodeId, EventKind, Option<Value>) {
    (node, EventKind::Change, Some(is_on.into()))
}

fn is_checked(ui: &Ui, node: NodeId) -> bool {
    send(ui.handle(node), wm::BM_GETCHECK, 0, 0) == 1
}

#[test]
fn a_click_between_the_text_and_the_switch_and_the_space_bar_switch_it() {
    let ui = Ui::new();
    let toggle = ui.text(WidgetKind::Toggle, "On & off");
    ui.length(toggle, PropertyId::Width, 240.0);
    let (window, _) = ui.window(&[toggle]);
    ui.listen(toggle, EventKind::Change);
    ui.settle();
    bring_to_front(&ui, window);
    click(ui.handle(toggle), 1);
    assert_eq!(ui.events(1), [change(toggle, true)]);
    assert!(is_checked(&ui, toggle) && ui.is_focused(toggle));
    press(&[], VK_SPACE);
    assert_eq!(ui.events(1), [change(toggle, false)]);
    // It is a check box for the keyboard, and so for screen readers: a button
    // that is no push button.
    let code = send(ui.handle(toggle), wm::WM_GETDLGCODE, 0, 0);
    assert_ne!(code & wm::DLGC_BUTTON as isize, 0, "{code:x}");
    let push = wm::DLGC_DEFPUSHBUTTON | wm::DLGC_UNDEFPUSHBUTTON;
    assert_eq!(code & push as isize, 0, "{code:x}");
}

#[test]
fn ui_automation_has_the_names_of_a_toggle() {
    let ui = Ui::new();
    let shown = ui.text(WidgetKind::Toggle, "Wi-Fi & more");
    let named = ui.text(WidgetKind::Toggle, "On");
    ui.set(named, PropertyId::AccessibleLabel, "Sound");
    ui.window(&[shown, named]);
    ui.listen(shown, EventKind::Change);
    ui.settle();
    // SAFETY: the class is that of the interface.
    let automation: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }.unwrap();
    let find = |node| {
        // SAFETY: calls of an interface that is there.
        unsafe {
            let element = automation.ElementFromHandle(ui.handle(node)).unwrap();
            let name = String::from_utf16_lossy(&element.CurrentName().unwrap());
            let kind = element.CurrentControlType().unwrap();
            (element, name, kind)
        }
    };
    let (element, name, kind) = find(shown);
    let expected = ("Wi-Fi & more", UIA_CheckBoxControlTypeId);
    assert_eq!((name.as_str(), kind), expected);
    assert_eq!(find(named).1, "Sound");
    // SAFETY: as above.
    unsafe {
        let toggle: IUIAutomationTogglePattern =
            element.GetCurrentPatternAs(UIA_TogglePatternId).unwrap();
        assert_eq!(toggle.CurrentToggleState().unwrap(), ToggleState_Off);
        toggle.Toggle().unwrap();
        assert_eq!(ui.events(1), [change(shown, true)]);
        assert_eq!(toggle.CurrentToggleState().unwrap(), ToggleState_On);
    }
    ui.set(named, PropertyId::AccessibleLabel, "");
    ui.settle();
    assert_eq!(find(named).1, "On");
}

#[test]
fn a_narrow_toggle_cuts_its_text_off_before_the_switch() {
    let ui = Ui::new();
    let long = "A setting with a name that has no room here";
    let [wide, narrow] = [(); 2].map(|()| ui.text(WidgetKind::Toggle, long));
    ui.length(wide, PropertyId::Width, 400.0);
    ui.length(narrow, PropertyId::Width, 150.0);
    let column = ui.app.create(WidgetKind::Column).unwrap();
    ui.set(column, PropertyId::Align, nativane_core::Align::Start);
    ui.app.append(column, wide).unwrap();
    ui.app.append(column, narrow).unwrap();
    ui.window(&[column]);
    ui.settle();
    move_the_pointer_away();
    assert_eq!(ui.observe(narrow).frame.width, 150.0);
    assert_eq!(switch(&ui, narrow), switch(&ui, wide));
}

#[test]
fn the_switch_is_drawn_and_shows_its_state() {
    let ui = Ui::new();
    let [off, on, disabled] = [(); 3].map(|()| ui.text(WidgetKind::Toggle, "Words"));
    ui.set(on, PropertyId::Checked, true);
    ui.set(disabled, PropertyId::Enabled, false);
    for node in [off, on, disabled] {
        ui.length(node, PropertyId::Width, 200.0);
    }
    let bare = ui.node(WidgetKind::Toggle, &[]);
    let row = ui.app.create(WidgetKind::Row).unwrap();
    ui.app.append(row, bare).unwrap();
    ui.window(&[off, on, disabled, row]);
    ui.settle();
    move_the_pointer_away();
    let pictures = [off, on, disabled].map(|node| switch(&ui, node));
    assert!(differing(&pictures[0], &pictures[1]) > 100);
    assert!(differing(&pictures[0], &pictures[2]) > 20);
    // Without a text it is as large as the switch with the room around it where
    // the focus is shown: 40 by 20, and 3 on each side.
    let size = ui.observe(bare).frame;
    assert_eq!((size.width, size.height), (46.0, 26.0));
    ui.set(off, PropertyId::Checked, true);
    ui.settle();
    assert_eq!(switch(&ui, off), pictures[1]);
}
