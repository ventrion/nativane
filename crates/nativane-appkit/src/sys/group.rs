//! What a screen reader is told of a Column, a Row or a Grid with a name, which has no view.

use std::rc::Weak;

use nativane_core::NodeId;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilityElement, NSAccessibilityGroupRole,
    NSAccessibilityPostNotification, NSAccessibilityRole,
    NSAccessibilityUIElementDestroyedNotification, NSAccessibilityUnignoredAncestor,
    NSAccessibilityUnignoredChildren, NSView,
};
use objc2_foundation::{NSArray, NSRect, NSString};

use super::classes::guard;
use crate::backend::Shared;

/// The node that a group stands for.
pub(crate) struct Place {
    shared: Weak<Shared>,
    node: NodeId,
}

define_class!(
    /// A group of controls. It asks the backend for everything when it is asked.
    // SAFETY: `NSAccessibilityElement` has no requirements for these methods, and there
    // is no `Drop`.
    #[unsafe(super = NSAccessibilityElement)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Place]
    pub(crate) struct Group;

    impl Group {
        #[unsafe(method_id(accessibilityRole))]
        fn accessibility_role(&self) -> Option<Retained<NSAccessibilityRole>> {
            // SAFETY: a constant of the system.
            self.ask(|_, _| Some(unsafe { NSAccessibilityGroupRole }.into()))
        }

        #[unsafe(method(isAccessibilityEnabled))]
        fn is_accessibility_enabled(&self) -> bool {
            let is_enabled = self.ask(|shared, node| Some(shared.is_group_enabled(node)));
            is_enabled.unwrap_or(false)
        }

        #[unsafe(method_id(accessibilityLabel))]
        fn accessibility_label(&self) -> Option<Retained<NSString>> {
            self.ask(|shared, node| shared.group_name(node))
        }

        #[unsafe(method_id(accessibilityHelp))]
        fn accessibility_help(&self) -> Option<Retained<NSString>> {
            self.ask(|shared, node| shared.group_description(node))
        }

        /// On the screen.
        #[unsafe(method(accessibilityFrame))]
        fn accessibility_frame(&self) -> NSRect {
            let frame = self.ask(|shared, node| shared.place_on_screen(node));
            frame.unwrap_or(NSRect::ZERO)
        }

        #[unsafe(method_id(accessibilityChildren))]
        fn accessibility_children(&self) -> Option<Retained<NSArray>> {
            self.ask(|shared, node| Some(shared.accessible_in(node)))
        }

        #[unsafe(method_id(accessibilityParent))]
        fn accessibility_parent(&self) -> Option<Retained<AnyObject>> {
            self.ask(|shared, node| shared.accessible_around(node))
        }
    }
);

impl Group {
    pub fn new(main: MainThreadMarker, shared: Weak<Shared>, node: NodeId) -> Retained<Group> {
        let this = Group::alloc(main).set_ivars(Place { shared, node });
        // SAFETY: the initializer of `NSObject`.
        unsafe { msg_send![super(this), init] }
    }

    /// Nothing if it is no group any more.
    fn ask<T>(&self, answer: impl FnOnce(&Shared, NodeId) -> Option<T>) -> Option<T> {
        let place = self.ivars();
        guard(|| {
            let shared = place.shared.upgrade()?;
            let is_there = shared.has_group(place.node);
            is_there.then(|| answer(&shared, place.node)).flatten()
        })
    }
}

/// Tells whoever holds a group that it is gone.
pub(crate) fn tell_gone(group: &Group) {
    // SAFETY: it takes part in the accessibility, and the other is a constant of the system.
    unsafe {
        NSAccessibilityPostNotification(group, NSAccessibilityUIElementDestroyedNotification);
    }
}

/// What a screen reader finds of these objects: themselves, or what is in them.
pub(crate) fn told(objects: &[Retained<AnyObject>]) -> Retained<NSArray> {
    let objects = NSArray::from_retained_slice(objects);
    // SAFETY: views and groups take part in the accessibility.
    unsafe { NSAccessibilityUnignoredChildren(&objects) }
}

/// The next object around a view that a screen reader is told of, such as its window.
pub(crate) fn told_around(view: &NSView) -> Option<Retained<AnyObject>> {
    // SAFETY: a view takes part in the accessibility.
    unsafe { NSAccessibilityUnignoredAncestor(view) }
}

/// Says what a view is in for a screen reader.
pub(crate) fn put_into_group(view: &NSView, around: Option<&AnyObject>) {
    // SAFETY: it is a group or a window.
    unsafe { view.setAccessibilityParent(around) };
}
