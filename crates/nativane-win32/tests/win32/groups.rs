//! Columns, Rows and Grids with a name, which are groups for screen readers: with UI
//! Automation and with MSAA, which some of them use for the controls of Windows.

use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nativane_core::{Action, Align, NodeId, Observed, PropertyId, UsageError, WidgetKind};
use nativane_win32::windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use nativane_win32::windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    IDispatch,
};
use nativane_win32::windows::Win32::System::Variant::{VARIANT, VT_DISPATCH};
use nativane_win32::windows::Win32::UI::Accessibility::{
    AccessibleChildren, AccessibleObjectFromWindow, CUIAutomation8, IAccessible, IUIAutomation,
    IUIAutomationElement, IUIAutomationElement6, IUIAutomationFocusChangedEventHandler,
    IUIAutomationFocusChangedEventHandler_Impl, ROLE_SYSTEM_GROUPING, ROLE_SYSTEM_WINDOW,
    TreeScope_Children, UIA_GroupControlTypeId, UIA_MenuBarControlTypeId,
    UIA_ScrollBarControlTypeId, UIA_TitleBarControlTypeId, WindowFromAccessibleObject,
};
use nativane_win32::windows::Win32::UI::Controls::EM_CANUNDO;
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{VK_SHIFT, VK_TAB};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::windows::core::{BOOL, HRESULT, Interface, Ref, Result};
use nativane_win32::{attach, control};
use windows_core::implement;

use crate::common::list::scene as list_scene;
use crate::common::radio::radio_group;
use crate::common::scrolling::{list as buttons_in_view, px, window_of};
use crate::common::select::{open, select as select_of};
use crate::common::tabs::tabs;
use crate::support::{Ui, content, handled, insert, outer, select, selection};
use crate::user::{bring_to_front, move_the_pointer_away, press, turn_wheel_over};

// --------------------------------------------------- what a screen reader finds -----

pub fn automation() -> IUIAutomation {
    // SAFETY: the class is that of the interface, and the backend has started COM here.
    unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }.unwrap()
}

pub fn element(window: HWND) -> IUIAutomationElement {
    // SAFETY: a window that is there.
    unsafe { automation().ElementFromHandle(window) }.unwrap()
}

pub fn name(element: &IUIAutomationElement) -> String {
    // SAFETY: a call of an interface that is there.
    String::from_utf16_lossy(&unsafe { element.CurrentName() }.unwrap())
}

/// Whether a window of this class has controls in it. What is in a control of Windows is
/// its own affair, and not the same in both ways.
fn has_controls(class: &str) -> bool {
    class.starts_with("Nativane.")
}

/// The name of an element with what is in it, as in `Address(Street Find)`. What Windows
/// adds to a window itself is left out. The ways back are those that lead there.
fn outline(element: &IUIAutomationElement) -> String {
    let (automation, mut inside) = (automation(), Vec::new());
    // SAFETY: a call of an interface that is there.
    let class = String::from_utf16_lossy(&unsafe { element.CurrentClassName() }.unwrap());
    if !has_controls(&class) {
        return name(element);
    }
    // SAFETY: calls of interfaces that are there.
    unsafe {
        let same = |one: &IUIAutomationElement, other: &IUIAutomationElement| {
            automation.CompareElements(one, other).unwrap().as_bool()
        };
        let walker = automation.ControlViewWalker().unwrap();
        let mut next = walker.GetFirstChildElement(element).ok();
        let mut before: Option<IUIAutomationElement> = None;
        while let Some(child) = next {
            assert!(same(&walker.GetParentElement(&child).unwrap(), element));
            if let Some(before) = &before {
                let back = walker.GetPreviousSiblingElement(&child).unwrap();
                assert!(same(&back, before));
            }
            let own = [
                UIA_TitleBarControlTypeId,
                UIA_ScrollBarControlTypeId,
                UIA_MenuBarControlTypeId,
            ];
            if !own.contains(&child.CurrentControlType().unwrap()) {
                inside.push(outline(&child));
            }
            next = walker.GetNextSiblingElement(&child).ok();
            before = Some(child);
        }
    }
    with_inside(name(element), &inside)
}

fn with_inside(name: String, inside: &[String]) -> String {
    match inside.is_empty() {
        true => name,
        false => format!("{name}({})", inside.join(" ")),
    }
}

/// What is in a window, for MSAA.
pub fn object(window: HWND) -> IAccessible {
    let mut found = std::ptr::null_mut();
    // SAFETY: the call writes an interface of the type that it is asked for, which is ours.
    unsafe {
        let what = wm::OBJID_CLIENT.0 as u32;
        AccessibleObjectFromWindow(window, what, &IAccessible::IID, &mut found).unwrap();
        IAccessible::from_raw(found)
    }
}

