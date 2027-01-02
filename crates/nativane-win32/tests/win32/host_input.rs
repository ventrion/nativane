//! Section 7 of the architecture document: the pointer and keys of a user for the widget in a
//! NativeHost, made within the process.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::io::{BufRead, BufReader, Read, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use nativane_core::{
    ActionError, Application, EventKind, HostInput, Inputting, NodeId, PointerButton, PropertyId,
    TurnError, WidgetKind,
};
use nativane_win32::windows::Win32::Foundation::{
    CloseHandle, DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, HWND, POINT,
    POINTL, S_OK, WAIT_OBJECT_0,
};
use nativane_win32::windows::Win32::Graphics::Gdi::{CreateRectRgn, ScreenToClient, SetWindowRgn};
use nativane_win32::windows::Win32::System::Com::IDataObject;
use nativane_win32::windows::Win32::System::Ole::{
    DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, DoDragDrop, IDropSource, IDropSource_Impl,
    IDropTarget, IDropTarget_Impl, OleInitialize, OleUninitialize, RegisterDragDrop,
    RevokeDragDrop,
};
use nativane_win32::windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
use nativane_win32::windows::Win32::System::Threading::{
    AttachThreadInput, CreateThread, THREAD_CREATION_FLAGS, WaitForSingleObject,
};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetCapture, GetFocus, SetFocus, VIRTUAL_KEY, VK_CONTROL, VK_END, VK_F, VK_F24,
    VK_MENU, VK_RIGHT, VK_SHIFT,
};
use nativane_win32::windows::Win32::UI::Shell::SHCreateDataObject;
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::windows::Win32::UI::WindowsAndMessaging::{
    WINDOW_STYLE, WS_BORDER, WS_TABSTOP,
};
use nativane_win32::windows::core::{BOOL, HRESULT, Ref, implement, w};
use nativane_win32::{attach, control};

use crate::common::host_input::*;
use crate::common::layout::rescale;
use crate::files::{Scene, focus_in, front, is_a_thread_there};
use crate::support::{Ui, content, is_in_menu, outer, post, send, thread};
use crate::user;

const RIGHT: PointerButton = PointerButton::Secondary;

fn pointer() -> POINT {
    let mut place = POINT::default();
    // SAFETY: takes a place for the answer.
    unsafe { wm::GetCursorPos(&mut place) }.unwrap();
    place
}

fn focus() -> HWND {
    // SAFETY: takes nothing.
    unsafe { GetFocus() }
}

/// Puts a window of the application into another one, in front of what is there.
pub fn put_into(window: HWND, around: HWND, (x, y): (i32, i32)) {
    // SAFETY: takes handles and numbers.
    unsafe {
        wm::SetParent(window, Some(around)).unwrap();
        wm::SetWindowPos(window, Some(wm::HWND_TOP), x, y, 0, 0, wm::SWP_NOSIZE).unwrap();
    }
}

/// The same right over a window in it, as what the application has beside it may be.
pub fn put_over(window: HWND, below: HWND, around: HWND) {
    let place = outer(below);
    let mut corner = POINT {
        x: place.left,
        y: place.top,
    };
    // SAFETY: takes a handle and a point.
    let _ = unsafe { ScreenToClient(around, &mut corner) };
    put_into(window, around, (corner.x, corner.y));
}

/// What a control hears of a user, who does the same once with the real mouse and keyboard and
/// once by the actions.
struct Both<'a> {
    form: &'a Form,
    scale: i32,
}

impl Both<'_> {
    fn on_screen(&self, (x, y): (i32, i32)) -> (i32, i32) {
        let place = outer(self.form.logger.window);
        (place.left + x * self.scale, place.top + y * self.scale)
    }

    /// Moves the real pointer, and waits until the control has heard of it.
    #[track_caller]
    fn point(&self, (x, y): (i32, i32)) {
        let (left, top) = self.on_screen((x, y));
        let place = (x * self.scale) as u16 as u32 | ((y * self.scale) as u16 as u32) << 16;
        let is_there = || {
            let log = self.form.logger.log.borrow();
            let mut moves = log.iter().filter(|line| line.starts_with("move "));
            moves.any(|line| line.contains(&format!(" {place:x}")))
        };
        let mut moved = Instant::now() - Duration::from_secs(2);
        self.form.ui.wait_for("the pointer", || {
            if moved.elapsed() > Duration::from_secs(1) {
                user::move_pointer(left, top);
                moved = Instant::now();
            }
            is_there()
        });
    }

    #[track_caller]
    fn wait(&self, start: &str) {
        let what = format!("{start}: {:?}", self.form.logger.log.borrow());
        self.form.ui.wait_for(&what, || {
            let log = self.form.logger.log.borrow();
            log.last().is_some_and(|line| line.starts_with(start))
        });
    }

    fn real(&self, act: impl FnOnce()) -> Vec<String> {
        self.form.ui.settle();
        self.form.logger.take();
        act();
        self.form.ui.settle();
        self.form.logger.take()
    }

    #[track_caller]
    fn made(&self, input: &HostInput) -> Vec<String> {
        self.form.logger.take();
        assert_eq!(self.form.input(input), Ok(()));
        self.form.ui.settle();
        self.form.logger.take()
    }

    fn strike(&self, held: &[VIRTUAL_KEY], key: VIRTUAL_KEY) {
        let down = held.iter().map(|key| (*key, false));
        let up = held.iter().rev().map(|key| (*key, true));
        let all = down.chain([(key, false), (key, true)]).chain(up);
        user::strike(&all.collect::<Vec<_>>());
    }
}

/// Once by `SendInput`, and once within the process: the control cannot tell them apart.
fn hears_the_same(dpi: u32) {
    let form = Form::new();
    if dpi != 96 {
        rescale(&form.ui, form.window, dpi);
        form.ui.settle();
    }
    user::bring_to_front(&form.ui, form.window);
    let both = Both {
        form: &form,
        scale: dpi as i32 / 96,
    };
    let ui = &form.ui;
    let count = |start: &str, count: usize| {
        let what = format!("{count} times {start}");
        ui.wait_for(&what, || {
            let log = form.logger.log.borrow();
            log.iter().filter(|line| line.starts_with(start)).count() >= count
        });
    };
    let click = |is_right: bool, name: &str| {
        user::button(is_right, true);
        count(&format!("{name} down"), 1);
        user::button(is_right, false);
        count(&format!("{name} up"), 1);
    };
    both.point((5, 5));
    let moved = both.real(|| both.point((30, 12)));
    let pressed = both.real(|| click(false, "left"));
    let right = both.real(|| {
        click(true, "right");
        count("menu", 1);
    });
    let with_keys = both.real(|| {
        user::strike(&[(VK_CONTROL, false), (VK_SHIFT, false)]);
        count("key down", 2);
        click(false, "left");
        user::strike(&[(VK_SHIFT, true), (VK_CONTROL, true)]);
        count("key up", 2);
    });
    // Not the second click of the one before.
    both.point((60, 40));
    let doubled = both.real(|| {
        click(false, "left");
        user::button(false, true);
        count("left again", 1);
        user::button(false, false);
        count("left up", 2);
    });
    both.point((10, 12));
    let dragged = both.real(|| {
        user::button(false, true);
        count("left down", 1);
        both.point((50, 20));
        // Beyond the edge, over the Button below.
        both.point((60, 75));
        user::button(false, false);
        count("left up", 1);
        count("leave", 1);
    });
    both.point((92, 12));
    let turned = both.real(|| {
        user::turn_wheel();
        count("wheel", 1);
    });
    let typed = both.real(|| {
        both.strike(&[], VK_RIGHT);
        both.strike(&[VK_SHIFT], VK_END);
        both.strike(&[], VIRTUAL_KEY(u16::from(b'A')));
        both.strike(&[VK_SHIFT], VIRTUAL_KEY(u16::from(b'A')));
        both.strike(&[VK_CONTROL], VIRTUAL_KEY(u16::from(b'B')));
        count("key up", 8);
    });
    let with_alt = both.real(|| {
        both.strike(&[VK_MENU], VK_F);
        both.wait("key up 12");
    });
    let others = both.real(|| {
        user::type_text("ж😀");
        count("char", 3);
        count("key up", 3);
    });
    user::move_the_pointer_away();
    ui.settle();
    let before = pointer();

    let made = |input| both.made(&input);
    // A press begins with the movement to its place, which those of the user had before. They
    // have those that Windows makes as a control lets go of the pointer.
    let [pressed, right, with_keys, doubled, dragged, turned] =
        [pressed, right, with_keys, doubled, dragged, turned].map(|mut log| {
            while log.first().is_some_and(|line| line.starts_with("move")) {
                log.remove(0);
            }
            log
        });
    let without_move = |mut log: Vec<String>| {
        assert!(
            log.first().is_some_and(|line| line.starts_with("move")),
            "{log:?}"
        );
        log.remove(0);
        log
    };
    made(hover(5.0, 5.0));
    assert_eq!(made(hover(30.0, 12.0)), moved);
    assert_eq!(without_move(made(press(30.0, 12.0))), pressed);
    assert_eq!(without_move(made(press_with(30.0, 12.0, RIGHT, ""))), right);
    // The keys that are held with the mouse are no messages of their own: they would go to
    // what has the focus.
    let mut clicks = with_keys;
    clicks.retain(|line| !line.starts_with("key"));
    let with = press_with(30.0, 12.0, PointerButton::Primary, "Ctrl+Shift");
    assert_eq!(without_move(made(with)), clicks);
    assert_eq!(without_move(made(double(60.0, 40.0))), doubled);
    let way = drag(&[(10.0, 12.0), (50.0, 20.0), (60.0, 75.0)]);
    assert_eq!(without_move(made(way)), dragged);
    assert_eq!(without_move(made(wheel(92.0, 12.0, 1))), turned);
    assert_eq!(
        made(keys(&["Right", "Shift+End", "a", "A", "Ctrl+B"])),
        typed
    );
    assert_eq!(made(keys(&["Alt+F"])), with_alt);
    assert_eq!(made(text("ж😀")), others);
    assert_eq!(pointer(), before);
}

