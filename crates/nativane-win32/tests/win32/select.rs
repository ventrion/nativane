//! The combo box of a Select. What it shows is read from the control itself, as the
//! tree has the value also when the control cannot show it.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::mpsc::{self, TryRecvError};
use std::thread;

use nativane_core::{Action, Align, EventKind, NodeId, PropertyId, Strings, Value, WidgetKind};
use nativane_win32::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use nativane_win32::windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, GetMonitorInfoW, HDC,
    IntersectClipRect, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, ReleaseDC,
    SRCCOPY, SelectObject,
};
use nativane_win32::windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use nativane_win32::windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomationExpandCollapsePattern,
    IUIAutomationSelectionItemPattern, IUIAutomationValuePattern, TreeScope_Descendants,
    UIA_ComboBoxControlTypeId, UIA_ExpandCollapsePatternId, UIA_ListItemControlTypeId,
    UIA_SelectionItemPatternId, UIA_ValuePatternId,
};
use nativane_win32::windows::Win32::UI::Controls::{COMBOBOXINFO, GetComboBoxInfo};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    VIRTUAL_KEY, VK_DOWN, VK_ESCAPE, VK_F4, VK_RETURN, VK_UP,
};
use nativane_win32::windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;

use crate::layout::rescale;
use crate::looks::{contrast, luminance};
use crate::support::{Seen, Ui, content, handled, outer, post, send};
use crate::user::{bring_to_front, click, click_at, move_the_pointer_away, press, type_text};

const LONG: &str = "An option that is much longer than all of the others";

fn list(options: &[&str]) -> Strings {
    options.iter().copied().collect()
}

fn select(ui: &Ui, options: &[&str], value: &str) -> NodeId {
    let node = ui.node(
        WidgetKind::Select,
        &[
            (PropertyId::Options, list(options).into()),
            (PropertyId::Value, value.into()),
        ],
    );
    ui.listen(node, EventKind::Change);
    node
}

/// One in a window, and the window.
fn shown_select(ui: &Ui, options: &[&str], value: &str) -> (NodeId, NodeId) {
    let node = select(ui, options, value);
    let (window, column) = ui.window(&[node]);
    ui.set(column, PropertyId::Align, Align::Start);
    ui.settle();
    (node, window)
}

fn chosen(node: NodeId, value: &str) -> Seen {
    (node, EventKind::Change, Some(value.into()))
}

/// The text in the closed control, and the place of its option.
fn shown(ui: &Ui, node: NodeId) -> (String, isize) {
    let combo = ui.handle(node);
    (content(combo), send(combo, wm::CB_GETCURSEL, 0, 0))
}

fn is_open(ui: &Ui, node: NodeId) -> bool {
    send(ui.handle(node), wm::CB_GETDROPPEDSTATE, 0, 0) != 0
}

fn open(ui: &Ui, node: NodeId) {
    send(ui.handle(node), wm::CB_SHOWDROPDOWN, 1, 0);
    assert!(is_open(ui, node));
}

/// Presses a key in the control, whatever window is in front.
fn key(ui: &Ui, node: NodeId, key: VIRTUAL_KEY) {
    send(ui.handle(node), wm::WM_KEYDOWN, key.0.into(), 1);
}

