//! The windows of the Columns, Rows and Grids with a name, for screen readers.
//!
//! A container has no window, and a screen reader goes by the windows. So one with a name
//! gets a window of its own, with the controls in it, as soon as somebody asks a window of
//! the application what it is. Before that, and without a name, there is none: most
//! applications are never asked, and a layer without a name says nothing.
//!
//! Everywhere else a control is where it would be without groups, in the window, the
//! ScrollView, the page or the row that holds it. Only where a control is given its place,
//! the corner of its group is taken off.

use std::collections::HashMap;

use nativane_core::{BackendError, NodeId, TurnError, WidgetKind};
use windows::Win32::Foundation::HWND;

use crate::backend::{Holder, Node, Shared, area, frame_area};
use crate::controls;
use crate::list::{Part, is_row};
use crate::scale::Scale;
use crate::scroll::Port;
use crate::sys::{self, Area, Move, Sort};

/// What the window of a group can lie in, in physical pixels around the corner of its
/// holder. Windows counts places in 16 bits, also those in the group.
const ROOM: Area = Area {
    x: -(1 << 14),
    y: -(1 << 14),
    width: 1 << 15,
    height: 1 << 15,
};

/// The window of a container with a name.
pub(crate) struct Group {
    pub handle: HWND,
    /// The window that it is in, and where that begins in the holder.
    inside: HWND,
    origin: (i32, i32),
    extent: Extent,
    is_visible: bool,
    said: Said,
}

/// What a screen reader was told of a group.
#[derive(Clone, Default, PartialEq)]
struct Said {
    name: String,
    description: String,
    is_disabled: bool,
}

/// Where a group is in its holder.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct Extent {
    area: Area,
    /// Its frame and the controls that stick out of that, if there are any. Else the window
    /// would cut them off, or cover what is beside it.
    parts: Vec<Area>,
    /// Whether there is nothing to be seen of it, wherever its holder is scrolled.
    is_empty: bool,
}

/// What a group has to follow.
pub(crate) struct WantedGroup {
    node: NodeId,
    holder: Holder,
    /// The group around it in the same holder, and where that begins there.
    around: Option<NodeId>,
    origin: (i32, i32),
    extent: Extent,
    is_visible: bool,
    said: Said,
}

/// What is left to do with the window of a group once nothing is borrowed.
pub(crate) struct Change {
    window: HWND,
    way: Move,
    parts: Option<(Area, Vec<Area>)>,
}

type Nodes = HashMap<NodeId, Node>;

/// Whether screen readers are told of a node as a group.
fn is_group(entry: &Node) -> bool {
    let is_container = matches!(
        entry.kind,
        WidgetKind::Column | WidgetKind::Row | WidgetKind::Grid
    );
    is_container
        && (std::env::var_os("NATIVANE_ALL_GROUPS").is_some()
            || !(entry.label.is_empty() && entry.description.is_empty()))
}

/// The part of a place that is in the room, or nothing at its edge.
fn in_room(area: Area) -> Area {
    let part = area.within(ROOM);
    Area {
        x: part.x.min(ROOM.x + ROOM.width),
        y: part.y.min(ROOM.y + ROOM.height),
        width: part.width.max(0),
        height: part.height.max(0),
    }
}

impl Extent {
    /// That of a group in the parent whose corner is here.
    pub fn of(
        nodes: &Nodes,
        group: NodeId,
        scale: Scale,
        corner: (f64, f64),
        port: Option<Port>,
    ) -> Extent {
        let Some(entry) = nodes.get(&group) else {
            return Extent::default();
        };
        let (x, y) = port.map_or((0, 0), |port| port.shift());
        let frame = frame_area(scale, corner, entry.frame);
        let frame = Area {
            x: frame.x.saturating_sub(x),
            y: frame.y.saturating_sub(y),
            ..frame
        };
        let frame = in_room(frame);
        let (mut parts, mut has_controls) = (Vec::new(), false);
        let mut waiting = vec![(entry, corner)];
        while let Some((entry, (x, y))) = waiting.pop() {
            let corner = (x + entry.frame.x, y + entry.frame.y);
            let children = entry.children.iter().filter_map(|child| nodes.get(child));
            for child in children.filter(|child| child.visible) {
                let has_control = controls::sort(child.kind, child.wraps).is_some();
                if has_control {
                    let area = area(scale, corner, child);
                    let (place, is_beyond) = port.map_or((area, false), |port| port.place(area));
                    let has_size = place.width > 0 && place.height > 0;
                    has_controls |= has_size;
                    if has_size && !is_beyond && !frame.covers(place) {
                        parts.push(place);
                    }
                }
                // The pages of Tabs are beside their control, not in it.
                if (!has_control || child.kind == WidgetKind::Tabs) && child.shows_children() {
                    waiting.push((child, corner));
                }
            }
        }
        let has_size = entry.frame.width > 0.0 && entry.frame.height > 0.0;
        let is_empty = !has_size && !has_controls;
        if parts.is_empty() {
            return Extent {
                area: frame,
                parts,
                is_empty,
            };
        }
        parts.push(frame);
        let all = parts.iter().copied().reduce(Area::around);
        Extent {
            area: in_room(all.unwrap_or_default()),
            parts,
            is_empty,
        }
    }

