//! The run loop of the main thread.

use std::cell::Cell;
use std::ptr::NonNull;
use std::rc::Rc;
use std::time::Duration;

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSEvent, NSEventModifierFlags, NSEventType};
use objc2_core_foundation::{
    CFAbsoluteTimeGetCurrent, CFIndex, CFRetained, CFRunLoop, CFRunLoopActivity, CFRunLoopObserver,
    CFRunLoopTimer, kCFRunLoopCommonModes, kCFRunLoopDefaultMode,
};
use objc2_foundation::NSPoint;
#[cfg(feature = "host-input")]
use {
    objc2_core_foundation::{CFArray, CFRunLoopSource, CFRunLoopSourceContext, CFString},
    std::ffi::c_void,
};

/// The place of the turns among those who are called before the loop sleeps. Core
/// Animation, which brings to the screen what was drawn, is at 2,000,000.
pub(crate) const TURNS: CFIndex = CFIndex::MAX - 1;
/// After the turns.
pub(crate) const LAST: CFIndex = CFIndex::MAX;

/// Calls a function at a moment of each round of the loop of the main thread, also
/// in a loop of AppKit that follows the mouse. Not while the function runs. It ends
/// when this is dropped.
pub(crate) struct Observer(Option<CFRetained<CFRunLoopObserver>>);

impl Observer {
    /// Calls it each time the loop is about to sleep, as it has nothing else to do.
    pub fn before_sleep(
        main: MainThreadMarker,
        order: CFIndex,
        call: impl Fn() + 'static,
    ) -> Observer {
        Observer::new(main, CFRunLoopActivity::BeforeWaiting, order, call)
    }

    /// Calls it each time a run of the loop ends. A loop that polls never sleeps,
    /// but each of its runs ends.
    pub fn after_run(
        main: MainThreadMarker,
        order: CFIndex,
        call: impl Fn() + 'static,
    ) -> Observer {
        Observer::new(main, CFRunLoopActivity::Exit, order, call)
    }

    fn new(
        _: MainThreadMarker,
        when: CFRunLoopActivity,
        order: CFIndex,
        call: impl Fn() + 'static,
    ) -> Observer {
        let call =
            move |_: *mut CFRunLoopObserver, _: CFRunLoopActivity| super::classes::guard(&call);
        let block = RcBlock::new(call);
        // SAFETY: the block is called with these two arguments, and only on the main
        // thread, which this is. Core Foundation holds a copy of it.
        let observer =
            unsafe { CFRunLoopObserver::with_handler(None, when.0, true, order, Some(&block)) };
        if let Some(main) = CFRunLoop::main() {
            // SAFETY: a constant of the system.
            main.add_observer(observer.as_deref(), unsafe { kCFRunLoopCommonModes });
        }
        Observer(observer)
    }

    /// Like [`before_sleep`](Self::before_sleep), for the time of `work`.
    pub fn during<T>(
        main: MainThreadMarker,
        order: CFIndex,
        call: &dyn Fn(),
        work: impl FnOnce() -> T,
    ) -> T {
        let call: NonNull<dyn Fn() + '_> = NonNull::from(call);
        // SAFETY: only the lifetime changes. The observer, which alone has the
        // pointer, ends before `call` does: with this function.
        let call: NonNull<dyn Fn()> = unsafe { std::mem::transmute(call) };
        // SAFETY: as above.
        let _observer = Observer::before_sleep(main, order, move || unsafe { call.as_ref() }());
        work()
    }
}

impl Drop for Observer {
    fn drop(&mut self) {
        if let Some(observer) = &self.0 {
            observer.invalidate();
        }
    }
}

/// Wakes the loop of the main thread once, after a time, also in a loop of AppKit that follows
/// the mouse. Not any more when this is dropped.
pub(crate) struct Alarm {
    timer: Option<CFRetained<CFRunLoopTimer>>,
    has_rung: Rc<Cell<bool>>,
}

impl Alarm {
    pub fn after(_: MainThreadMarker, time: Duration) -> Alarm {
        let has_rung = Rc::new(Cell::new(false));
        let rings = Rc::clone(&has_rung);
        let block = RcBlock::new(move |_: *mut CFRunLoopTimer| rings.set(true));
        let when = CFAbsoluteTimeGetCurrent() + time.as_secs_f64();
        // SAFETY: the block is called with this argument, and only on the main thread, which
        // this is. Core Foundation holds a copy of it.
        let timer = unsafe { CFRunLoopTimer::with_handler(None, when, 0.0, 0, 0, Some(&block)) };
        if let Some(main) = CFRunLoop::main() {
            // SAFETY: a constant of the system.
            main.add_timer(timer.as_deref(), unsafe { kCFRunLoopCommonModes });
        }
        Alarm { timer, has_rung }
    }

