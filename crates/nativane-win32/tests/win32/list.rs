//! Lists with real controls in their rows: where these are, also at the end of more pixels
//! than fit into the messages of Windows, which windows there are, and what the keyboard
//! and the mouse do. What the rows are is tested without a screen, in the crate `nativane`
//! and the conformance suite.

use std::sync::mpsc::channel;
use std::time::Duration;

use nativane_core::{Action, Align, EventKind, NodeId, PropertyId, Value, WidgetKind};
use nativane_win32::windows::Win32::Foundation::{HWND, LPARAM, RECT};
use nativane_win32::windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use nativane_win32::windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomationElement, IUIAutomationLegacyIAccessiblePattern,
    ROLE_SYSTEM_ROW, TreeScope_Children, UIA_LegacyIAccessiblePatternId,
    UIA_LegacyIAccessibleRolePropertyId, UIA_ListControlTypeId, UIA_ListItemControlTypeId,
    UIA_PositionInSetPropertyId, UIA_SizeOfSetPropertyId,
};
use nativane_win32::windows::Win32::UI::Controls::TBM_GETTHUMBRECT;
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetFocus, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_NEXT,
    VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::windows::core::BOOL;

use crate::common::layout::rescale;
use crate::common::list::*;
use crate::common::menu;
use crate::common::scrolling::{bar_width, px};
use crate::common::table::{Records as TableRecords, record};
use crate::scrolling::until;
use crate::support::{Ui, client, content, handled, outer, select, send};
use crate::user::{bring_to_front, click, drag, middle, press, turn_wheel_over, type_text};

fn position(ui: &Ui, list: NodeId) -> i32 {
    let mut info = wm::SCROLLINFO {
        cbSize: size_of::<wm::SCROLLINFO>() as u32,
        fMask: wm::SIF_ALL,
        ..Default::default()
    };
    // SAFETY: `info` says how large it is, and is there for the call to write into.
    unsafe { wm::GetScrollInfo(ui.handle(list), wm::SB_VERT, &mut info) }.unwrap();
    info.nPos
}

/// Scrolls to a place as the user does who lets go of the thumb of the bar there.
fn drop_thumb(ui: &Ui, list: NodeId, way: wm::SCROLLBAR_COMMAND) {
    send(ui.handle(list), wm::WM_VSCROLL, way.0 as usize, 0);
    ui.settle();
}

fn parent(window: HWND) -> HWND {
    // SAFETY: takes a handle.
    unsafe { wm::GetAncestor(window, wm::GA_PARENT) }
}

fn is_visible(window: HWND) -> bool {
    // SAFETY: takes a handle.
    unsafe { wm::IsWindowVisible(window) }.as_bool()
}

fn is_window(window: HWND) -> bool {
    // SAFETY: takes a handle.
    unsafe { wm::IsWindow(Some(window)) }.as_bool()
}

fn focus() -> HWND {
    // SAFETY: takes nothing.
    unsafe { GetFocus() }
}

/// All windows of this thread, with those that nobody sees.
fn windows() -> usize {
    unsafe extern "system" fn count(_: HWND, number: LPARAM) -> BOOL {
        // SAFETY: the caller has given its own number, which lives until all are counted.
        unsafe { *(number.0 as *mut usize) += 1 };
        true.into()
    }
    unsafe extern "system" fn count_in(window: HWND, number: LPARAM) -> BOOL {
        // SAFETY: as above.
        unsafe {
            let _ = count(window, number);
            let _ = wm::EnumChildWindows(Some(window), Some(count), number);
        }
        true.into()
    }
    let mut number = 0_usize;
    let place = LPARAM(&raw mut number as isize);
    // SAFETY: the number lives until the call returns.
    let _ = unsafe { wm::EnumThreadWindows(crate::support::thread(), Some(count_in), place) };
    number
}

#[test]
fn rows_are_exact_at_the_end_of_all_pixels_that_there_may_be() {
    let ui = Ui::new();
    let scene = scene(&ui, 100_000, 300.0, WidgetKind::Button, Align::Center);
    let top = ui.observe(scene.list).window_frame.y;
    // The one with the focus stays, and says where it is.
    let kept = scene.row(0);
    ui.app.perform(kept.other, &Action::Focus).unwrap();
    scene.scroll_to(&ui, 99_999);
    // The row is higher than the view, which shows its beginning, and then its end.
    assert_eq!(position(&ui, scene.list), 29_999_700);
    drop_thumb(&ui, scene.list, wm::SB_BOTTOM);
    assert_eq!(position(&ui, scene.list), 29_999_800);
    let last = scene.row(99_999);
    let observed = ui.observe(last.row);
    assert_eq!(observed.frame.y, 29_999_700.0);
    assert_eq!(observed.window_frame.y, top + 200.0 - 300.0);
    assert_eq!(observed.frame.height, 300.0);
    // Where Windows has it.
    let button = outer(ui.handle(last.other));
    let below = button.top - outer(ui.handle(scene.list)).top;
    let expected = ui.observe(last.other).window_frame.y - top;
    assert_eq!(f64::from(below), expected);
    let observed = ui.observe(kept.row);
    assert_eq!(observed.frame.y, 0.0);
    assert_eq!(observed.window_frame.y, top - 29_999_800.0);
    assert!(ui.is_focused(kept.other));
    assert!(ui.app.is_out_of_view(kept.other).unwrap());
    // Its keys still reach it, and Tab goes on from its last control to what is in view.
    bring_to_front(&ui, scene.window);
    ui.listen(kept.other, EventKind::Click);
    press(&[], VK_SPACE);
    assert_eq!(ui.events(1), [(kept.other, EventKind::Click, None)]);
    press(&[], VK_TAB);
    ui.wait_for("Tab", || ui.is_focused(last.check));
    ui.settle();
    ui.listen(last.other, EventKind::Click);
    click(ui.handle(last.other), 1);
    assert_eq!(ui.events(1), [(last.other, EventKind::Click, None)]);
}

