//! An application in the test itself, and what a test asks AppKit.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::process::Command;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::native_host::parent;
use block2::RcBlock;
use nativane_appkit::objc2_app_kit::{
    NSApplication, NSControl, NSEvent, NSEventMask, NSEventModifierFlags, NSEventType, NSImage,
    NSImageNameApplicationIcon, NSPasteboard, NSView, NSWindow,
};
use nativane_appkit::{AppKit, run_until};
use nativane_core::{
    Application, EventKind, NodeId, Observed, PropertyId, UsageError, Value, WidgetKind,
};
use objc2::encode::{Encoding, RefEncode};
use objc2::rc::{Retained, Weak, autoreleasepool};
use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Sel};
use objc2::{
    ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel,
};
use objc2_foundation::{
    NSArgumentDomain, NSArray, NSDefaultRunLoopMode, NSDictionary, NSNumber, NSPoint,
    NSProcessInfo, NSRect, NSRunLoop, NSRunLoopCommonModes, NSSize, NSString, NSTimer,
    NSUserDefaults,
};

pub type Test = (&'static str, fn());

fn describe(view: Retained<NSView>) -> String {
    let parent = parent(&view).map(|parent| parent.class().name().to_owned());
    // SAFETY: a method of every object, with its type.
    let held: usize = unsafe { msg_send![&*view, retainCount] };
    format!(
        "{:?} in {parent:?}, in a window: {}, held {held} times",
        view.class().name(),
        view.window().is_some()
    )
}

/// The tests of a module, by the names of their functions.
#[macro_export]
macro_rules! tests {
    ($($test:ident),* $(,)?) => {
        pub const TESTS: &[$crate::support::Test] = &[$((stringify!($test), $test)),*];
    };
}

/// How long anything may take, on a busy machine.
const PATIENCE: Duration = Duration::from_secs(10);
/// How long a test may hold the button of the mouse. AppKit then waits for the end of
/// that, and a test that has failed would not end.
const HOLD: Duration = Duration::from_secs(5);

/// An event that a handler has got.
pub type Seen = (NodeId, EventKind, Option<Value>);

pub struct Ui {
    pub app: Application,
    pub appkit: AppKit,
    events: Rc<RefCell<Vec<Seen>>>,
    /// Wakes the loop for the conditions that a test waits for.
    timer: Retained<NSTimer>,
    /// The window in which the button of the mouse is down, and since when.
    held: Rc<Cell<Option<(isize, Instant)>>>,
    /// Where the mouse is moved to with it.
    dragged: Rc<Cell<Option<NSPoint>>>,
}

pub fn main_thread() -> MainThreadMarker {
    MainThreadMarker::new().unwrap()
}

pub fn platform() -> Retained<NSApplication> {
    NSApplication::sharedApplication(main_thread())
}

/// Has this process alone see a setting of the user for the bars of views that scroll.
/// Else it is `Automatic` as a rule, and AppKit changes them once it has found a mouse, in
/// the middle of a test.
pub fn use_bars_that_take_no_room() {
    let name = NSString::from_str("AppleShowScrollBars");
    let value = NSString::from_str("WhenScrolling");
    let value: &AnyObject = &value;
    let settings = NSDictionary::from_slices(&[&*name], &[value]);
    // SAFETY: a text, as the setting is one. It is for this process, and not kept.
    unsafe {
        NSUserDefaults::standardUserDefaults()
            .setVolatileDomain_forName(&settings, NSArgumentDomain);
    }
}

/// Whether a test holds the button of the mouse.
static IS_HELD: AtomicBool = AtomicBool::new(false);

/// Has this process alone find the button of the mouse down while a test holds it. Up to
/// macOS 26 a slider asks for that, and ends a drag that nobody makes with a real mouse.
pub fn use_the_button_of_the_tests() {
    extern "C-unwind" fn pressed(_: *const AnyClass, _: Sel) -> usize {
        usize::from(IS_HELD.load(Ordering::Relaxed))
    }
    let class = NSEvent::class().metaclass();
    // SAFETY: the method has this signature, and this is for the process alone.
    unsafe {
        let new = pressed as extern "C-unwind" fn(*const AnyClass, Sel) -> usize;
        let new =
            std::mem::transmute::<extern "C-unwind" fn(*const AnyClass, Sel) -> usize, Imp>(new);
        let class = std::ptr::from_ref(class).cast_mut();
        objc2::ffi::class_replaceMethod(class, sel!(pressedMouseButtons), new, c"Q@:".as_ptr());
    }
}

static QUESTIONS: AtomicUsize = AtomicUsize::new(0);

/// The name of that, as each thread has to find the same. `None` where macOS has no
/// clipboard for the process, as for one that was started over the network.
pub fn clipboard_of_the_tests() -> Option<&'static str> {
    static NAME: OnceLock<Option<String>> = OnceLock::new();
    let name = NAME.get_or_init(|| {
        // SAFETY: gives a new one, or nothing where the process has no way to the server.
        let board: Option<Retained<NSPasteboard>> =
            unsafe { msg_send![NSPasteboard::class(), pasteboardWithUniqueName] };
        board.map(|board| board.name().to_string())
    });
    name.as_deref()
}

