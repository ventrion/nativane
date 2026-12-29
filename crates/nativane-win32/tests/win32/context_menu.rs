//! Context menus with real clicks and keys: which one opens, and what it leaves. While
//! one is open, Windows runs its own loop, so a user on another thread looks at it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use nativane_core::{
    Application, EnumValue, EventKind, MenuRole, NodeId, PropertyId, Strings, Value, WidgetKind,
};
use nativane_win32::windows::Win32::Foundation::{HWND, POINT, RECT};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VIRTUAL_KEY, VK_APPS, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_F10, VK_RBUTTON,
    VK_RETURN, VK_SHIFT,
};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::{attach, control};

use crate::common::menu::{Scene, User, titled};
use crate::common::resize::until;
use crate::common::table::{cell_area, files, header, heading_area, middle_of, selected};
use crate::support::{handled, is_in_menu, outer, post, select, selection, thread};
use crate::user::{
    bring_to_front, click, hold, middle, move_pointer, press, press_button, release, right_click_at,
};

impl Scene {
    /// Gives a node a menu with one item.
    fn give(&self, node: NodeId, title: &str) -> (NodeId, NodeId) {
        let menu = self.ui.app.create(WidgetKind::Menu).unwrap();
        self.ui.app.set_context_menu(node, Some(menu)).unwrap();
        (menu, self.item(menu, &[titled(title)]))
    }

    fn right_click(&self, node: NodeId) {
        right_click_at(self.place(node));
    }

    /// The middle of a node on the screen, also of one without a window of its own.
    fn place(&self, node: NodeId) -> POINT {
        let place = self.ui.observe(node).window_frame;
        let scale = |length: f64| length.round() as i32;
        let area = RECT {
            left: scale(place.x),
            top: scale(place.y),
            right: scale(place.x + place.width),
            bottom: scale(place.y + place.height),
        };
        middle_of(self.handle(), area)
    }

    /// The menu that opens now has these entries, and is left with Escape.
    #[track_caller]
    fn expect_menu(&self, texts: &'static [&str]) {
        self.with_menu(move |user| {
            user.wait_open(1);
            assert_eq!(user.menu().texts(), texts);
            user.press_for(VK_ESCAPE, || user.is_over());
        });
    }

    /// Nothing opens because of a right click here.
    #[track_caller]
    fn expect_none(&self, place: POINT) {
        // As the messages say that this thread has handled: each press changes the first
        // bit, and the last one is set while it is down.
        // SAFETY: takes a number.
        let button = || unsafe { GetKeyState(VK_RBUTTON.0.into()) };
        let before = button() & 1;
        let own = thread();
        let is_done = Arc::new(AtomicBool::new(false));
        let window = self.handle().0 as isize;
        let ends = Arc::clone(&is_done);
        let watch = std::thread::spawn(move || {
            let mut has_opened = false;
            while !ends.load(Ordering::SeqCst) {
                if is_in_menu(own) {
                    has_opened = true;
                    post(HWND(window as *mut _), wm::WM_CANCELMODE, 0, 0);
                }
                std::thread::yield_now();
            }
            has_opened
        });
        right_click_at(place);
        self.ui.wait_for("the click is handled", || {
            button() >= 0 && button() & 1 != before
        });
        self.ui.settle();
        is_done.store(true, Ordering::SeqCst);
        assert!(!watch.join().unwrap(), "a menu has opened");
    }
}

/// Changes something while a menu is open, and returns once the turn has run.
fn change(poster: &nativane_core::Poster, work: impl FnOnce(&Application) + Send + 'static) {
    let has_run = Arc::new(AtomicUsize::new(0));
    let runs = Arc::clone(&has_run);
    let work = move |app: &Application| {
        work(app);
        runs.fetch_add(1, Ordering::SeqCst);
    };
    poster.post(work).unwrap();
    until(|| has_run.load(Ordering::SeqCst) == 1);
}

