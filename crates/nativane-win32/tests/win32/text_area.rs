//! The TextArea: what the user writes, what the application writes, where it stays
//! scrolled to, its keys, the wheel and its size.

use std::time::Instant;

use nativane_core::{
    Action, ActionError, Align, EventKind, MenuRole, NodeId, PropertyId, WidgetKind,
};
use nativane_win32::windows::Win32::Foundation::HWND;
use nativane_win32::windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use nativane_win32::windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomationValuePattern, UIA_DocumentControlTypeId,
    UIA_EditControlTypeId, UIA_ValuePatternId,
};
use nativane_win32::windows::Win32::UI::Controls::{EM_LINEFROMCHAR, EM_LINEINDEX, EM_UNDO};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    VIRTUAL_KEY, VK_A, VK_BACK, VK_CONTROL, VK_DOWN, VK_END, VK_ESCAPE, VK_F7, VK_HOME, VK_I,
    VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN, VK_SHIFT, VK_TAB, VK_UP, VK_V,
};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::windows::core::BSTR;

use crate::common::layout::rescale;
use crate::common::list::scene;
use crate::common::scrolling::px;
use crate::common::text_area::{area, can_scroll, first_line, lines, scroll_to_line};
use crate::support::{Ui, content, handled, insert, select, selection, send};
use crate::text_input::{change, copy, rewrite};
use crate::user::{bring_to_front, press, turn_wheel_over, type_text};

/// The text of a control with the line breaks that the core has.
fn shown(ui: &Ui, area: NodeId) -> String {
    content(ui.handle(area)).replace("\r\n", "\n")
}

/// A window with a TextArea that has the focus, in front.
fn focused(value: &str) -> (Ui, NodeId, NodeId) {
    let ui = Ui::new();
    let area = area(&ui, value);
    let (window, _) = ui.window(&[area]);
    ui.listen(area, EventKind::Change);
    ui.settle();
    bring_to_front(&ui, window);
    handled(ui.app.focus(area));
    ui.settle();
    (ui, window, area)
}

fn write(ui: &Ui, area: NodeId, value: &str) {
    ui.set(area, PropertyId::Value, value);
    ui.settle();
    assert_eq!(shown(ui, area), value);
}

#[test]
fn typing_and_enter_make_lines() {
    let (ui, _, area) = focused("");
    type_text("a");
    press(&[], VK_RETURN);
    type_text("🙂");
    let expected = ["a", "a\n", "a\n🙂"].map(|value| change(area, value));
    assert_eq!(ui.events(3), expected);
    assert_eq!(content(ui.handle(area)), "a\r\n🙂");
    press(&[], VK_BACK);
    press(&[], VK_BACK);
    assert_eq!(ui.events(2), [change(area, "a\n"), change(area, "a")]);
    press(&[VK_CONTROL], VK_RETURN);
    press(&[VK_SHIFT], VK_RETURN);
    assert_eq!(ui.events(2), [change(area, "a\n"), change(area, "a\n\n")]);
    type_text("b c");
    ui.events(3);
    press(&[VK_CONTROL], VK_BACK);
    assert_eq!(ui.events(1), [change(area, "a\n\nb ")]);
    press(&[VK_CONTROL], VK_A);
    type_text("x");
    assert_eq!(ui.events(1), [change(area, "x")]);
    // Windows makes a tab character of it.
    press(&[VK_CONTROL], VK_I);
    type_text("y");
    assert_eq!(ui.events(1), [change(area, "xy")]);
}

