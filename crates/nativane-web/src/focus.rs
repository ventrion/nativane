//! Where Tab goes on while nothing has the focus. A browser keeps that place by itself, also
//! once the element is gone: its "sequential focus navigation starting point". Only after a
//! Dialog it is where that was. So then, if no control gets the focus back, the browser is
//! shown the place that the core knows.

use nativane_core::{NodeId, WidgetKind};
use web_sys::FocusOptions;

use crate::backend::{Page, create_element};

impl Page {
    /// The node in a root that has the focus now. What is behind a Dialog has it not, until
    /// that is gone.
    pub(crate) fn focused_in(&self, root: NodeId) -> Option<NodeId> {
        let active = self.focused_element()?;
        let nodes = self.nodes.borrow();
        let has_it = |node: &NodeId| {
            nodes.get(node).is_some_and(|state| match state.kind {
                WidgetKind::NativeHost => self.hosts.is_focused(*node),
                // What is in the control has it.
                WidgetKind::RadioGroup
                | WidgetKind::Tabs
                | WidgetKind::ScrollView
                | WidgetKind::List => self.holds_focus(state),
                _ => state.control == active,
            })
        };
        // To look for it again costs more the more controls there are.
        let before = self.last_focused.get().filter(has_it);
        let node = before.or_else(|| nodes.keys().copied().find(has_it))?;
        self.last_focused.set(Some(node));
        let is_in = nodes
            .get(&root)
            .zip(nodes.get(&node))
            .is_some_and(|(root, node)| root.element.contains(Some(&node.element)));
        (is_in && node != root).then_some(node)
    }

    /// Has the browser go on with Tab from where the focus was in the Dialog in front, or in
    /// the Window without one, if nothing has it. After the turn, as the core knows it then.
    pub(crate) fn go_on_from_place(&self) {
        if self.focused_element().is_some() {
            return;
        }
        let front = self.dialogs.modal.borrow().last().map(|(node, _)| *node);
        let window = || self.window.borrow().as_ref().map(|(node, _)| *node);
        let order = front.or_else(window);
        let order = order.and_then(|root| self.input.sink().tab_order(root));
        let Some(order) = order else {
            return;
        };
        let element_of = |node: NodeId| {
            let nodes = self.nodes.borrow();
            nodes.get(&node).map(|node| node.element.clone())
        };
        let Ok(mark) = create_element(&self.document, "span") else {
            return;
        };
        mark.set_tab_index(-1);
        // It is gone before anything is drawn or laid out around it.
        mark.style()
            .set_css_text("position: absolute; outline: none");
        let behind = order.onward(false).into_iter().next().and_then(element_of);
        let before = || order.onward(true).into_iter().next().and_then(element_of);
        let is_placed = match behind {
            Some(behind) => behind.before_with_node_1(&mark).is_ok(),
            None => before().is_some_and(|before| before.after_with_node_1(&mark).is_ok()),
        };
        if is_placed {
            let options = FocusOptions::new();
            options.set_prevent_scroll(true);
            let _ = mark.focus_with_options(&options);
            mark.remove();
        }
    }
}
