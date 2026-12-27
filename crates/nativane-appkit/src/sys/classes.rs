//! The classes of the backend, and what AppKit tells them.

use std::any::Any;
use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Weak;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSApplicationDelegate, NSApplicationTerminateReply, NSControl,
    NSFontSetChangedNotification, NSView, NSWindow, NSWindowDelegate,
};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSSize};

use crate::backend::{Shared, Signal};
use crate::{event_loop, presence};

thread_local! {
    /// A panic that is on its way around AppKit.
    static PANIC: RefCell<Option<Box<dyn Any + Send>>> = const { RefCell::new(None) };
}

/// The panic that has happened while AppKit called the backend. It must not go
/// through AppKit.
pub(crate) fn take_panic() -> Option<Box<dyn Any + Send>> {
    PANIC.try_with(RefCell::take).ok().flatten()
}

/// Does something for AppKit, and keeps a panic from going any further. After one,
/// nothing more is done until it has been taken.
pub(super) fn guard<T: Default>(work: impl FnOnce() -> T) -> T {
    // Without the variable, the thread is ending.
    let is_panicking = PANIC.try_with(|panic| panic.borrow().is_some());
    if is_panicking == Ok(false) {
        let panic = match catch_unwind(AssertUnwindSafe(work)) {
            Ok(result) => return result,
            Err(panic) => panic,
        };
        if !event_loop::takes_panics() {
            return T::default();
        }
        PANIC.set(Some(panic));
    }
    // Again and again, as the first one may only have ended a modal window.
    event_loop::stop();
    T::default()
}

define_class!(
    /// Everything in a window. It counts from the top, as the core does.
    // SAFETY: `NSView` has no requirements for these methods, and there is no `Drop`.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    struct ContentView;

    impl ContentView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }
    }
);

pub(crate) fn new_content_view(main: MainThreadMarker) -> Retained<NSView> {
    // SAFETY: the initializer of `NSView`, which the class does not change.
    let view: Retained<ContentView> = unsafe { msg_send![ContentView::alloc(main), init] };
    view.into_super()
}

define_class!(
    /// The delegate of the windows of a backend, and the target of its controls.
    // SAFETY: `NSObject` has no requirements, and there is no `Drop`.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Weak<Shared>]
    pub(crate) struct Listener;

    // SAFETY: the protocol has no requirements.
    unsafe impl NSObjectProtocol for Listener {}

    impl Listener {
        #[unsafe(method(clicked:))]
        fn clicked(&self, sender: &NSControl) {
            self.tell(|shared| shared.signal_of(sender, Signal::Click));
        }

        /// A notification comes on the thread of whoever posts it.
        #[unsafe(method(fontsChanged:))]
        fn fonts_changed(&self, _: &NSNotification) {
            let argument: Option<&AnyObject> = None;
            // SAFETY: the method takes no argument, and nothing of this object is
            // used before it runs on the main thread.
            let () = unsafe {
                msg_send![
                    self,
                    performSelectorOnMainThread: sel!(measureAgain),
                    withObject: argument,
                    waitUntilDone: false,
                ]
            };
        }

        #[unsafe(method(measureAgain))]
        fn measure_again(&self) {
            self.tell(Shared::measure_again);
        }
    }

    // SAFETY: the methods have the signatures of the protocol.
    unsafe impl NSWindowDelegate for Listener {
        #[unsafe(method(windowShouldClose:))]
        fn window_should_close(&self, window: &NSWindow) -> bool {
            self.tell(|shared| shared.signal_of(window, Signal::Close));
            false
        }

        #[unsafe(method(windowWillResize:toSize:))]
        fn window_will_resize(&self, window: &NSWindow, size: NSSize) -> NSSize {
            self.tell(|shared| shared.limit(window, size)).unwrap_or(size)
        }

        #[unsafe(method(windowDidResize:))]
        fn window_did_resize(&self, notification: &NSNotification) {
            self.tell_window(notification, Shared::sized);
        }

        #[unsafe(method(windowDidExitFullScreen:))]
        fn window_did_exit_full_screen(&self, notification: &NSNotification) {
            self.tell_window(notification, Shared::left_full_screen);
        }

        #[unsafe(method(windowDidChangeBackingProperties:))]
        fn window_did_change_backing_properties(&self, notification: &NSNotification) {
            self.tell_window(notification, Shared::rescale);
        }
    }
);

impl Listener {
    pub fn new(main: MainThreadMarker, shared: Weak<Shared>) -> Retained<Listener> {
        let this = Listener::alloc(main).set_ivars(shared);
        // SAFETY: the initializer of `NSObject`.
        let this: Retained<Listener> = unsafe { msg_send![super(this), init] };
        let center = NSNotificationCenter::defaultCenter();
        // SAFETY: the method takes a notification. The center forgets an observer
        // that is gone.
        unsafe {
            let name = Some(NSFontSetChangedNotification);
            center.addObserver_selector_name_object(&this, sel!(fontsChanged:), name, None);
        }
        this
    }

    pub fn as_window_delegate(&self) -> &ProtocolObject<dyn NSWindowDelegate> {
        ProtocolObject::from_ref(self)
    }

    /// Tells the backend something, if it is still there.
    fn tell<T: Default>(&self, work: impl FnOnce(&Shared) -> T) -> T {
        guard(|| {
            self.ivars()
                .upgrade()
                .map_or_else(T::default, |shared| work(&shared))
        })
    }

    fn tell_window(
        &self,
        notification: &NSNotification,
        work: impl FnOnce(&Shared, nativane_core::NodeId),
    ) {
        self.tell(|shared| {
            let window = notification.object();
            if let Some(node) = window.and_then(|window| shared.node_of(&window)) {
                work(shared, node);
            }
        });
    }
}

define_class!(
    /// The delegate of `NSApplication` in a process that has none.
    // SAFETY: `NSObject` has no requirements, and there is no `Drop`.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    pub(crate) struct ProcessListener;

    // SAFETY: the protocol has no requirements.
    unsafe impl NSObjectProtocol for ProcessListener {}

    // SAFETY: the methods have the signatures of the protocol.
    unsafe impl NSApplicationDelegate for ProcessListener {
        #[unsafe(method(applicationShouldTerminate:))]
        fn application_should_terminate(&self, _: &NSApplication) -> NSApplicationTerminateReply {
            // It would end the process.
            if guard(presence::may_terminate) {
                NSApplicationTerminateReply::TerminateNow
            } else {
                NSApplicationTerminateReply::TerminateCancel
            }
        }

        /// Nothing is saved, and without an answer AppKit writes a warning.
        #[unsafe(method(applicationSupportsSecureRestorableState:))]
        fn application_supports_secure_restorable_state(&self, _: &NSApplication) -> bool {
            true
        }
    }
);

impl ProcessListener {
    pub fn new(main: MainThreadMarker) -> Retained<ProcessListener> {
        let this = ProcessListener::alloc(main).set_ivars(());
        // SAFETY: the initializer of `NSObject`.
        unsafe { msg_send![super(this), init] }
    }
}