#[test]
fn a_control_hears_the_same_as_from_a_user() {
    hears_the_same(96);
}

#[test]
fn a_control_hears_the_same_at_twice_the_scale() {
    hears_the_same(192);
}

/// Windows says at once that the real pointer is not there, which would end every hover.
#[test]
fn the_pointer_stays_in_the_control_until_it_goes_elsewhere() {
    let form = Form::new();
    user::move_the_pointer_away();
    let other = Logger::new(50.0, 20.0);
    put_into(other.window, form.logger.window, (100, 0));
    // SAFETY: takes a handle.
    let _ = unsafe { wm::ShowWindow(other.window, wm::SW_SHOW) };
    form.ui.settle();
    form.logger.take();
    form.input(&hover(30.0, 12.0)).unwrap();
    for _ in 0..3 {
        form.ui.app.poster().post(|_| {}).unwrap();
        form.ui.settle();
    }
    assert_eq!(form.logger.take(), ["move 0 c001e"]);
    form.input(&hover(110.0, 5.0)).unwrap();
    assert_eq!(form.logger.take(), ["leave 0 0"]);
    assert_eq!(other.take(), ["move 0 5000a"]);
    form.input(&hover(30.0, 12.0)).unwrap();
    assert_eq!(other.take(), ["leave 0 0"]);
    // The person moves the mouse in another window of the application.
    form.logger.take();
    user::bring_to_front(&form.ui, form.window);
    let place = user::middle(form.ui.handle(form.after));
    user::move_pointer(place.x, place.y);
    form.ui.wait_for("the pointer of the agent is gone", || {
        form.logger.has("leave")
    });
}

#[test]
fn the_pointer_and_the_keys_of_the_person_stay() {
    let form = Form::new();
    user::bring_to_front(&form.ui, form.window);
    let place = user::middle(form.ui.handle(form.after));
    user::move_pointer(place.x, place.y);
    form.ui.settle();
    let before = (pointer(), keyboard());
    for input in [
        drag(&[(10.0, 10.0), (90.0, 10.0)]),
        press_with(5.0, 5.0, RIGHT, "Ctrl+Shift+Alt"),
        keys(&["Shift+Right", "Ctrl+Alt+F5", "a"]),
        text("Aé€"),
        wheel(5.0, 5.0, -2),
    ] {
        form.input(&input).unwrap();
        assert_eq!((pointer(), keyboard()), before, "{input:?}");
    }
    // Also in the middle of it, for whoever else is told something.
    let seen = Rc::new(RefCell::new(Vec::new()));
    let noted = Rc::clone(&seen);
    form.logger.act(move |window, message, _, _| {
        if message == wm::WM_KEYDOWN {
            post(window, wm::WM_APP, 0, 0);
        }
        if message == wm::WM_APP {
            noted.borrow_mut().push(keyboard());
        }
        None
    });
    form.input(&keys(&["Ctrl+Shift+F5"])).unwrap();
    assert!(!seen.borrow().is_empty());
    assert!(seen.borrow().iter().all(|keys| *keys == before.1));
    assert_eq!(keyboard(), before.1);
}

#[test]
fn nothing_is_given_while_the_person_holds_a_button_or_a_key() {
    let form = Form::new();
    form.input(&press(1.0, 1.0)).unwrap();
    user::bring_to_front(&form.ui, form.window);
    form.ui.settle();
    form.logger.take();
    let all = [press(1.0, 1.0), hover(1.0, 1.0), keys(&["Up"])];
    let refused = |form: &Form| {
        for input in &all {
            let Err(ActionError::Failed(why)) = form.input(input) else {
                panic!("{input:?}");
            };
            assert!(why.contains("the person at the computer holds"), "{why}");
        }
    };
    // Not in the window, whose Button would have it.
    let place = outer(form.ui.handle(form.window));
    user::move_pointer(place.right - 30, place.top + 5);
    {
        let _held = user::HeldKey::new(VK_F24);
        form.ui.settle();
        form.logger.take();
        refused(&form);
    }
    assert!(!form.logger.has("left"));
    form.input(&keys(&["Up"])).unwrap();
    let after = user::middle(form.ui.handle(form.after));
    user::move_pointer(after.x, after.y);
    form.ui.settle();
    {
        let _held = user::HeldButton::new();
        form.ui.settle();
        form.logger.take();
        refused(&form);
    }
    assert!(!form.logger.has("left") && !form.logger.has("key"));
    form.ui.events(1);
}

/// A window of another thread, until this is dropped. It gets its messages.
pub struct Foreign {
    pub window: HWND,
    end: Option<Sender<()>>,
    thread: Option<JoinHandle<String>>,
}

impl Foreign {
    /// `make` is called on that thread.
    #[track_caller]
    pub fn new(ui: &Ui, make: impl FnOnce() -> HWND + Send + 'static) -> Foreign {
        let (tell, told) = channel();
        let (end, ended) = channel::<()>();
        let thread = std::thread::spawn(move || {
            let window = make();
            tell.send(window.0 as isize).unwrap();
            while ended.try_recv().is_err() {
                let mut message = wm::MSG::default();
                // SAFETY: the message is there for the call to write into.
                unsafe {
                    while wm::PeekMessageW(&mut message, None, 0, 0, wm::PM_REMOVE).as_bool() {
                        wm::DispatchMessageW(&message);
                    }
                }
                std::thread::yield_now();
            }
            let text = content(window);
            // SAFETY: the window belongs to this thread.
            unsafe { wm::DestroyWindow(window) }.unwrap();
            text
        });
        let mut window = None;
        ui.wait_for("the other window", || {
            window = window.or(told.try_recv().ok());
            window.is_some()
        });
        ui.settle();
        Foreign {
            window: HWND(window.unwrap() as *mut _),
            end: Some(end),
            thread: Some(thread),
        }
    }

    /// What has been typed into it.
    #[track_caller]
    pub fn end(mut self, ui: &Ui) -> String {
        self.end.take().unwrap().send(()).unwrap();
        let thread = self.thread.take().unwrap();
        ui.wait_for("the other thread", || thread.is_finished());
        thread.join().unwrap()
    }
}

/// A text field in or over a window, or in none.
pub fn foreign_field(around: isize, style: WINDOW_STYLE) -> HWND {
    let around = (around != 0).then_some(HWND(around as *mut _));
    // SAFETY: takes handles and numbers, and the names are static.
    unsafe {
        let extra = wm::WS_EX_NOACTIVATE;
        let (class, name) = (w!("Edit"), w!(""));
        wm::CreateWindowExW(
            extra, class, name, style, 0, 0, 50, 50, around, None, None, None,
        )
    }
    .unwrap()
}

