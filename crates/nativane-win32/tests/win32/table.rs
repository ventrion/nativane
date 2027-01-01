//! The list view of a Table. What it shows is read from the control itself.

use crate::common::scrolling::{bar_width, px, window_of};
use crate::common::table::*;
use std::cell::Cell;
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::time::Duration;

use nativane_core::{
    Action, Application, EventKind, NodeId, PropertyId, RecordSource, SortOrder, Strings,
    TextAlign, Value, WidgetKind,
};
use nativane_win32::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use nativane_win32::windows::Win32::Graphics::Gdi::{GetUpdateRect, UnionRect, UpdateWindow};
use nativane_win32::windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use nativane_win32::windows::Win32::System::Memory::{
    MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_NOACCESS, PAGE_PROTECTION_FLAGS, PAGE_READWRITE,
    VirtualAlloc, VirtualFree, VirtualProtect,
};
use nativane_win32::windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomationElement, TreeScope_Descendants,
    UIA_HeaderItemControlTypeId,
};
use nativane_win32::windows::Win32::UI::Controls::{
    HDF_SORTDOWN, HDF_SORTUP, HDI_FORMAT, HDITEMW, HDM_GETITEMW, LVCF_FMT, LVCFMT_JUSTIFYMASK,
    LVCFMT_LEFT, LVCFMT_RIGHT, LVCOLUMNW, LVM_GETCOLUMNW, LVM_GETITEMCOUNT, LVM_GETSELECTEDCOUNT,
    LVM_GETTOPINDEX, LVN_COLUMNCLICK, LVN_GETDISPINFO, LVN_ITEMCHANGED, LVN_ODSTATECHANGED,
    LVS_OWNERDATA, NM_CUSTOMDRAW, NM_DBLCLK, NMHDR,
};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, ReleaseCapture, VIRTUAL_KEY, VK_A, VK_CONTROL, VK_DOWN, VK_END, VK_HOME, VK_RETURN,
    VK_SHIFT, VK_UP,
};
use nativane_win32::windows::Win32::UI::Shell::{
    DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass,
};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::{attach, control};

use crate::layout::rescale;
use crate::scrolling::{capture_of, until};
use crate::support::{Seen, Ui, client, handled, post, send, thread};
use crate::user::{
    bring_to_front, click_at, click_with, move_pointer, move_the_pointer_away, press, press_button,
    send_until, turn_wheel_over, type_text,
};

fn keys(all: &[&str]) -> Strings {
    all.iter().copied().collect()
}

fn changed(node: NodeId, all: &[&str]) -> Seen {
    (node, EventKind::Change, Some(keys(all).into()))
}

fn submitted(node: NodeId) -> Seen {
    (node, EventKind::Submit, None)
}

fn top(list: HWND) -> usize {
    send(list, LVM_GETTOPINDEX, 0, 0) as usize
}

fn click_row(list: HWND, row: usize, held: &[VIRTUAL_KEY], times: usize) {
    click_with(held, middle_of(list, cell_area(list, row, 0)), times);
}

fn has_bar(list: HWND, bar: wm::WINDOW_STYLE) -> bool {
    // SAFETY: takes a handle and a number.
    let style = unsafe { wm::GetWindowLongPtrW(list, wm::GWL_STYLE) };
    style as u32 & bar.0 != 0
}

fn widths(list: HWND, count: usize) -> Vec<i32> {
    let areas = (0..count).map(|column| heading_area(list, column));
    areas.map(|area| area.right - area.left).collect()
}

#[test]
fn the_control_knows_the_number_of_the_rows_and_shows_their_texts() {
    let ui = Ui::new();
    let files = files(&ui, 100_000);
    window_of(&ui, files.node);
    ui.settle();
    let list = ui.handle(files.node);
    // SAFETY: takes a handle and a number.
    let style = unsafe { wm::GetWindowLongPtrW(list, wm::GWL_STYLE) } as u32;
    assert_ne!(style & LVS_OWNERDATA, 0);
    assert_eq!(send(list, LVM_GETITEMCOUNT, 0, 0), 100_000);
    assert_eq!(
        (cell(list, 0, 0), cell(list, 3, 1)),
        ("File 0".into(), "3 kB".into())
    );
    // One that nobody sees is not asked for.
    assert_eq!(cell(list, 50_000, 0), "");
    handled(ui.app.scroll_to_record(files.node, "k50000"));
    ui.settle();
    assert_eq!(cell(list, 50_000, 0), "File 50000");
    assert_eq!(cell(list, 0, 0), "");

    // Each column shows the text of its place, also when they change places.
    handled(ui.app.insert(files.node, files.size, 0));
    ui.settle();
    assert_eq!(cell(list, 50_000, 0), "File 50000", "the texts stay");
    let heading = |node| ui.observe(node).frame.x;
    assert!(heading(files.size) < heading(files.name));
    ui.set(files.size, PropertyId::Visible, false);
    ui.settle();
    assert_eq!(
        cell(list, 50_000, 0),
        "50000 kB",
        "that of the second place"
    );
}