/// Has this process alone find a clipboard of its own instead of that of the user.
pub fn use_a_clipboard_of_its_own() {
    extern "C-unwind" fn general(_: *const AnyClass, _: Sel) -> *mut NSPasteboard {
        QUESTIONS.fetch_add(1, Ordering::Relaxed);
        let name = clipboard_of_the_tests();
        let board = name.map(|name| NSPasteboard::pasteboardWithName(&NSString::from_str(name)));
        board.map_or(std::ptr::null_mut(), Retained::autorelease_return)
    }
    let class = NSPasteboard::class().metaclass();
    // SAFETY: the method has this signature, and this is for the process alone.
    unsafe {
        let new = general as extern "C-unwind" fn(*const AnyClass, Sel) -> *mut NSPasteboard;
        let new = std::mem::transmute::<
            extern "C-unwind" fn(*const AnyClass, Sel) -> *mut NSPasteboard,
            Imp,
        >(new);
        let class = std::ptr::from_ref(class).cast_mut();
        objc2::ffi::class_replaceMethod(class, sel!(generalPasteboard), new, c"@@:".as_ptr());
    }
}

/// How often AppKit or a test has asked for the clipboard since this was called last.
pub fn questions_to_the_clipboard() -> usize {
    QUESTIONS.swap(0, Ordering::Relaxed)
}

/// The variable that has this program run one of the functions for a process of its
/// own instead of the tests.
pub const CHILD: &str = "NATIVANE_APPKIT_CHILD";
/// What such a process prints when its function has returned.
pub const DONE: &str = "the function has returned";

