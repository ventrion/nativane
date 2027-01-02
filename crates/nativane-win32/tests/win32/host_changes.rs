//! Section 7 of the architecture document: each event is looked at twice, before it goes into
//! the queue and when it comes out of that. In between, other messages may change who would
//! get it. And the keys of the person, whoever looks at them meanwhile.

use std::cell::Cell;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nativane_core::{ActionError, HostInput, PointerButton};
use nativane_win32::windows::Win32::System::Threading::AttachThreadInput;
use nativane_win32::windows::Win32::UI::Controls::EM_GETPASSWORDCHAR;
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, ReleaseCapture, SetCapture, SetFocus, SetKeyboardState, VK_CAPITAL, VK_F5,
};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::windows::core::w;

use crate::common::host_input::*;
use crate::host_input::{Foreign, field, foreign_field, put_over};
use crate::support::{content, outer, post, thread};

/// What may come between, while an event is on its way.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Change {
    /// Another control of the application lies over the widget.
    Covered,
    /// A window that the widget opens takes the pointer.
    Captured,
    /// Something else gets the focus.
    FocusGone,
    /// What has the focus hides what is typed from now on.
    Password,
    /// The list of a combo box opens.
    List,
}

/// With the first event the widget posts a message to itself, with that another one and so on,
/// and the last of them changes something. With one of these lengths the next event is in the
/// queue by then, after the first look.
#[test]
fn what_changes_on_the_way_is_seen_when_an_event_arrives() {
    use Change::{Captured, Covered, FocusGone, List, Password};
    let (click, turn) = (press(20.0, 12.0), wheel(20.0, 12.0, 3));
    let way = drag(&[(20.0, 12.0), (30.0, 12.0), (40.0, 12.0)]);
    let two = keys(&["Up", "Down"]);
    for (input, trigger, change, name) in [
        (&click, wm::WM_MOUSEMOVE, Covered, "left down"),
        (&way, wm::WM_LBUTTONDOWN, Covered, "move"),
        (&turn, wm::WM_MOUSEWHEEL, Covered, "wheel"),
        (&click, wm::WM_LBUTTONDOWN, Captured, "left up"),
        (&two, wm::WM_KEYDOWN, FocusGone, "key"),
        (&two, wm::WM_KEYDOWN, Password, "key"),
        (&two, wm::WM_KEYDOWN, List, "key"),
    ] {
        for length in 1..=8 {
            let log = heard_with(input, trigger, change, length);
            let after = log.iter().skip_while(|line| *line != "changed");
            let late: Vec<_> = after.filter(|line| line.starts_with(name)).collect();
            let none: [&String; 0] = [];
            assert_eq!(late, none, "{change:?} after {length}: {log:?}");
        }
    }
}

/// What the widget hears, and "changed" where that has happened.
fn heard_with(input: &HostInput, trigger: u32, change: Change, length: usize) -> Vec<String> {
    let form = Form::new();
    form.ui.app.focus(form.host).unwrap();
    form.ui.settle();
    let (root, place) = (form.ui.handle(form.window), outer(form.logger.window));
    let neighbour = Logger::new(200.0, 60.0);
    put_over(neighbour.window, form.logger.window, root);
    // SAFETY: takes a handle.
    let _ = unsafe { wm::ShowWindow(neighbour.window, wm::SW_HIDE) };
    let popup = Logger::popup(root, (place.left, place.bottom + 200), (40, 40));
    // SAFETY: takes handles and numbers, and the names are static.
    let list = unsafe {
        let (style, extra) = (wm::WS_POPUP, wm::WS_EX_NOACTIVATE);
        let (left, top) = (place.left + 100, place.bottom + 200);
        let (class, name) = (w!("ComboLBox"), w!(""));
        wm::CreateWindowExW(
            extra,
            class,
            name,
            style,
            left,
            top,
            40,
            40,
            Some(root),
            None,
            None,
            None,
        )
    }
    .unwrap();
    let (over, opened, after) = (neighbour.window, popup.window, form.ui.handle(form.after));
    let (has_begun, is_hidden) = (Cell::new(false), Cell::new(false));
    let log = form.logger.log.clone();
    form.logger.act(move |window, message, what, _| {
        if message == trigger && !has_begun.replace(true) {
            post(window, wm::WM_APP, length, 0);
        }
        match message {
            wm::WM_APP if what.0 > 1 => post(window, wm::WM_APP, what.0 - 1, 0),
            wm::WM_APP => {
                log.borrow_mut().push("changed".into());
                // SAFETY: take handles.
                unsafe {
                    match change {
                        Change::Covered => {
                            let _ = wm::ShowWindow(over, wm::SW_SHOWNA);
                        }
                        Change::Captured => {
                            let _ = wm::ShowWindow(opened, wm::SW_SHOWNA);
                            SetCapture(opened);
                        }
                        Change::FocusGone => {
                            let _ = SetFocus(Some(after));
                        }
                        Change::Password => is_hidden.set(true),
                        Change::List => {
                            let _ = wm::ShowWindow(list, wm::SW_SHOWNA);
                        }
                    }
                }
            }
            EM_GETPASSWORDCHAR => return Some(if is_hidden.get() { 0x2a } else { 0 }),
            // Without the pointer, or it would get the rest wherever that is.
            wm::WM_LBUTTONDOWN if change == Change::Covered => {}
            _ => return None,
        }
        Some(0)
    });
    form.logger.take();
    let result = form.input(input);
    let what = format!("{change:?} after {length}: {result:?}");
    form.ui.wait_for(&what, || form.logger.has("changed"));
    form.ui.settle();
    let log = form.logger.take();
    println!("{change:?} {length}: {result:?} {log:?}");
    assert!(!neighbour.has("left") && !neighbour.has("wheel"));
    if change == Change::Captured {
        let ups = log.iter().filter(|line| line.starts_with("left up"));
        let is_released = usize::from(popup.has("left up"));
        assert_eq!(ups.count() + is_released, 1, "{log:?}");
        assert_eq!(result, Ok(()));
    }
    // SAFETY: takes nothing.
    let _ = unsafe { ReleaseCapture() };
    log
}

