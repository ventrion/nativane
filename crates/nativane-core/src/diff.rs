//! Turns the difference between the tree and the backend's mirror into ops.

use std::collections::{HashMap, HashSet};
use std::mem;

use crate::tree::{Destroyed, Tree};
use crate::{NodeId, Op, PropertyId, Value, WidgetKind};

impl Tree {
    /// The ops that make the mirror equal to the tree, and from now on counts
    /// them as sent. The properties in `held` are left for a later call.
    ///
    /// Once the application has `finished`, the mirror gets no new node. Nodes
    /// that it does not have are left out with all that concerns them.
    ///
    /// The order makes every op valid. Moved nodes leave their old parent
    /// first, so that it can be destroyed, and the links that remain are part
    /// of the new tree too. So no insertion can form a cycle on the way, or
    /// give a Window a second child.
    ///
    /// Of the rows of Lists that have gone, all controls leave their List with the next
    /// batch, but only as many are destroyed as the turn has time for, or all once the
    /// application has `finished`.
    pub fn take_ops(&mut self, held: &[(NodeId, PropertyId)], finished: bool) -> Vec<Op> {
        while finished || self.leaving_budget > 0 {
            let Some(row) = self.leaving.pop_front() else {
                break;
            };
            self.leaving_budget = self.leaving_budget.saturating_sub(row.nodes.len());
            self.destroyed.extend(row.nodes);
        }
        let unsent = mem::take(&mut self.unsent);
        let destroyed = mem::take(&mut self.destroyed);
        let mut ops = Vec::new();
        // Before its Menu may go, or move, or the Label that names it.
        ops.extend(destroyed.iter().flat_map(Destroyed::parting));
        let destroyed: Vec<_> = destroyed
            .into_iter()
            .map(|node| (node.node, node.children))
            .collect();
        let destroyed_children: HashMap<NodeId, &[NodeId]> = destroyed
            .iter()
            .map(|(node, children)| (*node, children.as_slice()))
            .collect();
        let is_destroyed = |node: &NodeId| destroyed_children.contains_key(node);

        let mut inserts = Vec::new();
        let mut menus = Vec::new();
        let mut named = Vec::new();
        let mut shown = Vec::new();
        for &parent in &unsent {
            let Some(node) = self.nodes.get(parent) else {
                continue;
            };
            if finished && !node.sent.created {
                continue;
            }
            let is_left_out = |child: &NodeId| {
                finished && self.nodes.get(*child).is_some_and(|c| !c.sent.created)
            };
            let mut children = node.children.clone();
            children.retain(|child| !is_left_out(child));
            let menu = self.context_menu(parent);
            let menu = menu.filter(|menu| !is_left_out(menu));
            let named_by = self.naming(parent);
            let named_by = named_by.filter(|(label, _)| !is_left_out(label));
            let is_partial = children.len() < node.children.len();
            let Some(node) = self.nodes.get_mut(parent) else {
                continue;
            };
            if node.sent.context_menu != menu {
                if node.sent.context_menu.is_some() {
                    let menu = None;
                    ops.push(Op::SetContextMenu { node: parent, menu });
                }
                if menu.is_some() {
                    menus.push(Op::SetContextMenu { node: parent, menu });
                }
                node.sent.context_menu = menu;
            }
            if node.sent.named_by != named_by {
                let label = |by: Option<(NodeId, bool)>| by.map(|(label, _)| label);
                let old = label(node.sent.named_by);
                if old.is_some() && old != label(named_by) {
                    ops.push(unnamed(parent));
                }
                if let Some((label, gives_name)) = named_by {
                    named.push(Op::SetNamedBy {
                        node: parent,
                        label: Some(label),
                        gives_name,
                    });
                }
                node.sent.named_by = named_by;
            }
            let Some(old) = node.sent.children.take() else {
                continue;
            };
            let kept = unmoved(&old, &children);
            let gone = old
                .into_iter()
                .filter(|child| !kept.contains(child) && !is_destroyed(child));
            ops.extend(gone.map(|child| Op::Remove { parent, child }));
            let added = children.iter().enumerate();
            let added = added.filter(|(_, child)| !kept.contains(child));
            inserts.extend(added.map(|(index, &child)| Op::Insert {
                parent,
                child,
                index,
            }));
            if is_partial {
                // What the mirror has, for the next time.
                node.sent.children = Some(children);
            }
        }
        for (parent, children) in &destroyed {
            let survivors = children.iter().filter(|child| !is_destroyed(child));
            ops.extend(survivors.map(|&child| Op::Remove {
                parent: *parent,
                child,
            }));
        }

        for row in self.leaving.iter_mut().filter(|row| !row.is_apart) {
            row.is_apart = true;
            let own: HashSet<NodeId> = row.nodes.iter().map(|node| node.node).collect();
            for destroyed in &mut row.nodes {
                ops.extend(destroyed.parting());
                (destroyed.context_menu, destroyed.is_named) = (None, false);
                let Destroyed { node, children, .. } = destroyed;
                let others = children.extract_if(.., |child| !own.contains(child));
                // One that is destroyed now needs no op of its own for that.
                let others = others.filter(|child| !is_destroyed(child));
                ops.extend(others.map(|child| Op::Remove {
                    parent: *node,
                    child,
                }));
            }
        }

        let nodes = destroyed.iter().map(|(node, _)| *node);
        let in_order = children_first(nodes, &destroyed_children);
        ops.extend(in_order.into_iter().map(|node| Op::Destroy { node }));

        for id in unsent {
            let page = self.shown_page(id).filter(|page| {
                let page = self.nodes.get(*page);
                !finished || page.is_some_and(|page| page.sent.created)
            });
            // A Label may give it one.
            let name = self.naming(id).map(|_| self.name(id));
            let Some(node) = self.nodes.get_mut(id) else {
                continue;
            };
            let properties = mem::take(&mut node.sent.properties);
            node.sent.queued = false;
            if finished && !node.sent.created {
                continue;
            }
            if !mem::replace(&mut node.sent.created, true) {
                let kind = node.kind();
                ops.push(Op::Create { node: id, kind });
            }
            for (property, old) in properties {
                if held.contains(&(id, property)) {
                    node.sent.properties.push((property, old));
                    continue;
                }
                let value = match &name {
                    Some(name) if property == PropertyId::AccessibleLabel => {
                        Value::String(name.clone())
                    }
                    _ => node.value(property),
                };
                if value != old {
                    ops.push(Op::Set {
                        node: id,
                        property,
                        value,
                    });
                }
            }
            let is_clickable = node.is_clickable();
            if mem::replace(&mut node.sent.is_clickable, is_clickable) != is_clickable {
                ops.push(Op::SetClickable {
                    node: id,
                    is_clickable,
                });
            }
            if node.kind() == WidgetKind::Tabs && node.sent.page != page {
                if held.contains(&(id, PropertyId::Value)) {
                    node.sent.queued = true;
                    self.unsent.push(id);
                    continue;
                }
                node.sent.page = page;
                shown.push(Op::ShowPage { node: id, page });
            }
            if let Some(rows) = &mut node.rows
                && let Some(rows) = rows.take_change(held.contains(&(id, PropertyId::Selection)))
            {
                ops.push(Op::SetRows { node: id, rows });
            }
            // The application has given it other records, or another selection, while a
            // Table was asked for its rows.
            if let Some(mut list) = node.list.take() {
                let rows = list.take_change(&node.children);
                node.list = Some(list);
                shown.extend(rows.map(|rows| Op::SetListRows { node: id, rows }));
            }
            let is_behind = node.rows.as_ref().is_some_and(|rows| rows.is_behind())
                || node.list.as_ref().is_some_and(|list| list.is_behind());
            if is_behind || !node.sent.properties.is_empty() {
                node.sent.queued = true;
                self.unsent.push(id);
            }
        }

        ops.extend(inserts);
        ops.extend(menus);
        ops.extend(named);
        // They are about the children that are there now.
        ops.extend(shown);
        for id in self.roots().to_vec() {
            if let Some(node) = self.nodes.get_mut(id)
                && node.sent.created
                && let Some(owner) = node.owner()
                && !mem::replace(&mut node.sent.opened, true)
            {
                ops.push(Op::Open { node: id, owner });
            }
        }
        ops
    }
}

