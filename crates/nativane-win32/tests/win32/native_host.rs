//! Windows of the application in a NativeHost: section 6 of the architecture
//! document.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use nativane_core::{Action, ActionError, NodeId, PropertyId, UsageError, WidgetKind};
use nativane_win32::windows::Win32::Foundation::HMODULE;
use nativane_win32::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use nativane_win32::windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;
use nativane_win32::windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11RenderTargetView,
    ID3D11Texture2D,
};
use nativane_win32::windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use nativane_win32::windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, DXGI_PRESENT, DXGI_SWAP_CHAIN_DESC1,
    DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIFactory2,
};
use nativane_win32::windows::Win32::Graphics::Gdi::InvalidateRect;
use nativane_win32::windows::Win32::System::Ole::OCM__BASE;
use nativane_win32::windows::Win32::UI::Controls::{
    CCS_NOPARENTALIGN, CCS_NORESIZE, MCN_SELCHANGE, NMHDR,
};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, SetFocus, VK_ESCAPE, VK_RIGHT, VK_SHIFT, VK_TAB,
};
use nativane_win32::windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::windows::Win32::UI::WindowsAndMessaging::{
    WINDOW_STYLE, WS_BORDER, WS_TABSTOP,
};
use nativane_win32::{attach, control, detach};

use crate::support::{Ui, client, handled, insert, send};
use crate::user::{bring_to_front, press};

fn window(class: &str, style: WINDOW_STYLE, size: (f64, f64)) -> HWND {
    control(class, "", style, size.0, size.1).unwrap()
}

fn plain(size: (f64, f64)) -> HWND {
    window("Static", WINDOW_STYLE::default(), size)
}

fn host(ui: &Ui) -> NodeId {
    ui.app.create(WidgetKind::NativeHost).unwrap()
}

fn parent(window: HWND) -> HWND {
    // SAFETY: takes a handle.
    unsafe { wm::GetAncestor(window, wm::GA_PARENT) }
}

fn is_alive(window: HWND) -> bool {
    // SAFETY: takes a handle, valid or not.
    unsafe { wm::IsWindow(Some(window)) }.as_bool()
}

pub fn destroy(window: HWND) {
    // SAFETY: takes a handle.
    unsafe { wm::DestroyWindow(window) }.unwrap();
}

/// What the application does that wants another size.
fn resize(window: HWND, (width, height): (i32, i32)) {
    let flags = wm::SWP_NOMOVE | wm::SWP_NOZORDER | wm::SWP_NOACTIVATE;
    // SAFETY: takes a handle and numbers.
    unsafe { wm::SetWindowPos(window, None, 0, 0, width, height, flags) }.unwrap();
}

/// A text field with a text, in which Tab is typed.
pub fn tab_field(text: &str) -> HWND {
    let style = WS_TABSTOP | WINDOW_STYLE(wm::ES_MULTILINE as u32);
    control("Edit", text, style, 100.0, 40.0).unwrap()
}

/// A window with two text fields in it that takes no focus itself.
pub fn two_fields() -> (HWND, [HWND; 2]) {
    let around = plain((120.0, 60.0));
    // SAFETY: takes handles and numbers.
    let fields = [0, 30].map(|y| unsafe {
        let extended = wm::WS_EX_CONTROLPARENT.0 as isize;
        wm::SetWindowLongPtrW(around, wm::GWL_EXSTYLE, extended);
        let field = window("Edit", WS_TABSTOP | WS_BORDER, (100.0, 24.0));
        wm::SetParent(field, Some(around)).unwrap();
        // Tab goes to the one above first.
        let after = Some(wm::HWND_BOTTOM);
        wm::SetWindowPos(field, after, 0, y, 0, 0, wm::SWP_NOSIZE).unwrap();
        field
    });
    (around, fields)
}