fn itself() -> VARIANT {
    VARIANT::from(wm::CHILDID_SELF as i32)
}

fn name_of(object: &IAccessible) -> String {
    // SAFETY: a call of an interface that is there.
    let name = unsafe { object.get_accName(&itself()) }.unwrap_or_default();
    String::from_utf16_lossy(&name)
}

fn number(number: Result<VARIANT>) -> u32 {
    i32::try_from(&number.unwrap()).unwrap() as u32
}

fn role_of(object: &IAccessible) -> u32 {
    // SAFETY: as above.
    number(unsafe { object.get_accRole(&itself()) })
}

fn window_of_object(object: &IAccessible) -> HWND {
    let mut window = HWND::default();
    // SAFETY: the window is there for the call to write into.
    unsafe { WindowFromAccessibleObject(object, Some(&mut window)) }.unwrap();
    window
}

/// The same as [`outline`] with MSAA, of the windows that are shown.
fn outline_by_msaa(window: HWND) -> String {
    let object = object(window);
    if !has_controls(&class_of(window)) {
        return name_of(&object);
    }
    let mut inside = Vec::new();
    // SAFETY: calls of interfaces that are there, with a list for the answer.
    unsafe {
        let count = object.accChildCount().unwrap_or(0);
        let (mut children, mut got) = (vec![VARIANT::default(); count.max(0) as usize], 0);
        if count > 0 {
            AccessibleChildren(&object, 0, &mut children, &mut got).unwrap();
        }
        for child in &children[..got as usize] {
            if child.vt() != VT_DISPATCH {
                continue;
            }
            let child: IAccessible = IDispatch::try_from(child).unwrap().cast().unwrap();
            if role_of(&child) == ROLE_SYSTEM_WINDOW {
                let window = window_of_object(&child);
                if wm::IsWindowVisible(window).as_bool() {
                    inside.push(outline_by_msaa(window));
                }
            }
        }
    }
    with_inside(name_of(&object), &inside)
}

/// What a screen reader finds in a window, which is the same in both ways.
#[track_caller]
pub fn heard(ui: &Ui, window: NodeId) -> String {
    let window = ui.handle(window);
    let found = outline(&element(window));
    assert_eq!(outline_by_msaa(window), found);
    found
}

/// The names of the groups around a control, from the inside out, which are the same in
/// both ways.
#[track_caller]
fn groups_around(control: HWND) -> Vec<String> {
    let (mut found, mut by_msaa) = (Vec::new(), Vec::new());
    // SAFETY: calls of interfaces that are there.
    unsafe {
        let walker = automation().ControlViewWalker().unwrap();
        let mut at = walker.GetParentElement(&element(control)).ok();
        while let Some(now) = at {
            if now.CurrentControlType().unwrap() == UIA_GroupControlTypeId {
                found.push(name(&now));
            }
            at = walker.GetParentElement(&now).ok();
        }
        let mut at = object(control).accParent().ok();
        while let Some(now) = at {
            let now: IAccessible = now.cast().unwrap();
            if role_of(&now) == ROLE_SYSTEM_GROUPING {
                by_msaa.push(name_of(&now));
            }
            at = now.accParent().ok();
        }
    }
    assert_eq!(by_msaa, found);
    found
}

pub fn class_of(window: HWND) -> String {
    let mut class = [0; 80];
    // SAFETY: the slice is there for the call to write into.
    let length = unsafe { wm::GetClassNameW(window, &mut class) } as usize;
    String::from_utf16_lossy(&class[..length])
}

/// The windows in another one that are there for groups.
pub fn group_windows(window: HWND) -> Vec<HWND> {
    unsafe extern "system" fn note(window: HWND, found: LPARAM) -> BOOL {
        if class_of(window) == "Nativane.Group" {
            // SAFETY: the list is that of the call below, and nobody else uses it meanwhile.
            unsafe { (*(found.0 as *mut Vec<HWND>)).push(window) };
        }
        true.into()
    }
    let mut found: Vec<HWND> = Vec::new();
    // SAFETY: the list lives until the call returns.
    let _ =
        unsafe { wm::EnumChildWindows(Some(window), Some(note), LPARAM(&raw mut found as isize)) };
    found
}

pub fn parent(window: HWND) -> HWND {
    // SAFETY: takes a handle.
    unsafe { wm::GetAncestor(window, wm::GA_PARENT) }
}

pub fn group(ui: &Ui, kind: WidgetKind, name: &str, children: &[NodeId]) -> NodeId {
    let group = ui.node(kind, &[(PropertyId::AccessibleLabel, name.into())]);
    for child in children {
        handled(ui.app.append(group, *child));
    }
    group
}