impl Destroyed {
    /// What ends the ties that it still has in the mirror, before either of the two goes.
    fn parting(&self) -> impl Iterator<Item = Op> + use<> {
        let node = self.node;
        let menu = self
            .context_menu
            .map(|_| Op::SetContextMenu { node, menu: None });
        let label = self.is_named.then(|| unnamed(node));
        menu.into_iter().chain(label)
    }
}

/// No Label names the node any more.
fn unnamed(node: NodeId) -> Op {
    Op::SetNamedBy {
        node,
        label: None,
        gives_name: false,
    }
}

/// The given nodes, each after its children.
fn children_first(
    nodes: impl Iterator<Item = NodeId>,
    children: &HashMap<NodeId, &[NodeId]>,
) -> Vec<NodeId> {
    let mut done = HashSet::new();
    let mut order = Vec::new();
    for node in nodes {
        let mut waiting = vec![(node, false)];
        while let Some((node, children_done)) = waiting.pop() {
            // Children that are not in the map survive.
            let Some(children) = children.get(&node).filter(|_| !done.contains(&node)) else {
                continue;
            };
            if children_done {
                done.insert(node);
                order.push(node);
            } else {
                waiting.push((node, true));
                waiting.extend(children.iter().rev().map(|child| (*child, false)));
            }
        }
    }
    order
}