/// The control would show a line feed alone as nothing, and a return too.
#[test]
fn whoever_writes_line_breaks_makes_lines() {
    let (ui, _, area) = focused("xy");
    let control = ui.handle(area);
    let line_of = |place: usize| send(control, EM_LINEFROMCHAR, place, 0);
    select(control, 1, 1);
    copy("a\r\nb\rc\nd");
    press(&[VK_CONTROL], VK_V);
    assert_eq!(ui.events(1), [change(area, "xa\nb\nc\ndy")]);
    assert_eq!(content(control), "xa\r\nb\r\nc\r\ndy");
    assert_eq!(line_of(content(control).len()), 3);
    assert_eq!(selection(control), (11, 11));
    // A tool puts something in, or writes all of it.
    insert(control, "\n");
    ui.settle();
    assert_eq!(ui.events(1), [change(area, "xa\nb\nc\nd\ny")]);
    assert_eq!(line_of(content(control).len()), 4);
    let text: Vec<u16> = "1\n2\r3\0".encode_utf16().collect();
    send(control, wm::WM_SETTEXT, 0, text.as_ptr() as isize);
    assert_eq!(ui.events(1), [change(area, "1\n2\n3")]);
    assert_eq!(content(control), "1\r\n2\r\n3");
    let action = Action::SetValue("new\r\ntext".into());
    ui.app.perform(area, &action).unwrap();
    assert_eq!(ui.events(1), [change(area, "new\ntext")]);
    ui.app.perform(area, &action).unwrap();
    ui.settle();
    assert_eq!(ui.take_events(), []);
}

#[test]
fn a_value_of_the_application_keeps_the_caret_and_ends_undo() {
    let (ui, _, area) = focused("one\ntwo");
    let control = ui.handle(area);
    // The same: not even the selection goes.
    select(control, 2, 6);
    ui.set(area, PropertyId::Value, "one\r\ntwo");
    ui.settle();
    assert_eq!(selection(control), (2, 6));
    // Five characters are before it, and six units.
    write(&ui, area, "zero\none");
    assert_eq!(selection(control), (6, 6));
    select(control, 9, 9);
    write(&ui, area, "zero\none\ntwo");
    assert_eq!(selection(control), (14, 14));
    write(&ui, area, "ze");
    assert_eq!(selection(control), (2, 2));
    assert_eq!(ui.take_events(), []);

    type_text("d");
    assert_eq!(ui.events(1), [change(area, "zed")]);
    write(&ui, area, "zede");
    send(control, EM_UNDO, 0, 0);
    ui.settle();
    assert_eq!(
        (shown(&ui, area).as_str(), ui.take_events().len()),
        ("zede", 0)
    );
    type_text("f");
    ui.events(1);
    send(control, EM_UNDO, 0, 0);
    assert_eq!(ui.events(1), [change(area, "zede")]);
}

#[test]
fn typing_goes_on_where_it_was_after_a_handler_rewrites() {
    let (ui, _, area) = focused(&lines(300));
    let control = ui.handle(area);
    let count = rewrite(&ui, area, str::to_uppercase);
    scroll_to_line(&ui, area, 100);
    // At the beginning of a line in view.
    let place = send(control, EM_LINEINDEX, 101, 0) as usize;
    select(control, place, place);
    type_text("a\u{e9}b");
    ui.wait_for("the letters", || count.get() == 3);
    ui.settle();
    assert_eq!(selection(control), (place + 3, place + 3));
    assert_eq!(first_line(&ui, area), 100);
    let text = shown(&ui, area);
    assert!(text.contains("\nAÉBLINE 101\nLINE 102\n"));
}

