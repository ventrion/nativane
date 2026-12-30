//! Keyboard and mouse, and what a screen reader is told.

use std::cell::RefCell;
use std::rc::Rc;

use nativane_core::{Action, EventKind, NodeId, PropertyId, Value, WidgetKind};
use nativane_win32::windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use nativane_win32::windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomationElement6, IUIAutomationTogglePattern,
    IUIAutomationValuePattern, ToggleState_Off, ToggleState_On, UIA_ButtonControlTypeId,
    UIA_CheckBoxControlTypeId, UIA_EditControlTypeId, UIA_TextControlTypeId, UIA_TogglePatternId,
    UIA_ValuePatternId,
};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, VIRTUAL_KEY, VK_DOWN, VK_LEFT, VK_RETURN, VK_SHIFT, VK_SPACE, VK_TAB,
};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::windows::core::Interface;

use crate::support::{Ui, handled, send};
use crate::user::{bring_to_front, click, press};

fn clicks(ui: &Ui, buttons: &[NodeId]) -> Rc<RefCell<Vec<usize>>> {
    let clicks = Rc::new(RefCell::new(Vec::new()));
    for (index, button) in buttons.iter().enumerate() {
        let own = Rc::clone(&clicks);
        let handler = move |_: &_| own.borrow_mut().push(index);
        handled(ui.app.set_handler(*button, EventKind::Click, handler));
    }
    clicks
}

#[test]
fn keys_move_the_focus_and_press_buttons() {
    let ui = Ui::new();
    let buttons = ["One", "Two", "Three", "Four"].map(|text| ui.text(WidgetKind::Button, text));
    let [one, two, three, four] = buttons;
    ui.set(three, PropertyId::Enabled, false);
    let label = ui.text(WidgetKind::Label, "Not in the way");
    // The order is that of the tree, not that of creation.
    let (window, _) = ui.window(&[two, label, three, one, four]);
    let clicks = clicks(&ui, &buttons);
    ui.settle();
    bring_to_front(&ui, window);
    let steps: [(&[VIRTUAL_KEY], VIRTUAL_KEY, NodeId); 6] = [
        (&[], VK_TAB, two),
        (&[], VK_TAB, one),
        (&[], VK_TAB, four),
        (&[], VK_TAB, two),
        (&[VK_SHIFT], VK_TAB, four),
        (&[VK_SHIFT], VK_TAB, one),
    ];
    for (index, (held, key, target)) in steps.into_iter().enumerate() {
        press(held, key);
        ui.wait_for(&format!("step {index}"), || ui.is_focused(target));
    }
    press(&[], VK_SPACE);
    ui.wait_for("a click with Space", || *clicks.borrow() == [0]);
    press(&[], VK_RETURN);
    ui.wait_for("a click with Enter", || *clicks.borrow() == [0, 0]);
    click(ui.handle(two), 1);
    ui.wait_for("a click with the mouse", || *clicks.borrow() == [0, 0, 1]);
    assert!(ui.is_focused(two));

    // The arrow keys do the same, and pass over the disabled one.
    handled(ui.app.focus(one));
    ui.settle();
    press(&[], VK_DOWN);
    ui.wait_for("the next", || ui.is_focused(four));
    press(&[], VK_LEFT);
    ui.wait_for("the one before", || ui.is_focused(one));
    handled(ui.app.focus(two));
    ui.settle();

    // A control that goes leaves the focus to nobody, and Tab begins anew.
    ui.set(two, PropertyId::Visible, false);
    ui.settle();
    assert!(!buttons.iter().any(|button| ui.is_focused(*button)));
    press(&[], VK_TAB);
    ui.wait_for("the first one left", || ui.is_focused(one));
}

/// Windows takes the second of two fast clicks for a double click, which is a
/// click like any other for a button.
#[test]
fn every_fast_click_counts() {
    let ui = Ui::new();
    let button = ui.text(WidgetKind::Button, "Increment");
    let (window, _) = ui.window(&[button]);
    let clicks = clicks(&ui, &[button]);
    ui.settle();
    bring_to_front(&ui, window);
    // The terminal of the CI runner may still come to the front when a window of the test
    // before has gone. Windows then gives a click of that moment to nobody, which cannot be
    // told from one that is lost here if another follows at once. After a click that has
    // arrived, the window stays in front.
    click(ui.handle(button), 1);
    ui.wait_for("a click", || clicks.borrow().len() == 1);
    click(ui.handle(button), 2);
    ui.wait_for("two more", || clicks.borrow().len() == 3);
    click(ui.handle(button), 5);
    ui.wait_for("five more", || clicks.borrow().len() == 8);
    ui.settle();
    assert_eq!(clicks.borrow().len(), 8);
    // The button with the focus is still marked as the one that Enter presses.
    assert!(ui.is_focused(button));
    let style = send(ui.handle(button), wm::WM_GETDLGCODE, 0, 0);
    assert_ne!(style & wm::DLGC_DEFPUSHBUTTON as isize, 0);
}