/// Runs such a function, for what ends a process or can only be seen in a new one.
#[track_caller]
pub fn in_its_own_process(name: &str, in_background: bool) {
    let program = std::env::current_exe().unwrap();
    let output = Command::new(program)
        .env(CHILD, name)
        // On macOS 26 `malloc` keeps hundreds of megabytes that are free again until another
        // process needs them, and nobody can tell those from what is still in use.
        .env("MallocLargeCache", "0")
        .env("NATIVANE_BACKGROUND", if in_background { "1" } else { "0" })
        .output()
        .unwrap();
    let printed = String::from_utf8_lossy(&output.stdout);
    // `terminate:` ends a process with success, so the status does not say it.
    assert!(
        output.status.success() && printed.contains(DONE),
        "{}\n{printed}{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Waits for what comes true without the loop, which the caller does not run.
#[track_caller]
pub fn wait_without_a_loop(what: &str, mut is_done: impl FnMut() -> bool) {
    let deadline = Instant::now() + PATIENCE;
    while !is_done() {
        assert!(Instant::now() < deadline, "never: {what}");
        std::thread::yield_now();
    }
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGWindowListCopyWindowInfo(
        option: u32,
        relative_to: u32,
    ) -> *mut NSArray<NSDictionary<NSString, AnyObject>>;
}

/// The windows on the screen as the window server has them, the front one first: the
/// number of each, its level, and whether it is one of this process.
fn on_screen() -> Vec<(isize, isize, bool)> {
    /// `kCGWindowListOptionOnScreenOnly`.
    const ON_SCREEN_ONLY: u32 = 1;
    // SAFETY: a new `CFArray` of `CFDictionary` with strings as keys, which are the
    // same as `NSArray` and `NSDictionary`, and which the caller releases.
    let list = unsafe { Retained::from_raw(CGWindowListCopyWindowInfo(ON_SCREEN_ONLY, 0)) };
    let list = list.expect("the list of the window server");
    let windows = (0..list.count()).map(|index| {
        let window = list.objectAtIndex(index);
        let number = |key: &str| {
            let found = window.objectForKey(&NSString::from_str(key));
            let found = found.and_then(|found| found.downcast::<NSNumber>().ok());
            found.map_or(0, |found| found.integerValue())
        };
        let is_own = number("kCGWindowOwnerPID") == std::process::id() as isize;
        (number("kCGWindowNumber"), number("kCGWindowLayer"), is_own)
    });
    windows.collect()
}

/// Whether the window server has the window with this number on the screen.
pub fn is_on_screen(number: isize) -> bool {
    on_screen().iter().any(|(found, ..)| *found == number)
}

/// How many windows of other applications are behind the window with this number, of
/// those that are where the windows of applications usually are.
pub fn others_behind(number: isize) -> usize {
    let all = on_screen().into_iter();
    let behind = all.skip_while(|(found, ..)| *found != number);
    behind
        .filter(|(_, level, is_own)| *level == 0 && !is_own)
        .count()
}

/// Calls a function again and again, whatever loop is under way.
pub fn repeat(call: impl Fn() + 'static) -> Retained<NSTimer> {
    let block = RcBlock::new(move |_: std::ptr::NonNull<NSTimer>| call());
    // SAFETY: the block stays on this thread, whose loop calls it.
    let timer = unsafe { NSTimer::timerWithTimeInterval_repeats_block(0.01, true, &block) };
    // SAFETY: a constant of the system.
    unsafe { NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes) };
    timer
}

/// The mode of the loop, which says whether AppKit follows the mouse.
pub fn is_tracking() -> bool {
    let mode = NSRunLoop::mainRunLoop().currentMode();
    mode.is_some_and(|mode| mode.to_string() == "NSEventTrackingRunLoopMode")
}

impl Ui {
    pub fn new() -> Ui {
        let (app, appkit) = nativane_appkit::application().unwrap();
        let held: Rc<Cell<Option<(isize, Instant)>>> = Rc::default();
        let dragged: Rc<Cell<Option<NSPoint>>> = Rc::default();
        let (own_held, own_dragged) = (Rc::clone(&held), Rc::clone(&dragged));
        let move_on = move || {
            let Some((window, since)) = own_held.get() else {
                return;
            };
            if since.elapsed() > HOLD {
                own_held.set(None);
                post_mouse(window, NSEventType::LeftMouseUp, NSPoint::ZERO);
            } else if let Some(place) = own_dragged.get() {
                post_mouse(window, NSEventType::LeftMouseDragged, place);
            }
        };
        Ui {
            app,
            appkit,
            events: Rc::default(),
            timer: repeat(move_on),
            held,
            dragged,
        }
    }

    pub fn node(&self, kind: WidgetKind, properties: &[(PropertyId, Value)]) -> NodeId {
        let node = self.app.create(kind).unwrap();
        for (property, value) in properties {
            self.app.set(node, *property, value.clone()).unwrap();
        }
        node
    }

    pub fn text(&self, kind: WidgetKind, text: &str) -> NodeId {
        self.node(kind, &[(PropertyId::Text, text.into())])
    }

    /// A Window around these nodes, one below the other, and the Column with them.
    pub fn window(&self, children: &[NodeId]) -> (NodeId, NodeId) {
        let window = self.app.create(WidgetKind::Window).unwrap();
        let column = self.app.create(WidgetKind::Column).unwrap();
        for child in children {
            self.app.append(column, *child).unwrap();
        }
        self.app.append(window, column).unwrap();
        (window, column)
    }

    pub fn set(&self, node: NodeId, property: PropertyId, value: impl Into<Value>) {
        self.app.set(node, property, value).unwrap();
    }

    pub fn length(&self, node: NodeId, property: PropertyId, pixels: f64) {
        self.set(node, property, nativane_core::Length::px(pixels).unwrap());
    }

    /// Runs the loop until this is so. It is asked in every loop, so also while AppKit
    /// follows the mouse, but only the end of that one ends the waiting.
    #[track_caller]
    pub fn wait_for(&self, what: &str, mut is_done: impl FnMut() -> bool) {
        let deadline = Instant::now() + PATIENCE;
        let mut is_late = false;
        let result = run_until(&self.app, &self.appkit, || {
            is_late = Instant::now() > deadline;
            is_late || is_done()
        });
        result.unwrap();
        assert!(!is_late, "never: {what}");
    }

    /// Runs the loop until none of the views is there any more. A failure says which are
    /// left, and how often the loop has gone round.
    #[track_caller]
    pub fn wait_until_gone(&self, views: &[Weak<NSView>]) {
        let began = Instant::now();
        let mut passes = 0;
        let mut left = Vec::new();
        let result = run_until(&self.app, &self.appkit, || {
            passes += 1;
            left = autoreleasepool(|_| views.iter().filter_map(Weak::load).map(describe).collect());
            left.is_empty() || began.elapsed() > PATIENCE
        });
        result.unwrap();
        let took = began.elapsed();
        if left.is_empty() && took <= PATIENCE {
            return;
        }
        let count = || autoreleasepool(|_| views.iter().filter_map(Weak::load).count());
        let which: Vec<usize> = autoreleasepool(|_| {
            let all = views.iter().enumerate();
            all.filter_map(|(at, view)| view.load().map(|_| at))
                .collect()
        });
        let returned = count();
        // Temporary.
        {
            let one = views.iter().find_map(Weak::load).unwrap();
            let traced = Command::new("leaks")
                .arg(format!("--trace={:p}", Retained::as_ptr(&one)))
                .arg(std::process::id().to_string())
                .output();
            match traced {
                Ok(found) => {
                    let text = String::from_utf8_lossy(&found.stdout);
                    text.lines()
                        .take(150)
                        .for_each(|line| println!("TRACE {line}"));
                    println!("TRACE {}", String::from_utf8_lossy(&found.stderr));
                }
                Err(error) => println!("TRACE {error}"),
            }
            drop(one);
            let windows = || {
                let roots = self.app.roots();
                roots
                    .into_iter()
                    .filter_map(|root| self.appkit.window(root))
            };
            windows().for_each(|window| window.layoutIfNeeded());
            println!("TRACE after layout: {}", count());
            windows().for_each(|window| window.displayIfNeeded());
            println!("TRACE after display: {}", count());
            let flush: &AnyClass = AnyClass::get(c"CATransaction").unwrap();
            // SAFETY: a method of the class, with its type.
            let () = autoreleasepool(|_| unsafe { msg_send![flush, flush] });
            println!("TRACE after flush: {}", count());
        }
        let more = Instant::now();
        run_until(&self.app, &self.appkit, || {
            more.elapsed() > Duration::from_secs(2)
        })
        .unwrap();
        panic!(
            "{} of the views are left after {took:?} and {passes} passes, {returned} after \
             `run_until` has returned, {} after more of the loop; of {} at {which:?}: {:?}",
            left.len(),
            count(),
            views.len(),
            &left[..left.len().min(4)]
        );
    }

    /// Runs the loop until nothing is left to do.
    #[track_caller]
    pub fn settle(&self) {
        self.wait_for("it settles", || {
            !self.app.is_turn_requested()
                && self
                    .app
                    .roots()
                    .iter()
                    .all(|root| self.app.is_current(*root) == Ok(true))
        });
        // Up to macOS 15 AppKit does not lay out a window behind others by itself.
        for root in self.app.roots() {
            if let Some(window) = self.appkit.window(root) {
                window.layoutIfNeeded();
            }
        }
    }

    /// Runs the loop until it has taken the events of the mouse that were posted. With a
    /// panel, which another process draws, that may take it many rounds.
    #[track_caller]
    pub fn wait_for_the_mouse(&self) {
        let buttons = NSEventMask::LeftMouseDown
            | NSEventMask::LeftMouseUp
            | NSEventMask::RightMouseDown
            | NSEventMask::RightMouseUp;
        self.wait_for("the events of the mouse are taken", || {
            // SAFETY: the mode is a constant of AppKit.
            let mode = unsafe { NSDefaultRunLoopMode };
            let waiting = platform()
                .nextEventMatchingMask_untilDate_inMode_dequeue(buttons, None, mode, false);
            waiting.is_none()
        });
    }

    /// Has the loop go round, also if nothing is left to do.
    #[track_caller]
    pub fn pass(&self) {
        let mut calls = 0;
        self.wait_for("the loop goes round", || {
            calls += 1;
            calls > 2
        });
    }

    #[track_caller]
    pub fn native(&self, window: NodeId) -> Retained<NSWindow> {
        self.appkit.window(window).expect("a window")
    }

    #[track_caller]
    pub fn view(&self, node: NodeId) -> Retained<NSView> {
        self.appkit.view(node).expect("a control")
    }

    /// The width and height of the content area.
    #[track_caller]
    pub fn content(&self, window: NodeId) -> (f64, f64) {
        let content = self.native(window).contentView().unwrap();
        (content.frame().size.width, content.frame().size.height)
    }

    #[track_caller]
    pub fn observe(&self, node: NodeId) -> Observed {
        self.app.observe(node).unwrap().expect("it is shown")
    }

    pub fn is_focused(&self, node: NodeId) -> bool {
        let seen = self.app.observe(node).unwrap();
        seen.is_some_and(|seen| seen.focused)
    }

    pub fn value(&self, node: NodeId, property: PropertyId) -> Value {
        self.app.property(node, property).unwrap()
    }

    /// Notes the events of this kind for [`take_events`](Self::take_events).
    pub fn listen(&self, node: NodeId, kind: EventKind) {
        let events = Rc::clone(&self.events);
        let note = move |event: &nativane_core::Event| {
            let seen = (event.node, kind, event.value.clone());
            events.borrow_mut().push(seen);
        };
        handled(self.app.set_handler(node, kind, note));
    }

    pub fn take_events(&self) -> Vec<Seen> {
        self.events.take()
    }

    pub fn has_event(&self, kind: EventKind) -> bool {
        self.events.borrow().iter().any(|seen| seen.1 == kind)
    }

    /// Runs the loop until there are so many events, and takes them.
    #[track_caller]
    pub fn events(&self, count: usize) -> Vec<Seen> {
        self.wait_for("the events", || self.events.borrow().len() >= count);
        self.settle();
        self.take_events()
    }

    /// Which of these buttons are clicked, in the order in which that happens.
    pub fn clicks(&self, buttons: &[NodeId]) -> Rc<Clicks> {
        let clicks = Rc::new(Clicks::default());
        for (index, button) in buttons.iter().enumerate() {
            let own = Rc::clone(&clicks);
            let handler = move |_: &_| own.0.borrow_mut().push(index);
            handled(self.app.set_handler(*button, EventKind::Click, handler));
        }
        clicks
    }

    /// The middle of a control, as a place in the window.
    pub fn middle(&self, node: NodeId) -> NSPoint {
        let view = self.view(node);
        let area = view.bounds();
        let (width, height) = (area.size.width, area.size.height);
        view.convertPoint_toView(NSPoint::new(width / 2.0, height / 2.0), None)
    }

    /// Sends an event of the mouse the way in which those of the user come.
    pub fn mouse(&self, window: NodeId, kind: NSEventType, place: NSPoint) {
        let number = self.native(window).windowNumber();
        self.dragged.set(None);
        if kind == NSEventType::LeftMouseDown {
            self.held.set(Some((number, Instant::now())));
        } else if kind == NSEventType::LeftMouseUp {
            self.held.set(None);
        }
        post_mouse(number, kind, place);
    }

    /// Sends the events of so many clicks in a row, with these keys held.
    pub fn click(&self, window: NodeId, place: NSPoint, held: NSEventModifierFlags, times: isize) {
        let number = self.native(window).windowNumber();
        for count in 1..=times {
            for kind in [NSEventType::LeftMouseDown, NSEventType::LeftMouseUp] {
                post_click(number, kind, place, held, count);
            }
        }
    }

    /// Moves the mouse to a place with its button held, until it is moved elsewhere or
    /// let go. AppKit follows one move with the next, so there have to be more, as with
    /// a hand.
    pub fn drag(&self, window: NodeId, place: NSPoint) {
        self.mouse(window, NSEventType::LeftMouseDragged, place);
        self.dragged.set(Some(place));
    }

    /// Waits until the mouse reaches a window. AppKit drops its events for one that has
    /// only just opened, before the user could have seen it.
    #[track_caller]
    pub fn wait_for_mouse(&self, window: NodeId) {
        let pad = Pad::alloc(main_thread()).set_ivars(Cell::new(0));
        // Not at the edge, where the user would drag the border.
        let area = NSRect::new(NSPoint::new(14.0, 6.0), NSSize::new(4.0, 4.0));
        // SAFETY: the initializer of `NSView`.
        let pad: Retained<Pad> = unsafe { msg_send![super(pad), initWithFrame: area] };
        let content = self.native(window).contentView().unwrap();
        content.addSubview(&pad);
        let middle = pad.convertPoint_toView(NSPoint::new(2.0, 2.0), None);
        // What was sent has arrived or was dropped when the loop is about to sleep.
        self.wait_for("a click arrives", || {
            let has_arrived = pad.ivars().get() > 0;
            if !has_arrived {
                self.mouse(window, NSEventType::LeftMouseDown, middle);
                self.mouse(window, NSEventType::LeftMouseUp, middle);
            }
            has_arrived
        });
        pad.removeFromSuperview();
    }

    /// Presses and releases a key in a window. AppKit sends the keys of a user only to
    /// the window in front, so these go to the window directly.
    pub fn press(&self, window: NodeId, held: NSEventModifierFlags, key: Key) {
        let native = self.native(window);
        for event in key_events(native.windowNumber(), held, key, false) {
            native.sendEvent(&event);
        }
    }

    /// The same for a key that is held down and repeats, so many times.
    pub fn hold(&self, window: NodeId, key: Key, times: usize) {
        let native = self.native(window);
        let none = NSEventModifierFlags::empty();
        let [down, _] = key_events(native.windowNumber(), none, key, true);
        (0..times).for_each(|_| native.sendEvent(&down));
    }

    /// Whether the user has the setting "Keyboard navigation".
    pub fn has_keyboard_navigation(&self) -> bool {
        platform().isFullKeyboardAccessEnabled()
    }

    /// The pixels of a node, as rows of red, green and blue.
    #[track_caller]
    pub fn picture(&self, node: NodeId) -> Vec<Vec<[u8; 3]>> {
        let png = self.app.capture(node).unwrap().png;
        let mut decoder = png::Decoder::new(std::io::Cursor::new(png));
        decoder.set_transformations(png::Transformations::STRIP_16);
        let mut reader = decoder.read_info().unwrap();
        let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut bytes).unwrap();
        let samples = info.color_type.samples();
        assert!(samples >= 3, "{info:?}");
        let rows = bytes[..info.buffer_size()].chunks_exact(info.line_size);
        rows.map(|row| {
            let pixels = row.chunks_exact(samples);
            pixels.map(|pixel| [pixel[0], pixel[1], pixel[2]]).collect()
        })
        .collect()
    }
}

