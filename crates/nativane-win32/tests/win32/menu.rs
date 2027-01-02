//! The Menus of a Window: what Windows shows, and what real keys and clicks do, which the
//! conformance suite cannot see.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::channel;

use nativane_core::{
    Action, ActionError, Application, EventKind, MenuRole, PropertyId, Value, WidgetKind,
};
use nativane_win32::windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use nativane_win32::windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize,
};
use nativane_win32::windows::Win32::System::DataExchange::GlobalGetAtomNameW;
use nativane_win32::windows::Win32::UI::Accessibility::{CAccPropServices, IAccPropServices};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    VIRTUAL_KEY, VK_A, VK_ADD, VK_C, VK_CONTROL, VK_DELETE, VK_DOWN, VK_ESCAPE, VK_F, VK_F4,
    VK_F10, VK_M, VK_MENU, VK_OEM_MINUS, VK_OEM_PLUS, VK_Q, VK_RETURN, VK_RIGHT, VK_S, VK_SHIFT,
    VK_SUBTRACT, VK_UP, VK_V, VK_W, VK_X,
};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;

use crate::common::menu::*;
use crate::common::resize::until;
use crate::common::table::{files, selected};
use crate::support::{Ui, alone, client, content, handled, outer, post, select, selection};
use crate::user::{
    bring_to_front, click_at, hold, move_pointer, press, press_button, release, type_text,
};

const FIVE: VIRTUAL_KEY = VIRTUAL_KEY(b'5' as u16);

#[test]
fn the_bar_takes_nothing_from_the_content() {
    let scene = Scene::new();
    let ui = &scene.ui;
    ui.settle();
    let handle = scene.handle();
    let height = || {
        let area = outer(handle);
        area.bottom - area.top
    };
    let with_bar = height();
    assert_eq!(scene.bar().count(), 1);
    assert_eq!(client(handle), (300, 200));
    let seen = ui.observe(scene.input).window_frame;
    assert_eq!((seen.x, seen.y), (0.0, 0.0));
    for is_visible in [false, true] {
        ui.set(scene.file, PropertyId::Visible, is_visible);
        ui.settle();
        assert_eq!(scene.bar().count(), usize::from(is_visible));
        assert_eq!(client(handle), (300, 200));
        assert_eq!(height() == with_bar, is_visible);
        assert!(height() <= with_bar);
    }
    let resize = Action::Resize {
        width: Some(320.0),
        height: Some(180.0),
    };
    ui.app.perform(scene.window, &resize).unwrap();
    ui.settle();
    assert_eq!(client(handle), (320, 180));
    // More Menus than fit into a line.
    let more: Vec<_> = (0..12)
        .map(|n| {
            scene.add(
                scene.window,
                WidgetKind::Menu,
                &[titled(&format!("Menu {n}"))],
            )
        })
        .collect();
    ui.settle();
    assert_eq!(client(handle), (320, 180));
    let line = |place| scene.bar().area(Some(handle), place).top;
    assert!(line(12) > line(0));
    let two_lines = height();
    assert!(two_lines > with_bar - 20 + 10);
    // The user makes it narrower, and the bar takes more lines from the window.
    let narrow = Action::Resize {
        width: Some(200.0),
        height: None,
    };
    ui.app.perform(scene.window, &narrow).unwrap();
    ui.settle();
    assert_eq!(client(handle), (200, 180));
    assert!(height() > two_lines);
    for menu in more {
        ui.app.destroy(menu).unwrap();
    }
    ui.settle();
    assert_eq!(client(handle), (200, 180));
    assert_eq!(height(), with_bar - 20);
}

/// The smallest size is that of the content, below however many lines.
#[test]
fn a_window_is_never_too_low_for_its_content() {
    let scene = Scene::new();
    let ui = &scene.ui;
    for n in 0..10 {
        scene.add(
            scene.window,
            WidgetKind::Menu,
            &[titled(&format!("Menu {n}"))],
        );
    }
    let low = ui.node(WidgetKind::Column, &[]);
    ui.length(low, PropertyId::MinHeight, 120.0);
    ui.app.append(scene.column, low).unwrap();
    ui.settle();
    let handle = scene.handle();
    let all = 120 + ui.observe(scene.input).frame.height as i32;
    for width in [150, 400] {
        // SAFETY: takes a handle and numbers.
        unsafe { wm::SetWindowPos(handle, None, 0, 0, width, 60, wm::SWP_NOMOVE) }.unwrap();
        ui.settle();
        assert_eq!(client(handle).1, all, "{width}");
    }
}