/// Whatever joins the input of two threads, both have the same keys and the same focus then:
/// a window in one of the application, such as that of the browser of WebView2, one over it,
/// such as a dialog of Windows, and a program that asks for it.
#[test]
fn a_window_of_another_thread_gets_nothing() {
    let form = Form::new();
    let (other, _) = form.ui.window(&[]);
    form.ui.settle();
    form.input(&press(1.0, 1.0)).unwrap();
    form.logger.take();
    let widget = form.logger.window.0 as isize;
    let [own, other] = [form.window, other].map(|window| form.ui.handle(window).0 as isize);
    let ours = thread();
    for how in ["in it", "in another", "over it", "over another", "joined"] {
        let make = move || match how {
            "in it" => foreign_field(widget, wm::WS_CHILD | wm::WS_VISIBLE),
            "in another" => foreign_field(other, wm::WS_CHILD | wm::WS_VISIBLE),
            "over it" => foreign_field(own, wm::WS_POPUP),
            "over another" => foreign_field(other, wm::WS_POPUP),
            _ => {
                let window = foreign_field(0, wm::WS_POPUP);
                // SAFETY: takes numbers.
                let is_joined = unsafe { AttachThreadInput(thread(), ours, true) };
                assert!(is_joined.as_bool());
                window
            }
        };
        let foreign = Foreign::new(&form.ui, make);
        form.logger.take();
        // Also beside it, as both threads have the same keys now.
        for input in [press(5.0, 5.0), press(90.0, 5.0), keys(&["a"]), text("a")] {
            let result = form.input(&input);
            let Err(ActionError::NotPossible(why) | ActionError::Behind(why)) = result else {
                panic!("{how}: {input:?}: {result:?}");
            };
            assert!(why.contains("another process or thread"), "{how}: {why}");
        }
        assert!(!form.logger.has("left") && !form.logger.has("key"), "{how}");
        assert_eq!(content(foreign.window), "");
        assert_eq!(foreign.end(&form.ui), "");
        form.logger.take();
        form.input(&press(5.0, 5.0)).unwrap();
        assert!(form.logger.has("left down"), "{how}");
    }
}

/// The same in the middle of a text: the character that Windows makes of a key comes after the
/// handler of that, and has Shift.
#[test]
fn a_handler_that_joins_two_threads_leaves_the_keys_of_both_alone() {
    let form = Form::new();
    form.input(&press(1.0, 1.0)).unwrap();
    form.logger.take();
    let before = keyboard();
    let foreign = Foreign::new(&form.ui, || foreign_field(0, wm::WS_POPUP));
    // SAFETY: takes a handle.
    let other = unsafe { wm::GetWindowThreadProcessId(foreign.window, None) };
    let join = move |is_joined: bool| {
        // SAFETY: takes numbers.
        let is_done = unsafe { AttachThreadInput(thread(), other, is_joined) };
        assert!(is_done.as_bool());
    };
    form.logger.act(move |_, message, key, _| {
        if message == wm::WM_KEYDOWN && key.0 == usize::from(b'A') {
            join(true);
        }
        None
    });
    let why = form.refusal(&text("Ab"));
    let after = keyboard();
    join(false);
    let log = form.logger.take();
    println!("{why} {log:?}");
    assert!(why.contains("AttachThreadInput"), "{why}");
    assert!(
        log.iter().any(|line| line.starts_with("char 41 ")),
        "{log:?}"
    );
    let with_shift = |line: &&String| line.starts_with("char") && line.contains("Shift");
    assert_eq!(log.iter().find(with_shift), None, "{log:?}");
    assert!(!form.logger.has("char 62"));
    assert_eq!(after, before);
    assert_eq!(foreign.end(&form.ui), "");
}

/// The dialogs for files run on a thread of their own, and disable only the window that they
/// are over. The person may be typing a name there.
#[test]
fn a_dialog_for_files_over_another_window_keeps_the_keyboard() {
    let scene = Scene::new();
    let (ui, app) = (&scene.ui, &scene.ui.app);
    let host = app.create(WidgetKind::NativeHost).unwrap();
    ui.window(&[host]);
    let logger = Logger::new(200.0, 60.0);
    attach(app, host, logger.window).unwrap();
    ui.settle();
    // It has the focus of its window.
    app.focus(host).unwrap();
    ui.settle();
    user::bring_to_front(ui, scene.window);
    let node = scene.open(WidgetKind::SaveDialog, &[]);
    let dialog = scene.dialog();
    let field = focus_in(dialog);
    let before = content(field);
    logger.take();
    for input in [keys(&["Up"]), text("a"), press(5.0, 5.0), hover(5.0, 5.0)] {
        let result = give(ui, host, &input);
        println!("{input:?}: {result:?}, focus {:?}", focus_in(dialog));
        assert!(matches!(result, Err(ActionError::Behind(_))), "{result:?}");
        assert_eq!((front(), focus_in(dialog)), (dialog, field), "{input:?}");
    }
    ui.settle();
    assert_eq!(logger.take(), Vec::<String>::new());
    assert_eq!(content(field), before);
    app.destroy(node).unwrap();
    ui.wait_for("its thread is gone", || !is_a_thread_there());
    give(ui, host, &press(5.0, 5.0)).unwrap();
    assert!(logger.has("left up"));
}

/// The platform is asked what is there: a neighbour in front, one that is not seen or takes
/// nothing, and a control with a shape of its own.
#[test]
fn only_what_a_user_reaches_gets_the_pointer() {
    let form = Form::new();
    let around = form.ui.handle(form.window);
    let neighbour = Logger::new(40.0, 40.0);
    put_over(neighbour.window, form.logger.window, around);
    let shown = |is_shown| {
        let how = if is_shown { wm::SW_SHOW } else { wm::SW_HIDE };
        // SAFETY: takes a handle.
        let _ = unsafe { wm::ShowWindow(neighbour.window, how) };
        form.ui.settle();
    };
    shown(true);
    let place = press(20.0, 2.0);
    let result = form.input(&place);
    let Err(ActionError::Behind(why)) = result else {
        panic!("{result:?}");
    };
    assert!(why.contains("Nativane.Test.Logging"), "{why}");
    // SAFETY: takes a handle.
    let _ = unsafe { EnableWindow(neighbour.window, false) };
    assert!(matches!(form.input(&place), Err(ActionError::Behind(_))));
    // Nor by a drag that the control does not hold the pointer for.
    assert_eq!(neighbour.take(), Vec::<String>::new());
    assert!(!form.logger.has("left"));
    shown(false);
    form.input(&place).unwrap();
    form.logger.take();

    // A hole in the control, and then one that is switched off in it.
    // SAFETY: the region belongs to the window from then on.
    unsafe {
        SetWindowRgn(
            form.logger.window,
            Some(CreateRectRgn(50, 0, 200, 60)),
            false,
        )
    };
    let result = form.input(&place);
    assert!(matches!(result, Err(ActionError::Failed(_))), "{result:?}");
    form.input(&press(60.0, 2.0)).unwrap();
    // SAFETY: takes a handle.
    unsafe { SetWindowRgn(form.logger.window, None, false) };
    form.logger.take();
    // SAFETY: takes a handle.
    let _ = unsafe { EnableWindow(form.logger.window, false) };
    let result = form.input(&place);
    assert!(matches!(result, Err(ActionError::Failed(_))), "{result:?}");
    form.assert_silent();
}

/// A control that forgets to take the pointer hears nothing outside of it, from a user either.
#[test]
fn a_drag_goes_on_outside_only_with_the_pointer_taken() {
    let form = Form::new();
    form.logger.act(|window, message, _, _| {
        // SAFETY: takes a handle.
        (message == wm::WM_LBUTTONDOWN).then(|| unsafe {
            let _ = SetFocus(Some(window));
            0
        })
    });
    form.input(&drag(&[(10.0, 50.0), (20.0, 50.0)])).unwrap();
    form.logger.take();
    let why = form.refusal(&drag(&[(10.0, 50.0), (20.0, 50.0), (10.0, 75.0)]));
    assert!(why.starts_with("after 2 of 3 places: "), "{why}");
    assert!(why.contains("SetCapture"), "{why}");
    let log = form.logger.take();
    assert_eq!(
        log.last().map(String::as_str),
        Some("left up 0 320014"),
        "{log:?}"
    );
    form.assert_silent();
}