pub fn buttons<const N: usize>(ui: &Ui, names: [&str; N]) -> [NodeId; N] {
    names.map(|name| ui.text(WidgetKind::Button, name))
}

// ------------------------------------------------------------------ the tests -----

#[test]
fn a_container_with_a_name_is_a_group_once_somebody_asks() {
    let ui = Ui::new();
    let [one, two, three, four, five] = buttons(&ui, ["one", "two", "three", "four", "five"]);
    let inner = group(&ui, WidgetKind::Grid, "Inner", &[two]);
    let plain = group(&ui, WidgetKind::Row, "", &[inner, three]);
    let outer = group(&ui, WidgetKind::Column, "Outer", &[one, plain]);
    let row = group(&ui, WidgetKind::Row, "Row", &[five]);
    let (window, _) = ui.window(&[outer, four, row]);
    ui.set(window, PropertyId::Title, "All");
    ui.settle();
    let top = ui.handle(window);
    // Until then there are only the controls.
    assert_eq!(group_windows(top), []);
    assert_eq!(parent(ui.handle(two)), top);
    let expected = "All(Outer(one Inner(two) three) four Row(five))";
    // Also the first answer is right.
    assert_eq!(heard(&ui, window), expected);
    assert_eq!(group_windows(top).len(), 3);
    assert_eq!(groups_around(ui.handle(two)), ["Inner", "Outer"]);
    assert_eq!(groups_around(ui.handle(three)), ["Outer"]);
    assert_eq!(groups_around(ui.handle(four)), Vec::<String>::new());
    // What is made from now on has its groups at once.
    let [six, seven] = buttons(&ui, ["six", "seven"]);
    handled(ui.app.insert(outer, six, 0));
    let other = group(&ui, WidgetKind::Column, "Other", &[seven]);
    let (second, _) = ui.window(&[other]);
    ui.set(second, PropertyId::Title, "Second");
    ui.settle();
    let expected = "All(Outer(six one Inner(two) three) four Row(five))";
    assert_eq!(heard(&ui, window), expected);
    assert_eq!(heard(&ui, second), "Second(Other(seven))");
}

#[test]
fn a_control_that_is_asked_first_is_in_its_group() {
    let kinds = [
        WidgetKind::Button,
        WidgetKind::Checkbox,
        WidgetKind::Toggle,
        WidgetKind::TextInput,
        WidgetKind::TextArea,
        WidgetKind::Select,
        WidgetKind::Slider,
        WidgetKind::Table,
        WidgetKind::Tabs,
        WidgetKind::List,
        WidgetKind::ScrollView,
        WidgetKind::NativeHost,
    ];
    for kind in kinds {
        let ui = Ui::new();
        let node = ui.node(kind, &[]);
        let group = group(&ui, WidgetKind::Column, "Group", &[node]);
        let _window = ui.window(&[group]);
        ui.settle();
        assert_eq!(groups_around(ui.handle(node)), ["Group"], "{kind:?}");
    }
}

#[test]
fn without_a_name_nobody_sees_a_container() {
    let ui = Ui::new();
    let [one, two] = buttons(&ui, ["one", "two"]);
    let inner = group(&ui, WidgetKind::Row, "", &[two]);
    let (window, _) = ui.window(&[one, inner]);
    ui.set(window, PropertyId::Title, "All");
    ui.settle();
    let top = ui.handle(window);
    assert_eq!(heard(&ui, window), "All(one two)");
    assert_eq!(group_windows(top), []);
    assert_eq!([one, two].map(|node| parent(ui.handle(node))), [top; 2]);
}

/// The errors that a tool gets which still holds something.
fn errors(element: &IUIAutomationElement, object: &IAccessible) -> [Option<HRESULT>; 8] {
    fn error<T>(result: Result<T>) -> Option<HRESULT> {
        result.err().map(|error| error.code())
    }
    // SAFETY: calls of interfaces that are there.
    unsafe {
        let automation = automation();
        let everything = automation.CreateTrueCondition().unwrap();
        let request = automation.CreateCacheRequest().unwrap();
        [
            error(element.CurrentName()),
            error(element.CurrentControlType()),
            error(element.FindFirst(TreeScope_Children, &everything)),
            error(element.BuildUpdatedCache(&request)),
            error(object.get_accName(&itself())),
            error(object.get_accRole(&itself())),
            error(object.accChildCount()),
            error(object.accParent()),
        ]
    }
}