/// The picture of a button tells whether it has the focus.
#[test]
fn the_focus_is_shown() {
    let ui = Ui::new();
    let [one, two] = ["Same", "Same"].map(|text| ui.text(WidgetKind::Button, text));
    let (window, _) = ui.window(&[one, two]);
    ui.settle();
    bring_to_front(&ui, window);
    ui.wait_for("the same look", || ui.picture(one) == ui.picture(two));
    press(&[], VK_TAB);
    ui.wait_for("the focus", || ui.is_focused(one));
    // The controls fade from one look into the other.
    ui.wait_for("a difference", || ui.picture(one) != ui.picture(two));
}

/// The inspection does not need the window to be in front, and a click leaves the
/// focus where it is.
#[test]
fn actions_work_in_a_window_behind() {
    let ui = Ui::new();
    let buttons = ["One", "Two"].map(|text| ui.text(WidgetKind::Button, text));
    let (_, _) = ui.window(&buttons);
    let clicks = clicks(&ui, &buttons);
    ui.settle();
    let front = ui.text(WidgetKind::Label, "In front");
    ui.window(&[front]);
    ui.settle();
    ui.app.perform(buttons[0], &Action::Focus).unwrap();
    ui.settle();
    assert!(ui.is_focused(buttons[0]));
    for _ in 0..3 {
        ui.app.perform(buttons[1], &Action::Click).unwrap();
        ui.settle();
    }
    assert_eq!(*clicks.borrow(), [1, 1, 1]);
    assert!(ui.is_focused(buttons[0]) && !ui.is_focused(buttons[1]));
}

/// The same with the other kinds: nothing comes to the front, and the focus stays.
#[test]
fn actions_leave_the_focus_and_the_front_alone() {
    let ui = Ui::new();
    let input = ui.node(WidgetKind::TextInput, &[(PropertyId::Value, "a".into())]);
    let checkbox = ui.text(WidgetKind::Checkbox, "Check");
    let button = ui.text(WidgetKind::Button, "Button");
    ui.window(&[input, checkbox, button]);
    for kind in [EventKind::Change, EventKind::Submit] {
        ui.listen(input, kind);
    }
    ui.listen(checkbox, EventKind::Change);
    handled(ui.app.focus(button));
    ui.settle();
    let front = ui.text(WidgetKind::Button, "In front");
    let (front_window, _) = ui.window(&[front]);
    ui.settle();
    bring_to_front(&ui, front_window);
    handled(ui.app.focus(front));
    ui.settle();
    let act = |node, action| {
        ui.app.perform(node, &action).unwrap();
        ui.settle();
        // SAFETY: take nothing.
        let (focus, window) = unsafe { (GetFocus(), wm::GetForegroundWindow()) };
        assert_eq!(focus, ui.handle(front));
        assert_eq!(window, ui.handle(front_window));
    };
    act(input, Action::SetValue("b".into()));
    act(input, Action::Submit);
    act(checkbox, Action::Toggle);
    act(checkbox, Action::Click);
    let change = |node, value: Value| (node, EventKind::Change, Some(value));
    let expected = [
        change(input, "b".into()),
        (input, EventKind::Submit, None),
        change(checkbox, true.into()),
        change(checkbox, false.into()),
    ];
    assert_eq!(ui.take_events(), expected);
    assert!(ui.is_focused(button));
    act(input, Action::Focus);
    assert!(ui.is_focused(input) && ui.is_focused(front));
}

/// The focus is where it was when the user comes back to a window.
#[test]
fn a_window_remembers_its_focus() {
    let ui = Ui::new();
    let [one, two] = ["One", "Two"].map(|text| ui.text(WidgetKind::Button, text));
    let (first, _) = ui.window(&[one, two]);
    ui.settle();
    handled(ui.app.focus(two));
    ui.settle();
    assert!(ui.is_focused(two));
    // SAFETY: takes nothing.
    assert_eq!(unsafe { GetFocus() }, ui.handle(two));
    let other = ui.text(WidgetKind::Button, "Other");
    ui.window(&[other]);
    ui.settle();
    handled(ui.app.focus(other));
    ui.settle();
    assert!(ui.is_focused(two) && ui.is_focused(other));
    // SAFETY: takes a handle.
    let _ = unsafe { wm::BringWindowToTop(ui.handle(first)) };
    ui.settle();
    // SAFETY: takes nothing.
    assert_eq!(unsafe { GetFocus() }, ui.handle(two));
}