#[test]
fn a_maximized_window_keeps_its_size() {
    let scene = Scene::new();
    let ui = &scene.ui;
    ui.set(scene.file, PropertyId::Visible, false);
    ui.settle();
    let handle = scene.handle();
    for how in [wm::SW_MAXIMIZE, wm::SW_MINIMIZE] {
        // SAFETY: takes a handle.
        let _ = unsafe { wm::ShowWindow(handle, how) };
        ui.settle();
        let (before, inside) = (outer(handle), client(handle));
        ui.set(scene.file, PropertyId::Visible, true);
        ui.settle();
        assert_eq!(outer(handle), before);
        if how == wm::SW_MAXIMIZE {
            assert!(client(handle).1 < inside.1);
        }
        // SAFETY: takes a handle.
        let _ = unsafe { wm::ShowWindow(handle, wm::SW_RESTORE) };
        ui.settle();
        assert_eq!(client(handle), (300, 200));
        // The same as the bar goes.
        // SAFETY: takes a handle.
        let _ = unsafe { wm::ShowWindow(handle, how) };
        ui.settle();
        ui.set(scene.file, PropertyId::Visible, false);
        ui.settle();
        // SAFETY: takes a handle.
        let _ = unsafe { wm::ShowWindow(handle, wm::SW_RESTORE) };
        ui.settle();
        assert_eq!(client(handle), (300, 200));
    }
}

#[test]
fn entries_have_the_texts_of_the_application_or_the_platform() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let separator = || scene.add(scene.file, WidgetKind::Separator, &[]);
    let save = [titled("Save_as\n&more\tnow"), keys("Ctrl+Shift+S")];
    scene.item(scene.file, &save);
    let hidden = scene.item(scene.file, &[titled("Hidden")]);
    ui.set(hidden, PropertyId::Visible, false);
    let between = separator();
    scene.item(scene.file, &[role(MenuRole::Settings)]);
    scene.item(scene.file, &[role(MenuRole::Quit), titled("Leave")]);
    let wrap = scene.item(scene.file, &[titled("Wrap"), keys("Ctrl+Plus")]);
    let more = scene.add(scene.file, WidgetKind::Menu, &[titled("More")]);
    let inner = scene.item(more, &[role(MenuRole::Redo)]);
    scene.item(more, &[titled("Far"), keys("Alt+PageDown")]);
    let off = scene.add(scene.window, WidgetKind::Menu, &[titled("_Off")]);
    ui.set(off, PropertyId::Enabled, false);
    ui.settle();
    let bar = scene.bar();
    let file = bar.menu(0);
    assert_eq!(bar.texts(), ["File", "_Off"]);
    assert!(bar.is_enabled(0) && !bar.is_enabled(1));
    assert_eq!(
        file.texts(),
        [
            "Save_as &&more now\tCtrl+Shift+S",
            "",
            "Settings\tCtrl+,",
            "Leave\tCtrl+Q",
            "Wrap\tCtrl++",
            "More"
        ]
    );
    let is_line: Vec<_> = (0..6).map(|place| file.is_separator(place)).collect();
    assert_eq!(is_line, [false, true, false, false, false, false]);
    assert_eq!(file.menu(5).texts(), ["Redo\tCtrl+Y", "Far\tAlt+Page Down"]);
    assert!(!file.menu(5).is_enabled(0));

    // The menus stay the same ones while their entries change.
    assert!(!file.is_checked(4));
    ui.set(wrap, PropertyId::Checked, true);
    ui.set(hidden, PropertyId::Visible, true);
    ui.set(more, PropertyId::Enabled, false);
    ui.settle();
    assert_eq!(scene.bar().menu(0), file);
    assert_eq!(file.entry(1).0, "Hidden");
    assert!(file.is_checked(5) && file.is_enabled(5) && !file.is_enabled(6));
    ui.app.destroy(inner).unwrap();
    ui.app.insert(scene.file, wrap, 0).unwrap();
    // A Separator is a control outside of a Menu, and an entry in it.
    ui.app.append(scene.column, between).unwrap();
    ui.app.insert(scene.window, off, 0).unwrap();
    ui.settle();
    assert_eq!(file.entry(0).0, "Wrap\tCtrl++");
    assert_eq!(file.count(), 6);
    assert_eq!(file.menu(5).texts(), ["Far\tAlt+Page Down"]);
    assert_eq!(scene.bar().texts(), ["_Off", "File"]);
    let line = ui.handle(between);
    let is_seen = || {
        // SAFETY: takes a handle.
        unsafe { wm::IsWindowVisible(line) }.as_bool()
    };
    assert!(is_seen());
    ui.app.append(scene.file, between).unwrap();
    ui.settle();
    assert!(!is_seen() && file.is_separator(6));
    // What moves to another window takes its menu along.
    let (other, _) = ui.window(&[]);
    ui.app.append(other, scene.file).unwrap();
    ui.settle();
    // SAFETY: takes a handle.
    let there = unsafe { wm::GetMenu(ui.handle(other)) };
    assert_eq!(Menu(there.0 as isize).menu(0), file);
    assert_eq!(scene.bar().texts(), ["_Off"]);
    ui.app.destroy(other).unwrap();
    ui.settle();
    assert_eq!(ui.take_events(), []);
}

