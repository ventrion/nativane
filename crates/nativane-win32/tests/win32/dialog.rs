//! Dialogs as windows of Windows: what is in front and can be operated, what has the
//! keyboard, and what a key does.

use std::time::{Duration, Instant};

use nativane_core::{EventKind, NodeId, PropertyId, Strings, Value, WidgetKind};
use nativane_win32::windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use nativane_win32::windows::Win32::UI::Accessibility::{
    IUIAutomationElement9, ROLE_SYSTEM_DIALOG, UIA_LegacyIAccessibleRolePropertyId,
};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetActiveWindow, IsWindowEnabled, SetActiveWindow, VK_DOWN, VK_ESCAPE, VK_F4, VK_RETURN,
    VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::windows::core::{Interface, w};
use nativane_win32::{attach, control};

use crate::common::message::ask;
use crate::groups::element;
use crate::support::{Ui, content, handled, outer, send};
use crate::user::{bring_to_front, click_at, hold, press, release};

/// A window with a text input and a button.
struct Scene {
    ui: Ui,
    window: NodeId,
    input: NodeId,
    button: NodeId,
}

impl Scene {
    /// Not on the screen before it settles.
    fn new(ui: Ui) -> Scene {
        let input = ui.node(WidgetKind::TextInput, &[]);
        let button = ui.text(WidgetKind::Button, "below");
        ui.listen(button, EventKind::Click);
        let (window, _) = ui.window(&[input, button]);
        ui.set(window, PropertyId::Title, "owner");
        ui.length(window, PropertyId::Width, 400.0);
        ui.length(window, PropertyId::Height, 300.0);
        Scene {
            ui,
            window,
            input,
            button,
        }
    }

    fn unopened(&self, title: &str, children: &[NodeId]) -> NodeId {
        let dialog = self.ui.app.create(WidgetKind::Dialog).unwrap();
        self.ui.set(dialog, PropertyId::Title, title);
        let column = self.ui.app.create(WidgetKind::Column).unwrap();
        for child in children {
            self.ui.app.append(column, *child).unwrap();
        }
        self.ui.app.append(dialog, column).unwrap();
        dialog
    }

    fn dialog(&self, title: &str, children: &[NodeId]) -> NodeId {
        let dialog = self.unopened(title, children);
        self.ui.app.open(dialog, self.window).unwrap();
        dialog
    }

    fn button(&self, label: &str, is_primary: bool) -> NodeId {
        let button = self.ui.text(WidgetKind::Button, label);
        self.ui.set(button, PropertyId::Primary, is_primary);
        self.ui.listen(button, EventKind::Click);
        button
    }

    /// Gives a node the focus and presses Enter there, which is to click a button and
    /// to do nothing else.
    #[track_caller]
    fn enter_clicks(&self, node: NodeId, button: NodeId) {
        handled(self.ui.app.focus(node));
        self.ui.settle();
        press(&[], VK_RETURN);
        self.expect(button, EventKind::Click);
    }

    /// Waits for this event, and finds no other one.
    #[track_caller]
    fn expect(&self, node: NodeId, kind: EventKind) {
        let events = self.ui.events(1);
        let events: Vec<_> = events
            .iter()
            .map(|(node, kind, _)| (*node, *kind))
            .collect();
        assert_eq!(events, [(node, kind)]);
    }

    fn is_visible(&self, node: NodeId) -> bool {
        // SAFETY: takes a handle.
        unsafe { wm::IsWindowVisible(self.ui.handle(node)) }.as_bool()
    }

    fn is_enabled(&self, node: NodeId) -> bool {
        // SAFETY: takes a handle.
        unsafe { IsWindowEnabled(self.ui.handle(node)) }.as_bool()
    }

    fn is_active(&self, node: NodeId) -> bool {
        // SAFETY: takes nothing.
        unsafe { GetActiveWindow() == self.ui.handle(node) }
    }

