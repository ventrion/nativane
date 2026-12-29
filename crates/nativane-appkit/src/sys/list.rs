//! The view around a row of a List.

use std::cell::Cell;
use std::rc::Weak;

use nativane_core::NodeId;
use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSAccessibilityRole, NSAccessibilityRowRole, NSView};
use objc2_foundation::{NSArray, NSInteger};

use super::classes::{Listener, guard};
use crate::backend::Shared;

/// What the view around a row knows.
pub(crate) struct OfRow {
    shared: Weak<Shared>,
    row: NodeId,
    /// Its place among all rows.
    place: Cell<usize>,
    /// Whether the row has left its List, and is gone or waits for another place.
    is_left: Cell<bool>,
}

define_class!(
    /// The view around a row of a List. It counts from the top, as the core does, cuts off
    /// what is larger than the row, and says its place to screen readers.
    // SAFETY: `NSView` has no requirements for these methods, and there is no `Drop`.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = OfRow]
    pub(crate) struct RowView;

    impl RowView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(isAccessibilityElement))]
        fn is_accessibility_element(&self) -> bool {
            true
        }

        #[unsafe(method_id(accessibilityRole))]
        fn accessibility_role(&self) -> Option<Retained<NSAccessibilityRole>> {
            // SAFETY: a constant of the system.
            Some(unsafe { NSAccessibilityRowRole }.into())
        }

        /// Counted from 0, of the number that the view around all rows says.
        #[unsafe(method(accessibilityIndex))]
        fn accessibility_index(&self) -> NSInteger {
            NSInteger::try_from(self.ivars().place.get()).unwrap_or(NSInteger::MAX)
        }

        /// The groups in it too, which are no views.
        #[unsafe(method_id(accessibilityChildren))]
        fn accessibility_children(&self) -> Option<Retained<NSArray>> {
            let own = guard(|| {
                let shared = self.ivars().shared.upgrade()?;
                shared.accessible_in_row(self.ivars().row)
            });
            if own.is_some() {
                own
            } else {
                // SAFETY: with what this method was called with.
                unsafe { msg_send![super(self), accessibilityChildren] }
            }
        }
    }
);

impl RowView {
    pub fn new(main: MainThreadMarker, listener: &Listener, row: NodeId) -> Retained<RowView> {
        let this = RowView::alloc(main).set_ivars(OfRow {
            shared: listener.ivars().clone(),
            row,
            place: Cell::new(0),
            is_left: Cell::new(false),
        });
        // SAFETY: the initializer of `NSView`.
        let this: Retained<RowView> = unsafe { msg_send![super(this), init] };
        this.setClipsToBounds(true);
        this
    }

    pub fn set_place(&self, place: usize) {
        self.ivars().place.set(place);
    }

    pub fn set_left(&self, is_left: bool) {
        self.ivars().is_left.set(is_left);
    }

    pub fn is_left(&self) -> bool {
        self.ivars().is_left.get()
    }
}