/// Another window of the application has taken the pointer, such as in the middle of a drag of
/// the person.
#[test]
fn nothing_is_given_while_another_window_has_the_pointer() {
    let form = Form::new();
    let root = form.ui.handle(form.window);
    let other = Logger::popup(root, (0, 0), (20, 20));
    // SAFETY: takes a handle.
    unsafe { SetCapture(other.window) };
    form.ui.settle();
    form.logger.take();
    for input in [press(5.0, 5.0), hover(5.0, 5.0), wheel(5.0, 5.0, 1)] {
        let why = form.refusal(&input);
        assert!(why.contains("has taken the pointer"), "{why}");
    }
    form.assert_silent();
    assert_eq!(other.take(), Vec::<String>::new());
    // SAFETY: take nothing.
    unsafe {
        assert_eq!(GetCapture(), other.window);
        ReleaseCapture().unwrap();
    }
}

#[test]
fn a_minimized_window_gets_nothing() {
    let form = Form::new();
    form.ui.app.focus(form.host).unwrap();
    form.ui.settle();
    let root = form.ui.handle(form.window);
    // SAFETY: takes a handle.
    let _ = unsafe { wm::ShowWindow(root, wm::SW_SHOWMINNOACTIVE) };
    form.ui.settle();
    form.logger.take();
    for input in [press(5.0, 5.0), keys(&["Up"])] {
        let result = form.input(&input);
        let Err(ActionError::Failed(why)) = result else {
            panic!("{input:?}: {result:?}");
        };
        assert!(why.contains("minimized"), "{why}");
    }
    form.assert_silent();
}

/// A handler that takes its time has the turn of the application follow at once.
#[test]
fn a_turn_after_an_event_has_the_keys_of_the_person() {
    let form = Form::new();
    form.input(&press(1.0, 1.0)).unwrap();
    form.ui.settle();
    let before = keyboard();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (noted, poster) = (Arc::clone(&seen), form.ui.app.poster());
    form.logger.act(move |_, message, key, _| {
        if message == wm::WM_KEYDOWN && key.0 == usize::from(VK_F5.0) {
            let noted = Arc::clone(&noted);
            let note = move |_: &_| noted.lock().unwrap().push(keyboard());
            poster.post(note).unwrap();
            // Longer than the loop takes messages without a turn.
            let begun = Instant::now();
            while begun.elapsed() < Duration::from_millis(50) {
                std::hint::spin_loop();
            }
        }
        None
    });
    form.input(&keys(&["Ctrl+Shift+F5"])).unwrap();
    form.ui.settle();
    assert_eq!(*seen.lock().unwrap(), [before]);
}

/// A program may join the input of two threads at any moment. The release goes out all the
/// same, but the other thread does not see keys that nobody holds.
#[test]
fn a_release_leaves_keys_alone_that_another_thread_shares() {
    let form = Form::new();
    let foreign = Foreign::new(&form.ui, || foreign_field(0, wm::WS_POPUP));
    // SAFETY: takes a handle.
    let other = unsafe { wm::GetWindowThreadProcessId(foreign.window, None) };
    let join = move |is_joined: bool| {
        // SAFETY: takes numbers.
        unsafe { AttachThreadInput(thread(), other, is_joined) }.as_bool()
    };
    // Which keys are down. What each has turned on or off differs between two threads, and
    // Windows takes over that of the other.
    let down = || keyboard().map(|key| key & 0x80);
    let before = down();
    form.logger.act(move |_, message, _, _| {
        if message == wm::WM_LBUTTONDOWN {
            assert!(join(true));
        }
        None
    });
    form.logger.take();
    let with = press_with(30.0, 12.0, PointerButton::Primary, "Ctrl");
    assert_eq!(form.input(&with), Ok(()));
    let log = form.logger.take();
    assert!(log.contains(&"left up 8 c001e".into()), "{log:?}");
    assert_eq!(down(), before);
    assert!(join(false));
    assert_eq!(foreign.end(&form.ui), "");
    assert_eq!(down(), before);
}

/// It would make capital letters of small ones.
#[test]
fn a_text_is_the_same_with_caps_lock() {
    let form = Form::new();
    let field = field("", 0);
    form.attach(field);
    form.input(&press(20.0, 10.0)).unwrap();
    let mut keys = keyboard();
    keys[usize::from(VK_CAPITAL.0)] = 1;
    // SAFETY: the array is there until the call returns. Only this thread sees it.
    unsafe { SetKeyboardState(&keys) }.unwrap();
    form.input(&text("aBc")).unwrap();
    assert_eq!(content(field), "aBc");
    // The person still has it on.
    assert_eq!(keyboard(), keys);
}
