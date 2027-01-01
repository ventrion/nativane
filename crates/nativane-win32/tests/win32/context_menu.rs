//! Context menus with real clicks and keys: which one opens, and what it leaves. While
//! one is open, Windows runs its own loop, so a user on another thread looks at it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use nativane_core::{
    Action, Align, Application, EnumValue, EventKind, MenuRole, NodeId, PropertyId, Strings, Value,
    WidgetKind,
};
use nativane_win32::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VIRTUAL_KEY, VK_APPS, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_F10, VK_RBUTTON,
    VK_RETURN, VK_SHIFT,
};
use nativane_win32::windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::{attach, control};

use crate::common::list::{Records, list_of};
use crate::common::menu::{Scene, User, titled};
use crate::common::resize::until;
use crate::common::table::{cell_area, files, header, heading_area, middle_of, selected};
use crate::common::tabs::{middle_of_tab, tabs};
use crate::support::{handled, is_in_menu, outer, post, select, selection, thread};
use crate::user::{
    bring_to_front, click, click_at, hold, middle, move_pointer, press, press_button, release,
    right_click_at,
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
        self.expect_no_menu(|| {
            // As the messages say that this thread has handled: each press changes the
            // first bit, and the last one is set while it is down.
            // SAFETY: takes a number.
            let button = || unsafe { GetKeyState(VK_RBUTTON.0.into()) };
            let before = button() & 1;
            right_click_at(place);
            self.ui.wait_for("the click is handled", || {
                button() >= 0 && button() & 1 != before
            });
        });
    }

    /// No menu of this thread opens while `act` runs, which returns once what the user
    /// has done there is handled.
    #[track_caller]
    fn expect_no_menu(&self, act: impl FnOnce()) {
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
        act();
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
fn a_text_area_has_its_own_menu_until_it_gets_another() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let text = [(PropertyId::Value, Value::from("line\n".repeat(50).as_str()))];
    let area = scene.add(scene.column, WidgetKind::TextArea, &text);
    let button = scene.add(scene.column, WidgetKind::Button, &[titled("Go")]);
    scene.give(scene.column, "Outer");
    scene.show();
    let of_windows = |user: User| {
        user.wait_open(1);
        assert!(user.menu().count() > 5);
        user.press_for(VK_ESCAPE, || user.is_over());
    };
    scene.right_click(area);
    scene.with_menu(of_windows);
    let control = ui.handle(area);
    let edges = outer(control);
    let edge = POINT {
        x: edges.left + 60,
        y: edges.top,
    };
    scene.expect_none(edge);
    // Its bar has a menu of Windows, with places to scroll to.
    let bar = POINT {
        x: edges.right - 8,
        y: (edges.top + edges.bottom) / 2,
    };
    right_click_at(bar);
    scene.with_menu(of_windows);
    ui.set(area, PropertyId::Enabled, false);
    ui.settle();
    scene.right_click(area);
    scene.expect_menu(&["Outer"]);
    ui.set(area, PropertyId::Enabled, true);

    let (_, all) = scene.give(area, "");
    let role = Value::Enum(EnumValue::MenuRole(MenuRole::SelectAll));
    ui.set(all, PropertyId::Role, role);
    handled(ui.app.focus(button));
    ui.settle();
    select(control, 0, 0);
    scene.right_click(area);
    scene.with_menu(|user| {
        user.wait_open(1);
        assert_eq!(user.menu().count(), 1);
        user.press_for(VK_DOWN, || user.menu().is_marked(0));
        user.press_for(VK_RETURN, || user.is_over());
    });
    // It acts on the text, which has the focus since the click.
    ui.wait_for("the selection", || selection(control) == (0, 300));
    assert!(ui.is_focused(area));
    right_click_at(bar);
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

/// A List of 100 records in the scene, each row with a Checkbox and a Button, below a Label.
fn with_list(scene: &Scene) -> (NodeId, NodeId, Records) {
    let ui = &scene.ui;
    ui.length(scene.window, PropertyId::Height, 500.0);
    let above = scene.add(scene.column, WidgetKind::Label, &[titled("Above")]);
    let (list, records) = list_of(ui, 100, 40.0, WidgetKind::Button, Align::Center);
    handled(ui.app.append(scene.column, list));
    (above, list, records)
}

/// A place in a node that nothing in it takes: at its right end.
fn beside(scene: &Scene, node: NodeId) -> POINT {
    let frame = scene.ui.observe(node).window_frame;
    let middle = scene.place(node);
    let half = (frame.width / 2.0).round() as i32;
    POINT {
        x: middle.x + half - 5,
        ..middle
    }
}

#[test]
fn the_rows_of_a_list_and_what_is_in_them_have_menus_of_their_own() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let (above, list, records) = with_list(&scene);
    scene.give(scene.column, "Outer");
    scene.show();
    let [first, second, third] = [0, 1, 2].map(|row| records.row(row));
    let owners = [
        (list, "List"),
        (first.row, "Row"),
        (first.other, "Button"),
        (second.check, "Checkbox"),
    ];
    for (node, title) in owners {
        scene.give(node, title);
    }
    ui.settle();

    let right_click = |place, expected: &'static [&str]| {
        right_click_at(place);
        scene.expect_menu(expected);
    };
    right_click(scene.place(first.other), &["Button"]);
    right_click(scene.place(first.check), &["Row"]);
    right_click(beside(&scene, first.row), &["Row"]);
    right_click(scene.place(second.check), &["Checkbox"]);
    right_click(scene.place(second.other), &["List"]);
    right_click(beside(&scene, third.row), &["List"]);

    // The keyboard, for what has the focus.
    let keys = [
        (first.other, "Button"),
        (first.check, "Row"),
        (third.other, "List"),
        (list, "List"),
    ];
    for (node, expected) in keys {
        ui.app.perform(node, &Action::Focus).unwrap();
        ui.settle();
        press(&[VK_SHIFT], VK_F10);
        scene.with_menu(move |user| {
            user.wait_open(1);
            assert_eq!(user.menu().texts(), [expected]);
            user.press_for(VK_ESCAPE, || user.is_over());
        });
        assert!(ui.is_focused(node), "{expected}");
    }

    // A row that the List has scrolled past is not where its place says.
    scene.focus_input();
    ui.app
        .perform(list, &Action::ScrollToKey("5".to_owned()))
        .unwrap();
    ui.settle();
    assert!(ui.app.kind(first.row).is_ok(), "it is gone");
    let place = scene.place(above);
    let hidden = scene.place(first.row);
    assert!((hidden.y - place.y).abs() < 20, "{hidden:?} {place:?}");
    right_click(place, &["Outer"]);
    assert_eq!(ui.take_events(), []);
}