    /// Whether the first window is above the second on the screen.
    fn is_above(&self, upper: NodeId, lower: NodeId) -> bool {
        let lower = self.ui.handle(lower);
        let mut next = Some(self.ui.handle(upper));
        while let Some(window) = next {
            if window == lower {
                return true;
            }
            // SAFETY: takes a handle, valid or not.
            next = unsafe { wm::GetWindow(window, wm::GW_HWNDNEXT) }.ok();
        }
        false
    }
}

fn is_marked(button: HWND) -> bool {
    // SAFETY: takes a handle.
    let style = unsafe { wm::GetWindowLongPtrW(button, wm::GWL_STYLE) };
    style & wm::BS_TYPEMASK as isize == wm::BS_DEFPUSHBUTTON as isize
}

fn show(window: HWND, how: wm::SHOW_WINDOW_CMD) {
    // SAFETY: takes a handle.
    let _ = unsafe { wm::ShowWindow(window, how) };
}

#[test]
fn a_dialog_is_a_window_with_an_owner() {
    let scene = Scene::new(Ui::new());
    let ui = &scene.ui;
    let label = ui.text(WidgetKind::Label, "elsewhere");
    let (other, _) = ui.window(&[label]);
    let save = scene.button("Save", true);
    let dialog = scene.dialog("New name", &[save]);
    ui.settle();
    let (over, below) = (ui.handle(dialog), ui.handle(scene.window));
    // SAFETY: take handles.
    let (owner, style, extended) = unsafe {
        (
            wm::GetWindow(over, wm::GW_OWNER),
            wm::GetWindowLongPtrW(over, wm::GWL_STYLE) as u32,
            wm::GetWindowLongPtrW(over, wm::GWL_EXSTYLE) as u32,
        )
    };
    assert_eq!(owner, Ok(below));
    assert_eq!(content(over), "New name");
    // Only a button to close it, and it is not in the task bar.
    assert_eq!(style & (wm::WS_MINIMIZEBOX.0 | wm::WS_MAXIMIZEBOX.0), 0);
    assert_ne!(style & wm::WS_SYSMENU.0, 0);
    assert_eq!(extended & wm::WS_EX_APPWINDOW.0, 0);
    // Only its owner cannot be operated.
    assert!(scene.is_enabled(dialog) && !scene.is_enabled(scene.window));
    assert!(scene.is_enabled(other));
    // Over the middle of its owner.
    let (inner, around) = (outer(over), outer(below));
    assert!((inner.left + inner.right - around.left - around.right).abs() <= 2);
    assert!((inner.top + inner.bottom - around.top - around.bottom).abs() <= 2);

    ui.app.close(dialog).unwrap();
    ui.settle();
    assert!(scene.is_enabled(scene.window));
}

#[test]
fn dialogs_that_are_opened_before_their_owner_is_shown_come_up_with_it() {
    let scene = Scene::new(Ui::new());
    let first = scene.dialog("first", &[scene.button("ok", false)]);
    let top = scene.button("ok", false);
    let second = scene.unopened("second", &[top]);
    scene.ui.app.open(second, first).unwrap();
    scene.ui.settle();
    assert!(scene.is_visible(first) && scene.is_visible(second));
    assert!(scene.is_active(second) && scene.ui.is_focused(top));
    assert!(scene.is_enabled(second) && !scene.is_enabled(first));
    assert!(!scene.is_enabled(scene.window));
}