/// The scale is the largest that Windows has, and the rows are as high as the core allows.
#[test]
fn the_last_row_is_reached_at_each_scale() {
    let ui = Ui::new();
    let scene = scene(&ui, 800_000, 40.0, WidgetKind::Button, Align::Center);
    scene.scroll_to(&ui, 799_999);
    for dpi in [96, 120, 144, 192, 480] {
        if dpi == 480 {
            // Larger than the screen, so Windows is only told.
            let handle = ui.handle(scene.window);
            let place = outer(handle);
            let both = (dpi | dpi << 16) as usize;
            send(handle, wm::WM_DPICHANGED, both, &raw const place as isize);
        } else {
            rescale(&ui, scene.window, dpi);
        }
        ui.settle();
        drop_thumb(&ui, scene.list, wm::SB_BOTTOM);
        let scale = f64::from(dpi) / 96.0;
        let end = (799_995.0 * 40.0 * scale).round() as i32;
        assert!(
            (position(&ui, scene.list) - end).abs() <= 1,
            "{} at {dpi}, not {end}",
            position(&ui, scene.list)
        );
        let last = scene.row(799_999);
        let (list, row) = (
            outer(ui.handle(scene.list)),
            outer(parent(ui.handle(last.check))),
        );
        assert_eq!(row.bottom, list.bottom, "at {dpi}");
        assert!((f64::from(row.bottom - row.top) - 40.0 * scale).abs() <= 1.0);
        let button = ui.observe(last.other).window_frame;
        let shown = outer(ui.handle(last.other));
        let below = f64::from(shown.top - list.top) / scale;
        let expected = button.y - ui.observe(scene.list).window_frame.y;
        assert!((below - expected).abs() <= 1.0, "{below} {expected}");
    }
}

/// A process may have 10,000 windows.
#[test]
fn only_rows_near_the_view_have_windows_and_none_is_left_of_the_others() {
    let ui = Ui::new();
    let scene = scene(&ui, 100_000, 5.0, WidgetKind::Button, Align::Center);
    let list = ui.handle(scene.list);
    // 40 rows in view, with the window around each and two controls in it. At first there
    // is a margin of 40 on one side.
    scene.scroll_to(&ui, 50_000);
    let most = 40 * 5 * 3;
    let there = windows();
    assert!(there > 40 * 3, "{there}");
    assert!(there < most + 20, "{there}");
    // More than 10,000 rows come and go, in steps of the wheel, pages and jumps.
    let before = scene.records.count_built();
    let mut largest = 0;
    let mut n = 0;
    while scene.records.count_built() - before < 10_000 {
        match n % 3 {
            0 => drop_thumb(&ui, scene.list, wm::SB_PAGEDOWN),
            1 => {
                let step = usize::from((-120_i16).cast_unsigned()) << 16;
                send(list, wm::WM_MOUSEWHEEL, step, 0);
                ui.settle();
            }
            _ => scene.scroll_to(&ui, (n * 7_919) % 90_000),
        }
        largest = largest.max(windows());
        n += 1;
    }
    assert!(largest < most + 60, "{largest}");
    // Those that are not in view are there, but not shown.
    let rows = ui.app.children(scene.list).unwrap();
    let shown = rows.iter().filter(|row| {
        let controls = ui.app.children(**row).unwrap();
        is_visible(ui.handle(controls[0]))
    });
    assert!((40..=41).contains(&shown.count()));
    handled(ui.app.reset_records(scene.list, 0));
    ui.settle();
    let left = windows();
    assert!(left < 20, "{left} windows are left");
}