#[test]
fn keys_go_nowhere_once_tab_has_led_out() {
    let form = Form::new();
    let result = form.input(&keys(&["Up"]));
    let Err(ActionError::Failed(why)) = result else {
        panic!("{result:?}");
    };
    assert!(why.contains("not in the NativeHost"), "{why}");
    form.assert_silent();
    form.input(&press(1.0, 1.0)).unwrap();
    form.logger.take();
    // Space would click the Button.
    let why = form.refusal(&keys(&["Up", "Tab", "Space", "Up"]));
    assert!(why.contains("after 2 of 4 keys"), "{why}");
    assert!(form.ui.is_focused(form.after));
    assert!(!form.logger.has("key down 20"));
    form.ui.settle();
    assert_eq!(form.ui.take_events(), []);
}

/// The widget, or the application, gives the focus away when it gets a key.
#[test]
fn keys_stop_when_the_focus_goes_elsewhere_in_the_middle() {
    let form = Form::new();
    form.input(&press(1.0, 1.0)).unwrap();
    let after = form.ui.handle(form.after);
    form.logger.act(move |_, message, what, _| {
        if message == wm::WM_KEYDOWN && [0x28, usize::from(VK_SHIFT.0)].contains(&what.0) {
            // SAFETY: takes a handle.
            let _ = unsafe { SetFocus(Some(after)) };
        }
        None
    });
    form.logger.take();
    let why = form.refusal(&keys(&["Up", "Down", "Space", "Up"]));
    assert!(why.starts_with("after 2 of 4 keys: the focus"), "{why}");
    assert!(!form.logger.has("key down 20"));
    form.ui.settle();
    assert_eq!(form.ui.take_events(), []);
    // Between the modifier and its key.
    form.input(&press(1.0, 1.0)).unwrap();
    form.logger.take();
    let why = form.refusal(&keys(&["Shift+End"]));
    assert!(why.starts_with("after 0 of 1 key: the focus"), "{why}");
    assert!(!form.logger.has("key down 23"));
}

pub fn field(text: &str, style: i32) -> HWND {
    let style = WS_TABSTOP | WS_BORDER | WINDOW_STYLE(style as u32);
    control("Edit", text, style, 90.0, 24.0).unwrap()
}

#[test]
fn a_password_field_gets_no_keys() {
    let form = Form::new();
    let secret = field("", wm::ES_PASSWORD);
    form.attach(secret);
    form.input(&press(20.0, 10.0)).unwrap();
    for input in [text("a"), keys(&["Up"])] {
        let result = form.input(&input);
        assert!(
            matches!(result, Err(ActionError::NotPossible(_))),
            "{result:?}"
        );
    }
    assert_eq!(content(secret), "");

    // A text goes on into one no more than it begins there.
    let around = control("Static", "", WINDOW_STYLE(0), 200.0, 60.0).unwrap();
    let (name, secret) = (field("", 0), field("", wm::ES_PASSWORD));
    put_into(secret, around, (100, 0));
    put_into(name, around, (0, 0));
    // SAFETY: takes handles and numbers.
    unsafe {
        let style = wm::WS_EX_CONTROLPARENT.0 as isize;
        wm::SetWindowLongPtrW(around, wm::GWL_EXSTYLE, style);
        for field in [name, secret] {
            let _ = wm::ShowWindow(field, wm::SW_SHOW);
        }
    }
    form.attach(around);
    form.input(&press(20.0, 10.0)).unwrap();
    let why = form.refusal(&text("anna\tsecret"));
    let expected = "after 5 of 11 keys: the focus is in a field for a password";
    assert!(why.starts_with(expected), "{why}");
    assert_eq!(
        (content(name).as_str(), content(secret).as_str()),
        ("anna", "")
    );
    form.ui.settle();
}

/// Umlauts, and what is on no key and has two halves in Windows.
#[test]
fn a_text_arrives_as_it_is() {
    let form = Form::new();
    let field = control(
        "Edit",
        "",
        WS_TABSTOP | WINDOW_STYLE((wm::ES_MULTILINE | wm::ES_WANTRETURN) as u32),
        200.0,
        60.0,
    )
    .unwrap();
    form.attach(field);
    form.input(&press(20.0, 10.0)).unwrap();
    form.input(&text("aB1 äÖß % 😀 𝕏\nz")).unwrap();
    assert_eq!(content(field), "aB1 äÖß % 😀 𝕏\r\nz");
    form.input(&keys(&[
        "Backspace",
        "Ctrl+Home",
        "Delete",
        "Shift+Right",
        "x",
    ]))
    .unwrap();
    assert_eq!(content(field), "x1 äÖß % 😀 𝕏\r\n");
    let why = form.refusal(&text("q\u{1b}"));
    assert!(why.contains("no key"), "{why}");
    assert_eq!(content(field), "x1 äÖß % 😀 𝕏\r\n");
}

/// The keys with which Windows itself goes to another program.
#[test]
fn the_keys_of_windows_go_to_nobody() {
    let form = Form::new();
    form.input(&press(1.0, 1.0)).unwrap();
    form.logger.take();
    for key in [
        "Alt+Tab",
        "Alt+Escape",
        "Ctrl+Escape",
        "Ctrl+Shift+Escape",
        "Alt+Shift+Tab",
    ] {
        let result = form.input(&keys(&[key]));
        assert!(
            matches!(result, Err(ActionError::NotPossible(_))),
            "{key}: {result:?}"
        );
    }
    form.assert_silent();
}

#[test]
fn what_is_in_front_of_the_window_covers_it() {
    let form = Form::new();
    form.input(&press(1.0, 1.0)).unwrap();
    form.ui.settle();
    form.logger.take();
    let root = form.ui.handle(form.window);
    // As a dialog of Windows does with the window that it belongs to.
    // SAFETY: takes a handle.
    let _ = unsafe { EnableWindow(root, false) };
    for input in [press(1.0, 1.0), hover(1.0, 1.0), keys(&["Up"])] {
        let result = form.input(&input);
        assert!(matches!(result, Err(ActionError::Behind(_))), "{result:?}");
    }
    form.assert_silent();
    // SAFETY: takes a handle.
    let _ = unsafe { EnableWindow(root, true) };
    // A window that belongs to this one and lies over the host, such as a list that the
    // control has opened.
    let place = outer(form.logger.window);
    // SAFETY: takes handles and numbers, and the names are static.
    let popup = unsafe {
        wm::CreateWindowExW(
            wm::WS_EX_NOACTIVATE,
            w!("Static"),
            w!(""),
            wm::WS_POPUP | wm::WS_VISIBLE,
            place.left,
            place.top,
            50,
            50,
            Some(root),
            None,
            None,
            None,
        )
    }
    .unwrap();
    let result = form.input(&press(10.0, 10.0));
    assert!(matches!(result, Err(ActionError::Behind(_))), "{result:?}");
    form.assert_silent();
    form.input(&press(100.0, 10.0)).unwrap();
    // SAFETY: takes a handle.
    unsafe { wm::DestroyWindow(popup) }.unwrap();
}

/// In a Dialog as in a Window, and not in the Window behind it.
#[test]
fn a_host_in_a_dialog_gets_it_and_one_behind_does_not() {
    let form = Form::new();
    form.input(&press(1.0, 1.0)).unwrap();
    let (app, window) = (&form.ui.app, form.window);
    let dialog = app.create(WidgetKind::Dialog).unwrap();
    form.ui.set(dialog, PropertyId::Title, "Over it");
    form.ui.listen(dialog, EventKind::CloseRequested);
    let host = app.create(WidgetKind::NativeHost).unwrap();
    app.append(dialog, host).unwrap();
    let inner = Logger::new(200.0, 60.0);
    attach(app, host, inner.window).unwrap();
    // It comes up in the middle of the keys for the host behind it.
    let poster = app.poster();
    form.logger.act(move |_, message, _, _| {
        if message == wm::WM_KEYDOWN {
            let open = move |app: &Application| app.open(dialog, window).unwrap();
            poster.post(open).unwrap();
        }
        None
    });
    form.ui.settle();
    form.logger.take();
    let result = form.input(&keys(&["Up", "Down"]));
    let Err(ActionError::Partly { given, error }) = result else {
        panic!("{result:?}");
    };
    assert_eq!((given.done, *error), (1, ActionError::Covered(dialog)));
    assert!(!form.logger.has("key down 28"));
    form.ui.settle();
    form.logger.take();
    for input in [press(1.0, 1.0), keys(&["Up"])] {
        assert_eq!(form.input(&input), Err(ActionError::Covered(dialog)));
    }
    form.assert_silent();
    inner.take();
    let input = |input| give(&form.ui, host, &input);
    assert_eq!(input(press(30.0, 12.0)), Ok(()));
    assert_eq!(input(drag(&[(10.0, 12.0), (50.0, 12.0)])), Ok(()));
    assert_eq!(input(keys(&["Right", "Escape"])), Ok(()));
    for line in ["left down 1 c001e Left", "left up 0 c0032", "key down 27"] {
        assert!(inner.has(line), "{line}: {:?}", inner.take());
    }
    // The widget does not take Escape, so it goes on to the Dialog.
    form.ui.settle();
    let events = form.ui.take_events();
    assert_eq!(events, [(dialog, EventKind::CloseRequested, None)]);
    assert_eq!(form.logger.take(), Vec::<String>::new());
}