#[test]
fn a_menu_goes_with_its_row() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let (_, list, records) = with_list(&scene);
    scene.give(list, "List");
    scene.show();
    scene.focus_input();

    // Scrolled away, and the records gone.
    type Leave = fn(&Application, NodeId);
    let ways: [(usize, Leave); 2] = [
        (0, |app, list| {
            let end = Action::ScrollToKey("99".to_owned());
            app.perform(list, &end).unwrap();
        }),
        (99, |app, list| app.reset_records(list, 0).unwrap()),
    ];
    for (number, leave) in ways {
        let row = records.row(number);
        scene.give(row.row, "Row");
        ui.settle();
        scene.right_click(row.check);
        let poster = ui.app.poster();
        scene.with_menu(move |user| {
            user.wait_open(1);
            assert_eq!(user.menu().texts(), ["Row"]);
            change(&poster, move |app| leave(app, list));
            until(|| user.is_over());
        });
        assert!(ui.app.kind(row.row).is_err(), "{number}");
        assert!(ui.is_focused(scene.input), "{number}");
    }
}

#[test]
fn a_menu_stays_with_a_row_that_has_the_focus() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let (_, list, records) = with_list(&scene);
    scene.show();
    let row = records.row(0);
    let (_, item) = scene.give(row.other, "Delete");
    ui.settle();
    ui.app.perform(row.other, &Action::Focus).unwrap();
    ui.settle();
    let poster = ui.app.poster();
    press(&[VK_SHIFT], VK_F10);
    scene.with_menu(move |user| {
        user.wait_open(1);
        change(&poster, move |app| {
            let end = Action::ScrollToKey("99".to_owned());
            app.perform(list, &end).unwrap();
        });
        change(&poster, |_| {});
        assert_eq!(user.open(), 1);
        user.press_for(VK_DOWN, || user.menu().is_marked(0));
        user.press_for(VK_RETURN, || user.is_over());
    });
    assert_eq!(scene.chosen(1), [item]);
    assert!(ui.is_focused(row.other));
}

