//! Section 7 of the architecture document: what a control may do with the press of an agent
//! instead of waiting for what comes next. Each has a loop of its own, or ends one of Windows
//! only with the release.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use nativane_core::{ActionError, EventKind, HostInput, Inputting, PointerButton};
use nativane_win32::control;
use nativane_win32::windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use nativane_win32::windows::Win32::Graphics::Gdi::ClientToScreen;
use nativane_win32::windows::Win32::UI::Controls::{
    LVIF_TEXT, LVITEMW, LVM_INSERTITEMW, LVS_LIST, TVIF_TEXT, TVINSERTSTRUCTW, TVM_INSERTITEMW,
};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    DragDetect, GetCapture, ReleaseCapture, SetCapture, VK_ESCAPE, VK_F24, VK_SHIFT,
};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::windows::Win32::UI::WindowsAndMessaging::{WINDOW_STYLE, WS_TABSTOP};
use nativane_win32::windows::core::{PWSTR, w};

use crate::common::host_input::*;
use crate::host_person::handle_for;
use crate::support::{outer, post, send, thread};
use crate::user;

/// Somebody who finds the application hanging after a while: clicks and presses Escape, until
/// this is dropped. Without that a test that fails would never end.
struct Helper {
    end: Sender<()>,
    thread: JoinHandle<bool>,
}

impl Helper {
    fn new() -> Helper {
        /// Longer than any input here takes.
        const PATIENCE: Duration = Duration::from_secs(8);
        let ours = thread();
        let (end, ended) = channel();
        let thread = std::thread::spawn(move || {
            let mut is_needed = false;
            let mut patience = PATIENCE;
            while ended.recv_timeout(patience) == Err(RecvTimeoutError::Timeout) {
                is_needed = true;
                patience = Duration::from_millis(100);
                let mut info = wm::GUITHREADINFO {
                    cbSize: size_of::<wm::GUITHREADINFO>() as u32,
                    ..Default::default()
                };
                // SAFETY: takes a number, and a place for the answer that says how large it is.
                unsafe { wm::GetGUIThreadInfo(ours, &mut info) }.unwrap();
                for window in [info.hwndCapture, info.hwndFocus] {
                    for (message, key) in [
                        (wm::WM_LBUTTONUP, 0),
                        (wm::WM_KEYDOWN, VK_ESCAPE.0),
                        (wm::WM_KEYUP, VK_ESCAPE.0),
                    ] {
                        let key = WPARAM(key.into());
                        // SAFETY: the message has no pointers. The queue may be full.
                        let _ = unsafe { wm::PostMessageW(Some(window), message, key, LPARAM(0)) };
                    }
                }
            }
            is_needed
        });
        Helper { end, thread }
    }

    /// Whether it was needed.
    fn end(self) -> bool {
        self.end.send(()).unwrap();
        self.thread.join().unwrap()
    }
}

/// What has come of it, and that the application was not left hanging.
#[track_caller]
fn unaided(form: &Form, what: &str, input: &HostInput) -> Result<(), ActionError> {
    let helper = Helper::new();
    let result = form.input(input);
    let is_needed = helper.end();
    println!("{what}: {result:?} {:?}", form.logger.log.borrow());
    assert!(!is_needed, "{what}: {input:?} hangs");
    // SAFETY: takes nothing.
    assert!(unsafe { GetCapture() }.is_invalid(), "{what}");
    result
}

fn count(log: &[String], start: &str) -> usize {
    log.iter().filter(|line| line.starts_with(start)).count()
}