/// What a screen reader is told of the controls that the user edits, and what it can
/// do with them.
#[test]
fn ui_automation_knows_and_operates_the_controls() {
    let ui = Ui::new();
    let input = ui.node(
        WidgetKind::TextInput,
        &[
            (PropertyId::Value, "Ada".into()),
            (PropertyId::AccessibleLabel, "Name".into()),
        ],
    );
    let checkbox = ui.text(WidgetKind::Checkbox, "Terms & conditions");
    let host = ui.app.create(WidgetKind::NativeHost).unwrap();
    ui.set(host, PropertyId::AccessibleLabel, "Preview");
    ui.window(&[input, checkbox, host]);
    ui.listen(input, EventKind::Change);
    ui.listen(checkbox, EventKind::Change);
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
    let (element, name, kind) = find(input);
    assert_eq!((name.as_str(), kind), ("Name", UIA_EditControlTypeId));
    // SAFETY: as above.
    unsafe {
        let value: IUIAutomationValuePattern =
            element.GetCurrentPatternAs(UIA_ValuePatternId).unwrap();
        assert_eq!(
            String::from_utf16_lossy(&value.CurrentValue().unwrap()),
            "Ada"
        );
        value.SetValue(&"Grace".into()).unwrap();
    }
    let changed = (input, EventKind::Change, Some("Grace".into()));
    assert_eq!(ui.events(1), [changed]);
    let (element, name, kind) = find(checkbox);
    let expected = ("Terms & conditions", UIA_CheckBoxControlTypeId);
    assert_eq!((name.as_str(), kind), expected);
    // SAFETY: as above.
    unsafe {
        let toggle: IUIAutomationTogglePattern =
            element.GetCurrentPatternAs(UIA_TogglePatternId).unwrap();
        assert_eq!(toggle.CurrentToggleState().unwrap(), ToggleState_Off);
        toggle.Toggle().unwrap();
        let changed = (checkbox, EventKind::Change, Some(true.into()));
        assert_eq!(ui.events(1), [changed]);
        assert_eq!(toggle.CurrentToggleState().unwrap(), ToggleState_On);
    }
    assert_eq!(find(host).1, "Preview");
}

#[test]
fn ui_automation_has_the_names() {
    let ui = Ui::new();
    let label = ui.text(WidgetKind::Label, "Plain & simple");
    let button = ui.text(WidgetKind::Button, "Save & close");
    let named = ui.text(WidgetKind::Button, "X");
    ui.set(named, PropertyId::AccessibleLabel, "Remove");
    ui.set(named, PropertyId::AccessibleDescription, "Cannot be undone");
    let disabled = ui.text(WidgetKind::Label, "Disabled");
    ui.set(disabled, PropertyId::Enabled, false);
    let (window, _) = ui.window(&[label, button, named, disabled]);
    ui.set(window, PropertyId::Title, "The title");
    ui.settle();
    // SAFETY: the class is that of the interface.
    let automation: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }.unwrap();
    let seen = |node| {
        // SAFETY: calls of an interface that is there.
        unsafe {
            let element = automation.ElementFromHandle(ui.handle(node)).unwrap();
            let name = String::from_utf16_lossy(&element.CurrentName().unwrap());
            let kind = element.CurrentControlType().unwrap();
            (name, kind)
        }
    };
    assert_eq!(
        seen(label),
        ("Plain & simple".into(), UIA_TextControlTypeId)
    );
    assert_eq!(
        seen(button),
        ("Save & close".into(), UIA_ButtonControlTypeId)
    );
    assert_eq!(seen(named), ("Remove".into(), UIA_ButtonControlTypeId));
    assert_eq!(seen(disabled), ("Disabled".into(), UIA_TextControlTypeId));
    assert_eq!(seen(window).0, "The title");
    // SAFETY: calls of an interface that is there.
    let description = unsafe {
        let element = automation.ElementFromHandle(ui.handle(named)).unwrap();
        let element: IUIAutomationElement6 = element.cast().unwrap();
        String::from_utf16_lossy(&element.CurrentFullDescription().unwrap())
    };
    assert_eq!(description, "Cannot be undone");
    ui.set(named, PropertyId::AccessibleLabel, "");
    ui.set(window, PropertyId::AccessibleLabel, "Another name");
    ui.settle();
    assert_eq!(seen(named).0, "X");
    assert_eq!(seen(window).0, "Another name");
    // The text itself is unchanged for the user.
    assert_eq!(send(ui.handle(button), wm::WM_GETTEXTLENGTH, 0, 0), 13);
}
