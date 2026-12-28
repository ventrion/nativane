//! The user, or somebody else, changes the size of a window.

use crate::common::resize::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use nativane_core::{Application, PropertyId};
use nativane_win32::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use nativane_win32::windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;

use crate::support::{Ui, client, is_dragging, is_in_menu, post, thread};
use crate::user::bring_to_front;

/// Asks for a size of the window with its frame, as programs that arrange windows
/// do.
fn ask(window: HWND, width: i32, height: i32) {
    let flags = wm::SWP_NOMOVE | wm::SWP_NOZORDER | wm::SWP_NOACTIVATE;
    // SAFETY: takes a handle and numbers.
    unsafe { wm::SetWindowPos(window, None, 0, 0, width, height, flags) }.unwrap();
}

#[test]
fn a_window_is_never_smaller_than_its_content_needs() {
    let ui = Ui::new();
    let (window, label, button) = wrapping(&ui);
    let handle = ui.handle(window);
    let bottom = |node| {
        let frame = ui.observe(node).window_frame;
        frame.y + frame.height
    };
    ask(handle, 10, 10);
    ui.settle();
    let (width, height) = client(handle);
    assert!((60..200).contains(&width), "{width}");
    assert_eq!(f64::from(height), bottom(button));
    let wrapped = ui.observe(label).frame.height;

    // Wider and lower in one step: the old minimum height does not hold.
    ask(handle, 900, 10);
    ui.settle();
    assert!(ui.observe(label).frame.height < wrapped);
    assert_eq!(f64::from(client(handle).1), bottom(button));
    // Without another width the minimum height does not change, but holds.
    ask(handle, 1000, 10);
    ui.settle();
    assert_eq!(f64::from(client(handle).1), bottom(button));

    // The content grows, and the window with it.
    ui.set(
        label,
        PropertyId::Text,
        format!("{WORDS}\n\n\n{WORDS}").as_str(),
    );
    ui.settle();
    assert_eq!(f64::from(client(handle).1), bottom(button));
}

#[test]
fn a_maximized_window_keeps_its_size_and_tells_it() {
    let ui = Ui::new();
    let (window, _, _) = wrapping(&ui);
    let handle = ui.handle(window);
    // SAFETY: takes a handle.
    let _ = unsafe { wm::ShowWindow(handle, wm::SW_MAXIMIZE) };
    ui.settle();
    let size = client(handle);
    assert_eq!(ui.observe(window).frame.width, f64::from(size.0));
    ui.length(window, PropertyId::Width, 320.0);
    ui.length(window, PropertyId::Height, 210.0);
    let action = nativane_core::Action::Resize {
        width: Some(300.0),
        height: None,
    };
    ui.settle();
    ui.app.perform(window, &action).unwrap();
    ui.settle();
    assert_eq!(client(handle), size);
    assert_eq!(ui.observe(window).frame.width, f64::from(size.0));
    // Restored, it has the size that was asked for meanwhile.
    // SAFETY: takes a handle.
    let _ = unsafe { wm::ShowWindow(handle, wm::SW_RESTORE) };
    ui.settle();
    assert_eq!(client(handle), (320, 210));
    assert_eq!(ui.observe(window).frame.width, 320.0);
}

#[test]
fn a_minimized_window_keeps_its_content_and_can_be_looked_at() {
    let ui = Ui::new();
    // A button below the pointer looks different.
    // SAFETY: takes numbers.
    unsafe { wm::SetCursorPos(0, 0) }.unwrap();
    let (window, label, _) = wrapping(&ui);
    let handle = ui.handle(window);
    let before = (ui.observe(window), ui.observe(label));
    let picture = ui.picture(label);
    let whole = ui.picture(window);
    // SAFETY: takes a handle.
    let _ = unsafe { wm::ShowWindow(handle, wm::SW_MINIMIZE) };
    ui.settle();
    assert_eq!((ui.observe(window), ui.observe(label)), before);
    assert!(picture == ui.picture(label), "the picture has changed");
    // Also where no control is, and in the corners of the button.
    assert!(whole == ui.picture(window), "the window looks different");
    ui.length(window, PropertyId::Width, 320.0);
    ui.settle();
    // SAFETY: takes a handle.
    let _ = unsafe { wm::ShowWindow(handle, wm::SW_RESTORE) };
    ui.settle();
    assert_eq!(client(handle).0, 320);
    assert_eq!(ui.observe(label).frame.width, 320.0);
}

/// Work that waits for the next turn, and what `look` has said when it has run:
/// whether it has, and whether the loop that the test means was under way.
fn waiting_work(
    ui: &Ui,
    look: impl Fn() -> bool + Send + 'static,
) -> (Arc<AtomicBool>, Arc<AtomicBool>) {
    let (has_run, was_inside) = (Arc::default(), Arc::default());
    let (ran, inside) = (Arc::clone(&has_run), Arc::clone(&was_inside));
    let work = move |_: &Application| {
        AtomicBool::store(&inside, look(), Ordering::SeqCst);
        AtomicBool::store(&ran, true, Ordering::SeqCst);
    };
    ui.app.poster().post(work).unwrap();
    (has_run, was_inside)
}