#[test]
fn it_stays_scrolled_where_it_was_when_the_application_writes() {
    let ui = Ui::new();
    let area = area(&ui, &lines(300));
    ui.window(&[area]);
    ui.settle();
    let long = lines(300);
    // What is below the view, in it and above it differs, or nothing is as it was.
    for (value, line) in [
        (format!("{long}more\n"), 74),
        (long.replace("line 74\n", "another 74\n"), 74),
        (format!("first\nsecond\n{long}"), 76),
        (long.replacen("line 0\nline 1\n", "", 1), 72),
        (long.to_uppercase(), 74),
        // As far as there is still something there, which fills the control.
        (lines(20), 17),
    ] {
        scroll_to_line(&ui, area, 74);
        write(&ui, area, &value);
        assert_eq!(first_line(&ui, area), line, "{:?}", &value[..12]);
        write(&ui, area, &long);
    }
    write(&ui, area, "short");
    assert_eq!(first_line(&ui, area), 0);
    // Where lines wrap, it is the same part of the line.
    let words = format!("{}\n", "word ".repeat(100)).repeat(20);
    write(&ui, area, &words);
    scroll_to_line(&ui, area, 30);
    write(&ui, area, &format!("{words}more"));
    assert_eq!(first_line(&ui, area), 30);
    write(&ui, area, &format!("first\n{words}more"));
    assert_eq!(first_line(&ui, area), 31);
    // Also where all of the line is another, as far as that goes.
    write(&ui, area, &words);
    let one = "1111 ".repeat(1000);
    write(&ui, area, &one);
    scroll_to_line(&ui, area, 5);
    // A digit is as wide as any other.
    let other = one.replace('1', "2");
    write(&ui, area, &other);
    assert_eq!(first_line(&ui, area), 5);
    write(&ui, area, &format!("first\n{other}"));
    assert_eq!(first_line(&ui, area), 6);
}

/// It has the size of the row, the wheel first, and is another one in each row.
#[test]
fn it_is_a_text_field_in_the_row_of_a_list() {
    let ui = Ui::new();
    let scene = scene(&ui, 1_000, 60.0, WidgetKind::TextArea, Align::Stretch);
    bring_to_front(&ui, scene.window);
    let area = scene.row(1).other;
    ui.listen(area, EventKind::Change);
    handled(ui.app.focus(area));
    ui.settle();
    assert_eq!(ui.observe(area).frame.height, 60.0);
    type_text("a");
    press(&[], VK_RETURN);
    assert_eq!(ui.events(2), ["a", "a\n"].map(|value| change(area, value)));
    // The arrows and Page Down are the text's, and not those of the List.
    let top = ui.observe(area).window_frame.y;
    for key in [VK_UP, VK_NEXT, VK_DOWN, VK_END] {
        press(&[], key);
    }
    let control = ui.handle(area);
    ui.wait_for("the end", || selection(control) == (3, 3));
    assert_eq!(ui.observe(area).window_frame.y, top);
    // The text stays while the row is out of view.
    write(&ui, area, &lines(30));
    scroll_to_line(&ui, area, 9);
    scene.scroll_to(&ui, 700);
    let other = scene.row(700).other;
    assert_eq!(shown(&ui, other), "");
    scene.scroll_to(&ui, 0);
    assert_eq!(shown(&ui, area), lines(30));
    assert_eq!(first_line(&ui, area), 9);
    assert!(ui.is_focused(area));
    type_text("x");
    assert_eq!(ui.events(1), [change(area, &format!("{}x", lines(30)))]);
}

