//! Tab through a page in a program whose window has controls of its own: it goes into the
//! page, through all in it, and on to the program, in both directions.
//!
//! Such a program may ask `IsDialogMessage`, or it draws its controls itself, which Windows
//! does not know of then, and moves the focus on its own, as WPF does.

use std::time::Instant;

use nativane_core::{Align, NodeId, PropertyId, WidgetKind};
use nativane_win32::windows::Win32::Foundation::HWND;
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, SetFocus, VK_SHIFT, VK_TAB,
};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;

use crate::around::{Scene, focus, is_in, wait_for};
use crate::common::list::{Records, fill};
use crate::common::scrolling::px;
use crate::native_host::tab_field;
use crate::support::{PATIENCE, content};
use crate::user::{click, press};

/// A List of 3 records with a Checkbox and a Button in each row, all of them in view.
fn list(scene: &Scene, parent: NodeId) -> (NodeId, Vec<NodeId>) {
    let page = &scene.page;
    let list = page.node(parent, WidgetKind::List, "");
    page.set(list, PropertyId::RowHeight, px(30.0));
    page.set(list, PropertyId::Height, px(100.0));
    let records = fill(&page.app, list, 3, WidgetKind::Button, Align::Center);
    let order = std::iter::once(list).chain(rows(&records)).collect();
    (list, order)
}

fn rows(records: &Records) -> Vec<NodeId> {
    wait_for("the rows", || records.count_built() >= 3);
    let controls = |number| [records.row(number).check, records.row(number).other];
    (0..3).flat_map(controls).collect()
}

/// Tab goes from the field of the program through `order` to its button, and back.
#[track_caller]
fn passes(scene: &Scene, order: &[NodeId]) {
    let (page, around) = (&scene.page, &scene.around);
    around.come_to_front();
    page.wait_shown(*order.last().unwrap());
    // SAFETY: takes a handle.
    unsafe { SetFocus(Some(around.edit)) }.unwrap();
    for node in order {
        press(&[], VK_TAB);
        page.wait_focus(*node);
    }
    press(&[], VK_TAB);
    wait_for("the focus behind the page", || focus() == around.button);
    for node in order.iter().rev() {
        press(&[VK_SHIFT], VK_TAB);
        page.wait_focus(*node);
    }
    press(&[VK_SHIFT], VK_TAB);
    wait_for("the focus before the page", || focus() == around.edit);
}

#[test]
fn tab_leaves_a_page_with_a_button_alone() {
    let scene = Scene::new();
    let button = scene.page.button(scene.page.column, "one");
    passes(&scene, &[button]);
}

#[test]
fn tab_leaves_a_page_with_a_scroll_view_alone() {
    let scene = Scene::new();
    let view = scene.page.add(WidgetKind::ScrollView, "");
    let button = scene.page.button(view, "one");
    passes(&scene, &[button]);
}

#[test]
fn tab_leaves_a_page_with_a_list_alone() {
    let scene = Scene::new();
    let (_, order) = list(&scene, scene.page.column);
    passes(&scene, &order);
}

#[test]
fn tab_leaves_a_page_with_a_list_behind_a_button() {
    let scene = Scene::new();
    let button = scene.page.button(scene.page.column, "one");
    let (_, mut order) = list(&scene, scene.page.column);
    order.insert(0, button);
    passes(&scene, &order);
}

#[test]
fn tab_leaves_a_page_with_a_list_before_a_button() {
    let scene = Scene::new();
    let (_, mut order) = list(&scene, scene.page.column);
    order.push(scene.page.button(scene.page.column, "one"));
    passes(&scene, &order);
}

#[test]
fn tab_leaves_a_page_with_a_list_in_a_scroll_view() {
    let scene = Scene::new();
    let view = scene.page.add(WidgetKind::ScrollView, "");
    let (_, order) = list(&scene, view);
    passes(&scene, &order);
}

#[test]
fn tab_leaves_a_page_with_a_list_in_tabs() {
    let scene = Scene::new();
    let tabs = scene.page.add(WidgetKind::Tabs, "");
    let tab = scene.page.node(tabs, WidgetKind::Tab, "Tasks");
    let (_, mut order) = list(&scene, tab);
    order.insert(0, tabs);
    passes(&scene, &order);
}

#[test]
fn tab_leaves_a_page_with_a_table_alone() {
    let scene = Scene::new();
    let table = scene.page.add(WidgetKind::Table, "");
    scene.page.set(table, PropertyId::Height, px(100.0));
    scene.page.node(table, WidgetKind::TableColumn, "Name");
    passes(&scene, &[table]);
}

