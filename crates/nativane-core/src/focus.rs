//! Where Tab goes on once the control with the focus cannot have it any more.
//!
//! Nobody inherits the focus of a control that is disabled, hidden or gone. The core keeps
//! the place where it was, for each root, and knows the order of Tab from there. Tab itself
//! is the backend's, see [`InputSink::tab_order`](crate::InputSink::tab_order).

use std::collections::HashSet;

use crate::application::Application;
use crate::tree::Tree;
use crate::{NodeId, PropertyId, WidgetKind};

/// A place in the tree of a root where the focus was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TabPlace {
    /// That of a node that is still there.
    At(NodeId),
    /// That of a node that has gone: in `parent`, right behind the child `behind`, or
    /// before all children.
    Gap {
        parent: NodeId,
        behind: Option<NodeId>,
    },
}

impl TabPlace {
    /// The node that is at the place, or around it.
    fn node(self) -> NodeId {
        match self {
            TabPlace::At(node) | TabPlace::Gap { parent: node, .. } => node,
        }
    }
}

/// The nodes that Tab may go to from the place where the focus was in a root: those that
/// the user can reach and whose kind takes the focus, also each ScrollView, which takes it
/// if it can scroll and nothing in it does. Whether a control takes it at the moment, the
/// platform knows: a RadioGroup without options does not, nor on macOS a Button without
/// the setting for it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TabOrder {
    /// In the order of the tree.
    before: Vec<NodeId>,
    /// The node at the place, if the user can reach it again.
    here: Option<NodeId>,
    behind: Vec<NodeId>,
}

impl TabOrder {
    /// The nodes up to the end of the tree, or up to its beginning with `is_back`, the
    /// nearest first.
    pub fn onward(&self, is_back: bool) -> Vec<NodeId> {
        match is_back {
            true => self.before.iter().rev().copied().collect(),
            false => self.behind.clone(),
        }
    }

    /// The nodes that come after those of [`onward`](Self::onward), for a window in which
    /// Tab goes around: from the other end back to the place.
    pub fn around(&self, is_back: bool) -> Vec<NodeId> {
        let mut nodes = match is_back {
            true => self.behind.iter().rev().copied().collect(),
            false => self.before.clone(),
        };
        nodes.extend(self.here);
        nodes
    }
}

impl Tree {
    /// Where a place of the mirror is in the tree, whose changes the next batch sends. To
    /// be asked before [`take_ops`](Self::take_ops), which forgets what the mirror has.
    fn place_after_changes(&self, root: NodeId, place: TabPlace) -> Option<TabPlace> {
        let is_there = |node| self.top(node) == Some(root);
        let node = place.node();
        if !is_there(node) {
            let mut child = node;
            loop {
                let (parent, children) = self.sent_parent(child)?;
                if is_there(parent) {
                    let behind = self.last_kept_before(parent, children, child);
                    return Some(TabPlace::Gap { parent, behind });
                }
                child = parent;
            }
        }
        let TabPlace::Gap { parent, behind } = place else {
            return Some(place);
        };
        let is_kept = |child| self.parent(child) == Ok(Some(parent));
        let behind = match behind {
            Some(child) if !is_kept(child) => {
                let children = self.sent_children(parent)?;
                self.last_kept_before(parent, children, child)
            }
            behind => behind,
        };
        Some(TabPlace::Gap { parent, behind })
    }

    /// Of the children that the mirror has of a node, the last one before `child` that is
    /// still there.
    fn last_kept_before(
        &self,
        parent: NodeId,
        children: &[NodeId],
        child: NodeId,
    ) -> Option<NodeId> {
        let before = children.iter().take_while(|other| **other != child);
        let is_kept = |child: &&NodeId| self.parent(**child) == Ok(Some(parent));
        before.filter(is_kept).last().copied()
    }

    /// The children that the mirror has of a node that there still is.
    fn sent_children(&self, node: NodeId) -> Option<&[NodeId]> {
        let node = self.nodes.get(node)?;
        Some(node.sent.children.as_ref().unwrap_or(&node.children))
    }

    /// The node that a node is in in the mirror, which may be gone, with its children there.
    fn sent_parent(&self, child: NodeId) -> Option<(NodeId, &[NodeId])> {
        let gone = self.leaving.iter().flat_map(|row| &row.nodes);
        let gone = self.destroyed.iter().chain(gone);
        let gone = gone.map(|node| (node.node, node.children.as_slice()));
        let changed = self.unsent.iter().filter_map(|node| {
            let children = self.nodes.get(*node)?.sent.children.as_ref()?;
            Some((*node, children.as_slice()))
        });
        let mut all = gone.chain(changed);
        all.find(|(_, children)| children.contains(&child))
            .or_else(|| {
                let parent = self.parent(child).ok()??;
                Some((parent, self.sent_children(parent)?))
            })
    }

