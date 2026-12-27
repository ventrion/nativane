//! The user, or somebody else, changes the size of a window.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::time::{Duration, Instant};

use nativane_core::{Align, Application, NodeId, PropertyId, WidgetKind};
use nativane_win32::windows::Win32::Foundation::HWND;
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{VK_RETURN, VK_RIGHT};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::windows::core::BOOL;

use crate::support::{Ui, client, is_dragging, outer, post, thread};

const WORDS: &str = "words that fit in one line only if the window is wide enough for them";

/// A window with a text that wraps, and a button below it.
fn wrapping(ui: &Ui) -> (NodeId, NodeId, NodeId) {
    let label = ui.text(WidgetKind::Label, WORDS);
    let button = ui.text(WidgetKind::Button, "Below");
    let (window, column) = ui.window(&[label, button]);
    ui.set(column, PropertyId::Align, Align::Stretch);
    ui.length(window, PropertyId::Width, 200.0);
    ui.settle();
    (window, label, button)
}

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
    let (window, label, _) = wrapping(&ui);
    let handle = ui.handle(window);
    let before = (ui.observe(window), ui.observe(label));
    let picture = ui.picture(label);
    // SAFETY: takes a handle.
    let _ = unsafe { wm::ShowWindow(handle, wm::SW_MINIMIZE) };
    ui.settle();
    assert_eq!((ui.observe(window), ui.observe(label)), before);
    assert!(picture == ui.picture(label), "the picture has changed");
    ui.length(window, PropertyId::Width, 320.0);
    ui.settle();
    // SAFETY: takes a handle.
    let _ = unsafe { wm::ShowWindow(handle, wm::SW_RESTORE) };
    ui.settle();
    assert_eq!(client(handle).0, 320);
    assert_eq!(ui.observe(label).frame.width, 320.0);
}

/// Does something while the user drags the border of a window. The loop is that of
/// Windows then, and `during` runs on a thread of its own. It gets a function that
/// sends a key to the window. Afterwards the user lets go.
fn drag(ui: &Ui, window: NodeId, during: impl FnOnce(&dyn Fn(u16)) + Send + 'static) {
    let (own, handle) = (thread(), ui.handle(window));
    // "Size" in the menu of the window: the arrow keys move the border.
    post(handle, wm::WM_SYSCOMMAND, wm::SC_SIZE as usize, 0);
    let handle = handle.0 as isize;
    std::thread::spawn(move || {
        until(|| is_dragging(own));
        let key = |key: u16| post(HWND(handle as *mut _), wm::WM_KEYDOWN, key.into(), 1);
        // Else the test would not end.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| during(&key)));
        key(VK_RETURN.0);
        result.unwrap();
    });
}

/// Waits on another thread.
#[track_caller]
fn until(is_done: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !is_done() {
        assert!(Instant::now() < deadline, "it does not happen");
        std::thread::yield_now();
    }
}

/// Has windows show their content while they are dragged, and not only an outline,
/// as Windows Server does by default. Not beyond the test.
struct FullDrag(BOOL);

impl FullDrag {
    fn new() -> FullDrag {
        let mut before = BOOL::from(true);
        let flags = wm::SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
        let place = Some((&raw mut before).cast());
        // SAFETY: `before` is there for the call to write into.
        unsafe { wm::SystemParametersInfoW(wm::SPI_GETDRAGFULLWINDOWS, 0, place, flags) }.unwrap();
        FullDrag::set(true);
        FullDrag(before)
    }

    fn set(is_full: bool) {
        let flags = wm::SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
        let is_full = is_full.into();
        // SAFETY: takes a number.
        let _ =
            unsafe { wm::SystemParametersInfoW(wm::SPI_SETDRAGFULLWINDOWS, is_full, None, flags) };
    }
}

impl Drop for FullDrag {
    fn drop(&mut self) {
        FullDrag::set(self.0.as_bool());
    }
}

/// Neither the layout nor the turns wait for the user to let go of the border.
#[test]
fn the_interface_goes_on_while_the_user_drags_the_border() {
    let ui = Ui::new();
    let _full = FullDrag::new();
    let (window, label, _) = wrapping(&ui);
    let before = outer(ui.handle(window));
    let (own, handle, poster) = (thread(), ui.handle(window).0 as isize, ui.app.poster());
    let is_over = Arc::new(AtomicBool::new(false));
    let done = Arc::clone(&is_over);
    drag(&ui, window, move |key| {
        for _ in 0..6 {
            key(VK_RIGHT.0);
        }
        // Turns run in the loop of Windows, and the text is as wide as the window
        // is by then.
        let width = Arc::new(AtomicI32::new(0));
        until(|| {
            let seen = Arc::clone(&width);
            seen.store(0, Ordering::SeqCst);
            let look = move |app: &Application| {
                assert!(is_dragging(own));
                let now = client(HWND(handle as *mut _)).0;
                let text = app.observe(label).unwrap().unwrap().frame;
                assert_eq!(text.width, f64::from(now));
                seen.store(now, Ordering::SeqCst);
            };
            poster.post(look).unwrap();
            until(|| width.load(Ordering::SeqCst) > 0);
            width.load(Ordering::SeqCst) > 210
        });
        done.store(true, Ordering::SeqCst);
    });
    ui.wait_for("the drag ends", || {
        is_over.load(Ordering::SeqCst) && !is_dragging(own)
    });
    ui.settle();
    let after = outer(ui.handle(window));
    assert!(after.right - after.left > before.right - before.left);
    assert_eq!(after.left, before.left);
}

/// A panic must not go through Windows, but it is not lost either.
#[test]
fn a_panic_in_the_loop_of_windows_leaves_run() {
    let ui = Ui::new();
    let (window, _, _) = wrapping(&ui);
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