#[test]
fn the_focus_goes_to_the_first_control_and_back() {
    let scene = Scene::new(Ui::new());
    let ui = &scene.ui;
    ui.settle();
    handled(ui.app.focus(scene.input));
    ui.settle();
    // Another window is the next one on the screen, should the owner not take the
    // keyboard back.
    let label = ui.text(WidgetKind::Label, "elsewhere");
    let (other, _) = ui.window(&[label]);
    ui.settle();
    // SAFETY: takes a handle.
    let _ = unsafe { wm::BringWindowToTop(ui.handle(scene.window)) };
    ui.settle();

    // The primary button, as a Button with the focus presses itself.
    let (cancel, delete) = (scene.button("Cancel", false), scene.button("Delete", true));
    let dialog = scene.dialog("Delete", &[cancel, delete]);
    ui.settle();
    assert!(ui.is_focused(delete) && !ui.is_focused(cancel));
    ui.app.close(dialog).unwrap();
    ui.settle();
    assert!(scene.is_active(scene.window) && ui.is_focused(scene.input));
    assert!(!scene.is_active(other));

    // A text input before the buttons takes it, and one that is disabled does not.
    let off = ui.node(
        WidgetKind::TextInput,
        &[(PropertyId::Enabled, false.into())],
    );
    let name = ui.node(WidgetKind::TextInput, &[]);
    let dialog = scene.dialog("Rename", &[off, name, scene.button("Rename", true)]);
    ui.settle();
    assert!(ui.is_focused(name));
    // Hidden, it gives the focus back, too.
    ui.set(dialog, PropertyId::Visible, false);
    ui.settle();
    assert!(!scene.is_visible(dialog) && scene.is_enabled(scene.window));
    assert!(scene.is_active(scene.window) && ui.is_focused(scene.input));

    // So does a window of the application.
    let host = ui.node(WidgetKind::NativeHost, &[]);
    attach(
        &ui.app,
        host,
        control("Edit", "", wm::WS_TABSTOP, 60.0, 24.0).unwrap(),
    )
    .unwrap();
    scene.dialog("Native", &[host, scene.button("ok", true)]);
    ui.settle();
    assert!(ui.is_focused(host));
}

#[test]
fn enter_presses_the_primary_button_where_no_control_takes_it() {
    let scene = Scene::new(Ui::new());
    let ui = &scene.ui;
    let kinds = [
        WidgetKind::Checkbox,
        WidgetKind::Toggle,
        WidgetKind::Slider,
        WidgetKind::TextInput,
    ];
    let controls = kinds.map(|kind| ui.node(kind, &[]));
    let (cancel, ok) = (scene.button("Cancel", false), scene.button("OK", true));
    for control in controls {
        ui.listen(control, EventKind::Change);
    }
    let children: Vec<_> = controls.into_iter().chain([cancel, ok]).collect();
    let dialog = scene.dialog("keys", &children);
    ui.settle();
    bring_to_front(ui, dialog);
    // Tab takes the mark of a default button away, and Windows would give it to the
    // one with the focus alone.
    handled(ui.app.focus(controls[3]));
    ui.settle();
    press(&[], VK_TAB);
    ui.wait_for("the button", || ui.is_focused(cancel));
    assert!(is_marked(ui.handle(ok)) && is_marked(ui.handle(cancel)));
    for control in controls {
        scene.enter_clicks(control, ok);
    }
    assert!(is_marked(ui.handle(ok)) && !is_marked(ui.handle(cancel)));
    // On nothing.
    send(ui.handle(dialog), wm::WM_SETFOCUS, 0, 0);
    ui.set(controls[3], PropertyId::Enabled, false);
    ui.settle();
    assert!(
        ![cancel, ok]
            .iter()
            .chain(&controls)
            .any(|node| ui.is_focused(*node))
    );
    press(&[], VK_RETURN);
    scene.expect(ok, EventKind::Click);
    // A button presses itself.
    scene.enter_clicks(cancel, cancel);
    // With another key it is not Enter.
    handled(ui.app.focus(controls[0]));
    ui.settle();
    press(&[VK_SHIFT], VK_RETURN);
    press(&[], VK_RETURN);
    scene.expect(ok, EventKind::Click);

    // A text input with a handler for it keeps the key.
    ui.set(controls[3], PropertyId::Enabled, true);
    ui.listen(controls[3], EventKind::Submit);
    handled(ui.app.focus(controls[3]));
    ui.settle();
    press(&[], VK_RETURN);
    scene.expect(controls[3], EventKind::Submit);
}