#[test]
fn the_keys_scroll_the_list_and_tab_passes_through_the_rows_in_view() {
    let ui = Ui::new();
    // 5 rows are in view, and as many around them exist.
    let scene = scene(&ui, 1_000, 40.0, WidgetKind::Button, Align::Center);
    bring_to_front(&ui, scene.window);
    let at = || position(&ui, scene.list);
    ui.app.perform(scene.before, &Action::Focus).unwrap();
    let tab = |held: &[_], what: &str, node| {
        press(held, VK_TAB);
        ui.wait_for(what, || ui.is_focused(node));
        ui.settle();
    };
    tab(&[], "the List", scene.list);
    assert_eq!(focus(), ui.handle(scene.list));
    press(&[], VK_DOWN);
    ui.wait_for("a step", || at() > 0);
    let line = at();
    press(&[], VK_UP);
    ui.wait_for("a step back", || at() == 0);
    press(&[], VK_UP);
    press(&[], VK_NEXT);
    ui.wait_for("a page", || at() == 200 - line);
    press(&[], VK_END);
    ui.wait_for("the end", || at() == 39_800);
    press(&[], VK_PRIOR);
    ui.wait_for("a page back", || at() == 39_600 + line);
    press(&[], VK_HOME);
    ui.wait_for("the start", || at() == 0);
    ui.settle();
    assert!(ui.is_focused(scene.list));

    scene.scroll_to(&ui, 104);
    assert_eq!(at(), 4_000);
    for number in 100..105 {
        let row = scene.row(number);
        tab(&[], "the check box", row.check);
        tab(&[], "the button", row.other);
        // Made after the first press of Tab, it shows the focus as the window does.
        let hidden = |node| send(ui.handle(node), wm::WM_QUERYUISTATE, 0, 0);
        assert_eq!(hidden(row.other), hidden(scene.before));
    }
    tab(&[], "what is behind the List", scene.after);
    assert_eq!(at(), 4_000);
    for number in (100..105).rev() {
        let row = scene.row(number);
        tab(&[VK_SHIFT], "the button backwards", row.other);
        tab(&[VK_SHIFT], "the check box backwards", row.check);
    }
    tab(&[VK_SHIFT], "the List backwards", scene.list);
    tab(&[VK_SHIFT], "what is before the List", scene.before);
    tab(&[VK_SHIFT], "around the window", scene.after);
    assert_eq!(at(), 4_000);
    // From a row that is kept out of view, Tab finishes that row, and goes on in view. It is
    // no place to go to once the focus has left it.
    ui.app
        .perform(scene.row(102).check, &Action::Focus)
        .unwrap();
    scene.scroll_to(&ui, 504);
    assert_eq!(at(), 20_000);
    tab(&[], "the rest of the row", scene.row(102).other);
    // As far as the button needs it.
    assert!((102 * 40..103 * 40).contains(&at()), "{}", at());
    scene.scroll_to(&ui, 504);
    tab(&[], "the first in view", scene.row(500).check);
    tab(
        &[VK_SHIFT],
        "the List, not the row that was kept",
        scene.list,
    );
    assert_eq!(at(), 20_000);
}

/// A List without neighbours, and one in which nothing takes the focus.
#[test]
fn tab_goes_around_in_a_window_with_nothing_but_a_list() {
    let ui = Ui::new();
    let (list, records) = list_of(&ui, 3, 40.0, WidgetKind::Button, Align::Center);
    let (window, _) = ui.window(&[list]);
    ui.settle();
    bring_to_front(&ui, window);
    let all = (0..3).flat_map(|n| [records.row(n).check, records.row(n).other]);
    let all: Vec<NodeId> = std::iter::once(list).chain(all).collect();
    ui.app.perform(list, &Action::Focus).unwrap();
    for node in all[1..].iter().chain([&list, &all[1]]) {
        press(&[], VK_TAB);
        ui.wait_for("the next", || ui.is_focused(*node));
        ui.settle();
    }
    for node in [&list].into_iter().chain(all.iter().rev()) {
        press(&[VK_SHIFT], VK_TAB);
        ui.wait_for("the one before", || ui.is_focused(*node));
        ui.settle();
    }
    // Two controls are left, and then none.
    ui.set(list, PropertyId::Enabled, false);
    ui.settle();
    assert!(!ui.is_focused(list));
}

/// Else each control would bring a part of the next row into view, to the last record.
#[test]
fn tab_leaves_a_list_whose_controls_are_higher_than_its_rows() {
    for align in [Align::Center, Align::Start] {
        let ui = Ui::new();
        // 10 rows are in view, and each TextInput sticks out of its row.
        let scene = scene(&ui, 1_000, 20.0, WidgetKind::TextInput, align);
        let at = || position(&ui, scene.list);
        scene.scroll_to(&ui, 109);
        assert_eq!(at(), 2_000);
        assert!(client(ui.handle(scene.row(109).other)).1 + 4 > 20);
        bring_to_front(&ui, scene.window);
        ui.app.perform(scene.before, &Action::Focus).unwrap();
        let tab = |held: &[_], what: &str, node| {
            press(held, VK_TAB);
            ui.wait_for(what, || ui.is_focused(node));
            ui.settle();
        };
        tab(&[], "the List", scene.list);
        for number in 100..110 {
            tab(&[], "the check box", scene.row(number).check);
            tab(&[], "the field", scene.row(number).other);
        }
        tab(&[], "what is behind the List", scene.after);
        for number in (100..110).rev() {
            tab(&[VK_SHIFT], "the field backwards", scene.row(number).other);
            tab(&[VK_SHIFT], "the box backwards", scene.row(number).check);
        }
        tab(&[VK_SHIFT], "the List backwards", scene.list);
        assert_eq!(at(), 2_000);
        // The same for the core, which scrolls no further than the row.
        let last = scene.row(110).other;
        ui.app.perform(last, &Action::ScrollTo).unwrap();
        ui.settle();
        assert_eq!(at(), 2_020);
        ui.app.perform(last, &Action::Focus).unwrap();
        ui.settle();
        assert_eq!(at(), 2_020);
    }
}