impl Drop for Ui {
    fn drop(&mut self) {
        self.timer.invalidate();
    }
}

fn post_mouse(window: isize, kind: NSEventType, place: NSPoint) {
    post_click(window, kind, place, NSEventModifierFlags::empty(), 1);
}

fn post_click(
    window: isize,
    kind: NSEventType,
    place: NSPoint,
    held: NSEventModifierFlags,
    count: isize,
) {
    match kind {
        NSEventType::LeftMouseDown => IS_HELD.store(true, Ordering::Relaxed),
        NSEventType::LeftMouseUp => IS_HELD.store(false, Ordering::Relaxed),
        _ => {}
    }
    let event = click_event(window, kind, place, held, count);
    platform().postEvent_atStart(&event, false);
}

/// Makes the button of the mouse being let go, over no window, the event that AppKit
/// is at, as it is after a click or while a menu does what was chosen.
pub fn release_the_button() {
    post_mouse(0, NSEventType::LeftMouseUp, NSPoint::ZERO);
    // SAFETY: the mode is a constant of AppKit.
    let mode = unsafe { NSDefaultRunLoopMode };
    let event = platform().nextEventMatchingMask_untilDate_inMode_dequeue(
        NSEventMask::LeftMouseUp,
        None,
        mode,
        true,
    );
    assert!(event.is_some(), "the event that was posted");
    let kind = platform().currentEvent().map(|event| event.r#type());
    assert_eq!(kind, Some(NSEventType::LeftMouseUp));
}

/// An event of the button of the mouse, the `count`th in a row.
pub fn click_event(
    window: isize,
    kind: NSEventType,
    place: NSPoint,
    held: NSEventModifierFlags,
    count: isize,
) -> Retained<NSEvent> {
    let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        kind,
        place,
        held,
        NSProcessInfo::processInfo().systemUptime(),
        window,
        None,
        0,
        count,
        1.0,
    );
    event.unwrap()
}