/// The context menu of a text field has Paste, and Cut and Copy of what is selected.
#[test]
fn keys_do_not_reach_a_menu_of_the_widget_but_escape_closes_it() {
    let form = Form::new();
    let edit = field("", 0);
    form.attach(edit);
    form.input(&press(20.0, 10.0)).unwrap();
    let is_open = || is_in_menu(thread());
    let others = vec![
        keys(&["Enter"]),
        keys(&["Down", "Enter"]),
        keys(&["Shift+Escape"]),
        text("a"),
        press(20.0, 10.0),
        hover(20.0, 10.0),
        keys(&["Escape"]),
    ];
    // Also with the right button, which opens it as it is released.
    for opens in [
        keys(&["Shift+F10"]),
        press_with(20.0, 10.0, RIGHT, ""),
        keys(&["Shift+F10", "Enter"]),
    ] {
        let results = form.in_a_loop(opens.clone(), others.clone(), is_open);
        let [first, refused @ .., last] = &results[..] else {
            panic!("{results:?}");
        };
        for result in refused {
            assert!(matches!(result, Err(ActionError::Behind(_))), "{result:?}");
        }
        assert_eq!(*last, Ok(()));
        assert!(!is_open());
        // It opens in the middle, and the rest stays out.
        match first {
            Ok(()) => assert_ne!(opens, keys(&["Shift+F10", "Enter"])),
            Err(ActionError::Partly { given, error }) => {
                assert_eq!((given.done, given.of), (1, 2));
                assert!(matches!(**error, ActionError::Behind(_)), "{error:?}");
            }
            Err(error) => panic!("{opens:?}: {error:?}"),
        }
        assert_eq!(content(edit), "");
    }
    form.input(&text("a")).unwrap();
    assert_eq!(content(edit), "a");
}

#[test]
fn a_list_that_is_open_gets_nothing_but_escape() {
    let form = Form::new();
    let style = WS_TABSTOP | WINDOW_STYLE(wm::CBS_DROPDOWNLIST as u32);
    let combo = control("ComboBox", "", style, 150.0, 200.0).unwrap();
    for option in [w!("One"), w!("Two")] {
        send(combo, wm::CB_ADDSTRING, 0, option.0 as isize);
    }
    form.attach(combo);
    let is_open = || send(combo, wm::CB_GETDROPPEDSTATE, 0, 0) != 0;
    form.input(&press(20.0, 10.0)).unwrap();
    assert!(is_open());
    for refused in [keys(&["Down"]), press(20.0, 10.0)] {
        let result = form.input(&refused);
        assert!(matches!(result, Err(ActionError::Behind(_))), "{result:?}");
    }
    form.input(&keys(&["Escape"])).unwrap();
    assert!(!is_open());
    form.input(&keys(&["Down"])).unwrap();
    assert_eq!(send(combo, wm::CB_GETCURSEL, 0, 0), 0);
}

type Act = fn(&Application, NodeId, NodeId);

/// Whatever ends a drag, the next real click is a click, and the answer says where it ended.
#[test]
fn nothing_stays_pressed_when_a_drag_cannot_go_on() {
    let gone: Act = |app, host, _| app.destroy(host).unwrap();
    let hidden: Act = |app, host, _| app.set(host, PropertyId::Visible, false).unwrap();
    let disabled: Act = |app, host, _| app.set(host, PropertyId::Enabled, false).unwrap();
    let covered: Act = |app, _, window| {
        let dialog = app.create(WidgetKind::Dialog).unwrap();
        app.open(dialog, window).unwrap();
    };
    for (act, expected) in [
        (gone, "the widget is no longer in the NativeHost"),
        (hidden, "the node is not shown"),
        (disabled, "the node is disabled"),
        (covered, "a Dialog or Message is in front"),
    ] {
        let form = Form::new();
        let before = keyboard();
        let (poster, host, window) = (form.ui.app.poster(), form.host, form.window);
        form.logger.act(move |_, message, _, _| {
            if message == wm::WM_LBUTTONDOWN {
                poster.post(move |app| act(app, host, window)).unwrap();
            }
            None
        });
        let why = form.refusal(&drag(&[(10.0, 10.0), (50.0, 10.0), (10.0, 75.0)]));
        let expected = format!("after 1 of 3 places: {expected}");
        assert!(why.starts_with(&expected), "{expected}: {why}");
        form.ui.settle();
        assert_eq!(form.ui.take_events(), []);
        let log = form.logger.take();
        let moves = log.iter().filter(|line| line.starts_with("move "));
        assert_eq!(moves.count(), 1, "{expected}: {log:?}");
        assert_eq!(keyboard(), before);
        // SAFETY: takes nothing.
        assert!(unsafe { GetCapture() }.is_invalid(), "{expected}");
        for root in form.ui.app.roots() {
            if root != form.window {
                form.ui.app.destroy(root).unwrap();
            }
        }
        form.ui.settle();
        user::bring_to_front(&form.ui, form.window);
        user::click(form.ui.handle(form.after), 1);
        let events = form.ui.events(1);
        assert_eq!(events, [(form.after, EventKind::Click, None)], "{expected}");
    }
}

/// Whoever asks again has to know what the widget has got already.
#[test]
fn what_is_refused_on_the_way_says_how_much_has_arrived() {
    let form = Form::new();
    // The application disables the host when this has come for the nth time.
    let ends = Rc::new(Cell::new((wm::WM_NULL, 0)));
    let (next, poster, host) = (Rc::clone(&ends), form.ui.app.poster(), form.host);
    form.logger.act(move |_, message, _, _| {
        let (kind, left) = next.get();
        if message == kind && left > 0 {
            next.set((kind, left - 1));
            if left == 1 {
                let disable =
                    move |app: &Application| app.set(host, PropertyId::Enabled, false).unwrap();
                poster.post(disable).unwrap();
            }
        }
        None
    });
    let drag = drag(&[(33.0, 12.0), (34.0, 12.0), (35.0, 12.0)]);
    for (input, kind, nth, expected) in [
        (
            press(30.0, 12.0),
            wm::WM_MOUSEMOVE,
            1,
            "after 0 of 1 click, with the pointer at the place",
        ),
        (
            double(31.0, 12.0),
            wm::WM_LBUTTONUP,
            1,
            "after 1 of 2 clicks",
        ),
        (
            wheel(32.0, 12.0, 3),
            wm::WM_MOUSEWHEEL,
            1,
            "after 1 of 3 notches",
        ),
        (drag, wm::WM_MOUSEMOVE, 2, "after 2 of 3 places"),
    ] {
        form.ui.set(form.host, PropertyId::Enabled, true);
        form.ui.settle();
        ends.set((kind, nth));
        let expected = format!("{expected}: the node is disabled");
        assert_eq!(form.refusal(&input), expected);
    }
    // Nothing has arrived, so nothing is said of it.
    let refused = form.input(&press(30.0, 12.0));
    assert_eq!(refused, Err(ActionError::Disabled));
}