    pub fn corner(&self) -> (i32, i32) {
        (self.area.x, self.area.y)
    }
}

impl Group {
    /// Has it be here from now on. Returns what Windows has to be told.
    fn go(&mut self, extent: Extent, origin: (i32, i32), is_visible: bool) -> Option<Change> {
        let new = (extent, origin, is_visible);
        if new == (self.extent.clone(), self.origin, self.is_visible) {
            return None;
        }
        let (extent, origin, is_visible) = new;
        let size = |extent: &Extent| (extent.area.width, extent.area.height);
        let way = Move {
            control: self.handle,
            inside: self.inside,
            place: extent.area.seen_from(origin),
            is_resized: size(&extent) != size(&self.extent),
            is_visible,
        };
        let has_parts = !(extent.parts.is_empty() && self.extent.parts.is_empty());
        let parts = has_parts.then(|| (extent.area, extent.parts.clone()));
        (self.extent, self.origin, self.is_visible) = (extent, origin, is_visible);
        Some(Change {
            window: self.handle,
            way,
            parts,
        })
    }

    /// The same where only its holder scrolls.
    pub fn scroll(&mut self, extent: Extent, origin: (i32, i32)) -> Option<Change> {
        self.go(extent, origin, self.is_visible)
    }
}

impl Change {
    /// Cuts the window to its parts, and returns where it goes.
    pub fn carry_out(self) -> Move {
        if let Some((area, parts)) = self.parts {
            let corner = (area.x, area.y);
            let parts: Vec<_> = parts.iter().map(|part| part.seen_from(corner)).collect();
            sys::cut(self.window, &parts);
        }
        self.way
    }
}

impl WantedGroup {
    /// What the group of a container is to be, if it is one and groups are asked for.
    pub fn of(
        entry: &Node,
        node: NodeId,
        holder: Holder,
        around: Option<NodeId>,
        origin: (i32, i32),
        extent: impl FnOnce() -> Extent,
        (is_visible, is_enabled): (bool, bool),
    ) -> Option<WantedGroup> {
        let extent = is_group(entry).then(extent)?;
        Some(WantedGroup {
            node,
            holder,
            around,
            origin,
            // UI Automation leaves one without a size out, and MSAA would not.
            is_visible: is_visible && !extent.is_empty,
            extent,
            said: Said {
                name: entry.label.clone(),
                description: entry.description.clone(),
                is_disabled: !is_enabled,
            },
        })
    }

    pub fn corner(&self) -> (i32, i32) {
        self.extent.corner()
    }
}

impl Shared {
    /// Somebody asks a window or a control what it is. Groups are there from now on.
    pub fn looked_at(&self) {
        if !self.is_looked_at.replace(true) {
            self.is_ungrouped.set(true);
            self.follow_looks();
        }
    }

    /// Makes the groups that somebody has asked for while that was not possible.
    pub fn follow_looks(&self) {
        let is_free = self.busy.get() == 0 && !self.is_acting.get();
        if !is_free || !self.is_ungrouped.take() {
            return;
        }
        if !self.nodes.borrow().values().any(is_group) {
            return;
        }
        for (window, _) in self.windows() {
            if let Err(error) = self.busy(|| self.sync(window)) {
                self.report(TurnError::Apply(error));
            }
        }
        self.busy(|| self.order_groups());
    }