/// How a program draws the title of its window itself: the press goes on to that, and Windows
/// has it follow the real pointer until a button is released.
#[test]
fn a_control_that_moves_its_window_lets_go_of_it() {
    let form = Form::new();
    user::bring_to_front(&form.ui, form.window);
    let root = form.ui.handle(form.window);
    let (place, before) = (outer(root), keyboard());
    let click = press(10.0, 10.0);
    let way = drag(&[(10.0, 10.0), (50.0, 10.0), (90.0, 10.0)]);
    // By the title, also with a message that the control posts to itself first, by a corner,
    // and once the pointer has gone some way.
    let (title, size) = ((wm::WM_NCLBUTTONDOWN, 2), (wm::WM_SYSCOMMAND, 0xf008));
    for (name, input, begins, (message, what), given) in [
        ("title", &click, wm::WM_LBUTTONDOWN, title, "1 of 1 click"),
        ("posted", &click, wm::WM_LBUTTONDOWN, title, "1 of 1 click"),
        ("size", &click, wm::WM_LBUTTONDOWN, size, "1 of 1 click"),
        ("dragged", &way, wm::WM_LBUTTONDOWN, title, "1 of 3 places"),
        ("later", &way, wm::WM_MOUSEMOVE, title, "2 of 3 places"),
    ] {
        form.ui.settle();
        form.logger.take();
        user::move_the_pointer_away();
        form.logger.act(move |control, told, held, at| {
            if name == "posted" && told == message {
                // The person has typed meanwhile, and the key is still in the queue.
                return Some(send(root, message, held.0, at.0));
            }
            (told == begins && held.0 & 1 != 0).then(|| {
                // The person moves the mouse meanwhile, and types.
                user::move_pointer(place.right + 40, place.bottom + 30);
                user::press(&[], VK_F24);
                // SAFETY: takes nothing.
                let _ = unsafe { ReleaseCapture() };
                let at = (place.top as isize + 5) << 16 | (place.left as isize + 20);
                match name {
                    "posted" => post(control, message, what, at),
                    _ => drop(send(root, message, what, at)),
                }
                0
            })
        });
        let why = unaided(&form, name, input).unwrap_err().to_string();
        assert!(why.starts_with(&format!("after {given}")), "{name}: {why}");
        assert!(why.contains("moves or sizes"), "{name}: {why}");
        form.ui.settle();
        assert_eq!(outer(root), place, "{name}");
        assert_eq!(keyboard(), before, "{name}");
        form.logger.act(|_, _, _, _| None);
        assert_eq!(form.input(&press(20.0, 10.0)), Ok(()), "{name}");
    }
    user::click(form.ui.handle(form.after), 1);
    assert_eq!(form.ui.events(1), [(form.after, EventKind::Click, None)]);
}

/// A control opens a window of its own with the press, and that takes the pointer, as the
/// list of a combo box does. A user releases the button over that.
#[test]
fn a_window_that_takes_the_pointer_gets_the_release() {
    let form = Form::new();
    let place = outer(form.logger.window);
    let root = form.ui.handle(form.window);
    let popup = Logger::popup(root, (place.left, place.bottom + 200), (80, 40));
    let window = popup.window;
    form.logger.act(move |_, message, _, _| {
        (message == wm::WM_LBUTTONDOWN).then(|| {
            // SAFETY: takes handles.
            unsafe {
                let _ = wm::ShowWindow(window, wm::SW_SHOWNA);
                SetCapture(window);
            }
            0
        })
    });
    assert_eq!(unaided(&form, "popup", &press(30.0, 12.0)), Ok(()));
    let log = popup.take();
    assert_eq!(count(&log, "left up"), 1, "{log:?}");
    assert!(!form.logger.has("left up"), "{:?}", form.logger.take());
    // The rest of a drag is not for that window, but the release is.
    let way = drag(&[(30.0, 12.0), (40.0, 12.0)]);
    let result = unaided(&form, "popup", &way);
    assert!(matches!(
        result,
        Err(ActionError::Partly { given, .. }) if given.done == 1
    ));
    let log = popup.take();
    assert_eq!(count(&log, "left up"), 1, "{log:?}");
    assert_eq!(count(&log, "move"), 0, "{log:?}");
    // SAFETY: takes a handle.
    unsafe { wm::DestroyWindow(window) }.unwrap();
}

/// Takes a message that this lets through, as the loop of a control does.
type Take = fn(&mut wm::MSG, HWND);