#[test]
fn a_click_chooses_an_item_and_the_focus_stays() {
    let scene = Scene::new();
    let ui = &scene.ui;
    ui.set(scene.input, PropertyId::Value, "some text");
    let save = scene.item(scene.file, &[titled("Save")]);
    let wrap = [titled("Wrap"), (PropertyId::Checked, true.into())];
    let wrap = scene.item(scene.file, &wrap);
    let more = scene.add(scene.file, WidgetKind::Menu, &[titled("More")]);
    let inner = scene.item(more, &[titled("Inner")]);
    scene.show();
    scene.focus_input();
    select(scene.control(), 2, 5);
    let keeps_focus = || {
        assert!(ui.is_focused(scene.input));
        assert_eq!(selection(scene.control()), (2, 5));
    };
    let handle = scene.handle();
    // The mouse over the bar takes nothing.
    let over = scene.bar().middle(Some(handle), 0);
    move_pointer(over.x, over.y);
    ui.settle();
    keeps_focus();
    for (place, item) in [(0, save), (1, wrap)] {
        click_at(scene.bar().middle(Some(handle), 0));
        scene.with_menu(move |user| {
            user.wait_open(1);
            let entry = user.bar.menu(0).middle(None, place);
            move_pointer(entry.x, entry.y);
            until(|| user.bar.menu(0).is_marked(place));
            press_button(true);
            press_button(false);
            until(|| user.is_over());
        });
        assert_eq!(scene.chosen(1), [item]);
        // `checked` is for the application to change.
        assert!(scene.bar().menu(0).is_checked(1));
        keeps_focus();
    }
    // With the keys: up to "More", into it, and Enter.
    move_pointer(0, 0);
    scene.in_menu(|user| {
        user.press_for(VK_DOWN, || user.open() == 1);
        user.press_for(VK_UP, || user.bar.menu(0).is_marked(2));
        user.press_for(VK_RIGHT, || user.open() == 2);
        until(|| user.bar.menu(0).menu(2).is_marked(0));
        user.press_for(VK_RETURN, || user.is_over());
    });
    assert_eq!(scene.chosen(1), [inner]);
    keeps_focus();
    // Alt and a letter, and Escape.
    press(&[VK_MENU], VK_F);
    scene.with_menu(|user| {
        user.wait_open(1);
        user.press_for(VK_ESCAPE, || user.open() == 0);
        user.press_for(VK_ESCAPE, || user.is_over());
    });
    keeps_focus();
    assert_eq!(ui.take_events(), []);
}

/// Windows itself would go on with each repetition of the key.
#[test]
fn a_key_that_is_held_in_a_menu_counts_once() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let more = scene.add(scene.file, WidgetKind::Menu, &[titled("More")]);
    scene.item(more, &[titled("Inner")]);
    let wrap = [titled("Wrap"), (PropertyId::Checked, true.into())];
    let wrap = scene.item(scene.file, &wrap);
    scene.show();
    scene.focus_input();
    // Space chooses nothing in the menus of Windows, and the first letter does.
    for (opens, chooses) in [(VK_RETURN, VK_RETURN), (VK_M, VK_W)] {
        scene.in_menu(move |user| {
            user.press_for(VK_DOWN, || user.open() == 1);
            until(|| user.bar.menu(0).is_marked(0));
            hold(opens, 1);
            until(|| user.open() == 2);
            hold(opens, 5);
            release(opens);
            // All of them have arrived when this has.
            user.press_for(VK_ESCAPE, || user.open() == 1);
            user.press_for(VK_DOWN, || user.bar.menu(0).is_marked(1));
            hold(chooses, 1);
            until(|| user.is_over());
        });
        // It is still held.
        hold(chooses, 5);
        release(chooses);
        type_text("x");
        ui.wait_for("the letter", || content(scene.control()).ends_with('x'));
        assert_eq!(scene.chosen(1), [wrap]);
        // Nor does it type anything.
        assert_eq!(content(scene.control()), "x");
        ui.set(scene.input, PropertyId::Value, "");
        ui.settle();
    }
}

