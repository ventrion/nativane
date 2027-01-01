//! How applications begin, run and end.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nativane_appkit::objc2_app_kit::{
    NSApplicationActivationPolicy, NSEvent, NSEventMask, NSEventModifierFlags, NSEventType, NSView,
    NSWindowOcclusionState,
};
use nativane_core::{Action, Application, EventKind, NodeId, PropertyId, WidgetKind};
use objc2::rc::{Retained, Weak};
use objc2::runtime::NSObject;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_core_foundation::{CFRunLoop, kCFRunLoopDefaultMode};
use objc2_foundation::{NSDate, NSDefaultRunLoopMode, NSPoint, NSRect, NSRunLoop, NSSize};

use crate::support::{
    Key, Ui, counter, handled, in_its_own_process, is_on_screen, main_thread, platform,
    press_in_menu, repeat, wait_without_a_loop,
};

crate::tests![
    one_application_runs_after_the_other,
    another_thread_is_refused,
    the_user_asks_to_close,
    quit_in_the_menu_asks_every_window,
    a_window_is_shown_and_hidden,
    a_dropped_application_leaves_nothing,
    a_window_destroyed_outside_the_loop_is_closed_by_run,
    a_flood_of_posted_work_holds_up_neither_input_nor_drawing,
    a_request_of_another_thread_wakes_the_loop,
    who_stops_the_loop_closes_the_windows,
    who_stops_the_loop_in_a_handler_closes_the_windows,
    a_step_ends_in_time_after_a_loop_in_a_handler,
    a_step_ends_in_time_after_a_loop_in_a_timer,
    no_event_is_left_when_the_loop_has_ended,
    what_holds_only_for_a_moment_does_not_end_the_application,
    a_panic_in_a_handler_leaves_run,
    a_foreign_loop_runs_the_turns,
    a_loop_that_polls_runs_the_turns,
    a_loop_that_polls_for_events_runs_the_turns,
    quit_without_a_window_ends_run_and_not_the_process,
    quit_with_a_dialog_that_nobody_has_opened_ends_run,
    an_application_of_a_user_comes_to_the_front,
    the_edit_menu_has_the_keys_for_the_clipboard,
    a_closed_window_is_off_the_screen_when_run_returns,
    what_a_turn_autoreleases_goes_with_it,
];

/// The functions that need a process of their own.
pub const CHILDREN: &[crate::support::Test] = &[
    ("quit_without_a_window", quit_without_a_window),
    (
        "quit_without_a_window_in_steps",
        quit_without_a_window_in_steps,
    ),
    ("quit_with_an_unopened_dialog", quit_with_an_unopened_dialog),
    ("come_to_the_front", come_to_the_front),
    ("use_the_edit_menu", crate::text_input::use_the_edit_menu),
];

/// Closing the last window ends `run` and not the process, as often as one likes.
fn one_application_runs_after_the_other() {
    for _ in 0..3 {
        let (closed, count) = counter();
        nativane_appkit::run(move |app| {
            let window = app.create(WidgetKind::Window)?;
            let label = app.create(WidgetKind::Label)?;
            app.set(label, PropertyId::Text, "Closes at once")?;
            app.append(window, label)?;
            app.set_handler(window, EventKind::Closed, move |_| count())?;
            app.poster().post(move |app| handled(app.close(window)))?;
            Ok(())
        })
        .unwrap();
        assert_eq!(closed.get(), 1);
        assert!(!platform().isRunning());
    }
    // In the background it has no place in the Dock.
    let policy = platform().activationPolicy();
    assert_eq!(policy, NSApplicationActivationPolicy::Accessory);
}

fn another_thread_is_refused() {
    let other = std::thread::spawn(|| {
        let error = nativane_appkit::application().map(drop).unwrap_err();
        error.to_string()
    });
    let message = other.join().unwrap();
    assert!(message.contains("main thread"), "{message}");
}

/// The button in the title bar asks; the window stays until the application says.
fn the_user_asks_to_close() {
    let ui = Ui::new();
    let (window, _) = ui.window(&[]);
    ui.length(window, PropertyId::Height, 100.0);
    let (asked, count) = counter();
    let handler = move |_: &_| count();
    handled(
        ui.app
            .set_handler(window, EventKind::CloseRequested, handler),
    );
    ui.settle();
    let native = ui.native(window);
    native.performClose(None);
    ui.wait_for("the question", || asked.get() == 1);
    assert!(native.isVisible());
    handled(ui.app.remove_handler(window, EventKind::CloseRequested));
    ui.app.perform(window, &Action::Close).unwrap();
    crate::support::run_application(&ui.app, &ui.appkit).unwrap();
    assert!(ui.app.is_finished() && !native.isVisible());
}

