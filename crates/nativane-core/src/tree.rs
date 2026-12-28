//! The tree and its rules. Nothing here runs application code or calls the
//! backend.
//!
//! Each node also remembers how the backend's mirror differs from it, see
//! [`Sent`]. [`Tree::take_ops`] in `diff.rs` turns that into ops.

use std::mem;
use std::rc::Rc;

use crate::arena::Arena;
use crate::event::Handler;
use crate::rows::RowState;
use crate::{Children, EffectId, EventKind, NodeId, PropertyId, UsageError, Value, WidgetKind};

/// How many levels a tree may have, the topmost node included. Layout and
/// platforms work through a tree recursively, and this many levels fit into a
/// stack of 1 MB, as a browser has it. [`Application`](crate::Application)
/// refuses an insertion that would make a tree deeper, also one that has no
/// root.
pub const MAX_DEPTH: usize = 128;

pub(crate) struct Tree {
    pub(crate) nodes: Arena<Node>,
    roots: Vec<NodeId>,
    had_root: bool,
    /// Nodes that may differ from the mirror, in the order of their first
    /// change. May contain destroyed nodes.
    pub(crate) unsent: Vec<NodeId>,
    /// Destroyed nodes that the mirror still has.
    pub(crate) destroyed: Vec<Destroyed>,
}

pub(crate) struct Node {
    kind: WidgetKind,
    parent: Option<NodeId>,
    pub(crate) children: Vec<NodeId>,
    /// Only values that differ from the default.
    properties: Vec<(PropertyId, Value)>,
    handlers: Vec<(EventKind, Handler)>,
    /// The effects that end with the node.
    pub(crate) effects: Vec<EffectId>,
    /// The properties that follow signals, with the effect that sees to it.
    bound: Vec<(PropertyId, EffectId)>,
    /// `close` was called, `closed` has not been handled yet.
    closing: bool,
    /// Only of a Table.
    pub(crate) rows: Option<Box<RowState>>,
    pub(crate) sent: Sent,
}

/// How the mirror differs from a node.
pub(crate) struct Sent {
    /// Whether the node is in [`Tree::unsent`].
    pub queued: bool,
    /// Whether the mirror has the node.
    pub created: bool,
    /// The values the mirror has, for properties that were set since. Any
    /// other property is the same on both sides.
    pub properties: Vec<(PropertyId, Value)>,
    /// The children the mirror has, if they may differ.
    pub children: Option<Vec<NodeId>>,
    /// Whether the mirror knows that a click on this header is heard.
    pub is_clickable: bool,
}

pub(crate) struct Destroyed {
    pub node: NodeId,
    /// The children the mirror has.
    pub children: Vec<NodeId>,
}

/// Why the user cannot operate a node.
pub(crate) enum Obstacle {
    Hidden,
    Disabled,
}

impl Tree {
    pub fn new() -> Self {
        Tree {
            nodes: Arena::new(),
            roots: Vec::new(),
            had_root: false,
            unsent: Vec::new(),
            destroyed: Vec::new(),
        }
    }

    pub fn node(&self, id: NodeId) -> Result<&Node, UsageError> {
        self.nodes.get(id).ok_or(UsageError::StaleNode(id))
    }

    fn node_mut(&mut self, id: NodeId) -> Result<&mut Node, UsageError> {
        self.nodes.get_mut(id).ok_or(UsageError::StaleNode(id))
    }

    pub fn add_effect(&mut self, node: NodeId, effect: EffectId) {
        if let Some(node) = self.nodes.get_mut(node) {
            node.effects.push(effect);
        }
    }

    pub fn remove_effect(&mut self, node: NodeId, effect: EffectId) {
        if let Some(node) = self.nodes.get_mut(node) {
            node.effects.retain(|other| *other != effect);
        }
    }

    /// The effect that keeps a bound property up to date.
    pub fn effect_of(&self, node: NodeId, property: PropertyId) -> Option<EffectId> {
        let bound = &self.nodes.get(node)?.bound;
        let entry = bound.iter().find(|(other, _)| *other == property);
        entry.map(|(_, effect)| *effect)
    }

