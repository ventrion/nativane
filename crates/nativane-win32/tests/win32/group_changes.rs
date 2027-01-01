//! What becomes of the groups for screen readers, and of what is in them, while the
//! application and the user go on.

use std::cell::Cell;

use nativane_core::{Action, Align, EventKind, NodeId, PropertyId, Value, WidgetKind};
use nativane_win32::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use nativane_win32::windows::Win32::UI::Controls::{EM_CANUNDO, TBM_GETTHUMBRECT};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetFocus, GetKeyState, SetFocus, VIRTUAL_KEY, VK_DOWN, VK_ESCAPE, VK_F24, VK_H,
    VK_LEFT, VK_MENU, VK_RETURN, VK_RIGHT, VK_TAB, VK_UP,
};
use nativane_win32::windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::{attach, control};

use super::groups::{
    assert_looks_the_same, automation, buttons, element, group, group_windows, heard, name, object,
    parent, seen,
};
use crate::common::layout::rescale;
use crate::common::menu::{Scene, titled};
use crate::common::resize::until;
use crate::common::select::{is_open, open, select as select_of};
use crate::support::{Ui, content, handled, insert, outer, post, selection, send};
use crate::user::{bring_to_front, drag, move_the_pointer_away, press};

/// Asks a window what it is, in both ways, as a screen reader does that comes.
fn ask(window: HWND) {
    name(&element(window));
    object(window);
}

fn capture() -> HWND {
    // SAFETY: takes nothing.
    unsafe { GetCapture() }
}

fn is_alive(window: HWND) -> bool {
    // SAFETY: takes a handle, valid or not.
    unsafe { wm::IsWindow(Some(window)) }.as_bool()
}

// ------------------------------------------------------ what leaves a group -----

/// How a group ends in the same turn in which the controls in it go elsewhere.
#[derive(Clone, Copy, Debug)]
enum End {
    Unnamed,
    Detached,
    Destroyed,
    /// With a group around it.
    DestroyedAround,
    /// With the ScrollView that it is in.
    DestroyedView,
    /// With the page of Tabs that it is on.
    DestroyedPage,
}

#[test]
fn a_control_outlives_the_group_that_it_has_left() {
    let ends = [
        End::Unnamed,
        End::Detached,
        End::Destroyed,
        End::DestroyedAround,
        End::DestroyedView,
        End::DestroyedPage,
    ];
    let ui = Ui::new();
    let field = ui.node(WidgetKind::TextInput, &[]);
    let host = ui.node(WidgetKind::NativeHost, &[]);
    let hosted = control("Edit", "hosted", wm::WS_TABSTOP, 80.0, 30.0).unwrap();
    handled(attach(&ui.app, host, hosted));
    let (window, column) = ui.window(&[field, host]);
    ui.settle();
    bring_to_front(&ui, window);
    let top = ui.handle(window);
    ask(top);
    ui.app.perform(field, &Action::Focus).unwrap();
    let handles = [field, host].map(|node| ui.handle(node));
    insert(handles[0], "some text");
    // The order in which the nodes of a turn are seen to is chance.
    for (end, _) in ends
        .into_iter()
        .flat_map(|end| (0..12).map(move |n| (end, n)))
    {
        let inner = group(&ui, WidgetKind::Column, "Inner", &[field, host]);
        let around = match end {
            End::DestroyedView => group(&ui, WidgetKind::ScrollView, "", &[inner]),
            End::DestroyedPage => {
                let page = ui.text(WidgetKind::Tab, "Page");
                handled(ui.app.append(page, inner));
                group(&ui, WidgetKind::Tabs, "", &[page])
            }
            _ => group(&ui, WidgetKind::Row, "Around", &[inner]),
        };
        handled(ui.app.append(column, around));
        ui.settle();
        assert!(!group_windows(top).is_empty());
        assert_ne!(parent(handles[0]), top);

        for node in [host, field] {
            handled(ui.app.insert(column, node, 0));
        }
        match end {
            End::Unnamed => ui.set(inner, PropertyId::AccessibleLabel, ""),
            End::Detached => handled(ui.app.detach(inner)),
            End::Destroyed => ui.app.destroy(inner).unwrap(),
            End::DestroyedAround | End::DestroyedView | End::DestroyedPage => {
                ui.app.destroy(around).unwrap();
            }
        }
        ui.settle();
        assert!(is_alive(handles[0]), "{end:?}");
        assert!(is_alive(hosted), "{end:?}");
        assert_eq!([field, host].map(|node| ui.handle(node)), handles);
        assert_eq!(handles.map(parent), [top; 2], "{end:?}");
        assert!(ui.is_focused(field), "{end:?}");
        assert_eq!(content(handles[0]), "some text");
        assert_eq!(selection(handles[0]), (9, 9));
        assert_ne!(send(handles[0], EM_CANUNDO, 0, 0), 0, "{end:?}");
        assert_eq!(
            (content(hosted), parent(hosted)),
            ("hosted".into(), handles[1])
        );
        if matches!(end, End::Unnamed | End::Detached | End::Destroyed) {
            ui.app.destroy(around).unwrap();
        }
        if matches!(end, End::Detached) {
            ui.app.destroy(inner).unwrap();
        }
        ui.settle();
        assert_eq!(group_windows(top), []);
    }
}