#[test]
fn a_key_that_is_held_down_presses_nothing_that_comes_up() {
    let scene = Scene::new(Ui::new());
    let ui = &scene.ui;
    let ask = scene.button("Delete...", false);
    let (cancel, delete) = (scene.button("Cancel", false), scene.button("Delete", true));
    let dialog = scene.unopened("Delete", &[cancel, delete]);
    let column = ui.app.parent(scene.button).unwrap().unwrap();
    ui.app.append(column, ask).unwrap();
    ui.settle();
    bring_to_front(ui, scene.window);
    handled(ui.app.focus(ask));
    ui.settle();
    hold(VK_RETURN, 1);
    scene.expect(ask, EventKind::Click);
    ui.app.open(dialog, scene.window).unwrap();
    ui.wait_for("the dialog", || ui.is_focused(delete));
    // Those of a key that is still down, on the button with the focus and elsewhere.
    hold(VK_RETURN, 3);
    ui.settle();
    assert_eq!(ui.take_events(), []);
    let checkbox = ui.node(WidgetKind::Checkbox, &[]);
    ui.app
        .append(ui.app.parent(delete).unwrap().unwrap(), checkbox)
        .unwrap();
    handled(ui.app.focus(checkbox));
    ui.settle();
    hold(VK_RETURN, 3);
    ui.settle();
    release(VK_RETURN);
    assert_eq!(ui.take_events(), []);
    press(&[], VK_RETURN);
    scene.expect(delete, EventKind::Click);
    ui.set(dialog, PropertyId::Visible, false);
    ui.settle();

    // Space presses a button when it is let go. The dialog comes up in between.
    handled(ui.app.focus(scene.button));
    ui.settle();
    hold(VK_SPACE, 1);
    ui.settle();
    ui.set(checkbox, PropertyId::Visible, false);
    ui.set(dialog, PropertyId::Visible, true);
    ui.wait_for("the dialog", || ui.is_focused(delete));
    hold(VK_SPACE, 3);
    release(VK_SPACE);
    ui.settle();
    assert_eq!(ui.take_events(), []);
    press(&[], VK_SPACE);
    scene.expect(delete, EventKind::Click);
}

#[test]
fn escape_asks_to_close_a_dialog_and_never_a_window() {
    let scene = Scene::new(Ui::new());
    let ui = &scene.ui;
    ui.listen(scene.window, EventKind::CloseRequested);
    ui.settle();
    bring_to_front(ui, scene.window);
    press(&[], VK_ESCAPE);
    // Something that arrives after it.
    scene.enter_clicks(scene.button, scene.button);

    let input = ui.node(WidgetKind::TextInput, &[]);
    let checkbox = ui.node(WidgetKind::Checkbox, &[]);
    let upper = scene.button("ok", false);
    let dialog = scene.dialog("escape", &[input, checkbox]);
    ui.listen(dialog, EventKind::CloseRequested);
    ui.settle();
    for node in [input, checkbox] {
        handled(ui.app.focus(node));
        ui.settle();
        // Held down, it asks once.
        hold(VK_ESCAPE, 3);
        release(VK_ESCAPE);
        scene.expect(dialog, EventKind::CloseRequested);
    }
    // Without a handler it closes, and a key that is still held asks for no more.
    let over = scene.unopened("over", &[upper]);
    ui.app.open(over, dialog).unwrap();
    ui.settle();
    hold(VK_ESCAPE, 1);
    ui.wait_for("one dialog to go", || scene.is_active(dialog));
    hold(VK_ESCAPE, 2);
    release(VK_ESCAPE);
    ui.settle();
    assert_eq!(ui.take_events(), []);
    // The button of the window asks, too, as Alt and F4 do.
    send(
        ui.handle(dialog),
        wm::WM_SYSCOMMAND,
        wm::SC_CLOSE as usize,
        0,
    );
    scene.expect(dialog, EventKind::CloseRequested);
    // Of the owner nobody can ask for it.
    send(
        ui.handle(scene.window),
        wm::WM_SYSCOMMAND,
        wm::SC_CLOSE as usize,
        0,
    );
    ui.settle();
    assert_eq!(ui.take_events(), []);
}