#[test]
fn a_window_has_the_size_that_it_came_with_and_follows_the_layout() {
    let ui = Ui::new();
    let [natural, sized, empty] = [(); 3].map(|()| host(&ui));
    ui.length(sized, PropertyId::Width, 200.0);
    let own = plain((120.0, 40.0));
    // Before the turn that makes the control of the host.
    attach(&ui.app, natural, own).unwrap();
    attach(&ui.app, sized, plain((90.0, 30.0))).unwrap();
    ui.window(&[natural, sized, empty]);
    ui.settle();
    let size = |node| {
        let frame = ui.observe(node).frame;
        (frame.width, frame.height)
    };
    assert_eq!(size(natural), (120.0, 40.0));
    assert_eq!(size(sized), (200.0, 30.0));
    assert_eq!(size(empty), (0.0, 0.0));
    assert_eq!(client(own), (120, 40));
    assert_eq!(parent(own), ui.handle(natural));
    assert_eq!(ui.app.content_type(natural), Ok(Some("Static".into())));
    assert_eq!(ui.app.content_type(empty), Ok(None));

    // It asks for another size. The layout decides what it gets.
    resize(own, (150, 60));
    ui.settle();
    assert_eq!((size(natural), client(own)), ((150.0, 60.0), (150, 60)));
    ui.length(natural, PropertyId::Width, 100.0);
    ui.settle();
    resize(own, (70, 50));
    ui.settle();
    assert_eq!((size(natural), client(own)), ((100.0, 50.0), (100, 50)));
}

unsafe extern "system" fn never_content(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    count: usize,
) -> LRESULT {
    if message == wm::WM_SIZE {
        // SAFETY: the test keeps it as long as the window.
        let count = unsafe { &*(count as *const Cell<i32>) };
        count.set(count.get() + 1);
        resize(window, (100 + count.get() % 50, 40));
    }
    // SAFETY: with what this function was called with.
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}

#[test]
fn a_window_that_always_wants_another_size_does_not_stop_the_turns() {
    let ui = Ui::new();
    let host = host(&ui);
    let own = plain((100.0, 40.0));
    let count = Cell::new(0);
    let place = &raw const count as usize;
    // SAFETY: the window is destroyed before the number goes.
    unsafe { SetWindowSubclass(own, Some(never_content), 3, place) }.unwrap();
    attach(&ui.app, host, own).unwrap();
    ui.window(&[host]);
    ui.wait_for("many sizes", || count.get() > 20);
    destroy(own);
    ui.settle();
    assert_eq!(ui.observe(host).frame.width, 0.0);
}

#[test]
fn what_cannot_be_hosted_is_refused_and_changes_nothing() {
    let ui = Ui::new();
    let [first, second] = [(); 2].map(|()| host(&ui));
    let label = ui.text(WidgetKind::Label, "A control");
    let (main, _) = ui.window(&[first, second, label]);
    let own = plain((10.0, 10.0));
    attach(&ui.app, first, own).unwrap();
    attach(&ui.app, first, own).unwrap();
    ui.settle();
    let reason = |window| match attach(&ui.app, second, window) {
        Err(UsageError::InvalidContent(reason)) => reason,
        other => panic!("{other:?}"),
    };
    let has_parent = "it has a parent already";
    assert_eq!(reason(own), has_parent);
    for node in [label, main, second] {
        assert_eq!(reason(ui.handle(node)), "it is the control of a node");
    }
    let inner = plain((5.0, 5.0));
    // SAFETY: takes handles.
    unsafe { wm::SetParent(inner, Some(own)) }.unwrap();
    assert_eq!(reason(inner), has_parent);
    let gone = plain((5.0, 5.0));
    destroy(gone);
    let nowhere = "it is no window of this thread, or none any more";
    assert_eq!(reason(gone), nowhere);
    // SAFETY: takes nothing.
    assert_eq!(reason(unsafe { wm::GetDesktopWindow() }), nowhere);
    let popup = plain((5.0, 5.0));
    // SAFETY: takes handles and numbers.
    unsafe {
        wm::SetParent(popup, None).unwrap();
        wm::SetWindowLongPtrW(popup, wm::GWL_STYLE, wm::WS_POPUP.0 as isize);
    }
    let alone = "it is a window of its own, without the style WS_CHILD";
    assert_eq!(reason(popup), alone);
    assert!(matches!(
        attach(&ui.app, label, plain((1.0, 1.0))),
        Err(UsageError::NotAHost(WidgetKind::Label))
    ));
    assert_eq!(detach(&ui.app, second), Ok(None));
    assert_eq!(parent(own), ui.handle(first));
}

