//! How applications begin, run and end.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use nativane_core::{Action, Application, EventKind, NodeId, PropertyId, WidgetKind};
use nativane_win32::windows::Win32::Foundation::{HWND, LPARAM};
use nativane_win32::windows::Win32::UI::Controls::BCM_GETIDEALSIZE;
use nativane_win32::windows::Win32::UI::HiDpi::{
    AreDpiAwarenessContextsEqual, DPI_AWARENESS_CONTEXT,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, DPI_AWARENESS_CONTEXT_UNAWARE,
    GetThreadDpiAwarenessContext, SetThreadDpiAwarenessContext,
};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::VK_TAB;
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::windows::core::{BOOL, w};

use crate::support::{Ui, alone, client, handled, post, send, thread};
use crate::user::{bring_to_front, press};

/// Closing the last window ends `run` and not the process, as often as one likes
/// and on any thread.
#[test]
fn one_application_runs_after_the_other() {
    let _alone = alone();
    let once = || {
        let closed = Rc::new(Cell::new(0));
        let count = Rc::clone(&closed);
        nativane_win32::run(move |app| {
            let window = app.create(WidgetKind::Window)?;
            let label = app.create(WidgetKind::Label)?;
            app.set(label, PropertyId::Text, "Closes at once")?;
            app.append(window, label)?;
            app.set_handler(window, EventKind::Closed, move |_| {
                count.set(count.get() + 1)
            })?;
            app.poster().post(move |app| handled(app.close(window)))?;
            Ok(())
        })
        .unwrap();
        assert_eq!(closed.get(), 1);
    };
    once();
    once();
    std::thread::scope(|scope| scope.spawn(once).join()).unwrap();
}

type BoxError = Box<dyn std::error::Error + Send + Sync>;

fn is_thread(awareness: DPI_AWARENESS_CONTEXT) -> bool {
    // SAFETY: takes numbers.
    unsafe { AreDpiAwarenessContextsEqual(GetThreadDpiAwarenessContext(), awareness) }.as_bool()
}

fn be_unaware() {
    // SAFETY: takes a constant.
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_UNAWARE) };
}

/// A Window that closes at once, after `first` has run in a turn.
fn closing_at_once(app: &Application, first: fn()) -> Result<(), BoxError> {
    let window = app.create(WidgetKind::Window)?;
    app.poster().post(move |app| {
        first();
        handled(app.close(window));
    })?;
    Ok(())
}

fn note_aware() {
    assert!(is_thread(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2));
}

#[test]
fn the_thread_has_its_awareness_of_the_scale_again_after_run() {
    let _alone = alone();
    be_unaware();
    for _ in 0..2 {
        nativane_win32::run(|app| closing_at_once(app, note_aware)).unwrap();
        assert!(is_thread(DPI_AWARENESS_CONTEXT_UNAWARE));
    }
    // A panic of a handler leaves `run`, with the Window still there.
    let panics = std::panic::catch_unwind(|| {
        nativane_win32::run(|app| closing_at_once(app, || panic!("of the test")))
    });
    assert!(panics.is_err());
    assert!(is_thread(DPI_AWARENESS_CONTEXT_UNAWARE));
}

/// It is aware from one step to the next, as the program asks for what the Window has.
#[test]
fn the_thread_has_its_awareness_of_the_scale_again_after_the_last_step() {
    let _alone = alone();
    be_unaware();
    let (app, win32) = nativane_win32::application().unwrap();
    closing_at_once(&app, note_aware).unwrap();
    let at_once = Some(Duration::ZERO);
    let deadline = Instant::now() + Duration::from_secs(10);
    while nativane_win32::step_application(&app, &win32, at_once).unwrap() {
        note_aware();
        assert!(Instant::now() < deadline, "the Window does not close");
    }
    assert!(is_thread(DPI_AWARENESS_CONTEXT_UNAWARE));
}

/// Of several on a thread, the last one that ends or goes gives it back.
#[test]
fn an_application_that_never_runs_gives_the_awareness_back_as_it_goes() {
    let _alone = alone();
    be_unaware();
    let first = nativane_win32::application().unwrap();
    nativane_win32::run(|app| closing_at_once(app, note_aware)).unwrap();
    note_aware();
    let second = nativane_win32::application().unwrap();
    drop(first);
    note_aware();
    drop(second);
    assert!(is_thread(DPI_AWARENESS_CONTEXT_UNAWARE));
}