#[test]
fn a_user_selects_rows_with_the_mouse() {
    let ui = Ui::new();
    let files = files(&ui, 5);
    let node = files.node;
    let window = window_of(&ui, node);
    ui.settle();
    bring_to_front(&ui, window);
    let list = ui.handle(node);
    click_row(list, 1, &[], 1);
    assert_eq!(ui.events(1), [changed(node, &["k1"])]);
    assert!(ui.is_focused(node));
    // Not another one with it, as long as only one can be.
    click_row(list, 3, &[VK_CONTROL], 1);
    assert_eq!(ui.events(1), [changed(node, &["k3"])]);
    assert_eq!(selected(list), [3]);

    ui.set(node, PropertyId::Multiple, true);
    ui.settle();
    assert_eq!(selected(list), [3]);
    click_row(list, 1, &[VK_CONTROL], 1);
    assert_eq!(ui.events(1), [changed(node, &["k1", "k3"])]);
    click_row(list, 4, &[VK_SHIFT], 1);
    assert_eq!(ui.events(1), [changed(node, &["k1", "k2", "k3", "k4"])]);
    click_row(list, 2, &[VK_CONTROL], 1);
    assert_eq!(ui.events(1), [changed(node, &["k1", "k3", "k4"])]);

    // Two clicks are one selection and one submit, and below the rows neither.
    click_row(list, 0, &[], 2);
    assert_eq!(ui.events(2), [changed(node, &["k0"]), submitted(node)]);
    // The second click takes the selection away, which a double click needs.
    click_row(list, 0, &[VK_CONTROL], 2);
    let events = ui.events(1);
    assert_eq!(events.last(), Some(&submitted(node)), "{events:?}");
    assert_eq!(selected(list), [0]);
    let last = cell_area(list, 4, 0);
    let below = RECT {
        top: last.bottom + 10,
        bottom: last.bottom + 20,
        ..last
    };
    click_with(&[], middle_of(list, below), 2);
    assert_eq!(ui.events(1), [changed(node, &[])]);
    assert_eq!(selected(list), [0_usize; 0]);
}

#[test]
fn a_user_selects_rows_with_the_keyboard() {
    let ui = Ui::new();
    let files = files(&ui, 100_000);
    let node = files.node;
    ui.set(node, PropertyId::Multiple, true);
    files.select(&ui, &["k2"]);
    let window = window_of(&ui, node);
    ui.settle();
    bring_to_front(&ui, window);
    let list = ui.handle(node);
    handled(ui.app.focus(node));
    ui.settle();
    // On from the row that the program has selected.
    press(&[], VK_DOWN);
    assert_eq!(ui.events(1), [changed(node, &["k3"])]);
    press(&[VK_SHIFT], VK_DOWN);
    assert_eq!(ui.events(1), [changed(node, &["k3", "k4"])]);
    press(&[], VK_RETURN);
    assert_eq!(ui.events(1), [submitted(node)]);
    // A key that is held counts once.
    post(list, wm::WM_KEYDOWN, VK_RETURN.0.into(), 1);
    post(list, wm::WM_KEYDOWN, VK_RETURN.0.into(), 1 | 1 << 30);
    assert_eq!(ui.events(1), [submitted(node)]);
    // No letter searches: the texts of most rows are not there.
    type_text("f1");
    press(&[], VK_UP);
    assert_eq!(ui.events(1), [changed(node, &["k3"])]);

    press(&[VK_CONTROL], VK_A);
    let events = ui.events(1);
    let [(_, EventKind::Change, Some(Value::Strings(all)))] = events.as_slice() else {
        panic!("{} events", events.len());
    };
    assert_eq!(all.len(), 100_000);
    assert_eq!(all.get(99_999).map(String::as_str), Some("k99999"));
    press(&[], VK_END);
    assert_eq!(ui.events(1), [changed(node, &["k99999"])]);
    assert_eq!(cell(list, 99_999, 0), "File 99999");
    // Nothing is selected, so nothing is submitted.
    files.select(&ui, &[]);
    ui.settle();
    press(&[], VK_RETURN);
    press(&[], VK_UP);
    assert_eq!(ui.events(1), [changed(node, &["k99998"])]);
    // Nor does a range take a message for each row, also with another row beside it.
    press(&[VK_SHIFT], VK_HOME);
    let events = ui.events(1);
    let [(_, EventKind::Change, Some(Value::Strings(all)))] = events.as_slice() else {
        panic!("{} events", events.len());
    };
    assert_eq!((all.len(), all[0].as_str()), (99_999, "k0"));
    click_row(list, 2, &[VK_CONTROL], 1);
    let events = ui.events(1);
    let [(_, EventKind::Change, Some(Value::Strings(all)))] = events.as_slice() else {
        panic!("{} events", events.len());
    };
    assert_eq!((all.len(), all[2].as_str()), (99_998, "k3"));
}