/// Whether what a tool holds is gone for it, as a control of Windows that is destroyed.
#[track_caller]
fn assert_gone(ui: &Ui, element: &IUIAutomationElement, object: &IAccessible) {
    let [button] = buttons(ui, ["for a while"]);
    let (_window, _) = ui.window(&[button]);
    ui.settle();
    let handle = ui.handle(button);
    let (by_automation, by_msaa) = (self::element(handle), self::object(handle));
    ui.app.destroy(button).unwrap();
    ui.settle();
    let found = errors(element, object);
    assert_eq!(found, errors(&by_automation, &by_msaa));
    // UI Automation has nothing left to say, and MSAA refuses.
    // SAFETY: a call of an interface that is there.
    assert!(unsafe { element.CurrentName() }.is_err() || name(element).is_empty());
    let [.., name, _, _, around] = found;
    assert!(name.is_some() && around.is_some(), "{found:?}");
}

#[test]
fn the_name_of_a_group_comes_changes_and_goes() {
    let ui = Ui::new();
    let [one, two] = buttons(&ui, ["one", "two"]);
    let title = ui.text(WidgetKind::Label, "From the label");
    let column = group(&ui, WidgetKind::Column, "", &[one]);
    let (window, _) = ui.window(&[title, column, two]);
    ui.set(window, PropertyId::Title, "All");
    ui.settle();
    assert_eq!(heard(&ui, window), "All(From the label one two)");
    let first = ui.handle(one);

    ui.set(title, PropertyId::Names, column);
    ui.settle();
    let expected = "All(From the label From the label(one) two)";
    assert_eq!(heard(&ui, window), expected);
    let held = group_windows(ui.handle(window))[0];
    ui.set(title, PropertyId::Text, "Another");
    ui.settle();
    assert_eq!(heard(&ui, window), "All(Another Another(one) two)");
    ui.set(column, PropertyId::AccessibleLabel, "Its own");
    ui.set(column, PropertyId::AccessibleDescription, "More about it");
    ui.settle();
    assert_eq!(heard(&ui, window), "All(Another Its own(one) two)");
    // It was the same group all the time.
    assert_eq!(group_windows(ui.handle(window)), [held]);
    let (by_automation, by_msaa) = (element(held), object(held));
    // SAFETY: calls of interfaces that are there.
    unsafe {
        let more: IUIAutomationElement6 = by_automation.cast().unwrap();
        let text = String::from_utf16_lossy(&more.CurrentFullDescription().unwrap());
        assert_eq!(text, "More about it");
        let text = String::from_utf16_lossy(&by_msaa.get_accDescription(&itself()).unwrap());
        assert_eq!(text, "More about it");
    }

    // A description alone makes a group, too.
    ui.app.destroy(title).unwrap();
    ui.set(column, PropertyId::AccessibleLabel, "");
    ui.settle();
    assert_eq!(heard(&ui, window), "All((one) two)");
    assert_eq!(name(&by_automation), "");
    ui.set(column, PropertyId::AccessibleDescription, "");
    ui.settle();
    assert_eq!(heard(&ui, window), "All(one two)");
    assert_gone(&ui, &by_automation, &by_msaa);
    // The control is the one that it was.
    assert_eq!(ui.handle(one), first);

    // And a container that is destroyed with all in it.
    ui.set(column, PropertyId::AccessibleLabel, "Again");
    ui.settle();
    assert_eq!(heard(&ui, window), "All(Again(one) two)");
    let held = group_windows(ui.handle(window))[0];
    let (by_automation, by_msaa) = (element(held), object(held));
    ui.app.destroy(column).unwrap();
    ui.settle();
    assert_eq!(heard(&ui, window), "All(two)");
    assert_gone(&ui, &by_automation, &by_msaa);
}

#[test]
fn a_hidden_group_is_not_there_and_a_disabled_one_says_so() {
    let ui = Ui::new();
    let many = buttons_in_view(&ui, 20);
    handled(ui.app.detach(many.view));
    let [one, two] = buttons(&ui, ["one", "two"]);
    ui.length(many.view, PropertyId::Height, 120.0);
    let column = group(&ui, WidgetKind::Column, "Group", &[one, many.view]);
    let inner = group(&ui, WidgetKind::Column, "Inner", &[two]);
    let (window, _) = ui.window(&[column, inner]);
    ui.settle();
    bring_to_front(&ui, window);
    assert!(heard(&ui, window).contains("Inner(two)"));
    let windows = group_windows(ui.handle(window));
    let state = |place: usize| {
        // SAFETY: calls of interfaces that are there.
        unsafe {
            let is_enabled = element(windows[place])
                .CurrentIsEnabled()
                .unwrap()
                .as_bool();
            let state = number(object(windows[place]).get_accState(&itself()));
            // `STATE_SYSTEM_UNAVAILABLE`.
            assert_eq!(state & 1 == 0, is_enabled);
            is_enabled
        }
    };
    assert_eq!([0, 1].map(state), [true; 2]);
    ui.set(column, PropertyId::Enabled, false);
    ui.settle();
    assert_eq!([0, 1].map(state), [false, true]);
    // What scrolls in it does so all the same.
    turn_wheel_over(ui.handle(many.view));
    let first = many.buttons[0];
    ui.wait_for("it scrolls", || ui.observe(first).window_frame.y < 0.0);
    move_the_pointer_away();
    ui.set(column, PropertyId::Enabled, true);
    ui.settle();
    assert_eq!([0, 1].map(state), [true; 2]);

    ui.set(inner, PropertyId::Visible, false);
    ui.settle();
    assert!(!heard(&ui, window).contains("Inner"));
    ui.set(inner, PropertyId::Visible, true);
    ui.settle();
    assert!(heard(&ui, window).contains("Inner(two)"));
}