/// Command and Q, as the Dock and the end of the session do: every window is asked as
/// if the user had closed it, and one may stay. The process goes on.
fn quit_in_the_menu_asks_every_window() {
    let ui = Ui::new();
    let windows = [100.0, 120.0, 140.0].map(|height| {
        let (window, _) = ui.window(&[]);
        ui.length(window, PropertyId::Height, height);
        window
    });
    let (asked, count) = counter();
    let handler = move |_: &_| count();
    handled(
        ui.app
            .set_handler(windows[1], EventKind::CloseRequested, handler),
    );
    ui.settle();
    press_in_menu(NSEventModifierFlags::Command, Key("q", 12));
    ui.wait_for("the others close", || ui.app.roots() == [windows[1]]);
    assert_eq!(asked.get(), 1);
    handled(ui.app.remove_handler(windows[1], EventKind::CloseRequested));
    press_in_menu(NSEventModifierFlags::Command, Key("q", 12));
    crate::support::run_application(&ui.app, &ui.appkit).unwrap();
    assert!(ui.app.is_finished());
}

fn a_window_is_shown_and_hidden() {
    let ui = Ui::new();
    let [one, two] = ["One", "Two"].map(|text| ui.text(WidgetKind::Button, text));
    let (window, _) = ui.window(&[one, two]);
    ui.length(window, PropertyId::Width, 300.0);
    ui.set(window, PropertyId::Visible, false);
    ui.settle();
    let native = ui.native(window);
    let is_hidden = || {
        assert!(!native.isVisible());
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
    assert!(native.isVisible());
    assert_eq!(ui.app.is_current(window), Ok(true));
    let [outer, first, second] = [window, one, two].map(|node| ui.observe(node).frame);
    assert_eq!(outer.width, 300.0);
    assert_eq!(ui.content(window).0, 300.0);
    assert!(first.width > 0.0 && first.height > 0.0, "{first:?}");
    assert_eq!(second.y, first.y + first.height);
    // With the setting "Keyboard navigation" macOS gives it to the first one.
    let has_navigation = platform().isFullKeyboardAccessEnabled();
    assert!(!ui.is_focused(two) && ui.is_focused(one) == has_navigation);

    ui.set(window, PropertyId::Visible, false);
    ui.settle();
    is_hidden();
    // What changes meanwhile is there when the window is back.
    ui.set(one, PropertyId::Text, "A much longer text than before");
    ui.settle();
    is_hidden();
    let place = native.frame().origin;
    ui.set(window, PropertyId::Visible, true);
    ui.settle();
    assert_eq!(ui.app.is_current(window), Ok(true));
    assert!(ui.observe(one).frame.width > first.width);
    assert_eq!(ui.observe(two).frame, second);
    assert_eq!(native.frame().origin, place);
}

/// The windows of an application that is dropped are gone, without a loop.
fn a_dropped_application_leaves_nothing() {
    let ui = Ui::new();
    let button = ui.text(WidgetKind::Button, "Gone soon");
    let (window, _) = ui.window(&[button]);
    ui.settle();
    let (window, button) = (ui.native(window), ui.view(button));
    assert!(window.isVisible());
    drop(ui);
    assert!(!window.isVisible() && window.delegate().is_none());
    assert!(button.window().is_none());
}

define_class!(
    /// Counts how often it is drawn.
    // SAFETY: `NSView` has no requirements for this method, and there is no `Drop`.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Cell<u32>]
    struct Canvas;

    impl Canvas {
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _: NSRect) {
            self.ivars().set(self.ivars().get() + 1);
        }
    }
);

fn new_canvas() -> Retained<Canvas> {
    let this = Canvas::alloc(main_thread()).set_ivars(Cell::new(0));
    let area = NSRect::new(NSPoint::new(150.0, 0.0), NSSize::new(20.0, 20.0));
    // SAFETY: the initializer of `NSView`.
    unsafe { msg_send![super(this), initWithFrame: area] }
}