/// The children that can stay in place while others are removed and inserted:
/// as many as possible, because a control that moves may lose its focus. That
/// is a longest common subsequence of the two lists, or, as every child occurs
/// once, a longest increasing sequence of old positions.
fn unmoved(old: &[NodeId], new: &[NodeId]) -> HashSet<NodeId> {
    if old == new {
        return new.iter().copied().collect();
    }
    let old_positions: HashMap<NodeId, usize> = old.iter().copied().zip(0..).collect();
    // An entry is a child, its old position and the entry before it in the
    // longest sequence that ends with it. `ends[n]` is the entry that ends a
    // sequence of n + 1 children with the smallest old position.
    let mut entries: Vec<(NodeId, usize, Option<usize>)> = Vec::new();
    let mut ends: Vec<usize> = Vec::new();
    for child in new {
        let Some(&position) = old_positions.get(child) else {
            continue;
        };
        let length = ends.partition_point(|&end| entries[end].1 < position);
        let before = length.checked_sub(1).map(|shorter| ends[shorter]);
        match ends.get_mut(length) {
            Some(end) => *end = entries.len(),
            None => ends.push(entries.len()),
        }
        entries.push((*child, position, before));
    }
    let mut kept = HashSet::new();
    let mut next = ends.last().copied();
    while let Some(entry) = next {
        let (child, _, before) = entries[entry];
        kept.insert(child);
        next = before;
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(old: &[u32], new: &[u32]) -> Vec<u32> {
        let ids = |list: &[u32]| -> Vec<NodeId> {
            list.iter()
                .map(|index| NodeId::new(*index, 1).unwrap())
                .collect()
        };
        let kept = unmoved(&ids(old), &ids(new));
        let mut kept: Vec<u32> = kept.into_iter().map(NodeId::index).collect();
        kept.sort_unstable();
        kept
    }

    #[test]
    fn only_the_children_that_must_move_do() {
        assert_eq!(kept(&[1, 2, 3], &[1, 2, 3]), [1, 2, 3]);
        assert_eq!(kept(&[1, 2, 3, 4], &[2, 3, 4, 1]), [2, 3, 4]);
        assert_eq!(kept(&[1, 2, 3, 4], &[4, 1, 2, 3]), [1, 2, 3]);
        assert_eq!(kept(&[1, 2, 3], &[9, 3, 8]), [3]);
        assert_eq!(kept(&[], &[1]), []);
        assert_eq!(kept(&[1], &[]), []);
        assert_eq!(kept(&[1, 2, 3], &[3, 2, 1]).len(), 1);
    }
}