#[test]
fn the_wheel_over_a_control_in_a_row_scrolls_the_list() {
    let ui = Ui::new();
    let scene = scene(&ui, 1_000, 40.0, WidgetKind::Slider, Align::Center);
    let slider = scene.row(1).other;
    ui.listen(slider, EventKind::Change);
    bring_to_front(&ui, scene.window);
    turn_wheel_over(ui.handle(slider));
    ui.wait_for("the wheel", || position(&ui, scene.list) > 0);
    ui.settle();
    assert_eq!(ui.take_events(), []);
}

#[test]
fn a_row_is_cut_off_and_its_window_goes_with_it() {
    let ui = Ui::new();
    let scene = scene(&ui, 1_000, 12.0, WidgetKind::Button, Align::Center);
    let kept = scene.row(3);
    let button = ui.handle(kept.other);
    let (row, next) = (parent(button), parent(ui.handle(scene.row(4).other)));
    assert_ne!(row, next);
    assert!(client(button).1 > client(row).1);
    // As wide as the List without its bar.
    assert_eq!(client(row), (300 - bar_width(), 12));
    assert_eq!(outer(row).bottom, outer(next).top);
    // Without the first record all move, and keep their windows.
    scene.records.first.set(1);
    ui.app.reset_records(scene.list, 999).unwrap();
    ui.settle();
    assert_eq!(scene.row(3).row, kept.row);
    assert_eq!(parent(ui.handle(kept.other)), row);
    assert_eq!(outer(row).top - outer(ui.handle(scene.list)).top, 24);
    scene.records.first.set(500);
    ui.app.reset_records(scene.list, 500).unwrap();
    ui.settle();
    assert!(!is_window(row));
    assert!(!is_window(button));
    // Hidden and shown again, the rows are where they were.
    ui.set(scene.list, PropertyId::Visible, false);
    ui.settle();
    let first = parent(ui.handle(scene.row(500).check));
    assert!(!is_visible(first));
    ui.set(scene.list, PropertyId::Visible, true);
    ui.settle();
    assert!(is_visible(first));
    assert_eq!(outer(first).top, outer(ui.handle(scene.list)).top);
}

/// A drag, an open list: they end with their row, and nothing comes of them.
#[test]
fn a_row_goes_while_its_control_is_at_work() {
    for kind in [WidgetKind::Slider, WidgetKind::Select] {
        let ui = Ui::new();
        let scene = scene(&ui, 1_000, 40.0, kind, Align::Center);
        let control = scene.row(1).other;
        ui.listen(control, EventKind::Change);
        bring_to_front(&ui, scene.window);
        let handle = ui.handle(control);
        let remove = || {
            scene.records.first.set(500);
            ui.app.reset_records(scene.list, 500).unwrap();
            ui.settle();
            assert!(ui.app.kind(control).is_err());
            // What was done before counts.
            ui.take_events();
            assert!(!is_window(handle));
        };
        if kind == WidgetKind::Slider {
            let place = outer(handle);
            let mut thumb = RECT::default();
            send(handle, TBM_GETTHUMBRECT, 0, &raw mut thumb as isize);
            let y = place.top + (thumb.top + thumb.bottom) / 2;
            let x = place.left + (thumb.left + thumb.right) / 2;
            drag(
                &ui,
                &[(x, y), (x + 40, y), (x + 90, y)],
                |index| match index {
                    1 => {
                        ui.events(1);
                        remove();
                        // SAFETY: takes nothing.
                        assert!(unsafe { GetCapture() }.is_invalid());
                    }
                    _ => ui.settle(),
                },
            );
        } else {
            ui.app.perform(control, &Action::Focus).unwrap();
            send(handle, wm::CB_SHOWDROPDOWN, 1, 0);
            assert_eq!(send(handle, wm::CB_GETDROPPEDSTATE, 0, 0), 1);
            press(&[], VK_DOWN);
            // Out of view it stays, as it has the focus, but not its list.
            scene.scroll_to(&ui, 700);
            assert!(ui.app.kind(control).is_ok());
            assert_eq!(send(handle, wm::CB_GETDROPPEDSTATE, 0, 0), 0);
            ui.take_events();
            send(handle, wm::CB_SHOWDROPDOWN, 1, 0);
            remove();
        }
        ui.settle();
        assert_eq!(ui.take_events(), []);
    }
}