#[test]
fn the_right_button_opens_the_innermost_one_and_the_focus_stays() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let button = scene.add(scene.column, WidgetKind::Button, &[titled("Go")]);
    let label = scene.add(scene.column, WidgetKind::Label, &[titled("A Label")]);
    let (_, outer) = scene.give(scene.column, "Outer");
    let (menu, inner) = scene.give(button, "Inner");
    scene.give(label, "Label");
    ui.set(scene.input, PropertyId::Value, "some text");
    scene.show();
    scene.focus_input();
    select(scene.control(), 2, 5);
    let keeps_focus = || {
        assert!(ui.is_focused(scene.input));
        assert_eq!(selection(scene.control()), (2, 5));
    };

    let place = scene.place(button);
    scene.right_click(button);
    scene.with_menu(move |user| {
        user.wait_open(1);
        assert_eq!(user.menu().texts(), ["Inner"]);
        // At the pointer.
        let first = user.menu().area(None, 0);
        assert!((first.top - place.y).abs() < 20, "{first:?} {place:?}");
        let entry = user.menu().middle(None, 0);
        move_pointer(entry.x, entry.y);
        until(|| user.menu().is_marked(0));
        press_button(true);
        press_button(false);
        until(|| user.is_over());
    });
    assert_eq!(scene.chosen(1), [inner]);
    keeps_focus();
    // Windows tells neither a Label nor what is disabled of the mouse.
    scene.right_click(label);
    scene.expect_menu(&["Label"]);
    ui.set(button, PropertyId::Enabled, false);
    ui.settle();
    scene.right_click(button);
    scene.expect_menu(&["Outer"]);
    ui.set(button, PropertyId::Enabled, true);
    ui.set(menu, PropertyId::Visible, false);
    ui.settle();
    scene.right_click(button);
    scene.with_menu(|user| {
        user.wait_open(1);
        user.press_for(VK_DOWN, || user.menu().is_marked(0));
        user.press_for(VK_RETURN, || user.is_over());
    });
    assert_eq!(scene.chosen(1), [outer]);
    keeps_focus();
    ui.set(scene.column, PropertyId::Enabled, false);
    ui.settle();
    scene.expect_none(place);
    assert_eq!(ui.take_events(), []);
}

#[test]
fn the_keys_for_it_open_that_of_the_control_with_the_focus_once() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let button = scene.add(scene.column, WidgetKind::Button, &[titled("Go")]);
    let (_, item) = scene.give(scene.column, "Outer");
    scene.show();
    handled(ui.app.focus(button));
    ui.settle();
    let below = outer(ui.handle(button));
    let ways: [(&[VIRTUAL_KEY], VIRTUAL_KEY); 2] = [(&[], VK_APPS), (&[VK_SHIFT], VK_F10)];
    for (held, key) in ways {
        press(held, key);
        scene.with_menu(move |user| {
            user.wait_open(1);
            assert_eq!(user.menu().texts(), ["Outer"]);
            let first = user.menu().area(None, 0);
            let near = |a: i32, b: i32| (a - b).abs() < 40;
            assert!(near(first.left, below.left) && near(first.top, below.bottom));
            if !user.menu().is_marked(0) {
                user.press_for(VK_DOWN, || user.menu().is_marked(0));
            }
            user.press_for(VK_RETURN, || user.is_over());
        });
        assert_eq!(scene.chosen(1), [item]);
        assert!(ui.is_focused(button));
    }
    // Windows itself would close it with the second one, and open it with the third.
    hold(VK_SHIFT, 1);
    hold(VK_F10, 1);
    scene.with_menu(|user| {
        user.wait_open(1);
        let first = user.popups();
        hold(VK_F10, 5);
        release(VK_F10);
        release(VK_SHIFT);
        // All of them have arrived when this has.
        user.press_for(VK_DOWN, || user.menu().is_marked(0));
        assert_eq!(user.popups(), first);
        user.press_for(VK_ESCAPE, || user.is_over());
    });
    assert!(ui.is_focused(button));
    assert_eq!(ui.take_events(), []);
}