/// Many controls wait for the release in a loop that takes only the messages that they want,
/// and so nothing that the backend has asked for.
#[test]
fn a_loop_that_takes_only_some_messages_gets_all_of_them() {
    let window: Take = |message, window| {
        // SAFETY: the message is there for the call to write into.
        let _ = unsafe { wm::GetMessageW(message, Some(window), 0, 0) };
    };
    let mouse: Take = |message, _| {
        let (first, last) = (wm::WM_MOUSEFIRST, wm::WM_MOUSELAST);
        // SAFETY: as above.
        let _ = unsafe { wm::GetMessageW(message, None, first, last) };
    };
    fn peek(message: &mut wm::MSG, window: HWND, how: wm::PEEK_MESSAGE_REMOVE_TYPE) {
        // SAFETY: as above.
        while !unsafe { wm::PeekMessageW(message, Some(window), 0, 0, how) }.as_bool() {
            std::thread::yield_now();
        }
    }
    let yielding: Take = |message, window| peek(message, window, wm::PM_REMOVE | wm::PM_NOYIELD);
    let some: Take = |message, window| {
        let kinds = wm::PM_QS_INPUT | wm::PM_QS_POSTMESSAGE;
        peek(message, window, wm::PM_REMOVE | kinds);
    };
    for (name, take) in [
        ("window", window),
        ("mouse", mouse),
        ("no yield", yielding),
        ("some", some),
    ] {
        let form = Form::new();
        let before = keyboard();
        form.logger.act(move |window, message, _, _| {
            (message == wm::WM_LBUTTONDOWN).then(|| {
                // SAFETY: takes a handle.
                unsafe { SetCapture(window) };
                let mut next = wm::MSG::default();
                while next.message != wm::WM_LBUTTONUP {
                    take(&mut next, window);
                    // SAFETY: the message is there until the call returns.
                    unsafe { wm::DispatchMessageW(&next) };
                }
                0
            })
        });
        let with = press_with(30.0, 12.0, PointerButton::Primary, "Ctrl");
        assert_eq!(unaided(&form, name, &with), Ok(()), "{name}");
        let log = form.logger.take();
        assert!(
            log.contains(&"left up 8 c001e Ctrl+LCtrl".into()),
            "{log:?}"
        );
        let way = drag(&[(10.0, 12.0), (50.0, 20.0), (60.0, 75.0)]);
        assert_eq!(unaided(&form, name, &way), Ok(()), "{name}");
        let log = form.logger.take();
        for line in [
            "left down 1 c000a Left",
            "move 1 140032 Left",
            "move 1 4b003c Left",
            "left up 0 4b003c",
        ] {
            assert!(log.iter().any(|heard| heard == line), "{line}: {log:?}");
        }
        assert_eq!(keyboard(), before, "{name}");
        // And the loop of the program goes on as before.
        form.logger.act(|_, _, _, _| None);
        assert_eq!(unaided(&form, name, &press(30.0, 12.0)), Ok(()));
    }
}

/// The person has clicked in the application, and the loop of the control leaves in the queue
/// what they have done since: a key, or the release of the button. They hold nothing, so the
/// control gets its release all the same.
#[test]
fn what_the_person_has_let_go_of_holds_nothing_up() {
    let form = Form::new();
    let _up = user::ButtonUp;
    let place = outer(form.logger.window);
    let root = form.ui.handle(form.window);
    let theirs = Logger::popup(root, (place.left, place.bottom + 200), (80, 40));
    let window = theirs.window;
    // It leaves the pointer and the focus alone.
    theirs.act(|_, message, _, _| {
        let presses = [wm::WM_LBUTTONDOWN, wm::WM_RBUTTONDOWN, wm::WM_RBUTTONUP];
        presses.contains(&message).then_some(0)
    });
    // SAFETY: takes a handle.
    let _ = unsafe { wm::ShowWindow(window, wm::SW_SHOWNA) };
    user::bring_to_front(&form.ui, form.window);
    for what in ["key", "button"] {
        form.logger.act(|_, _, _, _| None);
        // Gives it the focus.
        assert_eq!(form.input(&press(20.0, 10.0)), Ok(()), "{what}");
        form.logger.take();
        theirs.take();
        let log = Rc::clone(&theirs.log);
        form.logger.act(move |control, message, _, _| {
            (message == wm::WM_LBUTTONDOWN).then(|| {
                let has = |start: &str| log.borrow().iter().any(|line| line.starts_with(start));
                let (only, first, last) = if what == "key" {
                    user::right_click_at(user::middle(window));
                    handle_for(window, || has("right up"));
                    user::press(&[], VK_F24);
                    (None, wm::WM_MOUSEFIRST, wm::WM_MOUSELAST)
                } else {
                    user::press_at(user::middle(window));
                    handle_for(window, || has("left down"));
                    user::press_button(false);
                    user::wait_until("the release arrives", user::is_a_button_waiting);
                    (Some(control), 0, 0)
                };
                let mut next = wm::MSG::default();
                while next.message != wm::WM_LBUTTONUP {
                    // SAFETY: the message is there for the call to write into, and then until
                    // the second one returns.
                    unsafe {
                        let _ = wm::GetMessageW(&mut next, only, first, last);
                        wm::DispatchMessageW(&next);
                    }
                }
                0
            })
        });
        assert_eq!(unaided(&form, what, &press(10.0, 10.0)), Ok(()), "{what}");
        let log = form.logger.take();
        assert_eq!(count(&log, "left up"), 1, "{what}: {log:?}");
        form.ui.settle();
    }
    // SAFETY: takes a handle.
    unsafe { wm::DestroyWindow(window) }.unwrap();
}

