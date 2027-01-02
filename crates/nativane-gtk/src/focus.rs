//! Tab while nothing in a window has the focus, as the control that had it was disabled,
//! hidden or taken away. GTK would begin at the first control, or at the last. The core
//! knows where the focus was, and here it goes on from there.

use gtk4::gdk;
use gtk4::prelude::*;
use nativane_core::{NodeId, TabOrder, WidgetKind};

use crate::backend::Shared;
use crate::host::Host;
use crate::list;
use crate::radio::RadioGroup;

/// Whether a key is Tab, and then whether Shift is held with it.
fn tab(key: gdk::Key, modifiers: gdk::ModifierType) -> Option<bool> {
    let others = gdk::ModifierType::CONTROL_MASK
        | gdk::ModifierType::ALT_MASK
        | gdk::ModifierType::SUPER_MASK;
    let is_tab = matches!(key, gdk::Key::Tab | gdk::Key::KP_Tab);
    // So X and Wayland call it with Shift.
    let is_back = key == gdk::Key::ISO_Left_Tab;
    ((is_tab || is_back) && !modifiers.intersects(others))
        .then(|| is_back || modifiers.contains(gdk::ModifierType::SHIFT_MASK))
}

/// Whether Tab finds something in a widget of the application.
fn has_stop(widget: &gtk4::Widget) -> bool {
    let is_open = widget.is_mapped() && widget.is_sensitive() && widget.can_focus();
    let mut children = std::iter::successors(widget.first_child(), WidgetExt::next_sibling);
    is_open && (widget.is_focusable() || children.any(|child| has_stop(&child)))
}

impl Shared {
    /// The node whose control has the focus in a root, as `observe` says it, but also
    /// behind a Dialog.
    pub fn focused_in(&self, root: NodeId) -> Option<NodeId> {
        let window = self.gtk_window(root)?;
        let focus = self.focus_of_content(root, &window)?;
        // GTK may take it away only later.
        if !focus.is_mapped() || !focus.is_sensitive() {
            return None;
        }
        let is_last = |node: &NodeId| {
            let widget = self.widget(*node);
            widget.is_some_and(|widget| focus == widget || focus.is_ancestor(&widget))
        };
        let node = self.last_focused.get().filter(is_last).or_else(|| {
            let nodes = self.nodes.borrow();
            let mut above = std::iter::successors(Some(focus.clone()), WidgetExt::parent);
            above.find_map(|widget| {
                let mut nodes = nodes.iter();
                let (node, _) = nodes.find(|(_, entry)| entry.widget == widget)?;
                Some(*node)
            })
        })?;
        // To look for it again costs more the more controls there are. In the others there
        // are nodes, which may have it the next time.
        let has_none = !matches!(
            self.kind(node),
            Some(WidgetKind::List | WidgetKind::Tabs | WidgetKind::ScrollView) | None
        );
        self.last_focused.set(has_none.then_some(node));
        (node != root && self.top(node) == Some(root)).then_some(node)
    }

    /// Tab in the window that a root is in, while nothing there has the focus. Returns
    /// whether that was all.
    pub fn tab_pressed(
        &self,
        root: NodeId,
        window: &gtk4::Window,
        key: gdk::Key,
        modifiers: gdk::ModifierType,
    ) -> bool {
        let Some(is_back) = tab(key, modifiers) else {
            return false;
        };
        if gtk4::prelude::GtkWindowExt::focus(window).is_some() {
            return false;
        }
        let Some(order) = self.sink.tab_order(root) else {
            return false;
        };
        let direction = match is_back {
            true => gtk4::DirectionType::TabBackward,
            false => gtk4::DirectionType::TabForward,
        };
        let is_done = self.focus_first(&order, order.onward(is_back), direction) || {
            let shell = self.embedded_content(root).and_then(|own| own.parent());
            match shell {
                None => self.focus_first(&order, order.around(is_back), direction),
                Some(shell) => {
                    leave(&shell, window, direction);
                    true
                }
            }
        };
        if is_done {
            window.set_focus_visible(true);
        }
        is_done
    }

    /// Gives the focus to the first of these nodes that takes it with Tab.
    fn focus_first(
        &self,
        order: &TabOrder,
        nodes: Vec<NodeId>,
        direction: gtk4::DirectionType,
    ) -> bool {
        nodes.into_iter().any(|node| {
            let Some(widget) = self.widget(node) else {
                return false;
            };
            if let Some(tabs) = self.tabs(node) {
                return tabs.has_pages() && tabs.notebook().grab_focus();
            }
            // Not what is in it, which has a turn of its own.
            if let Some(rows) = list::rows_of(&widget) {
                return rows.grab_focus();
            }
            if self.kind(node) == Some(WidgetKind::ScrollView) {
                let is_in = |inner: &NodeId| *inner != node && self.is_in(*inner, node);
                let all = [order.onward(true), order.around(true)].concat();
                let mut inner = all.into_iter().filter(is_in);
                return !inner.any(|inner| self.is_stop(inner)) && widget.grab_focus();
            }
            self.is_stop(node) && widget.child_focus(direction)
        })
    }

    /// Whether a node is somewhere in another one.
    fn is_in(&self, node: NodeId, outer: NodeId) -> bool {
        let widget = self.widget(node).zip(self.widget(outer));
        widget.is_some_and(|(widget, outer)| widget.is_ancestor(&outer))
    }

    /// Whether Tab stops at the control of a node, which the user can reach.
    fn is_stop(&self, node: NodeId) -> bool {
        let Some(widget) = self.widget(node) else {
            return false;
        };
        if let Some(host) = widget.downcast_ref::<Host>() {
            return host.shown().is_some_and(|content| has_stop(&content));
        }
        let group = widget.downcast_ref::<RadioGroup>();
        group.is_none_or(RadioGroup::has_options) && self.kind(node) != Some(WidgetKind::ScrollView)
    }
}

/// Has Tab go on in the window around an embedded Window, from the place of its widget.
/// GTK knows the way from what it takes to have the focus in each widget, and goes round
/// if there is nothing further on.
fn leave(shell: &gtk4::Widget, window: &gtk4::Window, direction: gtk4::DirectionType) {
    let around = || {
        let above = std::iter::successors(Some(shell.clone()), WidgetExt::parent);
        above.zip(std::iter::successors(shell.parent(), WidgetExt::parent))
    };
    for (child, parent) in around() {
        parent.set_focus_child(Some(&child));
    }
    // The way begins behind the widget, or before it.
    let was_open = shell.can_focus();
    shell.set_can_focus(false);
    let is_done = window.child_focus(direction);
    shell.set_can_focus(was_open);
    let focus = gtk4::prelude::GtkWindowExt::focus(window);
    for (child, parent) in around() {
        let is_on_way = focus
            .as_ref()
            .is_some_and(|focus| *focus == child || focus.is_ancestor(&child));
        if !is_on_way && parent.focus_child().as_ref() == Some(&child) {
            parent.set_focus_child(None::<&gtk4::Widget>);
        }
    }
    if !is_done {
        window.child_focus(direction);
    }
}