#[test]
fn a_text_input_has_its_own_menu_until_it_gets_another() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let button = scene.add(scene.column, WidgetKind::Button, &[titled("Go")]);
    scene.give(scene.column, "Outer");
    ui.set(scene.input, PropertyId::Value, "text");
    scene.show();
    let of_windows = |user: User| {
        user.wait_open(1);
        // Undo, Cut, Copy and more, in the language of Windows.
        assert!(user.menu().count() > 5);
        user.press_for(VK_ESCAPE, || user.is_over());
    };
    scene.right_click(scene.input);
    scene.with_menu(of_windows);
    scene.focus_input();
    press(&[], VK_APPS);
    scene.with_menu(of_windows);
    // Its edge is no part of the text.
    let edge = outer(scene.control());
    let edge = POINT {
        x: edge.left + 60,
        y: edge.top,
    };
    scene.expect_none(edge);
    // One that is disabled is passed over.
    ui.set(scene.input, PropertyId::Enabled, false);
    ui.settle();
    scene.right_click(scene.input);
    scene.expect_menu(&["Outer"]);
    ui.set(scene.input, PropertyId::Enabled, true);

    let (menu, all) = scene.give(scene.input, "");
    let role = Value::Enum(EnumValue::MenuRole(MenuRole::SelectAll));
    ui.set(all, PropertyId::Role, role);
    handled(ui.app.focus(button));
    ui.settle();
    scene.right_click(scene.input);
    scene.with_menu(|user| {
        user.wait_open(1);
        assert_eq!(user.menu().count(), 1);
        assert!(user.menu().is_enabled(0));
        user.press_for(VK_DOWN, || user.menu().is_marked(0));
        user.press_for(VK_RETURN, || user.is_over());
    });
    // It acts on the text, which has the focus since the click.
    ui.wait_for("the selection", || selection(scene.control()) == (0, 4));
    assert!(ui.is_focused(scene.input));
    ui.app.destroy(menu).unwrap();
    ui.settle();
    // Elsewhere, as Windows makes a double click of two that are close together.
    let place = scene.place(scene.input);
    right_click_at(POINT {
        x: place.x + 20,
        ..place
    });
    scene.with_menu(of_windows);
}

#[test]
fn a_table_selects_the_row_before_its_menu_opens() {
    let scene = Scene::new();
    let ui = &scene.ui;
    ui.length(scene.window, PropertyId::Height, 300.0);
    let files = files(ui, 3);
    let table = files.node;
    ui.set(table, PropertyId::Multiple, true);
    ui.app.append(scene.column, table).unwrap();
    let (menu, item) = scene.give(table, "Delete");
    scene.item(menu, &[titled("Other")]);
    ui.set(item, PropertyId::Visible, false);
    scene.give(scene.column, "Outer");
    scene.show();
    scene.focus_input();
    let list = ui.handle(table);
    let cell = |row| middle_of(list, cell_area(list, row, 0));
    let keys = |keys: &[&str]| Value::Strings(Strings::from_iter(keys.iter().copied()));

    // The menu depends on what the handler does.
    let app = ui.app.clone();
    let heard = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let events = heard.clone();
    ui.app
        .set_handler(table, EventKind::Change, move |event| {
            events.borrow_mut().push(event.value.clone().unwrap());
            app.set(item, PropertyId::Visible, true).unwrap();
        })
        .unwrap();
    right_click_at(cell(2));
    scene.expect_menu(&["Delete", "Other"]);
    assert_eq!(heard.take(), [keys(&["k2"])]);
    right_click_at(cell(1));
    scene.expect_menu(&["Delete", "Other"]);
    assert_eq!(heard.take(), [keys(&["k1"])]);
    assert!(ui.is_focused(table));

    // One that is selected keeps the others, and so does all that is no row.
    files.select(ui, &["k0", "k1"]);
    ui.settle();
    let below = POINT {
        y: cell(2).y + 60,
        ..cell(2)
    };
    let heading = middle_of(header(list), heading_area(list, 1));
    for place in [cell(1), below, heading] {
        right_click_at(place);
        scene.expect_menu(&["Delete", "Other"]);
        assert_eq!(heard.take(), []);
        assert_eq!(selected(list), [0, 1]);
    }
    // With Ctrl, Windows would leave the row.
    hold(VK_CONTROL, 1);
    right_click_at(cell(2));
    release(VK_CONTROL);
    scene.expect_menu(&["Delete", "Other"]);
    assert_eq!(heard.take(), [keys(&["k2"])]);

    // The keyboard: below the row.
    let bottom = outer(list).top + cell_area(list, 2, 0).bottom;
    press(&[], VK_APPS);
    scene.with_menu(move |user| {
        user.wait_open(1);
        let first = user.menu().area(None, 0);
        assert!((first.top - bottom).abs() < 20, "{first:?} {bottom}");
        user.press_for(VK_ESCAPE, || user.is_over());
    });
    assert_eq!(heard.take(), []);

    // The handler may destroy the Table.
    let app = ui.app.clone();
    ui.app
        .set_handler(table, EventKind::Change, move |_| {
            app.destroy(table).unwrap();
        })
        .unwrap();
    scene.expect_none(cell(0));
    assert!(ui.app.kind(table).is_err());
}