/// Work without an end keeps waiting neither the keyboard, nor timers, nor the
/// screen.
fn a_flood_of_posted_work_holds_up_neither_input_nor_drawing() {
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
    ui.length(window, PropertyId::Width, 200.0);
    let clicks = ui.clicks(&[button]);
    ui.settle();
    ui.wait_for_mouse(window);
    *LABEL.lock().unwrap() = Some(label);
    let shown = ui.picture(label);
    let canvas = new_canvas();
    let native = ui.native(window);
    native.contentView().unwrap().addSubview(&canvas);
    let (ticks, count) = counter();
    let drawn = canvas.clone();
    let timer = repeat(move || {
        count();
        drawn.setNeedsDisplay(true);
    });
    ui.app.poster().post(step).unwrap();
    ui.wait_for("timers", || ticks.get() >= 10);
    ui.mouse(window, NSEventType::LeftMouseDown, ui.middle(button));
    ui.mouse(window, NSEventType::LeftMouseUp, ui.middle(button));
    ui.wait_for("the click", || clicks.count() == 1);
    // A window that others cover is not drawn.
    if native
        .occlusionState()
        .contains(NSWindowOcclusionState::Visible)
    {
        let before = canvas.ivars().get();
        ui.wait_for("drawing", || canvas.ivars().get() >= before + 5);
    } else {
        println!("the window is covered");
    }
    timer.invalidate();
    let turns = TURNS.load(Ordering::SeqCst);
    assert!(turns >= 10, "{turns} turns");
    IS_OVER.store(true, Ordering::SeqCst);
    ui.settle();
    canvas.removeFromSuperview();
    assert!(ui.picture(label) != shown);
}

fn a_request_of_another_thread_wakes_the_loop() {
    // Without the timer of `Ui`, so that nothing else wakes it.
    let (app, appkit) = nativane_appkit::application().unwrap();
    let window = app.create(WidgetKind::Window).unwrap();
    let poster = app.poster();
    let other = std::thread::spawn(move || {
        for _ in 0..200 {
            let (send, receive) = std::sync::mpsc::channel();
            poster.post(move |_| send.send(()).unwrap()).unwrap();
            receive.recv_timeout(Duration::from_secs(10)).unwrap();
        }
        poster.post(move |app| handled(app.close(window))).unwrap();
    });
    crate::support::run_application(&app, &appkit).unwrap();
    other.join().unwrap();
}

/// Posts an event that means nothing to anybody.
fn post_nothing() {
    let event = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
        NSEventType::ApplicationDefined,
        NSPoint::ZERO,
        NSEventModifierFlags::empty(),
        0.0,
        0,
        None,
        0,
        0,
        0,
    );
    platform().postEvent_atStart(&event.unwrap(), false);
}

/// `stop` by a library ends the application, with its handlers.
fn who_stops_the_loop_closes_the_windows() {
    let ui = Ui::new();
    let (window, _) = ui.window(&[]);
    ui.length(window, PropertyId::Height, 100.0);
    let (closed, count) = counter();
    handled(
        ui.app
            .set_handler(window, EventKind::Closed, move |_| count()),
    );
    ui.settle();
    let timer = repeat(|| {
        platform().stop(None);
        // AppKit looks after the next event. Not a key: for one, it goes through the
        // menus, which asks another process, again and again.
        post_nothing();
    });
    crate::support::run_application(&ui.app, &ui.appkit).unwrap();
    timer.invalidate();
    assert_eq!(closed.get(), 1);
}

/// Also in a turn, after which a step would return anyway, and without an event.
fn who_stops_the_loop_in_a_handler_closes_the_windows() {
    let ui = Ui::new();
    let (window, _) = ui.window(&[]);
    ui.length(window, PropertyId::Height, 100.0);
    let (closed, count) = counter();
    handled(
        ui.app
            .set_handler(window, EventKind::Closed, move |_| count()),
    );
    ui.settle();
    ui.app.poster().post(|_| platform().stop(None)).unwrap();
    crate::support::run_application(&ui.app, &ui.appkit).unwrap();
    assert_eq!(closed.get(), 1);
}