#[test]
fn a_grid_and_what_is_in_it_have_menus_of_their_own() {
    let scene = Scene::new();
    let ui = &scene.ui;
    ui.length(scene.window, PropertyId::Height, 300.0);
    let grid = scene.add(
        scene.column,
        WidgetKind::Grid,
        &[(PropertyId::Columns, 2.0.into())],
    );
    let [name, value] =
        ["Name", "Value"].map(|text| scene.add(grid, WidgetKind::Label, &[titled(text)]));
    let button = scene.add(grid, WidgetKind::Button, &[titled("Go")]);
    scene.give(scene.column, "Outer");
    let (menu, _) = scene.give(grid, "Grid");
    scene.give(name, "Cell");
    scene.show();

    scene.right_click(name);
    scene.expect_menu(&["Cell"]);
    scene.right_click(value);
    scene.expect_menu(&["Grid"]);
    // The cell after the last one is empty.
    let empty = POINT {
        x: scene.place(value).x,
        y: scene.place(button).y,
    };
    right_click_at(empty);
    scene.expect_menu(&["Grid"]);
    ui.app.perform(button, &Action::Focus).unwrap();
    ui.settle();
    press(&[], VK_APPS);
    scene.with_menu(|user| {
        user.wait_open(1);
        assert_eq!(user.menu().texts(), ["Grid"]);
        user.press_for(VK_ESCAPE, || user.is_over());
    });
    // It goes with the Grid.
    scene.right_click(value);
    let poster = ui.app.poster();
    scene.with_menu(move |user| {
        user.wait_open(1);
        change(&poster, move |app| app.destroy(grid).unwrap());
        until(|| user.is_over());
    });
    assert!(ui.app.kind(menu).is_err());
}

#[test]
fn a_menu_that_waits_for_a_turn_gives_way_to_the_next_one() {
    let scene = Scene::new();
    let ui = &scene.ui;
    ui.length(scene.window, PropertyId::Height, 300.0);
    let table = files(ui, 3).node;
    ui.app.append(scene.column, table).unwrap();
    let [button, second] =
        ["Go", "Other"].map(|title| scene.add(scene.column, WidgetKind::Button, &[titled(title)]));
    scene.give(table, "First");
    scene.give(second, "Second");
    scene.show();
    let list = ui.handle(table);
    let other = ui.handle(second);
    let place = scene.place(second);
    let is_inside = Arc::new(AtomicBool::new(false));
    let inside = Arc::clone(&is_inside);
    ui.app
        .set_handler(button, EventKind::Click, move |_| {
            inside.store(true, Ordering::SeqCst);
            right_click_at(middle_of(list, cell_area(list, 1, 0)));
            pump(|| selected(list) == [1]);
            // Its menu is open before this returns.
            right_click_at(place);
            pump_each(|message| message.message == wm::WM_RBUTTONUP && message.hwnd == other);
            inside.store(false, Ordering::SeqCst);
        })
        .unwrap();
    let poster = ui.app.poster();
    click(ui.handle(button), 1);
    scene.with_menu(move |user| {
        user.wait_open(1);
        assert_eq!(user.menu().texts(), ["Second"]);
        user.press_for(VK_ESCAPE, || user.is_over());
        until(|| !is_inside.load(Ordering::SeqCst));
        // Within the menu that waited, if it opens after the turn.
        change(&poster, |_| {});
        change(&poster, |_| {});
        assert!(user.is_over(), "the one that waited has opened too");
    });
}

/// How often a control has got a key for a menu as it went down, and as it came up.
static KEYS_DOWN: AtomicUsize = AtomicUsize::new(0);
static KEYS_UP: AtomicUsize = AtomicUsize::new(0);