/// The button in the title bar asks; the window stays until the application says.
#[test]
fn the_user_asks_to_close() {
    let ui = Ui::new();
    let (window, _) = ui.window(&[]);
    ui.length(window, PropertyId::Height, 100.0);
    let asked = Rc::new(Cell::new(0));
    let count = Rc::clone(&asked);
    let handler = move |_: &_| count.set(count.get() + 1);
    handled(
        ui.app
            .set_handler(window, EventKind::CloseRequested, handler),
    );
    ui.settle();
    let handle = ui.handle(window);
    post(handle, wm::WM_SYSCOMMAND, wm::SC_CLOSE as usize, 0);
    ui.wait_for("the question", || asked.get() == 1);
    // SAFETY: takes a handle.
    let is_there = |handle: HWND| unsafe { wm::IsWindow(Some(handle)) }.as_bool();
    assert!(is_there(handle));
    handled(ui.app.remove_handler(window, EventKind::CloseRequested));
    ui.app.perform(window, &Action::Close).unwrap();
    nativane_win32::run_application(&ui.app, &ui.win32).unwrap();
    assert!(ui.app.is_finished() && !is_there(handle));
}

/// A tool may ask every window of a process to close, also the one that nobody
/// sees, which is how other threads wake the loop.
#[test]
fn the_window_that_nobody_sees_does_not_close() {
    let ui = Ui::new();
    let (window, _) = ui.window(&[]);
    ui.length(window, PropertyId::Height, 100.0);
    let asked = Rc::new(Cell::new(0));
    let count = Rc::clone(&asked);
    let handler = move |_: &_| count.set(count.get() + 1);
    handled(
        ui.app
            .set_handler(window, EventKind::CloseRequested, handler),
    );
    ui.settle();
    let all = own_windows();
    assert_eq!(all.len(), 2, "the Window and the hidden one");
    // SAFETY: takes a handle.
    let is_there = |handle: HWND| unsafe { wm::IsWindow(Some(handle)) }.as_bool();
    for &handle in &all {
        send(handle, wm::WM_CLOSE, 0, 0);
        assert!(is_there(handle), "WM_CLOSE has destroyed a window");
        send(handle, wm::WM_SYSCOMMAND, wm::SC_CLOSE as usize, 0);
        assert!(is_there(handle), "SC_CLOSE has destroyed a window");
    }
    // The Window asks the application, as ever.
    ui.wait_for("the question", || asked.get() > 0);
}

/// The top-level windows of this thread that are the backend's.
fn own_windows() -> Vec<HWND> {
    unsafe extern "system" fn look(window: HWND, all: LPARAM) -> BOOL {
        let mut name = [0; 64];
        // SAFETY: the slice is there for the call to write into.
        let length = unsafe { wm::GetClassNameW(window, &mut name) };
        if String::from_utf16_lossy(&name[..length as usize]) == "Nativane.Window" {
            // SAFETY: the pointer to the variable below, which outlives the
            // enumeration.
            unsafe { (*(all.0 as *mut Vec<HWND>)).push(window) };
        }
        true.into()
    }
    let mut all: Vec<HWND> = Vec::new();
    let place = LPARAM(&raw mut all as isize);
    // SAFETY: the pointer is valid until the call returns.
    let _ = unsafe { wm::EnumThreadWindows(thread(), Some(look), place) };
    all
}