#[test]
fn a_group_gives_back_the_place_of_what_has_left_it() {
    for is_destroyed in [true, false] {
        let ui = Ui::new();
        let [one, two, beside] = buttons(&ui, ["one", "two", "beside"]);
        // Also where the container that it leaves has no name itself.
        let plain = group(&ui, WidgetKind::Row, "", &[one, two]);
        let small = group(&ui, WidgetKind::Row, "Small", &[plain]);
        for node in [one, two, plain] {
            ui.set(node, PropertyId::Shrink, 0.0);
        }
        for container in [plain, small] {
            // So no frame changes with what leaves it.
            ui.length(container, PropertyId::Width, 60.0);
            ui.length(container, PropertyId::Height, 12.0);
        }
        let (window, column) = ui.window(&[small, beside]);
        ui.set(column, PropertyId::Align, Align::Stretch);
        ui.length(window, PropertyId::Width, 300.0);
        ui.length(window, PropertyId::Height, 120.0);
        ui.settle();
        move_the_pointer_away();
        heard(&ui, window);
        // It is over the one beside.
        let places = [two, beside].map(|node| ui.observe(node).window_frame);
        assert!(places[0].y + places[0].height > places[1].y, "{places:?}");
        assert!(places[0].x < places[1].x + places[1].width, "{places:?}");
        if is_destroyed {
            ui.app.destroy(two).unwrap();
        } else {
            handled(ui.app.detach(two));
        }
        let (_, later) = seen(&ui, window, &[]);
        ui.set(small, PropertyId::AccessibleLabel, "");
        let (_, without) = seen(&ui, window, &[]);
        assert!(later == without, "it looks different, {is_destroyed}");
    }
}

// --------------------------------------------------------- what is seen -----

/// A Window with a group that has room left, over which a later Button sticks out, and one
/// from which two stick out. Returns it with the nodes in it.
fn crowded(ui: &Ui) -> (NodeId, [NodeId; 7]) {
    let [one, wide, two, three] = buttons(ui, ["one", "A wide button", "two", "three"]);
    let room = group(ui, WidgetKind::Row, "Room", &[one]);
    ui.length(room, PropertyId::Width, 150.0);
    ui.length(room, PropertyId::Height, 40.0);
    let narrow = group(ui, WidgetKind::Column, "", &[wide]);
    ui.length(narrow, PropertyId::Width, 20.0);
    ui.set(narrow, PropertyId::Align, Align::End);
    let small = group(ui, WidgetKind::Row, "Small", &[two, three]);
    for node in [room, narrow, wide, two, three, small] {
        ui.set(node, PropertyId::Shrink, 0.0);
    }
    ui.length(small, PropertyId::Width, 30.0);
    ui.length(small, PropertyId::Height, 12.0);
    let row = group(ui, WidgetKind::Row, "", &[room, narrow]);
    let (window, _) = ui.window(&[row, small]);
    ui.length(window, PropertyId::Width, 300.0);
    ui.length(window, PropertyId::Height, 120.0);
    (window, [one, wide, two, three, room, small, narrow])
}

#[test]
fn a_group_hides_nothing_where_it_is_empty() {
    let ui = Ui::new();
    let (window, nodes) = crowded(&ui);
    let [_, wide, _, _, room, ..] = nodes;
    ui.settle();
    move_the_pointer_away();
    let [wide_place, room_place] = [wide, room].map(|node| ui.observe(node).window_frame);
    assert!(
        wide_place.x < room_place.x + room_place.width,
        "{wide_place:?} {room_place:?}"
    );
    assert_looks_the_same(&ui, window, &nodes);
    bring_to_front(&ui, window);
    // And it can be used there.
    let place = outer(ui.handle(wide));
    let point = POINT {
        x: place.left + 3,
        y: i32::midpoint(place.top, place.bottom),
    };
    // SAFETY: a call of an interface that is there, and one that takes a point.
    let (found, under) = unsafe {
        let found = automation().ElementFromPoint(point).unwrap();
        (found, wm::WindowFromPoint(point))
    };
    assert_eq!(name(&found), "A wide button");
    assert_eq!(under, ui.handle(wide));
}