/// A handler that shows a message has a loop of Windows, in which the input goes on.
#[test]
fn a_handler_that_opens_a_message_holds_nothing_up() {
    let form = Form::new();
    let root = form.ui.handle(form.window).0 as isize;
    let before = keyboard();
    for (kind, input, expected) in [
        (wm::WM_LBUTTONUP, press(10.0, 10.0), None),
        (
            wm::WM_LBUTTONDOWN,
            drag(&[(10.0, 10.0), (20.0, 10.0), (30.0, 10.0)]),
            Some("after 1 of 3 places: a modal window"),
        ),
        (
            wm::WM_KEYDOWN,
            keys(&["Up", "Down"]),
            Some("after 1 of 2 keys: a modal window"),
        ),
    ] {
        form.logger.act(move |_, message, _, _| {
            (message == kind).then(|| {
                let title = w!("Nativane asks");
                // SAFETY: takes a handle and static texts.
                unsafe { wm::MessageBoxW(Some(HWND(root as *mut _)), w!("?"), title, wm::MB_OK) };
                0
            })
        });
        // SAFETY: the texts are static.
        let message = || unsafe { wm::FindWindowW(None, w!("Nativane asks")) }.ok();
        let closing = move || {
            if let Some(message) = message() {
                post(message, wm::WM_CLOSE, 0, 0);
            }
            false
        };
        // The second one is refused, and what is asked then closes the message.
        let asked = Rc::new(Cell::new(0));
        let count = Rc::clone(&asked);
        let is_time = move || {
            count.set(count.get() + 1);
            count.get() == 1 || closing()
        };
        let other = hover(1.0, 1.0);
        let results = form.in_a_loop(input, vec![other], is_time);
        println!("{results:?}");
        let [first, second] = &results[..] else {
            panic!("{results:?}");
        };
        match expected {
            None => assert_eq!(*first, Ok(())),
            Some(expected) => {
                let why = first.clone().unwrap_err().to_string();
                assert!(why.starts_with(expected), "{why}");
            }
        }
        assert!(matches!(second, Err(ActionError::Behind(_))), "{second:?}");
        form.ui.settle();
        assert_eq!(keyboard(), before);
    }
}

type Results = Vec<Result<(), ActionError>>;

/// What an agent does while the test itself waits in a loop of Windows, such as that of a menu,
/// which a timer of Windows also runs in.
struct Agent {
    app: Application,
    host: NodeId,
    /// Whether the loop has begun.
    is_time: Box<dyn Fn() -> bool>,
    left: VecDeque<HostInput>,
    begun: Option<Inputting>,
    results: Results,
}

thread_local! {
    static AGENT: RefCell<Option<Agent>> = const { RefCell::new(None) };
}

unsafe extern "system" fn act(_: HWND, _: u32, _: usize, _: u32) {
    let Some(mut agent) = AGENT.take() else {
        return;
    };
    if let Some(result) = agent.begun.as_ref().and_then(Inputting::result) {
        agent.begun = None;
        agent.results.push(result);
    }
    if agent.begun.is_none()
        && (agent.is_time)()
        && let Some(next) = agent.left.pop_front()
    {
        match agent.app.input(agent.host, &next) {
            Ok(begun) => agent.begun = Some(begun),
            Err(error) => agent.results.push(Err(error)),
        }
    }
    AGENT.replace(Some(agent));
}

impl Form {
    /// Gives `first`, which opens something with a loop of Windows, and then the others in
    /// that loop. The last one or `is_time` has to close it. Returns what came of all.
    fn in_a_loop(
        &self,
        first: HostInput,
        others: Vec<HostInput>,
        is_time: impl Fn() -> bool + 'static,
    ) -> Results {
        let count = others.len() + 1;
        let left = std::iter::once(first).chain(others).collect();
        let has_begun = Cell::new(false);
        AGENT.replace(Some(Agent {
            app: self.ui.app.clone(),
            host: self.host,
            is_time: Box::new(move || !has_begun.replace(true) || is_time()),
            left,
            begun: None,
            results: Vec::new(),
        }));
        // SAFETY: the function lives as long as the program.
        let timer = unsafe { wm::SetTimer(None, 0, 15, Some(act)) };
        self.ui.wait_for("the agent is done", || {
            AGENT.with_borrow(|agent| agent.as_ref().is_some_and(|it| it.results.len() == count))
        });
        // SAFETY: the timer belongs to this thread.
        let _ = unsafe { wm::KillTimer(None, timer) };
        AGENT.take().unwrap().results
    }
}

/// The loop goes on with the panic of a handler, and the next input is given all the same.
#[test]
fn a_panic_on_the_way_leaves_nothing_held() {
    let form = Form::new();
    let before = keyboard();
    let poster = form.ui.app.poster();
    let has_panicked = Cell::new(false);
    form.logger.act(move |_, message, _, _| {
        if message == wm::WM_LBUTTONDOWN && !has_panicked.replace(true) {
            poster.post(|_| panic!("in the middle")).unwrap();
        }
        None
    });
    let input = drag(&[(10.0, 10.0), (20.0, 10.0)]);
    let begun = form.begin(&input).unwrap();
    let wait = || form.ui.wait_for("the end", || begun.result().is_some());
    let panicked = catch_unwind(AssertUnwindSafe(wait));
    assert!(panicked.is_err());
    assert_eq!(keyboard(), before);
    form.ui.wait_for("the end", || begun.result().is_some());
    form.ui.settle();
    assert_eq!(keyboard(), before);
    assert!(form.logger.has("left up"));
    assert_eq!(form.input(&input), Ok(()));
}

/// Windows would follow the real pointer.
#[test]
fn nothing_moves_the_window() {
    let form = Form::new();
    let before = outer(form.ui.handle(form.window));
    for part in [wm::HTCAPTION, wm::HTBOTTOMRIGHT, wm::HTCLOSE, wm::HTSYSMENU] {
        form.logger
            .act(move |_, message, _, _| (message == wm::WM_NCHITTEST).then_some(part as isize));
        for input in [press(10.0, 10.0), drag(&[(10.0, 10.0), (90.0, 10.0)])] {
            let why = form.refusal(&input);
            assert!(why.contains("WM_NCHITTEST"), "{why}");
        }
        assert!(!form.logger.has("frame down") && !form.logger.has("left"));
    }
    form.input(&hover(10.0, 10.0)).unwrap();
    assert!(form.logger.has("frame move"));
    assert_eq!(outer(form.ui.handle(form.window)), before);
    // Nor does one get a press that it does not want.
    form.logger.act(|_, message, _, _| {
        (message == wm::WM_MOUSEACTIVATE).then_some(wm::MA_NOACTIVATEANDEAT as isize)
    });
    let why = form.refusal(&press(10.0, 10.0));
    assert!(why.contains("refused the press"), "{why}");
    assert!(!form.logger.has("left"));
}

/// What a control has of Windows with a loop of its own, which takes messages out of the queue.
#[test]
fn a_scroll_bar_and_a_slider_are_dragged() {
    let form = Form::new();
    let style = WS_TABSTOP | wm::WS_HSCROLL | wm::WS_VSCROLL;
    let style = style | WINDOW_STYLE(wm::ES_MULTILINE as u32);
    let lines = "a line\r\n".repeat(50);
    let edit = control("Edit", &lines, style, 200.0, 60.0).unwrap();
    form.attach(edit);
    let first = || send(edit, 0xce, 0, 0); // EM_GETFIRSTVISIBLELINE
    // The arrow at the lower end of the bar.
    let bar = f64::from(200 - 8);
    form.input(&press(bar, 60.0 - 17.0 - 6.0)).unwrap();
    assert_eq!(first(), 1);
    form.input(&wheel(20.0, 10.0, 1)).unwrap();
    assert!(first() > 1);

    let slider = control("msctls_trackbar32", "", WS_TABSTOP, 200.0, 30.0).unwrap();
    form.attach(slider);
    let value = || send(slider, wm::WM_USER, 0, 0);
    form.input(&drag(&[(12.0, 12.0), (60.0, 12.0), (100.0, 12.0)]))
        .unwrap();
    assert!((40..60).contains(&value()), "{}", value());
    let before = value();
    form.input(&keys(&["Right", "Right"])).unwrap();
    assert_eq!(value(), before + 2);
}

/// The objects of COM may be called on any thread.
pub type Heard = Arc<Mutex<Vec<String>>>;

#[implement(IDropSource)]
pub struct Source(pub Heard);