/// A press ends with its row, and one that moves from under the pointer clicks nothing.
#[test]
fn a_pressed_button_moves_or_goes_with_its_row() {
    for goes in [false, true] {
        let ui = Ui::new();
        let scene = scene(&ui, 1_000, 40.0, WidgetKind::Button, Align::Center);
        let button = scene.row(1).other;
        ui.listen(button, EventKind::Click);
        bring_to_front(&ui, scene.window);
        let handle = ui.handle(button);
        let place = middle(handle);
        let places = [(place.x, place.y), (place.x + 1, place.y)];
        drag(&ui, &places, |index| {
            if index == 0 {
                return;
            }
            // SAFETY: takes nothing.
            ui.wait_for("the press", || unsafe { GetCapture() } == handle);
            let is_pushed = || send(handle, wm::BM_GETSTATE, 0, 0) & wm::BST_PUSHED as isize != 0;
            assert!(is_pushed(), "goes: {goes}");
            if goes {
                scene.records.first.set(500);
                ui.app.reset_records(scene.list, 500).unwrap();
                ui.settle();
                assert!(!is_window(handle));
                // SAFETY: takes nothing.
                assert!(unsafe { GetCapture() }.is_invalid());
            } else {
                // Far out of view, where it stays as it has the focus.
                scene.scroll_to(&ui, 700);
                assert!(ui.app.kind(button).is_ok());
                // A button learns that the pointer is elsewhere from a move of the mouse,
                // which Windows makes up some time after a window has moved. One that is
                // released before that clicks.
                ui.wait_for("the button to hear of it", || !is_pushed());
            }
        });
        assert_eq!(ui.take_events(), [], "goes: {goes}");
        if !goes {
            // It is pressed as before once it is back.
            scene.scroll_to(&ui, 0);
            click(handle, 1);
            assert_eq!(ui.events(1), [(button, EventKind::Click, None)]);
        }
    }
}

/// What the user does in a control, with the keys, and the event that comes of it.
fn use_control(ui: &Ui, control: NodeId, kind: WidgetKind) {
    ui.app.perform(control, &Action::Focus).unwrap();
    ui.settle();
    ui.take_events();
    match kind {
        WidgetKind::TextInput => type_text("a"),
        WidgetKind::Slider => press(&[], VK_RIGHT),
        _ => press(&[], VK_DOWN),
    }
    let events = ui.events(1);
    let (node, event, _) = &events[0];
    assert_eq!((*node, *event), (control, EventKind::Change), "{kind:?}");
}

/// Some controls tell the window that they were made in what the user does, which for
/// one that was built in a row is the window around the row.
#[test]
fn a_control_taken_out_of_a_row_is_heard_once_the_row_is_gone() {
    for kind in [
        WidgetKind::TextInput,
        WidgetKind::Slider,
        WidgetKind::Select,
        WidgetKind::Table,
    ] {
        let ui = Ui::new();
        let scene = scene(&ui, 1_000, 60.0, kind, Align::Center);
        bring_to_front(&ui, scene.window);
        let row = scene.row(0);
        let control = row.other;
        if kind == WidgetKind::Table {
            let column = ui.text(WidgetKind::TableColumn, "Name");
            ui.set(column, PropertyId::Grow, 1.0);
            handled(ui.app.append(control, column));
            let records = TableRecords::default();
            records.0.borrow_mut().extend((0..3).map(record));
            handled(ui.app.set_records(control, 3, records));
            ui.length(control, PropertyId::Height, 100.0);
        }
        let around = parent(ui.handle(row.check));
        let column = ui.app.parent(scene.list).unwrap().unwrap();
        handled(ui.app.append(column, control));
        ui.settle();
        scene.scroll_to(&ui, 500);
        assert!(ui.app.kind(row.row).is_err(), "{kind:?}: the row stays");
        ui.listen(control, EventKind::Change);
        use_control(&ui, control, kind);
        // It goes with the last control that was made in it.
        ui.app.destroy(control).unwrap();
        ui.settle();
        assert!(!is_window(around), "{kind:?}");
    }
}

/// A row that was detached lives on when its List goes, and can be put anywhere.
#[test]
fn a_detached_row_outlives_its_list() {
    for in_one_turn in [false, true] {
        let ui = Ui::new();
        let scene = scene(&ui, 100, 40.0, WidgetKind::Button, Align::Center);
        bring_to_front(&ui, scene.window);
        let column = ui.app.parent(scene.list).unwrap().unwrap();
        let row = scene.row(1);
        let handles = [ui.handle(row.check), ui.handle(row.other)];
        ui.app.detach(row.row).unwrap();
        if !in_one_turn {
            ui.settle();
        }
        ui.app.destroy(scene.list).unwrap();
        ui.settle();
        assert!(handles.into_iter().all(is_window), "{in_one_turn}");
        handled(ui.app.append(column, row.row));
        ui.settle();
        assert!(handles.into_iter().all(is_visible), "{in_one_turn}");
        ui.listen(row.other, EventKind::Click);
        click(ui.handle(row.other), 1);
        assert_eq!(ui.events(1), [(row.other, EventKind::Click, None)]);
    }
}

/// The same as the two tests above, with a List in a Dialog that is destroyed with all in
/// it: what was taken out of the List goes on.
#[test]
fn what_was_taken_out_of_a_dialog_that_is_gone_goes_on() {
    for kind in [WidgetKind::TextInput, WidgetKind::Select] {
        let ui = Ui::new();
        let (window, column) = ui.window(&[]);
        ui.settle();
        bring_to_front(&ui, window);
        let dialog = ui.app.create(WidgetKind::Dialog).unwrap();
        let inside = ui.app.create(WidgetKind::Column).unwrap();
        handled(ui.app.append(dialog, inside));
        let (list, records) = list_of(&ui, 100, 40.0, kind, Align::Center);
        handled(ui.app.append(inside, list));
        ui.app.open(dialog, window).unwrap();
        ui.settle();
        let (first, second) = (records.row(0), records.row(1));
        ui.app.detach(second.row).unwrap();
        handled(ui.app.append(column, first.other));
        ui.settle();
        ui.app.destroy(dialog).unwrap();
        ui.settle();
        handled(ui.app.append(column, second.row));
        ui.settle();
        bring_to_front(&ui, window);
        for control in [first.other, second.other] {
            assert!(is_window(ui.handle(control)), "{kind:?}");
            ui.listen(control, EventKind::Change);
            use_control(&ui, control, kind);
        }
    }
}