fn info(combo: HWND) -> COMBOBOXINFO {
    let mut info = COMBOBOXINFO {
        cbSize: size_of::<COMBOBOXINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` says how large it is, and is there for the call to write into.
    unsafe { GetComboBoxInfo(combo, &mut info) }.unwrap();
    info
}

fn size(area: RECT) -> (i32, i32) {
    (area.right - area.left, area.bottom - area.top)
}

/// What is on the screen there, as rows of red, green and blue.
pub fn on_screen(area: RECT) -> Vec<Vec<[u8; 3]>> {
    drawn(size(area), |context, screen| {
        let (width, height) = size(area);
        let (x, y) = (area.left, area.top);
        // SAFETY: both contexts are there while this runs.
        unsafe { BitBlt(context, 0, 0, width, height, Some(screen), x, y, SRCCOPY) }.unwrap();
    })
}

/// What a control prints of itself, but for what is right of `right`, which is not
/// to be drawn on, as if it were off the screen.
fn printed(control: HWND, right: Option<i32>) -> Vec<Vec<[u8; 3]>> {
    let (width, height) = size(outer(control));
    drawn((width, height), |context, _| {
        if let Some(right) = right {
            // SAFETY: the context is there while this runs.
            unsafe { IntersectClipRect(context, 0, 0, right, height) };
        }
        // `PRF_CLIENT`.
        send(control, wm::WM_PRINTCLIENT, context.0 as usize, 4);
    })
}

/// A picture of this size, which `draw` paints with a context for it and one of the
/// screen.
fn drawn((width, height): (i32, i32), draw: impl FnOnce(HDC, HDC)) -> Vec<Vec<[u8; 3]>> {
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            // From the top.
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bytes = vec![0_u8; (width * height * 4) as usize];
    // SAFETY: each object is deleted once, and there is room for all the pixels.
    let lines = unsafe {
        let screen = GetDC(None);
        let context = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        let before = SelectObject(context, bitmap.into());
        draw(context, screen);
        SelectObject(context, before);
        let place = Some(bytes.as_mut_ptr().cast());
        let lines = GetDIBits(
            context,
            bitmap,
            0,
            height as u32,
            place,
            &mut info,
            DIB_RGB_COLORS,
        );
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(context);
        ReleaseDC(None, screen);
        lines
    };
    assert_eq!(lines, height);
    let rows = bytes.chunks_exact(width as usize * 4);
    rows.map(|row| {
        let pixels = row.as_chunks::<4>().0.iter();
        pixels
            .map(|[blue, green, red, _]| [*red, *green, *blue])
            .collect()
    })
    .collect()
}

#[test]
fn the_control_shows_the_option_that_is_the_value() {
    let ui = Ui::new();
    let (node, _) = shown_select(&ui, &["A4", "Letter"], "Letter");
    assert_eq!(shown(&ui, node), ("Letter".into(), 1));
    // Without its option nothing is shown, and the value stays.
    ui.set(node, PropertyId::Options, list(&["A4", "Legal"]));
    ui.settle();
    assert_eq!(shown(&ui, node), (String::new(), -1));
    assert_eq!(ui.value(node, PropertyId::Value), "Letter".into());
    // It is shown again with the option, wherever that is.
    ui.set(node, PropertyId::Options, list(&["Letter", "A4", "letter"]));
    ui.settle();
    assert_eq!(shown(&ui, node), ("Letter".into(), 0));
    ui.set(node, PropertyId::Value, "letter");
    ui.settle();
    assert_eq!(shown(&ui, node), ("letter".into(), 2));
    // Both in one turn, in either order.
    ui.set(node, PropertyId::Options, list(&["One", "Two"]));
    ui.set(node, PropertyId::Value, "Two");
    ui.settle();
    assert_eq!(shown(&ui, node), ("Two".into(), 1));
    ui.set(node, PropertyId::Value, "Red & green");
    ui.set(node, PropertyId::Options, list(&["Red & green", "Two"]));
    ui.settle();
    assert_eq!(shown(&ui, node), ("Red & green".into(), 0));
    ui.set(node, PropertyId::Value, "");
    ui.settle();
    assert_eq!(shown(&ui, node), (String::new(), -1));
    ui.set(node, PropertyId::Options, list(&[]));
    ui.settle();
    assert_eq!(shown(&ui, node), (String::new(), -1));
    // Windows holds no U+0000, but the application gets what it has given.
    ui.set(node, PropertyId::Options, list(&["a\0b", "a\u{fffd}b"]));
    ui.settle();
    key(&ui, node, VK_DOWN);
    assert_eq!(ui.events(1), [chosen(node, "a\0b")]);
    assert_eq!(shown(&ui, node), ("a\u{fffd}b".into(), 0));
}

#[test]
fn a_choice_that_a_handler_undoes_is_undone_in_the_control() {
    let ui = Ui::new();
    let node = select(&ui, &["A4", "Letter"], "Letter");
    let app = ui.app.clone();
    let seen = Rc::new(Cell::new(0));
    let count = Rc::clone(&seen);
    handled(ui.app.set_handler(node, EventKind::Change, move |event| {
        count.set(count.get() + 1);
        app.set(event.node, PropertyId::Value, "Letter").unwrap();
    }));
    ui.window(&[node]);
    ui.settle();
    for _ in 0..2 {
        let before = seen.get();
        key(&ui, node, VK_UP);
        assert_eq!(shown(&ui, node).0, "A4");
        ui.wait_for("the handler", || seen.get() > before);
        ui.settle();
        assert_eq!(shown(&ui, node), ("Letter".into(), 1));
    }
    assert_eq!(seen.get(), 2);
}

#[test]
fn a_choice_is_kept_when_the_options_change_before_it_is_handled() {
    let ui = Ui::new();
    let (node, _) = shown_select(&ui, &["A4", "Letter"], "Letter");
    let more = list(&["Letter", "Legal", "A4"]);
    ui.set(node, PropertyId::Options, more);
    key(&ui, node, VK_UP);
    ui.settle();
    assert_eq!(ui.take_events(), [chosen(node, "A4")]);
    assert_eq!(shown(&ui, node), ("A4".into(), 2));
    // The choice also counts without its option, which is shown when it is back.
    ui.set(node, PropertyId::Options, list(&["Letter", "A4"]));
    key(&ui, node, VK_UP);
    ui.settle();
    assert_eq!(ui.take_events(), [chosen(node, "Legal")]);
    assert_eq!(shown(&ui, node), (String::new(), -1));
    ui.set(node, PropertyId::Options, list(&["Letter", "Legal"]));
    ui.settle();
    assert_eq!(shown(&ui, node), ("Legal".into(), 1));
    // A change of anything else leaves it alone.
    key(&ui, node, VK_UP);
    ui.set(node, PropertyId::AccessibleLabel, "Paper");
    ui.length(node, PropertyId::Width, 200.0);
    ui.settle();
    assert_eq!(ui.take_events(), [chosen(node, "Letter")]);
    assert_eq!(shown(&ui, node), ("Letter".into(), 0));
}

#[test]
fn the_open_list_changes_nothing_until_an_option_is_taken() {
    let ui = Ui::new();
    let (node, window) = shown_select(&ui, &["One", "Two", "Three", "Four"], "Two");
    handled(ui.app.focus(node));
    let show = |how| {
        // SAFETY: takes a handle and a constant.
        let _ = unsafe { wm::ShowWindow(ui.handle(window), how) };
    };
    let leave: [&dyn Fn(); 7] = [
        &|| key(&ui, node, VK_ESCAPE),
        &|| {
            send(ui.handle(node), wm::CB_SHOWDROPDOWN, 0, 0);
        },
        &|| {
            send(ui.handle(node), wm::WM_KILLFOCUS, 0, 0);
        },
        &|| {
            // As with a click elsewhere, which the list gets.
            let list = info(ui.handle(node)).hwndList;
            send(list, wm::WM_LBUTTONDOWN, 1, 0x7000_7000);
            send(list, wm::WM_LBUTTONUP, 0, 0x7000_7000);
        },
        &|| {
            send(ui.handle(node), wm::WM_THEMECHANGED, 0, 0);
        },
        // Windows says of these that the user has taken the option.
        &|| show(wm::SW_MINIMIZE),
        &|| show(wm::SW_HIDE),
    ];
    for (index, leave) in leave.iter().enumerate() {
        open(&ui, node);
        key(&ui, node, VK_DOWN);
        key(&ui, node, VK_DOWN);
        assert_eq!(shown(&ui, node).1, 3, "{index}");
        ui.settle();
        assert_eq!(ui.take_events(), [], "{index}");
        leave();
        assert!(!is_open(&ui, node), "{index}");
        assert_eq!(shown(&ui, node), ("Two".into(), 1), "{index}");
        show(wm::SW_RESTORE);
        ui.settle();
        assert_eq!(ui.take_events(), [], "{index}");
    }
    // Return and F4 take the option, once.
    for (close, option) in [(VK_RETURN, "Three"), (VK_F4, "Four")] {
        open(&ui, node);
        key(&ui, node, VK_DOWN);
        key(&ui, node, close);
        assert!(!is_open(&ui, node));
        ui.settle();
        assert_eq!(ui.take_events(), [chosen(node, option)]);
        assert_eq!(shown(&ui, node).0, option);
    }
    // The option that is chosen already is no change.
    open(&ui, node);
    key(&ui, node, VK_RETURN);
    ui.settle();
    assert_eq!(ui.take_events(), []);
    // The closed control takes the next option at once.
    key(&ui, node, VK_UP);
    assert_eq!(ui.events(1), [chosen(node, "Three")]);
}

#[test]
fn a_user_chooses_with_the_mouse_and_the_keyboard() {
    let ui = Ui::new();
    let (node, window) = shown_select(&ui, &["One", "Two", "Three", "Four"], "Two");
    bring_to_front(&ui, window);
    let row = |index: i32| {
        let list = outer(info(ui.handle(node)).hwndList);
        let height = send(ui.handle(node), wm::CB_GETITEMHEIGHT, 0, 0) as i32;
        let y = list.top + 1 + height * index + height / 2;
        POINT {
            x: list.left + 20,
            y,
        }
    };
    click(ui.handle(node), 1);
    ui.wait_for("the list is open", || is_open(&ui, node));
    ui.settle();
    assert!(ui.is_focused(node));
    click_at(row(2));
    assert_eq!(ui.events(1), [chosen(node, "Three")]);
    assert!(!is_open(&ui, node));
    assert_eq!(shown(&ui, node), ("Three".into(), 2));
    // The keys go through the loop, which knows those of a dialog.
    press(&[], VK_F4);
    ui.wait_for("the list is open", || is_open(&ui, node));
    press(&[], VK_UP);
    ui.wait_for("the key arrives", || shown(&ui, node).1 == 1);
    press(&[], VK_ESCAPE);
    ui.wait_for("the list is closed", || !is_open(&ui, node));
    assert_eq!(shown(&ui, node).0, "Three");
    press(&[], VK_F4);
    ui.wait_for("the list is open", || is_open(&ui, node));
    press(&[], VK_UP);
    press(&[], VK_RETURN);
    assert_eq!(ui.events(1), [chosen(node, "Two")]);
    assert!(!is_open(&ui, node) && ui.is_focused(node));
    press(&[], VK_DOWN);
    assert_eq!(ui.events(1), [chosen(node, "Three")]);
    type_text("o");
    assert_eq!(ui.events(1), [chosen(node, "One")]);
    // A click elsewhere closes the list and changes nothing.
    click(ui.handle(node), 1);
    ui.wait_for("the list is open", || is_open(&ui, node));
    press(&[], VK_DOWN);
    ui.wait_for("the key arrives", || shown(&ui, node).1 == 1);
    let title = outer(ui.handle(window));
    click_at(POINT {
        x: title.left + 60,
        y: title.top + 12,
    });
    ui.wait_for("the list is closed", || !is_open(&ui, node));
    ui.settle();
    assert_eq!(shown(&ui, node).0, "One");
    assert_eq!(ui.take_events(), []);
}

unsafe extern "system" fn count_wheel(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    count: usize,
) -> LRESULT {
    if message == wm::WM_MOUSEWHEEL {
        // SAFETY: the test keeps the number for as long as the window is there.
        let count = unsafe { &*std::ptr::with_exposed_provenance::<Cell<u32>>(count) };
        count.set(count.get() + 1);
        return LRESULT(0);
    }
    // SAFETY: with what this function was called with.
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}

#[test]
fn the_wheel_over_a_closed_select_goes_to_what_is_around_it() {
    let count = Box::new(Cell::new(0_u32));
    let ui = Ui::new();
    let many: Vec<String> = (0..60).map(|n| format!("Option {n}")).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    let (node, window) = shown_select(&ui, &many, "Option 1");
    let place = (&raw const *count).expose_provenance();
    // SAFETY: a function of this module, and a number that outlives the window.
    let is_set = unsafe { SetWindowSubclass(ui.handle(window), Some(count_wheel), 7, place) };
    assert!(is_set.as_bool());
    handled(ui.app.focus(node));
    let down = (-120_i32 << 16) as u32 as usize;
    for turns in 1..4 {
        send(ui.handle(node), wm::WM_MOUSEWHEEL, down, 0);
        assert_eq!(count.get(), turns);
    }
    ui.settle();
    assert_eq!(shown(&ui, node).1, 1);
    // An open list is scrolled, which chooses nothing.
    open(&ui, node);
    let top = || send(ui.handle(node), wm::CB_GETTOPINDEX, 0, 0);
    let before = top();
    send(ui.handle(node), wm::WM_MOUSEWHEEL, down, 0);
    assert!(top() > before && count.get() == 3, "{} {before}", top());
    key(&ui, node, VK_ESCAPE);
    ui.settle();
    assert_eq!(shown(&ui, node).1, 1);
    assert_eq!(ui.take_events(), []);
}

#[test]
fn a_select_is_as_wide_as_its_longest_option_and_keeps_its_arrow() {
    let ui = Ui::new();
    let [longest, short, wide, narrow] =
        [LONG, "A4", LONG, LONG].map(|value| select(&ui, &["A4", LONG, "Legal"], value));
    ui.length(wide, PropertyId::Width, 500.0);
    ui.length(narrow, PropertyId::Width, 90.0);
    let (_, column) = ui.window(&[longest, short, wide, narrow]);
    ui.set(column, PropertyId::Align, Align::Start);
    ui.settle();
    move_the_pointer_away();
    let [natural, other, cut] = [longest, short, narrow].map(|node| ui.observe(node));
    assert_eq!(natural.frame.width, other.frame.width);
    assert!(natural.frame.width > 200.0 && natural.frame.width < 400.0);
    assert_eq!(cut.frame.width, 90.0);
    assert!(cut.content_size.width > 200.0);
    // The whole text is there: beside its arrow, the control with the natural width
    // shows what a wider one does.
    let [natural, wide, narrow] = [longest, wide, narrow].map(|node| ui.picture(node));
    const ARROW: usize = 20;
    let width = natural[0].len() - ARROW;
    let part = |picture: &[Vec<[u8; 3]>], columns: std::ops::Range<usize>| -> Vec<_> {
        let rows = picture.iter();
        rows.map(|row| row[columns.clone()].to_vec()).collect()
    };
    assert!(part(&natural, 4..width) == part(&wide, 4..width));
    let end = |picture: &[Vec<[u8; 3]>]| {
        let width = picture[0].len();
        part(picture, width - 16..width)
    };
    assert!(end(&natural) == end(&wide) && end(&narrow) == end(&wide));
}

#[test]
fn an_ampersand_is_shown() {
    let ui = Ui::new();
    let [two, four] = ["&&", "&&&&"].map(|value| select(&ui, &[value], value));
    let nodes = [two, four];
    for node in nodes {
        ui.length(node, PropertyId::Width, 120.0);
    }
    ui.window(&nodes);
    ui.settle();
    move_the_pointer_away();
    let ink = nodes.map(|node| {
        let picture = ui.picture(node);
        let rows = &picture[4..picture.len() - 4];
        let ground = rows[0][60];
        let columns = 4..90;
        let is_ink = |column: &usize| rows.iter().any(|row| row[*column] != ground);
        columns.filter(is_ink).max().unwrap()
    });
    assert!(ink[1] > ink[0] + 10, "{ink:?}");
}

#[test]
fn a_select_has_the_height_of_its_frame() {
    let ui = Ui::new();
    let (node, _) = shown_select(&ui, &["A4", "Letter"], "A4");
    let input = ui.node(WidgetKind::TextInput, &[]);
    ui.window(&[input]);
    ui.settle();
    let natural = ui.observe(node).frame.height;
    assert_eq!(natural, ui.observe(input).frame.height);
    for height in [12.0, 20.0, 48.0, 300.0, natural] {
        ui.length(node, PropertyId::Height, height);
        ui.settle();
        assert_eq!(ui.observe(node).frame.height, height);
        // Whatever makes the control compute its size anew.
        send(ui.handle(node), wm::WM_THEMECHANGED, 0, 0);
        ui.set(
            node,
            PropertyId::Options,
            list(&["A4", &height.to_string()]),
        );
        // Another width does that too.
        ui.length(node, PropertyId::Width, 100.0 + height / 4.0);
        ui.settle();
        assert_eq!(ui.observe(node).frame.height, height);
        assert_eq!(shown(&ui, node).0, "A4");
        // The control fills its frame, with a border around the text. Windows has no
        // field that is higher than 255 pixels, and the rest is empty then.
        let text = info(ui.handle(node)).rcItem;
        let field = (height as i32 - 6).min(255);
        assert_eq!((text.top, text.bottom), (3, 3 + field), "{height}");
        let picture = ui.picture(node);
        let (last, ground) = (picture.len() - 1, luminance([240; 3]));
        if height == 300.0 {
            let below = luminance(picture[last][40]);
            assert!((below - ground).abs() < 0.05, "{below}");
        }
    }
}

#[test]
fn an_open_list_closes_without_a_choice() {
    let ui = Ui::new();
    let options = ["One", "Two", "Three"];
    let (node, window) = shown_select(&ui, &options, "Two");
    let changes: [(&str, &dyn Fn()); 4] = [
        ("options", &|| {
            ui.set(node, PropertyId::Options, list(&["Three", "Two"]));
        }),
        ("both", &|| {
            ui.set(node, PropertyId::Options, list(&["Two", "Five"]));
            ui.set(node, PropertyId::Value, "Five");
        }),
        ("disabled", &|| ui.set(node, PropertyId::Enabled, false)),
        ("hidden", &|| ui.set(node, PropertyId::Visible, false)),
    ];
    for (name, change) in changes {
        ui.set(node, PropertyId::Options, list(&options));
        ui.set(node, PropertyId::Value, "Two");
        ui.set(node, PropertyId::Enabled, true);
        ui.set(node, PropertyId::Visible, true);
        ui.settle();
        handled(ui.app.focus(node));
        open(&ui, node);
        key(&ui, node, VK_DOWN);
        let list = info(ui.handle(node)).hwndList;
        change();
        ui.settle();
        assert!(!is_open(&ui, node), "{name}");
        // SAFETY: takes a handle.
        assert!(!unsafe { wm::IsWindowVisible(list) }.as_bool(), "{name}");
        let value = if name == "both" { "Five" } else { "Two" };
        assert_eq!(shown(&ui, node).0, value, "{name}");
        assert_eq!(ui.take_events(), [], "{name}");
    }
    ui.set(node, PropertyId::Visible, true);
    ui.settle();
    // The window, and then the node.
    for destroyed in [window, node] {
        open(&ui, node);
        key(&ui, node, VK_UP);
        let list = info(ui.handle(node)).hwndList;
        if destroyed == window {
            ui.set(window, PropertyId::Visible, false);
        } else {
            handled(ui.app.destroy(node));
        }
        ui.settle();
        // SAFETY: takes a handle.
        assert!(!unsafe { wm::IsWindowVisible(list) }.as_bool());
        if destroyed == window {
            ui.set(window, PropertyId::Visible, true);
            ui.settle();
        }
    }
    assert_eq!(ui.take_events(), []);
}

#[test]
fn an_open_list_closes_when_its_select_moves_to_another_window() {
    let ui = Ui::new();
    let (node, _) = shown_select(&ui, &["One", "Two", "Three"], "Two");
    let label = ui.text(WidgetKind::Label, "There");
    let (_, there) = ui.window(&[label]);
    ui.settle();
    handled(ui.app.focus(node));
    open(&ui, node);
    key(&ui, node, VK_DOWN);
    let list = info(ui.handle(node)).hwndList;
    handled(ui.app.append(there, node));
    ui.settle();
    assert!(!is_open(&ui, node));
    // SAFETY: takes a handle.
    assert!(!unsafe { wm::IsWindowVisible(list) }.as_bool());
    assert_eq!(shown(&ui, node), ("Two".into(), 1));
    assert_eq!(ui.take_events(), []);
}

#[test]
fn a_window_is_destroyed_while_a_list_in_it_is_open() {
    let ui = Ui::new();
    let (node, window) = shown_select(&ui, &["One", "Two", "Three"], "Two");
    // Without another window the application would end with this one.
    let label = ui.text(WidgetKind::Label, "Stays");
    ui.window(&[label]);
    ui.settle();
    handled(ui.app.focus(node));
    open(&ui, node);
    key(&ui, node, VK_DOWN);
    let combo = ui.handle(node);
    let list = info(combo).hwndList;
    handled(ui.app.destroy(window));
    ui.settle();
    // SAFETY: take handles, valid or not.
    unsafe {
        assert!(!wm::IsWindow(Some(combo)).as_bool());
        assert!(!wm::IsWindowVisible(list).as_bool());
    }
    assert_eq!(ui.take_events(), []);
}

#[test]
fn an_open_list_stays_when_the_value_changes_or_the_control_moves() {
    let ui = Ui::new();
    let label = ui.text(WidgetKind::Label, "Above");
    let node = select(&ui, &["One", "Two", "Three"], "Two");
    ui.window(&[label, node]);
    ui.settle();
    open(&ui, node);
    let place = || outer(info(ui.handle(node)).hwndList);
    let before = (outer(ui.handle(node)), place());
    ui.set(node, PropertyId::Value, "Three");
    ui.length(label, PropertyId::Height, 60.0);
    ui.settle();
    assert!(is_open(&ui, node));
    let after = (outer(ui.handle(node)), place());
    assert!(after.0.top > before.0.top);
    assert_eq!(after.1.top - before.1.top, after.0.top - before.0.top);
    key(&ui, node, VK_UP);
    key(&ui, node, VK_ESCAPE);
    assert_eq!(shown(&ui, node).0, "Three");
    ui.settle();
    assert_eq!(ui.take_events(), []);
}

/// The free part of the screen of a window.
fn free(window: HWND) -> RECT {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` says how large it is, and is there for the call to write into.
    unsafe {
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        assert!(GetMonitorInfoW(monitor, &mut info).as_bool());
    }
    info.rcWork
}

#[test]
fn an_open_list_shows_whole_options_and_has_room_on_the_screen() {
    let ui = Ui::new();
    let few = select(&ui, &["A4", LONG], "A4");
    let texts: Vec<String> = (0..100).map(|n| format!("Option {n}")).collect();
    let many: Vec<&str> = texts.iter().map(String::as_str).collect();
    let many = select(&ui, &many, "Option 1");
    for node in [few, many] {
        ui.length(node, PropertyId::Width, 90.0);
    }
    let (window, column) = ui.window(&[few, many]);
    ui.set(column, PropertyId::Align, Align::Start);
    ui.settle();
    let natural = ui.observe(few).content_size.width;
    for dpi in [96, 192] {
        if dpi != 96 {
            rescale(&ui, window, dpi);
            ui.settle();
            assert_eq!(ui.observe(few).frame.width, 90.0);
        }
        let scale = f64::from(dpi) / 96.0;
        open(&ui, few);
        let (width, height) = size(outer(info(ui.handle(few)).hwndList));
        let row = send(ui.handle(few), wm::CB_GETITEMHEIGHT, 0, 0) as i32;
        assert!(row >= (15.0 * scale) as i32, "{row} at {dpi}");
        assert_eq!(height, 2 * row + 2, "{dpi}");
        assert!(
            f64::from(width) > (natural - 30.0) * scale,
            "{width} at {dpi}"
        );
        key(&ui, few, VK_ESCAPE);
        open(&ui, many);
        let area = outer(info(ui.handle(many)).hwndList);
        let free = free(ui.handle(many));
        assert!(size(area).1 > 5 * row, "{area:?}");
        assert!(
            area.top >= free.top && area.bottom <= free.bottom,
            "{area:?} in {free:?}"
        );
        key(&ui, many, VK_ESCAPE);
    }
}

#[test]
fn a_select_and_its_list_can_be_read_in_dark_mode_and_in_a_contrast_theme() {
    for is_dark in [true, false] {
        let ui = if is_dark {
            Ui::dark()
        } else {
            Ui::high_contrast()
        };
        let [node, disabled] = [(); 2].map(|()| select(&ui, &["Letter", "Legal"], "Letter"));
        ui.set(disabled, PropertyId::Enabled, false);
        for node in [node, disabled] {
            ui.length(node, PropertyId::Width, 160.0);
        }
        let (window, column) = ui.window(&[node, disabled]);
        ui.set(column, PropertyId::Align, Align::Start);
        ui.settle();
        bring_to_front(&ui, window);
        let mut hard_to_read = Vec::new();
        for (name, node) in [("enabled", node), ("disabled", disabled)] {
            let (ground, ratio) = contrast(&ui.picture(node), 4..60);
            if luminance(ground) > 0.1 || ratio < 3.0 {
                hard_to_read.push(format!("{name}: {ratio:.2} on {ground:?}"));
            }
        }
        open(&ui, node);
        let area = outer(info(ui.handle(node)).hwndList);
        // The one that is not chosen. Windows may let the list appear slowly.
        let height = size(area).1 / 2;
        ui.wait_for("the list can be read", || {
            let (ground, ratio) = contrast(&on_screen(area)[height as usize..], 4..60);
            luminance(ground) <= 0.1 && ratio >= 4.5
        });
        key(&ui, node, VK_ESCAPE);
        assert!(hard_to_read.is_empty(), "dark {is_dark}: {hard_to_read:?}");
        if !is_dark {
            continue;
        }
        // The backend writes the text of the disabled one where Windows would.
        let tops = [node, disabled].map(|node| {
            ui.length(node, PropertyId::Height, 48.0);
            ui.settle();
            let picture = ui.picture(node);
            let ground = luminance(picture[40][70]);
            let mut rows = picture[4..40].iter();
            rows.position(|row| {
                let mut pixels = row[5..40].iter();
                pixels.any(|pixel| luminance(*pixel) - ground > 0.1)
            })
        });
        assert!(tops[0].is_some() && tops[0] == tops[1], "{tops:?}");
    }
}

#[test]
fn ui_automation_has_the_name_and_the_value_of_a_select() {
    let ui = Ui::new();
    let node = select(&ui, &["Black & white", "Colour"], "Black & white");
    ui.set(node, PropertyId::AccessibleLabel, "Ink");
    ui.window(&[node]);
    ui.settle();
    // SAFETY: the class is that of the interface, and the calls are those of one that
    // is there.
    unsafe {
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).unwrap();
        let element = automation.ElementFromHandle(ui.handle(node)).unwrap();
        let name = String::from_utf16_lossy(&element.CurrentName().unwrap());
        let kind = element.CurrentControlType().unwrap();
        assert_eq!((name.as_str(), kind), ("Ink", UIA_ComboBoxControlTypeId));
        let value: IUIAutomationValuePattern =
            element.GetCurrentPatternAs(UIA_ValuePatternId).unwrap();
        let text = || String::from_utf16_lossy(&value.CurrentValue().unwrap());
        assert_eq!(text(), "Black & white");
        ui.app
            .perform(node, &Action::SetValue(Value::from("Colour")))
            .unwrap();
        assert_eq!(ui.events(1), [chosen(node, "Colour")]);
        assert_eq!(text(), "Colour");
    }
}