/// What the actions make is posted, and a loop may ask for real input alone. Nothing ends that
/// but the person, but who has asked hears of it.
#[test]
fn a_loop_that_takes_only_real_input_gives_an_error() {
    let form = Form::new();
    let begun: Rc<RefCell<Option<Inputting>>> = Rc::default();
    let answer = Rc::clone(&begun);
    let has_answer = move || {
        let answer = answer.borrow();
        answer
            .as_ref()
            .is_some_and(|begun| begun.result().is_some())
    };
    form.logger.act(move |window, message, _, _| {
        (message == wm::WM_LBUTTONDOWN).then(|| {
            // SAFETY: takes a handle.
            unsafe { SetCapture(window) };
            let since = Instant::now();
            while !has_answer() && since.elapsed() < Duration::from_secs(8) {
                let mut next = wm::MSG::default();
                let how = wm::PM_REMOVE | wm::PM_QS_INPUT;
                // SAFETY: the message is there for the call to write into.
                let _ = unsafe { wm::PeekMessageW(&mut next, Some(window), 0, 0, how) };
                std::thread::yield_now();
            }
            0
        })
    });
    let input = form.begin(&press(10.0, 10.0)).unwrap();
    begun.replace(Some(input.clone()));
    form.ui.wait_for("the answer", || input.result().is_some());
    let why = input.result().unwrap().unwrap_err().to_string();
    assert!(why.contains("has not got the release"), "{why}");
    // It is still on its way.
    form.ui
        .wait_for("the release", || form.logger.has("left up"));
    form.ui.settle();
    assert_eq!(count(&form.logger.take(), "left up"), 1);
}

/// A control that is told of a shortcut waits for the release of its key.
#[test]
fn a_loop_that_takes_only_keys_gets_the_release() {
    let form = Form::new();
    form.input(&press(1.0, 1.0)).unwrap();
    form.logger.take();
    form.logger.act(move |window, message, key, _| {
        let is_other = [VK_SHIFT.0, VK_ESCAPE.0].map(usize::from).contains(&key.0);
        (message == wm::WM_KEYDOWN && !is_other).then(|| {
            let mut next = wm::MSG::default();
            while next.message != wm::WM_KEYUP {
                let (first, last) = (wm::WM_KEYFIRST, wm::WM_KEYLAST);
                // SAFETY: the message is there for the call to write into, and then until the
                // second one returns.
                unsafe {
                    let _ = wm::GetMessageW(&mut next, Some(window), first, last);
                    wm::DispatchMessageW(&next);
                }
            }
            0
        })
    });
    let helper = Helper::new();
    let result = form.input(&keys(&["F5", "Shift+F6"]));
    assert!(!helper.end(), "it hangs");
    assert_eq!(result, Ok(()));
    let log = form.logger.take();
    assert_eq!(
        (count(&log, "key down"), count(&log, "key up")),
        (3, 3),
        "{log:?}"
    );
}

