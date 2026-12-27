//! The run loop of the main thread.

use std::ptr::NonNull;

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSEvent, NSEventModifierFlags, NSEventType};
use objc2_core_foundation::{
    CFIndex, CFRetained, CFRunLoop, CFRunLoopActivity, CFRunLoopObserver, kCFRunLoopCommonModes,
    kCFRunLoopDefaultMode,
};
use objc2_foundation::NSPoint;

/// The place of the turns among those who are called before the loop sleeps. Core
/// Animation, which brings to the screen what was drawn, is at 2,000,000.
pub(crate) const TURNS: CFIndex = CFIndex::MAX - 1;
/// After the turns.
pub(crate) const LAST: CFIndex = CFIndex::MAX;

/// Calls a function each time the loop of the main thread is about to sleep, as it
/// has nothing else to do, also in a loop of AppKit that follows the mouse. Not
/// while the function runs. It ends when this is dropped.
pub(crate) struct Observer(Option<CFRetained<CFRunLoopObserver>>);

impl Observer {
    pub fn new(_: MainThreadMarker, order: CFIndex, call: impl Fn() + 'static) -> Observer {
        let call =
            move |_: *mut CFRunLoopObserver, _: CFRunLoopActivity| super::classes::guard(&call);
        let block = RcBlock::new(call);
        let when = CFRunLoopActivity::BeforeWaiting.0;
        // SAFETY: the block is called with these two arguments, and only on the main
        // thread, which this is. Core Foundation holds a copy of it.
        let observer =
            unsafe { CFRunLoopObserver::with_handler(None, when, true, order, Some(&block)) };
        if let Some(main) = CFRunLoop::main() {
            // SAFETY: a constant of the system.
            main.add_observer(observer.as_deref(), unsafe { kCFRunLoopCommonModes });
        }
        Observer(observer)
    }

    /// Like [`new`](Self::new), for the time of `work`.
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
        let _observer = Observer::new(main, order, move || unsafe { call.as_ref() }());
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
