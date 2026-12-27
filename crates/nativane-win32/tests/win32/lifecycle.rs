//! How applications begin, run and end.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use nativane_core::{Action, Application, EventKind, NodeId, PropertyId, TurnError, WidgetKind};
use nativane_win32::RunError;
use nativane_win32::windows::Win32::Foundation::HWND;
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::VK_TAB;
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;

use crate::input::{bring_to_front, press};
use crate::support::{Ui, alone, handled, post};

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

#[test]
fn a_kind_without_a_control_is_an_error() {
    let _alone = alone();
    let result = nativane_win32::run(|app| {
        let window = app.create(WidgetKind::Window)?;
        let input = app.create(WidgetKind::TextInput)?;
        app.append(window, input)?;
        Ok(())
    });
    let Err(RunError::Turn(TurnError::Apply(error))) = result else {
        panic!("{result:?}");
    };
    assert_eq!(error.to_string(), "the Win32 backend has no TextInput yet");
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
