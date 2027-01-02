//! Section 3 of docs/proposals/host-input.md: nothing of what the person does in the application
//! ends or changes because an agent uses a widget of it. Here the person begins something between
//! two steps of a drag, as the widget gets the press. The widget does not take the pointer, so
//! what the person presses gets it.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nativane_core::{EventKind, PropertyId, WidgetKind};
use nativane_win32::attach;
use nativane_win32::windows::Win32::Foundation::{HWND, POINT, RECT};
use nativane_win32::windows::Win32::System::Com::IDataObject;
use nativane_win32::windows::Win32::System::Ole::{
    DROPEFFECT_COPY, DROPEFFECT_NONE, DoDragDrop, IDropSource, OleInitialize, OleUninitialize,
};
use nativane_win32::windows::Win32::UI::Controls::TBM_GETTHUMBRECT;
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, VK_ESCAPE, VK_F6, VK_RETURN, VK_RIGHT,
};
use nativane_win32::windows::Win32::UI::Shell::SHCreateDataObject;
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;

use crate::common::host_input::*;
use crate::common::select::{is_open, select};
use crate::host_input::{Heard, Source};
use crate::support::{is_dragging, is_in_menu, outer, selection, send, thread};
use crate::user;

/// Where a Slider is. Not in the crate `windows`.
const TBM_GETPOS: u32 = wm::WM_USER;
/// Longer than the agent waits for the person, also in a loop in which it looks only now and then.
const LONGER: Duration = Duration::from_millis(2500);

impl Form {
    /// What the person does as the widget gets the press. That leaves the pointer alone.
    fn meanwhile(&self, act: impl Fn() + 'static) {
        self.logger.take();
        self.logger.act(move |_, message, _, _| match message {
            wm::WM_LBUTTONDOWN => {
                act();
                Some(0)
            }
            wm::WM_LBUTTONUP => Some(0),
            _ => None,
        });
    }

    /// The agent drags over three places, and the widget gets the press and its release, once.
    #[track_caller]
    fn refused(&self, what: &str, reason: &str) {
        let result = self.input(&drag(&[(10.0, 10.0), (50.0, 10.0), (90.0, 10.0)]));
        let log = self.logger.take();
        println!("{what}: {result:?} {log:?}");
        let why = result.unwrap_err().to_string();
        assert!(why.starts_with("after 1 of 3 places"), "{what}: {why}");
        assert!(why.contains(reason), "{what}: {why}");
        let count = |start: &str| log.iter().filter(|line| line.starts_with(start)).count();
        let heard = (count("left down"), count("left up"));
        assert_eq!(heard, (1, 1), "{what}: {log:?}");
    }
}

/// Has a window handle what comes for it alone, until this is so.
fn handle_for(window: HWND, is_so: impl Fn() -> bool) {
    let since = Instant::now();
    while !is_so() && since.elapsed() < Duration::from_secs(10) {
        let mut message = wm::MSG::default();
        // SAFETY: the message is there for the call to write into.
        unsafe {
            if wm::PeekMessageW(&mut message, Some(window), 0, 0, wm::PM_REMOVE).as_bool() {
                wm::DispatchMessageW(&message);
            }
        }
    }
}

/// Where the middle of the thumb of a Slider is in it.
fn thumb(control: HWND) -> i32 {
    let mut area = RECT::default();
    send(control, TBM_GETTHUMBRECT, 0, &raw mut area as isize);
    (area.left + area.right) / 2
}