    /// Replaces the effect that keeps a property up to date. Returns the
    /// previous one, which the caller has to release.
    pub fn bind(
        &mut self,
        node: NodeId,
        property: PropertyId,
        effect: Option<EffectId>,
    ) -> Option<EffectId> {
        let bound = &mut self.nodes.get_mut(node)?.bound;
        let old = bound.iter().position(|(other, _)| *other == property);
        let old = old.map(|index| bound.swap_remove(index).1);
        bound.extend(effect.map(|effect| (property, effect)));
        old
    }

    pub fn roots(&self) -> &[NodeId] {
        &self.roots
    }

    pub fn is_finished(&self) -> bool {
        self.had_root && self.roots.is_empty()
    }

    pub fn has_unsent(&self) -> bool {
        self.unsent_len() > 0
    }

    /// How many nodes the next batch may be about.
    pub fn unsent_len(&self) -> usize {
        self.unsent.len() + self.destroyed.len()
    }

    pub fn create(&mut self, kind: WidgetKind) -> Result<NodeId, UsageError> {
        let node = Node {
            kind,
            parent: None,
            children: Vec::new(),
            properties: Vec::new(),
            handlers: Vec::new(),
            effects: Vec::new(),
            bound: Vec::new(),
            closing: false,
            rows: (kind == WidgetKind::Table).then(Box::default),
            sent: Sent {
                queued: false,
                created: false,
                properties: Vec::new(),
                children: Some(Vec::new()),
                is_clickable: false,
            },
        };
        let id = self.nodes.insert(node).ok_or(UsageError::TooManyNodes)?;
        self.mark(id);
        if is_always_root(kind) {
            self.push_root(id);
        }
        Ok(id)
    }

    /// Whether a Window exists. Every Window is a root.
    pub fn has_window(&self) -> bool {
        let is_window = |id: &NodeId| self.node(*id).is_ok_and(|n| n.kind == WidgetKind::Window);
        self.roots.iter().any(is_window)
    }

    pub fn add_root(&mut self, id: NodeId) -> Result<(), UsageError> {
        if self.node(id)?.parent.is_some() {
            return Err(UsageError::HasParent);
        }
        if !self.roots.contains(&id) {
            self.push_root(id);
            // No op comes of it, but a turn has to lay the new root out.
            self.mark(id);
        }
        Ok(())
    }

    fn push_root(&mut self, id: NodeId) {
        self.roots.push(id);
        self.had_root = true;
    }

    /// `None` as the index appends.
    pub fn insert(
        &mut self,
        parent: NodeId,
        child: NodeId,
        index: Option<usize>,
    ) -> Result<(), UsageError> {
        let (parent_node, child_node) = (self.node(parent)?, self.node(child)?);
        let kind = parent_node.kind;
        let takes_only = |other: &WidgetKind| other.only_in() == Some(kind);
        let is_at_home = match child_node.kind.only_in() {
            Some(only) => only == kind,
            None => !WidgetKind::ALL.iter().any(takes_only),
        };
        if is_always_root(child_node.kind) || kind.children() == Children::None || !is_at_home {
            return Err(UsageError::InvalidParent {
                parent: kind,
                child: child_node.kind,
            });
        }
        if self.path_to_top(parent).any(|(id, _)| id == child) {
            return Err(UsageError::Cycle);
        }
        let moves_within = child_node.parent == Some(parent);
        let len = parent_node.children.len() - usize::from(moves_within);
        if kind.children() == Children::One && len > 0 {
            return Err(UsageError::SecondChild(kind));
        }
        let index = index.unwrap_or(len);
        if index > len {
            return Err(UsageError::IndexOutOfRange { index, len });
        }
        let above = self.path_to_top(parent).count();
        if !self.fits(child, MAX_DEPTH.saturating_sub(above)) {
            return Err(UsageError::TooDeep);
        }

        self.unlink(child);
        self.children_mut(parent)?.insert(index, child);
        self.node_mut(child)?.parent = Some(parent);
        Ok(())
    }

    pub fn detach(&mut self, id: NodeId) -> Result<(), UsageError> {
        let kind = self.node(id)?.kind;
        if is_always_root(kind) {
            return Err(UsageError::AlwaysRoot(kind));
        }
        self.unlink(id);
        Ok(())
    }