#[test]
fn the_selection_follows_its_records() {
    let ui = Ui::new();
    let files = files(&ui, 1000);
    let node = files.node;
    ui.set(node, PropertyId::Multiple, true);
    files.select(&ui, &["k1", "k2", "k900"]);
    window_of(&ui, node);
    ui.settle();
    let list = ui.handle(node);
    assert_eq!(selected(list), [1, 2, 900]);
    files.change(&ui, |records| records.reverse());
    ui.settle();
    assert_eq!(selected(list), [99, 997, 998]);
    // All but two of them, and back to one.
    let all: Vec<String> = (0..1000)
        .filter(|n| n % 500 != 7)
        .map(|n| format!("k{n}"))
        .collect();
    let all: Vec<&str> = all.iter().map(String::as_str).collect();
    files.select(&ui, &all);
    ui.settle();
    assert_eq!(selected(list).len(), 998);
    assert!(!selected(list).contains(&992));
    files.select(&ui, &["k999"]);
    ui.settle();
    assert_eq!(selected(list), [0]);

    // The position stays by number, and goes to the end where there is no such row.
    handled(ui.app.scroll_to_record(node, "k400"));
    ui.settle();
    let before = top(list);
    files.change(&ui, |records| records.insert(0, record(2000)));
    ui.settle();
    assert_eq!((top(list), selected(list)), (before, vec![1]));
    files.change(&ui, |records| records.truncate(300));
    ui.settle();
    let shown = (client(list).1 - client(header(list)).1)
        / (cell_area(list, 299, 0).bottom - cell_area(list, 299, 0).top);
    assert_eq!(top(list), 300 - shown as usize);
    assert_eq!(cell(list, 299, 0), files.records.0.borrow()[299].1[0]);
    files.change(&ui, Vec::clear);
    ui.settle();
    assert_eq!(send(list, LVM_GETITEMCOUNT, 0, 0), 0);
    assert_eq!(ui.take_events(), []);
}

/// Where the control has drawn because of `work`, up to when everything has settled.
///
/// What is still to be drawn after a turn cannot tell that: the loop can run the turn
/// while it handles messages, and then draws what the turn has changed before anybody
/// can ask. So each drawing is watched.
fn drawn_by(ui: &Ui, list: HWND, work: impl FnOnce()) -> RECT {
    unsafe extern "system" fn watch(
        list: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _: usize,
        drawn: usize,
    ) -> LRESULT {
        if message == wm::WM_PAINT {
            // SAFETY: it lives until this function is taken out again.
            let drawn = unsafe { &*(drawn as *const Cell<RECT>) };
            let (mut place, mut all) = (RECT::default(), RECT::default());
            // SAFETY: takes a handle and a place for the answer.
            let _ = unsafe { GetUpdateRect(list, Some(&mut place), false) };
            // SAFETY: takes places for rectangles.
            let _ = unsafe { UnionRect(&mut all, &drawn.get(), &place) };
            drawn.set(all);
        }
        // SAFETY: with what this function was called with.
        unsafe { DefSubclassProc(list, message, wparam, lparam) }
    }
    let draw = || {
        // SAFETY: takes a handle.
        assert!(unsafe { UpdateWindow(list) }.as_bool());
    };
    let drawn = Cell::new(RECT::default());
    // What was to be drawn before is not of `work`.
    draw();
    // SAFETY: the function takes what `drawn` points to for as long as it is in.
    let is_in = unsafe { SetWindowSubclass(list, Some(watch), 2, &raw const drawn as usize) };
    assert!(is_in.as_bool());
    work();
    ui.settle();
    draw();
    // SAFETY: takes out what was put in above.
    let is_out = unsafe { RemoveWindowSubclass(list, Some(watch), 2) };
    assert!(is_out.as_bool());
    drawn.get()
}