#[test]
fn a_group_without_controls_hides_nothing() {
    let ui = Ui::new();
    let [button] = buttons(&ui, ["A wide button"]);
    let empty = group(&ui, WidgetKind::Row, "Empty", &[]);
    ui.length(empty, PropertyId::Width, 150.0);
    ui.length(empty, PropertyId::Height, 40.0);
    let narrow = group(&ui, WidgetKind::Column, "", &[button]);
    ui.length(narrow, PropertyId::Width, 20.0);
    ui.set(narrow, PropertyId::Align, Align::End);
    for node in [empty, narrow, button] {
        ui.set(node, PropertyId::Shrink, 0.0);
    }
    let row = group(&ui, WidgetKind::Row, "", &[empty, narrow]);
    let (window, _) = ui.window(&[row]);
    ui.set(window, PropertyId::Title, "All");
    ui.settle();
    move_the_pointer_away();
    assert_looks_the_same(&ui, window, &[empty, button]);
    // It is there all the same.
    assert_eq!(heard(&ui, window), "All(Empty A wide button)");
}

/// The part of two pictures of the same size that is not the same: left, top, right, bottom.
fn differing(one: &[Vec<[u8; 3]>], other: &[Vec<[u8; 3]>]) -> Option<[usize; 4]> {
    let mut found: Option<[usize; 4]> = None;
    for (y, (one, other)) in one.iter().zip(other).enumerate() {
        for x in (0..one.len()).filter(|x| one[*x] != other[*x]) {
            let [left, top, right, bottom] = found.unwrap_or([x, y, x, y]);
            found = Some([left.min(x), top.min(y), right.max(x), bottom.max(y)]);
        }
    }
    found
}

#[test]
fn trial_minimized() {
    for (case, with_size, grouped) in [(0, false, false), (1, true, false), (2, true, true)] {
        let ui = Ui::new();
        let (window, _) = if grouped {
            let (window, _) = crowded(&ui);
            (window, ())
        } else {
            let (window, _, _) = crate::common::resize::wrapping(&ui);
            if with_size {
                ui.length(window, PropertyId::Height, 120.0);
            }
            (window, ())
        };
        ui.settle();
        move_the_pointer_away();
        let (_, on_screen) = seen(&ui, window, &[]);
        // SAFETY: takes a handle.
        let _ = unsafe { wm::ShowWindow(ui.handle(window), wm::SW_MINIMIZE) };
        let (_, before) = seen(&ui, window, &[]);
        let count = |picture: &[Vec<[u8; 3]>]| {
            let mut all = std::collections::BTreeMap::new();
            for pixel in picture.iter().flatten() {
                *all.entry(*pixel).or_insert(0) += 1;
            }
            let mut all: Vec<_> = all.into_iter().collect();
            all.sort_by_key(|(_, count)| -count);
            all.truncate(5);
            format!("{}x{} {all:?}", picture[0].len(), picture.len())
        };
        println!(
            "TRIAL {case} {:?}\n  {}\n  {}",
            differing(&before, &on_screen),
            count(&on_screen),
            count(&before)
        );
        let mut region = nativane_win32::windows::Win32::Foundation::RECT::default();
        // SAFETY: takes a handle and a place.
        let kind = unsafe {
            nativane_win32::windows::Win32::Graphics::Gdi::GetWindowRgnBox(
                ui.handle(window),
                &mut region,
            )
        };
        println!("  {kind:?} {region:?}");
    }
}

#[test]
fn a_minimized_window_shows_its_groups_as_before() {
    let ui = Ui::new();
    let (window, nodes) = crowded(&ui);
    ui.settle();
    move_the_pointer_away();
    let (_, on_screen) = seen(&ui, window, &[]);
    // SAFETY: takes a handle.
    let _ = unsafe { wm::ShowWindow(ui.handle(window), wm::SW_MINIMIZE) };
    let (_, before) = seen(&ui, window, &[]);
    assert_eq!(differing(&before, &on_screen), None);
    heard(&ui, window);
    assert_eq!(group_windows(ui.handle(window)).len(), 2);
    let (places, after) = seen(&ui, window, &nodes);
    assert_eq!(differing(&after, &before), None, "{places:#?}");
}