/// Windows has a loop that waits for a drag to begin. It looks at the real button, which is up,
/// so it takes each press for a drag and ends, wherever the real pointer is.
#[test]
fn a_control_that_waits_for_a_drag_gets_the_release() {
    let form = Form::new();
    user::bring_to_front(&form.ui, form.window);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let noted = Rc::clone(&seen);
    form.logger.act(move |window, message, _, place| {
        (message == wm::WM_LBUTTONDOWN).then(|| {
            let mut at = POINT {
                x: (place.0 & 0xffff) as i32,
                y: (place.0 >> 16) as i32,
            };
            // SAFETY: takes a handle and a point.
            let is_drag = unsafe {
                let _ = ClientToScreen(window, &mut at);
                DragDetect(window, at)
            };
            noted.borrow_mut().push(is_drag.as_bool());
            0
        })
    });
    let way = drag(&[(10.0, 10.0), (50.0, 10.0), (60.0, 10.0)]);
    for is_there in [false, true] {
        if is_there {
            let place = outer(form.logger.window);
            user::move_pointer(place.left + 10, place.top + 10);
        }
        form.ui.settle();
        for (input, x) in [(press(10.0, 10.0), 10), (way.clone(), 60)] {
            form.logger.take();
            let what = format!("there {is_there}");
            assert_eq!(unaided(&form, &what, &input), Ok(()));
            let log = form.logger.take();
            assert_eq!(
                log.last(),
                Some(&format!("left up 0 a00{x:02x}")),
                "{what}: {log:?}"
            );
        }
    }
    assert_eq!(*seen.borrow(), [true; 4]);
}

/// Lists and trees of Windows wait for a drag to begin in a loop of their own.
#[test]
fn a_list_and_a_tree_of_windows_are_clicked() {
    let form = Form::new();
    let mut text: Vec<u16> = "An entry\0".encode_utf16().collect();
    let text = PWSTR(text.as_mut_ptr());
    let style = |style: u32| WS_TABSTOP | WINDOW_STYLE(style);
    let list = control("SysListView32", "", style(LVS_LIST), 200.0, 60.0).unwrap();
    let item = LVITEMW {
        mask: LVIF_TEXT,
        pszText: text,
        ..Default::default()
    };
    assert_eq!(
        send(list, LVM_INSERTITEMW, 0, (&raw const item) as isize),
        0
    );
    let tree = control("SysTreeView32", "", style(0), 200.0, 60.0).unwrap();
    let mut entry = TVINSERTSTRUCTW::default();
    entry.Anonymous.item.mask = TVIF_TEXT;
    entry.Anonymous.item.pszText = text;
    assert_ne!(
        send(tree, TVM_INSERTITEMW, 0, (&raw const entry) as isize),
        0
    );
    let options = control("ListBox", "", style(0), 200.0, 60.0).unwrap();
    send(options, wm::LB_ADDSTRING, 0, w!("An option").0 as isize);
    for (name, window) in [("list", list), ("tree", tree), ("options", options)] {
        form.attach(window);
        for input in [
            press(20.0, 8.0),
            press_with(20.0, 8.0, PointerButton::Secondary, ""),
            double(20.0, 8.0),
            drag(&[(20.0, 8.0), (60.0, 30.0), (90.0, 40.0)]),
        ] {
            assert_eq!(unaided(&form, name, &input), Ok(()), "{input:?}");
        }
    }
    assert_eq!(send(options, wm::LB_GETCURSEL, 0, 0), 0);
}

/// A handler that only takes its time is no loop: what comes next waits for it, and in order.
#[test]
fn a_handler_that_takes_long_is_waited_for() {
    let form = Form::new();
    let is_done = Rc::new(Cell::new(false));
    let done = Rc::clone(&is_done);
    form.logger.act(move |_, message, _, _| {
        if message == wm::WM_LBUTTONDOWN && !done.replace(true) {
            let begun = Instant::now();
            while begun.elapsed() < Duration::from_millis(1500) {
                std::hint::spin_loop();
            }
        }
        None
    });
    let way = drag(&[(10.0, 12.0), (50.0, 20.0), (60.0, 30.0)]);
    assert_eq!(unaided(&form, "slow", &way), Ok(()));
    let log = form.logger.take();
    let heard: Vec<_> = log.iter().map(String::as_str).collect();
    let expected = [
        "left down 1 c000a Left",
        "move 1 140032 Left",
        "move 1 1e003c Left",
        "left up 0 1e003c",
    ];
    let heard: Vec<_> = heard
        .into_iter()
        .filter(|line| expected.contains(line))
        .collect();
    assert_eq!(heard, expected, "{log:?}");
}