#[test]
fn only_the_row_that_has_changed_is_drawn_again() {
    let ui = Ui::new();
    let files = files(&ui, 1000);
    // The row under the pointer lights up, which draws it at a time of its own. An
    // earlier test may have left the pointer where the window comes up.
    move_the_pointer_away();
    window_of(&ui, files.node);
    ui.settle();
    let list = ui.handle(files.node);
    let drawn = drawn_by(&ui, list, || {
        files.records.0.borrow_mut()[2].1[0] = "Other".into();
        handled(ui.app.update_record(files.node, 2));
    });
    let row = cell_area(list, 2, 0);
    assert_eq!((drawn.top, drawn.bottom), (row.top, row.bottom));
    assert_eq!(cell(list, 2, 0), "Other");
    // The same order again changes nothing.
    let drawn = drawn_by(&ui, list, || files.change(&ui, |_| {}));
    assert_eq!(drawn, RECT::default());
}

#[test]
fn a_heading_reacts_where_the_application_hears_it() {
    let ui = Ui::new();
    let files = files(&ui, 3);
    ui.listen(files.name, EventKind::Click);
    ui.set(files.name, PropertyId::Sort, SortOrder::Ascending);
    let window = window_of(&ui, files.node);
    ui.settle();
    bring_to_front(&ui, window);
    let list = ui.handle(files.node);
    let format = |column: usize| {
        let mut item = HDITEMW {
            mask: HDI_FORMAT,
            ..Default::default()
        };
        send(header(list), HDM_GETITEMW, column, &raw mut item as isize);
        item.fmt.0 & (HDF_SORTUP.0 | HDF_SORTDOWN.0)
    };
    assert_eq!((format(0), format(1)), (HDF_SORTUP.0, 0));
    for column in [1, 0] {
        click_at(middle_of(header(list), heading_area(list, column)));
    }
    let click = (files.name, EventKind::Click, None);
    assert_eq!(ui.events(1), std::slice::from_ref(&click), "one of two");
    handled(
        ui.app
            .perform(files.name, &Action::Click)
            .map_err(|_| unreachable!()),
    );
    assert_eq!(ui.events(1), [click]);
    ui.set(files.name, PropertyId::Sort, SortOrder::Descending);
    ui.settle();
    assert_eq!(format(0), HDF_SORTDOWN.0);
}

#[test]
fn also_the_first_column_has_its_texts_where_it_says() {
    let ui = Ui::new();
    let files = files(&ui, 3);
    ui.set(files.name, PropertyId::TextAlign, TextAlign::End);
    window_of(&ui, files.node);
    ui.settle();
    let list = ui.handle(files.node);
    let format = |column: usize| {
        let mut item = LVCOLUMNW {
            mask: LVCF_FMT,
            ..Default::default()
        };
        send(list, LVM_GETCOLUMNW, column, &raw mut item as isize);
        item.fmt & LVCFMT_JUSTIFYMASK
    };
    assert_eq!((format(0), format(1)), (LVCFMT_RIGHT, LVCFMT_RIGHT));
    ui.set(files.name, PropertyId::TextAlign, TextAlign::Start);
    ui.set(files.name, PropertyId::Text, "Other");
    ui.settle();
    assert_eq!((format(0), format(1)), (LVCFMT_LEFT, LVCFMT_RIGHT));
}

#[test]
fn the_columns_share_what_the_scroll_bar_leaves() {
    let ui = Ui::new();
    let files = files(&ui, 3);
    let window = window_of(&ui, files.node);
    ui.settle();
    let list = ui.handle(files.node);
    let both = |list| (has_bar(list, wm::WS_VSCROLL), has_bar(list, wm::WS_HSCROLL));
    assert_eq!(both(list), (false, false));
    assert_eq!(widths(list, 2), [210, 90]);
    files.change(&ui, |records| records.extend((3..500).map(record)));
    ui.settle();
    assert_eq!(both(list), (true, false));
    assert_eq!(widths(list, 2), [210 - bar_width(), 90]);
    files.change(&ui, |records| records.truncate(2));
    ui.settle();
    assert_eq!(
        (both(list), widths(list, 2)),
        ((false, false), vec![210, 90])
    );

    // One that is too narrow scrolls sideways, and the columns keep their widths.
    ui.length(files.name, PropertyId::Width, 400.0);
    ui.settle();
    assert_eq!(
        (both(list), widths(list, 2)),
        ((false, true), vec![400, 90])
    );
    // With another scale, everything is larger, also a row.
    let row = |list| cell_area(list, 0, 0).bottom - cell_area(list, 0, 0).top;
    let before = (row(list), height(header(list)));
    rescale(&ui, window, 192);
    ui.settle();
    assert_eq!(widths(list, 2), [800, 180]);
    assert!(
        row(list) > before.0 * 3 / 2,
        "{} after {}",
        row(list),
        before.0
    );
    let after = height(header(list));
    assert!(after > before.1 * 4 / 3, "{after} after {}", before.1);
}