/// The window belongs to the application, whatever happens to the host.
#[test]
fn a_window_is_in_no_window_once_its_host_has_let_it_go() {
    let ui = Ui::new();
    let hosts = [(); 5].map(|()| host(&ui));
    let [replaced, detached, destroyed, last, never] = hosts;
    let nowhere = parent(plain((1.0, 1.0)));
    let windows = hosts.map(|host| {
        let own = plain((20.0, 20.0));
        attach(&ui.app, host, own).unwrap();
        own
    });
    // One whose control is never made, and that goes before a turn.
    handled(ui.app.destroy(never));
    let (main, _) = ui.window(&[replaced, detached, destroyed, last]);
    ui.settle();
    for (host, own) in hosts.into_iter().zip(windows).take(4) {
        assert_eq!(parent(own), ui.handle(host));
    }
    let is_free =
        |own| is_alive(own) && parent(own) == nowhere && send(own, wm::WM_GETFONT, 0, 0) == 0;
    attach(&ui.app, replaced, plain((30.0, 30.0))).unwrap();
    assert!(is_free(windows[0]));
    assert_eq!(detach(&ui.app, detached), Ok(Some(windows[1])));
    assert!(is_free(windows[1]));
    // Into another host at once, also one that was destroyed with its node.
    attach(&ui.app, detached, windows[0]).unwrap();
    attach(&ui.app, replaced, windows[4]).unwrap();
    handled(ui.app.destroy(destroyed));
    ui.settle();
    assert!(is_free(windows[2]));
    assert_eq!(ui.observe(detached).frame.width, 20.0);
    handled(ui.app.close(main));
    ui.settle();
    assert!(is_free(windows[3]) && is_free(windows[4]));

    let kept = host(&ui);
    attach(&ui.app, kept, windows[3]).unwrap();
    ui.window(&[kept]);
    ui.settle();
    assert!(!is_free(windows[3]));
    drop(ui);
    assert!(is_free(windows[3]));
}

#[test]
fn the_application_may_take_the_window_away_or_destroy_it() {
    let ui = Ui::new();
    let [taken, destroyed] = [(); 2].map(|()| host(&ui));
    let [first, second] = [(); 2].map(|()| plain((40.0, 20.0)));
    let nowhere = parent(first);
    attach(&ui.app, taken, first).unwrap();
    attach(&ui.app, destroyed, second).unwrap();
    ui.window(&[taken, destroyed]);
    ui.settle();
    // SAFETY: takes handles.
    unsafe { wm::SetParent(first, Some(wm::HWND_MESSAGE)) }.unwrap();
    destroy(second);
    ui.settle();
    for host in [taken, destroyed] {
        assert_eq!(ui.app.content_type(host), Ok(None));
        assert_eq!(ui.observe(host).frame.width, 0.0);
        assert_eq!(detach(&ui.app, host), Ok(None));
    }
    assert_eq!(parent(first), nowhere);
    // It has a size of its own again.
    resize(first, (33, 22));
    assert_eq!(client(first), (33, 22));
    attach(&ui.app, destroyed, first).unwrap();
    ui.settle();
    assert_eq!(ui.observe(destroyed).frame.width, 33.0);
}