#[test]
fn a_select_keeps_enter_and_escape_while_its_list_is_open() {
    let scene = Scene::new(Ui::new());
    let ui = &scene.ui;
    let options: Strings = ["A4", "Letter"].into_iter().collect();
    let set = [
        (PropertyId::Options, Value::Strings(options)),
        (PropertyId::Value, "A4".into()),
    ];
    let select = ui.node(WidgetKind::Select, &set);
    let ok = scene.button("OK", true);
    let dialog = scene.dialog("choice", &[select, ok]);
    ui.listen(select, EventKind::Change);
    ui.listen(dialog, EventKind::CloseRequested);
    ui.settle();
    bring_to_front(ui, dialog);
    let combo = ui.handle(select);
    let is_open = || send(combo, wm::CB_GETDROPPEDSTATE, 0, 0) != 0;
    // Closed, it takes neither.
    scene.enter_clicks(select, ok);
    press(&[], VK_ESCAPE);
    scene.expect(dialog, EventKind::CloseRequested);

    press(&[], VK_F4);
    ui.wait_for("the list", is_open);
    press(&[], VK_ESCAPE);
    ui.wait_for("the list to close", || !is_open());
    ui.settle();
    assert_eq!(ui.take_events(), []);
    press(&[], VK_F4);
    ui.wait_for("the list", is_open);
    press(&[], VK_DOWN);
    press(&[], VK_RETURN);
    scene.expect(select, EventKind::Change);
    assert!(!is_open());
    press(&[], VK_RETURN);
    scene.expect(ok, EventKind::Click);

    // The list of one that a Dialog covers closes without a choice.
    press(&[], VK_F4);
    ui.wait_for("the list", is_open);
    press(&[], VK_UP);
    let over = scene.unopened("over", &[scene.button("ok", false)]);
    ui.app.open(over, dialog).unwrap();
    ui.settle();
    assert!(!is_open());
    assert_eq!(ui.take_events(), []);
    assert_eq!(ui.value(select, PropertyId::Value), "Letter".into());
}

#[test]
fn a_window_of_the_application_keeps_the_keys_that_it_wants() {
    let scene = Scene::new(Ui::new());
    let ui = &scene.ui;
    let field = |style: i32| {
        let host = ui.node(WidgetKind::NativeHost, &[]);
        let style = wm::WS_TABSTOP | wm::WINDOW_STYLE(style as u32);
        let own = control("Edit", "", style, 80.0, 40.0).unwrap();
        attach(&ui.app, host, own).unwrap();
        (host, own)
    };
    let (lines, area) = field(wm::ES_MULTILINE | wm::ES_WANTRETURN);
    let (line, _) = field(0);
    let ok = scene.button("OK", true);
    let dialog = scene.dialog("native", &[lines, line, ok]);
    ui.listen(dialog, EventKind::CloseRequested);
    ui.settle();
    bring_to_front(ui, dialog);
    assert!(ui.is_focused(lines));
    press(&[], VK_RETURN);
    ui.wait_for("a line break", || content(area) == "\r\n");
    press(&[], VK_ESCAPE);
    // The other one has no use for Escape. Enter it keeps, as it is no control of the
    // application.
    handled(ui.app.focus(line));
    ui.settle();
    press(&[], VK_RETURN);
    press(&[], VK_ESCAPE);
    scene.expect(dialog, EventKind::CloseRequested);
}