#[test]
fn a_row_waits_for_its_change_also_while_a_handler_runs_a_loop() {
    let scene = Scene::new();
    let ui = &scene.ui;
    ui.length(scene.window, PropertyId::Height, 300.0);
    let table = files(ui, 3).node;
    ui.app.append(scene.column, table).unwrap();
    let button = scene.add(scene.column, WidgetKind::Button, &[titled("Go")]);
    let (_, item) = scene.give(table, "Delete");
    ui.set(item, PropertyId::Text, "Early");
    scene.show();
    let list = ui.handle(table);
    let app = ui.app.clone();
    ui.app
        .set_handler(table, EventKind::Change, move |_| {
            app.set(item, PropertyId::Text, "Late").unwrap();
        })
        .unwrap();
    let is_inside = Arc::new(AtomicBool::new(false));
    let inside = Arc::clone(&is_inside);
    ui.app
        .set_handler(button, EventKind::Click, move |_| {
            inside.store(true, Ordering::SeqCst);
            right_click_at(middle_of(list, cell_area(list, 1, 0)));
            pump(|| selected(list) == [1]);
            // The timer that stands in for the turn has come by the second of these.
            let mut left = 3;
            // SAFETY: the timer belongs to this thread, and is ended below.
            let timer = unsafe { wm::SetTimer(None, 0, 15, None) };
            pump_each(|message| {
                left -= u32::from(message.message == wm::WM_TIMER && message.wParam.0 == timer);
                left == 0
            });
            // SAFETY: as above.
            unsafe { wm::KillTimer(None, timer) }.unwrap();
            inside.store(false, Ordering::SeqCst);
        })
        .unwrap();
    click(ui.handle(button), 1);
    scene.with_menu(move |user| {
        user.wait_open(1);
        assert!(!is_inside.load(Ordering::SeqCst), "within the handler");
        assert_eq!(user.menu().texts(), ["Late"]);
        user.press_for(VK_ESCAPE, || user.is_over());
    });
}

/// Runs a loop as an application does in a handler.
fn pump(mut is_done: impl FnMut() -> bool) {
    pump_each(|_| is_done());
}

fn pump_each(mut is_done: impl FnMut(&wm::MSG) -> bool) {
    let mut message = wm::MSG::default();
    // SAFETY: the message is there for the calls to write into and to read.
    unsafe {
        while wm::GetMessageW(&mut message, None, 0, 0).as_bool() {
            wm::DispatchMessageW(&message);
            if is_done(&message) {
                break;
            }
        }
    }
}

#[test]
fn a_menu_goes_with_its_node_and_the_focus_stays() {
    type Leave = fn(&Application, NodeId, NodeId);
    let ways: [(&str, Leave); 6] = [
        ("destroyed", |app, node, _| app.destroy(node).unwrap()),
        ("hidden", |app, node, _| {
            app.set(node, PropertyId::Visible, false).unwrap();
        }),
        ("taken away", |app, node, _| app.detach(node).unwrap()),
        ("around it hidden", |app, _, row| {
            app.set(row, PropertyId::Visible, false).unwrap();
        }),
        ("around it taken away", |app, _, row| {
            app.detach(row).unwrap();
        }),
        ("without a menu", |app, node, _| {
            app.set_context_menu(node, None).unwrap();
        }),
    ];
    for (way, leave) in ways {
        let scene = Scene::new();
        let ui = &scene.ui;
        let row = scene.add(scene.column, WidgetKind::Row, &[]);
        let button = scene.add(row, WidgetKind::Button, &[titled("Go")]);
        let (menu, _) = scene.give(button, "One");
        scene.show();
        scene.focus_input();
        let poster = ui.app.poster();
        scene.right_click(button);
        scene.with_menu(move |user| {
            user.wait_open(1);
            // It follows what is changed.
            change(&poster, move |app| {
                let two = app.create(WidgetKind::MenuItem).unwrap();
                app.set(two, PropertyId::Text, "Two").unwrap();
                app.append(menu, two).unwrap();
            });
            until(|| user.menu().texts() == ["One", "Two"]);
            assert_eq!(user.open(), 1);
            change(&poster, move |app| leave(app, button, row));
            until(|| user.is_over());
        });
        assert!(ui.is_focused(scene.input), "{way}");
        assert_eq!(ui.take_events(), []);
    }
}