/// What the user sees of a window and where everything is in it.
pub fn seen(ui: &Ui, window: NodeId, nodes: &[NodeId]) -> (Vec<Observed>, Vec<Vec<[u8; 3]>>) {
    ui.settle();
    let places = nodes.iter().map(|node| ui.observe(*node)).collect();
    (places, ui.picture(window))
}

/// Has a screen reader come, which is not to change what the user sees.
#[track_caller]
pub fn assert_looks_the_same(ui: &Ui, window: NodeId, nodes: &[NodeId]) {
    let before = seen(ui, window, nodes);
    assert_eq!(group_windows(ui.handle(window)), []);
    heard(ui, window);
    assert_ne!(group_windows(ui.handle(window)), []);
    let after = seen(ui, window, nodes);
    assert_eq!(after.0, before.0);
    assert!(after.1 == before.1, "it looks different");
}

fn middle(area: RECT) -> POINT {
    POINT {
        x: i32::midpoint(area.left, area.right),
        y: i32::midpoint(area.top, area.bottom),
    }
}

#[test]
fn a_group_is_where_its_container_is_and_changes_nothing_that_is_seen() {
    let ui = Ui::new();
    let [one, off] = buttons(&ui, ["one", "off"]);
    ui.set(off, PropertyId::Enabled, false);
    let label = ui.text(WidgetKind::Label, "Some words");
    let field = ui.node(WidgetKind::TextInput, &[(PropertyId::Value, "text".into())]);
    ui.set(field, PropertyId::AccessibleLabel, "Field");
    let check = ui.text(WidgetKind::Checkbox, "Check");
    let toggle = ui.text(WidgetKind::Toggle, "Toggle");
    let slider = ui.node(WidgetKind::Slider, &[]);
    let options = ["Small", "Large"];
    let radios = radio_group(&ui, &options, "Large");
    let choice = select_of(&ui, &options, "Small");
    let (pages, _) = tabs(&ui, &["First", "Second"]);
    let host = ui.node(WidgetKind::NativeHost, &[]);
    let style = wm::WS_BORDER;
    let hosted = control("Static", "Hosted", style, 80.0, 30.0).unwrap();
    handled(attach(&ui.app, host, hosted));
    let inner = group(
        &ui,
        WidgetKind::Column,
        "Inner",
        &[slider, radios, choice, pages, host],
    );
    ui.set(
        inner,
        PropertyId::Padding,
        nativane_core::Insets::uniform(7.0).unwrap(),
    );
    let all = [one, off, label, field, check, toggle, inner];
    let outer_group = group(&ui, WidgetKind::Column, "Outer", &all);
    ui.set(outer_group, PropertyId::Gap, 5.0);
    let (window, _) = ui.window(&[outer_group]);
    ui.set(window, PropertyId::Title, "All");
    let nodes = [
        one,
        off,
        label,
        field,
        check,
        toggle,
        slider,
        radios,
        choice,
        pages,
        host,
        inner,
        outer_group,
    ];
    assert_looks_the_same(&ui, window, &nodes);

    let windows = group_windows(ui.handle(window));
    let corner = outer(ui.handle(one));
    let first = ui.observe(one).window_frame;
    for (group, node) in windows.iter().zip([outer_group, inner]) {
        let frame = ui.observe(node).window_frame;
        let place = RECT {
            left: corner.left + (frame.x - first.x) as i32,
            top: corner.top + (frame.y - first.y) as i32,
            right: corner.left + (frame.x - first.x + frame.width) as i32,
            bottom: corner.top + (frame.y - first.y + frame.height) as i32,
        };
        // SAFETY: a call of an interface that is there.
        let said = unsafe { element(*group).CurrentBoundingRectangle() }.unwrap();
        assert_eq!(said, place);
    }
    bring_to_front(&ui, window);
    let at = |place: POINT| {
        // SAFETY: as above.
        unsafe { automation().ElementFromPoint(place) }.unwrap()
    };
    for (node, text) in [(one, "one"), (check, "Check"), (field, "Field")] {
        let found = at(middle(outer(ui.handle(node))));
        // SAFETY: as above.
        let window = unsafe { found.CurrentNativeWindowHandle() }.unwrap();
        assert_eq!((window, name(&found).as_str()), (ui.handle(node), text));
    }
    // Between the controls is what was there before, as it is that which is seen there.
    let edge = outer(windows[1]);
    let found = at(POINT {
        x: edge.left + 2,
        y: edge.top + 2,
    });
    assert_eq!(name(&found), "All");
}