/// Presses and releases a key, for the menu.
pub fn press_in_menu(held: NSEventModifierFlags, key: Key) {
    for event in key_events(0, held, key, false) {
        platform().postEvent_atStart(&event, false);
    }
}

pub fn key_events(
    window: isize,
    held: NSEventModifierFlags,
    key: Key,
    is_repeat: bool,
) -> [Retained<NSEvent>; 2] {
    let characters = NSString::from_str(key.0);
    [NSEventType::KeyDown, NSEventType::KeyUp].map(|kind| {
        let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
            kind,
            NSPoint::ZERO,
            held,
            NSProcessInfo::processInfo().systemUptime(),
            window,
            None,
            &characters,
            &characters,
            is_repeat && kind == NSEventType::KeyDown,
            key.1,
        );
        event.unwrap()
    })
}

/// Whether windows say that they are in front.
static IS_IN_FRONT: AtomicBool = AtomicBool::new(false);
/// What macOS has for that.
static IS_KEY: OnceLock<Imp> = OnceLock::new();

/// Has the windows of the backend say that they get the keys, for as long as this is
/// there. A table takes no click in a window behind those of others, where the tests have
/// them.
pub struct Front(());

impl Front {
    pub fn new(ui: &Ui, window: NodeId) -> Front {
        extern "C-unwind" fn is_key(window: *mut AnyObject, name: Sel) -> Bool {
            if IS_IN_FRONT.load(Ordering::Relaxed) {
                return Bool::YES;
            }
            // SAFETY: the method that was there before, with what this was called with.
            unsafe {
                let own: extern "C-unwind" fn(*mut AnyObject, Sel) -> Bool =
                    std::mem::transmute(*IS_KEY.get().unwrap());
                own(window, name)
            }
        }
        IS_KEY.get_or_init(|| {
            let native = ui.native(window);
            let name = sel!(isKeyWindow);
            let own = NSWindow::class()
                .instance_method(name)
                .unwrap()
                .implementation();
            // SAFETY: the method has this signature, and the class is one of this process.
            unsafe {
                // Its own, and not the one that AppKit gives it as long as it observes it.
                let class: *const AnyClass = msg_send![&*native, class];
                let class = class.cast_mut();
                let new = is_key as extern "C-unwind" fn(*mut AnyObject, Sel) -> Bool;
                let new = std::mem::transmute::<
                    extern "C-unwind" fn(*mut AnyObject, Sel) -> Bool,
                    Imp,
                >(new);
                objc2::ffi::class_replaceMethod(class, name, new, c"B@:".as_ptr());
            }
            own
        });
        IS_IN_FRONT.store(true, Ordering::Relaxed);
        Front(())
    }
}

