//! The view of a RadioGroup, with a radio button for each option. AppKit takes the
//! radio buttons of one view and one action for a group, so each RadioGroup has a
//! view of its own.

use std::cell::Cell;

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSAccessibility, NSAccessibilityRadioGroupRole, NSButton, NSView};
use objc2_foundation::NSString;

use super::Listener;

/// A radio button that tells `listener` of each click.
pub(crate) fn new_radio(main: MainThreadMarker, listener: Option<&Listener>) -> Retained<NSButton> {
    let target = listener.map(|listener| -> &objc2::runtime::AnyObject { listener });
    let action = listener.map(|_| sel!(optionChosen:));
    // SAFETY: the method takes the sender. The button does not hold its target, and
    // the backend takes that away from it before it drops the listener.
    unsafe { NSButton::radioButtonWithTitle_target_action(&NSString::new(), target, action, main) }
}

define_class!(
    /// It counts from the top, as the core does.
    // SAFETY: `NSView` has no requirements for these methods, and there is no `Drop`.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Cell<usize>]
    pub(crate) struct RadioView;

    impl RadioView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }
    }
);

impl RadioView {
    /// Without buttons.
    pub fn new(main: MainThreadMarker) -> Retained<RadioView> {
        let this = RadioView::alloc(main).set_ivars(Cell::new(0));
        // SAFETY: the initializer of `NSView`.
        let this: Retained<RadioView> = unsafe { msg_send![super(this), init] };
        // A screen reader finds the group, and the buttons in it.
        this.setAccessibilityElement(true);
        // SAFETY: a constant of the system.
        this.setAccessibilityRole(Some(unsafe { NSAccessibilityRadioGroupRole }));
        this
    }

    /// Every button that it has, also those for which there is no option any more.
    /// They stay, hidden, as AppKit may be in one of their methods.
    pub fn all(&self) -> Vec<Retained<NSButton>> {
        let views = self.subviews().to_vec().into_iter();
        views.filter_map(|view| view.downcast().ok()).collect()
    }

    /// The buttons of the options, in their order.
    pub fn buttons(&self) -> Vec<Retained<NSButton>> {
        let mut all = self.all();
        all.truncate(self.ivars().get());
        all
    }

    /// How many of the buttons have an option.
    pub fn set_count(&self, count: usize) {
        self.ivars().set(count);
    }
}