    /// Returns the nodes, because dropping their handlers may run application
    /// code. The caller must release its borrow of the tree first.
    #[must_use = "drop the nodes only when the tree is no longer borrowed"]
    pub fn destroy(&mut self, id: NodeId) -> Result<Vec<Node>, UsageError> {
        self.node(id)?;
        self.unlink(id);
        let mut removed = Vec::new();
        let mut waiting = vec![id];
        while let Some(id) = waiting.pop() {
            let Some(mut node) = self.nodes.remove(id) else {
                continue;
            };
            waiting.extend(&node.children);
            if node.sent.created {
                let sent = node.sent.children.take();
                self.destroyed.push(Destroyed {
                    node: id,
                    children: sent.unwrap_or_else(|| mem::take(&mut node.children)),
                });
            }
            removed.push(node);
        }
        Ok(removed)
    }

    /// Takes a node away from its parent or from the roots.
    fn unlink(&mut self, id: NodeId) {
        let parent = self.nodes.get_mut(id).and_then(|node| node.parent.take());
        match parent {
            Some(parent) => {
                if let Ok(children) = self.children_mut(parent) {
                    children.retain(|child| *child != id);
                }
            }
            None => self.roots.retain(|root| *root != id),
        }
    }

    /// The only way to change children, because the mirror's must be kept.
    fn children_mut(&mut self, id: NodeId) -> Result<&mut Vec<NodeId>, UsageError> {
        self.mark(id);
        let node = self.node_mut(id)?;
        if node.sent.children.is_none() {
            node.sent.children = Some(node.children.clone());
        }
        Ok(&mut node.children)
    }

    /// The application sets a property.
    pub fn set(
        &mut self,
        id: NodeId,
        property: PropertyId,
        value: Value,
    ) -> Result<(), UsageError> {
        let node = self.node_mut(id)?;
        node.check_property(property)?;
        property.check(&value)?;
        let value = property.normalize(value);
        let old = node.value(property);
        if old == value {
            return Ok(());
        }
        node.store(property, value);
        // The backend is told of positions instead.
        if matches!(property, PropertyId::Selection | PropertyId::Multiple)
            && let Some(rows) = &mut node.rows
        {
            rows.selected = None;
        }
        if property == PropertyId::Selection {
            self.mark(id);
            return Ok(());
        }
        let sent = &mut node.sent.properties;
        if !sent.iter().any(|(sent, _)| *sent == property) {
            sent.push((property, old));
        }
        self.mark(id);
        Ok(())
    }

    /// The user edited a property, whose control shows `shown` already. The
    /// caller has checked the value. Returns the new value if it is a change.
    /// If the node does not store what the control shows, the control is
    /// sent the value.
    pub fn store_edit(&mut self, id: NodeId, property: PropertyId, shown: Value) -> Option<Value> {
        let node = self.nodes.get_mut(id)?;
        let value = property.normalize(shown.clone());
        node.sent.properties.retain(|(sent, _)| *sent != property);
        let changed = node.value(property) != value;
        node.store(property, value.clone());
        if value != shown {
            node.sent.properties.push((property, shown));
            self.mark(id);
        }
        changed.then_some(value)
    }

    /// Returns whether the window was not being closed yet.
    pub fn start_closing(&mut self, id: NodeId) -> Result<bool, UsageError> {
        let node = self.node_mut(id)?;
        node.check_event(EventKind::Closed)?;
        Ok(!mem::replace(&mut node.closing, true))
    }

    /// Returns the previous handler, which the caller must drop only after it
    /// has released its borrow of the tree. The new one is a reference for the
    /// same reason: the caller still owns a handler that is refused.
    #[must_use = "drop the handler only when the tree is no longer borrowed"]
    pub fn set_handler(
        &mut self,
        id: NodeId,
        event: EventKind,
        handler: Option<&Handler>,
    ) -> Result<Option<Handler>, UsageError> {
        let node = self.node_mut(id)?;
        node.check_event(event)?;
        let old = node.handlers.iter().position(|(kind, _)| *kind == event);
        let old = old.map(|index| node.handlers.swap_remove(index).1);
        node.handlers
            .extend(handler.map(|handler| (event, Rc::clone(handler))));
        if node.is_clickable() != node.sent.is_clickable {
            self.mark(id);
        }
        Ok(old)
    }