impl Drop for Front {
    fn drop(&mut self) {
        IS_IN_FRONT.store(false, Ordering::Relaxed);
    }
}

/// Whether the buttons say that Tab leads to them.
static HAS_NAVIGATION: AtomicBool = AtomicBool::new(false);
/// How many times a Space has gone down on a button.
static SPACES: AtomicUsize = AtomicUsize::new(0);
/// The classes of buttons whose methods are replaced, each with what macOS has for whether
/// Tab leads to one, and for a key that goes down on it.
static BUTTONS: Mutex<Vec<(&'static AnyClass, Imp, Imp)>> = Mutex::new(Vec::new());

/// What the class of this button had before, for those two.
fn own_of(view: *mut AnyObject) -> (Imp, Imp) {
    // SAFETY: the methods are those of classes of buttons.
    let class = unsafe { &*view }.class();
    let classes = std::iter::successors(Some(class), |class| class.superclass());
    let replaced = BUTTONS.lock().unwrap();
    let mut found = classes.filter_map(|class| {
        let mut all = replaced.iter();
        all.find(|(other, ..)| std::ptr::eq(*other, class))
    });
    let (_, key_view, key_down) = found.next().expect("a class that is replaced");
    (*key_view, *key_down)
}

/// Has the buttons of the backend behave as with the setting "Keyboard navigation", as far
/// as Tab goes, and counts the Spaces that reach one, for as long as this is there. Whether
/// macOS then presses it is for macOS to say: on a locked screen it does not.
pub struct Buttons(());

impl Buttons {
    pub fn new(button: &NSControl) -> Buttons {
        extern "C-unwind" fn can_become_key_view(view: *mut AnyObject, name: Sel) -> Bool {
            if HAS_NAVIGATION.load(Ordering::Relaxed) {
                // SAFETY: the method is that of a class of buttons.
                let button = unsafe { &*view.cast::<NSControl>() };
                let is_there = !button.isHiddenOrHasHiddenAncestor() && button.isEnabled();
                return Bool::new(is_there && button.acceptsFirstResponder());
            }
            // SAFETY: the method that was there before, with what this was called with.
            unsafe {
                let own: extern "C-unwind" fn(*mut AnyObject, Sel) -> Bool =
                    std::mem::transmute(own_of(view).0);
                own(view, name)
            }
        }
        extern "C-unwind" fn key_down(view: *mut AnyObject, name: Sel, event: *mut NSEvent) {
            // SAFETY: the method is that of a class of buttons, and gets an event.
            let is_space = unsafe { &*event }.keyCode() == SPACE.1;
            if is_space {
                SPACES.fetch_add(1, Ordering::Relaxed);
            }
            // SAFETY: the method that was there before, with what this was called with.
            unsafe {
                let own: extern "C-unwind" fn(*mut AnyObject, Sel, *mut NSEvent) =
                    std::mem::transmute(own_of(view).1);
                own(view, name, event);
            }
        }
        let class = button.class();
        let [key_view, own] = [sel!(canBecomeKeyView), sel!(keyDown:)].map(|name| {
            let method = class.instance_method(name).unwrap();
            method.implementation()
        });
        let new = can_become_key_view as extern "C-unwind" fn(*mut AnyObject, Sel) -> Bool;
        // SAFETY: a method is such a pointer.
        let new = unsafe {
            std::mem::transmute::<extern "C-unwind" fn(*mut AnyObject, Sel) -> Bool, Imp>(new)
        };
        // One may have them already from the class that it is made from.
        if key_view as usize != new as usize {
            BUTTONS.lock().unwrap().push((class, key_view, own));
            // SAFETY: the methods have these signatures, and the class is one of this
            // process.
            unsafe {
                let class = std::ptr::from_ref(class).cast_mut();
                let name = sel!(canBecomeKeyView);
                objc2::ffi::class_replaceMethod(class, name, new, c"B@:".as_ptr());
                let new = key_down as extern "C-unwind" fn(*mut AnyObject, Sel, *mut NSEvent);
                let new = std::mem::transmute::<
                    extern "C-unwind" fn(*mut AnyObject, Sel, *mut NSEvent),
                    Imp,
                >(new);
                let name = sel!(keyDown:);
                objc2::ffi::class_replaceMethod(class, name, new, c"v@:@".as_ptr());
            }
        }
        HAS_NAVIGATION.store(true, Ordering::Relaxed);
        SPACES.store(0, Ordering::Relaxed);
        Buttons(())
    }

    /// How many Spaces have reached a button since the last call.
    pub fn take_spaces(&self) -> usize {
        SPACES.swap(0, Ordering::Relaxed)
    }
}

impl Drop for Buttons {
    fn drop(&mut self) {
        HAS_NAVIGATION.store(false, Ordering::Relaxed);
    }
}

define_class!(
    /// Counts the clicks on it.
    // SAFETY: `NSView` has no requirements for these methods, and there is no `Drop`.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Cell<u32>]
    struct Pad;

    impl Pad {
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _: &NSEvent) {
            self.ivars().set(self.ivars().get() + 1);
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _: Option<&NSEvent>) -> bool {
            true
        }
    }
);