    /// The order of Tab around a place.
    fn tab_order(&self, root: NodeId, place: TabPlace) -> TabOrder {
        enum Step {
            /// A node, and whether all around it is shown, and is enabled.
            Node(NodeId, bool, bool),
            Place,
        }
        let mut order = TabOrder::default();
        let mut is_behind = false;
        let mut waiting = vec![Step::Node(root, true, true)];
        while let Some(step) = waiting.pop() {
            let Step::Node(id, is_shown, is_enabled) = step else {
                is_behind = true;
                continue;
            };
            let Some(node) = self.nodes.get(id) else {
                continue;
            };
            let is_shown = is_shown && !node.is_off(PropertyId::Visible);
            let is_enabled = is_enabled && !node.is_off(PropertyId::Enabled);
            let kind = node.kind();
            // One that is disabled can be scrolled all the same.
            let takes_it = kind == WidgetKind::ScrollView || kind.is_focusable() && is_enabled;
            let is_here = place == TabPlace::At(id);
            if is_shown && takes_it {
                match (is_here, is_behind) {
                    (true, _) => order.here = Some(id),
                    (false, true) => order.behind.push(id),
                    (false, false) => order.before.push(id),
                }
            }
            is_behind |= is_here;
            let gap = match place {
                TabPlace::Gap { parent, behind } if parent == id => Some(behind),
                _ => None,
            };
            let page = (kind == WidgetKind::Tabs).then(|| self.shown_page(id));
            let unseen: HashSet<NodeId> = match &node.list {
                Some(list) => list.nodes_out_of_view().collect(),
                None => HashSet::new(),
            };
            for &child in node.children.iter().rev() {
                if gap == Some(Some(child)) {
                    waiting.push(Step::Place);
                }
                let is_seen = page.is_none_or(|page| page == Some(child));
                let is_shown = is_shown && is_seen && !unseen.contains(&child);
                waiting.push(Step::Node(child, is_shown, is_enabled));
            }
            if gap == Some(None) {
                waiting.push(Step::Place);
            }
        }
        order
    }
}

impl Application {
    /// The places of the focus in each root as they are after the next batch, if the
    /// controls there lose it with that.
    pub(crate) fn places_after_changes(&self) -> Vec<(NodeId, TabPlace)> {
        let inner = &self.inner;
        let roots = self.roots();
        let places = roots.into_iter().filter_map(|root| {
            let focused = inner.call_backend(|backend| backend.focused(root))?;
            let place = match focused {
                Some(node) => TabPlace::At(node),
                None => *inner.places.borrow().get(&root)?,
            };
            let place = inner.tree.borrow().place_after_changes(root, place)?;
            Some((root, place))
        });
        places.collect()
    }

    /// After that batch, keeps the places of the roots in which nothing has the focus.
    pub(crate) fn keep_places(&self, places: Vec<(NodeId, TabPlace)>) {
        let is_empty = |root| {
            let focused = self.inner.call_backend(|backend| backend.focused(root));
            focused.flatten().is_none()
        };
        let places = places.into_iter().filter(|(root, _)| is_empty(*root));
        let places = places.collect();
        *self.inner.places.borrow_mut() = places;
    }

    /// Whether Tab would go on from something in this node.
    pub(crate) fn has_tab_place(&self, node: NodeId) -> bool {
        let inner = &self.inner;
        let root = {
            let tree = inner.tree.borrow();
            let places = inner.places.borrow();
            let root = tree.top(node);
            root.filter(|root| {
                places.get(root).is_some_and(|place| {
                    let mut above = tree.path_to_top(place.node());
                    above.any(|(above, _)| above == node)
                })
            })
        };
        root.is_some_and(|root| {
            // The user may have gone elsewhere since.
            inner.call_backend(|backend| backend.focused(root)) == Some(None)
        })
    }

    /// See [`InputSink::focus_lost`](crate::InputSink::focus_lost).
    pub(crate) fn note_lost_focus(&self, node: NodeId) {
        if let Some(root) = self.inner.tree.borrow().top(node) {
            let place = TabPlace::At(node);
            self.inner.places.borrow_mut().insert(root, place);
        }
    }

    /// See [`InputSink::focus_gained`](crate::InputSink::focus_gained).
    pub(crate) fn forget_place(&self, root: NodeId) {
        self.inner.places.borrow_mut().remove(&root);
    }

    /// See [`InputSink::tab_order`](crate::InputSink::tab_order).
    pub(crate) fn tab_order(&self, root: NodeId) -> Option<TabOrder> {
        let place = *self.inner.places.borrow().get(&root)?;
        let tree = self.inner.tree.borrow();
        // The tree may have changed since the last batch.
        let place = tree.place_after_changes(root, place)?;
        Some(tree.tab_order(root, place))
    }

    /// See [`InputSink::tab_order_from`](crate::InputSink::tab_order_from).
    pub(crate) fn tab_order_from(&self, node: NodeId) -> TabOrder {
        let tree = self.inner.tree.borrow();
        let root = tree.top(node).unwrap_or(node);
        tree.tab_order(root, TabPlace::At(node))
    }
}