/// Takes what comes for a while, as a program does that waits for something.
fn take_events_for(time: Duration) {
    let end = Instant::now() + time;
    while Instant::now() < end {
        let until = NSDate::dateWithTimeIntervalSinceNow(0.01);
        let event = platform().nextEventMatchingMask_untilDate_inMode_dequeue(
            NSEventMask::Any,
            Some(&until),
            // SAFETY: a constant of the system.
            unsafe { NSDefaultRunLoopMode },
            true,
        );
        event.iter().for_each(|event| platform().sendEvent(event));
    }
}

/// Such a loop takes the events, also one that would end the step. So it is not ended then.
fn a_step_ends_in_time_after_a_loop_in_a_handler() {
    let ui = Ui::new();
    ui.window(&[]);
    ui.settle();
    let has_run = Arc::new(AtomicBool::new(false));
    let ends = Arc::clone(&has_run);
    let run_a_loop = move |_: &_| {
        take_events_for(Duration::from_millis(100));
        ends.store(true, Ordering::SeqCst);
    };
    ui.app.poster().post(run_a_loop).unwrap();
    // An event that ends a step which does not end by itself, and is late.
    let late = Rc::new(Cell::new(false));
    let (is_late, since) = (Rc::clone(&late), Instant::now());
    let timer = repeat(move || {
        if since.elapsed() > Duration::from_secs(5) {
            is_late.set(true);
            post_nothing();
        }
    });
    let wait = Some(Duration::from_millis(20));
    while !has_run.load(Ordering::SeqCst) {
        assert!(nativane_appkit::step_application(&ui.app, &ui.appkit, wait).unwrap());
    }
    for _ in 0..3 {
        assert!(nativane_appkit::step_application(&ui.app, &ui.appkit, wait).unwrap());
    }
    timer.invalidate();
    assert!(!late.get(), "a step has slept on");
}

/// The step does not know of one in a timer of the program, which takes the event that ends
/// it. So it sends another.
fn a_step_ends_in_time_after_a_loop_in_a_timer() {
    // Without a window, as AppKit sends some events to a new one, which would end it too.
    let ui = Ui::new();
    ui.settle();
    for _ in 0..3 {
        let (has_run, late) = (Rc::new(Cell::new(false)), Rc::new(Cell::new(false)));
        let (ran, is_late, since) = (Rc::clone(&has_run), Rc::clone(&late), Instant::now());
        let first = repeat(move || {
            if !ran.replace(true) {
                take_events_for(Duration::from_millis(60));
            }
        });
        // An event that ends a step which does not end by itself, and is late.
        let second = repeat(move || {
            if since.elapsed() > Duration::from_secs(5) {
                is_late.set(true);
                post_nothing();
            }
        });
        while !has_run.get() {
            // Longer than until the timer, and over while its loop runs.
            let wait = Some(Duration::from_millis(30));
            assert!(nativane_appkit::step_application(&ui.app, &ui.appkit, wait).unwrap());
        }
        first.invalidate();
        second.invalidate();
        assert!(!late.get(), "a step has slept on");
    }
}

/// Takes the events that mean nothing out of the queue, and counts them.
fn take_nothings() -> usize {
    let next = || {
        platform().nextEventMatchingMask_untilDate_inMode_dequeue(
            NSEventMask::ApplicationDefined,
            None,
            // SAFETY: a constant of the system.
            unsafe { NSDefaultRunLoopMode },
            true,
        )
    };
    std::iter::from_fn(next).take(100_000).count()
}

/// Hundreds of them would keep what the user does waiting.
fn no_event_is_left_when_the_loop_has_ended() {
    let ui = Ui::new();
    let label = ui.text(WidgetKind::Label, "");
    ui.window(&[label]);
    ui.settle();
    take_nothings();
    // What is asked looks at the events itself, also when the loop has just ended.
    for _ in 0..20 {
        ui.wait_for_the_mouse();
    }
    assert_eq!(take_nothings(), 0, "after a run");
    let since = Instant::now();
    for count in 0..20 {
        // Every other one ends with its time.
        if count % 2 == 0 {
            ui.set(label, PropertyId::Text, count.to_string());
        }
        let wait = Some(Duration::from_millis(5));
        assert!(nativane_appkit::step_application(&ui.app, &ui.appkit, wait).unwrap());
    }
    // A step sends another one if the first has not ended it after 100 ms, as on a busy Mac.
    let most = since.elapsed().as_millis() / 100;
    let left = take_nothings();
    assert!(left as u128 <= most, "after steps: {left}, and not {most}");
}