#[test]
fn a_table_has_the_height_of_ten_rows_by_nature() {
    let ui = Ui::new();
    let files = files(&ui, 30);
    ui.set(files.node, PropertyId::Height, nativane_core::Length::AUTO);
    ui.set(files.node, PropertyId::Width, nativane_core::Length::AUTO);
    // Texts of any kind do not make a row higher.
    files.records.0.borrow_mut()[0].1[0] = "One\nTwo\r\nThree".into();
    ui.window(&[files.node]);
    ui.settle();
    let list = ui.handle(files.node);
    let tenth = cell_area(list, 9, 0);
    assert_eq!(client(list), (210, tenth.bottom), "beside the bar");
    assert_eq!(
        ui.observe(files.node).frame.width,
        f64::from(210 + bar_width())
    );
    let rows = (0..10).map(|row| cell_area(list, row, 0));
    let heights: Vec<i32> = rows.map(|area| area.bottom - area.top).collect();
    assert_eq!(heights, [heights[0]; 10]);
    assert_eq!(cell(list, 0, 0), "One Two  Three");
    // Without a bar it needs no room for it.
    files.change(&ui, |records| records.truncate(10));
    ui.wait_for("the smaller width", || {
        ui.observe(files.node).frame.width == 210.0
    });
    ui.settle();
    assert_eq!(client(list), (210, tenth.bottom));
}

/// What the header gets as a user presses the edge at the right of the first heading and
/// moves it to the left. Whether the column follows at once is a setting of the user, so
/// a test could not see when a real mouse has arrived.
fn press_edge(list: HWND, column: usize, way: i32) -> impl Fn() {
    let edge = heading_area(list, column).right - 2;
    let at = |x: i32| (10 << 16 | x) as isize;
    let header = header(list);
    send(header, wm::WM_LBUTTONDOWN, 1, at(edge));
    // SAFETY: takes nothing.
    assert_eq!(unsafe { GetCapture() }, header);
    send(header, wm::WM_MOUSEMOVE, 1, at(edge - way));
    move || {
        send(header, wm::WM_LBUTTONUP, 0, at(edge - way));
    }
}

#[test]
fn a_user_drags_the_width_of_a_column() {
    let ui = Ui::new();
    let files = files(&ui, 3);
    window_of(&ui, files.node);
    ui.settle();
    let list = ui.handle(files.node);
    press_edge(list, 0, 60)();
    ui.settle();
    let dragged = widths(list, 2);
    assert_eq!(dragged, [150, 90]);
    // It stays until the program says something else.
    ui.set(files.name, PropertyId::Text, "Other");
    ui.set(files.node, PropertyId::Width, px(280.0));
    ui.settle();
    assert_eq!(widths(list, 2), dragged);
    ui.set(files.name, PropertyId::Grow, 2.0);
    ui.settle();
    assert_eq!(widths(list, 2), [190, 90]);
    assert_eq!(ui.take_events(), []);
}

#[test]
fn a_drag_ends_when_the_table_is_disabled_hidden_or_gone() {
    let ui = Ui::new();
    let files = files(&ui, 3);
    window_of(&ui, files.node);
    ui.settle();
    let list = ui.handle(files.node);
    for property in [PropertyId::Enabled, PropertyId::Visible] {
        let _release = press_edge(list, 0, 20);
        ui.set(files.node, property, false);
        ui.settle();
        // SAFETY: takes nothing.
        assert!(unsafe { GetCapture() }.is_invalid(), "{property:?}");
        ui.set(files.node, property, true);
        ui.settle();
    }
    let _release = press_edge(list, 0, 20);
    handled(ui.app.destroy(files.node));
    ui.settle();
    // SAFETY: takes nothing.
    assert!(unsafe { GetCapture() }.is_invalid());
}