#[test]
fn what_sticks_out_of_a_group_is_still_seen() {
    let ui = Ui::new();
    let [one, two, beside] = buttons(&ui, ["one", "two", "beside"]);
    let small = group(&ui, WidgetKind::Row, "Small", &[one, two]);
    for button in [one, two] {
        ui.set(button, PropertyId::Shrink, 0.0);
    }
    ui.length(small, PropertyId::Width, 100.0);
    ui.length(small, PropertyId::Height, 12.0);
    let (window, _) = ui.window(&[small, beside]);
    ui.length(window, PropertyId::Width, 300.0);
    ui.length(window, PropertyId::Height, 120.0);
    assert_looks_the_same(&ui, window, &[one, two, small, beside]);
    ui.length(small, PropertyId::Width, 200.0);
    ui.length(small, PropertyId::Height, 40.0);
    let (_, later) = seen(&ui, window, &[]);
    ui.set(small, PropertyId::AccessibleLabel, "");
    let (_, plain) = seen(&ui, window, &[]);
    assert!(later == plain, "it looks different");
}

#[test]
fn a_group_in_a_view_scrolls_with_it() {
    let ui = Ui::new();
    // Farther than Windows can count.
    let many = buttons_in_view(&ui, 1_000);
    let rest: Vec<_> = many.buttons[900..].to_vec();
    let inner = group(&ui, WidgetKind::Column, "Inner", &[]);
    ui.set(inner, PropertyId::Align, Align::Stretch);
    for button in &rest {
        handled(ui.app.append(inner, *button));
    }
    handled(ui.app.append(many.column, inner));
    ui.set(many.column, PropertyId::AccessibleLabel, "Lines");
    ui.settle();
    let places = [0, 3, 450, 899, 902, 960, 999, 2];
    let at = |place: usize| {
        let node = many.buttons[place];
        ui.app.perform(node, &Action::ScrollTo).unwrap();
        seen(&ui, many.window, &[node])
    };
    let before = places.map(at);
    // While the end is in view.
    at(999);
    let groups = || groups_around(ui.handle(many.buttons[999]));
    assert_eq!(groups(), ["Inner", "Lines"]);
    for (place, before) in places.into_iter().zip(before) {
        let now = at(place);
        assert_eq!(now.0, before.0, "{place}");
        assert!(now.1 == before.1, "it looks different at {place}");
    }
    at(999);
    assert_eq!(groups(), ["Inner", "Lines"]);
}

#[test]
fn rows_of_a_list_and_pages_have_groups() {
    let ui = Ui::new();
    let scene = list_scene(&ui, 1_000, 40.0, WidgetKind::Button, Align::Center);
    let (pages, all) = tabs(&ui, &["First", "Second"]);
    let column = ui.app.parent(all[1].input).unwrap().unwrap();
    ui.set(column, PropertyId::AccessibleLabel, "On a page");
    let (window, _) = ui.window(&[pages]);
    ui.settle();
    let name_row = |number: usize| {
        let row = scene.row(number).row;
        ui.set(
            row,
            PropertyId::AccessibleLabel,
            format!("Row {number}").as_str(),
        );
    };
    name_row(1);
    ui.settle();
    let around = |number: usize| groups_around(ui.handle(scene.row(number).check));
    assert_eq!(around(1), ["Row 1"]);
    assert_eq!(around(2), Vec::<String>::new());
    // One that is built and named while somebody listens, and then goes.
    scene.scroll_to(&ui, 500);
    name_row(500);
    ui.settle();
    assert_eq!(around(500), ["Row 500"]);
    let found = ui.picture(scene.list);
    scene.scroll_to(&ui, 0);
    scene.scroll_to(&ui, 500);
    assert_eq!(ui.picture(scene.list).len(), found.len());
    handled(ui.app.reset_records(scene.list, 10));
    ui.settle();

    assert!(!heard(&ui, window).contains("On a page"));
    ui.app
        .perform(pages, &Action::SetValue("Second".into()))
        .unwrap();
    ui.settle();
    let seen = heard(&ui, window);
    assert!(seen.contains("On a page(Some words Some words)"), "{seen}");
    assert_eq!(groups_around(ui.handle(all[1].input)), ["On a page"]);
}