#[test]
fn tab_leaves_a_page_with_two_lists() {
    let scene = Scene::new();
    let (_, mut order) = list(&scene, scene.page.column);
    order.extend(list(&scene, scene.page.column).1);
    passes(&scene, &order);
}

/// Runs the loop of a program that has controls of its own, of which Windows knows nothing,
/// until `is_done`. It moves the focus in the page as a program in WPF does, and gives it to
/// `before` or `after` at an end of it. A key that the page has taken it does not get.
#[track_caller]
fn hosted(scene: &Scene, what: &str, mut is_done: impl FnMut() -> bool) {
    let (shell, around) = (scene.page.shell, &scene.around);
    let since = Instant::now();
    let mut message = wm::MSG::default();
    while !is_done() {
        assert!(since.elapsed() < PATIENCE, "never: {what}");
        // SAFETY: the message is there for the calls, and the others take handles, valid or
        // not, and numbers.
        unsafe {
            if !wm::PeekMessageW(&mut message, None, 0, 0, wm::PM_REMOVE).as_bool() {
                wm::MsgWaitForMultipleObjectsEx(None, 10, wm::QS_ALLINPUT, wm::MWMO_NONE);
            } else if message.message == wm::WM_KEYDOWN
                && message.wParam.0 == usize::from(VK_TAB.0)
                && is_in(shell, message.hwnd)
            {
                let back = GetKeyState(VK_SHIFT.0.into()) < 0;
                let next = |from: Option<HWND>, back| wm::GetNextDlgTabItem(shell, from, back);
                let (from, first) = (focus(), next(None, false).unwrap_or_default());
                let to = next(Some(from), back).unwrap_or_default();
                let leaves = to.is_invalid() || if back { from == first } else { to == first };
                let outside = if back { around.edit } else { around.button };
                let _ = SetFocus(Some(if leaves { outside } else { to }));
            } else {
                let _ = wm::TranslateMessage(&message);
                wm::DispatchMessageW(&message);
            }
        }
    }
}

/// Tab goes from the first of `order` through it and out of the page, and Shift+Tab from the
/// last back through it and out, in a program with controls of its own.
#[track_caller]
fn passes_in_a_host(scene: &Scene, order: &[NodeId]) {
    let (page, around) = (&scene.page, &scene.around);
    for own in [around.edit, around.button, around.last] {
        // SAFETY: takes handles and numbers. Windows sees no stop for Tab in them then.
        unsafe {
            let style = wm::GetWindowLongPtrW(own, wm::GWL_STYLE);
            wm::SetWindowLongPtrW(own, wm::GWL_STYLE, style & !(wm::WS_TABSTOP.0 as isize));
        }
    }
    around.come_to_front();
    page.wait_shown(order[0]);
    page.wait_shown(*order.last().unwrap());
    page.app.focus(order[0]).unwrap();
    page.wait_focus(order[0]);
    for node in &order[1..] {
        press(&[], VK_TAB);
        hosted(scene, "the next", || page.has_focus(*node));
    }
    press(&[], VK_TAB);
    hosted(scene, "the focus behind the page", || {
        focus() == around.button
    });
    page.app.focus(*order.last().unwrap()).unwrap();
    page.wait_focus(*order.last().unwrap());
    for node in order.iter().rev().skip(1) {
        press(&[VK_SHIFT], VK_TAB);
        hosted(scene, "the one before", || page.has_focus(*node));
    }
    press(&[VK_SHIFT], VK_TAB);
    hosted(scene, "the focus before the page", || {
        focus() == around.edit
    });
}

#[test]
fn a_host_gets_tab_at_both_ends_of_a_list_alone() {
    let scene = Scene::new();
    let (_, order) = list(&scene, scene.page.column);
    passes_in_a_host(&scene, &order);
}

#[test]
fn a_host_gets_tab_at_both_ends_of_a_list_in_a_scroll_view() {
    let scene = Scene::new();
    let view = scene.page.add(WidgetKind::ScrollView, "");
    let (_, order) = list(&scene, view);
    passes_in_a_host(&scene, &order);
}

#[test]
fn a_host_gets_tab_at_both_ends_of_a_list_beside_a_button() {
    let scene = Scene::new();
    let button = scene.page.button(scene.page.column, "one");
    let (_, mut order) = list(&scene, scene.page.column);
    order.insert(0, button);
    passes_in_a_host(&scene, &order);
}