#[test]
fn what_is_left_is_shared_when_an_edge_is_let_go() {
    let ui = Ui::new();
    let files = files(&ui, 3);
    window_of(&ui, files.node);
    ui.settle();
    let list = ui.handle(files.node);
    // Wider, which leaves less to the one that grows, and narrower, which leaves
    // more.
    for (way, shared) in [(-60, [150, 150]), (110, [260, 40])] {
        let release = press_edge(list, 1, way);
        ui.settle();
        release();
        ui.settle();
        assert_eq!(widths(list, 2), shared);
        assert!(!has_bar(list, wm::WS_HSCROLL));
    }
    // Also when the mouse is taken away, and nobody lets go. What the program has
    // changed meanwhile waits for that.
    let _release = press_edge(list, 1, 0);
    ui.length(files.node, PropertyId::Width, 400.0);
    ui.settle();
    assert_eq!(
        widths(list, 2),
        [260, 40],
        "the edge stays under the pointer"
    );
    // SAFETY: takes nothing.
    unsafe { ReleaseCapture() }.unwrap();
    ui.settle();
    assert_eq!(widths(list, 2), [360, 40]);
}

#[test]
fn columns_that_change_while_an_edge_is_held_have_their_widths() {
    let ui = Ui::new();
    let files = files(&ui, 3);
    window_of(&ui, files.node);
    ui.settle();
    let list = ui.handle(files.node);
    let release = press_edge(list, 0, 0);
    ui.set(files.size, PropertyId::TextAlign, TextAlign::Center);
    ui.settle();
    assert_eq!(widths(list, 2), [210, 90]);
    release();
    ui.settle();

    let release = press_edge(list, 0, 0);
    handled(ui.app.insert(files.node, files.size, 0));
    ui.settle();
    assert_eq!(widths(list, 2), [90, 210]);
    // SAFETY: takes nothing.
    assert!(unsafe { GetCapture() }.is_invalid());
    // The pointer that goes on moves no edge of the new columns.
    send(header(list), wm::WM_MOUSEMOVE, 1, (10 << 16 | 150) as isize);
    release();
    ui.settle();
    assert_eq!(widths(list, 2), [90, 210]);
}

#[test]
fn a_table_can_be_destroyed_while_the_user_draws_a_frame_around_rows() {
    let ui = Ui::new();
    let files = files(&ui, 3);
    ui.set(files.node, PropertyId::Multiple, true);
    let window = window_of(&ui, files.node);
    ui.settle();
    bring_to_front(&ui, window);
    let list = ui.handle(files.node);
    let last = cell_area(list, 2, 0);
    let below = RECT {
        top: last.bottom + 30,
        bottom: last.bottom + 40,
        ..last
    };
    let from = middle_of(list, below);
    let to = middle_of(list, cell_area(list, 1, 0));
    move_pointer(from.x, from.y);
    let (raw, own, node) = (list.0 as isize, thread(), files.node);
    let poster = ui.app.poster();
    let is_over = Arc::new(AtomicBool::new(false));
    let over = Arc::clone(&is_over);
    let user = std::thread::spawn(move || {
        let list = move || HWND(raw as *mut _);
        // Else the test would not end.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let press = |is_again| {
                if is_again {
                    press_button(false);
                    move_pointer(from.x, from.y);
                }
                press_button(true);
            };
            send_until("the press", press, || capture_of(own) == list());
            let way = Cell::new(0);
            until("rows are in the frame", || {
                way.set((way.get() + 1) % 40);
                move_pointer(to.x - way.get(), to.y);
                send(list(), LVM_GETSELECTEDCOUNT, 0, 0) > 0
            });
            let (sender, done) = channel();
            poster
                .post(move |app| {
                    // SAFETY: takes nothing.
                    sender.send(unsafe { GetCapture() } == list()).unwrap();
                    handled(app.destroy(node));
                })
                .unwrap();
            let is_drawing = done.recv_timeout(Duration::from_secs(10));
            assert_eq!(is_drawing, Ok(true), "the turn has waited for the user");
            until("the Table is gone", || {
                // SAFETY: takes a handle, valid or not.
                !unsafe { wm::IsWindow(Some(list())) }.as_bool()
            });
            move_pointer(to.x, to.y);
        }));
        press_button(false);
        over.store(true, Ordering::SeqCst);
        result.unwrap();
    });
    ui.wait_for("the end of the drag", || {
        // SAFETY: takes nothing.
        is_over.load(Ordering::SeqCst) && unsafe { GetCapture() }.is_invalid()
    });
    user.join().unwrap();
    ui.settle();
}