#[test]
fn a_dialog_that_is_shown_again_stays_behind_the_later_ones() {
    let scene = Scene::new(Ui::new());
    let ui = &scene.ui;
    let [one, two] = [(); 2].map(|()| ui.node(WidgetKind::TextInput, &[]));
    let first = scene.dialog("first", &[one]);
    let second = scene.dialog("second", &[two]);
    ui.settle();
    let is_ordered = || scene.is_above(second, first) && scene.is_above(first, scene.window);
    assert!(is_ordered() && scene.is_active(second));
    ui.set(first, PropertyId::Visible, false);
    ui.settle();
    assert!(!scene.is_visible(first) && scene.is_active(second));
    ui.set(first, PropertyId::Visible, true);
    ui.settle();
    assert!(scene.is_visible(first) && is_ordered());
    assert!(scene.is_active(second) && ui.is_focused(two));
    assert!(!scene.is_enabled(first) && !scene.is_enabled(scene.window));
    // It gets the keyboard, and its first control, when the other one goes.
    ui.set(second, PropertyId::Visible, false);
    ui.settle();
    assert!(scene.is_active(first) && ui.is_focused(one));
    assert!(scene.is_enabled(first) && !scene.is_enabled(scene.window));
    ui.set(second, PropertyId::Visible, true);
    ui.settle();
    assert!(is_ordered() && scene.is_active(second));
    // Both go with their window, and come back with it.
    ui.set(scene.window, PropertyId::Visible, false);
    ui.settle();
    assert!(
        ![first, second]
            .iter()
            .any(|dialog| scene.is_visible(*dialog))
    );
    ui.set(scene.window, PropertyId::Visible, true);
    ui.settle();
    assert!(scene.is_visible(first) && scene.is_active(second) && is_ordered());
    assert!(!scene.is_enabled(scene.window));
}

/// Windows hides what a window owns that is minimized, and shows it again with it.
#[test]
fn dialogs_go_and_come_back_with_an_owner_that_is_minimized() {
    let scene = Scene::new(Ui::new());
    let ui = &scene.ui;
    let label = |text| ui.text(WidgetKind::Label, text);
    let first = scene.dialog("first", &[label("one")]);
    let second = scene.unopened("second", &[label("two")]);
    ui.app.open(second, first).unwrap();
    ui.settle();
    let below = ui.handle(scene.window);
    show(below, wm::SW_SHOWMINNOACTIVE);
    ui.wait_for("the first to go", || !scene.is_visible(first));
    // Nothing that changes in it brings it up.
    ui.length(first, PropertyId::Width, 250.0);
    ui.settle();
    assert!(!scene.is_visible(first));
    show(below, wm::SW_RESTORE);
    ui.wait_for("both", || {
        scene.is_visible(first) && scene.is_visible(second)
    });
    ui.settle();
    assert!(scene.is_enabled(second) && !scene.is_enabled(first));

    // One that the application hides meanwhile does not come back.
    show(below, wm::SW_SHOWMINNOACTIVE);
    ui.wait_for("the first to go", || !scene.is_visible(first));
    ui.set(first, PropertyId::Visible, false);
    ui.settle();
    show(below, wm::SW_RESTORE);
    ui.settle();
    assert!(!scene.is_visible(first) && !scene.is_visible(second));
    assert!(scene.is_enabled(scene.window));

    // One that is opened meanwhile comes up alone.
    show(below, wm::SW_SHOWMINNOACTIVE);
    let alone = scene.dialog("alone", &[label("three")]);
    ui.settle();
    assert!(scene.is_visible(alone) && scene.is_enabled(alone));
    // SAFETY: takes a handle.
    assert!(unsafe { wm::IsIconic(below) }.as_bool());
    show(below, wm::SW_RESTORE);
    ui.settle();
    assert!(scene.is_visible(alone) && !scene.is_enabled(scene.window));
    ui.app.close(alone).unwrap();
    ui.settle();
    assert!(scene.is_enabled(scene.window) && scene.is_active(scene.window));
}