#[test]
fn groups_follow_another_scale() {
    let ui = Ui::new();
    let (window, nodes) = crowded(&ui);
    let [_, _, _, _, room, small, _] = nodes;
    ui.set(window, PropertyId::Title, "All");
    ui.settle();
    move_the_pointer_away();
    let expected = "All(Room(one) A wide button Small(two three))";
    assert_eq!(heard(&ui, window), expected);
    for dpi in [144, 96] {
        rescale(&ui, window, dpi);
        let with = seen(&ui, window, &nodes);
        assert_eq!(heard(&ui, window), expected, "{dpi}");
        for (node, label) in [(room, "Room"), (small, "Small")] {
            ui.set(node, PropertyId::AccessibleLabel, "");
            ui.settle();
            assert!(seen(&ui, window, &nodes) == with, "{label} at {dpi}");
            ui.set(node, PropertyId::AccessibleLabel, label);
        }
        ui.settle();
    }
}

// --------------------------------------------- while the user does something -----

/// The groups that are to come have come.
#[track_caller]
fn wait_for_groups(ui: &Ui, window: NodeId) {
    let top = ui.handle(window);
    ui.wait_for("the groups", || !group_windows(top).is_empty());
}

#[test]
fn a_screen_reader_that_comes_during_a_click_does_not_end_it() {
    let ui = Ui::new();
    let [button] = buttons(&ui, ["press"]);
    let label = ui.text(WidgetKind::Label, "before");
    let group = group(&ui, WidgetKind::Column, "Group", &[button, label]);
    let (window, _) = ui.window(&[group]);
    ui.set(window, PropertyId::Title, "All");
    ui.listen(button, EventKind::Click);
    ui.settle();
    bring_to_front(&ui, window);
    let (top, handle) = (ui.handle(window), ui.handle(button));
    let place = outer(handle);
    let middle = (
        i32::midpoint(place.left, place.right),
        i32::midpoint(place.top, place.bottom),
    );
    drag(&ui, &[middle], |_| {
        ui.wait_for("the press", || capture() == handle);
        ask(top);
        // Nor does a turn while the button is down.
        ui.set(label, PropertyId::Text, "after");
        ui.settle();
        assert_eq!(capture(), handle);
    });
    assert_eq!(ui.events(1), [(button, EventKind::Click, None)]);
    wait_for_groups(&ui, window);
    assert_eq!(heard(&ui, window), "All(Group(press after))");
}

#[test]
fn a_screen_reader_that_comes_during_a_drag_does_not_end_it() {
    let ui = Ui::new();
    let slider = ui.node(WidgetKind::Slider, &[(PropertyId::Step, 25.0.into())]);
    ui.length(slider, PropertyId::Width, 300.0);
    let label = ui.text(WidgetKind::Label, "0");
    let group = group(&ui, WidgetKind::Column, "Group", &[slider, label]);
    let (window, _) = ui.window(&[group]);
    ui.listen(slider, EventKind::Change);
    ui.settle();
    bring_to_front(&ui, window);
    let (top, trackbar) = (ui.handle(window), ui.handle(slider));
    let place = outer(trackbar);
    let mut thumb = RECT::default();
    send(trackbar, TBM_GETTHUMBRECT, 0, &raw mut thumb as isize);
    let first = i32::midpoint(thumb.left, thumb.right);
    let way = f64::from(place.right - place.left - 2 * first);
    let y = i32::midpoint(place.top, place.bottom);
    let at = |part: f64| (place.left + first + (way * part) as i32, y);
    let value = |ui: &Ui| ui.value(slider, PropertyId::Number);
    drag(&ui, &[0.0, 0.25, 0.5, 1.0].map(at), |index| match index {
        0 => ui.wait_for("the drag", || capture() == trackbar),
        _ => {
            let wanted = [0.0, 25.0, 50.0, 100.0][index];
            ui.wait_for("the value", || value(&ui) == Value::F64(wanted));
            ui.set(label, PropertyId::Text, format!("{wanted}").as_str());
            ui.settle();
            if index == 1 {
                ask(top);
            }
            assert_eq!(capture(), trackbar, "{wanted}");
        }
    });
    assert_eq!(value(&ui), Value::F64(100.0));
    wait_for_groups(&ui, window);
}