#[test]
fn a_menu_changes_while_it_is_open() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let save = scene.item(scene.file, &[titled("Save")]);
    let last = scene.item(scene.file, &[titled("Last")]);
    let more = scene.add(scene.window, WidgetKind::Menu, &[titled("More")]);
    scene.item(more, &[titled("Inner")]);
    scene.show();
    let poster = ui.app.poster();
    let file = scene.file;
    let turns = Arc::new(AtomicUsize::new(0));
    scene.in_menu(move |user| {
        user.press_for(VK_DOWN, || user.open() == 1);
        let menu = user.bar.menu(0);
        let height = menu.area(None, 0).bottom - menu.area(None, 0).top;
        let change = |work: Box<dyn FnOnce(&Application) + Send>| {
            let count = turns.load(Ordering::SeqCst);
            let ran = Arc::clone(&turns);
            let work = move |app: &Application| {
                work(app);
                ran.fetch_add(1, Ordering::SeqCst);
            };
            poster.post(work).unwrap();
            until(|| turns.load(Ordering::SeqCst) > count);
        };
        change(Box::new(move |app| {
            app.set(save, PropertyId::Text, "Other").unwrap();
            app.set(last, PropertyId::Enabled, false).unwrap();
            let new = app.create(WidgetKind::MenuItem).unwrap();
            app.set(new, PropertyId::Text, "New").unwrap();
            app.insert(file, new, 0).unwrap();
        }));
        until(|| menu.texts() == ["New", "Other", "Last"] && !menu.is_enabled(2));
        // It stays open, and is as high as it has to be.
        assert_eq!(user.open(), 1);
        let place = |entry| menu.area(None, entry);
        assert_eq!(place(2).top - place(0).top, 2 * height);
        // It closes when it goes.
        change(Box::new(move |app| {
            app.set(file, PropertyId::Visible, false).unwrap();
        }));
        until(|| user.is_over());
    });
    assert_eq!(scene.bar().texts(), ["More"]);
    // The rest works.
    scene.in_menu(|user| {
        user.press_for(VK_DOWN, || user.open() == 1);
        user.press_for(VK_RETURN, || user.is_over());
    });
    assert_eq!(scene.chosen(1).len(), 1);
}

#[test]
fn a_shortcut_chooses_once_whatever_has_the_focus() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let item = |shortcut| scene.item(scene.file, &[titled(shortcut), keys(shortcut)]);
    let [save, all, delete, up, fifth, far, plus, minus, last] = [
        "Ctrl+S",
        "Ctrl+Shift+S",
        "Delete",
        "Ctrl+Up",
        "Ctrl+Shift+5",
        "Alt+Enter",
        "Ctrl+Plus",
        "Ctrl+Minus",
        "Alt+F10",
    ]
    .map(item);
    let view = scene.add(scene.column, WidgetKind::ScrollView, &[]);
    ui.length(view, PropertyId::Height, 50.0);
    let inside = scene.add(view, WidgetKind::Column, &[]);
    ui.length(inside, PropertyId::Height, 500.0);
    let button = scene.add(inside, WidgetKind::Button, &[titled("Button")]);
    ui.listen(button, EventKind::Click);
    scene.show();
    press(&[VK_CONTROL], VK_S);
    assert_eq!(scene.chosen(1), [save]);
    press(&[VK_CONTROL, VK_SHIFT], VK_S);
    press(&[VK_CONTROL, VK_SHIFT], FIVE);
    press(&[VK_CONTROL], VK_OEM_PLUS);
    press(&[VK_CONTROL, VK_SHIFT], VK_OEM_PLUS);
    press(&[VK_CONTROL], VK_ADD);
    press(&[VK_CONTROL], VK_OEM_MINUS);
    press(&[VK_CONTROL], VK_SUBTRACT);
    press(&[VK_CONTROL, VK_SHIFT], VK_OEM_MINUS);
    // The menu does not open when Alt is let go.
    press(&[VK_MENU], VK_RETURN);
    press(&[VK_MENU], VK_F10);
    press(&[VK_CONTROL], VK_S);
    assert_eq!(
        scene.chosen(10),
        [all, fifth, plus, plus, plus, minus, minus, far, last, save]
    );

    // Before the ScrollView, which would scroll, and nothing repeats.
    handled(ui.app.focus(button));
    ui.settle();
    hold(VK_CONTROL, 1);
    hold(VK_UP, 4);
    release(VK_UP);
    release(VK_CONTROL);
    press(&[], VK_DELETE);
    // It opens nothing and presses nothing on its way.
    hold(VK_MENU, 1);
    hold(VK_RETURN, 3);
    release(VK_MENU);
    hold(VK_RETURN, 3);
    release(VK_RETURN);
    press(&[VK_CONTROL], VK_S);
    assert_eq!(scene.chosen(4), [up, delete, far, save]);

    // The TextInput keeps what it needs.
    ui.set(scene.input, PropertyId::Value, "ab");
    scene.focus_input();
    select(scene.control(), 0, 0);
    press(&[], VK_DELETE);
    ui.wait_for("the character to go", || content(scene.control()) == "b");
    press(&[VK_CONTROL], VK_UP);
    press(&[VK_CONTROL], VK_S);
    assert_eq!(scene.chosen(1), [save]);
    assert_eq!(content(scene.control()), "b");

    ui.set(save, PropertyId::Enabled, false);
    ui.settle();
    press(&[VK_CONTROL], VK_S);
    press(&[VK_CONTROL, VK_SHIFT], VK_S);
    assert_eq!(scene.chosen(1), [all]);
    ui.set(scene.file, PropertyId::Visible, false);
    ui.settle();
    press(&[VK_CONTROL, VK_SHIFT], VK_S);
    type_text("x");
    ui.wait_for("the letter", || content(scene.control()) == "xb");
    ui.set(scene.file, PropertyId::Visible, true);
    ui.settle();
    assert_eq!(ui.take_events(), []);

    // Also while a menu is open, which closes.
    scene.in_menu(|user| {
        user.press_for(VK_DOWN, || user.open() == 1);
        press(&[VK_CONTROL, VK_SHIFT], VK_S);
        until(|| user.is_over());
    });
    assert_eq!(scene.chosen(1), [all]);
    assert!(ui.is_focused(scene.input));
}