/// The first Dialog is off the screen with its minimized owner while a later one is
/// there. Enter is not to press a button that nobody sees once that one goes.
#[test]
fn no_dialog_that_is_off_the_screen_gets_the_keyboard() {
    let scene = Scene::new(Ui::new());
    let ui = &scene.ui;
    let first = scene.dialog("first", &[scene.button("one", true)]);
    ui.settle();
    let below = ui.handle(scene.window);
    show(below, wm::SW_SHOWMINNOACTIVE);
    ui.wait_for("the first to go", || !scene.is_visible(first));
    let alone = scene.dialog("alone", &[scene.button("two", false)]);
    ui.settle();
    assert!(scene.is_active(alone));
    ui.app.close(alone).unwrap();
    ui.settle();
    // SAFETY: take nothing, and a handle that may be of no window.
    let (active, is_seen) = unsafe {
        let active = GetActiveWindow();
        (active, wm::IsWindowVisible(active).as_bool())
    };
    assert!(is_seen || active.is_invalid(), "{}", scene.is_active(first));
    // Once it is back, it has it.
    show(below, wm::SW_RESTORE);
    ui.wait_for("the first", || {
        scene.is_visible(first) && scene.is_active(first)
    });
    assert!(!scene.is_enabled(scene.window));
}

/// A message box of the application disables its owner, and enables it again when it
/// ends, whatever has come up over that meanwhile.
#[test]
fn a_dialog_that_comes_up_under_a_message_box_covers_its_window() {
    let scene = Scene::new(Ui::new());
    let ui = &scene.ui;
    let dialog = scene.unopened("meanwhile", &[scene.button("ok", false)]);
    ui.settle();
    let (window, over) = (ui.handle(scene.window), ui.handle(dialog));
    let shown = over.0 as isize;
    ui.app.open(dialog, scene.window).unwrap();
    // The box runs a loop of its own, in which the turn shows the Dialog.
    let answers = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            // SAFETY: takes a name, and a handle that may be of no window.
            let (question, is_up) = unsafe {
                let question = wm::FindWindowW(None, w!("a question of the application"));
                let is_up = wm::IsWindowVisible(HWND(shown as *mut _)).as_bool();
                (question, is_up)
            };
            if let Ok(question) = question
                && (is_up || Instant::now() > deadline)
            {
                // As its button in the title bar does. That of a box with one button
                // does not have the number that says "OK".
                // SAFETY: the message has no pointers.
                unsafe { wm::PostMessageW(Some(question), wm::WM_CLOSE, WPARAM(0), LPARAM(0)) }
                    .unwrap();
                return is_up;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    });
    let title = w!("a question of the application");
    // SAFETY: the texts are there for the whole call.
    unsafe { wm::MessageBoxW(Some(window), w!("?"), title, wm::MB_OK) };
    assert!(answers.join().unwrap(), "the Dialog did not come up");
    ui.settle();
    assert!(scene.is_visible(dialog));
    // SAFETY: takes a handle.
    let _ = unsafe { SetActiveWindow(window) };
    ui.wait_for("the window is covered", || {
        !scene.is_enabled(scene.window) && scene.is_active(dialog)
    });
    ui.app.close(dialog).unwrap();
    ui.settle();
    assert!(scene.is_enabled(scene.window));
}

/// Windows gives the keyboard to the owner for a moment where a window of another
/// program goes at the wrong time.
#[test]
fn an_owner_that_gets_the_keyboard_for_a_moment_remembers_its_focus() {
    let scene = Scene::new(Ui::new());
    let ui = &scene.ui;
    handled(ui.app.focus(scene.input));
    ui.settle();
    assert!(ui.is_focused(scene.input));
    let dialog = scene.dialog("in front", &[scene.button("ok", false)]);
    ui.settle();
    bring_to_front(ui, dialog);
    // SAFETY: takes a handle.
    let _ = unsafe { SetActiveWindow(ui.handle(scene.window)) };
    ui.wait_for("the dialog has it again", || scene.is_active(dialog));
    ui.settle();
    ui.app.close(dialog).unwrap();
    ui.settle();
    ui.wait_for("the focus is back", || ui.is_focused(scene.input));
}