#[test]
fn a_host_that_is_moved_hidden_or_disabled_keeps_its_window() {
    let ui = Ui::new();
    let host = host(&ui);
    let own = window("Edit", WS_TABSTOP, (60.0, 24.0));
    attach(&ui.app, host, own).unwrap();
    let other = ui.text(WidgetKind::Label, "Another window");
    let (_, elsewhere) = ui.window(&[other]);
    let (main, column) = ui.window(&[host]);
    ui.settle();
    let is_seen = || {
        // SAFETY: takes a handle.
        unsafe { wm::IsWindowVisible(own) }.as_bool()
    };
    let nobody = || {
        // SAFETY: takes nothing.
        !ui.is_focused(host) && unsafe { GetFocus() } == ui.handle(main)
    };
    for property in [PropertyId::Visible, PropertyId::Enabled] {
        handled(ui.app.focus(host));
        ui.settle();
        assert!(ui.is_focused(host));
        ui.set(host, property, false);
        ui.settle();
        assert_eq!(is_seen(), property == PropertyId::Enabled);
        assert!(nobody());
        ui.set(host, property, true);
        ui.settle();
        assert!(is_seen());
    }
    let row = ui.app.create(WidgetKind::Row).unwrap();
    handled(ui.app.focus(host));
    handled(ui.app.append(column, row));
    ui.settle();
    handled(ui.app.append(row, host));
    ui.settle();
    assert!(ui.is_focused(host));
    handled(ui.app.detach(host));
    ui.settle();
    assert!(nobody() && !is_seen());
    assert_eq!(parent(own), ui.handle(host));
    handled(ui.app.append(elsewhere, host));
    ui.settle();
    assert!(is_seen());
    // SAFETY: takes a handle.
    let top = unsafe { wm::GetAncestor(own, wm::GA_ROOT) };
    assert_eq!(top, ui.handle(ui.app.parent(elsewhere).unwrap().unwrap()));

    // It goes with the focus, which nobody inherits.
    handled(ui.app.focus(host));
    ui.settle();
    detach(&ui.app, host).unwrap();
    ui.settle();
    assert!(!ui.is_focused(host));
}

#[test]
fn the_focus_goes_to_the_first_that_takes_it() {
    let ui = Ui::new();
    let [direct, inside, none, empty] = [(); 4].map(|()| host(&ui));
    ui.length(empty, PropertyId::Width, 20.0);
    ui.length(empty, PropertyId::Height, 20.0);
    let field = window("Edit", WS_TABSTOP, (60.0, 24.0));
    let (around, fields) = two_fields();
    attach(&ui.app, direct, field).unwrap();
    attach(&ui.app, inside, around).unwrap();
    attach(&ui.app, none, plain((20.0, 20.0))).unwrap();
    // Before there is a control.
    handled(ui.app.focus(direct));
    let (main, _) = ui.window(&[direct, inside, none, empty]);
    ui.settle();
    // SAFETY: takes nothing.
    let focus = || unsafe { GetFocus() };
    assert!(focus() == field && ui.is_focused(direct));
    ui.app.perform(inside, &Action::Focus).unwrap();
    assert!(focus() == fields[0] && ui.is_focused(inside));
    // It stays where it is in there.
    // SAFETY: takes a handle.
    unsafe { SetFocus(Some(fields[1])) }.unwrap();
    ui.app.perform(inside, &Action::Focus).unwrap();
    assert_eq!(focus(), fields[1]);
    for host in [none, empty] {
        let refused = ui.app.perform(host, &Action::Focus);
        assert!(matches!(refused, Err(ActionError::Failed(_))));
        // For the application it is no error.
        handled(ui.app.focus(host));
        ui.settle();
    }
    assert_eq!(focus(), fields[1]);
    // Of a window that is not in front, for when it is.
    ui.window(&[]);
    ui.settle();
    ui.app.perform(direct, &Action::Focus).unwrap();
    assert!(ui.is_focused(direct) && !ui.is_focused(inside));
    // SAFETY: takes a handle.
    let _ = unsafe { wm::BringWindowToTop(ui.handle(main)) };
    ui.settle();
    assert_eq!(focus(), field);
}