#[test]
fn what_the_person_holds_stays_theirs() {
    const HOLDS: &str = "the person at the computer holds";
    let form = Form::new();
    let _up = user::ButtonUp;
    let slider = form.ui.node(WidgetKind::Slider, &[]);
    let value = [(PropertyId::Value, "Some words".into())];
    let input = form.ui.node(WidgetKind::TextInput, &value);
    let button = form.ui.text(WidgetKind::Button, "Theirs");
    form.ui.listen(slider, EventKind::Change);
    form.ui.listen(button, EventKind::Click);
    for node in [slider, input, button] {
        form.ui.length(node, PropertyId::Width, 200.0);
    }
    let (window, _) = form.ui.window(&[slider, input, button]);
    form.ui.settle();
    user::bring_to_front(&form.ui, window);
    for (name, node) in [("slider", slider), ("text", input), ("button", button)] {
        let control = form.ui.handle(node);
        let place = outer(control);
        let y = (place.top + place.bottom) / 2;
        // The thumb of a Slider is there, and the text begins.
        let start = place.left + if name == "slider" { thumb(control) } else { 8 };
        form.meanwhile(move || user::press_at(POINT { x: start, y }));
        form.refused(name, HOLDS);
        // SAFETY: takes nothing.
        assert_eq!(unsafe { GetCapture() }, control, "{name}");
        user::move_pointer(place.right - 8, y);
        form.ui.wait_for("the movement", || match name {
            "slider" => send(control, TBM_GETPOS, 0, 0) > 0,
            "text" => selection(control) == (0, 10),
            _ => true,
        });
        user::press_button(false);
        // SAFETY: as above.
        let is_free = || unsafe { GetCapture() }.is_invalid();
        form.ui.wait_for("the button is up", is_free);
        form.ui.settle();
        let events = form.ui.take_events();
        let last = events.last().map(|(node, kind, _)| (*node, *kind));
        match name {
            "slider" => assert_eq!(last, Some((slider, EventKind::Change)), "{events:?}"),
            "text" => assert_eq!(selection(control), (0, 10)),
            _ => assert_eq!(events, [(button, EventKind::Click, None)]),
        }
    }
}

/// A list that is open has the pointer while nobody holds anything.
#[test]
fn a_list_that_the_person_opens_stays_open() {
    let form = Form::new();
    let _up = user::ButtonUp;
    let node = select(&form.ui, &["One", "Two"], "One");
    let (window, _) = form.ui.window(&[node]);
    form.ui.settle();
    user::bring_to_front(&form.ui, window);
    let combo = form.ui.handle(node);
    form.meanwhile(move || {
        user::click(combo, 1);
        handle_for(combo, || send(combo, wm::CB_GETDROPPEDSTATE, 0, 0) != 0);
    });
    form.refused("list", "a menu or a list is open");
    form.ui.settle();
    assert!(is_open(&form.ui, node));
    send(combo, wm::CB_SHOWDROPDOWN, 0, 0);
}