/// Counts what a control gets of the keys for a menu, which it then does not act on. The
/// menu that Windows asks it for after them it does not open: an Edit has one of its own.
unsafe extern "system" fn count_menu_keys(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if message == wm::WM_CONTEXTMENU {
        return LRESULT(0);
    }
    let key = VIRTUAL_KEY(wparam.0 as u16);
    let count = match message {
        wm::WM_KEYDOWN | wm::WM_SYSKEYDOWN => Some(&KEYS_DOWN),
        wm::WM_KEYUP | wm::WM_SYSKEYUP => Some(&KEYS_UP),
        _ => None,
    };
    if let Some(count) = count.filter(|_| [VK_APPS, VK_F10].contains(&key)) {
        count.fetch_add(1, Ordering::SeqCst);
        return LRESULT(0);
    }
    // SAFETY: with what this function was called with.
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}

#[test]
fn what_is_held_of_the_keys_for_a_menu_reaches_a_widget_and_without_shift_a_control() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let host = scene.add(scene.column, WidgetKind::NativeHost, &[]);
    let style = wm::WS_TABSTOP;
    let field = control("Edit", "", style, 100.0, 24.0).unwrap();
    attach(&ui.app, host, field).unwrap();
    // Else Windows takes F10 for the bar.
    ui.app.destroy(scene.file).unwrap();
    scene.show();
    for window in [scene.control(), field] {
        // SAFETY: the function lasts as long as the program.
        unsafe { SetWindowSubclass(window, Some(count_menu_keys), 7, 0) }.unwrap();
    }
    let held = |keys: &[VIRTUAL_KEY], key, what| {
        let down = KEYS_DOWN.load(Ordering::SeqCst);
        let up = KEYS_UP.load(Ordering::SeqCst);
        keys.iter().for_each(|key| hold(*key, 1));
        // One by one: Windows makes one message of repeats that wait together.
        for times in 1..=3 {
            hold(key, 1);
            ui.wait_for(&format!("{what}, press {times}"), || {
                KEYS_DOWN.load(Ordering::SeqCst) == down + times
            });
        }
        release(key);
        keys.iter().for_each(|key| release(*key));
        ui.wait_for(&format!("{what}, release"), || {
            KEYS_UP.load(Ordering::SeqCst) > up
        });
    };
    scene.focus_input();
    held(&[], VK_F10, "F10 without Shift");
    ui.app.perform(host, &Action::Focus).unwrap();
    ui.settle();
    held(&[], VK_APPS, "the menu key");
    held(&[VK_SHIFT], VK_F10, "Shift+F10");
}

/// The tabs and the page belong to the Tabs. What is on a page that is not shown has the
/// same place as what is on the other, and opens nothing.
#[test]
fn the_menu_of_tabs_opens_on_a_tab_and_on_the_page_that_is_shown() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let (node, pages) = tabs(ui, &["One", "Two"]);
    ui.app.append(scene.column, node).unwrap();
    scene.give(node, "Close");
    scene.give(pages[1].label, "Second");
    scene.show();
    right_click_at(middle_of_tab(ui.handle(node), 1));
    scene.expect_menu(&["Close"]);
    scene.right_click(pages[0].label);
    scene.expect_menu(&["Close"]);
    ui.app.perform(node, &Action::Focus).unwrap();
    ui.settle();
    press(&[], VK_APPS);
    scene.expect_menu(&["Close"]);
    assert!(ui.is_focused(node));
    ui.set(node, PropertyId::Value, "Two");
    ui.settle();
    scene.right_click(pages[1].label);
    scene.expect_menu(&["Second"]);
    assert_eq!(ui.take_events(), []);
}

/// What the page cuts off is beside the Tabs, where nobody sees it.
#[test]
fn what_a_page_cuts_off_opens_no_menu_beside_the_tabs() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let (node, pages) = tabs(ui, &["One"]);
    ui.app.append(scene.column, node).unwrap();
    ui.length(node, PropertyId::Width, 60.0);
    ui.length(pages[0].input, PropertyId::Width, 300.0);
    scene.give(scene.column, "Column");
    scene.give(pages[0].label, "Label");
    scene.show();
    ui.length(pages[0].label, PropertyId::Width, 300.0);
    ui.settle();
    let place = outer(ui.handle(pages[0].label));
    let edge = outer(ui.handle(node)).right;
    assert!(place.right > edge + 20, "{place:?} up to {edge}");
    let y = (place.top + place.bottom) / 2;
    right_click_at(POINT { x: edge + 10, y });
    scene.expect_menu(&["Column"]);
    right_click_at(POINT { x: edge - 20, y });
    scene.expect_menu(&["Label"]);
}

