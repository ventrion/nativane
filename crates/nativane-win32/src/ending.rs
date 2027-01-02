//! How the windows of nodes that are gone end, without those of the nodes that stay.

use std::collections::{HashMap, HashSet};

use nativane_core::{BackendError, NodeId};
use windows::Win32::Foundation::HWND;

use crate::backend::{Node, Shared};
use crate::list::Part;
use crate::sys;

fn key(window: HWND) -> isize {
    window.0 as isize
}

impl Shared {
    /// Destroys these windows. Nothing else ends one while the application goes on, apart
    /// from a control that is made anew, with nothing in it.
    ///
    /// Windows destroys what is in a window with it. What belongs to a node that stays is
    /// taken out before, whyever it is still there, and goes to where it belongs.
    pub fn end_windows(&self, going: Vec<HWND>) -> Result<(), BackendError> {
        if going.is_empty() {
            return Ok(());
        }
        let staying = self.staying_in(&going);
        let focus = sys::focus();
        let has_focus = staying
            .iter()
            .any(|(window, _)| sys::contains(*window, focus));
        for (window, _) in &staying {
            self.close_lists_inside(*window);
            sys::release_mouse(*window);
            sys::move_into(*window, self.hub);
        }
        let homeless = self.note_in_hub(&staying);
        for window in going {
            sys::destroy(window);
            self.handles.borrow_mut().remove(&key(window));
            self.parts.borrow_mut().remove(&key(window));
        }
        let result = match homeless.is_empty() {
            true => Ok(()),
            false => self.follow(homeless),
        };
        if has_focus {
            sys::set_focus(focus);
        }
        result
    }

    /// The windows in others that belong to nodes, without what is in them. Of those others
    /// each has its own turn.
    fn staying_in(&self, going: &[HWND]) -> Vec<(HWND, NodeId)> {
        let known: HashSet<isize> = going.iter().map(|window| key(*window)).collect();
        let nodes = self.nodes.borrow();
        let (mut staying, mut waiting) = (Vec::new(), going.to_vec());
        while let Some(window) = waiting.pop() {
            for inner in sys::children(window) {
                match self.node_behind(&nodes, inner) {
                    _ if known.contains(&key(inner)) => {}
                    Some(node) => staying.push((inner, node)),
                    None => waiting.push(inner),
                }
            }
        }
        staying
    }

    /// The node that a window belongs to, be it that of its control, its row or its group.
    fn node_behind(&self, nodes: &HashMap<NodeId, Node>, window: HWND) -> Option<NodeId> {
        let of_control = self.handles.borrow().get(&key(window)).copied();
        let node = of_control.or_else(|| match self.parts.borrow().get(&key(window))? {
            Part::Item(node) | Part::Group(node) => Some(*node),
            Part::Ring => None,
        })?;
        let entry = nodes.get(&node)?;
        let all = [
            entry.control.as_ref().map(|control| control.handle),
            entry.item.as_ref().map(|item| item.handle),
            entry.group.as_ref().map(|group| group.handle),
        ];
        all.contains(&Some(window)).then_some(node)
    }

    /// Notes that these windows are in the hub. Returns the nodes that have to follow the
    /// state for that. A row that has left its List stays there, and has all that is in it.
    fn note_in_hub(&self, windows: &[(HWND, NodeId)]) -> HashSet<NodeId> {
        let mut homeless = Vec::new();
        for (window, node) in windows {
            let mut nodes = self.nodes.borrow_mut();
            let Some(entry) = nodes.get_mut(node) else {
                continue;
            };
            if let Some(item) = entry.item.as_mut().filter(|item| item.handle == *window) {
                (item.inside, item.is_ordered) = (self.hub, false);
                continue;
            }
            if let Some(control) = entry.control.as_mut().filter(|c| c.handle == *window) {
                control.inside = self.hub;
            } else if let Some(group) = &mut entry.group {
                group.inside = self.hub;
            }
            homeless.push(*node);
        }
        let nodes = self.nodes.borrow();
        let homeless = homeless.into_iter();
        homeless
            .map(|node| self.with_group_around(&nodes, node))
            .collect()
    }
}