/// A row that was detached and used again, turns later, leaves with its next parent.
#[test]
fn a_row_that_is_used_again_is_hidden_when_it_is_detached_again() {
    let ui = Ui::new();
    let scene = scene(&ui, 100, 40.0, WidgetKind::Button, Align::Center);
    let column = ui.app.parent(scene.list).unwrap().unwrap();
    let row = scene.row(1);
    let handles = [ui.handle(row.check), ui.handle(row.other)];
    ui.app.detach(row.row).unwrap();
    ui.settle();
    assert!(!handles.into_iter().any(is_visible));
    handled(ui.app.append(column, row.row));
    ui.settle();
    assert!(handles.into_iter().all(is_visible));
    ui.app.detach(row.row).unwrap();
    ui.settle();
    assert!(!handles.into_iter().any(is_visible));
    // What is put into a row in the turn in which that leaves is gone with it.
    let row = scene.row(2);
    let after = ui.handle(scene.after);
    ui.app.detach(row.row).unwrap();
    handled(ui.app.append(row.row, scene.after));
    ui.settle();
    assert!(!is_visible(after));
}

/// `has_focus` keeps the row, and `observe` says the same.
#[test]
fn a_row_stays_whatever_in_it_has_the_focus() {
    for kind in [
        WidgetKind::Button,
        WidgetKind::Checkbox,
        WidgetKind::Toggle,
        WidgetKind::TextInput,
        WidgetKind::Select,
        WidgetKind::RadioGroup,
        WidgetKind::Slider,
        WidgetKind::Table,
        WidgetKind::ScrollView,
        WidgetKind::NativeHost,
    ] {
        let ui = Ui::new();
        let scene = scene(&ui, 1_000, 60.0, kind, Align::Stretch);
        bring_to_front(&ui, scene.window);
        let row = scene.row(0);
        ui.app.perform(row.check, &Action::Focus).unwrap();
        ui.settle();
        press(&[], VK_TAB);
        ui.wait_for("Tab", || ui.is_focused(row.other));
        let handle = focus();
        scene.scroll_to(&ui, 500);
        assert!(ui.app.kind(row.other).is_ok(), "{kind:?}: the row has gone");
        assert!(ui.is_focused(row.other), "{kind:?}");
        assert_eq!(focus(), handle, "{kind:?}");
        for node in [row.row, row.check, scene.list] {
            assert!(!ui.is_focused(node), "{kind:?}");
        }
        // It goes once it has it no more.
        ui.app.perform(scene.list, &Action::Focus).unwrap();
        scene.scroll_to(&ui, 700);
        assert!(ui.app.kind(row.other).is_err(), "{kind:?}: the row is left");
    }
}

/// A window with a Dialog over it that has a List, a Button and a primary Button.
#[test]
fn a_list_that_is_first_in_a_dialog_gets_the_focus_and_leaves_enter_to_it() {
    let ui = Ui::new();
    let (window, _) = ui.window(&[]);
    ui.settle();
    bring_to_front(&ui, window);
    let dialog = ui.app.create(WidgetKind::Dialog).unwrap();
    let column = ui.app.create(WidgetKind::Column).unwrap();
    handled(ui.app.append(dialog, column));
    let (list, records) = list_of(&ui, 100, 40.0, WidgetKind::Button, Align::Center);
    let ok = ui.text(WidgetKind::Button, "OK");
    ui.set(ok, PropertyId::Primary, true);
    for node in [list, ok] {
        handled(ui.app.append(column, node));
    }
    ui.app.open(dialog, window).unwrap();
    ui.wait_for("the List", || ui.is_focused(list));
    ui.settle();
    let row = records.row(1);
    ui.listen(ok, EventKind::Click);
    ui.listen(row.other, EventKind::Click);
    // The List and a Checkbox do not take it, a Button in a row does.
    for (node, pressed) in [(list, ok), (row.check, ok), (row.other, row.other)] {
        ui.app.perform(node, &Action::Focus).unwrap();
        ui.settle();
        press(&[], VK_RETURN);
        assert_eq!(ui.events(1), [(pressed, EventKind::Click, None)]);
    }
}

