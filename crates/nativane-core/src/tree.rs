//! The tree and its rules. Nothing here runs application code or calls the
//! backend.
//!
//! Each node also remembers how the backend's mirror differs from it, see
//! [`Sent`]. [`Tree::take_ops`] in `diff.rs` turns that into ops.

use std::collections::VecDeque;
use std::mem;
use std::rc::Rc;

use crate::arena::Arena;
use crate::event::Handler;
use crate::list::{Building, ListState};
use crate::parts::PartsSource;
use crate::rows::RowState;
use crate::{
    Answer, Children, EffectId, EnumValue, EventKind, MenuRole, NodeId, PropertyId, Shortcut,
    UsageError, Value, WidgetKind,
};

/// How many levels a tree may have, the topmost node included. Layout and
/// platforms work through a tree recursively, and this many levels fit into a
/// stack of 1 MB, as a browser has it. [`Application`](crate::Application)
/// refuses an insertion that would make a tree deeper, also one that has no
/// root. A Grid counts as [`GRID_DEPTH`] levels.
pub const MAX_DEPTH: usize = 128;

/// How many levels of [`MAX_DEPTH`] a Grid counts as: its layout needs that
/// many times the stack of a Column. Measured as the deepest tree that 1 MB
/// holds, it was 4.6 times in a native debug build, 3.8 in a debug build of
/// WebAssembly and at least 2.5 in a release build of it.
pub const GRID_DEPTH: usize = 5;

pub(crate) struct Tree {
    pub(crate) nodes: Arena<Node>,
    roots: Vec<NodeId>,
    had_root: bool,
    /// Nodes that may differ from the mirror, in the order of their first
    /// change. May contain destroyed nodes.
    pub(crate) unsent: Vec<NodeId>,
    /// Destroyed nodes that the mirror still has.
    pub(crate) destroyed: Vec<Destroyed>,
    /// Rows of Lists that are destroyed here, and whose controls the mirror gives up in
    /// pieces, the oldest first.
    pub(crate) leaving: VecDeque<Leaving>,
    /// How many more nodes of those the batches of this turn may destroy.
    pub(crate) leaving_budget: usize,
    /// The Lists that there are.
    pub(crate) lists: Vec<NodeId>,
    /// The Tables and Lists that ask for no rows yet, see [`Tree::wake_rows`].
    asleep: Vec<NodeId>,
    /// While the application builds a row of a List.
    pub(crate) building: Option<Building>,
}

pub(crate) struct Node {
    kind: WidgetKind,
    /// What it is in, or the node whose context menu it is.
    parent: Option<NodeId>,
    pub(crate) children: Vec<NodeId>,
    /// The Menu that opens at this node. It is none of the children.
    context_menu: Option<NodeId>,
    /// The Label whose `names` is this node.
    named_by: Option<NodeId>,
    /// Only values that differ from the default, and the `checked` of a MenuItem once set.
    properties: Vec<(PropertyId, Value)>,
    handlers: Vec<(EventKind, Handler)>,
    /// The effects that end with the node.
    pub(crate) effects: Vec<EffectId>,
    /// The properties that follow signals, with the effect that sees to it.
    bound: Vec<(PropertyId, EffectId)>,
    /// The root that it was opened over. Such a node is a root itself.
    owner: Option<NodeId>,
    /// `close` was called, `closed` has not been handled yet.
    closing: bool,
    /// Only of a NativeHost.
    pub(crate) parts: Option<PartsSource>,
    /// Only of a NativeHost: its value was set or bound, also to the empty one, which
    /// is not stored.
    pub(crate) tells_value: bool,
    /// Only of a Table.
    pub(crate) rows: Option<Box<RowState>>,
    /// Only of a List.
    pub(crate) list: Option<Box<ListState>>,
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
    /// The context menu the mirror has.
    pub context_menu: Option<NodeId>,
    /// The Label that names it in the mirror, and whether the name comes from it.
    pub named_by: Option<(NodeId, bool)>,
    /// Whether the mirror has it open over its owner.
    pub opened: bool,
    /// Whether the mirror knows that a click on this header is heard.
    pub is_clickable: bool,
    /// The page that these Tabs show in the mirror.
    pub page: Option<NodeId>,
}

pub(crate) struct Destroyed {
    pub node: NodeId,
    /// The children the mirror has.
    pub children: Vec<NodeId>,
    /// The context menu the mirror has.
    pub context_menu: Option<NodeId>,
    /// Whether a Label names it in the mirror.
    pub is_named: bool,
}

/// What a row of a List has left in the mirror.
pub(crate) struct Leaving {
    pub list: NodeId,
    pub nodes: Vec<Destroyed>,
    /// Whether the mirror has it in nothing any more, and nothing else in it.
    pub is_apart: bool,
}

