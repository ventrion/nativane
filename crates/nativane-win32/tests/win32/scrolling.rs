//! ScrollViews: where their content is, how far it may reach, what scrolls it, and
//! what becomes of a control that moves into or out of one.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use nativane_core::{
    Action, Align, Application, EventKind, NodeId, Poster, PropertyId, ScrollAxis, Value,
    WidgetKind,
};
use nativane_win32::windows::Win32::Foundation::{HWND, POINT};
use nativane_win32::windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use nativane_win32::windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation};
use nativane_win32::windows::Win32::UI::Controls::{EM_CANUNDO, EM_UNDO, SetScrollInfo};
use nativane_win32::windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetFocus, IsWindowEnabled, SetFocus, VK_DOWN, VK_END, VK_HOME, VK_LEFT, VK_NEXT,
    VK_PRIOR, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::windows::Win32::UI::WindowsAndMessaging::{
    ES_AUTOVSCROLL, ES_MULTILINE, WINDOW_STYLE, WS_TABSTOP, WS_VSCROLL,
};
use nativane_win32::{attach, control};

use crate::layout::rescale;
use crate::native_host::two_fields;
use crate::support::{Ui, client, content, handled, outer, select, selection, send, thread};
use crate::user::{
    bring_to_front, click, drag, move_pointer, press, press_button, turn_wheel_over, type_text,
};

fn px(pixels: f64) -> Value {
    nativane_core::Length::px(pixels).unwrap().into()
}

/// A Window of 300 x 200 that a ScrollView fills, with a Column of Buttons, each
/// 50 high.
struct List {
    window: NodeId,
    view: NodeId,
    column: NodeId,
    buttons: Vec<NodeId>,
}