    pub fn has_rung(&self) -> bool {
        self.has_rung.get()
    }
}

impl Drop for Alarm {
    fn drop(&mut self) {
        if let Some(timer) = &self.timer {
            timer.invalidate();
        }
    }
}

/// Has the loop of the main thread, which this is, go round once without waiting.
pub(crate) fn pass_once() {
    // SAFETY: a constant of the system.
    let usual = unsafe { kCFRunLoopDefaultMode };
    CFRunLoop::run_in_mode(usual, 0.0, false);
}

/// Does something on the main thread, which this is, when its loop goes on, also in one of
/// AppKit that follows the mouse. The observers are told meanwhile, as they are of an event.
pub(crate) fn later(work: impl FnOnce() + 'static) {
    let work = Cell::new(Some(work));
    let block = RcBlock::new(move || {
        if let Some(work) = work.take() {
            super::classes::guard(work);
        }
    });
    if let Some(main) = CFRunLoop::main() {
        // SAFETY: the modes are a constant of the system, and the loop holds a copy of the
        // block, which it calls on this thread.
        unsafe {
            let modes = kCFRunLoopCommonModes.map(|modes| modes.as_ref());
            main.perform_block(modes, Some(&block));
        }
        main.wake_up();
    }
}

/// Has the loop of the main thread call something whenever any thread asks for it, whichever mode
/// it is in. That may be one of a control, and a loop that only polls is in none most of the
/// time.
///
/// A block would not do (`CFRunLoopPerformBlock`): while the loop handles one that runs a loop
/// itself, all others that waited then wait for its end.
#[cfg(feature = "host-input")]
pub(crate) struct Call(Option<CFRetained<CFRunLoopSource>>);

// SAFETY: any thread may use a source and the loop of the main thread. What it calls is a
// function, and is called on the main thread.
#[cfg(feature = "host-input")]
unsafe impl Send for Call {}
// SAFETY: as above.
#[cfg(feature = "host-input")]
unsafe impl Sync for Call {}

#[cfg(feature = "host-input")]
impl Call {
    pub fn new(call: fn()) -> Call {
        unsafe extern "C-unwind" fn perform(call: *mut c_void) {
            // SAFETY: what was given to the source below.
            super::classes::guard(unsafe { std::mem::transmute::<*mut c_void, fn()>(call) });
        }
        let mut context = CFRunLoopSourceContext {
            version: 0,
            info: call as *mut c_void,
            retain: None,
            release: None,
            copyDescription: None,
            equal: None,
            hash: None,
            schedule: None,
            cancel: None,
            perform: Some(perform),
        };
        // SAFETY: the source copies the context, and a function is always there.
        Call(unsafe { CFRunLoopSource::new(None, 0, &raw mut context) })
    }

    pub fn ask(&self) {
        let Some(main) = CFRunLoop::main() else {
            return;
        };
        let all = main.all_modes();
        // SAFETY: it has the names of the modes.
        let all = all.map(|all| unsafe { CFRetained::cast_unchecked::<CFArray<CFString>>(all) });
        for mode in all.iter().flat_map(|all| all.iter()) {
            // Only once for each, and not any more when it is invalid.
            main.add_source(self.0.as_deref(), Some(&mode));
        }
        if let Some(source) = &self.0 {
            source.signal();
        }
        main.wake_up();
    }

    /// Nothing is called any more.
    pub fn end(&self) {
        if let Some(source) = &self.0 {
            source.invalidate();
        }
    }
}

/// Wakes the loop of the main thread, from any thread. If it is not asleep, it does
/// not fall asleep the next time.
pub(crate) fn wake() {
    if let Some(main) = CFRunLoop::main() {
        main.wake_up();
    }
}

/// Ends [`NSApplication::run`], or the loop of AppKit for a modal window that runs in
/// it.
pub(crate) fn stop(app: &NSApplication) {
    // It is not running any more once it was stopped.
    if !app.isRunning() {
        return;
    }
    app.stop(None);
    // It looks after the next event.
    post_nothing(app);
}

/// An event that means nothing.
pub(crate) fn post_nothing(app: &NSApplication) {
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
    if let Some(event) = event {
        app.postEvent_atStart(&event, false);
    }
}

/// Whether the loop is that of `NSApplication` itself, and not one that a control, a
/// window or a menu runs while it handles an event.
pub(crate) fn is_outermost() -> bool {
    let mode = CFRunLoop::main().and_then(|main| main.current_mode());
    // SAFETY: a constant of the system.
    let usual = unsafe { kCFRunLoopDefaultMode };
    mode.as_deref() == usual
}