#[test]
fn tab_enters_and_leaves_the_window_in_both_directions() {
    let ui = Ui::new();
    let [first, passed, empty, inside] = [(); 4].map(|()| host(&ui));
    let own = window("Edit", WS_TABSTOP, (60.0, 24.0));
    let (around, fields) = two_fields();
    attach(&ui.app, first, own).unwrap();
    attach(&ui.app, passed, plain((20.0, 20.0))).unwrap();
    attach(&ui.app, inside, around).unwrap();
    let input = ui.app.create(WidgetKind::TextInput).unwrap();
    let checkbox = ui.text(WidgetKind::Checkbox, "Check");
    let button = ui.text(WidgetKind::Button, "Button");
    let (main, column) = ui.window(&[checkbox, input, first, passed, empty, inside]);
    ui.settle();
    // The order is that of the tree, also after a change.
    handled(ui.app.insert(column, button, 0));
    handled(ui.app.insert(column, checkbox, 7 - 1));
    ui.settle();
    bring_to_front(&ui, main);
    // SAFETY: takes nothing.
    let focus = || unsafe { GetFocus() };
    let order = [
        ui.handle(button),
        ui.handle(input),
        own,
        fields[0],
        fields[1],
        ui.handle(checkbox),
    ];
    handled(ui.app.focus(button));
    ui.settle();
    for step in 1..=order.len() {
        press(&[], VK_TAB);
        ui.wait_for(&format!("step {step}"), || focus() == order[step % 6]);
    }
    for step in (0..order.len()).rev() {
        press(&[VK_SHIFT], VK_TAB);
        ui.wait_for(&format!("step {step} back"), || focus() == order[step]);
    }
    // Not into one that is disabled.
    ui.set(inside, PropertyId::Enabled, false);
    handled(ui.app.focus(first));
    ui.settle();
    press(&[], VK_TAB);
    ui.wait_for("past it", || focus() == ui.handle(checkbox));
}