#[derive(Default)]
pub struct Clicks(RefCell<Vec<usize>>);

impl Clicks {
    pub fn are(&self, expected: &[usize]) -> bool {
        *self.0.borrow() == expected
    }

    pub fn count(&self) -> usize {
        self.0.borrow().len()
    }
}

/// The characters and the number of a key.
#[derive(Clone, Copy)]
pub struct Key(pub &'static str, pub u16);

pub const TAB: Key = Key("\t", 48);
pub const BACK_TAB: Key = Key("\u{19}", 48);
pub const SPACE: Key = Key(" ", 49);
pub const RETURN: Key = Key("\r", 36);
pub const ESCAPE: Key = Key("\u{1b}", 53);

pub fn handled(result: Result<(), UsageError>) {
    result.unwrap();
}

/// A number that a handler counts.
pub fn counter() -> (Rc<Cell<u32>>, impl Fn() + 'static) {
    let count = Rc::new(Cell::new(0));
    let own = Rc::clone(&count);
    (count, move || own.set(own.get() + 1))
}

/// Whether a pixel is not the background.
pub fn is_ink(pixel: [u8; 3], background: [u8; 3]) -> bool {
    let mut pairs = pixel.into_iter().zip(background);
    pairs.any(|(a, b)| a.abs_diff(b) > 24)
}

/// An event of the Core Graphics framework.
#[repr(C)]
struct CGEvent([u8; 0]);

// SAFETY: the name is that which the framework has for the structure.
unsafe impl RefEncode for CGEvent {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("__CGEvent", &[]));
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventCreateScrollWheelEvent2(
        source: *const c_void,
        unit: u32,
        wheels: u32,
        first: i32,
        second: i32,
        third: i32,
    ) -> *mut CGEvent;
    fn CGEventSetIntegerValueField(event: *mut CGEvent, field: u32, value: i64);
    fn CFRelease(object: *const c_void);
}