#[test]
fn neither_a_context_menu_nor_the_bar_opens_behind_a_dialog_for_files() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let button = scene.add(scene.column, WidgetKind::Button, &[titled("Go")]);
    scene.give(button, "Inner");
    scene.item(scene.file, &[titled("Save")]);
    scene.show();
    let node = ui.app.create(WidgetKind::OpenDialog).unwrap();
    ui.listen(node, EventKind::Cancel);
    handled(ui.app.open(node, scene.window));
    let mut dialog = HWND::default();
    // Windows puts it in front and gives its field the keyboard before it has read the
    // folder, and uses an Escape for nothing while it reads. It shows the dialog after.
    ui.wait_for("the dialog of Windows is ready", || {
        // SAFETY: takes nothing, and then a handle.
        let is_shown = unsafe {
            dialog = wm::GetForegroundWindow();
            wm::IsWindowVisible(dialog).as_bool()
        };
        dialog != scene.handle() && is_shown && has_the_keyboard_in_a_field(dialog)
    });
    // The user moves it out of the way of what is in the Window.
    let below = outer(scene.handle()).bottom + 10;
    let flags = wm::SWP_NOSIZE | wm::SWP_NOZORDER;
    // SAFETY: takes a handle and numbers.
    unsafe { wm::SetWindowPos(dialog, None, 0, below, 0, 0, flags) }.unwrap();
    let bar = scene.bar().middle(Some(scene.handle()), 0);
    scene.expect_no_menu(|| {
        right_click_at(scene.place(button));
        click_at(bar);
        // It arrives after the clicks, in the dialog.
        press(&[], VK_ESCAPE);
        assert_eq!(ui.events(1), [(node, EventKind::Cancel, None)]);
    });
    scene.show();
    scene.right_click(button);
    scene.expect_menu(&["Inner"]);
    click_at(bar);
    scene.with_menu(|user| {
        user.wait_open(1);
        user.press_for(VK_ESCAPE, || user.open() == 0);
        user.press_for(VK_ESCAPE, || user.is_over());
    });
}

fn has_the_keyboard_in_a_field(window: HWND) -> bool {
    let mut info = wm::GUITHREADINFO {
        cbSize: size_of::<wm::GUITHREADINFO>() as u32,
        ..Default::default()
    };
    let mut class = [0; 80];
    // SAFETY: take handles, valid or not, and places for the answers, one of which says how
    // large it is.
    let length = unsafe {
        let thread = wm::GetWindowThreadProcessId(window, None);
        let _ = wm::GetGUIThreadInfo(thread, &mut info);
        wm::GetClassNameW(info.hwndFocus, &mut class)
    };
    String::from_utf16_lossy(&class[..length as usize]).eq_ignore_ascii_case("edit")
}

/// A step does not return while a menu is open, but turns run, with what was posted.
#[test]
fn a_step_returns_once_the_menu_has_closed() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let button = scene.add(scene.column, WidgetKind::Button, &[titled("Go")]);
    scene.give(button, "One");
    scene.show();

    let (own, window) = (thread(), scene.handle().0 as isize);
    let poster = ui.app.poster();
    let user = std::thread::spawn(move || {
        // Else the test would not end.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            until(|| is_in_menu(own));
            for _ in 0..2 {
                change(&poster, |_| {});
                assert!(is_in_menu(own));
            }
        }));
        post(HWND(window as *mut _), wm::WM_CANCELMODE, 0, 0);
        result.unwrap_or_else(|panic| std::panic::resume_unwind(panic));
    });
    scene.right_click(button);
    let mut steps_in_menu = 0;
    while !user.is_finished() || is_in_menu(own) {
        let wait = Some(Duration::from_millis(20));
        assert!(nativane_win32::step_application(&ui.app, &ui.win32, wait).unwrap());
        steps_in_menu += usize::from(is_in_menu(own));
    }
    user.join().unwrap();
    assert_eq!(steps_in_menu, 0);
    // It goes on as before.
    ui.set(button, PropertyId::Text, "Goes on");
    ui.settle();
}
