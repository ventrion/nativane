//! Tab while nothing in a window has the focus, as the control that had it was disabled,
//! hidden or taken away. The window has it itself then, so that keys arrive. Windows would
//! find no control before it, and the first one behind it. The core knows where the focus
//! was, and here it goes on from there.

use nativane_core::{NodeId, WidgetKind};
use windows::Win32::Foundation::HWND;

use crate::backend::Shared;
use crate::sys;

/// Where Tab goes from a place where the focus was.
pub(crate) enum TabWay {
    /// To this control, which may be one of the program around an embedded Window.
    To(HWND),
    /// Nothing comes in the tree any more, so Windows is to do what it does from this
    /// control, the last one in that direction: it goes around, or on in the window around
    /// an embedded one.
    OnFrom(HWND),
}

impl Shared {
    /// The node whose control has the focus in a root, or gets it back with the keyboard,
    /// also behind a Dialog.
    pub fn focused_in(&self, root: NodeId) -> Option<NodeId> {
        let node = sys::find_above(self.focus_in(root)?, |handle| self.node_of(handle))?;
        (node != root && Self::top(&self.nodes.borrow(), node) == Some(root)).then_some(node)
    }

    /// Where Tab goes while the window of a root, or what an embedded Window has for its
    /// content, has the focus itself. `None` if nothing in it has lost the focus. After
    /// [`choose_tab_stops`](Self::choose_tab_stops).
    pub fn way_from_place(&self, message: &sys::Taken, window: HWND) -> Option<TabWay> {
        if sys::focus() != window || !message.is_tab_for_dialog(window) {
            return None;
        }
        let root = self
            .windows()
            .into_iter()
            .find(|(_, handle)| *handle == window);
        let order = root.and_then(|(root, _)| self.sink.tab_order(root))?;
        let is_back = sys::is_shift_held();
        let mut nodes = order.onward(is_back).into_iter();
        let stop = nodes.find_map(|node| self.stop_of(node, is_back));
        let end = || {
            let end = sys::tab_stop_in(window, !is_back)?;
            if message.is_tab_for_dialog(end) {
                return Some(TabWay::OnFrom(end));
            }
            // It would take the key for itself, as a field does in which Tab is typed.
            let next = sys::next_tab_stop(sys::top(window), end, is_back);
            Some(TabWay::To(next.unwrap_or(end)))
        };
        stop.map(TabWay::To).or_else(end)
    }

    /// Where Tab stops at a node that the user can reach, or Shift and Tab with `is_back`.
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