/// Windows wants a new control for it.
#[test]
fn another_wrap_keeps_everything_but_undo() {
    let ui = Ui::new();
    let area = area(&ui, &format!("{}\n{}", "word ".repeat(100), lines(100)));
    let [before, after] = ["before", "after"].map(|text| ui.text(WidgetKind::Button, text));
    let (window, _) = ui.window(&[before, area, after]);
    ui.listen(area, EventKind::Change);
    ui.settle();
    bring_to_front(&ui, window);
    handled(ui.app.focus(area));
    ui.settle();
    assert!(!can_scroll(&ui, area, wm::SB_HORZ));
    let first = ui.handle(area);
    // Typed, and not told yet when the control goes.
    insert(first, "typed ");
    select(first, 2, 4);
    let start = content(first).find("line 40").unwrap();
    scroll_to_line(&ui, area, send(first, EM_LINEFROMCHAR, start, 0));
    ui.set(area, PropertyId::Wrap, false);
    ui.settle();
    let second = ui.handle(area);
    assert!(can_scroll(&ui, area, wm::SB_HORZ));
    assert!(shown(&ui, area).starts_with("typed word word"));
    assert_eq!(ui.take_events().len(), 1);
    assert_eq!(first_line(&ui, area), 41);
    assert_eq!(selection(second), (2, 4));
    assert!(ui.is_focused(area));
    type_text("x");
    ui.events(1);
    assert!(shown(&ui, area).starts_with("tyxd word"));
    for (held, node) in [(&[][..], after), (&[VK_SHIFT], area), (&[VK_SHIFT], before)] {
        press(held, VK_TAB);
        ui.wait_for("the focus", || ui.is_focused(node));
    }
    // Tab has selected nothing, which the next letter would replace.
    assert_eq!(selection(second), (3, 3));
    write(&ui, area, &"long ".repeat(200));
    scroll_sideways(second, 100);
    write(&ui, area, &"LONG ".repeat(200));
    assert_eq!(sideways(second), 100);
    ui.set(area, PropertyId::Wrap, true);
    ui.settle();
    assert!(!can_scroll(&ui, area, wm::SB_HORZ));
    // Also a word that is longer than the line is broken.
    write(&ui, area, &"word".repeat(100));
    assert!(can_scroll(&ui, area, wm::SB_VERT));
}

fn scroll_sideways(control: HWND, to: usize) {
    let place = to << 16 | wm::SB_THUMBPOSITION.0 as usize;
    send(control, wm::WM_HSCROLL, place, 0);
    assert_eq!(sideways(control), to as i32);
}

fn sideways(control: HWND) -> i32 {
    // SAFETY: takes a handle, valid or not.
    unsafe { wm::GetScrollPos(control, wm::SB_HORZ) }
}

/// The keys that move the caret come before a shortcut, and scroll nothing else.
#[test]
fn the_keys_of_the_text_stay() {
    let ui = Ui::new();
    let area = area(&ui, "one\ntwo\nthree");
    let below = ui.text(WidgetKind::Button, "below");
    ui.length(below, PropertyId::Height, 900.0);
    let column = ui.node(WidgetKind::Column, &[]);
    let view = ui.node(WidgetKind::ScrollView, &[(PropertyId::Height, px(200.0))]);
    for (parent, child) in [(column, area), (column, below), (view, column)] {
        ui.app.append(parent, child).unwrap();
    }
    let (window, _) = ui.window(&[view]);
    let menu = ui.text(WidgetKind::Menu, "Go");
    let item = |keys: &str| {
        let item = ui.text(WidgetKind::MenuItem, keys);
        ui.set(item, PropertyId::Shortcut, keys);
        ui.listen(item, EventKind::Click);
        ui.app.append(menu, item).unwrap();
        item
    };
    for keys in [
        "Ctrl+Home",
        "Ctrl+End",
        "Ctrl+PageDown",
        "Alt+PageDown",
        "Alt+Down",
    ] {
        item(keys);
    }
    let (send, check) = (item("Ctrl+Enter"), item("F7"));
    ui.app.append(window, menu).unwrap();
    ui.settle();
    bring_to_front(&ui, window);
    handled(ui.app.focus(area));
    ui.settle();
    let control = ui.handle(area);
    let top = ui.observe(area).window_frame.y;
    let press_to = |held: &[VIRTUAL_KEY], key, caret: usize| {
        press(held, key);
        ui.wait_for("the caret", || selection(control) == (caret, caret));
    };
    select(control, 1, 1);
    press_to(&[VK_CONTROL], VK_HOME, 0);
    press_to(&[], VK_DOWN, 5);
    press_to(&[], VK_END, 8);
    press_to(&[VK_CONTROL], VK_END, 15);
    for (key, end) in [(VK_NEXT, 15), (VK_PRIOR, 0)] {
        for held in [&[][..], &[VK_CONTROL], &[VK_MENU]] {
            select(control, end, end);
            press(held, key);
            // They have been there when this has.
            press_to(&[VK_CONTROL], VK_END, 15);
            assert_eq!(ui.observe(area).window_frame.y, top, "{key:?} {held:?}");
        }
    }
    assert_eq!(ui.take_events(), []);
    press(&[VK_CONTROL], VK_RETURN);
    press(&[], VK_F7);
    let clicks = [send, check].map(|item| (item, EventKind::Click, None));
    assert_eq!(ui.events(2), clicks);
    assert_eq!(shown(&ui, area), "one\ntwo\nthree");
}

