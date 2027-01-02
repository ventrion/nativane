//! Tab while nothing in a window has the focus, as the control that had it was disabled,
//! hidden or taken away. The window has the keys itself then, and AppKit would begin at the
//! first control, or at the last. The core knows where the focus was, and here it goes on
//! from there. AppKit itself finds the next view, from the one beside the place in its chain.

use nativane_core::NodeId;
use objc2::rc::Retained;
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType, NSView, NSWindow};

use crate::backend::Shared;
use crate::sys;

/// The views of a window in the order of Tab, in which AppKit has them too.
pub(crate) struct Chain {
    /// What stands before the first one.
    pub before: Retained<NSView>,
    /// For each node with a view in it, the first of these views and the last. It has more
    /// than one only for what is in a NativeHost.
    pub stops: Vec<(NodeId, Retained<NSView>, Retained<NSView>)>,
    /// What stands behind the last one.
    pub behind: Retained<NSView>,
}

impl Shared {
    /// The node whose control has the focus in a root, also behind a Dialog.
    pub fn focused_in(&self, root: NodeId) -> Option<NodeId> {
        let node = self.focus_in(&*self.window(root)?)?;
        (node != root && Self::top(&self.nodes.borrow(), node) == Some(root)).then_some(node)
    }

    /// Where something has the focus, Tab does not go on from where it was before. AppKit
    /// gives it to the views of the application, and to those of a program around embedded
    /// Windows, without the core. So this is looked at before the loop sleeps, and when the
    /// core asks.
    pub fn end_places(&self) {
        let windows = self.windows().into_iter();
        let focused = windows.filter(|(_, window)| !has_keys_itself(window));
        focused.for_each(|(root, _)| self.sink.focus_gained(root));
    }

    /// Does what Tab does while nothing in the window of a root has the focus. Returns
    /// whether that was all.
    pub fn tab_from_place(&self, root: NodeId, window: &NSWindow, event: &NSEvent) -> bool {
        let others = NSEventModifierFlags::Command
            | NSEventModifierFlags::Control
            | NSEventModifierFlags::Option;
        let is_pressed = event.r#type() == NSEventType::KeyDown && sys::is_tab(event);
        if !is_pressed || event.modifierFlags().intersects(others) || !has_keys_itself(window) {
            return false;
        }
        let Some(order) = self.sink.tab_order(root) else {
            return false;
        };
        let Some(chain) = self.order_tab(root) else {
            return false;
        };
        let is_back = event.modifierFlags().contains(NSEventModifierFlags::Shift);
        let place_of = |node| chain.stops.iter().position(|(stop, ..)| *stop == node);
        // The nearest in the direction of Tab. AppKit passes over it if it takes no focus.
        let nearest = order.onward(is_back).into_iter().find_map(place_of);
        if is_back {
            let behind = nearest.map_or(0, |nearest| nearest + 1);
            let behind = chain.stops.get(behind);
            window.selectKeyViewPrecedingView(behind.map_or(&chain.behind, |(_, first, _)| first));
        } else {
            let before = nearest.unwrap_or(chain.stops.len()).checked_sub(1);
            let before = before.and_then(|before| chain.stops.get(before));
            window.selectKeyViewFollowingView(before.map_or(&chain.before, |(_, _, last)| last));
        }
        true
    }
}

/// Whether nothing in a window has the focus.
fn has_keys_itself(window: &NSWindow) -> bool {
    let focus = window.firstResponder();
    focus.is_none_or(|focus| sys::number(&focus) == sys::number(window))
}