#[test]
fn a_dialog_and_a_host_have_groups() {
    let ui = Ui::new();
    let (window, _) = ui.window(&buttons(&ui, ["below"]));
    let host = ui.node(WidgetKind::NativeHost, &[]);
    let hosted = control("Button", "hosted", wm::WS_TABSTOP, 80.0, 30.0).unwrap();
    handled(attach(&ui.app, host, hosted));
    let [inside] = buttons(&ui, ["inside"]);
    let group = group(&ui, WidgetKind::Column, "Group", &[host, inside]);
    let dialog = ui.node(WidgetKind::Dialog, &[(PropertyId::Title, "Dialog".into())]);
    handled(ui.app.append(dialog, group));
    ui.settle();
    handled(ui.app.open(dialog, window));
    ui.settle();
    assert_eq!(heard(&ui, dialog), "Dialog(Group((hosted) inside))");
    assert_eq!(groups_around(hosted), ["Group"]);
    // What the application has in it is still the same and can be used.
    assert_eq!(parent(hosted), ui.handle(host));
    ui.app.close(dialog).unwrap();
    ui.settle();
}

#[test]
fn controls_and_groups_move_from_one_to_another() {
    let ui = Ui::new();
    let field = ui.node(
        WidgetKind::TextInput,
        &[(PropertyId::AccessibleLabel, "field".into())],
    );
    let [one, two, three] = buttons(&ui, ["one", "two", "three"]);
    let first = group(&ui, WidgetKind::Column, "First", &[one, field]);
    let second = group(&ui, WidgetKind::Row, "Second", &[two]);
    let (window, column) = ui.window(&[first, second]);
    let (other, other_column) = ui.window(&[three]);
    for (window, title) in [(window, "All"), (other, "Other")] {
        ui.set(window, PropertyId::Title, title);
    }
    ui.settle();
    bring_to_front(&ui, window);
    ui.app.perform(field, &Action::Focus).unwrap();
    assert_eq!(heard(&ui, window), "All(First(one field) Second(two))");
    assert!(ui.is_focused(field));

    // With the focus.
    handled(ui.app.insert(second, field, 0));
    ui.settle();
    assert_eq!(heard(&ui, window), "All(First(one) Second(field two))");
    assert!(ui.is_focused(field));
    // A group into the other, and the order within one.
    handled(ui.app.insert(first, second, 0));
    ui.settle();
    assert_eq!(heard(&ui, window), "All(First(Second(field two) one))");
    assert!(ui.is_focused(field));
    handled(ui.app.insert(first, one, 0));
    ui.settle();
    assert_eq!(heard(&ui, window), "All(First(one Second(field two)))");
    // Out of one that goes, which the controls in it survive.
    handled(ui.app.insert(column, second, 0));
    handled(ui.app.insert(column, one, 0));
    ui.app.destroy(first).unwrap();
    ui.settle();
    assert_eq!(heard(&ui, window), "All(one Second(field two))");
    assert!(ui.is_focused(field));
    // Into another window, and into none.
    handled(ui.app.append(other_column, second));
    ui.settle();
    assert_eq!(heard(&ui, window), "All(one)");
    assert_eq!(heard(&ui, other), "Other(three Second(field two))");
    handled(ui.app.detach(second));
    ui.settle();
    assert_eq!(heard(&ui, other), "Other(three)");
    handled(ui.app.append(column, second));
    ui.settle();
    assert_eq!(heard(&ui, window), "All(one Second(field two))");
}

#[test]
fn the_user_goes_on_when_a_screen_reader_comes() {
    let ui = Ui::new();
    let [one, two, three] = buttons(&ui, ["one", "two", "three"]);
    let field = ui.node(WidgetKind::TextInput, &[]);
    let inner = group(&ui, WidgetKind::Column, "Inner", &[field, two]);
    let outer = group(&ui, WidgetKind::Column, "Outer", &[one, inner]);
    let (window, _) = ui.window(&[outer, three]);
    ui.settle();
    bring_to_front(&ui, window);
    ui.app.perform(field, &Action::Focus).unwrap();
    let control = ui.handle(field);
    insert(control, "some text");
    select(control, 5, 2);
    heard(&ui, window);
    assert!(ui.is_focused(field));
    assert_eq!(
        (content(control), selection(control)),
        ("some text".into(), (2, 5))
    );
    // It can be undone as before.
    assert_ne!(crate::support::send(control, EM_CANUNDO, 0, 0), 0);
    for next in [two, three, one, field, two] {
        press(&[], VK_TAB);
        ui.wait_for("the next", || ui.is_focused(next));
    }
    for next in [field, one, three, two] {
        press(&[VK_SHIFT], VK_TAB);
        ui.wait_for("the one before", || ui.is_focused(next));
    }
    // A group that loses its name under the focus.
    ui.set(inner, PropertyId::AccessibleLabel, "");
    ui.settle();
    assert!(ui.is_focused(two));
    // SAFETY: a call of an interface that is there.
    let focus = unsafe { automation().GetFocusedElement() }.unwrap();
    assert_eq!(name(&focus), "two");
}