/// The loop has ended itself then, not somebody else.
fn what_holds_only_for_a_moment_does_not_end_the_application() {
    let ui = Ui::new();
    ui.window(&[]);
    ui.settle();
    // It holds when the loop asks, and not any more once that has returned: a sheet
    // that moves into its place has it go round in the middle of what is under way.
    let mut asked = 0;
    let run = nativane_appkit::run_until(&ui.app, &ui.appkit, || {
        asked += 1;
        asked == 2 || asked > 50
    });
    run.unwrap();
    assert!(!ui.app.is_finished());
}

fn a_panic_in_a_handler_leaves_run() {
    let ui = Ui::new();
    let button = ui.text(WidgetKind::Button, "Panics");
    ui.window(&[button]);
    handled(
        ui.app
            .set_handler(button, EventKind::Click, |_| panic!("on purpose")),
    );
    ui.settle();
    ui.app.perform(button, &Action::Click).unwrap();
    let run = || crate::support::run_application(&ui.app, &ui.appkit);
    let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).unwrap_err();
    assert_eq!(panic.downcast_ref::<&str>(), Some(&"on purpose"));
    // The application is as good as before.
    ui.set(button, PropertyId::Text, "Goes on");
    ui.settle();
}

/// A program that runs the loop itself, such as another toolkit.
fn a_foreign_loop_runs_the_turns() {
    let ui = Ui::new();
    let label = ui.text(WidgetKind::Label, "");
    ui.window(&[label]);
    let deadline = Instant::now() + Duration::from_secs(10);
    let runs = Rc::new(Cell::new(0));
    while runs.get() < 5 {
        assert!(Instant::now() < deadline, "no turn runs");
        let soon = NSDate::dateWithTimeIntervalSinceNow(0.05);
        // SAFETY: a constant of the system.
        let mode = unsafe { NSDefaultRunLoopMode };
        NSRunLoop::mainRunLoop().runMode_beforeDate(mode, &soon);
        if !ui.app.is_turn_requested() {
            runs.set(runs.get() + 1);
            ui.set(label, PropertyId::Text, runs.get().to_string());
        }
    }
    assert_eq!(ui.appkit.take_errors(), []);
}

/// Runs one application that has a window until turns have run a few times, with
/// nothing but this.
fn turns_run_in(poll: impl Fn()) {
    let ui = Ui::new();
    let label = ui.text(WidgetKind::Label, "");
    ui.window(&[label]);
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut runs = 0;
    while runs < 5 {
        assert!(Instant::now() < deadline, "no turn runs: {runs} have");
        poll();
        if !ui.app.is_turn_requested() {
            runs += 1;
            ui.set(label, PropertyId::Text, runs.to_string());
        }
    }
    assert_eq!(ui.appkit.take_errors(), []);
}

/// A program that handles what waits and goes on at once, as a game does: its run
/// loop never sleeps.
fn a_loop_that_polls_runs_the_turns() {
    turns_run_in(|| {
        // SAFETY: a constant of the system.
        CFRunLoop::run_in_mode(unsafe { kCFRunLoopDefaultMode }, 0.0, false);
    });
}

/// The same with the events of `NSApplication`.
fn a_loop_that_polls_for_events_runs_the_turns() {
    turns_run_in(|| {
        let past = NSDate::distantPast();
        // SAFETY: a constant of the system.
        let mode = unsafe { NSDefaultRunLoopMode };
        let event = platform().nextEventMatchingMask_untilDate_inMode_dequeue(
            NSEventMask::Any,
            Some(&past),
            mode,
            true,
        );
        if let Some(event) = event {
            platform().sendEvent(&event);
        }
    });
}

/// An application may open its first window later. "Quit" meanwhile ends it like
/// [`Application::quit`], and `run` returns.
fn quit_without_a_window_ends_run_and_not_the_process() {
    in_its_own_process("quit_without_a_window", true);
    in_its_own_process("quit_without_a_window_in_steps", true);
}

fn quit_without_a_window_in_steps() {
    let ui = Ui::new();
    press_in_menu(NSEventModifierFlags::Command, Key("q", 12));
    crate::support::IS_IN_STEPS.set(true);
    crate::support::run_application(&ui.app, &ui.appkit).unwrap();
    assert!(ui.app.is_finished());
}