thread_local! {
    /// What controls have been told: the message, and the `wParam` of a
    /// `WM_COMMAND` or the code of a `WM_NOTIFY`.
    static TOLD: RefCell<Vec<(u32, usize)>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "system" fn told(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if message == wm::WM_COMMAND || message == OCM__BASE + wm::WM_COMMAND {
        TOLD.with_borrow_mut(|told| told.push((message, wparam.0)));
    }
    if message == OCM__BASE + wm::WM_NOTIFY {
        // SAFETY: the message points to this.
        let code = unsafe { (*(lparam.0 as *const NMHDR)).code };
        TOLD.with_borrow_mut(|told| told.push((message, code as usize)));
    }
    // SAFETY: with what this function was called with.
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}

/// A control tells its parent what the user does. The parent is not the
/// application's here, so the control gets it back.
#[test]
fn what_a_control_tells_its_parent_comes_back_to_it() {
    let ui = Ui::new();
    let host = host(&ui);
    let button = window("Button", WS_TABSTOP, (80.0, 24.0));
    // SAFETY: the procedure is a function of this module.
    unsafe { SetWindowSubclass(button, Some(told), 1, 0) }.unwrap();
    attach(&ui.app, host, button).unwrap();
    ui.window(&[host]);
    ui.settle();
    TOLD.take();
    send(button, wm::BM_CLICK, 0, 0);
    let clicked = (OCM__BASE + wm::WM_COMMAND, (wm::BN_CLICKED << 16) as usize);
    let told = TOLD.take();
    assert!(told.contains(&clicked), "{told:?}");
    assert!(ui.app.property(host, PropertyId::Enabled).is_ok());
}

/// Text fields and most of the common controls do not ask which window they are
/// in: they tell the one that they were made in.
#[test]
fn what_a_control_tells_the_window_it_was_made_in_comes_back_too() {
    let ui = Ui::new();
    let [with_field, with_calendar, with_box] = [(); 3].map(|()| host(&ui));
    let [field, inner] = [(); 2].map(|()| window("Edit", WS_TABSTOP, (60.0, 24.0)));
    let calendar = window("SysMonthCal32", WS_TABSTOP, (230.0, 165.0));
    // One of the application with a text field in it, which is told as usual.
    let around = plain((80.0, 30.0));
    // SAFETY: takes handles.
    unsafe { wm::SetParent(inner, Some(around)) }.unwrap();
    for told_one in [field, calendar, around] {
        // SAFETY: the procedure is a function of this module.
        unsafe { SetWindowSubclass(told_one, Some(told), 1, 0) }.unwrap();
    }
    attach(&ui.app, with_field, field).unwrap();
    attach(&ui.app, with_calendar, calendar).unwrap();
    attach(&ui.app, with_box, around).unwrap();
    ui.window(&[with_field, with_calendar, with_box]);
    ui.settle();
    let changed = (wm::EN_CHANGE as usize) << 16;
    let told_of = |act: &dyn Fn(), message: u32, what: usize| {
        TOLD.take();
        act();
        let told = TOLD.take();
        assert!(told.contains(&(message, what)), "{what:x}: {told:x?}");
    };
    let returned = OCM__BASE + wm::WM_COMMAND;
    told_of(&|| insert(field, "x"), returned, changed);
    let next_day = || {
        send(calendar, wm::WM_KEYDOWN, VK_RIGHT.0.into(), 0);
    };
    let returned = OCM__BASE + wm::WM_NOTIFY;
    told_of(&next_day, returned, MCN_SELCHANGE as usize);
    told_of(&|| insert(inner, "x"), wm::WM_COMMAND, changed);
}

/// A combo box and a toolbar pass on what they get from inside, to the window that
/// they were made in. That must end somewhere.
#[test]
fn what_a_control_passes_on_from_inside_arrives() {
    let ui = Ui::new();
    let [with_box, with_bar] = [(); 2].map(|()| host(&ui));
    let style = WS_TABSTOP | WINDOW_STYLE(wm::CBS_DROPDOWN as u32);
    let combo = window("ComboBox", style, (120.0, 100.0));
    // It would take a place of its own in its parent.
    let stays = WINDOW_STYLE((CCS_NORESIZE | CCS_NOPARENTALIGN) as u32);
    let bar = window("ToolbarWindow32", stays, (120.0, 30.0));
    let field = window("Edit", WS_TABSTOP, (60.0, 24.0));
    // SAFETY: takes handles.
    unsafe { wm::SetParent(field, Some(bar)) }.unwrap();
    for told_one in [combo, bar] {
        // SAFETY: the procedure is a function of this module.
        unsafe { SetWindowSubclass(told_one, Some(told), 1, 0) }.unwrap();
    }
    attach(&ui.app, with_box, combo).unwrap();
    attach(&ui.app, with_bar, bar).unwrap();
    ui.window(&[with_box, with_bar]);
    // The text field of the combo box asks for its colours as it is drawn.
    ui.settle();
    ui.picture(with_box);
    // SAFETY: takes a handle.
    let inside = unsafe { wm::GetWindow(combo, wm::GW_CHILD) }.unwrap();
    let returned = OCM__BASE + wm::WM_COMMAND;
    TOLD.take();
    insert(inside, "x");
    let typed = (returned, (wm::CBN_EDITCHANGE as usize) << 16);
    let told = TOLD.take();
    assert!(told.contains(&typed), "{told:x?}");
    insert(field, "x");
    let changed = (returned, (wm::EN_CHANGE as usize) << 16);
    let told = TOLD.take();
    assert!(told.contains(&changed), "{told:x?}");
}

/// A text field with more lines asks its window to close on Escape, as if that
/// were a dialog, and Windows destroys a window that does not answer.
#[test]
fn a_host_that_is_told_to_close_keeps_its_window() {
    let ui = Ui::new();
    let host = host(&ui);
    let style = WS_TABSTOP | WINDOW_STYLE(wm::ES_MULTILINE as u32);
    let own = window("Edit", style, (60.0, 48.0));
    attach(&ui.app, host, own).unwrap();
    ui.window(&[host]);
    ui.settle();
    let around = ui.handle(host);
    send(own, wm::WM_KEYDOWN, VK_ESCAPE.0.into(), 0);
    ui.settle();
    assert!(is_alive(own) && parent(own) == around);
    send(around, wm::WM_CLOSE, 0, 0);
    ui.settle();
    assert!(is_alive(around) && is_alive(own));
    assert_eq!(parent(own), around);
}

/// The window belongs to the application also between the call that destroys its
/// host and the turn that tells the backend.
#[test]
fn a_window_outlives_a_host_that_is_destroyed_before_another_call() {
    let ui = Ui::new();
    let [first, second, third] = [(); 3].map(|()| host(&ui));
    let [own, other] = [(); 2].map(|()| plain((20.0, 20.0)));
    let nowhere = parent(own);
    attach(&ui.app, first, own).unwrap();
    ui.window(&[first, second, third]);
    ui.settle();
    handled(ui.app.destroy(first));
    attach(&ui.app, second, other).unwrap();
    ui.settle();
    assert!(is_alive(own) && parent(own) == nowhere);
    // Into another host at once, too.
    handled(ui.app.destroy(second));
    attach(&ui.app, third, other).unwrap();
    ui.settle();
    assert!(is_alive(other));
    assert_eq!(parent(other), ui.handle(third));
}

/// The core never mentions it, and no other call is made for a host.
#[test]
fn a_window_is_let_go_after_the_turn_if_its_host_was_destroyed_before_it() {
    let ui = Ui::new();
    let host = host(&ui);
    let own = plain((20.0, 20.0));
    ui.window(&[]);
    ui.settle();
    attach(&ui.app, host, own).unwrap();
    handled(ui.app.destroy(host));
    ui.settle();
    // As long as the backend has it, the size is that of a node.
    resize(own, (33, 22));
    assert_eq!(client(own), (33, 22));
}

/// Draws again as soon as it has drawn, for longer than a test waits.
unsafe extern "system" fn restless(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    drawings: usize,
) -> LRESULT {
    // SAFETY: with what this function was called with.
    let answer = unsafe { DefSubclassProc(window, message, wparam, lparam) };
    if message == wm::WM_PAINT {
        // SAFETY: the test keeps it as long as the window.
        let (count, since) = unsafe { &*(drawings as *const (Cell<usize>, Instant)) };
        count.set(count.get() + 1);
        if since.elapsed() < Duration::from_secs(40) {
            // SAFETY: takes a handle and no rectangle.
            let _ = unsafe { InvalidateRect(Some(window), None, false) };
        }
    }
    answer
}

#[test]
fn a_window_with_content_that_never_stops_drawing_is_current_after_one_drawing() {
    let ui = Ui::new();
    let host = host(&ui);
    let own = plain((60.0, 40.0));
    let drawings = (Cell::new(0), Instant::now());
    let place = &raw const drawings as usize;
    // SAFETY: the window is destroyed before the numbers go.
    unsafe { SetWindowSubclass(own, Some(restless), 4, place) }.unwrap();
    attach(&ui.app, host, own).unwrap();
    let (main, _) = ui.window(&[host]);
    ui.wait_for("many drawings", || drawings.0.get() > 20);
    ui.app.request_drawing(main).unwrap();
    ui.wait_for("current", || ui.app.is_current(main) == Ok(true));
    assert!(ui.app.capture(host).is_ok());
    destroy(own);
}

/// The window has the font of the other controls, unless it has one of its own.
#[test]
fn a_control_without_a_font_gets_one() {
    let ui = Ui::new();
    let host = host(&ui);
    let own = plain((80.0, 24.0));
    attach(&ui.app, host, own).unwrap();
    let label = ui.text(WidgetKind::Label, "Label");
    ui.window(&[host, label]);
    ui.settle();
    let font = |window| send(window, wm::WM_GETFONT, 0, 0);
    assert_eq!(font(own), font(ui.handle(label)));
    detach(&ui.app, host).unwrap();
    assert_eq!(font(own), 0);
    let theirs = font(ui.handle(label));
    send(own, wm::WM_SETFONT, theirs as usize, 0);
    attach(&ui.app, host, own).unwrap();
    detach(&ui.app, host).unwrap();
    assert_eq!(font(own), theirs);
    send(own, wm::WM_SETFONT, 0, 0);

    // Some classes say that they have one, and it is that of Windows 3.
    let calendar = window("SysMonthCal32", WS_TABSTOP, (230.0, 165.0));
    attach(&ui.app, host, calendar).unwrap();
    ui.settle();
    assert_eq!(font(calendar), theirs);
}

/// A window whose procedure attaches another one as it goes.
#[test]
fn what_is_attached_while_a_window_goes_stays() {
    struct Next {
        app: nativane_core::Application,
        host: NodeId,
        window: Cell<Option<HWND>>,
    }
    unsafe extern "system" fn goes(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _: usize,
        next: usize,
    ) -> LRESULT {
        // SAFETY: the test keeps it as long as the window.
        let next = unsafe { &*(next as *const Next) };
        if message == wm::WM_SHOWWINDOW
            && wparam.0 == 0
            && let Some(other) = next.window.take()
        {
            attach(&next.app, next.host, other).unwrap();
        }
        // SAFETY: with what this function was called with.
        unsafe { DefSubclassProc(window, message, wparam, lparam) }
    }
    let ui = Ui::new();
    let host = host(&ui);
    let [first, inner, outer] = [(); 3].map(|()| plain((20.0, 20.0)));
    attach(&ui.app, host, first).unwrap();
    ui.window(&[host]);
    ui.settle();
    let next = Rc::new(Next {
        app: ui.app.clone(),
        host,
        window: Cell::new(Some(inner)),
    });
    let place = Rc::as_ptr(&next) as usize;
    // SAFETY: the window is destroyed before the number goes.
    unsafe { SetWindowSubclass(first, Some(goes), 9, place) }.unwrap();
    attach(&ui.app, host, outer).unwrap();
    ui.settle();
    let is_called = next.window.get().is_none();
    let expected = if is_called { inner } else { outer };
    assert!(is_called, "Windows does not tell a window that goes");
    assert_eq!(parent(expected), ui.handle(host));
    assert_ne!(parent(outer), ui.handle(host));
    destroy(first);
}

/// Fills a window with a colour through a swap chain, as a browser view or a video
/// does. What it returns has to live as long as that is to be seen.
fn present(window: HWND, color: [f32; 4]) -> impl Sized {
    // SAFETY: calls of interfaces that are there, with descriptions that live until
    // the calls return.
    unsafe {
        let (mut device, mut context) = (None, None);
        D3D11CreateDevice(
            None,
            // Without a graphics card, too.
            D3D_DRIVER_TYPE_WARP,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )
        .unwrap();
        let (device, context) = (device.unwrap(), context.unwrap());
        let factory: IDXGIFactory2 =
            CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS::default()).unwrap();
        let description = DXGI_SWAP_CHAIN_DESC1 {
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            ..Default::default()
        };
        let chain = factory
            .CreateSwapChainForHwnd(&device, window, &description, None, None)
            .unwrap();
        let buffer: ID3D11Texture2D = chain.GetBuffer(0).unwrap();
        let mut view = None;
        device
            .CreateRenderTargetView(&buffer, None, Some(&mut view))
            .unwrap();
        let view: ID3D11RenderTargetView = view.unwrap();
        context.ClearRenderTargetView(&view, &color);
        chain.Present(0, DXGI_PRESENT::default()).ok().unwrap();
        (chain, device, context)
    }
}

/// Such a window does not draw into a picture when Windows asks it to.
#[test]
fn a_picture_shows_what_the_graphics_card_draws() {
    let ui = Ui::new();
    let host = host(&ui);
    let own = plain((60.0, 40.0));
    attach(&ui.app, host, own).unwrap();
    let label = ui.text(WidgetKind::Label, "Below");
    let (main, _) = ui.window(&[host, label]);
    ui.settle();
    for (color, expected) in [
        ([1.0, 0.0, 0.0, 1.0], [255, 0, 0]),
        ([0.0, 0.0, 1.0, 1.0], [0, 0, 255]),
    ] {
        let _chain = present(own, color);
        ui.wait_for("the colour", || ui.picture(host)[20][30] == expected);
        // The rest is there as well.
        let all = ui.picture(main);
        assert_eq!(all[20][30], expected);
        assert_ne!(all[all.len() - 1][all[0].len() - 1], [0; 3]);
    }
}