#[test]
fn a_select_in_a_group_opens_its_list_where_it_is() {
    let ui = Ui::new();
    let choice = select_of(&ui, &["Small", "Large"], "Small");
    let group = group(&ui, WidgetKind::Column, "Group", &[choice]);
    let window = window_of(&ui, group);
    ui.set(
        group,
        PropertyId::Padding,
        nativane_core::Insets::uniform(20.0).unwrap(),
    );
    ui.settle();
    heard(&ui, window);
    bring_to_front(&ui, window);
    open(&ui, choice);
    let info = crate::common::select::info(ui.handle(choice));
    let (list, field) = (outer(info.hwndList), outer(ui.handle(choice)));
    assert!((list.left - field.left).abs() < 4, "{list:?} {field:?}");
    assert!((list.top - field.bottom).abs() < 4, "{list:?} {field:?}");
    ui.set(group, PropertyId::MinWidth, px(100.0));
    ui.settle();
}

#[implement(IUIAutomationFocusChangedEventHandler)]
struct Focuses(Arc<Mutex<Vec<isize>>>);

impl IUIAutomationFocusChangedEventHandler_Impl for Focuses_Impl {
    fn HandleFocusChangedEvent(&self, sender: Ref<IUIAutomationElement>) -> Result<()> {
        // SAFETY: a call of an interface that is there.
        let window = unsafe { sender.ok()?.CurrentNativeWindowHandle() }?;
        self.0.lock().unwrap().push(window.0 as isize);
        Ok(())
    }
}

#[test]
fn a_tool_is_told_of_the_focus_in_a_group() {
    let ui = Ui::new();
    let [one, two] = buttons(&ui, ["one", "two"]);
    let group = group(&ui, WidgetKind::Column, "Group", &[two]);
    let (window, _) = ui.window(&[one, group]);
    ui.settle();
    bring_to_front(&ui, window);
    ui.app.perform(one, &Action::Focus).unwrap();
    heard(&ui, window);
    let focuses = Arc::new(Mutex::new(Vec::new()));
    let (ready, is_ready) = channel::<()>();
    let (open, end) = channel::<()>();
    let handler = Focuses(Arc::clone(&focuses));
    let tool = std::thread::spawn(move || {
        // SAFETY: calls of interfaces that are there, on a thread of their own.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).unwrap();
            {
                let handler: IUIAutomationFocusChangedEventHandler = handler.into();
                let automation = automation();
                automation
                    .AddFocusChangedEventHandler(None, &handler)
                    .unwrap();
                ready.send(()).unwrap();
                // Until the test is over, or has failed.
                let _ = end.recv_timeout(Duration::from_secs(60));
                automation.RemoveAllEventHandlers().unwrap();
            }
            CoUninitialize();
        }
    });
    ui.wait_for("the tool listens", || is_ready.try_recv().is_ok());
    press(&[], VK_TAB);
    let control = ui.handle(two).0 as isize;
    ui.wait_for("the focus", || focuses.lock().unwrap().contains(&control));
    drop(open);
    ui.wait_for("the tool ends", || tool.is_finished());
    tool.join().unwrap();
}

#[test]
fn a_group_may_be_named_while_it_is_in_no_window() -> std::result::Result<(), UsageError> {
    let ui = Ui::new();
    let (window, column) = ui.window(&[]);
    ui.set(window, PropertyId::Title, "All");
    ui.settle();
    assert_eq!(heard(&ui, window), "All");
    let [one] = buttons(&ui, ["one"]);
    let group = group(&ui, WidgetKind::Column, "Group", &[one]);
    ui.settle();
    ui.app.append(column, group)?;
    ui.app.detach(one)?;
    ui.settle();
    // There is nothing to be seen of it.
    assert_eq!(heard(&ui, window), "All");
    ui.app.append(group, one)?;
    ui.settle();
    assert_eq!(heard(&ui, window), "All(Group(one))");
    Ok(())
}