#[test]
fn ui_automation_selects_an_option_with_the_list_open_and_closed() {
    let ui = Ui::new();
    let (node, _) = shown_select(&ui, &["One", "Two", "Three"], "Two");
    let combo = ui.handle(node).0 as isize;
    // A tool is another program, so it asks from a thread of its own, while this one
    // answers.
    let (done, is_done) = mpsc::channel();
    let (go_on, may_go_on) = mpsc::channel::<()>();
    let tool = thread::spawn(move || {
        // SAFETY: the class is that of the interface, and the calls are those of one
        // that is there.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).unwrap();
            let combo = HWND(combo as *mut _);
            let element = automation.ElementFromHandle(combo).unwrap();
            let expand: IUIAutomationExpandCollapsePattern = element
                .GetCurrentPatternAs(UIA_ExpandCollapsePatternId)
                .unwrap();
            // Windows has the items of an open list only.
            let item = |name: &str| -> IUIAutomationSelectionItemPattern {
                expand.Expand().unwrap();
                let everything = automation.CreateTrueCondition().unwrap();
                let all = element.FindAll(TreeScope_Descendants, &everything).unwrap();
                let mut all = (0..all.Length().unwrap()).map(|at| all.GetElement(at).unwrap());
                let found = all.find(|element| {
                    element.CurrentControlType().unwrap() == UIA_ListItemControlTypeId
                        && String::from_utf16_lossy(&element.CurrentName().unwrap()) == name
                });
                found
                    .unwrap()
                    .GetCurrentPatternAs(UIA_SelectionItemPatternId)
                    .unwrap()
            };
            item("Three").Select().unwrap();
            done.send(()).unwrap();
            may_go_on.recv().unwrap();
            let one = item("One");
            expand.Collapse().unwrap();
            done.send(()).unwrap();
            may_go_on.recv().unwrap();
            // One that the tool still has of a list that has closed.
            one.Select().unwrap();
            done.send(()).unwrap();
        }
    });
    let steps: [(&str, &str, isize, bool); 3] = [
        ("selected in the open list", "Three", 2, true),
        ("opened and closed", "Three", 2, false),
        ("selected in the closed list", "One", 0, true),
    ];
    for (what, value, place, is_change) in steps {
        ui.wait_for(what, || is_done.try_recv() != Err(TryRecvError::Empty));
        ui.settle();
        assert!(!is_open(&ui, node), "{what}");
        assert_eq!(shown(&ui, node), (value.into(), place), "{what}");
        assert_eq!(ui.value(node, PropertyId::Value), value.into(), "{what}");
        let events = if is_change {
            vec![chosen(node, value)]
        } else {
            vec![]
        };
        assert_eq!(ui.take_events(), events, "{what}");
        // Nobody waits after the last step.
        let _ = go_on.send(());
    }
    tool.join().unwrap();
}