#[test]
fn a_window_is_shown_and_hidden() {
    let ui = Ui::new();
    let [one, two] = ["One", "Two"].map(|text| ui.text(WidgetKind::Button, text));
    let (window, _) = ui.window(&[one, two]);
    ui.length(window, PropertyId::Width, 300.0);
    ui.set(window, PropertyId::Visible, false);
    ui.settle();
    let handle = ui.handle(window);
    let is_hidden = || {
        // SAFETY: takes a handle.
        assert!(!unsafe { wm::IsWindowVisible(handle) }.as_bool());
        for node in [window, one, two] {
            assert_eq!(ui.app.observe(node).unwrap(), None);
        }
        // Nothing is shown that could be out of date.
        assert_eq!(ui.app.is_current(window), Ok(true));
    };
    is_hidden();
    // What cannot be seen cannot have the focus, and does not get it later.
    handled(ui.app.focus(two));
    ui.settle();

    ui.set(window, PropertyId::Visible, true);
    ui.settle();
    // SAFETY: takes a handle.
    assert!(unsafe { wm::IsWindowVisible(handle) }.as_bool());
    assert_eq!(ui.app.is_current(window), Ok(true));
    let [outer, first, second] = [window, one, two].map(|node| ui.observe(node).frame);
    assert_eq!(outer.width, 300.0);
    assert_eq!(f64::from(client(handle).0), 300.0);
    assert!(first.width > 0.0 && first.height > 0.0, "{first:?}");
    assert_eq!(second.y, first.y + first.height);
    assert!(!ui.is_focused(one) && !ui.is_focused(two));
    handled(ui.app.focus(two));
    ui.settle();
    assert!(ui.is_focused(two));

    ui.set(window, PropertyId::Visible, false);
    ui.settle();
    is_hidden();
    // What changes meanwhile is there when the window is back.
    ui.set(one, PropertyId::Text, "A much longer text than before");
    ui.settle();
    is_hidden();

    ui.set(window, PropertyId::Visible, true);
    ui.settle();
    assert_eq!(ui.app.is_current(window), Ok(true));
    assert!(ui.observe(one).frame.width > first.width);
    assert_eq!(ui.observe(two).frame, second);
    // Windows remembers the focus of a window that is hidden as a whole.
    assert!(ui.is_focused(two) && !ui.is_focused(one));
}

/// The windows of an application that is dropped are gone, without a loop.
#[test]
fn a_dropped_application_leaves_nothing() {
    let ui = Ui::new();
    let button = ui.text(WidgetKind::Button, "Gone soon");
    let (window, _) = ui.window(&[button]);
    ui.settle();
    let (window, button) = (ui.handle(window), ui.handle(button));
    drop(ui);
    // SAFETY: takes handles.
    let is_there = |handle: HWND| unsafe { wm::IsWindow(Some(handle)) }.as_bool();
    assert!(!is_there(window) && !is_there(button));
}

/// Work without an end keeps waiting neither the keyboard nor the timers of Windows,
/// which come after the input and the drawing.
#[test]
fn a_flood_of_posted_work_lets_windows_draw() {
    static LABEL: Mutex<Option<NodeId>> = Mutex::new(None);
    static TURNS: AtomicU32 = AtomicU32::new(0);
    static IS_OVER: AtomicBool = AtomicBool::new(false);

    /// Posts the next, so that there is always a turn to run.
    fn step(app: &Application) {
        let turns = TURNS.fetch_add(1, Ordering::SeqCst) + 1;
        let label = LABEL.lock().unwrap().unwrap();
        handled(app.set(label, PropertyId::Text, turns.to_string()));
        if !IS_OVER.load(Ordering::SeqCst) {
            app.poster().post(step).unwrap();
        }
    }

    let ui = Ui::new();
    let label = ui.text(WidgetKind::Label, "0");
    ui.length(label, PropertyId::Width, 80.0);
    let button = ui.text(WidgetKind::Button, "Button");
    let (window, _) = ui.window(&[label, button]);
    ui.settle();
    bring_to_front(&ui, window);
    *LABEL.lock().unwrap() = Some(label);
    let shown = ui.picture(label);
    let ticks = Rc::new(Cell::new(0));
    TICKS.set(Some(Rc::clone(&ticks)));
    // SAFETY: the timer belongs to this thread, as does the function.
    let timer = unsafe { wm::SetTimer(None, 0, 10, Some(tick)) };
    ui.app.poster().post(step).unwrap();
    ui.wait_for("timers", || ticks.get() >= 10);
    press(&[], VK_TAB);
    ui.wait_for("the focus", || ui.is_focused(button));
    // SAFETY: the timer belongs to this thread.
    unsafe { wm::KillTimer(None, timer) }.unwrap();
    TICKS.take();
    let turns = TURNS.load(Ordering::SeqCst);
    assert!(turns >= 10, "{turns} turns");
    IS_OVER.store(true, Ordering::SeqCst);
    ui.settle();
    assert!(ui.picture(label) != shown);
}

thread_local! {
    /// How often the timer of a test has come.
    static TICKS: Cell<Option<Rc<Cell<u32>>>> = const { Cell::new(None) };
}

unsafe extern "system" fn tick(_: HWND, _: u32, _: usize, _: u32) {
    let ticks = TICKS.take();
    if let Some(ticks) = &ticks {
        ticks.set(ticks.get() + 1);
    }
    TICKS.set(ticks);
}