#[test]
fn enter_in_a_dialog_is_a_new_line_and_escape_closes_it() {
    let ui = Ui::new();
    let (window, _) = ui.window(&[]);
    let area = area(&ui, "");
    let save = ui.text(WidgetKind::Button, "save");
    ui.set(save, PropertyId::Primary, true);
    let dialog = ui.app.create(WidgetKind::Dialog).unwrap();
    let column = ui.app.create(WidgetKind::Column).unwrap();
    for (parent, child) in [(column, area), (column, save), (dialog, column)] {
        ui.app.append(parent, child).unwrap();
    }
    ui.app.open(dialog, window).unwrap();
    for (node, event) in [
        (area, EventKind::Change),
        (save, EventKind::Click),
        (dialog, EventKind::Closed),
    ] {
        ui.listen(node, event);
    }
    ui.settle();
    bring_to_front(&ui, dialog);
    handled(ui.app.focus(area));
    ui.settle();
    press(&[], VK_RETURN);
    press(&[], VK_RETURN);
    assert_eq!(ui.events(2), [change(area, "\n"), change(area, "\n\n")]);
    // One that is held down goes on.
    crate::support::post(ui.handle(area), wm::WM_KEYDOWN, VK_RETURN.0.into(), 1 << 30);
    assert_eq!(ui.events(1), [change(area, "\n\n\n")]);
    press(&[], VK_ESCAPE);
    assert_eq!(ui.events(1), [(dialog, EventKind::Closed, None)]);
}

#[test]
fn it_has_the_size_of_four_lines_and_then_that_of_its_frame() {
    let ui = Ui::new();
    let area = area(&ui, "");
    let input = ui.node(WidgetKind::TextInput, &[]);
    let (window, _) = ui.window(&[area, input]);
    ui.settle();
    for dpi in [96, 192] {
        if dpi != 96 {
            rescale(&ui, window, dpi);
            ui.settle();
        }
        let natural = ui.observe(area).frame;
        assert_eq!(natural.width, ui.observe(input).frame.width);
        for wraps in [false, true] {
            ui.set(area, PropertyId::Wrap, wraps);
            for (count, is_long) in [(4, false), (5, true)] {
                write(&ui, area, &"x\n".repeat(count - 1));
                assert_eq!(
                    can_scroll(&ui, area, wm::SB_VERT),
                    is_long,
                    "{count} at {dpi}"
                );
            }
        }
        write(&ui, area, &lines(200));
        assert_eq!(ui.observe(area).frame, natural);
    }
    // Lower than a line, narrower than a letter and nothing at all.
    for (width, height) in [
        (200.0, 10.0),
        (200.0, 3.0),
        (4.0, 60.0),
        (0.0, 0.0),
        (250.0, 150.0),
    ] {
        ui.length(area, PropertyId::Width, width);
        ui.length(area, PropertyId::Height, height);
        ui.settle();
        let frame = ui.observe(area).frame;
        assert_eq!((frame.width, frame.height), (width, height));
        assert_eq!(ui.observe(input).frame.y, height);
    }
}