#[test]
fn the_editing_roles_act_on_the_text_with_the_focus() {
    let scene = Scene::new();
    let ui = &scene.ui;
    ui.listen(scene.input, EventKind::Change);
    ui.set(scene.input, PropertyId::Value, "some text");
    ui.app.detach(scene.file).unwrap();
    let edit = scene.add(scene.window, WidgetKind::Menu, &[titled("Edit")]);
    let roles = [
        MenuRole::Cut,
        MenuRole::Copy,
        MenuRole::Paste,
        MenuRole::SelectAll,
        MenuRole::Undo,
        MenuRole::Redo,
    ];
    let items = roles.map(|it| scene.item(edit, &[role(it)]));
    let [cut, copy, paste, all, undo, redo] = items;
    let click = |item| ui.app.perform(item, &Action::Click);
    let is_open_with = |enabled: [bool; 6]| {
        scene.in_menu(move |user| {
            user.press_for(VK_DOWN, || user.open() == 1);
            let menu = user.bar.menu(0);
            let shown: Vec<_> = (0..6).map(|place| menu.is_enabled(place)).collect();
            assert_eq!(shown, enabled);
        });
    };
    scene.show();
    crate::text_input::copy("");
    for item in items {
        assert_eq!(click(item), Err(ActionError::Disabled));
    }
    is_open_with([false; 6]);

    scene.focus_input();
    let control = scene.control();
    select(control, 3, 3);
    crate::text_input::copy("pasted");
    assert_eq!(click(copy), Err(ActionError::Disabled));
    assert_eq!(click(undo), Err(ActionError::Disabled));
    is_open_with([false, false, true, true, false, false]);
    // The third of those that can be chosen is reached with the keys.
    scene.in_menu(|user| {
        user.press_for(VK_DOWN, || user.open() == 1);
        user.press_for(VK_A, || user.bar.menu(0).is_marked(0) || user.is_over());
        if !user.is_over() {
            for place in 1..4 {
                user.press_for(VK_DOWN, move || user.bar.menu(0).is_marked(place));
            }
            user.press_for(VK_RETURN, || user.is_over());
        }
    });
    ui.wait_for("the selection", || selection(control) == (0, 9));
    is_open_with([true, true, true, true, false, false]);
    click(cut).unwrap();
    ui.settle();
    assert_eq!(content(control), "");
    click(paste).unwrap();
    ui.settle();
    assert_eq!(content(control), "some text");
    click(undo).unwrap();
    ui.settle();
    assert_eq!(content(control), "");
    assert_eq!(click(redo), Err(ActionError::Disabled));
    assert_eq!(click(all), Err(ActionError::Disabled));
    let events = ui.take_events();
    assert!(events.iter().all(|(node, ..)| *node == scene.input));
    let changes = ["", "some text", ""].map(|value| Some(Value::from(value)));
    assert_eq!(events.into_iter().map(|e| e.2).collect::<Vec<_>>(), changes);

    // The keys work without an item, and with one that is disabled.
    ui.set(scene.input, PropertyId::Value, "more");
    ui.set(edit, PropertyId::Enabled, false);
    ui.settle();
    press(&[VK_CONTROL], VK_A);
    press(&[VK_CONTROL], VK_C);
    press(&[VK_CONTROL], VK_X);
    ui.wait_for("the text to go", || content(control).is_empty());
    press(&[VK_CONTROL], VK_V);
    ui.wait_for("the text to come", || content(control) == "more");
    assert_eq!(click(cut), Err(ActionError::Disabled));
}