/// Why the user cannot operate a node.
pub(crate) enum Obstacle {
    Hidden,
    /// This window is in front of the one that the node is in.
    Covered(NodeId),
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
            leaving: VecDeque::new(),
            leaving_budget: 0,
            lists: Vec::new(),
            asleep: Vec::new(),
            building: None,
        }
    }

    /// The node that this one is a child of.
    pub fn parent(&self, id: NodeId) -> Result<Option<NodeId>, UsageError> {
        let parent = self.node(id)?.parent;
        Ok(parent.filter(|_| !self.is_context_menu(id)))
    }

    pub fn node(&self, id: NodeId) -> Result<&Node, UsageError> {
        self.nodes.get(id).ok_or(UsageError::StaleNode(id))
    }

    pub(crate) fn node_mut(&mut self, id: NodeId) -> Result<&mut Node, UsageError> {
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
        let leaving = self
            .leaving
            .iter()
            .map(|row| row.nodes.len())
            .sum::<usize>();
        self.unsent.len() + self.destroyed.len() + leaving.min(self.leaving_budget)
    }

    pub fn create(&mut self, kind: WidgetKind) -> Result<NodeId, UsageError> {
        let node = Node {
            kind,
            parent: None,
            children: Vec::new(),
            context_menu: None,
            named_by: None,
            properties: Vec::new(),
            handlers: Vec::new(),
            effects: Vec::new(),
            bound: Vec::new(),
            owner: None,
            closing: false,
            parts: None,
            tells_value: false,
            rows: (kind == WidgetKind::Table).then(Box::default),
            list: (kind == WidgetKind::List).then(Box::default),
            sent: Sent {
                queued: false,
                created: false,
                properties: Vec::new(),
                children: Some(Vec::new()),
                context_menu: None,
                named_by: None,
                opened: false,
                is_clickable: false,
                page: None,
            },
        };
        let id = self.nodes.insert(node).ok_or(UsageError::TooManyNodes)?;
        if let Some(building) = &mut self.building {
            building.made.push(id);
        }
        if kind == WidgetKind::List {
            self.lists.push(id);
        }
        if matches!(kind, WidgetKind::Table | WidgetKind::List) {
            self.asleep.push(id);
        }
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
        let node = self.node(id)?;
        if node.kind.is_owned() {
            return Err(UsageError::NeedsOwner(node.kind));
        }
        if !node.kind.only_in().is_empty() {
            return Err(UsageError::NeverRoot(node.kind));
        }
        if node.parent.is_some() {
            return Err(UsageError::HasParent);
        }
        if !self.roots.contains(&id) {
            self.push_root(id);
            // No op comes of it, but a turn has to lay the new root out.
            self.mark(id);
        }
        Ok(())
    }

    /// Makes a node a root over another one, its owner.
    pub fn open(&mut self, id: NodeId, owner: NodeId) -> Result<(), UsageError> {
        let (kind, owner_kind) = (self.node(id)?.kind, self.node(owner)?.kind);
        if !kind.is_owned() {
            return Err(UsageError::NotOpened(kind));
        }
        if !owner_kind.is_window() {
            return Err(UsageError::InvalidOwner(owner_kind));
        }
        // It would be destroyed in this turn, unseen.
        if self.node(id)?.closing {
            return Err(UsageError::Closing(kind));
        }
        if self.roots.contains(&id) {
            return Err(UsageError::AlreadyOpen(kind));
        }
        // This also refuses the node itself, so owners never form a cycle.
        if !self.roots.contains(&owner) {
            return Err(UsageError::OwnerNotOpen(owner_kind));
        }
        self.node_mut(id)?.owner = Some(owner);
        self.push_root(id);
        self.mark(id);
        Ok(())
    }

    /// The root that a root was opened over.
    pub fn owner(&self, id: NodeId) -> Option<NodeId> {
        self.nodes.get(id)?.owner
    }

    /// A root, the one that it was opened over, and so on.
    fn owners(&self, root: NodeId) -> impl Iterator<Item = NodeId> {
        std::iter::successors(Some(root), |root| self.owner(*root))
    }

    /// The roots that were opened over this one, also those over these, the last
    /// one first. So each comes before the one that it is over.
    pub fn roots_over(&self, root: NodeId) -> Vec<NodeId> {
        let is_over = |other: &NodeId| self.owners(*other).skip(1).any(|owner| owner == root);
        let over = self.roots.iter().rev().copied();
        over.filter(is_over).collect()
    }

    /// Whether a root is shown: itself, and all that it is over.
    fn is_root_shown(&self, root: NodeId) -> bool {
        let is_visible = |id: NodeId| {
            let node = self.nodes.get(id);
            node.is_some_and(|node| !node.is_off(PropertyId::Visible))
        };
        self.roots.contains(&root) && self.owners(root).all(is_visible)
    }

    /// The root in front of this one, which has to go before the user can operate
    /// it. Of a Window and all that was opened over it, directly or not, that is the
    /// last one that was opened and is shown.
    fn in_front_of(&self, root: NodeId) -> Option<NodeId> {
        let window = self.owners(root).last()?;
        let front = self
            .roots_over(window)
            .into_iter()
            .find(|over| self.is_root_shown(*over))?;
        (front != root).then_some(front)
    }

    /// Whether a root is about to be destroyed: `close` was called for it or for one
    /// that it is over.
    pub fn is_closing(&self, root: NodeId) -> bool {
        let mut roots = self.owners(root);
        roots.any(|root| self.nodes.get(root).is_some_and(|node| node.closing))
    }

    /// See [`InputSink::initial_focus`](crate::InputSink::initial_focus).
    pub fn initial_focus(&self, first: NodeId) -> NodeId {
        let node = self.nodes.get(first);
        let is_button = node.is_some_and(|node| node.kind == WidgetKind::Button);
        let root = self.top(first).filter(|_| is_button);
        let primary = root.and_then(|root| self.primary_button(root));
        let can_be_pressed = |button: &NodeId| {
            let mut above = self.path_to_top(*button);
            !above.any(|(_, node)| node.is_off(PropertyId::Enabled))
        };
        primary.filter(can_be_pressed).unwrap_or(first)
    }

    /// The button that Enter presses in a root: the first primary one in the order
    /// of the tree that is not hidden, also if it is disabled.
    pub fn primary_button(&self, root: NodeId) -> Option<NodeId> {
        let mut waiting = vec![root];
        while let Some(id) = waiting.pop() {
            let Some(node) = self.nodes.get(id) else {
                continue;
            };
            if node.is_off(PropertyId::Visible) {
                continue;
            }
            if node.kind == WidgetKind::Button
                && node.value(PropertyId::Primary) == Value::Bool(true)
            {
                return Some(id);
            }
            match node.kind {
                WidgetKind::Tabs => waiting.extend(self.shown_page(id)),
                _ => waiting.extend(node.children.iter().rev()),
            }
        }
        None
    }

    /// The page that Tabs show: of those that are visible, the first that has the
    /// `value` of the Tabs as its name, or else the first one.
    pub fn shown_page(&self, tabs: NodeId) -> Option<NodeId> {
        let Value::String(value) = self.nodes.get(tabs)?.value(PropertyId::Value) else {
            return None;
        };
        self.page_named(tabs, &value)
            .or_else(|| self.visible_pages(tabs).next())
    }

    /// The Tab with this name that Tabs can show. Of several, only the first. One without
    /// a name is never meant, also not by an empty one.
    pub fn page_named(&self, tabs: NodeId, name: &str) -> Option<NodeId> {
        self.visible_pages(tabs)
            .filter(|_| !name.is_empty())
            .find(|page| self.page_name(*page).as_deref() == Some(name))
    }

    fn visible_pages(&self, tabs: NodeId) -> impl Iterator<Item = NodeId> {
        let pages = self.nodes.get(tabs).map(|node| node.children.iter());
        pages.into_iter().flatten().copied().filter(|page| {
            let page = self.nodes.get(*page);
            page.is_some_and(|page| !page.is_off(PropertyId::Visible))
        })
    }

    /// What the `value` of Tabs calls a page: its `key`, or its `text` without one. `None`
    /// if both are empty.
    fn page_name(&self, page: NodeId) -> Option<String> {
        let node = self.nodes.get(page)?;
        let text =
            |property| match PropertyId::Value.normalize(WidgetKind::Tab, node.value(property)) {
                Value::String(text) => Some(text).filter(|text| !text.is_empty()),
                _ => None,
            };
        text(PropertyId::Key).or_else(|| text(PropertyId::Text))
    }

    /// The user has chosen a page, whose tab the control shows already. Returns the new
    /// `value` if it is a change. If it is not the page that these Tabs show by that
    /// value, or has gone since or no name, the control is sent the right one.
    pub fn choose_page(&mut self, tabs: NodeId, page: NodeId) -> Option<Value> {
        self.nodes.get_mut(tabs)?.sent.page = Some(page);
        self.mark(tabs);
        let is_there = self.visible_pages(tabs).any(|there| there == page);
        let name = self.page_name(page).filter(|_| is_there)?;
        self.store_edit(tabs, PropertyId::Value, Value::String(name))
    }

    /// Whether a node is on a page that its Tabs do not show now. That page itself is
    /// not: its tab is there.
    pub fn is_on_hidden_page(&self, id: NodeId) -> bool {
        self.path_to_top(id).skip(1).any(|(page, node)| {
            let tabs = node.parent.filter(|_| node.kind == WidgetKind::Tab);
            tabs.is_some_and(|tabs| self.shown_page(tabs) != Some(page))
        })
    }

    /// Lets the Tables and Lists ask for rows whose page is shown now, or that are on
    /// none. Until then nobody has seen them.
    pub fn wake_rows(&mut self) {
        if self.asleep.is_empty() {
            return;
        }
        let asleep = mem::take(&mut self.asleep);
        let (asleep, awake) = asleep
            .into_iter()
            .partition(|id| self.is_on_hidden_page(*id));
        self.asleep = asleep;
        for id in awake {
            if let Some(node) = self.nodes.get_mut(id) {
                if let Some(rows) = &mut node.rows {
                    rows.is_awake = true;
                }
                if let Some(list) = &mut node.list {
                    list.is_awake = true;
                }
                self.mark(id);
            }
        }
    }

    /// The topmost node of the tree that a node is in.
    pub fn top(&self, id: NodeId) -> Option<NodeId> {
        self.path_to_top(id).last().map(|(top, _)| top)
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
        let (homes, takes) = (child_node.kind.only_in(), kind.takes());
        let is_at_home = (homes.is_empty() || homes.contains(&kind))
            && (takes.is_empty() || takes.contains(&child_node.kind));
        // A List takes the row that is being built for it, and nothing else.
        let building = self
            .building
            .as_ref()
            .filter(|building| building.list == parent);
        let is_row = building.is_some_and(|building| building.row.is_none());
        let takes_none = kind.children() == Children::None && !is_row;
        if child_node.kind.has_own_window() || takes_none || !is_at_home {
            return Err(UsageError::InvalidParent {
                parent: kind,
                child: child_node.kind,
            });
        }
        if self.is_context_menu(child) {
            return Err(UsageError::MenuInUse);
        }
        if self.path_to_top(parent).any(|(id, _)| id == child) {
            return Err(UsageError::Cycle);
        }
        let moves_within = child_node.parent == Some(parent);
        let len = parent_node.children.len() - usize::from(moves_within);
        // A Window takes its Menus besides.
        let is_content = |id: &NodeId| *id != child && self.is_item(*id);
        if kind.children() == Children::One
            && child_node.kind.is_item()
            && parent_node.children.iter().any(is_content)
        {
            return Err(UsageError::SecondChild(kind));
        }
        let index = index.unwrap_or(len);
        if index > len {
            return Err(UsageError::IndexOutOfRange { index, len });
        }
        let is_list = |node: &Node| node.kind == WidgetKind::List;
        if self.path_to_top(parent).any(|(_, node)| is_list(node)) && self.has_list(child) {
            return Err(UsageError::ListInRow);
        }
        let above = self
            .path_to_top(parent)
            .map(|(id, _)| self.levels_of(id))
            .sum();
        if !self.fits(child, MAX_DEPTH.saturating_sub(above)) {
            return Err(UsageError::TooDeep);
        }

        self.unlink(child);
        self.children_mut(parent)?.insert(index, child);
        self.node_mut(child)?.parent = Some(parent);
        if is_row && let Some(building) = &mut self.building {
            building.row = Some(child);
        }
        Ok(())
    }

    /// Gives a node a context menu in place of the one that it has, or takes that away.
    /// Returns the previous one, which the caller has to destroy.
    pub fn set_context_menu(
        &mut self,
        id: NodeId,
        menu: Option<NodeId>,
    ) -> Result<Option<NodeId>, UsageError> {
        let node = self.node(id)?;
        if !node.kind.is_item() {
            return Err(UsageError::NoContextMenu(node.kind));
        }
        let old = node.context_menu;
        if let Some(menu) = menu {
            let new = self.node(menu)?;
            if new.kind != WidgetKind::Menu {
                return Err(UsageError::NotAMenu(new.kind));
            }
            if old == Some(menu) {
                return Ok(None);
            }
            // A Separator can be in a Menu.
            if self.path_to_top(id).any(|(above, _)| above == menu) {
                return Err(UsageError::Cycle);
            }
            if new.is_placed() {
                return Err(UsageError::MenuInUse);
            }
            let above = self.path_to_top(id).count();
            if !self.fits(menu, MAX_DEPTH.saturating_sub(above)) {
                return Err(UsageError::TooDeep);
            }
        }
        if let Some(old) = old {
            self.unlink(old);
        }
        if let Some(menu) = menu {
            self.node_mut(menu)?.parent = Some(id);
        }
        self.node_mut(id)?.context_menu = menu;
        self.mark(id);
        Ok(old)
    }

    /// What names a node for assistive technology, apart from its own text: its
    /// `accessible_label`, or else what a Label says that `names` it.
    pub fn name(&self, id: NodeId) -> String {
        let label = self.nodes.get(id).and_then(|node| node.named_by);
        [
            (Some(id), PropertyId::AccessibleLabel),
            (label, PropertyId::AccessibleLabel),
            (label, PropertyId::Text),
        ]
        .into_iter()
        .filter_map(
            |(id, property)| match self.nodes.get(id?)?.value(property) {
                Value::String(text) => Some(text),
                _ => None,
            },
        )
        .find(|text| !text.is_empty())
        .unwrap_or_default()
    }

    /// The Label whose `names` is this node, and whether the name of the node comes from it.
    pub fn naming(&self, id: NodeId) -> Option<(NodeId, bool)> {
        let node = self.nodes.get(id)?;
        let is_own = |(property, _): &(_, _)| *property == PropertyId::AccessibleLabel;
        let has_own = node.properties.iter().any(is_own);
        let gives_name = !has_own && !self.name(id).is_empty();
        node.named_by.map(|label| (label, gives_name))
    }

    /// Does what may change the [`name`](Self::name) of a node, and has the mirror told.
    fn rename(&mut self, id: NodeId, change: impl FnOnce(&mut Tree)) {
        let old = (self.name(id), self.naming(id));
        change(self);
        if (self.name(id), self.naming(id)) == old {
            return;
        }
        let Some(node) = self.nodes.get_mut(id) else {
            return;
        };
        let (label, sent) = (PropertyId::AccessibleLabel, &mut node.sent.properties);
        if !sent.iter().any(|(sent, _)| *sent == label) {
            sent.push((label, Value::String(old.0)));
        }
        self.mark(id);
    }

    /// The application says which node a Label names.
    fn set_names(&mut self, label: NodeId, node: Option<NodeId>) -> Result<(), UsageError> {
        if self.node(label)?.names() == node {
            return Ok(());
        }
        if let Some(node) = node {
            let node = self.node(node)?;
            let property = PropertyId::Names;
            if !property.takes().contains(&node.kind) {
                let kind = node.kind;
                return Err(UsageError::WrongNode { property, kind });
            }
            if node.named_by.is_some() {
                return Err(UsageError::AlreadyNamed(node.kind));
            }
        }
        self.let_name_go(label);
        self.node_mut(label)?
            .store(PropertyId::Names, Value::Node(node));
        if let Some(node) = node {
            self.rename(node, |tree| {
                if let Some(node) = tree.nodes.get_mut(node) {
                    node.named_by = Some(label);
                }
            });
        }
        Ok(())
    }

    /// Ends what a node has to do with names: the one that it gives as a Label, and the one
    /// that it has from one.
    fn let_name_go(&mut self, id: NodeId) {
        let Some(node) = self.nodes.get(id) else {
            return;
        };
        for (label, node) in [(Some(id), node.names()), (node.named_by, Some(id))] {
            let (Some(label), Some(node)) = (label, node) else {
                continue;
            };
            self.rename(node, |tree| {
                if let Some(node) = tree.nodes.get_mut(node) {
                    node.named_by = None;
                }
                if let Some(label) = tree.nodes.get_mut(label) {
                    label.store(PropertyId::Names, Value::Node(None));
                }
            });
        }
    }

    pub fn context_menu(&self, id: NodeId) -> Option<NodeId> {
        self.nodes.get(id)?.context_menu
    }

    /// Whether it is the context menu of a node, and not a Menu in one.
    pub fn is_context_menu(&self, id: NodeId) -> bool {
        let parent = self.nodes.get(id).and_then(|node| node.parent);
        parent.is_some_and(|parent| self.context_menu(parent) == Some(id))
    }

    /// The node at whose place the user finds this one: for what is in a context menu
    /// the one that has it, else the node itself.
    pub fn shown_at(&self, id: NodeId) -> NodeId {
        let menu = self
            .path_to_top(id)
            .find(|(above, _)| self.is_context_menu(*above));
        menu.and_then(|(_, menu)| menu.parent).unwrap_or(id)
    }

    /// The node whose context menu opens for the user at `id`, with the Menu: the node
    /// itself or the nearest one around it that has something to show, but none that is
    /// disabled or in something disabled.
    pub fn context_menu_at(&self, id: NodeId) -> Option<(NodeId, NodeId)> {
        let is_reached = match self.obstacle(id) {
            None | Some(Obstacle::Disabled) => true,
            Some(Obstacle::Hidden | Obstacle::Covered(_)) => false,
        };
        if !is_reached || self.top(id).is_some_and(|top| self.is_closing(top)) {
            return None;
        }
        let mut found = None;
        for (id, node) in self.path_to_top(id) {
            if node.is_off(PropertyId::Enabled) {
                found = None;
            } else if found.is_none() {
                let menu = node.context_menu.filter(|menu| self.has_entries(*menu));
                found = menu.map(|menu| (id, menu));
            }
        }
        found
    }

    /// Whether a Menu can be operated and has a visible entry.
    fn has_entries(&self, menu: NodeId) -> bool {
        let Some(menu) = self.nodes.get(menu) else {
            return false;
        };
        let is_entry =
            |node: &Node| node.kind != WidgetKind::Separator && !node.is_off(PropertyId::Visible);
        let mut entries = menu.children.iter().filter_map(|id| self.nodes.get(*id));
        !menu.is_off(PropertyId::Visible)
            && !menu.is_off(PropertyId::Enabled)
            && entries.any(is_entry)
    }

    fn is_item(&self, id: NodeId) -> bool {
        self.nodes.get(id).is_some_and(|node| node.kind.is_item())
    }

    /// The items of the Menus of a window that the user can operate now and that have
    /// a shortcut, in the order of the tree; of several with the same one, the first.
    pub fn shortcuts(
        &self,
        root: NodeId,
        of_role: impl Fn(MenuRole) -> Option<Shortcut>,
    ) -> Vec<(NodeId, Shortcut)> {
        let mut found: Vec<(NodeId, Shortcut)> = Vec::new();
        // Of the Menus alone, not of the content.
        let menus = self.nodes.get(root).map(|node| node.children.iter().rev());
        let menus = menus.into_iter().flatten().copied();
        let mut waiting: Vec<NodeId> = menus.filter(|child| !self.is_item(*child)).collect();
        if waiting.is_empty() || self.obstacle(root).is_some() || self.is_closing(root) {
            return found;
        }
        while let Some(id) = waiting.pop() {
            let Some(node) = self.nodes.get(id) else {
                continue;
            };
            if node.is_off(PropertyId::Visible) || node.is_off(PropertyId::Enabled) {
                continue;
            }
            if node.kind == WidgetKind::MenuItem
                && let Some(shortcut) = node.shortcut().or_else(|| of_role(node.role()))
                && !found.iter().any(|(_, other)| *other == shortcut)
            {
                found.push((id, shortcut));
            }
            waiting.extend(node.children.iter().rev());
        }
        found
    }

    pub fn detach(&mut self, id: NodeId) -> Result<(), UsageError> {
        let kind = self.node(id)?.kind;
        if kind.has_own_window() {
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
        let mut removed = Vec::new();
        // Taken from the end, so that what is over it goes first.
        let mut waiting = vec![id];
        waiting.extend(self.roots_over(id).into_iter().rev());
        for root in &waiting {
            self.unlink(*root);
        }
        while let Some(id) = waiting.pop() {
            self.let_name_go(id);
            let Some(mut node) = self.nodes.remove(id) else {
                continue;
            };
            waiting.extend(node.children.iter().chain(&node.context_menu));
            if node.list.is_some() {
                self.lists.retain(|list| *list != id);
                let (own, others) = mem::take(&mut self.leaving)
                    .into_iter()
                    .partition::<VecDeque<_>, _>(|row| row.list == id);
                self.leaving = others;
                self.destroyed
                    .extend(own.into_iter().flat_map(|row| row.nodes));
            }
            if node.sent.created {
                let sent = node.sent.children.take();
                self.destroyed.push(Destroyed {
                    node: id,
                    children: sent.unwrap_or_else(|| mem::take(&mut node.children)),
                    context_menu: node.sent.context_menu,
                    is_named: node.sent.named_by.is_some(),
                });
            }
            removed.push(node);
        }
        Ok(removed)
    }

    /// Destroys what belongs to a row of a List. The controls go with the batches of the
    /// next turns, some with each, see [`take_ops`](Self::take_ops).
    #[must_use = "drop the nodes only when the tree is no longer borrowed"]
    pub fn destroy_of_row(&mut self, list: NodeId, id: NodeId) -> Result<Vec<Node>, UsageError> {
        let before = self.destroyed.len();
        let removed = self.destroy(id)?;
        // The application may want its widget back at once, for the next row.
        let has_host = |node: &Node| node.kind == WidgetKind::NativeHost;
        let nodes = self.destroyed.split_off(before);
        if removed.iter().any(has_host) || self.nodes.get(list).is_none() {
            self.destroyed.extend(nodes);
        } else if !nodes.is_empty() {
            self.leaving.push_back(Leaving {
                list,
                nodes,
                is_apart: false,
            });
        }
        Ok(removed)
    }

    /// Takes a node away from its parent, from the node whose context menu it is, or from
    /// the roots.
    fn unlink(&mut self, id: NodeId) {
        let is_context_menu = self.is_context_menu(id);
        let parent = self.nodes.get_mut(id).and_then(|node| node.parent.take());
        match parent {
            Some(parent) if is_context_menu => {
                if let Some(node) = self.nodes.get_mut(parent) {
                    node.context_menu = None;
                }
                self.mark(parent);
            }
            Some(parent) => {
                if let Ok(children) = self.children_mut(parent) {
                    children.retain(|child| *child != id);
                }
            }
            None => self.roots.retain(|root| *root != id),
        }
    }

    /// The only way to change children, because the mirror's must be kept.
    pub(crate) fn children_mut(&mut self, id: NodeId) -> Result<&mut Vec<NodeId>, UsageError> {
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
        let node = self.node(id)?;
        node.check_property(property)?;
        property.check(&value)?;
        if let Value::Node(node) = value {
            return self.set_names(id, node);
        }
        let named = match property {
            PropertyId::AccessibleLabel if node.kind != WidgetKind::Label => Some(id),
            PropertyId::AccessibleLabel | PropertyId::Text => node.names(),
            _ => None,
        };
        match named {
            Some(named) => {
                let mut result = Ok(());
                self.rename(named, |tree| result = tree.set_own(id, property, value));
                result
            }
            None => self.set_own(id, property, value),
        }
    }

    /// The same for a property that is not about names, or no more than that of the node.
    fn set_own(
        &mut self,
        id: NodeId,
        property: PropertyId,
        value: Value,
    ) -> Result<(), UsageError> {
        let node = self.node_mut(id)?;
        let value = property.normalize(node.kind, value);
        node.tells_value |= property == PropertyId::HostedValue;
        let mut old = node.value(property);
        // A MenuItem whose `checked` was set, also to the default, has a box.
        if node.has_box_from_now(property) {
            // Unlike any value of it: the mirror has none.
            old = Value::Node(None);
        } else if old == value {
            return Ok(());
        }
        if let (Value::Length(height), Some(list)) = (&value, &mut node.list)
            && property == PropertyId::RowHeight
        {
            list.set_height(height.as_px());
        }
        node.store(property, value);
        // For the inspection alone, which reads them from here.
        if matches!(property, PropertyId::HostedValue | PropertyId::KindName) {
            return Ok(());
        }
        // The backend is told of positions instead.
        if matches!(property, PropertyId::Selection | PropertyId::Multiple)
            && let Some(rows) = &mut node.rows
        {
            rows.selected = None;
        }
        let is_page = node.kind == WidgetKind::Tabs && property == PropertyId::Value;
        if matches!(property, PropertyId::Selection | PropertyId::RowHeight) || is_page {
            self.mark(id);
            return Ok(());
        }
        // It may decide which page its Tabs show.
        let tabs = node.parent.filter(|_| node.kind == WidgetKind::Tab);
        // What the mirror has for this one may come from a Label, see `rename`.
        let is_name = property == PropertyId::AccessibleLabel && node.kind != WidgetKind::Label;
        let sent = &mut node.sent.properties;
        if !is_name && !sent.iter().any(|(sent, _)| *sent == property) {
            sent.push((property, old));
        }
        self.mark(id);
        if let Some(tabs) = tabs {
            self.mark(tabs);
        }
        Ok(())
    }

    /// The user edited a property, whose control shows `shown` already. The
    /// caller has checked the value. Returns the new value if it is a change.
    /// If the node does not store what the control shows, the control is
    /// sent the value.
    pub fn store_edit(&mut self, id: NodeId, property: PropertyId, shown: Value) -> Option<Value> {
        let node = self.nodes.get_mut(id)?;
        let value = property.normalize(node.kind, shown.clone());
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

    /// What ends with its answer was answered, or what it is over is closing: whatever the
    /// user does to it from now on comes too late.
    pub fn end_question(&mut self, id: NodeId) {
        if let Some(node) = self.nodes.get_mut(id) {
            node.closing |= node.kind.is_answered();
        }
    }

    /// Whether the layout of the core gives a node its frame.
    pub fn is_laid_out(&self, id: NodeId) -> bool {
        let node = self.nodes.get(id);
        node.is_some_and(|node| !node.kind.is_answered())
    }

    /// The buttons of a Message, none for any other kind.
    pub fn answers(&self, id: NodeId) -> Vec<Answer> {
        let node = self.nodes.get(id);
        let Some(node) = node.filter(|node| node.kind == WidgetKind::Message) else {
            return Vec::new();
        };
        let has_text = |answer: &Answer| {
            let text = node.value(answer.property());
            matches!(text, Value::String(text) if !text.is_empty())
        };
        Answer::ALL.into_iter().filter(has_text).collect()
    }

    /// What Escape, or a close button that the platform gives it, answers to a Message.
    /// Nothing if the user has to choose.
    pub fn dismissal(&self, id: NodeId) -> Option<Answer> {
        match self.answers(id)[..] {
            [only] => Some(only),
            [.., Answer::Cancel] => Some(Answer::Cancel),
            _ => None,
        }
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

    /// What keeps the user from operating a node, if anything. What is on a page that its
    /// Tabs do not show is hidden, but not the Tab itself. Hiding or
    /// disabling a node holds for its subtree, and hiding a window for those over it.
    pub fn obstacle(&self, id: NodeId) -> Option<Obstacle> {
        let is_off = |property| move |(_, node): (NodeId, &Node)| node.is_off(property);
        let top = self.top(id).filter(|top| self.is_root_shown(*top));
        if top.is_none()
            || self.path_to_top(id).any(is_off(PropertyId::Visible))
            || self.is_on_hidden_page(id)
        {
            Some(Obstacle::Hidden)
        } else if let Some(front) = top.and_then(|top| self.in_front_of(top)) {
            Some(Obstacle::Covered(front))
        } else if self.path_to_top(id).any(is_off(PropertyId::Enabled)) {
            Some(Obstacle::Disabled)
        } else {
            None
        }
    }

    /// The ScrollViews and Lists that a node is in, from the inner to the outer ones.
    pub fn views_around(&self, id: NodeId) -> Result<Vec<NodeId>, UsageError> {
        self.node(id)?;
        // Nothing scrolls what is in a menu.
        if self.shown_at(id) != id {
            return Ok(Vec::new());
        }
        let around = self.path_to_top(id).skip(1);
        let views = around
            .filter(|(_, node)| matches!(node.kind, WidgetKind::ScrollView | WidgetKind::List));
        Ok(views.map(|(view, _)| view).collect())
    }

    /// Whether another window is in front of the one that a node is in.
    pub fn is_covered(&self, id: NodeId) -> bool {
        let root = self.top(id);
        root.is_some_and(|root| self.in_front_of(root).is_some())
    }

    /// Whether a List is in the subtree of a node, or is it.
    fn has_list(&self, id: NodeId) -> bool {
        let mut lists = self.lists.iter();
        lists.any(|list| self.path_to_top(*list).any(|(above, _)| above == id))
    }

    /// The node, its parent and so on.
    pub(crate) fn path_to_top(&self, id: NodeId) -> impl Iterator<Item = (NodeId, &Node)> {
        let entry = |id| Some((id, self.nodes.get(id)?));
        std::iter::successors(entry(id), move |(_, node)| entry(node.parent?))
    }

    /// How many levels of [`MAX_DEPTH`] a node takes by itself.
    fn levels_of(&self, id: NodeId) -> usize {
        match self.nodes.get(id) {
            Some(node) if node.kind == WidgetKind::Grid => GRID_DEPTH,
            _ => 1,
        }
    }

    /// Whether a node with its subtree has at most `levels` levels.
    fn fits(&self, id: NodeId, levels: usize) -> bool {
        let mut waiting = vec![(id, levels)];
        while let Some((id, levels)) = waiting.pop() {
            let Some(below) = levels.checked_sub(self.levels_of(id)) else {
                return false;
            };
            let node = self.nodes.get(id);
            let children = node.map(|node| node.children.iter().chain(&node.context_menu));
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

impl WidgetKind {
    /// The name with its article, for a message: "a Window", "an OpenDialog".
    pub fn with_article(self) -> String {
        let name = self.name();
        let article = match name.starts_with(['A', 'E', 'I', 'O', 'U']) {
            true => "an",
            false => "a",
        };
        format!("{article} {name}")
    }

    /// Whether it is a window with content of the application: a Window or a Dialog.
    /// It has a title, a size that the application asks for, and closes, and others are
    /// opened over it.
    pub const fn is_window(self) -> bool {
        matches!(self, WidgetKind::Window | WidgetKind::Dialog)
    }

    /// Whether it ends with the first answer of the user, without `close` and `closed`, and
    /// has its content and its size from the platform: a Message, an OpenDialog or a
    /// SaveDialog.
    pub const fn is_answered(self) -> bool {
        matches!(self, WidgetKind::Message) || self.is_file_dialog()
    }

    /// Whether it is a dialog of the platform in which the user chooses files: an OpenDialog
    /// or a SaveDialog.
    pub const fn is_file_dialog(self) -> bool {
        matches!(self, WidgetKind::OpenDialog | WidgetKind::SaveDialog)
    }

    /// Whether it is shown in a window of its own, and so never is a child: also those
    /// whose content is the platform's.
    pub const fn has_own_window(self) -> bool {
        self.is_window() || self.is_owned()
    }

    /// Whether it has `options`, of which the user chooses one, whose text is then
    /// its `value`: a Select or a RadioGroup.
    pub const fn has_options(self) -> bool {
        matches!(self, WidgetKind::Select | WidgetKind::RadioGroup)
    }
}

impl Node {
    pub fn kind(&self) -> WidgetKind {
        self.kind
    }

    /// Whether it is in another node, or is the context menu of one.
    pub fn is_placed(&self) -> bool {
        self.parent.is_some()
    }

    pub fn owner(&self) -> Option<NodeId> {
        self.owner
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

    /// The node that it names, as a Label.
    fn names(&self) -> Option<NodeId> {
        match self.value(PropertyId::Names) {
            Value::Node(node) => node,
            _ => None,
        }
    }

    /// Of a MenuItem.
    pub(crate) fn role(&self) -> MenuRole {
        match self.value(PropertyId::Role) {
            Value::Enum(EnumValue::MenuRole(role)) => role,
            _ => MenuRole::None,
        }
    }

    /// The shortcut that the application has set for a MenuItem.
    fn shortcut(&self) -> Option<Shortcut> {
        match self.value(PropertyId::Shortcut) {
            Value::String(text) => text.parse().ok(),
            _ => None,
        }
    }

    fn store(&mut self, property: PropertyId, value: Value) {
        let is_kept = value != property.default_value() || self.is_mark(property);
        self.properties.retain(|(stored, _)| *stored != property);
        if is_kept {
            self.properties.push((property, value));
        }
    }

    /// Whether this is the mark of a MenuItem, which is kept once it is set.
    fn is_mark(&self, property: PropertyId) -> bool {
        self.kind == WidgetKind::MenuItem && property == PropertyId::Checked
    }

    fn has_box_from_now(&self, property: PropertyId) -> bool {
        let is_set = self
            .properties
            .iter()
            .any(|(stored, _)| *stored == property);
        self.is_mark(property) && !is_set
    }

    pub(crate) fn is_off(&self, property: PropertyId) -> bool {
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

/// Such a node is a root from its creation to its end. Other kinds become roots
/// through [`Tree::add_root`] or [`Tree::open`].
fn is_always_root(kind: WidgetKind) -> bool {
    kind == WidgetKind::Window
}