impl IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(&self, is_escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        let what = match (is_escape.as_bool(), keys.0 & MK_LBUTTON.0) {
            (true, _) => "cancel",
            (false, 0) => "drop",
            (false, _) => "on",
        };
        self.0.lock().unwrap().push(what.into());
        match what {
            "cancel" => DRAGDROP_S_CANCEL,
            "drop" => DRAGDROP_S_DROP,
            _ => S_OK,
        }
    }

    fn GiveFeedback(&self, _: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

/// What lies below the real pointer, as another program may.
#[implement(IDropTarget)]
struct Below(Heard);

#[allow(non_snake_case)]
impl IDropTarget_Impl for Below_Impl {
    fn DragEnter(
        &self,
        _: Ref<IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        _: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> nativane_win32::windows::core::Result<()> {
        self.0.lock().unwrap().push("enter".into());
        // SAFETY: a place for the answer.
        unsafe { *effect = DROPEFFECT_COPY };
        Ok(())
    }

    fn DragOver(
        &self,
        _: MODIFIERKEYS_FLAGS,
        _: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> nativane_win32::windows::core::Result<()> {
        self.0.lock().unwrap().push("over".into());
        // SAFETY: a place for the answer.
        unsafe { *effect = DROPEFFECT_COPY };
        Ok(())
    }

    fn DragLeave(&self) -> nativane_win32::windows::core::Result<()> {
        Ok(())
    }

    fn Drop(
        &self,
        _: Ref<IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        _: &POINTL,
        _: *mut DROPEFFECT,
    ) -> nativane_win32::windows::core::Result<()> {
        self.0.lock().unwrap().push("dropped".into());
        Ok(())
    }
}

/// `DoDragDrop` follows the real pointer, and lets go of what it drags once the real button is
/// up, over whatever program is there.
#[test]
fn nothing_is_dragged_out_of_the_widget() {
    let form = Form::new();
    // SAFETY: undone at the end.
    unsafe { OleInitialize(None) }.unwrap();
    let after = form.ui.handle(form.after);
    let [source, below] = [(); 2].map(|()| Heard::default());
    let target: IDropTarget = Below(Arc::clone(&below)).into();
    // SAFETY: takes a handle, and the target lives until it is taken away.
    unsafe { RegisterDragDrop(after, &target) }.unwrap();
    user::bring_to_front(&form.ui, form.window);
    let place = user::middle(after);
    user::move_pointer(place.x, place.y);
    form.ui.settle();
    let way = drag(&[(10.0, 10.0), (50.0, 10.0), (90.0, 10.0)]);
    // The widget has got what it begins with.
    for (begins, captures, input, given) in [
        (wm::WM_MOUSEMOVE, true, &way, "2 of 3 places"),
        (wm::WM_MOUSEMOVE, false, &way, "2 of 3 places"),
        (
            wm::WM_LBUTTONDOWN,
            false,
            &press(10.0, 10.0),
            "1 of 1 click",
        ),
    ] {
        let noted = Arc::clone(&source);
        let is_dragging = Rc::new(Cell::new(false));
        form.logger.act(move |_, message, held, _| {
            let is_drag = message == begins && held.0 & 1 != 0;
            if is_drag && !is_dragging.replace(true) {
                let from: IDropSource = Source(Arc::clone(&noted)).into();
                let mut effect = DROPEFFECT_NONE;
                // SAFETY: the objects live until the call returns.
                let result = unsafe {
                    let data: IDataObject =
                        SHCreateDataObject(None, None, None::<&IDataObject>).unwrap();
                    DoDragDrop(&data, &from, DROPEFFECT_COPY, &mut effect)
                };
                noted.lock().unwrap().push(format!("{result:?}"));
            }
            (message == wm::WM_LBUTTONDOWN && !captures).then_some(0)
        });
        let before = (pointer(), keyboard());
        let result = form.input(input);
        println!("{given}, captures: {captures}: {result:?} {source:?} {below:?}");
        let why = result.unwrap_err().to_string();
        assert!(why.contains("DoDragDrop"), "{why}");
        assert!(why.starts_with(&format!("after {given}")), "{why}");
        let source = std::mem::take(&mut *source.lock().unwrap());
        assert!(!source.iter().any(|line| line == "drop"), "{source:?}");
        assert!(source.iter().any(|line| line == "cancel"), "{source:?}");
        // Not even offered.
        assert_eq!(*below.lock().unwrap(), Vec::<String>::new());
        assert_eq!((pointer(), keyboard()), before);
        // SAFETY: takes nothing.
        assert!(unsafe { GetCapture() }.is_invalid());
    }
    // SAFETY: as above.
    unsafe {
        RevokeDragDrop(after).unwrap();
        OleUninitialize();
    }
}

/// A program of its own, whose window a test puts in front of another. It says what it hears.
#[test]
#[ignore = "another program for the test below"]
fn another_program() {
    let form = Form::new();
    form.ui.app.focus(form.host).unwrap();
    form.ui.settle();
    user::bring_to_front(&form.ui, form.window);
    form.logger.take();
    println!("in front");
    std::io::stdout().flush().unwrap();
    let (tell, told) = channel();
    std::thread::spawn(move || {
        let _ = std::io::stdin().read(&mut [0]);
        let _ = tell.send(());
    });
    // Longer than the other one waits for anything.
    form.ui.wait_for("the end", || told.try_recv().is_ok());
    let mut heard = form.logger.take();
    // F24 has brought it to the front.
    heard.retain(|line| !line.contains(" 87 "));
    println!("heard {heard:?}");
}

struct Other(Child, BufReader<std::process::ChildStdout>);

impl Other {
    fn start() -> Other {
        let program = std::env::current_exe().unwrap();
        let name = "host_input::another_program";
        let mut child = Command::new(program)
            .args(["--exact", name, "--ignored", "--nocapture"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        // SAFETY: takes a number.
        let _ = unsafe { wm::AllowSetForegroundWindow(child.id()) };
        let out = BufReader::new(child.stdout.take().unwrap());
        let mut other = Other(child, out);
        other.line("in front");
        other
    }

    fn line(&mut self, what: &str) -> String {
        let mut line = String::new();
        while !line.contains(what) {
            line.clear();
            assert_ne!(self.1.read_line(&mut line).unwrap(), 0, "no {what}");
        }
        line
    }

    fn heard(mut self) -> String {
        self.0.stdin.take().unwrap().write_all(b"\n").unwrap();
        let line = self.line("heard");
        self.0.wait().unwrap();
        line
    }
}

/// Another program is in front, and has the keyboard of the person. It hears nothing, and
/// stays in front.
#[test]
fn a_window_behind_another_program_gets_it_and_that_program_does_not() {
    let form = Form::new();
    user::bring_to_front(&form.ui, form.window);
    form.ui.app.focus(form.host).unwrap();
    form.ui.settle();
    // SAFETY: takes handles and numbers.
    unsafe {
        let _ = wm::LockSetForegroundWindow(wm::LSFW_UNLOCK);
        let flags = wm::SWP_NOMOVE | wm::SWP_NOSIZE | wm::SWP_NOACTIVATE;
        let window = form.ui.handle(form.window);
        wm::SetWindowPos(window, Some(wm::HWND_NOTOPMOST), 0, 0, 0, 0, flags).unwrap();
    }
    let other = Other::start();
    form.ui.settle();
    form.logger.take();
    // SAFETY: takes nothing.
    let front = || unsafe { wm::GetForegroundWindow() };
    let before = (front(), pointer());
    assert_ne!(before.0, form.ui.handle(form.window));
    // The focus is the one that the window has once it comes to the front.
    form.input(&keys(&["Right"])).unwrap();
    assert!(form.logger.has("key down 27"));
    form.input(&press(30.0, 12.0)).unwrap();
    form.input(&drag(&[(10.0, 12.0), (50.0, 12.0)])).unwrap();
    form.input(&wheel(92.0, 12.0, 1)).unwrap();
    form.input(&keys(&["Left", "Shift+End"])).unwrap();
    form.input(&text("aé")).unwrap();
    for line in [
        "left down 1 c001e Left",
        "left up 0 c0032",
        "wheel ff880000",
        "key down 25",
        "char 61",
        "char e9",
    ] {
        assert!(form.logger.has(line), "{line}: {:?}", form.logger.take());
    }
    assert_eq!((front(), pointer()), before);
    assert_eq!(other.heard().trim(), "heard []");
}

/// The person may be typing in the other window of the application.
#[test]
fn keys_take_no_window_to_the_front() {
    let form = Form::new();
    form.ui.app.focus(form.host).unwrap();
    form.ui.settle();
    let input = form.ui.app.create(WidgetKind::TextInput).unwrap();
    let (front, _) = form.ui.window(&[input]);
    form.ui.app.focus(input).unwrap();
    form.ui.settle();
    user::bring_to_front(&form.ui, front);
    form.logger.take();
    let why = form.refusal(&keys(&["Up"]));
    assert!(why.contains("another window of the application"), "{why}");
    assert_eq!(focus(), form.ui.handle(input));
    form.assert_silent();
}

/// A press gives the widget the focus while another program has the keyboard. It still has it
/// when the person comes back.
#[test]
fn the_focus_stays_when_the_window_comes_to_the_front() {
    let form = Form::new();
    form.ui.app.focus(form.after).unwrap();
    form.ui.settle();
    form.input(&press(1.0, 1.0)).unwrap();
    assert_eq!(focus(), form.logger.window);
    user::bring_to_front(&form.ui, form.window);
    assert_eq!(focus(), form.logger.window);
    assert!(form.ui.is_focused(form.host));
}

/// Nobody waits for the answer any more. What has begun goes on to the release.
#[test]
fn a_drag_that_nobody_waits_for_is_carried_out() {
    let form = Form::new();
    drop(form.begin(&drag(&[(10.0, 10.0), (50.0, 10.0)])).unwrap());
    form.ui
        .wait_for("the release", || form.logger.has("left up"));
    assert_eq!(form.input(&hover(1.0, 1.0)), Ok(()));
}

/// Runs a loop of the program, which the control has outlived, until this is so.
#[track_caller]
fn outlive(logger: &Logger, is_so: impl Fn() -> bool) {
    let since = Instant::now();
    while !is_so() {
        let is_late = since.elapsed() > Duration::from_secs(20);
        assert!(!is_late, "{:?}", logger.take());
        let mut message = wm::MSG::default();
        // SAFETY: the message is there for the call to write into.
        unsafe {
            if wm::PeekMessageW(&mut message, None, 0, 0, wm::PM_REMOVE).as_bool() {
                wm::DispatchMessageW(&message);
            }
        }
    }
}

/// The end of the application, with the button down.
#[test]
fn an_application_that_ends_in_a_press_leaves_nothing_behind() {
    let form = Form::new();
    let before = keyboard();
    let app = form.ui.app.clone();
    form.logger.act(move |_, message, _, _| {
        if message == wm::WM_LBUTTONDOWN {
            app.quit();
        }
        None
    });
    let begun = form.begin(&drag(&[(10.0, 10.0), (50.0, 10.0)])).unwrap();
    let Form { ui, logger, .. } = form;
    ui.wait_for("the end", || ui.app.is_finished());
    drop(ui);
    // It has the application, too.
    logger.act(|_, _, _, _| None);
    outlive(&logger, || logger.has("left up"));
    assert!(begun.result().is_some());
    assert_eq!(keyboard(), before);
}

/// Also while the press or the release is still on its way: whoever has got the one gets the
/// other, and nobody one alone.
#[test]
fn an_application_can_end_at_any_moment_of_a_press() {
    let count = |logger: &Logger, start: &str| {
        let log = logger.log.borrow();
        log.iter().filter(|line| line.starts_with(start)).count()
    };
    let mut ended = [0; 2];
    for moment in 1..40 {
        let form = Form::new();
        let before = keyboard();
        let begun = form.begin(&press(10.0, 10.0)).unwrap();
        let left = Cell::new(moment);
        form.ui.wait_for("the moment", || {
            left.set(left.get() - 1);
            left.get() == 0
        });
        let Form { ui, logger, .. } = form;
        drop(ui);
        assert_eq!(keyboard(), before);
        // All that is in the queue is before this.
        let done = Rc::new(Cell::new(false));
        let note = Rc::clone(&done);
        logger.act(move |_, message, _, _| {
            if message == wm::WM_APP {
                note.set(true);
            }
            None
        });
        post(logger.window, wm::WM_APP, 0, 0);
        outlive(&logger, || done.get());
        let presses = count(&logger, "left down");
        assert_eq!(
            count(&logger, "left up"),
            presses,
            "{moment}: {:?}",
            logger.take()
        );
        assert!(begun.result().is_some());
        assert_eq!(keyboard(), before);
        // SAFETY: takes nothing.
        assert!(unsafe { GetCapture() }.is_invalid());
        ended[presses] += 1;
        // SAFETY: takes a handle.
        unsafe { wm::DestroyWindow(logger.window) }.unwrap();
    }
    assert!(ended[0] > 0 && ended[1] > 0, "{ended:?}");
}

thread_local! {
    /// What a program keeps until its thread ends.
    static KEPT: RefCell<Option<Form>> = const { RefCell::new(None) };
}

unsafe extern "system" fn end_in_a_press(_: *mut c_void) -> u32 {
    let form = Form::new();
    let input = drag(&[(10.0, 10.0), (50.0, 10.0), (90.0, 10.0)]);
    drop(form.begin(&input).unwrap());
    // One message at a time.
    outlive(&form.logger, || form.logger.has("left down"));
    assert!(!form.logger.has("left up"));
    KEPT.set(Some(form));
    0
}

/// Up to Rust 1.97, Windows calls the destructors of these variables while no other thread can
/// end, so nothing may wait for one there.
#[test]
fn an_application_can_end_with_its_thread_in_a_press() {
    // SAFETY: the function needs nothing, and the handle is closed once.
    unsafe {
        let how = THREAD_CREATION_FLAGS(0);
        let thread = CreateThread(None, 0, Some(end_in_a_press), None, how, None).unwrap();
        let ended = WaitForSingleObject(thread, 20_000);
        CloseHandle(thread).unwrap();
        assert_eq!(ended, WAIT_OBJECT_0);
    }
}

/// A host that is higher than what it is in, and a place in it that is out of view.
#[test]
fn a_place_out_of_view_is_scrolled_to() {
    let ui = Ui::new();
    let view = ui.app.create(WidgetKind::ScrollView).unwrap();
    ui.length(view, PropertyId::Height, 200.0);
    let host = ui.app.create(WidgetKind::NativeHost).unwrap();
    ui.length(host, PropertyId::Width, 200.0);
    ui.length(host, PropertyId::Height, 900.0);
    ui.app.append(view, host).unwrap();
    ui.window(&[view]);
    let logger = Logger::new(200.0, 900.0);
    attach(&ui.app, host, logger.window).unwrap();
    ui.settle();
    give(&ui, host, &press(20.0, 800.0)).unwrap();
    assert!(logger.has("left down 1 3200014"), "{:?}", logger.take());
    give(&ui, host, &press(20.0, 10.0)).unwrap();
    assert!(logger.has("left down 1 a0014"), "{:?}", logger.take());
}

/// Whoever waits for the answer, as the inspection does, runs one turn after the other. Each
/// step waits for those of the application, and not for these.
#[test]
fn a_tool_that_follows_the_turns_holds_nothing_up() {
    let form = Form::new();
    let follows =
        move |_: &Application, _: &Result<(), TurnError>| std::ops::ControlFlow::Continue(Ok(()));
    form.ui.app.poster().follow_turns(follows).unwrap();
    let places: Vec<_> = (0..10).map(|n| (10.0 + f64::from(n), 10.0)).collect();
    let begun = Instant::now();
    let input = form.begin(&drag(&places)).unwrap();
    form.ui.wait_for("the end", || input.result().is_some());
    assert_eq!(input.result(), Some(Ok(())));
    // It gave up on each of the twelve steps after a second.
    assert!(begun.elapsed() < Duration::from_secs(6));
}

/// Two requests are two clicks for a control that counts them itself, by their times.
#[test]
fn two_presses_are_no_double_click() {
    let form = Form::new();
    form.input(&press(3.0, 4.0)).unwrap();
    let begun = Instant::now();
    form.input(&press(3.0, 4.0)).unwrap();
    // SAFETY: takes nothing.
    let time = unsafe {
        nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime()
    };
    assert!(begun.elapsed() + Duration::from_millis(50) > Duration::from_millis(time.into()));
    let log = form.logger.take();
    let presses = log.iter().filter(|line| line.starts_with("left down"));
    assert_eq!(presses.count(), 2, "{log:?}");
    assert!(!log.iter().any(|line| line.starts_with("left again")));
}
