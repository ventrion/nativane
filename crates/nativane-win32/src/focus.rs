//! Tab while nothing in a window has the focus, as the control that had it was disabled,
//! hidden or taken away. The window has it itself then, so that keys arrive. Windows would
//! find no control before it, and the first one behind it. The core knows where the focus
//! was, and here it goes on from there.

use nativane_core::{NodeId, WidgetKind};
use windows::Win32::Foundation::HWND;

use crate::backend::Shared;
use crate::sys;

impl Shared {
    /// The node whose control has the focus in a root, or gets it back with the keyboard,
    /// also behind a Dialog.
    pub fn focused_in(&self, root: NodeId) -> Option<NodeId> {
        let node = sys::find_above(self.focus_in(root)?, |handle| self.node_of(handle))?;
        (node != root && Self::top(&self.nodes.borrow(), node) == Some(root)).then_some(node)
    }

    /// Does what Tab does while the window of a root, or what an embedded Window has for its
    /// content, has the focus itself. Returns whether that was all. At the end of the tree
    /// it goes around if `window` has all that takes the focus. Else what Windows does from
    /// the content is right: it goes on in the window around.
    pub fn tab_from_place(&self, message: &sys::Taken, window: HWND, has_all: bool) -> bool {
        if sys::focus() != window || !message.is_tab_for_dialog(window) {
            return false;
        }
        let root = self
            .windows()
            .into_iter()
            .find(|(_, handle)| *handle == window);
        let Some(order) = root.and_then(|(root, _)| self.sink.tab_order(root)) else {
            return false;
        };
        let is_back = sys::is_shift_held();
        let mut nodes = order.onward(is_back);
        if has_all {
            nodes.extend(order.around(is_back));
        }
        let mut stops = nodes.into_iter();
        let stop = stops.find_map(|node| self.stop_of(node, is_back));
        if let Some(stop) = stop {
            sys::tab_to(window, stop);
        }
        stop.is_some()
    }

    /// Where Tab stops at a node that the user can reach, or Shift and Tab with `is_back`.
    /// After [`choose_tab_stops`](Self::choose_tab_stops).
    fn stop_of(&self, node: NodeId, is_back: bool) -> Option<HWND> {
        let (kind, control, has_page) = {
            let nodes = self.nodes.borrow();
            let entry = nodes.get(&node)?;
            let has_page = entry.pages.shown.is_some();
            (entry.kind, entry.control.as_ref()?.handle, has_page)
        };
        match kind {
            WidgetKind::NativeHost => sys::tab_stop(self.content(node)?, is_back),
            // Not one without options.
            WidgetKind::RadioGroup => sys::radio_target(control),
            WidgetKind::Tabs => has_page.then_some(control),
            // Only while it can scroll and nothing in it takes the focus.
            WidgetKind::ScrollView => sys::is_tab_stop(control).then_some(control),
            // A List too, whatever was chosen for the dialogs of Windows.
            _ => Some(control),
        }
    }
}
