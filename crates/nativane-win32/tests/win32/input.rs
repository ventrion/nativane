//! Keyboard and mouse, and what a screen reader is told.

use std::cell::RefCell;
use std::rc::Rc;

use nativane_core::{Action, EventKind, NodeId, PropertyId, WidgetKind};
use nativane_win32::windows::Win32::Foundation::{HWND, POINT};
use nativane_win32::windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use nativane_win32::windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomationElement6, UIA_ButtonControlTypeId,
    UIA_TextControlTypeId,
};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEINPUT, SendInput, VIRTUAL_KEY, VK_DOWN, VK_F24,
    VK_LEFT, VK_RETURN, VK_SHIFT, VK_SPACE, VK_TAB,
};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::windows::core::Interface;

use crate::support::{Ui, handled, outer, send};

fn keyboard(key: VIRTUAL_KEY, is_up: bool) -> INPUT {
    let ki = KEYBDINPUT {
        wVk: key,
        dwFlags: if is_up {
            KEYEVENTF_KEYUP
        } else {
            Default::default()
        },
        ..Default::default()
    };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki },
    }
}

fn inject(inputs: &[INPUT]) {
    // SAFETY: the slice has as many as it says, each of this size.
    let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
    assert_eq!(
        sent as usize,
        inputs.len(),
        "another process holds the input"
    );
}

/// Presses and releases a key, with these held.
pub fn press(held: &[VIRTUAL_KEY], key: VIRTUAL_KEY) {
    let down = held.iter().map(|key| keyboard(*key, false));
    let up = held.iter().rev().map(|key| keyboard(*key, true));
    let own = [keyboard(key, false), keyboard(key, true)];
    inject(&down.chain(own).chain(up).collect::<Vec<_>>());
}

/// Clicks in the middle of a control, so many times, as fast as can be.
fn click(control: HWND, times: usize) {
    let place = outer(control);
    let (x, y) = (
        (place.left + place.right) / 2,
        (place.top + place.bottom) / 2,
    );
    // SAFETY: takes numbers.
    unsafe { wm::SetCursorPos(x, y) }.unwrap();
    // SAFETY: takes a point.
    let under = unsafe { wm::WindowFromPoint(POINT { x, y }) };
    assert_eq!(under, control, "something covers the control");
    let mouse = |flags| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let one = [mouse(MOUSEEVENTF_LEFTDOWN), mouse(MOUSEEVENTF_LEFTUP)];
    inject(
        &std::iter::repeat_n(one, times)
            .flatten()
            .collect::<Vec<_>>(),
    );
}

/// Real input goes to the window in front. Windows lets only a process come there
/// that has had the last input, so this one makes some. The window stays above
/// those of others, as a terminal of the CI runner comes to the front when it
/// likes, and would get the clicks.
pub fn bring_to_front(ui: &Ui, window: NodeId) {
    let handle = ui.handle(window);
    // Out of the way: a button below the pointer looks different.
    // SAFETY: takes numbers.
    unsafe { wm::SetCursorPos(0, 0) }.unwrap();
    press(&[], VK_F24);
    // SAFETY: takes a handle.
    let _ = unsafe { wm::SetForegroundWindow(handle) };
    let flags = wm::SWP_NOMOVE | wm::SWP_NOSIZE;
    // SAFETY: takes a handle and numbers.
    unsafe { wm::SetWindowPos(handle, Some(wm::HWND_TOPMOST), 0, 0, 0, 0, flags) }.unwrap();
    // SAFETY: takes nothing.
    ui.wait_for(
        "the window is in front",
        || unsafe { wm::GetForegroundWindow() } == handle,
    );
    ui.settle();
}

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
    click(ui.handle(button), 2);
    ui.wait_for("two clicks", || clicks.borrow().len() == 2);
    click(ui.handle(button), 5);
    ui.wait_for("five more", || clicks.borrow().len() == 7);
    ui.settle();
    assert_eq!(clicks.borrow().len(), 7);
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
