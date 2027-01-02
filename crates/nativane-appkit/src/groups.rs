//! The Columns, Rows and Grids with a name, for screen readers. They have no view, so the
//! controls in them say that they are in a group, and the content view tells of the
//! groups. In a window without any, everything is left to AppKit.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::NSView;
use objc2_foundation::{NSArray, NSRect, NSString};

use nativane_core::{NodeId, WidgetKind};

use crate::backend::{Holder, Node, Shared, is_unfinished};
use crate::sys::{self, Group};

/// Whether screen readers are told of a node as a group.
pub(crate) fn is_group(node: &Node) -> bool {
    let is_named = !(node.label.is_empty() && node.description.is_empty());
    is_named
        && matches!(
            node.kind,
            WidgetKind::Column | WidgetKind::Row | WidgetKind::Grid
        )
}

fn text(text: &str) -> Option<Retained<NSString>> {
    (!text.is_empty()).then(|| NSString::from_str(text))
}

impl Shared {
    /// The element for a node that is a group.
    fn group(&self, node: NodeId) -> Option<Retained<Group>> {
        let mut nodes = self.nodes.borrow_mut();
        let entry = nodes.get_mut(&node).filter(|entry| is_group(entry))?;
        let new = || Group::new(self.main, self.own.clone(), node);
        Some(entry.group.get_or_insert_with(new).clone())
    }

    /// The group that a node is in. What is in a ScrollView, a List or on a page is in that
    /// first.
    fn group_around(&self, node: NodeId) -> Option<NodeId> {
        let nodes = self.nodes.borrow();
        let parent = |node: &NodeId| nodes.get(node).and_then(|entry| entry.parent);
        let mut above = std::iter::successors(parent(&node), parent);
        above
            .find(|above| {
                let entry = nodes.get(above);
                let has_view = |kind| {
                    matches!(
                        kind,
                        WidgetKind::ScrollView | WidgetKind::List | WidgetKind::Tab
                    )
                };
                entry.is_some_and(|entry| is_group(entry) || has_view(entry.kind))
            })
            .filter(|above| nodes.get(above).is_some_and(is_group))
    }

    /// The view that a node is right in: that of a ScrollView or a page, around a row of a
    /// List, or of its window.
    fn container(&self, node: NodeId) -> Option<Retained<NSView>> {
        let holder = Self::surroundings(&self.nodes.borrow(), node).holder;
        match holder {
            Holder::View(view) => return self.view_content(view),
            Holder::Row(row) => return self.item(row),
            Holder::Window => {}
        }
        let window = Self::top(&self.nodes.borrow(), node)?;
        self.with_window(window, |window| window.content.clone())
    }

    /// Has the controls of a window say which group they are in.
    pub fn arrange_groups(&self, window: NodeId) {
        let Some((_, views)) = self.controls_of(window) else {
            return;
        };
        let has_groups = {
            let nodes = self.nodes.borrow();
            let mut groups = nodes.iter().filter(|(_, entry)| is_group(entry));
            groups.any(|(node, _)| Self::top(&nodes, *node) == Some(window))
        };
        for (node, view) in views {
            let group = self.group_around(node);
            let before = self.with_node(node, |entry| {
                std::mem::replace(&mut entry.is_in_group, group.is_some())
            });
            match group.and_then(|group| self.group(group)) {
                Some(group) => sys::put_into_group(&view, Some(&group)),
                // Once it has been told, AppKit does not find it itself any more.
                None if before == Some(true) => {
                    let around = self.container(node);
                    let around = around.and_then(|around| sys::told_around(&around));
                    sys::put_into_group(&view, around.as_deref());
                }
                None => {}
            }
        }
        self.with_window(window, |window| window.has_groups = has_groups);
    }

    /// What a screen reader finds in a window or in a group, in the order of the tree.
    pub fn accessible_in(&self, node: NodeId) -> Retained<NSArray> {
        let children = self.with_node(node, |entry| entry.children.clone());
        self.accessible_among(children.unwrap_or_default())
    }

    /// The same of nodes that are one after the other.
    fn accessible_among(&self, mut waiting: Vec<NodeId>) -> Retained<NSArray> {
        let mut found: Vec<Retained<AnyObject>> = Vec::new();
        let children = |node| {
            let nodes = self.nodes.borrow();
            let entry = nodes.get(&node);
            entry.map_or_else(Vec::new, |entry| entry.children.clone())
        };
        waiting.reverse();
        while let Some(node) = waiting.pop() {
            let is_visible = self.with_node(node, |entry| entry.visible);
            if is_visible != Some(true) {
                continue;
            }
            if let Some(group) = self.group(node) {
                found.push(group.into());
            } else if let Some(native) = self.native(node) {
                found.push(native.view().into());
                // It is beside the view of its Tabs.
                waiting.extend(self.page_shown(node));
            } else if !self
                .with_node(node, |entry| is_unfinished(entry.kind))
                .unwrap_or(true)
            {
                waiting.extend(children(node).into_iter().rev());
            }
        }
        sys::told(&found)
    }

    /// The same for the content view of a window, if it has groups.
    pub fn accessible_in_content(&self, window: NodeId) -> Option<Retained<NSArray>> {
        let has_groups = self.with_window(window, |window| window.has_groups);
        (has_groups == Some(true)).then(|| self.accessible_in(window))
    }

    /// The same for a ScrollView or a page in such a window.
    pub fn accessible_in_view(&self, view: NodeId) -> Option<Retained<NSArray>> {
        let window = Self::top(&self.nodes.borrow(), view)?;
        let has_groups = self.with_window(window, |window| window.has_groups);
        (has_groups == Some(true)).then(|| self.accessible_in(view))
    }

    /// The same for a row of a List in such a window.
    pub fn accessible_in_row(&self, row: NodeId) -> Option<Retained<NSArray>> {
        let window = Self::top(&self.nodes.borrow(), row)?;
        let has_groups = self.with_window(window, |window| window.has_groups);
        (has_groups == Some(true)).then(|| self.accessible_among(vec![row]))
    }

    /// What a group is in: another one, a ScrollView or the window.
    pub fn accessible_around(&self, node: NodeId) -> Option<Retained<AnyObject>> {
        if let Some(group) = self.group_around(node).and_then(|above| self.group(above)) {
            return Some(group.into());
        }
        sys::told_around(&*self.container(node)?)
    }

    /// Whether a node is still a group. One whose name is gone may still be held.
    pub fn has_group(&self, node: NodeId) -> bool {
        self.nodes.borrow().get(&node).is_some_and(is_group)
    }

    /// Whether neither a group nor what it is in is disabled.
    pub fn is_group_enabled(&self, node: NodeId) -> bool {
        let nodes = self.nodes.borrow();
        let is_enabled = nodes.get(&node).is_some_and(Node::is_enabled);
        is_enabled && Self::surroundings(&nodes, node).is_enabled
    }

    pub fn group_name(&self, node: NodeId) -> Option<Retained<NSString>> {
        text(&self.nodes.borrow().get(&node)?.label)
    }

    pub fn group_description(&self, node: NodeId) -> Option<Retained<NSString>> {
        text(&self.nodes.borrow().get(&node)?.description)
    }

    pub fn place_on_screen(&self, node: NodeId) -> Option<NSRect> {
        let place = self.place(node)?;
        let window = Self::top(&self.nodes.borrow(), node)?;
        let (native, content) = (
            self.window(window)?,
            self.with_window(window, |w| w.content.clone())?,
        );
        Some(native.convertRectToScreen(content.convertRect_toView(place, None)))
    }
}