#[test]
fn a_screen_reader_that_comes_while_a_menu_is_open_leaves_it_open() {
    let scene = Scene::new();
    let item = scene.item(scene.file, &[titled("Open")]);
    scene
        .ui
        .set(scene.column, PropertyId::AccessibleLabel, "Group");
    scene.show();
    scene.focus_input();
    let window = scene.handle().0 as isize;
    scene.in_menu(move |user| {
        user.press_for(VK_DOWN, || user.open() == 1);
        until(|| user.bar.menu(0).is_marked(0));
        // The answer is for a screen reader alone.
        let what = wm::OBJID_CLIENT.0 as isize;
        send(HWND(window as *mut _), wm::WM_GETOBJECT, 0, what);
        assert_eq!(user.open(), 1);
        user.press_for(VK_RETURN, || user.is_over());
    });
    assert_eq!(scene.chosen(1), [item]);
    wait_for_groups(&scene.ui, scene.window);
    assert!(scene.ui.is_focused(scene.input));
}

#[test]
fn a_screen_reader_that_comes_to_an_open_select_leaves_it_open() {
    let ui = Ui::new();
    let choice = select_of(&ui, &["Small", "Large"], "Small");
    let group = group(&ui, WidgetKind::Column, "Group", &[choice]);
    let (window, _) = ui.window(&[group]);
    ui.settle();
    bring_to_front(&ui, window);
    ui.app.perform(choice, &Action::Focus).unwrap();
    open(&ui, choice);
    ask(ui.handle(window));
    assert!(is_open(&ui, choice));
    ui.set(group, PropertyId::AccessibleDescription, "More");
    ui.settle();
    assert!(is_open(&ui, choice));
    type_key(&ui, VK_DOWN);
    type_key(&ui, VK_RETURN);
    assert!(!is_open(&ui, choice));
    assert_eq!(
        ui.events(1),
        [(choice, EventKind::Change, Some("Large".into()))]
    );
    wait_for_groups(&ui, window);
    assert!(ui.is_focused(choice));
}

thread_local! {
    /// The window that [`ask_when_moved`] asks, and how often it has.
    static ASKED: Cell<(isize, usize)> = const { Cell::new((0, 0)) };
}

unsafe extern "system" fn ask_when_moved(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if message == wm::WM_WINDOWPOSCHANGED && ASKED.get().0 != 0 {
        let (asked, count) = ASKED.get();
        ASKED.set((asked, count + 1));
        ask(HWND(asked as *mut _));
    }
    // SAFETY: with what this function was called with.
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}

#[test]
fn the_first_question_may_come_in_the_middle_of_a_turn() {
    let ui = Ui::new();
    let host = ui.node(WidgetKind::NativeHost, &[]);
    let hosted = control("Button", "hosted", wm::WS_TABSTOP, 80.0, 30.0).unwrap();
    handled(attach(&ui.app, host, hosted));
    let [one, two] = buttons(&ui, ["one", "two"]);
    let first = group(&ui, WidgetKind::Column, "First", &[host, one]);
    let second = group(&ui, WidgetKind::Column, "Second", &[two]);
    let (window, _) = ui.window(&[first, second]);
    ui.set(window, PropertyId::Title, "All");
    ui.settle();
    // SAFETY: the function is there for as long as the program.
    let _ = unsafe { SetWindowSubclass(hosted, Some(ask_when_moved), 7, 0) };
    ASKED.set((ui.handle(window).0 as isize, 0));
    // With what changes the groups.
    handled(ui.app.insert(second, one, 0));
    ui.length(host, PropertyId::Width, 120.0);
    ui.settle();
    let (_, count) = ASKED.replace((0, 0));
    assert_ne!(count, 0);
    assert_eq!(group_windows(ui.handle(window)).len(), 2);
    assert_eq!(heard(&ui, window), "All(First((hosted)) Second(one two))");
}

// ------------------------------------------------------------- the keys -----

/// Has a key arrive where the focus is, and waits until it is handled.
#[track_caller]
fn type_key(ui: &Ui, VIRTUAL_KEY(key): VIRTUAL_KEY) {
    // SAFETY: takes nothing.
    post(unsafe { GetFocus() }, wm::WM_KEYDOWN, key.into(), 1);
    ui.wait_for("the key is handled", || {
        let mut next = wm::MSG::default();
        let (from, to) = (wm::WM_KEYFIRST, wm::WM_KEYLAST);
        // SAFETY: the message is there for the call to write into, and stays in the queue.
        !unsafe { wm::PeekMessageW(&mut next, None, from, to, wm::PM_NOREMOVE) }.as_bool()
    });
    ui.settle();
}