/// A header of a notification with nothing behind it that could be read.
struct LastBytes(*mut u8);

impl LastBytes {
    const PAGE: usize = 0x1000;

    fn new() -> LastBytes {
        let kind = MEM_COMMIT | MEM_RESERVE;
        let mut old = PAGE_PROTECTION_FLAGS::default();
        // SAFETY: two new pages, of which the second is closed.
        unsafe {
            let pages = VirtualAlloc(None, 2 * Self::PAGE, kind, PAGE_READWRITE).cast::<u8>();
            assert!(!pages.is_null());
            let second = pages.add(Self::PAGE).cast();
            VirtualProtect(second, Self::PAGE, PAGE_NOACCESS, &mut old).unwrap();
            LastBytes(pages)
        }
    }

    fn header(&self, header: NMHDR) -> isize {
        // SAFETY: the end of the first page, where there is room for it.
        unsafe {
            let place = self.0.add(Self::PAGE - size_of::<NMHDR>()).cast::<NMHDR>();
            place.write(header);
            place as isize
        }
    }
}

impl Drop for LastBytes {
    fn drop(&mut self) {
        // SAFETY: the pages of `new`.
        let _ = unsafe { VirtualFree(self.0.cast(), 0, MEM_RELEASE) };
    }
}

/// A control of the application may use any code, and many send a header alone.
#[test]
fn what_a_control_of_the_application_says_is_not_read_as_that_of_another() {
    let ui = Ui::new();
    let host = ui.app.create(WidgetKind::NativeHost).unwrap();
    let style = wm::WINDOW_STYLE::default();
    let content = control("Static", "", style, 100.0, 40.0).unwrap();
    handled(attach(&ui.app, host, content));
    ui.window(&[host]);
    ui.settle();
    // SAFETY: takes a handle.
    let parent = unsafe { wm::GetAncestor(content, wm::GA_PARENT) };
    let memory = LastBytes::new();
    let codes = [
        NM_CUSTOMDRAW,
        NM_DBLCLK,
        LVN_GETDISPINFO,
        LVN_ITEMCHANGED,
        LVN_ODSTATECHANGED,
        LVN_COLUMNCLICK,
    ];
    for code in codes {
        let header = memory.header(NMHDR {
            hwndFrom: content,
            idFrom: 0,
            code,
        });
        send(parent, wm::WM_NOTIFY, 0, header);
    }
    ui.settle();
}

/// A record for each number, which is its key and its texts.
struct Numbers;

impl RecordSource for Numbers {
    fn cells(&mut self, _: &Application, rows: Range<usize>, columns: usize) -> Vec<String> {
        rows.flat_map(|row| (0..columns).map(move |_| row.to_string()))
            .collect()
    }

    fn keys(&mut self, _: &Application, rows: Range<usize>) -> Vec<String> {
        rows.map(|row| row.to_string()).collect()
    }

    fn find(&mut self, _: &Application, keys: &[String]) -> Option<Vec<Option<usize>>> {
        Some(keys.iter().map(|key| key.parse().ok()).collect())
    }
}

/// At 192 dpi, the last of 100 million rows is further down than 31 bits count. The
/// list view itself cannot show a row that is so far down.
#[test]
fn a_table_with_the_most_rows_keeps_the_wheel_and_its_place() {
    let ui = Ui::new();
    let files = files(&ui, 3);
    let below = ui.node(WidgetKind::Column, &[(PropertyId::Height, px(500.0))]);
    let column = ui.app.create(WidgetKind::Column).unwrap();
    for node in [files.node, below] {
        handled(ui.app.append(column, node));
    }
    let view = ui.app.create(WidgetKind::ScrollView).unwrap();
    handled(ui.app.append(view, column));
    handled(ui.app.set_records(files.node, 100_000_000, Numbers));
    let window = window_of(&ui, view);
    ui.settle();
    rescale(&ui, window, 192);
    ui.settle();
    bring_to_front(&ui, window);
    let list = ui.handle(files.node);
    let place = || ui.observe(files.node).window_frame.y;
    turn_wheel_over(list);
    ui.wait_for("something scrolls", || top(list) > 0 || place() < 0.0);
    ui.settle();
    assert_eq!(place(), 0.0, "the rows scroll");

    handled(ui.app.scroll_to_record(files.node, "50000000"));
    ui.settle();
    let first = top(list);
    assert!((49_999_900..=50_000_000).contains(&first), "{first}");
    // Another scale and back: the rows have another height, the first one stays.
    rescale(&ui, window, 96);
    ui.settle();
    assert_eq!(top(list), first);
    rescale(&ui, window, 192);
    ui.settle();
    assert_eq!(top(list), first);

    // At the end it keeps the wheel, at a scale at which the end can be reached.
    rescale(&ui, window, 96);
    ui.settle();
    handled(ui.app.scroll_to_record(files.node, "99999999"));
    ui.settle();
    let end = top(list);
    assert!(end > 99_999_900, "{end}");
    turn_wheel_over(list);
    ui.settle();
    assert_eq!((top(list), place()), (end, 0.0));
}