#[test]
fn select_all_is_for_a_table_with_several_rows() {
    let ui = crate::support::Ui::new();
    let files = files(&ui, 5);
    let edit = ui.node(WidgetKind::Menu, &[titled("Edit")]);
    let all = ui.node(WidgetKind::MenuItem, &[role(MenuRole::SelectAll)]);
    ui.app.append(edit, all).unwrap();
    let (window, _) = ui.window(&[files.node]);
    ui.app.append(window, edit).unwrap();
    ui.listen(files.node, EventKind::Change);
    ui.settle();
    bring_to_front(&ui, window);
    handled(ui.app.focus(files.node));
    ui.settle();
    let click = || ui.app.perform(all, &Action::Click);
    assert_eq!(click(), Err(ActionError::Disabled));
    assert_eq!(ui.take_events(), []);
    ui.set(files.node, PropertyId::Multiple, true);
    ui.settle();
    click().unwrap();
    assert_eq!(ui.events(1).len(), 1);
    assert_eq!(selected(ui.handle(files.node)), [0, 1, 2, 3, 4]);
}

#[test]
fn a_bar_behind_a_dialog_does_nothing() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let save = scene.item(scene.file, &[titled("Save"), keys("Ctrl+S")]);
    let dialog = ui.app.create(WidgetKind::Dialog).unwrap();
    ui.length(dialog, PropertyId::Width, 100.0);
    ui.length(dialog, PropertyId::Height, 50.0);
    let input = scene.add(dialog, WidgetKind::TextInput, &[]);
    scene.show();
    let (poster, window) = (ui.app.poster(), scene.window);
    scene.in_menu(move |user| {
        user.press_for(VK_DOWN, || user.open() == 1);
        poster
            .post(move |app: &Application| app.open(dialog, window).unwrap())
            .unwrap();
        until(|| user.is_over());
    });
    bring_to_front(ui, dialog);
    press(&[VK_CONTROL], VK_S);
    type_text("x");
    let field = ui.handle(input);
    ui.wait_for("the letter", || content(field) == "x");
    click_at(scene.bar().middle(Some(scene.handle()), 0));
    type_text("y");
    ui.wait_for("the letter", || content(field) == "xy");
    assert_eq!(ui.take_events(), []);
    ui.app.destroy(dialog).unwrap();
    ui.settle();
    bring_to_front(ui, scene.window);
    press(&[VK_CONTROL], VK_S);
    assert_eq!(scene.chosen(1), [save]);
}

#[test]
fn a_widget_of_the_application_keeps_its_keys() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let item = |shortcut| scene.item(scene.file, &[titled(shortcut), keys(shortcut)]);
    let [save, _delete, _enter] = ["Ctrl+S", "Delete", "Ctrl+Enter"].map(item);
    let copy = scene.item(scene.file, &[role(MenuRole::Copy)]);
    let host = scene.add(scene.column, WidgetKind::NativeHost, &[]);
    let field = nativane_win32::control("Edit", "ab", wm::WS_TABSTOP, 100.0, 30.0).unwrap();
    nativane_win32::attach(&ui.app, host, field).unwrap();
    scene.show();
    handled(ui.app.focus(host));
    ui.settle();
    select(field, 0, 0);
    press(&[], VK_DELETE);
    ui.wait_for("the character to go", || content(field) == "b");
    press(&[VK_CONTROL], VK_S);
    assert_eq!(scene.chosen(1), [save]);
    let click = |item| ui.app.perform(item, &Action::Click);
    assert_eq!(click(copy), Err(ActionError::Disabled));
    select(field, 0, 1);
    click(copy).unwrap();
    assert_eq!(ui.take_events(), []);
}

#[test]
fn quit_asks_the_window_and_all_can_go_at_any_time() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let quit = scene.item(scene.file, &[role(MenuRole::Quit)]);
    ui.listen(scene.window, EventKind::CloseRequested);
    scene.show();
    press(&[VK_CONTROL], VK_Q);
    assert_eq!(scene.chosen(1), [scene.window]);
    let help = ui.node(WidgetKind::Menu, &[titled("Help")]);
    ui.app.insert(scene.window, help, 0).unwrap();
    ui.app.append(help, quit).unwrap();
    ui.settle();
    assert_eq!(scene.bar().texts(), ["Help", "File"]);
    let poster = ui.app.poster();
    let window = scene.window;
    // The window goes while a menu of it is open.
    let (other, _) = ui.window(&[]);
    ui.settle();
    bring_to_front(ui, window);
    let own = crate::support::thread();
    press(&[], VK_F10);
    let user = std::thread::spawn(move || {
        until(|| crate::support::is_in_menu(own));
        poster
            .post(move |app: &Application| {
                app.destroy(help).unwrap();
                app.destroy(window).unwrap();
            })
            .unwrap();
        until(|| !crate::support::is_in_menu(own));
    });
    ui.wait_for("the menu is over", || user.is_finished());
    user.join().unwrap();
    ui.settle();
    assert_eq!(ui.app.roots(), [other]);
}

#[test]
fn entries_are_named_for_assistive_technology() {
    named_and_found(Scene::new());
}