/// Another scale is another font, with which the control breaks its lines anew.
#[test]
fn another_scale_keeps_the_text_the_caret_and_the_place() {
    let ui = Ui::new();
    let area = area(&ui, &lines(300));
    let (window, _) = ui.window(&[area]);
    ui.settle();
    select(ui.handle(area), 20, 20);
    scroll_to_line(&ui, area, 74);
    rescale(&ui, window, 192);
    ui.settle();
    assert_eq!(shown(&ui, area), lines(300));
    assert_eq!(selection(ui.handle(area)), (20, 20));
    assert_eq!(first_line(&ui, area), 74);
}

/// At its end the wheel is not for the view around it, but it is where there is nothing
/// to scroll, and where the TextArea is disabled, which Windows then passes over.
#[test]
fn the_wheel_scrolls_the_text_and_else_the_view_around_it() {
    let ui = Ui::new();
    let area = area(&ui, &lines(100));
    let below = ui.text(WidgetKind::Button, "below");
    ui.length(below, PropertyId::Height, 900.0);
    let column = ui.node(WidgetKind::Column, &[]);
    let view = ui.node(WidgetKind::ScrollView, &[(PropertyId::Height, px(300.0))]);
    for (parent, child) in [(column, area), (column, below), (view, column)] {
        ui.app.append(parent, child).unwrap();
    }
    let (window, _) = ui.window(&[view]);
    ui.settle();
    bring_to_front(&ui, window);
    let around = || ui.observe(area).window_frame.y;
    let start = around();
    turn_wheel_over(ui.handle(area));
    ui.wait_for("the text to scroll", || first_line(&ui, area) > 0);
    assert_eq!(around(), start);
    send(ui.handle(area), wm::WM_VSCROLL, wm::SB_BOTTOM.0 as usize, 0);
    let end = first_line(&ui, area);
    assert!(end > 90);
    turn_wheel_over(ui.handle(area));
    ui.settle();
    assert_eq!((first_line(&ui, area), around()), (end, start));

    let moves_the_view = |what: &str| {
        turn_wheel_over(ui.handle(area));
        ui.wait_for(what, || around() < start);
        ui.app.perform(area, &Action::ScrollTo).unwrap();
        ui.settle();
        ui.wait_for("the view is back", || around() == start);
    };
    ui.set(area, PropertyId::Enabled, false);
    ui.settle();
    moves_the_view("a disabled one is passed over");
    assert_eq!(first_line(&ui, area), end);
    ui.set(area, PropertyId::Enabled, true);
    write(&ui, area, "short");
    moves_the_view("nothing is there to scroll");

    // Sideways, where the lines are long.
    write(&ui, area, &"long ".repeat(200));
    ui.set(area, PropertyId::Wrap, false);
    ui.settle();
    let step = (120_i32 << 16) as usize;
    send(ui.handle(area), wm::WM_MOUSEHWHEEL, step, 0);
    assert!(sideways(ui.handle(area)) > 0);
    assert_eq!(around(), start);
}

#[test]
fn a_disabled_one_takes_neither_the_focus_nor_a_value() {
    let (ui, _, area) = focused("a");
    ui.set(area, PropertyId::Enabled, false);
    ui.settle();
    assert!(!ui.is_focused(area));
    for action in [Action::Focus, Action::SetValue("b".into())] {
        let refused = ui.app.perform(area, &action);
        assert!(matches!(refused, Err(ActionError::Disabled)), "{refused:?}");
    }
    type_text("x");
    ui.settle();
    assert_eq!(
        (shown(&ui, area).as_str(), ui.take_events().len()),
        ("a", 0)
    );
    write(&ui, area, "from\nthe application");
}