#[test]
fn a_select_follows_a_change_between_light_and_dark() {
    let ui = Ui::dark();
    let [node, disabled] = [(); 2].map(|()| select(&ui, &["Letter", "Legal"], "Letter"));
    ui.set(disabled, PropertyId::Enabled, false);
    for node in [node, disabled] {
        ui.length(node, PropertyId::Width, 160.0);
    }
    let (window, column) = ui.window(&[node, disabled]);
    ui.set(column, PropertyId::Align, Align::Start);
    ui.settle();
    bring_to_front(&ui, window);
    let is_of = |ground: [u8; 3], is_dark: bool| match is_dark {
        true => luminance(ground) <= 0.1,
        false => luminance(ground) >= 0.4,
    };
    for is_dark in [true, false, true] {
        // With the list open, which closes without a choice.
        open(&ui, node);
        key(&ui, node, VK_DOWN);
        ui.choose_dark(is_dark);
        if is_open(&ui, node) {
            key(&ui, node, VK_ESCAPE);
        }
        assert_eq!(shown(&ui, node), ("Letter".into(), 0), "dark {is_dark}");
        assert_eq!(ui.take_events(), [], "dark {is_dark}");
        ui.wait_for("the closed controls have the look", || {
            let (ground, ratio) = contrast(&ui.picture(node), 4..60);
            let (other, _) = contrast(&ui.picture(disabled), 4..60);
            is_of(ground, is_dark) && ratio >= 3.0 && is_of(other, is_dark)
        });
        open(&ui, node);
        let area = outer(info(ui.handle(node)).hwndList);
        let height = size(area).1 / 2;
        ui.wait_for("the list has the look", || {
            let (ground, ratio) = contrast(&on_screen(area)[height as usize..], 4..60);
            is_of(ground, is_dark) && ratio >= 4.5
        });
        key(&ui, node, VK_ESCAPE);
        assert_eq!(ui.take_events(), [], "dark {is_dark}");
    }
}