/// One turn of the wheel, in pixels as a trackpad has them (unit 0) or in lines
/// (unit 1), towards the user with a negative `amount`. It is sent to nobody.
pub fn wheel(unit: u32, amount: i32) -> Retained<NSEvent> {
    tilted_wheel(unit, amount, 0)
}

/// The same with one that also goes to the side, to the right with a negative `aside`.
pub fn tilted_wheel(unit: u32, amount: i32, aside: i32) -> Retained<NSEvent> {
    scroll_event(unit, amount, aside, None)
}

/// Where a movement of the fingers on a trackpad stands.
pub const MAY_BEGIN: i64 = 128;
pub const BEGAN: i64 = 1;
pub const CHANGED: i64 = 2;
pub const ENDED: i64 = 4;

/// One event of such a movement, in pixels, as [`tilted_wheel`] has them.
pub fn swipe(phase: i64, amount: i32, aside: i32) -> Retained<NSEvent> {
    scroll_event(0, amount, aside, Some(phase))
}

fn scroll_event(unit: u32, amount: i32, aside: i32, phase: Option<i64>) -> Retained<NSEvent> {
    // `kCGScrollWheelEventScrollPhase`.
    const PHASE: u32 = 99;
    // SAFETY: makes an event, for two wheels, which is released once.
    unsafe {
        let made = CGEventCreateScrollWheelEvent2(std::ptr::null(), unit, 2, amount, aside, 0);
        if let Some(phase) = phase {
            CGEventSetIntegerValueField(made, PHASE, phase);
        }
        let event: Option<Retained<NSEvent>> =
            msg_send![NSEvent::class(), eventWithCGEvent: made.cast_const()];
        CFRelease(made.cast());
        event.unwrap()
    }
}

/// Whether the stand-in for the service for icons is silent, and what wakes those that
/// wait for it.
static IS_SILENT: Mutex<bool> = Mutex::new(false);
static ANSWERS: Condvar = Condvar::new();
static IS_ASKED_ON_MAIN: AtomicBool = AtomicBool::new(false);
static NAMED: OnceLock<Imp> = OnceLock::new();

type Named = extern "C-unwind" fn(*mut AnyObject, Sel, *mut NSString) -> *mut AnyObject;

/// Has `+[NSImage imageNamed:]` answer nothing about the icon of the application, as long
/// as this is there, as where the service of macOS for icons does not answer. Afterwards it
/// gives an image of the system that needs no service.
pub struct SilentIcons(());

impl SilentIcons {
    pub fn new() -> SilentIcons {
        extern "C-unwind" fn named(
            class: *mut AnyObject,
            name: Sel,
            of: *mut NSString,
        ) -> *mut AnyObject {
            // SAFETY: the method that was there before, and a name that AppKit takes.
            let own: Named = unsafe { std::mem::transmute(*NAMED.get().unwrap()) };
            // SAFETY: a name, and a constant of the system.
            let is_icon = unsafe { *of == *NSImageNameApplicationIcon };
            if !is_icon {
                return own(class, name, of);
            }
            if MainThreadMarker::new().is_some() {
                // Where the service is silent, the application would hang here.
                IS_ASKED_ON_MAIN.store(true, Ordering::Relaxed);
                return std::ptr::null_mut();
            }
            let silent = IS_SILENT.lock().unwrap();
            drop(ANSWERS.wait_while(silent, |silent| *silent).unwrap());
            let other = NSString::from_str("NSAscendingSortIndicator");
            own(class, name, Retained::as_ptr(&other).cast_mut())
        }
        NAMED.get_or_init(|| {
            let selector = sel!(imageNamed:);
            let method = NSImage::class().class_method(selector).unwrap();
            let own = method.implementation();
            // SAFETY: the method has this signature, and a class method is one of the
            // class of the class, in this process.
            unsafe {
                let meta = std::ptr::from_ref(NSImage::class().metaclass()).cast_mut();
                let new = std::mem::transmute::<Named, Imp>(named);
                objc2::ffi::class_replaceMethod(meta, selector, new, c"@@:@".as_ptr());
            }
            own
        });
        *IS_SILENT.lock().unwrap() = true;
        IS_ASKED_ON_MAIN.store(false, Ordering::Relaxed);
        SilentIcons(())
    }

    pub fn was_asked_on_main(&self) -> bool {
        IS_ASKED_ON_MAIN.load(Ordering::Relaxed)
    }

    pub fn answer(&self) {
        *IS_SILENT.lock().unwrap() = false;
        ANSWERS.notify_all();
    }
}

impl Drop for SilentIcons {
    fn drop(&mut self) {
        self.answer();
    }
}