#[test]
fn a_window_and_a_dialog_take_their_open_menu_along() {
    let scene = Scene::new();
    let ui = &scene.ui;
    scene.show();
    scene.focus_input();
    let dialog = ui.app.create(WidgetKind::Dialog).unwrap();
    ui.length(dialog, PropertyId::Width, 150.0);
    ui.length(dialog, PropertyId::Height, 60.0);
    let button = scene.add(dialog, WidgetKind::Button, &[titled("Go")]);
    let (menu, _) = scene.give(button, "One");
    ui.app.open(dialog, scene.window).unwrap();
    ui.settle();
    bring_to_front(ui, dialog);
    let poster = ui.app.poster();
    right_click_at(middle(ui.handle(button)));
    let close = poster.clone();
    scene.with_menu(move |user| {
        user.wait_open(1);
        change(&close, move |app| app.close(dialog).unwrap());
        until(|| user.is_over());
    });
    assert!(ui.app.kind(menu).is_err());
    ui.wait_for("the focus", || ui.is_focused(scene.input));

    // The next one opens, and goes with the window.
    let (menu, _) = scene.give(scene.column, "Next");
    let other = ui.window(&[]).0;
    ui.settle();
    bring_to_front(ui, scene.window);
    let beside = RECT {
        left: 250,
        top: 150,
        right: 260,
        bottom: 160,
    };
    right_click_at(middle_of(scene.handle(), beside));
    let window = scene.window;
    scene.with_menu(move |user| {
        user.wait_open(1);
        change(&poster, move |app| app.destroy(window).unwrap());
        until(|| user.is_over());
    });
    assert!(ui.app.kind(menu).is_err());
    assert_eq!(ui.app.roots(), [other]);
}

#[test]
fn a_widget_of_the_application_keeps_the_clicks_that_it_uses() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let style = wm::WINDOW_STYLE::default();
    let made = |class| control(class, "", style, 100.0, 40.0).unwrap();
    let [plain, field] = ["Static", "Edit"].map(|class| {
        let host = scene.add(scene.column, WidgetKind::NativeHost, &[]);
        attach(&ui.app, host, made(class)).unwrap();
        scene.give(host, "Host");
        host
    });
    scene.show();
    scene.right_click(plain);
    scene.expect_menu(&["Host"]);
    scene.right_click(field);
    scene.with_menu(|user| {
        user.wait_open(1);
        assert_ne!(user.menu().texts(), ["Host"]);
        user.press_for(VK_ESCAPE, || user.is_over());
    });
}

#[test]
fn a_slider_keeps_its_value_and_the_focus_its_place() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let slider = scene.add(
        scene.column,
        WidgetKind::Slider,
        &[(PropertyId::Number, 50.0.into())],
    );
    ui.length(slider, PropertyId::Width, 200.0);
    ui.listen(slider, EventKind::Change);
    scene.give(slider, "Slider");
    scene.show();
    scene.focus_input();
    let area = outer(ui.handle(slider));
    for part in [1, 2, 3] {
        right_click_at(POINT {
            x: area.left + (area.right - area.left) * part / 4,
            y: (area.top + area.bottom) / 2,
        });
        scene.expect_menu(&["Slider"]);
        assert!(ui.is_focused(scene.input));
    }
    assert_eq!(ui.take_events(), []);
}