    /// Puts all controls in order if groups have come or gone.
    pub fn order_groups(&self) {
        if self.is_unordered.take() {
            let windows = self.windows();
            windows.iter().for_each(|(window, _)| self.order(*window));
        }
    }

    /// The outermost group in the same holder that a node is in, or else the node. A group is
    /// as large as what is in it, so it changes with that.
    pub fn with_group_around(&self, nodes: &Nodes, node: NodeId) -> NodeId {
        let mut found = node;
        let mut at = node;
        if !self.is_looked_at.get() {
            return found;
        }
        while !is_row(nodes, at)
            && let Some(above) = nodes.get(&at).and_then(|entry| entry.parent)
            && let Some(entry) = nodes.get(&above)
            && entry.window.is_none()
            && !matches!(entry.kind, WidgetKind::ScrollView | WidgetKind::Tab)
        {
            if is_group(entry) {
                found = above;
            }
            at = above;
        }
        found
    }

    /// The window that a control or a group is right in. That of its holder is there by now,
    /// unless both are in no window.
    pub fn window_in(
        &self,
        window: HWND,
        holder: Holder,
        group: Option<NodeId>,
    ) -> Result<HWND, BackendError> {
        let group = group.and_then(|group| {
            let nodes = self.nodes.borrow();
            Some(nodes.get(&group)?.group.as_ref()?.handle)
        });
        Ok(match (group, holder) {
            (Some(group), _) => group,
            (None, Holder::Window) => window,
            (None, Holder::View(view)) => self.control(view).map_or(window, |view| view.handle),
            (None, Holder::Row(row)) => self.item(row)?,
        })
    }

    /// Has the window of a group follow the state. It is made when it is needed first.
    /// Returns where it goes, and what has lost the focus.
    pub fn settle_group(
        &self,
        window: HWND,
        wanted: WantedGroup,
    ) -> Result<(Option<Move>, Option<HWND>), BackendError> {
        let inside = self.window_in(window, wanted.holder, wanted.around)?;
        let node = wanted.node;
        let had = {
            let nodes = self.nodes.borrow();
            let group = nodes.get(&node).and_then(|entry| entry.group.as_ref());
            group.map(|group| (group.handle, group.inside, group.said.clone()))
        };
        let mut focus = None;
        let (handle, before) = match had {
            Some((handle, was_inside, said)) => {
                if was_inside != inside {
                    self.close_lists_inside(handle);
                    // Windows takes the focus from what gets another parent.
                    let has_focus = sys::contains(handle, sys::focus());
                    focus = has_focus.then(sys::focus);
                    sys::release_mouse(handle);
                    sys::move_into(handle, inside);
                    self.is_unordered.set(true);
                }
                (handle, said)
            }
            None => {
                let handle = self.make(Sort::Container, Part::Group(node), inside)?;
                sys::copy_cues(handle, inside);
                self.names.set_group(handle);
                self.is_unordered.set(true);
                (handle, Said::default())
            }
        };
        let said = wanted.said;
        if (&said.name, &said.description) != (&before.name, &before.description) {
            self.names.set(handle, &said.name, &said.description);
        }
        if said.is_disabled != before.is_disabled {
            self.names.set_disabled(handle, said.is_disabled);
        }
        let change = {
            let mut nodes = self.nodes.borrow_mut();
            nodes.get_mut(&node).and_then(|entry| {
                let group = entry.group.get_or_insert_with(|| Group {
                    handle,
                    inside,
                    origin: (0, 0),
                    extent: Extent::default(),
                    is_visible: false,
                    said: Said::default(),
                });
                (group.inside, group.said) = (inside, said);
                group.go(wanted.extent, wanted.origin, wanted.is_visible)
            })
        };
        Ok((change.map(Change::carry_out), focus))
    }

    /// Destroys the window of a node that is no group any more. Nothing is in it.
    pub fn drop_group(&self, node: NodeId) {
        let group = {
            let mut nodes = self.nodes.borrow_mut();
            nodes.get_mut(&node).and_then(|entry| entry.group.take())
        };
        if let Some(group) = group {
            self.names.forget_group(group.handle);
            self.parts.borrow_mut().remove(&(group.handle.0 as isize));
            sys::destroy(group.handle);
            self.is_unordered.set(true);
        }
    }
}