/// `PostQuitMessage` by a library ends the application, with its handlers.
#[test]
fn a_quit_message_closes_the_windows() {
    let ui = Ui::new();
    let (window, _) = ui.window(&[]);
    ui.length(window, PropertyId::Height, 100.0);
    let closed = Rc::new(Cell::new(false));
    let own = Rc::clone(&closed);
    handled(
        ui.app
            .set_handler(window, EventKind::Closed, move |_| own.set(true)),
    );
    ui.settle();
    // SAFETY: takes a number.
    unsafe { wm::PostQuitMessage(3) };
    nativane_win32::run_application(&ui.app, &ui.win32).unwrap();
    assert!(closed.get());
}

/// A program with a loop of its own, such as another toolkit.
#[test]
fn a_foreign_loop_runs_the_turns() {
    let ui = Ui::new();
    let label = ui.text(WidgetKind::Label, "");
    ui.window(&[label]);
    let mut message = wm::MSG::default();
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut step = 0;
    while step < 5 {
        assert!(Instant::now() < deadline, "no turn runs");
        // SAFETY: `message` is there for the call to write into.
        unsafe {
            let _ = wm::GetMessageW(&mut message, None, 0, 0);
            wm::DispatchMessageW(&message);
        }
        if !ui.app.is_turn_requested() {
            step += 1;
            ui.set(label, PropertyId::Text, step.to_string());
        }
    }
    assert_eq!(ui.win32.take_errors(), []);
}

/// Whether a button that is made now, as the library of an extension makes its own,
/// is one of today: only version 6 of the Common Controls says what size it would like.
fn makes_current_buttons() -> bool {
    let mut size = [0_i32; 2];
    // SAFETY: the texts are constants, the message writes two numbers to `size`, which
    // lives until it returns, and the button is destroyed once.
    unsafe {
        let button = wm::CreateWindowExW(
            wm::WINDOW_EX_STYLE(0),
            w!("BUTTON"),
            w!("More"),
            wm::WS_CHILD,
            0,
            0,
            0,
            0,
            Some(wm::HWND_MESSAGE),
            None,
            None,
            None,
        )
        .unwrap();
        let place = LPARAM((&raw mut size) as isize);
        let is_known = wm::SendMessageW(button, BCM_GETIDEALSIZE, None, Some(place));
        wm::DestroyWindow(button).unwrap();
        is_known.0 == 1
    }
}

/// The library of an extension need not ask for the current look: a thread with an
/// application with a loop of its own has it, from then on.
#[test]
fn what_an_extension_makes_has_the_current_look() {
    let _alone = alone();
    // Threads of their own, which nothing has given the look before.
    std::thread::spawn(|| {
        assert!(!makes_current_buttons(), "the tests have no manifest");
        let first = nativane_win32::application().unwrap();
        let second = nativane_win32::application().unwrap();
        assert!(makes_current_buttons(), "between two calls of the library");
        // A window of the program, made while the applications live, as one around a
        // widget of theirs may be: it keeps the look that it was made with.
        // SAFETY: the texts are constants.
        let window = unsafe {
            wm::CreateWindowExW(
                wm::WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("outlives"),
                wm::WS_CHILD,
                0,
                0,
                0,
                0,
                Some(wm::HWND_MESSAGE),
                None,
                None,
                None,
            )
        }
        .unwrap();
        drop(first);
        drop(second);
        // SAFETY: takes numbers, and the window was just made, and is destroyed once.
        unsafe {
            wm::SendMessageW(window, wm::WM_GETTEXTLENGTH, None, None);
            wm::DestroyWindow(window).unwrap();
        }
        assert!(makes_current_buttons(), "it stays");

        nativane_win32::run(|app| {
            assert!(makes_current_buttons(), "while the interface is built");
            let window = app.create(WidgetKind::Window)?;
            app.poster().post(move |app| {
                assert!(makes_current_buttons(), "in a turn");
                handled(app.close(window));
            })?;
            Ok(())
        })
        .unwrap();
    })
    .join()
    .unwrap();

    // Within a program with a loop of its own, only while the library has the turn.
    std::thread::spawn(|| {
        let running = nativane_win32::start(|app| {
            assert!(makes_current_buttons(), "while the interface is built");
            app.create(WidgetKind::Window)?;
            Ok(())
        })
        .unwrap();
        assert!(!makes_current_buttons(), "that program says how it looks");
        running.quit();
    })
    .join()
    .unwrap();
}