/// Loops that take the release of any button, or the key Escape, for the own one, whatever
/// window it is for: of Windows as a window is moved with the mouse and with the keys, with a
/// menu, with something that is dragged and with a button of a title, and one of a control that
/// wants the mouse alone.
/// The widget gets its release after that.
#[test]
fn a_loop_that_the_person_is_in_goes_on() {
    // SAFETY: undone at the end.
    unsafe { OleInitialize(None) }.unwrap();
    let form = Form::new();
    let _up = user::ButtonUp;
    let host = form.ui.app.create(WidgetKind::NativeHost).unwrap();
    form.ui.length(host, PropertyId::Width, 200.0);
    form.ui.length(host, PropertyId::Height, 60.0);
    let (window, _) = form.ui.window(&[host]);
    let theirs = Logger::new(200.0, 60.0);
    attach(&form.ui.app, host, theirs.window).unwrap();
    form.ui.settle();
    user::bring_to_front(&form.ui, window);
    let (root, control) = (form.ui.handle(window), theirs.window);
    for what in ["title", "keys", "menu", "drag", "mouse", "minimize"] {
        // It has the focus.
        theirs.act(|_, _, _, _| None);
        theirs.take();
        user::click(control, 1);
        form.ui.wait_for("the click", || theirs.has("left up"));
        form.ui.settle();
        let before = outer(root);
        let middle = user::middle(control);
        // Left of its buttons, and on the one that minimizes it.
        let y = before.top + 12;
        let [title, minimize] = [before.left + 50, before.right - 115].map(|x| POINT { x, y });
        let heard = Heard::default();
        let noted = Arc::clone(&heard);
        let note = move |what: &str| noted.lock().unwrap().push(what.into());
        let has_begun = Rc::new(Cell::new(false));
        let begins = Rc::clone(&has_begun);
        let source = Arc::clone(&heard);
        theirs.act(move |_, message, _, _| {
            let is_wanted = match what {
                "keys" | "menu" => message == wm::WM_KEYDOWN,
                // Windows may take it for the second one of a double click.
                _ => [wm::WM_LBUTTONDOWN, wm::WM_LBUTTONDBLCLK].contains(&message),
            };
            if !is_wanted || begins.replace(true) {
                return None;
            }
            match what {
                "keys" => drop(send(root, wm::WM_SYSCOMMAND, wm::SC_MOVE as usize, 0)),
                "menu" => {
                    let space = b' '.into();
                    send(root, wm::WM_SYSCOMMAND, wm::SC_KEYMENU as usize, space);
                }
                "drag" => {
                    let from: IDropSource = Source(Arc::clone(&source)).into();
                    let mut effect = DROPEFFECT_NONE;
                    // SAFETY: the objects live until the call returns.
                    let _ = unsafe {
                        let data: IDataObject =
                            SHCreateDataObject(None, None, None::<&IDataObject>).unwrap();
                        DoDragDrop(&data, &from, DROPEFFECT_COPY, &mut effect)
                    };
                }
                _ => {
                    note("on");
                    let mut next = wm::MSG::default();
                    while next.message != wm::WM_LBUTTONUP {
                        let (first, last) = (wm::WM_MOUSEFIRST, wm::WM_MOUSELAST);
                        // SAFETY: the message is there for the call to write into.
                        let _ = unsafe { wm::GetMessageW(&mut next, None, first, last) };
                    }
                    note("drop");
                }
            }
            Some(0)
        });
        form.meanwhile(move || match what {
            "title" => user::press_at(title),
            "minimize" => user::press_at(minimize),
            "keys" | "menu" => {
                user::press(&[], VK_F6);
                let begun = Rc::clone(&has_begun);
                handle_for(control, move || begun.get());
            }
            _ => user::press_at(middle),
        });
        let person = std::thread::spawn({
            let (heard, ours) = (Arc::clone(&heard), thread());
            move || hold_on(what, ours, &heard, title)
        });
        let reason = match what {
            "keys" => "a window of the application is being moved",
            "menu" => "a menu or a list is open",
            _ => "the person at the computer holds",
        };
        form.refused(what, reason);
        form.ui
            .wait_for("the person is done", || person.is_finished());
        assert!(person.join().unwrap(), "{what} was ended: {heard:?}");
        form.ui.settle();
        if ["title", "keys"].contains(&what) {
            assert!(outer(root).left > before.left, "{what}: it went back");
        }
        // SAFETY: takes a handle.
        let is_minimized = unsafe { wm::IsIconic(root) }.as_bool();
        assert_eq!(is_minimized, what == "minimize", "{what}");
    }
    // SAFETY: as above.
    unsafe { OleUninitialize() };
}

/// What the person does in the loop, on another thread. Returns whether that went on until they
/// have ended it.
fn hold_on(what: &str, ours: u32, heard: &Mutex<Vec<String>>, title: POINT) -> bool {
    let is_on = || match what {
        "title" | "keys" => is_dragging(ours),
        "menu" => is_in_menu(ours),
        // Nothing tells of this one. What comes of it shows whether it has gone on.
        "minimize" => user::is_button_down(),
        _ => {
            let heard = heard.lock().unwrap();
            let has = |what: &str| heard.iter().any(|line| line == what);
            has("on") && !has("cancel") && !has("drop")
        }
    };
    let mut moves = (0..).map(|step| title.x + 20 + step % 2 * 20);
    user::wait_until("the loop has begun", || {
        // Windows waits for a movement after a press on the title.
        if what == "title" && user::is_button_down() {
            user::move_pointer(moves.next().unwrap(), title.y);
        }
        is_on()
    });
    match what {
        "title" => user::move_pointer(title.x + 60, title.y + 40),
        "keys" => (0..3).for_each(|_| user::press(&[], VK_RIGHT)),
        _ => {}
    }
    // With nothing held the agent is refused at once.
    let time = match what {
        "keys" | "menu" => LONGER / 5,
        _ => LONGER,
    };
    let since = Instant::now();
    while is_on() && since.elapsed() < time {
        std::thread::yield_now();
    }
    let is_on_still = is_on();
    match what {
        "keys" => user::press(&[], VK_RETURN),
        "menu" => user::send_until(
            "the menu is closed",
            |_| user::press(&[], VK_ESCAPE),
            || !is_in_menu(ours),
        ),
        _ => user::press_button(false),
    }
    is_on_still
}