fn list(ui: &Ui, count: usize) -> List {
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
fn window_of(ui: &Ui, node: NodeId) -> NodeId {
    let size = [
        (PropertyId::Width, px(300.0)),
        (PropertyId::Height, px(200.0)),
    ];
    let window = ui.node(WidgetKind::Window, &size);
    handled(ui.app.append(window, node));
    window
}

fn info(view: HWND, bar: wm::SCROLLBAR_CONSTANTS) -> wm::SCROLLINFO {
    let mut info = wm::SCROLLINFO {
        cbSize: size_of::<wm::SCROLLINFO>() as u32,
        fMask: wm::SIF_ALL,
        ..Default::default()
    };
    // SAFETY: `info` says how large it is, and is there for the call to write into.
    unsafe { wm::GetScrollInfo(view, bar, &mut info) }.unwrap();
    info
}

/// How far a vertical ScrollView is scrolled, as its bar shows it.
#[track_caller]
fn position(ui: &Ui, view: NodeId) -> i32 {
    info(ui.handle(view), wm::SB_VERT).nPos
}

/// Where the content of a ScrollView is in the window, as the inspection says.
fn top(ui: &Ui, node: NodeId) -> f64 {
    ui.observe(node).window_frame.y
}

fn wheel(window: HWND, message: u32, amount: i16, keys: usize) {
    let amount = usize::from(amount.cast_unsigned()) << 16;
    send(window, message, amount | keys, 0);
}

fn parent(window: HWND) -> HWND {
    // SAFETY: takes a handle.
    unsafe { wm::GetAncestor(window, wm::GA_PARENT) }
}

fn focus() -> HWND {
    // SAFETY: takes nothing.
    unsafe { GetFocus() }
}

fn capture() -> HWND {
    // SAFETY: takes nothing.
    unsafe { GetCapture() }
}

fn bar_width() -> i32 {
    // SAFETY: takes numbers.
    unsafe { GetSystemMetricsForDpi(wm::SM_CXVSCROLL, 96) }
}

/// What is under a place of the content area of a window.
fn under(window: HWND, x: i32, y: i32) -> HWND {
    let place = outer(window);
    // The frame is at the same distance on the left and at the bottom.
    let (width, height) = client(window);
    let side = (place.right - place.left - width) / 2;
    let point = POINT {
        x: place.left + side + x,
        y: place.bottom - side - height + y,
    };
    // SAFETY: takes a point.
    unsafe { wm::WindowFromPoint(point) }
}

#[test]
fn the_content_is_where_it_is_scrolled_to() {
    let ui = Ui::new();
    let List {
        window,
        view,
        column,
        buttons,
    } = list(&ui, 20);
    ui.settle();
    let handle = ui.handle(view);
    // The bar takes its room, and the layout knows it.
    assert_eq!(client(handle), (300 - bar_width(), 200));
    let frame = ui.observe(column).frame;
    assert_eq!(
        (frame.width as i32, frame.height as i32),
        (300 - bar_width(), 1000)
    );
    let bar = info(handle, wm::SB_VERT);
    assert_eq!((bar.nMax, bar.nPage, bar.nPos), (999, 200, 0));

    let show = |node| {
        ui.app.perform(node, &Action::ScrollTo).unwrap();
        ui.settle();
    };
    show(buttons[7]);
    assert_eq!(position(&ui, view), 200);
    let seen = ui.observe(buttons[7]);
    assert_eq!((seen.frame.y, seen.window_frame.y), (350.0, 150.0));
    // Far outside, where Windows does not have them.
    let last = ui.observe(buttons[19]);
    assert_eq!((last.frame.y, last.window_frame.y), (950.0, 750.0));
    assert_eq!(top(&ui, buttons[0]), -200.0);
    assert!(ui.app.is_out_of_view(buttons[3]).unwrap());
    assert!(!ui.app.is_out_of_view(buttons[4]).unwrap());
    // Clicks go to what is there now.
    let main = ui.handle(window);
    assert_eq!(under(main, 100, 25), ui.handle(buttons[4]));
    assert_eq!(under(main, 100, 175), ui.handle(buttons[7]));

    // The position stays while there is something, and else goes to the end.
    ui.length(buttons[19], PropertyId::Height, 500.0);
    ui.settle();
    assert_eq!(position(&ui, view), 200);
    assert_eq!(top(&ui, buttons[4]), 0.0);
    for button in &buttons[6..] {
        handled(ui.app.destroy(*button));
    }
    ui.settle();
    assert_eq!(position(&ui, view), 100);
    assert_eq!(top(&ui, buttons[2]), 0.0);
    // Hidden and shown again, and in another place of the tree.
    ui.set(view, PropertyId::Visible, false);
    ui.settle();
    ui.set(view, PropertyId::Visible, true);
    ui.settle();
    assert_eq!(position(&ui, view), 100);
    let around = ui.node(
        WidgetKind::Column,
        &[(PropertyId::Align, Align::Stretch.into())],
    );
    handled(ui.app.detach(view));
    ui.settle();
    ui.set(view, PropertyId::Grow, 1.0);
    handled(ui.app.append(around, view));
    handled(ui.app.append(window, around));
    ui.settle();
    assert_eq!(position(&ui, view), 100);
    assert_eq!(top(&ui, buttons[2]), 0.0);
    // Other content begins at the top.
    handled(ui.app.destroy(column));
    let short = ui.text(WidgetKind::Label, "Short");
    handled(ui.app.append(view, short));
    ui.settle();
    assert_eq!(top(&ui, short), 0.0);
}

#[test]
fn the_bar_keeps_its_room_and_follows_the_axis() {
    let ui = Ui::new();
    let List {
        view,
        column,
        buttons,
        ..
    } = list(&ui, 2);
    ui.settle();
    let handle = ui.handle(view);
    let bars = || {
        // SAFETY: takes a handle.
        let style = unsafe { wm::GetWindowLongPtrW(handle, wm::GWL_STYLE) };
        let bars = wm::WS_VSCROLL | wm::WS_HSCROLL;
        wm::WINDOW_STYLE(style as u32 & bars.0)
    };
    let is_usable = |bar| {
        let mut info = wm::SCROLLBARINFO {
            cbSize: size_of::<wm::SCROLLBARINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: `info` says how large it is, and is there for the call.
        unsafe { wm::GetScrollBarInfo(handle, bar, &mut info) }.unwrap();
        info.rgstate[0] & 1 == 0
    };
    // Nothing to scroll.
    assert_eq!(client(handle), (300 - bar_width(), 200));
    assert_eq!(bars(), wm::WS_VSCROLL);
    assert!(!is_usable(wm::OBJID_VSCROLL));
    ui.length(buttons[0], PropertyId::Height, 500.0);
    ui.settle();
    assert_eq!(client(handle), (300 - bar_width(), 200));
    assert!(is_usable(wm::OBJID_VSCROLL));
    ui.app.perform(buttons[1], &Action::ScrollTo).unwrap();
    assert_eq!(top(&ui, buttons[1]), 150.0);

    ui.set(view, PropertyId::Axis, ScrollAxis::Horizontal);
    ui.length(column, PropertyId::Width, 900.0);
    ui.length(buttons[0], PropertyId::Height, 50.0);
    ui.settle();
    assert_eq!(bars(), wm::WS_HSCROLL);
    assert_eq!(client(handle).0, 300);
    assert!(client(handle).1 < 200);
    let frame = ui.observe(column).window_frame;
    assert_eq!((frame.x, frame.y, frame.width), (0.0, 0.0, 900.0));
    assert_eq!(frame.height, f64::from(client(handle).1));
    let bar = info(handle, wm::SB_HORZ);
    assert_eq!((bar.nMax, bar.nPage, bar.nPos), (899, 300, 0));
    send(handle, wm::WM_HSCROLL, wm::SB_BOTTOM.0 as usize, 0);
    ui.settle();
    assert_eq!(ui.observe(column).window_frame.x, -600.0);
}

/// Windows has 16 bits for a place, and the content is far larger.
#[test]
fn the_content_can_be_far_larger_than_any_window() {
    let ui = Ui::new();
    let first = ui.text(WidgetKind::Button, "First");
    let gap = ui.node(WidgetKind::Row, &[(PropertyId::Height, px(16_000_000.0))]);
    let last = ui.text(WidgetKind::Button, "Last");
    let column = ui.app.create(WidgetKind::Column).unwrap();
    for node in [first, gap, last] {
        handled(ui.app.append(column, node));
    }
    let view = ui.app.create(WidgetKind::ScrollView).unwrap();
    handled(ui.app.append(view, column));
    let window = window_of(&ui, view);
    ui.listen(last, EventKind::Click);
    ui.settle();
    bring_to_front(&ui, window);
    let height = ui.observe(first).frame.height;
    assert_eq!(top(&ui, last), 16_000_000.0 + height);

    // Tab finds it there.
    handled(ui.app.focus(first));
    ui.settle();
    press(&[], VK_TAB);
    ui.wait_for("the last one", || ui.is_focused(last));
    ui.settle();
    assert_eq!(top(&ui, last), 200.0 - height);
    assert_eq!(
        position(&ui, view),
        (16_000_000.0 + 2.0 * height) as i32 - 200
    );
    click(ui.handle(last), 1);
    assert_eq!(ui.events(1), [(last, EventKind::Click, None)]);
    for node in [window, view, column, last] {
        assert!(!ui.app.capture(node).unwrap().png.is_empty());
    }
    assert!(ui.app.capture(first).is_err());
    press(&[VK_SHIFT], VK_TAB);
    ui.wait_for("the first one", || ui.is_focused(first));
    assert_eq!(top(&ui, first), 0.0);
}

#[test]
fn a_node_is_shown_as_soon_as_it_is_made() {
    let ui = Ui::new();
    let list = list(&ui, 20);
    // Before the window is on the screen.
    handled(ui.app.scroll_into_view(list.buttons[10]));
    ui.settle();
    assert_eq!(position(&ui, list.view), 350);
    let last = ui.node(WidgetKind::TextInput, &[(PropertyId::Height, px(50.0))]);
    handled(ui.app.append(list.column, last));
    handled(ui.app.focus(last));
    ui.settle();
    assert_eq!(position(&ui, list.view), 850);
    // Together with a change of the size of all that is above.
    ui.length(list.buttons[0], PropertyId::Height, 400.0);
    handled(ui.app.scroll_into_view(list.buttons[19]));
    handled(ui.app.scroll_into_view(list.buttons[1]));
    ui.settle();
    assert_eq!(top(&ui, list.buttons[1]), 0.0);
    assert_eq!(position(&ui, list.view), 400);
}

#[test]
fn views_in_views_scroll_each_and_cut_off() {
    let ui = Ui::new();
    let outer_list = list(&ui, 10);
    let column = ui.app.create(WidgetKind::Column).unwrap();
    let inner = ui.node(WidgetKind::ScrollView, &[(PropertyId::Height, px(100.0))]);
    let buttons = [(); 6].map(|()| {
        let button = ui.node(WidgetKind::Button, &[(PropertyId::Height, px(40.0))]);
        handled(ui.app.append(column, button));
        button
    });
    handled(ui.app.append(inner, column));
    handled(ui.app.append(outer_list.column, inner));
    ui.settle();
    assert_eq!(parent(ui.handle(buttons[0])), ui.handle(inner));
    assert_eq!(parent(ui.handle(inner)), ui.handle(outer_list.view));
    handled(ui.app.scroll_into_view(buttons[5]));
    ui.settle();
    assert_eq!(position(&ui, inner), 140);
    assert_eq!(position(&ui, outer_list.view), 400);
    let last = ui.observe(buttons[5]);
    assert_eq!((last.window_frame.y, last.frame.y), (160.0, 200.0));
    // What is partly in view is cut off, also in its picture.
    let half = ui.picture(buttons[3]);
    assert_eq!((top(&ui, buttons[3]), half.len()), (80.0, 20));
    assert!(half[0].len() < 300);

    // At its end, the inner one hands the wheel to the outer one.
    let button = ui.handle(buttons[5]);
    wheel(button, wm::WM_MOUSEWHEEL, 120, 0);
    ui.settle();
    assert!(position(&ui, inner) < 140);
    assert_eq!(position(&ui, outer_list.view), 400);
    wheel(button, wm::WM_MOUSEWHEEL, 1200, 0);
    assert_eq!(position(&ui, inner), 0);
    wheel(button, wm::WM_MOUSEWHEEL, 120, 0);
    ui.settle();
    assert!(position(&ui, outer_list.view) < 400);
    assert_eq!(ui.take_events(), []);
}

#[test]
fn the_wheel_scrolls_by_lines_and_by_parts_of_them() {
    let ui = Ui::new();
    let List { view, buttons, .. } = list(&ui, 20);
    let slider = ui.node(WidgetKind::Slider, &[(PropertyId::Number, 30.0.into())]);
    let input = ui.app.create(WidgetKind::TextInput).unwrap();
    let list = ui.app.parent(buttons[0]).unwrap().unwrap();
    handled(ui.app.insert(list, slider, 0));
    handled(ui.app.insert(list, input, 1));
    ui.listen(slider, EventKind::Change);
    ui.settle();
    let handles = [view, buttons[0], slider, input].map(|node| ui.handle(node));
    let mut steps = Vec::new();
    for handle in handles {
        let before = position(&ui, view);
        wheel(handle, wm::WM_MOUSEWHEEL, -120, 0);
        steps.push(position(&ui, view) - before);
    }
    let step = steps[0];
    assert!((20..=150).contains(&step), "{step}");
    assert_eq!(steps, [step; 4]);
    assert_eq!(ui.value(slider, PropertyId::Number), Value::F64(30.0));
    // A touchpad sends small parts, which add up.
    let before = position(&ui, view);
    for _ in 0..120 {
        wheel(handles[1], wm::WM_MOUSEWHEEL, 1, 0);
    }
    let moved = before - position(&ui, view);
    assert!((step - 1..=step).contains(&moved), "{moved} of {step}");
    // For another axis, and what makes things larger elsewhere.
    let before = position(&ui, view);
    let (shift, control) = (4, 8);
    wheel(handles[1], wm::WM_MOUSEWHEEL, -120, shift);
    wheel(handles[1], wm::WM_MOUSEWHEEL, -120, control);
    wheel(handles[1], wm::WM_MOUSEHWHEEL, 120, 0);
    assert_eq!(position(&ui, view), before);

    ui.set(view, PropertyId::Axis, ScrollAxis::Horizontal);
    ui.length(list, PropertyId::Width, 2000.0);
    ui.settle();
    let left = || info(handles[0], wm::SB_HORZ).nPos;
    wheel(handles[1], wm::WM_MOUSEWHEEL, -120, 0);
    assert_eq!(left(), 0);
    wheel(handles[1], wm::WM_MOUSEWHEEL, -120, shift);
    let step = left();
    assert!(step > 0);
    wheel(handles[1], wm::WM_MOUSEHWHEEL, 120, 0);
    assert_eq!(left(), 2 * step);
    wheel(handles[1], wm::WM_MOUSEHWHEEL, -120, 0);
    assert_eq!(left(), step);
    ui.settle();
    assert_eq!(ui.take_events(), []);
}

#[test]
fn the_wheel_goes_first_to_what_is_hosted() {
    let ui = Ui::new();
    let list = list(&ui, 10);
    let style = WINDOW_STYLE((ES_MULTILINE | ES_AUTOVSCROLL) as u32) | WS_TABSTOP | WS_VSCROLL;
    let text = "line\r\n".repeat(30);
    let edit = control("Edit", &text, style, 200.0, 100.0).unwrap();
    let host = ui.app.create(WidgetKind::NativeHost).unwrap();
    handled(ui.app.insert(list.column, host, 0));
    attach(&ui.app, host, edit).unwrap();
    ui.settle();
    bring_to_front(&ui, list.window);
    let first_line = || send(edit, 0x00CE, 0, 0);
    turn_wheel_over(edit);
    ui.wait_for("the text to scroll", || first_line() > 0);
    ui.settle();
    assert_eq!(position(&ui, list.view), 0);
    // The host moves with the content, and is cut off at the edge.
    ui.app.perform(list.buttons[4], &Action::ScrollTo).unwrap();
    ui.settle();
    assert_eq!(position(&ui, list.view), 150);
    assert_eq!(top(&ui, host), -150.0);
    let place = outer(edit);
    assert_eq!(place.right - place.left, 300 - bar_width());
    assert_eq!(place.bottom - place.top, 100);
    turn_wheel_over(ui.handle(list.buttons[2]));
    ui.wait_for("the view to scroll", || position(&ui, list.view) > 150);
}

#[test]
fn tab_shows_what_gets_the_focus() {
    let ui = Ui::new();
    let List {
        window,
        view,
        column,
        buttons,
    } = list(&ui, 20);
    let (around, fields) = two_fields();
    let host = ui.node(WidgetKind::NativeHost, &[(PropertyId::Height, px(900.0))]);
    handled(ui.app.append(column, host));
    attach(&ui.app, host, around).unwrap();
    let flags = wm::SWP_NOSIZE | wm::SWP_NOZORDER;
    // SAFETY: takes a handle and numbers.
    unsafe { wm::SetWindowPos(fields[1], None, 0, 800, 0, 0, flags) }.unwrap();
    ui.settle();
    bring_to_front(&ui, window);
    handled(ui.app.focus(buttons[3]));
    ui.settle();
    assert_eq!(position(&ui, view), 0);
    press(&[], VK_TAB);
    ui.wait_for("the next button", || ui.is_focused(buttons[4]));
    assert_eq!(position(&ui, view), 50);
    press(&[VK_SHIFT], VK_TAB);
    ui.wait_for("the button before", || ui.is_focused(buttons[3]));
    assert_eq!(position(&ui, view), 50);
    ui.app.perform(buttons[19], &Action::Focus).unwrap();
    assert_eq!(position(&ui, view), 800);
    // To the field that has it in a host, not to the host.
    press(&[], VK_TAB);
    ui.wait_for("the first field", || focus() == fields[0]);
    let field = outer(fields[0]);
    assert_eq!(position(&ui, view), 800 + field.bottom - field.top);
    press(&[], VK_TAB);
    ui.wait_for("the second field", || focus() == fields[1]);
    assert_eq!(
        position(&ui, view),
        800 + 800 + outer(fields[1]).bottom - outer(fields[1]).top
    );

    // The focus that a moved node keeps does not scroll.
    ui.app.perform(buttons[19], &Action::Focus).unwrap();
    send(ui.handle(view), wm::WM_VSCROLL, wm::SB_TOP.0 as usize, 0);
    handled(ui.app.insert(column, buttons[19], 18));
    ui.settle();
    assert!(ui.is_focused(buttons[19]));
    assert_eq!(position(&ui, view), 0);
}

#[test]
fn the_keys_scroll_where_no_control_takes_them() {
    let ui = Ui::new();
    let List {
        window,
        view,
        column,
        buttons,
    } = list(&ui, 20);
    let input = ui.node(WidgetKind::TextInput, &[(PropertyId::Value, "Text".into())]);
    handled(ui.app.append(column, input));
    ui.settle();
    bring_to_front(&ui, window);
    handled(ui.app.focus(buttons[0]));
    ui.settle();
    let scrolled = |what: &str, is_so: &dyn Fn(i32) -> bool| {
        ui.wait_for(what, || is_so(position(&ui, view)));
    };
    press(&[], VK_NEXT);
    scrolled("a page", &|at| at > 100 && at < 200);
    press(&[], VK_PRIOR);
    scrolled("back", &|at| at == 0);
    press(&[], VK_END);
    let end = 1000 + ui.observe(input).frame.height as i32 - 200;
    scrolled("the end", &|at| at == end);
    press(&[], VK_HOME);
    scrolled("the start", &|at| at == 0);
    assert!(ui.is_focused(buttons[0]));
    // Of a TextInput only those for a page.
    ui.app.perform(input, &Action::Focus).unwrap();
    assert_eq!(position(&ui, view), end);
    press(&[], VK_HOME);
    ui.wait_for("the caret", || selection(ui.handle(input)) == (0, 0));
    assert_eq!(position(&ui, view), end);
    press(&[], VK_PRIOR);
    scrolled("a page back", &|at| at < end);

    // With nothing in it that takes the focus, Tab goes to the view itself, and
    // the arrows scroll too.
    for button in &buttons {
        ui.set(*button, PropertyId::Enabled, false);
    }
    ui.set(input, PropertyId::Enabled, false);
    let above = ui.text(WidgetKind::Button, "Above");
    let around = ui.node(
        WidgetKind::Column,
        &[(PropertyId::Align, Align::Stretch.into())],
    );
    handled(ui.app.append(around, above));
    handled(ui.app.append(around, view));
    ui.set(view, PropertyId::Grow, 1.0);
    handled(ui.app.append(window, around));
    send(ui.handle(view), wm::WM_VSCROLL, wm::SB_TOP.0 as usize, 0);
    handled(ui.app.focus(above));
    ui.settle();
    press(&[], VK_TAB);
    ui.wait_for("the view", || focus() == ui.handle(view));
    assert!(!ui.is_focused(view));
    press(&[], VK_DOWN);
    scrolled("a line", &|at| at > 0 && at < 50);
    let line = position(&ui, view);
    press(&[], VK_LEFT);
    press(&[], VK_RIGHT);
    press(&[], VK_DOWN);
    scrolled("two lines", &|at| at == 2 * line);
    press(&[], VK_UP);
    press(&[], VK_UP);
    press(&[], VK_UP);
    scrolled("the top", &|at| at == 0);
    press(&[], VK_TAB);
    ui.wait_for("out of it", || ui.is_focused(above));
    // Not where something takes it, and not where nothing scrolls.
    ui.set(input, PropertyId::Enabled, true);
    ui.settle();
    press(&[], VK_TAB);
    ui.wait_for("the input", || ui.is_focused(input));
    handled(ui.app.destroy(input));
    for button in &buttons[1..] {
        handled(ui.app.destroy(*button));
    }
    let below = ui.text(WidgetKind::Button, "Below");
    handled(ui.app.append(around, below));
    handled(ui.app.focus(above));
    ui.settle();
    press(&[], VK_TAB);
    ui.wait_for("past it", || ui.is_focused(below));
}

#[test]
fn a_control_that_moves_into_a_view_or_out_of_it_keeps_its_state() {
    let ui = Ui::new();
    let input = ui.node(
        WidgetKind::TextInput,
        &[(PropertyId::Value, "Hello".into())],
    );
    let row = ui.app.create(WidgetKind::Row).unwrap();
    handled(ui.app.append(row, input));
    let views = [(); 2].map(|()| {
        let view = ui.node(WidgetKind::ScrollView, &[(PropertyId::Height, px(60.0))]);
        let column = ui.app.create(WidgetKind::Column).unwrap();
        handled(ui.app.append(view, column));
        (view, column)
    });
    let (window, column) = ui.window(&[row, views[0].0, views[1].0]);
    ui.listen(input, EventKind::Change);
    ui.settle();
    bring_to_front(&ui, window);
    handled(ui.app.focus(input));
    ui.settle();
    type_text(" you");
    let change = |text: &str| (input, EventKind::Change, Some(Value::String(text.into())));
    ui.events(4);
    let handle = ui.handle(input);
    select(handle, 7, 2);
    // Into one, into another, and out again; its Row with it.
    let places = [
        (row, views[0].1, views[0].0),
        (input, views[1].1, views[1].0),
        (input, column, window),
        (views[1].0, views[0].1, views[0].0),
        (input, views[1].1, views[1].0),
        (views[1].0, column, window),
    ];
    for (index, (node, into, view)) in places.into_iter().enumerate() {
        handled(ui.app.append(into, node));
        ui.settle();
        assert_eq!(ui.handle(input), handle, "{index}");
        let moved = if node == row { input } else { node };
        assert_eq!(parent(ui.handle(moved)), ui.handle(view), "{index}");
        assert!(ui.is_focused(input), "{index}");
        assert_eq!(selection(handle), (2, 7), "{index}");
        assert_eq!(content(handle), "Hello you", "{index}");
    }
    assert_eq!(ui.take_events(), []);
    // The user goes on.
    assert_ne!(send(handle, EM_CANUNDO, 0, 0), 0);
    type_text("y");
    assert_eq!(ui.events(1), [change("Heyou")]);
    send(handle, EM_UNDO, 0, 0);
    assert_eq!(ui.events(1), [change("Hello you")]);

    // One that has not the focus does not take it, and in a window behind it is
    // there when the user comes back.
    let button = ui.text(WidgetKind::Button, "Button");
    ui.listen(button, EventKind::Click);
    handled(ui.app.append(views[0].1, button));
    ui.settle();
    assert!(ui.is_focused(input));
    handled(ui.app.focus(button));
    ui.settle();
    handled(ui.app.append(column, button));
    ui.settle();
    assert!(ui.is_focused(button));
    press(&[], VK_SPACE);
    assert_eq!(ui.events(1), [(button, EventKind::Click, None)]);
    let (other, _) = ui.window(&[]);
    ui.settle();
    bring_to_front(&ui, other);
    handled(ui.app.append(views[0].1, button));
    ui.settle();
    assert!(ui.is_focused(button));
    bring_to_front(&ui, window);
    ui.wait_for("the focus is back", || focus() == ui.handle(button));
}

/// Windows would leave it where it was.
#[test]
fn the_list_of_a_select_closes_as_its_view_scrolls() {
    let ui = Ui::new();
    let list = list(&ui, 20);
    let select = ui.app.create(WidgetKind::Select).unwrap();
    let options: nativane_core::Strings = ["one", "two"].into_iter().collect();
    ui.set(select, PropertyId::Options, options);
    ui.set(select, PropertyId::Value, "one");
    ui.listen(select, EventKind::Change);
    handled(ui.app.insert(list.column, select, 0));
    ui.settle();
    bring_to_front(&ui, list.window);
    let combo = ui.handle(select);
    assert_eq!(parent(combo), ui.handle(list.view));
    let open = || {
        handled(ui.app.focus(select));
        ui.settle();
        send(combo, wm::CB_SHOWDROPDOWN, 1, 0);
        ui.settle();
        assert_ne!(send(combo, wm::CB_GETDROPPEDSTATE, 0, 0), 0);
        send(combo, wm::WM_KEYDOWN, VK_DOWN.0.into(), 0);
    };
    let is_closed = || send(combo, wm::CB_GETDROPPEDSTATE, 0, 0) == 0;
    open();
    ui.app.perform(list.buttons[9], &Action::ScrollTo).unwrap();
    ui.settle();
    assert!(is_closed());
    open();
    ui.set(list.view, PropertyId::Visible, false);
    ui.settle();
    assert!(is_closed());
    ui.set(list.view, PropertyId::Visible, true);
    ui.settle();
    open();
    let column = ui.app.create(WidgetKind::Column).unwrap();
    handled(ui.app.append(column, select));
    handled(ui.app.append(column, list.view));
    handled(ui.app.append(list.window, column));
    ui.settle();
    assert!(is_closed());
    assert!(ui.is_focused(select));
    assert_eq!(ui.take_events(), []);
    assert_eq!(
        ui.value(select, PropertyId::Value),
        Value::String("one".into())
    );
    // The wheel over it scrolls the view, and it does not change.
    handled(ui.app.insert(list.column, select, 0));
    ui.settle();
    ui.app.perform(select, &Action::ScrollTo).unwrap();
    wheel(combo, wm::WM_MOUSEWHEEL, -120, 0);
    assert!(position(&ui, list.view) > 0);
    assert_eq!(ui.take_events(), []);
}

#[test]
fn a_hosted_window_keeps_the_focus_as_its_host_moves() {
    let ui = Ui::new();
    let (around, fields) = two_fields();
    let host = ui.app.create(WidgetKind::NativeHost).unwrap();
    attach(&ui.app, host, around).unwrap();
    let list = list(&ui, 3);
    handled(ui.app.insert(list.column, host, 0));
    ui.settle();
    bring_to_front(&ui, list.window);
    // SAFETY: takes a handle.
    unsafe { SetFocus(Some(fields[1])) }.unwrap();
    let column = ui.app.create(WidgetKind::Column).unwrap();
    handled(ui.app.append(column, host));
    handled(ui.app.append(column, list.view));
    handled(ui.app.append(list.window, column));
    ui.settle();
    assert_eq!(parent(ui.handle(host)), ui.handle(list.window));
    assert_eq!(parent(around), ui.handle(host));
    assert_eq!(focus(), fields[1]);
    assert!(ui.is_focused(host));
}

#[test]
fn a_drag_of_a_slider_ends_when_it_gets_into_a_view() {
    let ui = Ui::new();
    let slider = ui.node(WidgetKind::Slider, &[(PropertyId::Width, px(200.0))]);
    let view = ui.node(WidgetKind::ScrollView, &[(PropertyId::Height, px(60.0))]);
    let content = ui.app.create(WidgetKind::Column).unwrap();
    handled(ui.app.append(view, content));
    let (window, _) = ui.window(&[slider, view]);
    ui.listen(slider, EventKind::Change);
    ui.settle();
    bring_to_front(&ui, window);
    let place = outer(ui.handle(slider));
    let y = (place.top + place.bottom) / 2;
    let trackbar = ui.handle(slider);
    let places = [place.left + 9, place.left + 100, place.left + 150];
    drag(&ui, &places.map(|x| (x, y)), |index| match index {
        0 => ui.wait_for("the drag", || capture() == trackbar),
        1 => {
            ui.wait_for("a value", || {
                ui.value(slider, PropertyId::Number) != Value::F64(0.0)
            });
            ui.settle();
            handled(ui.app.append(content, slider));
            ui.settle();
            assert!(capture().is_invalid());
            ui.take_events();
        }
        _ => ui.settle(),
    });
    assert_eq!(ui.take_events(), []);
    assert!(ui.is_focused(slider));
    let Value::F64(value) = ui.value(slider, PropertyId::Number) else {
        panic!("no number");
    };
    press(&[], VK_RIGHT);
    let change = |value| (slider, EventKind::Change, Some(Value::F64(value)));
    assert_eq!(ui.events(1), [change(value + 1.0)]);
}

/// Where the thumb of the vertical bar of a view is, on the screen, and how long
/// its way is.
fn thumb(view: HWND) -> ((i32, i32), i32) {
    let mut info = wm::SCROLLBARINFO {
        cbSize: size_of::<wm::SCROLLBARINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` says how large it is, and is there for the call to write into.
    unsafe { wm::GetScrollBarInfo(view, wm::OBJID_VSCROLL, &mut info) }.unwrap();
    let bar = info.rcScrollBar;
    let middle = (info.xyThumbTop + info.xyThumbBottom) / 2;
    let way = bar.bottom - bar.top - 2 * info.dxyLineButton;
    let place = ((bar.left + bar.right) / 2, bar.top + middle);
    (place, way - (info.xyThumbBottom - info.xyThumbTop))
}

/// Does something while the user drags the bar of a view. The loop is that of
/// Windows then, and `during` runs on a thread of its own. It gets the place of the
/// thumb and how far it can go. Afterwards the user lets go.
fn drag_bar(ui: &Ui, view: HWND, during: impl FnOnce((i32, i32), i32) + Send + 'static) {
    let ((x, y), way) = thumb(view);
    let (raw, own) = (view.0 as isize, thread());
    let is_over = Arc::new(AtomicBool::new(false));
    let over = Arc::clone(&is_over);
    move_pointer(x, y);
    let user = std::thread::spawn(move || {
        press_button(true);
        // Else the test would not end.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            until("the drag", || {
                capture_of(own) == HWND(raw as *mut _) && !capture_of(own).is_invalid()
            });
            during((x, y), way);
        }));
        press_button(false);
        over.store(true, Ordering::SeqCst);
        result.unwrap();
    });
    ui.wait_for("the end of the drag", || {
        is_over.load(Ordering::SeqCst) && capture().is_invalid()
    });
    user.join().unwrap();
    ui.settle();
}

/// Waits on another thread.
#[track_caller]
fn until(what: &str, is_done: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !is_done() {
        assert!(Instant::now() < deadline, "never: {what}");
        std::thread::yield_now();
    }
}

/// What has the mouse in another thread.
fn capture_of(thread: u32) -> HWND {
    let mut info = wm::GUITHREADINFO {
        cbSize: size_of::<wm::GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` says how large it is, and is there for the call to write into.
    let _ = unsafe { wm::GetGUIThreadInfo(thread, &mut info) };
    info.hwndCapture
}

/// Runs something in a turn while the bar is dragged, and waits for that on the
/// thread of the user.
fn in_a_turn(poster: &Poster, view: isize, work: impl FnOnce(&Application) + Send + 'static) {
    let (sender, done) = channel();
    poster
        .post(move |app| {
            sender.send(capture() == HWND(view as *mut _)).unwrap();
            work(app);
        })
        .unwrap();
    let is_dragging = done.recv_timeout(Duration::from_secs(10));
    assert_eq!(is_dragging, Ok(true), "the turn has waited for the user");
}

#[test]
fn turns_go_on_while_the_bar_is_dragged() {
    let ui = Ui::new();
    let List {
        window,
        view,
        buttons,
        ..
    } = list(&ui, 20);
    ui.settle();
    bring_to_front(&ui, window);
    let handle = ui.handle(view);
    let raw = handle.0 as isize;
    let poster = ui.app.poster();
    let first = buttons[0];
    drag_bar(&ui, handle, move |(x, y), way| {
        let at = || info(HWND(raw as *mut _), wm::SB_VERT).nPos;
        move_pointer(x, y + way / 2);
        until("the middle", || (350..450).contains(&at()));
        // The content gets longer meanwhile.
        in_a_turn(&poster, raw, move |app| {
            app.set(first, PropertyId::Height, px(250.0)).unwrap();
        });
        until("the new end", || {
            info(HWND(raw as *mut _), wm::SB_VERT).nMax == 1199
        });
        // For Windows the way of the thumb ends where it did when the drag began.
        move_pointer(x, y + way + 10);
        until("the end", || at() == 800);
    });
    assert_eq!(position(&ui, view), 800);
    send(handle, wm::WM_VSCROLL, wm::SB_BOTTOM.0 as usize, 0);
    assert_eq!(position(&ui, view), 1000);
    assert_eq!(top(&ui, buttons[19]), 150.0);
}

#[test]
fn a_view_that_goes_while_its_bar_is_dragged_ends_the_drag() {
    for how in ["hidden", "moved", "destroyed"] {
        let ui = Ui::new();
        let List { window, view, .. } = list(&ui, 20);
        let column = ui.app.create(WidgetKind::Column).unwrap();
        ui.set(view, PropertyId::Height, px(100.0));
        let other = ui.node(WidgetKind::ScrollView, &[(PropertyId::Height, px(50.0))]);
        let button = ui.text(WidgetKind::Button, "Button");
        ui.listen(button, EventKind::Click);
        for node in [view, button, other] {
            handled(ui.app.append(column, node));
        }
        handled(ui.app.append(window, column));
        ui.settle();
        bring_to_front(&ui, window);
        let handle = ui.handle(view);
        let raw = handle.0 as isize;
        let poster = ui.app.poster();
        let own = thread();
        drag_bar(&ui, handle, move |(x, y), way| {
            move_pointer(x, y + way / 2);
            until("the middle", || {
                info(HWND(raw as *mut _), wm::SB_VERT).nPos > 200
            });
            in_a_turn(&poster, raw, move |app| match how {
                "hidden" => app.set(view, PropertyId::Visible, false).unwrap(),
                "moved" => app.append(other, view).unwrap(),
                _ => app.destroy(view).unwrap(),
            });
            until("the end", || capture_of(own).is_invalid());
        });
        click(ui.handle(button), 1);
        assert_eq!(ui.events(1), [(button, EventKind::Click, None)], "{how}");
        if how != "destroyed" {
            ui.set(view, PropertyId::Visible, true);
            ui.settle();
            assert!(position(&ui, view) > 200, "{how}");
        }
    }
}

#[test]
fn a_disabled_view_scrolls_and_a_covered_control_is_not_clicked() {
    let ui = Ui::new();
    let List {
        window,
        view,
        column,
        buttons,
    } = list(&ui, 20);
    ui.set(view, PropertyId::Enabled, false);
    ui.settle();
    bring_to_front(&ui, window);
    wheel(ui.handle(view), wm::WM_MOUSEWHEEL, -120, 0);
    assert!(position(&ui, view) > 0);
    // SAFETY: takes a handle.
    let is_enabled = |node| unsafe { IsWindowEnabled(ui.handle(node)) }.as_bool();
    assert!(!is_enabled(buttons[0]) && is_enabled(view));
    // What sticks out of the view across is cut off at the bar.
    ui.set(view, PropertyId::Enabled, true);
    ui.length(column, PropertyId::Width, 600.0);
    ui.length(view, PropertyId::Width, 200.0);
    ui.length(view, PropertyId::Height, 150.0);
    let around = ui.app.create(WidgetKind::Column).unwrap();
    handled(ui.app.append(around, view));
    handled(ui.app.append(window, around));
    ui.settle();
    let main = ui.handle(window);
    let row = (position(&ui, view) + 100) / 50;
    let button = ui.handle(buttons[row as usize]);
    assert_eq!(outer(button).right - outer(button).left, 600);
    assert_eq!(under(main, 200 - bar_width() - 2, 100), button);
    assert_eq!(under(main, 200 - bar_width() + 2, 100), ui.handle(view));
    assert_eq!(under(main, 202, 100), main);
    assert_eq!(under(main, 100, 152), main);
}

/// The numbers of the core are the same at another scale, and so is the position.
#[test]
fn another_scale_keeps_what_is_in_view() {
    let ui = Ui::new();
    let List {
        window,
        view,
        buttons,
        ..
    } = list(&ui, 40);
    ui.settle();
    ui.app.perform(buttons[20], &Action::ScrollTo).unwrap();
    ui.settle();
    assert_eq!(position(&ui, view), 850);
    let before = top(&ui, buttons[18]);
    for dpi in [144, 192, 120, 96] {
        rescale(&ui, window, dpi);
        ui.settle();
        let now = top(&ui, buttons[18]);
        assert!((now - before).abs() <= 1.0, "{now} at {dpi}, not {before}");
        assert_eq!(position(&ui, view), (850 * dpi as i32 + 48) / 96, "{dpi}");
        // Where Windows has it.
        let handle = ui.handle(buttons[18]);
        let below = outer(handle).top - outer(ui.handle(view)).top;
        assert_eq!(below, (now * f64::from(dpi) / 96.0).round() as i32, "{dpi}");
    }
}

/// The colours of the bar of a view, from its dark or light parts, and those beside.
fn bar_colors(ui: &Ui, view: NodeId) -> Vec<[u8; 3]> {
    let picture = ui.picture(view);
    let from = picture[0].len() - bar_width() as usize;
    let rows = picture.iter().map(|row| row[from + 2..].to_vec());
    let mut colors: Vec<_> = rows.flatten().collect();
    colors.sort_unstable();
    colors.dedup();
    colors
}

#[test]
fn the_bar_is_dark_where_the_window_is() {
    let brightness = |color: &[u8; 3]| color.iter().map(|part| u32::from(*part)).sum::<u32>() / 3;
    let ui = Ui::dark();
    let List { view, .. } = list(&ui, 20);
    ui.settle();
    let dark = bar_colors(&ui, view);
    let darkest = dark.iter().map(brightness).min().unwrap();
    assert!(darkest < 64, "{dark:?}");
    let track = ui.picture(view);
    let track = track[150][track[150].len() - 8];
    assert!(brightness(&track) < 100, "the track is {track:?}");
    ui.choose_dark(false);
    let track = ui.picture(view);
    let track = track[150][track[150].len() - 8];
    assert!(brightness(&track) > 200, "the track is {track:?}");
}

#[test]
fn the_bar_can_be_seen_in_a_contrast_theme() {
    let ui = Ui::high_contrast();
    let List { view, buttons, .. } = list(&ui, 20);
    ui.settle();
    assert!(bar_colors(&ui, view).len() > 1);
    for button in &buttons[1..] {
        handled(ui.app.destroy(*button));
    }
    ui.settle();
    assert_eq!(client(ui.handle(view)).0, 300 - bar_width());
}

/// What leaves the view and comes back is drawn as it was, and nothing of it is left
/// behind.
#[test]
fn a_picture_is_the_same_after_scrolling_there_and_back() {
    let ui = Ui::new();
    let List {
        view,
        column,
        buttons,
        ..
    } = list(&ui, 20);
    let input = ui.node(WidgetKind::TextInput, &[(PropertyId::Value, "Text".into())]);
    let slider = ui.app.create(WidgetKind::Slider).unwrap();
    let toggle = ui.text(WidgetKind::Toggle, "Toggle");
    let checkbox = ui.text(WidgetKind::Checkbox, "Checkbox");
    let label = ui.text(WidgetKind::Label, "Label");
    for node in [input, slider, toggle, checkbox, label] {
        handled(ui.app.insert(column, node, 1));
    }
    ui.settle();
    let before = ui.picture(view);
    ui.app.perform(slider, &Action::ScrollTo).unwrap();
    for _ in 0..7 {
        wheel(ui.handle(view), wm::WM_MOUSEWHEEL, -37, 0);
        ui.settle();
    }
    assert!(ui.picture(view) != before);
    ui.app.perform(buttons[19], &Action::ScrollTo).unwrap();
    ui.settle();
    ui.app.perform(buttons[0], &Action::ScrollTo).unwrap();
    ui.settle();
    assert!(ui.picture(view) == before, "it looks different");
}

/// A minimized window draws in another way.
#[test]
fn a_minimized_window_shows_its_views_as_before() {
    let ui = Ui::new();
    let List {
        window,
        view,
        buttons,
        ..
    } = list(&ui, 20);
    ui.settle();
    ui.app.perform(buttons[7], &Action::ScrollTo).unwrap();
    ui.settle();
    let before = ui.picture(view);
    let handle = ui.handle(window);
    // SAFETY: takes a handle.
    let _ = unsafe { wm::ShowWindow(handle, wm::SW_MINIMIZE) };
    ui.settle();
    assert_eq!(ui.observe(buttons[7]).window_frame.y, 150.0);
    let after = ui.picture(view);
    let differing = before
        .iter()
        .flatten()
        .zip(after.iter().flatten())
        .filter(|(one, other)| one != other);
    assert_eq!(differing.count(), 0);
}

/// A screen reader finds the name of a view, and what is in it.
#[test]
fn a_view_has_a_name_and_its_controls() {
    let ui = Ui::new();
    let List { view, buttons, .. } = list(&ui, 20);
    ui.set(view, PropertyId::AccessibleLabel, "Lines");
    ui.settle();
    // SAFETY: the class is that of the interface.
    let automation: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }.unwrap();
    // SAFETY: calls of an interface that is there.
    unsafe {
        let element = automation.ElementFromHandle(ui.handle(view)).unwrap();
        assert_eq!(element.CurrentName().unwrap(), "Lines");
        let far = automation
            .ElementFromHandle(ui.handle(buttons[19]))
            .unwrap();
        assert_eq!(far.CurrentName().unwrap(), "Button 19");
    }
}

#[test]
fn the_keys_of_a_view_give_no_other_control_a_bar() {
    let ui = Ui::new();
    let controls = [
        (WidgetKind::Button, EventKind::Click),
        (WidgetKind::Checkbox, EventKind::Change),
        (WidgetKind::Toggle, EventKind::Change),
    ]
    .map(|(kind, event)| {
        let node = ui.text(kind, "Press");
        ui.listen(node, event);
        node
    });
    let (window, _) = ui.window(&controls);
    ui.settle();
    bring_to_front(&ui, window);
    // The style, and what Windows knows of a vertical bar.
    let style = |node| {
        let mut bar = wm::SCROLLINFO {
            cbSize: size_of::<wm::SCROLLINFO>() as u32,
            fMask: wm::SIF_RANGE | wm::SIF_PAGE,
            ..Default::default()
        };
        // SAFETY: takes a handle, and `bar` says how large it is.
        unsafe {
            let found = wm::GetScrollInfo(ui.handle(node), wm::SB_VERT, &mut bar);
            let style = wm::GetWindowLongPtrW(ui.handle(node), wm::GWL_STYLE);
            (style, found.ok().map(|()| (bar.nMax, bar.nPage)))
        }
    };
    for node in controls {
        handled(ui.app.focus(node));
        ui.settle();
        let before = style(node);
        for key in [VK_NEXT, VK_PRIOR, VK_END, VK_HOME] {
            press(&[], key);
        }
        // Keys come in their order: with this one, those before it have been.
        press(&[], VK_SPACE);
        assert_eq!(ui.events(1).len(), 1);
        // Windows shows a bar once the frame changes.
        ui.length(node, PropertyId::Width, 150.0);
        ui.settle();
        assert_eq!(style(node), before);
    }
    // A bar that is set can be seen this way, so that the above says something.
    let before = style(controls[0]);
    let bar = wm::SCROLLINFO {
        cbSize: size_of::<wm::SCROLLINFO>() as u32,
        fMask: wm::SIF_RANGE | wm::SIF_PAGE | wm::SIF_DISABLENOSCROLL,
        nPage: 20,
        ..Default::default()
    };
    // SAFETY: takes a handle, and `bar` says how large it is.
    unsafe { SetScrollInfo(ui.handle(controls[0]), wm::SB_VERT, &bar, true) };
    assert_ne!(style(controls[0]), before);
}

#[test]
fn a_disabled_view_keeps_the_focus_that_tab_gave_it() {
    let ui = Ui::new();
    let List { window, view, .. } = list(&ui, 20);
    ui.set(view, PropertyId::Enabled, false);
    let above = ui.text(WidgetKind::Button, "Above");
    let around = ui.node(
        WidgetKind::Column,
        &[(PropertyId::Align, Align::Stretch.into())],
    );
    handled(ui.app.append(around, above));
    handled(ui.app.append(around, view));
    ui.set(view, PropertyId::Grow, 1.0);
    handled(ui.app.append(window, around));
    ui.settle();
    bring_to_front(&ui, window);
    handled(ui.app.focus(above));
    ui.settle();
    press(&[], VK_TAB);
    ui.wait_for("the view", || focus() == ui.handle(view));
    // Any change of the interface.
    ui.set(above, PropertyId::Text, "Still above");
    ui.settle();
    assert_eq!(focus(), ui.handle(view));
    press(&[], VK_DOWN);
    ui.wait_for("a line", || position(&ui, view) > 0);
}

/// Not a test: how long a step of the wheel takes. To be taken out again.
#[test]
fn measure_a_step_of_the_wheel() {
    use std::io::Write;
    for count in [1_000, 9_500] {
        let ui = Ui::new();
        let view = ui.app.create(WidgetKind::ScrollView).unwrap();
        let column = ui.app.create(WidgetKind::Column).unwrap();
        for index in 0..count {
            let check = ui.text(WidgetKind::Checkbox, &format!("Check box {index}"));
            handled(ui.app.append(column, check));
        }
        handled(ui.app.append(view, column));
        window_of(&ui, view);
        ui.settle();
        let handle = ui.handle(view);
        let mut times: Vec<Duration> = (0..41)
            .map(|step| {
                let amount = if step % 2 == 0 { -120 } else { 120 };
                let start = Instant::now();
                wheel(handle, wm::WM_MOUSEWHEEL, amount, 0);
                start.elapsed()
            })
            .collect();
        times.sort();
        let line = format!("MEASURE {count} controls: median {:?}\n", times[20]);
        // Not captured, unlike what the macros print.
        std::io::stderr().write_all(line.as_bytes()).unwrap();
    }
}