/// Windows keeps the names of all menus of the process with the thread that named the first
/// one, and forgets them with it.
#[test]
fn entries_keep_their_names_when_another_thread_ends() {
    let serial = alone();
    let (named, is_named) = channel();
    let (end, is_over) = channel::<()>();
    let other = std::thread::spawn(move || {
        let (app, win32) = nativane_win32::application().unwrap();
        let window = app.create(WidgetKind::Window).unwrap();
        app.set(window, PropertyId::Visible, false).unwrap();
        let menu = app.create(WidgetKind::Menu).unwrap();
        for (property, text) in [
            (PropertyId::Text, "Other"),
            (PropertyId::AccessibleLabel, "Another"),
        ] {
            app.set(menu, property, text).unwrap();
        }
        app.append(window, menu).unwrap();
        nativane_win32::run_until(&app, &win32, || !app.is_turn_requested()).unwrap();
        named.send(()).unwrap();
        let _ = is_over.recv();
    });
    is_named.recv().unwrap();
    let scene = Scene::with(Ui::start(serial, None, None));
    scene
        .ui
        .set(scene.file, PropertyId::AccessibleLabel, "Files");
    scene.ui.settle();
    end.send(()).unwrap();
    other.join().unwrap();
    named_and_found(scene);
}

/// How many atoms Windows has for the names of this entry. All programs of the session share
/// the room for them, and they stay when a program ends.
fn atoms_of(menu: wm::HMENU, place: u32) -> usize {
    // SAFETY: the class is that of the interface. Windows makes the identity, says how long
    // it is, and leaves it to the caller. `name` is there for the calls to write into.
    unsafe {
        let services: IAccPropServices =
            CoCreateInstance(&CAccPropServices, None, CLSCTX_INPROC_SERVER).unwrap();
        let (mut identity, mut length) = (std::ptr::null_mut(), 0);
        services
            .ComposeHmenuIdentityString(menu, place + 1, &mut identity, &mut length)
            .unwrap();
        let bytes = std::slice::from_raw_parts(identity, length as usize);
        let wanted: String = bytes.iter().map(|byte| format!("{byte:02X}")).collect();
        CoTaskMemFree(Some(identity.cast()));
        let is_one = |atom: &u16| {
            let mut name = [0; 256];
            let length = GlobalGetAtomNameW(*atom, &mut name) as usize;
            String::from_utf16_lossy(&name[..length]).contains(&wanted)
        };
        (0xC000..=0xFFFF).filter(is_one).count()
    }
}

#[test]
fn nothing_stays_of_the_names_of_entries() {
    // The thread has COM after the application too, for what the test asks.
    // SAFETY: goes with the call at the end.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.unwrap();
    let scene = Scene::new();
    let save = scene.item(scene.file, &[titled("Save")]);
    let set = |name: &str, description: &str| {
        for node in [scene.file, save] {
            scene.ui.set(node, PropertyId::AccessibleLabel, name);
            let property = PropertyId::AccessibleDescription;
            scene.ui.set(node, property, description);
        }
        scene.ui.settle();
    };
    set("First", "One");
    set("Second", "Another");
    // SAFETY: take handles, valid or not.
    let menus = unsafe {
        let bar = wm::GetMenu(scene.handle());
        [bar, wm::GetSubMenu(bar, 0)]
    };
    assert_eq!(menus.map(|menu| atoms_of(menu, 0)), [1, 1]);
    drop(scene);
    assert_eq!(menus.map(|menu| atoms_of(menu, 0)), [0, 0]);
    // SAFETY: goes with the call at the beginning.
    unsafe { CoUninitialize() };
}

#[test]
fn a_window_that_fills_the_screen_stays_so_at_another_scale() {
    at_another_scale_with_the_whole_screen(Scene::new);
}

#[test]
fn the_bar_has_its_lines_at_another_scale() {
    the_bar_at_another_scale(Scene::new);
}

#[test]
fn a_hidden_window_stays_hidden_while_its_bar_changes() {
    for how in [wm::SW_MAXIMIZE, wm::SW_MINIMIZE] {
        let scene = Scene::new();
        let ui = &scene.ui;
        ui.settle();
        let handle = scene.handle();
        show_as(ui, handle, how);
        ui.set(scene.window, PropertyId::Visible, false);
        ui.settle();
        let stays = |what: &str| {
            ui.settle();
            // SAFETY: takes a handle.
            let is_seen = unsafe { wm::IsWindowVisible(handle) }.as_bool();
            assert!(!is_seen, "{how:?}: {what}");
        };
        stays("it is hidden");
        ui.set(scene.file, PropertyId::Enabled, false);
        stays("a Menu is disabled");
        ui.set(scene.file, PropertyId::Text, "Other");
        stays("a Menu has another title");
        ui.set(scene.file, PropertyId::Visible, false);
        stays("the bar goes");
        ui.set(scene.file, PropertyId::Visible, true);
        stays("the bar comes");
        ui.length(scene.window, PropertyId::Width, 340.0);
        ui.length(scene.window, PropertyId::Height, 220.0);
        stays("it has another size");
        ui.set(scene.window, PropertyId::Visible, true);
        ui.settle();
        // SAFETY: takes a handle.
        let is_so = unsafe {
            match how == wm::SW_MAXIMIZE {
                true => wm::IsZoomed(handle).as_bool(),
                false => wm::IsIconic(handle).as_bool(),
            }
        };
        assert!(is_so, "{how:?}");
        show_as(ui, handle, wm::SW_RESTORE);
        assert_eq!(client(handle), (340, 220), "{how:?}");
    }
}