#[test]
fn the_application_destroys_and_quits_with_a_dialog_open() {
    let exists = |window: &HWND| {
        // SAFETY: takes a handle, valid or not.
        unsafe { wm::IsWindow(Some(*window)) }.as_bool()
    };
    let scene = Scene::new(Ui::new());
    let ui = &scene.ui;
    let first = scene.dialog("first", &[scene.button("one", false)]);
    let second = scene.dialog("second", &[scene.button("two", false)]);
    // Keeps the application going.
    let (other, _) = ui.window(&[]);
    ui.length(other, PropertyId::Height, 100.0);
    for node in [scene.window, first, second] {
        ui.listen(node, EventKind::Closed);
    }
    ui.settle();
    let handles = [scene.window, first, second].map(|node| ui.handle(node));
    handled(ui.app.destroy(scene.window));
    ui.settle();
    assert_eq!(ui.take_events(), []);
    assert_eq!(ui.app.roots(), [other]);
    assert!(!handles.iter().any(exists));
    drop(scene);

    let scene = Scene::new(Ui::new());
    let ui = &scene.ui;
    let first = scene.dialog("first", &[scene.button("one", false)]);
    let second = scene.dialog("second", &[scene.button("two", false)]);
    for node in [scene.window, first, second] {
        ui.listen(node, EventKind::Closed);
    }
    ui.settle();
    let handles = [scene.window, first, second].map(|node| ui.handle(node));
    ui.app.quit();
    let closed = ui.events(3);
    let closed: Vec<NodeId> = closed.iter().map(|(node, ..)| *node).collect();
    assert_eq!(closed, [second, first, scene.window]);
    ui.wait_for("the windows are gone", || !handles.iter().any(exists));
}

#[test]
fn a_click_on_the_owner_leads_to_the_dialog() {
    let scene = Scene::new(Ui::new());
    let ui = &scene.ui;
    let ok = scene.button("ok", false);
    let dialog = scene.dialog("in front", &[ok]);
    ui.settle();
    bring_to_front(ui, dialog);
    let place = outer(ui.handle(scene.button));
    click_at(POINT {
        x: place.left + 5,
        y: place.top + 5,
    });
    // Something that arrives after it.
    press(&[], VK_RETURN);
    scene.expect(ok, EventKind::Click);
    assert!(scene.is_active(dialog));
}

#[test]
fn a_screen_reader_hears_that_a_dialog_and_a_message_are_dialogs() {
    let scene = Scene::new(Ui::new());
    let ui = &scene.ui;
    let text = ui.text(WidgetKind::Label, "These settings apply at once.");
    let dialog = scene.dialog("Settings", &[text]);
    ui.settle();
    assert!(!is_a_dialog(ui.handle(scene.window)));
    assert!(is_a_dialog(ui.handle(dialog)));
    ui.app.destroy(dialog).unwrap();
    let properties = [(PropertyId::Title, "Discard?")];
    let message = ask(ui, scene.window, &properties);
    ui.settle();
    assert!(is_a_dialog(ui.handle(message)));
}

/// What UI Automation says of a window, which has to agree with the role of MSAA.
fn is_a_dialog(window: HWND) -> bool {
    // SAFETY: calls of interfaces that are there.
    unsafe {
        let element = element(window);
        let role = element.GetCurrentPropertyValue(UIA_LegacyIAccessibleRolePropertyId);
        let role = i32::try_from(&role.unwrap()).unwrap();
        let by_role = role == ROLE_SYSTEM_DIALOG as i32;
        let more: IUIAutomationElement9 = element.cast().unwrap();
        assert_eq!(more.CurrentIsDialog().unwrap().as_bool(), by_role);
        by_role
    }
}