    /// What keeps the user from operating a node, if anything. Hiding or
    /// disabling a node covers its subtree.
    pub fn obstacle(&self, id: NodeId) -> Option<Obstacle> {
        let is_off = |property| move |(_, node): (NodeId, &Node)| node.is_off(property);
        let shown = self
            .path_to_top(id)
            .last()
            .is_some_and(|(top, _)| self.roots.contains(&top));
        if !shown || self.path_to_top(id).any(is_off(PropertyId::Visible)) {
            Some(Obstacle::Hidden)
        } else if self.path_to_top(id).any(is_off(PropertyId::Enabled)) {
            Some(Obstacle::Disabled)
        } else {
            None
        }
    }

    /// The ScrollViews that a node is in, from the inner to the outer ones.
    pub fn views_around(&self, id: NodeId) -> Result<Vec<NodeId>, UsageError> {
        self.node(id)?;
        let around = self.path_to_top(id).skip(1);
        let views = around.filter(|(_, node)| node.kind == WidgetKind::ScrollView);
        Ok(views.map(|(view, _)| view).collect())
    }

    /// The topmost node of the tree that a node is in.
    pub fn top(&self, id: NodeId) -> NodeId {
        self.path_to_top(id).last().map_or(id, |(top, _)| top)
    }

    /// The node, its parent and so on.
    fn path_to_top(&self, id: NodeId) -> impl Iterator<Item = (NodeId, &Node)> {
        let entry = |id| Some((id, self.nodes.get(id)?));
        std::iter::successors(entry(id), move |(_, node)| entry(node.parent?))
    }

    /// Whether a node with its subtree has at most `levels` levels.
    fn fits(&self, id: NodeId, levels: usize) -> bool {
        let mut waiting = vec![(id, levels)];
        while let Some((id, levels)) = waiting.pop() {
            let Some(below) = levels.checked_sub(1) else {
                return false;
            };
            let children = self.nodes.get(id).map(|node| node.children.iter());
            waiting.extend(children.into_iter().flatten().map(|child| (*child, below)));
        }
        true
    }

    pub(crate) fn mark(&mut self, id: NodeId) {
        if let Some(node) = self.nodes.get_mut(id)
            && !mem::replace(&mut node.sent.queued, true)
        {
            self.unsent.push(id);
        }
    }
}

impl Node {
    pub fn kind(&self) -> WidgetKind {
        self.kind
    }

    pub fn parent(&self) -> Option<NodeId> {
        self.parent
    }

    pub fn handler(&self, event: EventKind) -> Option<&Handler> {
        let mut handlers = self.handlers.iter();
        handlers
            .find(|(kind, _)| *kind == event)
            .map(|(_, handler)| handler)
    }

    /// Whether it is the header of a TableColumn that hears clicks.
    pub(crate) fn is_clickable(&self) -> bool {
        self.kind == WidgetKind::TableColumn && self.handler(EventKind::Click).is_some()
    }

    /// The current value. The kind must have the property.
    pub fn value(&self, property: PropertyId) -> Value {
        let mut properties = self.properties.iter();
        properties
            .find(|(stored, _)| *stored == property)
            .map_or_else(|| property.default_value(), |(_, value)| value.clone())
    }

    fn store(&mut self, property: PropertyId, value: Value) {
        self.properties.retain(|(stored, _)| *stored != property);
        if value != property.default_value() {
            self.properties.push((property, value));
        }
    }

    fn is_off(&self, property: PropertyId) -> bool {
        self.properties
            .iter()
            .any(|(stored, value)| *stored == property && *value == Value::Bool(false))
    }

    pub fn check_property(&self, property: PropertyId) -> Result<(), UsageError> {
        let kind = self.kind;
        if kind.has_property(property) {
            Ok(())
        } else {
            Err(UsageError::NoSuchProperty { kind, property })
        }
    }

    pub fn check_event(&self, event: EventKind) -> Result<(), UsageError> {
        let kind = self.kind;
        match kind.event(event) {
            Some(_) => Ok(()),
            None => Err(UsageError::NoSuchEvent { kind, event }),
        }
    }
}

/// Such a node is a root from its creation to its end and never a child. Other
/// kinds become roots through [`Tree::add_root`].
fn is_always_root(kind: WidgetKind) -> bool {
    kind == WidgetKind::Window
}