#[test]
fn a_disabled_dark_select_that_is_partly_off_the_screen_keeps_its_ground() {
    let ui = Ui::dark();
    let node = select(&ui, &["Letter"], "Letter");
    ui.set(node, PropertyId::Enabled, false);
    ui.length(node, PropertyId::Width, 160.0);
    ui.window(&[node]);
    ui.settle();
    let combo = ui.handle(node);
    let field = info(combo).rcItem;
    // A point of the field without text, and left of the corner.
    let (x, y) = ((field.right - 3) as usize, (field.top + 1) as usize);
    let ground = printed(combo, None)[y][x];
    assert!(luminance(ground) <= 0.1, "{ground:?}");
    assert_eq!(printed(combo, Some(field.right - 1))[y][x], ground);
}

#[test]
fn set_value_goes_through_the_control_also_while_its_list_is_open() {
    let ui = Ui::new();
    let (node, _) = shown_select(&ui, &["One", "Two", "Three"], "Two");
    open(&ui, node);
    key(&ui, node, VK_DOWN);
    let set = |value: &str| {
        ui.app
            .perform(node, &Action::SetValue(value.into()))
            .unwrap();
        ui.settle();
    };
    set("One");
    assert!(!is_open(&ui, node));
    assert_eq!(ui.take_events(), [chosen(node, "One")]);
    assert_eq!(shown(&ui, node), ("One".into(), 0));
    set("One");
    assert_eq!(ui.take_events(), []);
    // Nothing is left of it for the list that is opened next.
    open(&ui, node);
    post(ui.handle(node), wm::WM_KEYDOWN, VK_ESCAPE.0.into(), 1);
    ui.wait_for("the list is closed", || !is_open(&ui, node));
    assert_eq!(ui.take_events(), []);
}