#[test]
fn a_list_in_a_scroll_view_scrolls_by_itself_and_with_it() {
    let ui = Ui::new();
    let high = [(PropertyId::Height, px(150.0))];
    let above = ui.node(WidgetKind::Button, &high);
    let below = ui.node(WidgetKind::Button, &high);
    let (list, records) = list_of(&ui, 1_000, 20.0, WidgetKind::Button, Align::Center);
    let column = ui.app.create(WidgetKind::Column).unwrap();
    for node in [above, list, below] {
        handled(ui.app.append(column, node));
    }
    let view = ui.app.create(WidgetKind::ScrollView).unwrap();
    handled(ui.app.append(view, column));
    let window = crate::common::scrolling::window_of(&ui, view);
    ui.settle();
    bring_to_front(&ui, window);
    let positions = || [position(&ui, view), position(&ui, list)];
    let top = |node| ui.observe(node).window_frame.y;

    // The wheel over a row scrolls the List, and not what is around it.
    turn_wheel_over(ui.handle(records.row(1).check));
    ui.wait_for("the wheel", || positions()[1] > 0);
    ui.settle();
    assert_eq!(positions()[0], 0);
    drop_thumb(&ui, list, wm::SB_TOP);

    // The last row of the List that is in view: the outer view shows as much of it as the
    // row does, and the List stays.
    let last = records.row(9);
    ui.app.perform(last.other, &Action::Focus).unwrap();
    ui.settle();
    assert_eq!(positions(), [150, 0]);
    assert_eq!(top(last.row), 180.0);
    // And the next one scrolls the List alone.
    ui.app
        .perform(records.row(10).other, &Action::Focus)
        .unwrap();
    ui.settle();
    assert_eq!(positions(), [150, 20]);
    assert_eq!(top(records.row(10).row), 180.0);
    // Tab leaves the view through the List, and comes to the List itself from behind when
    // it has nothing else.
    let next = records.row(11);
    ui.app.perform(next.other, &Action::Focus).unwrap();
    ui.settle();
    press(&[], VK_TAB);
    ui.wait_for("what is behind the List", || ui.is_focused(below));
    ui.settle();
    ui.app.reset_records(list, 0).unwrap();
    ui.settle();
    press(&[VK_SHIFT], VK_TAB);
    ui.wait_for("the empty List", || ui.is_focused(list));
}

/// What is typed in a row stays with it, wherever the row goes.
#[test]
fn a_text_is_typed_in_a_row_that_is_out_of_view() {
    let ui = Ui::new();
    let scene = scene(&ui, 1_000, 40.0, WidgetKind::TextInput, Align::Center);
    bring_to_front(&ui, scene.window);
    let field = scene.row(3).other;
    ui.app.perform(field, &Action::Focus).unwrap();
    type_text("one");
    let has = |text: &str| ui.value(field, PropertyId::Value) == Value::from(text);
    ui.wait_for("the text", || has("one"));
    scene.records.first.set(1);
    ui.app.reset_records(scene.list, 999).unwrap();
    ui.settle();
    assert_eq!(scene.row(3).other, field);
    scene.scroll_to(&ui, 700);
    let handle = ui.handle(field);
    select(handle, 3, 3);
    type_text(" two");
    ui.wait_for("the rest", || has("one two"));
    assert_eq!(content(handle), "one two");
    // Its record goes, and nobody gets what is typed next.
    scene.records.first.set(500);
    ui.app.reset_records(scene.list, 500).unwrap();
    ui.settle();
    assert_eq!(focus(), ui.handle(scene.window));
}

/// The line of the focus lies over the rows, and the mouse goes through it.
#[test]
fn the_focus_of_a_list_can_be_seen_over_its_rows() {
    let ui = Ui::new();
    let scene = scene(&ui, 1_000, 40.0, WidgetKind::Button, Align::Center);
    bring_to_front(&ui, scene.window);
    ui.app.perform(scene.before, &Action::Focus).unwrap();
    ui.settle();
    let without = ui.picture(scene.list);
    press(&[], VK_TAB);
    ui.wait_for("the List", || ui.is_focused(scene.list));
    ui.settle();
    let with = ui.picture(scene.list);
    let differs = |x: usize, y: usize| with[y][x] != without[y][x];
    let width = client(ui.handle(scene.list)).0 as usize;
    let along = |y: usize| (0..width).filter(|x| differs(*x, y)).count();
    let down = |x: usize| (0..200).filter(|y| differs(x, *y)).count();
    assert!(along(0) > width / 3, "{}", along(0));
    assert!(along(199) > width / 3, "{}", along(199));
    assert!(down(0) > 60 && down(width - 1) > 60);
    // The line is dotted.
    assert!(along(20) <= 2 && along(20) + along(21) > 0);
    // It stays where it is while the rows move, and goes with the focus.
    press(&[], VK_NEXT);
    ui.wait_for("a page", || position(&ui, scene.list) > 0);
    ui.settle();
    assert_eq!(ui.picture(scene.list)[0], with[0]);
    press(&[VK_SHIFT], VK_TAB);
    ui.wait_for("the button", || ui.is_focused(scene.before));
    drop_thumb(&ui, scene.list, wm::SB_TOP);
    assert_eq!(ui.picture(scene.list), without);
}