fn quit_without_a_window() {
    let ui = Ui::new();
    press_in_menu(NSEventModifierFlags::Command, Key("q", 12));
    ui.wait_for("the application is over", || false);
    assert!(ui.app.is_finished());
}

/// Without `NATIVANE_BACKGROUND`, as a user starts it from a terminal.
/// It does not keep the application running, so nobody is there to ask.
fn quit_with_a_dialog_that_nobody_has_opened_ends_run() {
    in_its_own_process("quit_with_an_unopened_dialog", true);
}

fn quit_with_an_unopened_dialog() {
    let ui = Ui::new();
    let dialog = ui.node(WidgetKind::Dialog, &[]);
    ui.listen(dialog, EventKind::Closed);
    // Now it has a window of macOS.
    ui.settle();
    press_in_menu(NSEventModifierFlags::Command, Key("q", 12));
    ui.wait_for("the application is over", || false);
    assert!(ui.app.is_finished());
    assert_eq!(ui.take_events(), []);
}

fn an_application_of_a_user_comes_to_the_front() {
    in_its_own_process("come_to_the_front", false);
}

/// macOS sends such a key only to the application in front.
fn the_edit_menu_has_the_keys_for_the_clipboard() {
    in_its_own_process("use_the_edit_menu", false);
}

fn come_to_the_front() {
    let ui = Ui::new();
    let button = ui.text(WidgetKind::Button, "In front");
    let (window, _) = ui.window(&[button]);
    ui.settle();
    let native = ui.native(window);
    ui.wait_for("the application is active", || platform().isActive());
    ui.wait_for("the window has the keyboard", || native.isKeyWindow());
    let policy = platform().activationPolicy();
    assert_eq!(policy, NSApplicationActivationPolicy::Regular);
    let bar = platform().mainMenu().expect("a menu bar");
    let own = bar.itemAtIndex(0).unwrap().submenu().expect("its menu");
    let last = own.itemAtIndex(own.numberOfItems() - 1).unwrap();
    assert!(last.title().to_string().starts_with("Quit "));
    assert_eq!(last.action(), Some(sel!(terminate:)));
    assert_eq!(last.keyEquivalent().to_string(), "q");
}

/// Nobody runs the loop after that, so what is still on the screen would stay there.
fn a_closed_window_is_off_the_screen_when_run_returns() {
    let ui = Ui::new();
    let (window, _) = ui.window(&[]);
    ui.length(window, PropertyId::Height, 100.0);
    ui.settle();
    let number = ui.native(window).windowNumber();
    // It gets there with the next picture.
    ui.wait_for("the window is on the screen", || is_on_screen(number));
    ui.app.close(window).unwrap();
    crate::support::run_application(&ui.app, &ui.appkit).unwrap();
    wait_without_a_loop("the window is gone", || !is_on_screen(number));
}

/// The last Window is gone when `destroy` returns, so `run` has nothing to wait for. Its
/// window of macOS is closed by the next turn, which `run` has to run all the same.
fn a_window_destroyed_outside_the_loop_is_closed_by_run() {
    let ui = Ui::new();
    let (window, _) = ui.window(&[]);
    ui.length(window, PropertyId::Height, 100.0);
    ui.settle();
    let native = ui.native(window);
    assert!(native.isVisible());
    handled(ui.app.destroy(window));
    crate::support::run_application(&ui.app, &ui.appkit).unwrap();
    assert!(!native.isVisible());
}

/// Turns may follow each other for long without an event, after which AppKit empties
/// its pool, and nothing may pile up.
fn what_a_turn_autoreleases_goes_with_it() {
    thread_local! {
        static OBJECT: Cell<Option<Weak<NSObject>>> = const { Cell::new(None) };
        static IS_GONE: Cell<Option<bool>> = const { Cell::new(None) };
    }
    fn make(app: &Application) {
        let object = NSObject::new();
        OBJECT.set(Some(Weak::from_retained(&object)));
        let _ = Retained::autorelease_ptr(object);
        app.poster().post(look).unwrap();
    }
    fn look(_: &Application) {
        let object = OBJECT.take().unwrap();
        IS_GONE.set(Some(object.load().is_none()));
    }
    let ui = Ui::new();
    ui.window(&[]);
    ui.settle();
    ui.app.poster().post(make).unwrap();
    ui.wait_for("the second turn", || IS_GONE.get().is_some());
    assert_eq!(IS_GONE.get(), Some(true));
}