#[test]
fn the_editing_roles_act_on_it() {
    let (ui, window, area) = focused("one\ntwo");
    let menu = ui.text(WidgetKind::Menu, "Edit");
    let [cut, paste, all, undo] = [
        MenuRole::Cut,
        MenuRole::Paste,
        MenuRole::SelectAll,
        MenuRole::Undo,
    ]
    .map(|role| {
        let item = ui.node(WidgetKind::MenuItem, &[(PropertyId::Role, role.into())]);
        ui.app.append(menu, item).unwrap();
        item
    });
    ui.app.append(window, menu).unwrap();
    ui.settle();
    let click = |item| ui.app.perform(item, &Action::Click);
    assert_eq!(click(cut), Err(ActionError::Disabled));
    assert_eq!(click(undo), Err(ActionError::Disabled));
    click(all).unwrap();
    ui.settle();
    click(cut).unwrap();
    assert_eq!(ui.events(1), [change(area, "")]);
    // Windows makes one step of a cut and a paste at the same place, so not after that.
    click(undo).unwrap();
    assert_eq!(ui.events(1), [change(area, "one\ntwo")]);
    select(ui.handle(area), 7, 7);
    click(paste).unwrap();
    assert_eq!(ui.events(1), [change(area, "one\ntwone\ntwoo")]);
}

/// A screen reader hears its name and its text, and a tool can write it.
#[test]
fn ui_automation_has_its_name_and_its_text() {
    let (ui, _, area) = focused("one\ntwo");
    // SAFETY: calls of interfaces that are there. The class is that of the first one.
    unsafe {
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).unwrap();
        let element = automation.ElementFromHandle(ui.handle(area)).unwrap();
        assert_eq!(element.CurrentName().unwrap(), "Notes");
        let kind = element.CurrentControlType().unwrap();
        let kinds = [UIA_DocumentControlTypeId, UIA_EditControlTypeId];
        assert!(kinds.contains(&kind), "{kind:?}");
        let value: IUIAutomationValuePattern =
            element.GetCurrentPatternAs(UIA_ValuePatternId).unwrap();
        assert_eq!(value.CurrentValue().unwrap(), "one\r\ntwo");
        value.SetValue(&BSTR::from("three\nfour")).unwrap();
    }
    assert_eq!(ui.events(1), [change(area, "three\nfour")]);
    assert_eq!(content(ui.handle(area)), "three\r\nfour");
}

/// How long a key takes in a long text, for docs/proposals/m4-controls.md. No test: it
/// prints.
///
/// `cargo test --release -p nativane-win32 --test win32 -- --ignored --nocapture times_of_a_text`
#[test]
#[ignore = "it measures"]
fn times_of_a_text() {
    let line = "The quick brown fox jumps over the lazy dog, and so on.....\n";
    for (name, size) in [
        ("60 KB", 60_000),
        ("100 KB", 100_000),
        ("1 MB", 1_000_000),
        ("5 MB", 5_000_000),
    ] {
        let ui = Ui::new();
        let text = line.repeat(size / line.len());
        let area = area(&ui, &text);
        ui.length(area, PropertyId::Width, 500.0);
        ui.length(area, PropertyId::Height, 300.0);
        let label = ui.text(WidgetKind::Label, "");
        ui.window(&[area, label]);
        let app = ui.app.downgrade();
        let follow = move |event: &nativane_core::Event| {
            if let Some(nativane_core::Value::String(text)) = &event.value {
                let app = app.upgrade().unwrap();
                app.set(event.node, PropertyId::Value, text.clone())
                    .unwrap();
                app.set(label, PropertyId::Text, text.len().to_string())
                    .unwrap();
            }
        };
        ui.app.set_handler(area, EventKind::Change, follow).unwrap();
        ui.settle();
        let control = ui.handle(area);
        let middle = content(control).len() / 2;
        let mut plain = Vec::new();
        let mut own = Vec::new();
        for _ in 0..15 {
            select(control, middle, middle);
            let start = Instant::now();
            send(control, wm::WM_CHAR, u32::from('x') as usize, 0);
            // Until here the control itself has worked.
            plain.push(start.elapsed());
            ui.settle();
            own.push(start.elapsed());
        }
        plain.sort();
        own.sort();
        println!("{name}: {:?}, the control alone {:?}", own[7], plain[7]);
    }
}
