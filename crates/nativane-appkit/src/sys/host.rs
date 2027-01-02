//! The view of a NativeHost, and what is asked of the views of the application.

use std::cell::Cell;

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSEvent, NSView};
use objc2_foundation::NSPoint;

use crate::backend::all_backends;

define_class!(
    /// The view of a NativeHost, around that of the application.
    // SAFETY: `NSView` has no requirements for these methods, and there is no `Drop`.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Cell<bool>]
    pub(crate) struct HostView;

    impl HostView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        /// For what is in it and draws itself, as a view of AppKit does not know this. So
        /// `NSControl` calls it.
        #[unsafe(method(isEnabled))]
        fn enabled(&self) -> bool {
            self.is_enabled()
        }

        /// The view under the mouse: nothing in a host that is disabled.
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, place: NSPoint) -> Option<Retained<NSView>> {
            if self.is_enabled() {
                // SAFETY: with what this method was called with.
                unsafe { msg_send![super(self), hitTest: place] }
            } else {
                None
            }
        }

        /// AppKit asks all views of a window for a key such as Command and S.
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> bool {
            // SAFETY: with what this method was called with.
            self.is_enabled() && unsafe { msg_send![super(self), performKeyEquivalent: event] }
        }

        /// Whoever takes the view away: it does not leave the focus to the next one.
        #[unsafe(method(willRemoveSubview:))]
        fn will_remove_subview(&self, view: &NSView) {
            super::classes::guard(|| {
                if drop_focus_in(view) {
                    for shared in all_backends() {
                        let host = shared.node_of(self);
                        host.into_iter().for_each(|host| shared.sink.focus_lost(host));
                    }
                }
            });
            // SAFETY: with what this method was called with.
            unsafe { msg_send![super(self), willRemoveSubview: view] }
        }
    }
);

impl HostView {
    pub fn new(main: MainThreadMarker) -> Retained<HostView> {
        let this = HostView::alloc(main).set_ivars(Cell::new(true));
        // SAFETY: the initializer of `NSView`.
        let this: Retained<HostView> = unsafe { msg_send![super(this), init] };
        // The default depends on what the program was linked for.
        this.setClipsToBounds(false);
        this
    }

    fn is_enabled(&self) -> bool {
        self.ivars().get()
    }

    /// Whether the user reaches what is in it. AppKit has no disabled views.
    pub fn set_enabled(&self, is_enabled: bool) {
        if self.ivars().replace(is_enabled) != is_enabled {
            redraw_in(self);
        }
    }
}

/// Has all that is in a view drawn anew, as each may draw itself.
fn redraw_in(view: &NSView) {
    for inner in view.subviews() {
        inner.setNeedsDisplay(true);
        redraw_in(&inner);
    }
}

/// Has the window take the focus from what is in a view, or from the view itself. Returns
/// whether one of them had it.
fn drop_focus_in(view: &NSView) -> bool {
    let Some(window) = view.window() else {
        return false;
    };
    let focus = window.firstResponder();
    let focus = focus.and_then(|focus| focus.downcast::<NSView>().ok());
    let had_it = focus.is_some_and(|focus| focus.isDescendantOf(view));
    if had_it {
        window.makeFirstResponder(None);
    }
    had_it
}

/// The name of the class of a view, also if somebody watches it, for which macOS
/// makes a class of its own.
pub(crate) fn class_name(view: &AnyObject) -> String {
    // SAFETY: a method of every object.
    let class: &AnyClass = unsafe { msg_send![view, class] };
    class.name().to_string_lossy().into_owned()
}

/// The view that gets the focus after this one with Tab.
pub(crate) fn next_in_chain(view: &NSView) -> Option<Retained<NSView>> {
    // SAFETY: AppKit takes a view that goes out of the chain.
    unsafe { view.nextKeyView() }
}