#[test]
fn ui_automation_has_the_list_and_the_places_of_the_rows_in_view() {
    let ui = Ui::new();
    let scene = scene(&ui, 1_000, 40.0, WidgetKind::Button, Align::Center);
    ui.set(scene.list, PropertyId::AccessibleLabel, "Tasks");
    ui.settle();
    scene.scroll_to(&ui, 504);
    // SAFETY: the calls get the objects that they are made on, and a window that is there.
    unsafe {
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).unwrap();
        let element = automation.ElementFromHandle(ui.handle(scene.list)).unwrap();
        assert_eq!(element.CurrentName().unwrap(), "Tasks");
        assert_eq!(element.CurrentControlType().unwrap(), UIA_ListControlTypeId);
        let everything = automation.CreateTrueCondition().unwrap();
        let number = |element: &IUIAutomationElement, property| {
            i32::try_from(&element.GetCurrentPropertyValue(property).unwrap()).unwrap()
        };
        let places = || {
            let all = element.FindAll(TreeScope_Children, &everything).unwrap();
            let all = (0..all.Length().unwrap()).map(|at| all.GetElement(at).unwrap());
            // The bar is one, too.
            let items =
                all.filter(|one| one.CurrentControlType().unwrap() == UIA_ListItemControlTypeId);
            let place = |one: IUIAutomationElement| {
                let first = one.FindFirst(TreeScope_Children, &everything).unwrap();
                // For MSAA, which NVDA reads, it is a row whose name is the place.
                let role = number(&one, UIA_LegacyIAccessibleRolePropertyId);
                assert_eq!(role, ROLE_SYSTEM_ROW as i32);
                let said = format!(
                    "{} / {}",
                    number(&one, UIA_PositionInSetPropertyId),
                    number(&one, UIA_SizeOfSetPropertyId)
                );
                assert_eq!(one.CurrentName().unwrap(), said.as_str());
                (
                    number(&one, UIA_PositionInSetPropertyId),
                    number(&one, UIA_SizeOfSetPropertyId),
                    String::from_utf16_lossy(&first.CurrentName().unwrap()),
                )
            };
            items.map(place).collect::<Vec<_>>()
        };
        let expected = |first: i32, count: i32, number: i32| {
            (0..5)
                .map(|n| (first + n, count, format!("Task {}", number + n)))
                .collect::<Vec<_>>()
        };
        assert_eq!(places(), expected(501, 1_000, 500));
        // The value of the List is where it is.
        let value = || {
            let pattern = element.GetCurrentPatternAs(UIA_LegacyIAccessiblePatternId);
            let pattern: IUIAutomationLegacyIAccessiblePattern = pattern.unwrap();
            let value = pattern.CurrentValue().unwrap();
            String::from_utf16_lossy(&value)
        };
        assert_eq!(value(), "501 / 1000");
        scene.records.first.set(1);
        ui.app.reset_records(scene.list, 999).unwrap();
        ui.settle();
        assert_eq!(places(), expected(501, 999, 501));
        assert_eq!(value(), "501 / 999");
    }
}

/// The List keeps the keys that scroll, with whatever is held, while it has the focus itself.
#[test]
fn a_shortcut_on_a_key_of_the_list_is_for_the_controls_in_its_rows() {
    let scene = menu::Scene::new();
    let ui = &scene.ui;
    let (list, records) = list_of(ui, 1_000, 40.0, WidgetKind::Button, Align::Center);
    handled(ui.app.append(scene.column, list));
    let end = scene.item(scene.file, &[menu::titled("Last"), menu::keys("Ctrl+End")]);
    let delete = scene.item(scene.file, &[menu::titled("Delete"), menu::keys("Delete")]);
    scene.show();
    ui.app.perform(list, &Action::Focus).unwrap();
    ui.settle();
    press(&[], VK_END);
    ui.wait_for("the end", || position(ui, list) == 39_800);
    // The List has no use for the second one, and the first chooses nothing.
    press(&[VK_CONTROL], VK_END);
    press(&[], VK_DELETE);
    assert_eq!(scene.chosen(1), [delete]);
    let row = records.row(999);
    ui.app.perform(row.other, &Action::Focus).unwrap();
    ui.settle();
    let before = position(ui, list);
    press(&[VK_CONTROL], VK_END);
    assert_eq!(scene.chosen(1), [end]);
    assert_eq!(position(ui, list), before);
}

/// While Windows has a menu open, the control that had the focus still has it.
#[test]
fn a_row_with_the_focus_stays_while_a_menu_is_open() {
    let scene = menu::Scene::new();
    let ui = &scene.ui;
    let (list, records) = list_of(ui, 1_000, 40.0, WidgetKind::Button, Align::Center);
    handled(ui.app.append(scene.column, list));
    scene.item(scene.file, &[menu::titled("Save")]);
    scene.show();
    let (row, handle) = (records.row(0), ui.handle(list).0 as isize);
    ui.app.perform(row.other, &Action::Focus).unwrap();
    ui.settle();
    let poster = ui.app.poster();
    scene.in_menu(move |user| {
        user.press_for(VK_DOWN, || user.open() == 1);
        let end = wm::SB_BOTTOM.0 as usize;
        send(HWND(handle as *mut _), wm::WM_VSCROLL, end, 0);
        until("the last rows, and the first", || {
            let (sender, answer) = channel();
            poster
                .post(move |app| {
                    let last = app.list_row(list, 999).unwrap();
                    let is_there = last.is_some_and(|(_, node)| node.is_some());
                    let kept = app.kind(row.other).is_ok();
                    sender.send((is_there, kept)).unwrap();
                })
                .unwrap();
            let (is_there, kept) = answer.recv_timeout(Duration::from_secs(10)).unwrap();
            assert!(kept, "the row has gone");
            is_there
        });
        user.press_for(VK_ESCAPE, || user.open() == 0);
        user.press_for(VK_ESCAPE, || user.is_over());
    });
    assert!(ui.is_focused(row.other));
}