/// Presses a letter with Alt, and waits until that is handled.
#[track_caller]
fn press_with_alt(ui: &Ui, letter: VIRTUAL_KEY) {
    // A key that does nothing, and that the thread takes after the others.
    // SAFETY: takes a number.
    let is_on = || unsafe { GetKeyState(VK_F24.0.into()) } & 1;
    let before = is_on();
    press(&[VK_MENU], letter);
    press(&[], VK_F24);
    ui.wait_for("the keys are handled", || is_on() != before);
    ui.settle();
}

/// What each key does in each control: where the focus is then, and what has happened.
fn what_keys_do(ui: &Ui, controls: &[(&str, HWND)]) -> Vec<String> {
    let after = |name: &str, control: HWND, key: &str, act: &dyn Fn()| {
        // SAFETY: takes a handle.
        let _ = unsafe { SetFocus(Some(control)) };
        ui.settle();
        ui.take_events();
        act();
        // SAFETY: takes nothing.
        let focus = unsafe { GetFocus() };
        let now = controls.iter().find(|(_, control)| *control == focus);
        let now = now.map_or("nothing", |(name, _)| *name);
        format!("{key} in {name}: {now} {:?}", ui.take_events())
    };
    let keys = [
        VK_TAB, VK_RIGHT, VK_DOWN, VK_LEFT, VK_UP, VK_RETURN, VK_ESCAPE,
    ];
    let mut found = Vec::new();
    for &(name, control) in controls {
        for key in keys {
            let text = format!("{key:?}");
            found.push(after(name, control, &text, &|| type_key(ui, key)));
        }
        let act = || press_with_alt(ui, VK_H);
        found.push(after(name, control, "Alt and H", &act));
    }
    found
}

#[test]
fn every_key_does_the_same_in_a_group() {
    for kind in [WidgetKind::Window, WidgetKind::Dialog] {
        let ui = Ui::new();
        let names = ["one", "two", "three", "four", "five", "six"];
        let all = buttons(&ui, names);
        let [one, two, three, four, five, six] = all;
        let field = ui.node(WidgetKind::TextInput, &[]);
        let check = ui.text(WidgetKind::Checkbox, "check");
        let host = ui.node(WidgetKind::NativeHost, &[]);
        let hosted = control("Button", "&Hosted", wm::WS_TABSTOP, 80.0, 30.0).unwrap();
        handled(attach(&ui.app, host, hosted));
        let inner = group(&ui, WidgetKind::Row, "Inner", &[two, three]);
        let outer = group(&ui, WidgetKind::Column, "Outer", &[one, inner, field, four]);
        let last = group(&ui, WidgetKind::Column, "Last", &[check, host, six]);
        let all_nodes = [outer, five, last];
        let (below, _) = ui.window(&[]);
        let window = match kind {
            WidgetKind::Window => ui.window(&all_nodes).0,
            _ => {
                let dialog = ui.node(kind, &[(PropertyId::Title, "Dialog".into())]);
                let column = group(&ui, WidgetKind::Column, "", &all_nodes);
                handled(ui.app.append(dialog, column));
                ui.set(six, PropertyId::Primary, true);
                ui.settle();
                handled(ui.app.open(dialog, below));
                dialog
            }
        };
        for button in all {
            ui.listen(button, EventKind::Click);
        }
        ui.listen(window, EventKind::CloseRequested);
        ui.settle();
        bring_to_front(&ui, window);
        let mut controls: Vec<(&str, HWND)> = names
            .into_iter()
            .zip(all.map(|button| ui.handle(button)))
            .collect();
        controls.push(("field", ui.handle(field)));
        controls.push(("check", ui.handle(check)));
        controls.push(("hosted", hosted));
        let before = what_keys_do(&ui, &controls);
        ask(ui.handle(window));
        assert_eq!(group_windows(ui.handle(window)).len(), 3);
        let after = what_keys_do(&ui, &controls);
        let pairs = before.iter().zip(&after);
        println!("TRIAL {before:#?}");
        let differing: Vec<_> = pairs.filter(|(before, after)| before != after).collect();
        assert!(
            differing.is_empty(),
            "{kind:?}: {differing:#?}, of {before:#?}"
        );
    }
}