/// The loop of the backend has taken the message that asked for the turn when
/// the loop of Windows begins, and the core does not ask again. Posted messages
/// come before input, so this is what a click on the title bar meets while turns
/// follow each other.
#[test]
fn a_waiting_turn_runs_while_the_user_drags_the_border() {
    let ui = Ui::new();
    let (window, _, _) = wrapping(&ui);
    bring_to_front(&ui, window);
    let own = thread();
    let (has_run, was_inside) = waiting_work(&ui, move || is_dragging(own));
    let ran = Arc::clone(&has_run);
    drag(&ui, window, move |_| until(|| ran.load(Ordering::SeqCst)));
    ui.wait_for("the work", || {
        has_run.load(Ordering::SeqCst) && !is_dragging(own)
    });
    assert!(
        was_inside.load(Ordering::SeqCst),
        "it has waited for the user"
    );
}

#[test]
fn a_waiting_turn_runs_while_a_menu_is_open() {
    let ui = Ui::new();
    let (window, _, _) = wrapping(&ui);
    bring_to_front(&ui, window);
    let (own, handle) = (thread(), ui.handle(window));
    let (has_run, was_inside) = waiting_work(&ui, move || is_in_menu(own));
    // The menu of the window, as Alt and Space open it.
    post(handle, wm::WM_SYSCOMMAND, wm::SC_KEYMENU as usize, 32);
    let (ran, handle) = (Arc::clone(&has_run), handle.0 as isize);
    std::thread::spawn(move || {
        until(|| is_in_menu(own));
        // Else the test would not end.
        let result = std::panic::catch_unwind(|| until(|| ran.load(Ordering::SeqCst)));
        post(HWND(handle as *mut _), wm::WM_CANCELMODE, 0, 0);
        result.unwrap();
    });
    ui.wait_for("the work", || {
        has_run.load(Ordering::SeqCst) && !is_in_menu(own)
    });
    assert!(
        was_inside.load(Ordering::SeqCst),
        "it has waited for the user"
    );
}

/// Whether the loop of [`run_a_loop`] is under way, and whether it may end.
static IS_IN_LOOP: AtomicBool = AtomicBool::new(false);
static IS_LOOP_OVER: AtomicBool = AtomicBool::new(false);

const RUN_A_LOOP: u32 = wm::WM_APP + 100;

/// A loop of which Windows tells nobody, as that of a dialog that a widget opens,
/// or of a program with a loop of its own.
unsafe extern "system" fn run_a_loop(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if message != RUN_A_LOOP {
        // SAFETY: with what this function was called with.
        return unsafe { DefSubclassProc(window, message, wparam, lparam) };
    }
    IS_IN_LOOP.store(true, Ordering::SeqCst);
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut taken = wm::MSG::default();
    // The timer of the test wakes it.
    while !IS_LOOP_OVER.load(Ordering::SeqCst) && Instant::now() < deadline {
        // SAFETY: `taken` is there for the call to write into.
        unsafe {
            let _ = wm::GetMessageW(&mut taken, None, 0, 0);
            wm::DispatchMessageW(&taken);
        }
    }
    IS_IN_LOOP.store(false, Ordering::SeqCst);
    LRESULT(0)
}

#[test]
fn a_waiting_turn_runs_in_a_loop_of_somebody_else() {
    let ui = Ui::new();
    let (_, _, button) = wrapping(&ui);
    let button = ui.handle(button);
    // SAFETY: the procedure is a function of this module, and the button goes
    // with the test.
    unsafe { SetWindowSubclass(button, Some(run_a_loop), 7, 0) }.unwrap();
    let (has_run, was_inside) = waiting_work(&ui, || {
        IS_LOOP_OVER.store(true, Ordering::SeqCst);
        IS_IN_LOOP.load(Ordering::SeqCst)
    });
    post(button, RUN_A_LOOP, 0, 0);
    ui.wait_for("the work", || has_run.load(Ordering::SeqCst));
    assert!(
        was_inside.load(Ordering::SeqCst),
        "it has waited for the loop"
    );
    ui.settle();
}

/// A panic must not go through Windows, but it is not lost either.
#[test]
fn a_panic_in_the_loop_of_windows_leaves_run() {
    let ui = Ui::new();
    let (window, _, _) = wrapping(&ui);
    bring_to_front(&ui, window);
    let poster = ui.app.poster();
    drag(&ui, window, move |_| {
        let _ = poster.post(|_| panic!("on purpose"));
    });
    let run = std::panic::AssertUnwindSafe(|| nativane_win32::run_application(&ui.app, &ui.win32));
    let panic = std::panic::catch_unwind(run).unwrap_err();
    assert_eq!(panic.downcast_ref::<&str>(), Some(&"on purpose"));
    assert!(!is_dragging(thread()));
    // The application is as good as before.
    ui.settle();
}