#[test]
fn a_window_behind_stays_behind_while_its_bar_changes() {
    for how in [wm::SW_MAXIMIZE, wm::SW_MINIMIZE] {
        let scene = Scene::new();
        let ui = &scene.ui;
        let (other, _) = ui.window(&[]);
        ui.settle();
        let handle = scene.handle();
        show_as(ui, handle, how);
        bring_to_front(ui, other);
        let stays = |what: &str| {
            ui.settle();
            // SAFETY: takes nothing.
            let front = unsafe { wm::GetForegroundWindow() };
            assert_eq!(front, ui.handle(other), "{how:?}: {what}");
        };
        ui.set(scene.file, PropertyId::Visible, false);
        stays("the bar goes");
        ui.set(scene.file, PropertyId::Visible, true);
        stays("the bar comes");
        ui.length(scene.window, PropertyId::Width, 340.0);
        stays("it has another width");
    }
}

/// How often a menu has begun here.
static MENUS: AtomicUsize = AtomicUsize::new(0);

/// Notes that a menu begins, and ends it, as the test could not go on in it.
unsafe extern "system" fn end_menus(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: with this hook, it is the place of what is sent.
    let sent = unsafe { &*(lparam.0 as *const wm::CWPSTRUCT) };
    if code >= 0 && sent.message == wm::WM_ENTERMENULOOP {
        MENUS.fetch_add(1, Ordering::SeqCst);
        post(sent.hwnd, wm::WM_CANCELMODE, 0, 0);
    }
    // SAFETY: hands on what was given.
    unsafe { wm::CallNextHookEx(None, code, wparam, lparam) }
}

/// Alt+F4 closes a window, and F10 opens the menu, but not with more keys held.
#[test]
fn a_key_that_windows_knows_only_chooses() {
    let scene = Scene::new();
    let ui = &scene.ui;
    ui.listen(scene.window, EventKind::CloseRequested);
    let all: [(&str, &[VIRTUAL_KEY], VIRTUAL_KEY); 5] = [
        ("Alt+Shift+F4", &[VK_MENU, VK_SHIFT], VK_F4),
        ("Ctrl+Alt+F4", &[VK_CONTROL, VK_MENU], VK_F4),
        ("Ctrl+Alt+Shift+F4", &[VK_CONTROL, VK_MENU, VK_SHIFT], VK_F4),
        ("Ctrl+F10", &[VK_CONTROL], VK_F10),
        ("Ctrl+Shift+F10", &[VK_CONTROL, VK_SHIFT], VK_F10),
    ];
    let items = all.map(|(text, ..)| scene.item(scene.file, &[titled(text), keys(text)]));
    let last = scene.item(scene.file, &[titled("Last"), keys("Ctrl+W")]);
    scene.show();
    // SAFETY: the procedure is a function of this program, for this thread alone, and
    // is taken away below.
    let hook = unsafe {
        let thread = crate::support::thread();
        wm::SetWindowsHookExW(wm::WH_CALLWNDPROC, Some(end_menus), None, thread)
    }
    .unwrap();
    for ((text, held, key), item) in all.into_iter().zip(items) {
        MENUS.store(0, Ordering::SeqCst);
        press(held, key);
        // It comes after whatever the key before has done.
        press(&[VK_CONTROL], VK_W);
        assert_eq!(scene.chosen(2), [item, last], "{text}");
        assert_eq!(MENUS.load(Ordering::SeqCst), 0, "{text}: a menu has opened");
    }
    // SAFETY: what was set above.
    unsafe { wm::UnhookWindowsHookEx(hook) }.unwrap();
}

#[test]
fn the_application_can_quit_while_a_menu_is_open() {
    let scene = Scene::new();
    let ui = &scene.ui;
    scene.item(scene.file, &[titled("Save")]);
    scene.show();
    let handle = scene.handle();
    let poster = ui.app.poster();
    scene.in_menu(move |user| {
        user.press_for(VK_DOWN, || user.open() == 1);
        poster.post(|app: &Application| app.quit()).unwrap();
        until(|| user.is_over());
    });
    ui.wait_for("the end", || ui.app.is_finished());
    // SAFETY: takes a handle, valid or not.
    assert!(!unsafe { wm::IsWindow(Some(handle)) }.as_bool());
}