/// Where Windows sees nothing but the page, it goes around the rows, as it does in a dialog.
#[test]
fn a_dialog_with_nothing_but_the_page_goes_around_the_rows() {
    let scene = Scene::new();
    let (page, around) = (&scene.page, &scene.around);
    let (list, order) = list(&scene, page.column);
    for own in [around.edit, around.button, around.last] {
        // SAFETY: takes a handle.
        unsafe { wm::DestroyWindow(own) }.unwrap();
    }
    around.come_to_front();
    page.wait_shown(*order.last().unwrap());
    page.app.focus(list).unwrap();
    page.wait_focus(list);
    for node in order[1..].iter().chain([&order[1]]) {
        press(&[], VK_TAB);
        page.wait_focus(*node);
    }
    press(&[VK_SHIFT], VK_TAB);
    page.wait_focus(list);
}

/// A control in the page loses the focus to nobody, and Tab goes on from there, in the page
/// and out of it.
#[test]
fn tab_goes_on_from_where_the_focus_was_in_the_page() {
    for is_dialog in [true, false] {
        let scene = Scene::new();
        let (page, around) = (&scene.page, &scene.around);
        let [first, second] = ["one", "two"].map(|text| page.button(page.column, text));
        if !is_dialog {
            around.is_no_dialog();
        }
        around.come_to_front();
        page.wait_shown(second);
        let lose = |node| {
            page.app.focus(node).unwrap();
            page.wait_focus(node);
            page.set(node, PropertyId::Enabled, false);
            wait_for("nobody to have it", || !page.has_focus(node));
        };
        let enable = |node| page.set(node, PropertyId::Enabled, true);
        lose(first);
        press(&[], VK_TAB);
        page.wait_focus(second);
        enable(first);
        lose(second);
        press(&[VK_SHIFT], VK_TAB);
        page.wait_focus(first);
        enable(second);
        lose(second);
        press(&[], VK_TAB);
        if !is_dialog {
            // Nothing leads out of the page, so it goes around.
            page.wait_focus(first);
            continue;
        }
        wait_for("the focus behind the page", || focus() == around.button);
        press(&[VK_SHIFT], VK_TAB);
        page.wait_focus(first);
        enable(second);
        lose(first);
        press(&[VK_SHIFT], VK_TAB);
        wait_for("the focus before the page", || focus() == around.edit);
        press(&[], VK_TAB);
        page.wait_focus(second);
    }
}

/// A field of the application at the end of the page takes Tab for itself. The key goes on
/// to the program, and not into the text.
#[test]
fn tab_goes_on_out_of_the_page_past_a_field_in_which_it_is_typed() {
    for is_back in [false, true] {
        let scene = Scene::new();
        let (page, around) = (&scene.page, &scene.around);
        let save = page.button(page.column, "Save");
        let host = page.app.create(WidgetKind::NativeHost).unwrap();
        let place = if is_back { 1 } else { 0 };
        page.app.insert(page.column, host, place).unwrap();
        let field = tab_field("text");
        nativane_win32::attach(&page.app, host, field).unwrap();
        around.come_to_front();
        page.wait_shown(host);
        page.app.focus(save).unwrap();
        page.wait_focus(save);
        page.set(save, PropertyId::Enabled, false);
        wait_for("nobody to have it", || !page.has_focus(save));
        press(if is_back { &[VK_SHIFT] } else { &[] }, VK_TAB);
        let behind = if is_back { around.edit } else { around.button };
        wait_for("the focus out of the page", || focus() == behind);
        assert_eq!(content(field), "text");
    }
}

/// Two Windows are in one window of a program. The focus is lost in one, then in the other.
#[test]
fn tab_goes_on_in_the_page_that_had_the_focus_last() {
    let scene = Scene::new();
    let (page, around) = (&scene.page, &scene.around);
    let in_first = ["one", "two"].map(|text| page.button(page.column, text));
    let window = page.app.create(WidgetKind::Window).unwrap();
    let column = page.node(window, WidgetKind::Column, "");
    let in_second = ["three", "four"].map(|text| page.button(column, text));
    let shell = nativane_win32::widget(&page.app, window).unwrap();
    // SAFETY: takes handles and numbers.
    unsafe {
        wm::SetParent(shell, Some(around.window)).unwrap();
        let flags = wm::SWP_NOACTIVATE | wm::SWP_SHOWWINDOW;
        let above = Some(wm::HWND_TOP);
        wm::SetWindowPos(shell, above, 250, 60, 200, 150, flags).unwrap();
    }
    around.come_to_front();
    page.wait_shown(in_first[1]);
    page.wait_shown(in_second[1]);
    for lost in [in_first[0], in_second[0]] {
        click(page.handle(lost), 1);
        page.wait_focus(lost);
        page.set(lost, PropertyId::Enabled, false);
        wait_for("nobody to have it", || !page.has_focus(lost));
    }
    press(&[], VK_TAB);
    page.wait_focus(in_second[1]);
}