#[test]
fn the_wheel_scrolls_a_table_and_at_its_end_nothing() {
    let ui = Ui::new();
    let files = files(&ui, 13);
    let below = ui.node(WidgetKind::Column, &[(PropertyId::Height, px(500.0))]);
    let column = ui.app.create(WidgetKind::Column).unwrap();
    for node in [files.node, below] {
        handled(ui.app.append(column, node));
    }
    let view = ui.app.create(WidgetKind::ScrollView).unwrap();
    handled(ui.app.append(view, column));
    let window = window_of(&ui, view);
    ui.settle();
    bring_to_front(&ui, window);
    let list = ui.handle(files.node);
    let place = |node| ui.observe(node).window_frame.y;
    turn_wheel_over(list);
    ui.wait_for("the rows scroll", || top(list) > 0);
    for _ in 0..4 {
        turn_wheel_over(list);
        ui.settle();
    }
    assert_eq!(place(files.node), 0.0);
    // One that has nothing to scroll leaves it to the view.
    files.change(&ui, |records| records.truncate(3));
    ui.settle();
    turn_wheel_over(list);
    ui.wait_for("the view scrolls", || place(files.node) < 0.0);
}

#[test]
fn ui_automation_has_the_names_of_a_table() {
    let ui = Ui::new();
    let files = files(&ui, 3);
    ui.set(files.node, PropertyId::AccessibleLabel, "Files");
    ui.set(files.size, PropertyId::AccessibleLabel, "Size in kB");
    window_of(&ui, files.node);
    ui.settle();
    // SAFETY: the class is that of the interface, and the calls are those of one that
    // is there.
    unsafe {
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).unwrap();
        let element = automation.ElementFromHandle(ui.handle(files.node)).unwrap();
        let name = |element: &IUIAutomationElement| {
            String::from_utf16_lossy(&element.CurrentName().unwrap())
        };
        assert_eq!(name(&element), "Files");
        let everything = automation.CreateTrueCondition().unwrap();
        let all = element.FindAll(TreeScope_Descendants, &everything).unwrap();
        let all = (0..all.Length().unwrap()).map(|at| all.GetElement(at).unwrap());
        let all: Vec<_> = all
            .map(|one| (one.CurrentControlType().unwrap(), name(&one)))
            .collect();
        let headings = all
            .iter()
            .filter(|(kind, _)| *kind == UIA_HeaderItemControlTypeId);
        let headings: Vec<&str> = headings.map(|(_, name)| name.as_str()).collect();
        assert_eq!(headings, ["Name", "Size in kB"], "{all:?}");
        for text in ["File 0", "0 kB", "File 2", "2 kB"] {
            assert!(
                all.iter().any(|(_, name)| name == text),
                "{text} in {all:?}"
            );
        }
    }
}

#[test]
fn the_rows_in_a_frame_that_is_too_low_are_none() {
    let ui = Ui::new();
    let files = files(&ui, 3);
    ui.length(files.node, PropertyId::Height, 5.0);
    ui.window(&[files.node]);
    ui.settle();
    let list = ui.handle(files.node);
    let in_view = || ui.app.table_rows(files.node).unwrap().1;
    assert_eq!(client(list), (300 - bar_width(), 5));
    assert_eq!(in_view(), 0..0);
    ui.length(files.node, PropertyId::Height, 200.0);
    ui.settle();
    assert_eq!(in_view(), 0..3);
    let last = POINT {
        x: 5,
        y: cell_area(list, 2, 0).top,
    };
    assert!(last.y > 0);
    let heading = ui.observe(files.size).frame;
    assert_eq!((heading.x, heading.y, heading.width), (210.0, 0.0, 90.0));
}
