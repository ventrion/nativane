//! The Lists: a window that scrolls like that of a ScrollView, with a window in it
//! around each row that there is. That one cuts the row off, and says its place to
//! screen readers.
//!
//! Only the rows in view are shown, and one that has the focus, wherever it is. So Tab
//! and screen readers pass over the others. A row that is not shown stays where it was
//! last: a step of the wheel moves what is in view before or after it, and nothing
//! else. Where a row is among all others is computed.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use nativane_core::{
    Around, BackendError, ListRows, NodeId, Rect, ScrollAxis, View, WidgetKind, positions_to_show,
};
use windows::Win32::Foundation::HWND;

use crate::backend::{Holder, Node, Shared};
use crate::scale::Scale;
use crate::sys::{self, Area, Message, Move, Sort, Taken};

/// What a List shows.
#[derive(Default)]
pub(crate) struct List {
    pub rows: ListRows,
    /// The rows in view that the core was told of last.
    reported: Option<Range<usize>>,
    /// The line of the focus, which lies over the rows.
    pub ring: Option<HWND>,
}

/// The window around a row.
pub(crate) struct Item {
    pub handle: HWND,
    /// The control of the List, or the hub.
    inside: HWND,
    /// Whether it has its place among the others in the List.
    is_ordered: bool,
    /// Whether the row is somewhere else, and nothing is in it.
    is_vacant: bool,
    /// Where it was put last.
    place: Area,
    /// Where the row begins among all rows, in physical pixels.
    top: i32,
    pub is_visible: bool,
    /// Whether it is somewhere else than the row, because that is out of view.
    pub is_beyond: bool,
    /// The place and the number that screen readers were told.
    said: Option<(usize, usize)>,
}

/// What a window is that belongs to no node of its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Part {
    /// The one around this row.
    Item(NodeId),
    Ring,
}

impl Item {
    /// Where the row begins among all rows, in physical pixels.
    pub fn top(&self) -> i32 {
        self.top
    }
}

type Nodes = HashMap<NodeId, Node>;

/// Whether a node is a row of a List, or was one last and is in nothing since.
pub(crate) fn is_row(nodes: &Nodes, node: NodeId) -> bool {
    nodes.get(&node).is_some_and(|entry| match entry.parent {
        Some(parent) => nodes
            .get(&parent)
            .is_some_and(|e| e.kind == WidgetKind::List),
        None => entry.item.as_ref().is_some_and(|item| !item.is_vacant),
    })
}

impl Shared {
    fn lists(&self) -> Vec<NodeId> {
        let nodes = self.nodes.borrow();
        let lists = nodes.iter();
        let lists = lists.filter(|(_, entry)| entry.kind == WidgetKind::List);
        lists.map(|(node, _)| *node).collect()
    }

    fn make(&self, sort: Sort, part: Part, inside: HWND) -> Result<HWND, BackendError> {
        let made = sys::create_control(&self.styles, inside, sort, true);
        let handle = made.map_err(|error| {
            BackendError::new(format!("Windows cannot make a part of a List: {error}"))
        })?;
        self.parts.borrow_mut().insert(handle.0 as isize, part);
        Ok(handle)
    }

    /// The window around a row, which is made when it is needed first, in the List if that
    /// has a control.
    pub fn item(&self, row: NodeId) -> Result<HWND, BackendError> {
        let inside = {
            let nodes = self.nodes.borrow();
            let entry = nodes.get(&row);
            if let Some(item) = entry.and_then(|entry| entry.item.as_ref()) {
                return Ok(item.handle);
            }
            let list = entry.and_then(|entry| nodes.get(&entry.parent?));
            let control = list.and_then(|list| list.control.as_ref());
            control.map_or(self.hub, |control| control.handle)
        };
        let handle = self.make(Sort::Item, Part::Item(row), inside)?;
        if let Some(entry) = self.nodes.borrow_mut().get_mut(&row) {
            entry.item = Some(Item {
                handle,
                inside,
                is_ordered: false,
                is_vacant: false,
                place: Area::default(),
                top: 0,
                is_visible: false,
                is_beyond: true,
                said: None,
            });
        }
        Ok(handle)
    }

    /// Hides the windows of rows that have left their List, with all that is in them. They
    /// are destroyed with the rows.
    pub fn leave_list(&self, rows: &[NodeId]) {
        let (mut hidden, mut vacant) = (Vec::new(), Vec::new());
        {
            let mut nodes = self.nodes.borrow_mut();
            for row in rows {
                let is_moved = !is_row(&nodes, *row);
                let Some(entry) = nodes.get_mut(row) else {
                    continue;
                };
                let is_left = is_moved || entry.parent.is_none();
                let Some(item) = entry.item.as_mut().filter(|_| is_left) else {
                    continue;
                };
                if item.is_visible {
                    hidden.push(Move {
                        control: item.handle,
                        inside: item.inside,
                        place: item.place,
                        is_resized: false,
                        is_visible: false,
                    });
                }
                (item.is_visible, item.is_beyond, item.is_ordered) = (false, true, false);
                if is_moved {
                    // The controls that were in it are elsewhere, but some of them tell the
                    // window that they were made in what happens to them.
                    (item.inside, item.is_vacant) = (self.hub, true);
                    vacant.push(item.handle);
                }
            }
        }
        for item in &hidden {
            self.close_lists_inside(item.control);
            sys::release_mouse(item.control);
        }
        sys::place(&hidden);
        for item in vacant {
            sys::move_into(item, self.hub);
        }
    }

    pub fn forget_part(&self, part: HWND) {
        self.names.forget_in_group(part);
        self.parts.borrow_mut().remove(&(part.0 as isize));
    }

    /// Takes the windows of rows that have to last out of what is about to be destroyed,
    /// and moves them into the hub: that of a detached row in a List that goes, and that
    /// of a row that goes while a control lives that was made in it. Puts those that were
    /// kept before among what is destroyed, once their last control is.
    pub fn keep_row_windows(&self, destroyed: &mut Vec<HWND>) {
        if destroyed.is_empty() {
            return;
        }
        let key = |window: &HWND| window.0 as isize;
        let going: HashSet<isize> = destroyed.iter().map(key).collect();
        let (mut moved, mut needed) = (Vec::new(), HashSet::new());
        for entry in self.nodes.borrow_mut().values_mut() {
            let made_in = entry.control.as_ref().and_then(|c| c.made_in_row);
            needed.extend(made_in.as_ref().map(key));
            let item = entry.item.as_mut();
            if let Some(item) = item.filter(|item| going.contains(&key(&item.inside))) {
                // It is hidden, as it has left its List.
                (item.inside, item.is_ordered) = (self.hub, false);
                moved.push(item.handle);
            }
        }
        let mut kept = self.kept_rows.take();
        kept.retain(|window| {
            let is_needed = needed.contains(&key(window));
            if !is_needed {
                destroyed.push(*window);
            }
            is_needed
        });
        destroyed.retain(|window| {
            let is_needed = needed.contains(&key(window));
            if is_needed {
                kept.push(*window);
                moved.push(*window);
            }
            !is_needed
        });
        self.kept_rows.replace(kept);
        // Before what they are in is destroyed.
        for window in moved {
            sys::move_into(window, self.hub);
        }
    }

    /// Has each List show its rows as the core has said it.
    pub fn settle_lists(&self) -> Result<(), BackendError> {
        for list in self.lists() {
            let found = {
                let nodes = self.nodes.borrow();
                let entry = nodes.get(&list).filter(|entry| entry.has_frame);
                // One in no window has not its real scale.
                let is_in_window = Shared::top(&nodes, list)
                    .is_some_and(|top| nodes.get(&top).is_some_and(|top| top.window.is_some()));
                entry.filter(|_| is_in_window).and_then(|entry| {
                    let control = entry.control.as_ref()?.handle;
                    Some((control, entry.list.ring, entry.children.clone()))
                })
            };
            let Some((control, mut before, rows)) = found else {
                continue;
            };
            for row in rows {
                let item = self.item(row)?;
                let (is_moved, is_new) = {
                    let mut nodes = self.nodes.borrow_mut();
                    let state = nodes.get_mut(&row).and_then(|entry| entry.item.as_mut());
                    state.map_or((false, false), |state| {
                        state.is_vacant = false;
                        let old = std::mem::replace(&mut state.inside, control);
                        let was_ordered = std::mem::replace(&mut state.is_ordered, true);
                        (old != control, old != control || !was_ordered)
                    })
                };
                if is_moved {
                    sys::move_into(item, control);
                }
                if is_new && !sys::is_after(item, before) {
                    // At its place in the order of Tab, so that the others keep theirs.
                    sys::put_after(item, before);
                }
                before = Some(item);
            }
            self.place_rows(list, 0);
            self.report_list(list);
        }
        Ok(())
    }

    /// Puts the rows of a List where they belong, shows those in view and hides the
    /// others. `way` is how far the content has moved down since the last time.
    pub fn place_rows(&self, list: NodeId, way: i32) {
        let window = Self::top(&self.nodes.borrow(), list);
        let focus = window.and_then(|window| self.focus_in(window));
        let Some(control) = self.control(list) else {
            return;
        };
        let focused = |item: HWND| focus.is_some_and(|focus| sys::contains(item, focus));
        let (width, _) = sys::client_size(control.handle);
        let kept: Vec<HWND> = {
            let nodes = self.nodes.borrow();
            let rows = nodes.get(&list).map(|entry| entry.children.clone());
            let rows = rows.unwrap_or_default().into_iter();
            let items = rows.filter_map(|row| Some(nodes.get(&row)?.item.as_ref()?.handle));
            items.filter(|item| focused(*item)).collect()
        };
        let ring = self.nodes.borrow().get(&list).and_then(|e| e.list.ring);
        // It would move too, and leave its line in what is copied.
        let hidden_ring = ring.filter(|ring| way != 0 && sys::is_visible(*ring));
        hidden_ring
            .into_iter()
            .for_each(|ring| sys::show_ring(ring, false));
        let is_scrolled = way != 0 && sys::scroll_all_in(control.handle, way);
        let (moves, told) = {
            let mut nodes = self.nodes.borrow_mut();
            let Some(port) = self.port(&nodes, list) else {
                return;
            };
            let scale = Scale::of(self.surroundings(&nodes, list).dpi);
            let (page, position) = (port.page(), port.shift().1);
            let Some(entry) = nodes.get(&list) else {
                return;
            };
            let count = entry.list.rows.count;
            let height = entry.list.rows.height.unwrap_or_default();
            let rows = entry.children.iter().copied();
            let rows: Vec<_> = rows.zip(entry.list.rows.places.iter().copied()).collect();
            let (mut moves, mut told) = (Vec::new(), Vec::new());
            for (row, place) in rows {
                let Some(item) = nodes.get_mut(&row).and_then(|entry| entry.item.as_mut()) else {
                    continue;
                };
                if is_scrolled {
                    item.place.y += way;
                }
                item.top = scale.edge(place as f64 * height);
                let height = scale.edge((place + 1) as f64 * height) - item.top;
                let y = item.top - position;
                let is_in_view = y + height > 0 && y < page;
                let is_visible = is_in_view || kept.contains(&item.handle);
                item.is_beyond = !is_in_view;
                let place_in_list = Area {
                    x: 0,
                    y: y.clamp(-height, page.max(0)),
                    width,
                    height,
                };
                if is_visible && item.said != Some((place, count)) {
                    item.said = Some((place, count));
                    told.push((item.handle, place + 1, count));
                }
                // One that stays hidden is put somewhere when it is shown.
                if is_visible != item.is_visible || is_visible && place_in_list != item.place {
                    let is_resized =
                        (item.place.width, item.place.height) != (width, height) && is_visible;
                    if is_visible {
                        item.place = place_in_list;
                    }
                    item.is_visible = is_visible;
                    moves.push(Move {
                        control: item.handle,
                        inside: item.inside,
                        place: item.place,
                        is_resized,
                        is_visible,
                    });
                }
            }
            (moves, told)
        };
        for (item, place, count) in told {
            self.names.set_item(item, place, count);
        }
        sys::place(&moves);
        if let Some(ring) = ring {
            sys::place_ring(ring, control.handle);
        }
        hidden_ring
            .into_iter()
            .for_each(|ring| sys::show_ring(ring, true));
    }

    /// Tells the core which rows of a List are in view, if that has changed.
    pub fn report_list(&self, list: NodeId) {
        let rows = {
            let mut nodes = self.nodes.borrow_mut();
            let Some(port) = self.port(&nodes, list) else {
                return;
            };
            let scale = Scale::of(self.surroundings(&nodes, list).dpi);
            let Some(entry) = nodes.get_mut(&list) else {
                return;
            };
            let is_shown = entry.control.as_ref().is_some_and(|c| c.is_visible);
            let height = entry.list.rows.height.unwrap_or_default();
            if !is_shown || height <= 0.0 || port.page() <= 0 {
                return;
            }
            let position = port.shift().1;
            let count = entry.list.rows.count;
            let first = (scale.logical(position) / height).floor() as usize;
            let end = (scale.logical(position + port.page()) / height).ceil() as usize;
            let rows = first.min(count)..end.min(count);
            let is_new = entry.list.reported.replace(rows.clone()) != Some(rows.clone());
            is_new.then_some(rows)
        };
        if let Some(rows) = rows {
            self.sink.rows_in_view(list, rows);
        }
    }

    /// Where a row is in the content area of its window, by where it is among all others.
    pub fn row_corner(&self, nodes: &Nodes, row: NodeId) -> Option<(i32, i32)> {
        let entry = nodes.get(&row)?;
        let list = entry.parent?;
        let (place, _) = self.places(list)?;
        let (_, position) = self.port(nodes, list)?.shift();
        Some((place.x, place.y + entry.item.as_ref()?.top - position))
    }

    /// Shows the row that a node is in, for something in it to get the focus, which
    /// what is hidden cannot keep.
    pub fn reveal(&self, node: NodeId) {
        let shown = {
            let mut nodes = self.nodes.borrow_mut();
            let parent = |node: &NodeId| nodes.get(node).and_then(|entry| entry.parent);
            let mut path = std::iter::successors(Some(node), parent);
            let row = path.find(|node| is_row(&nodes, *node));
            let entry = row.and_then(|row| nodes.get_mut(&row));
            let item = entry.and_then(|entry| entry.item.as_mut());
            item.filter(|item| !item.is_visible).map(|item| {
                item.is_visible = true;
                // Where nobody sees it, until it is scrolled to.
                item.place.y = -item.place.height;
                Move {
                    control: item.handle,
                    inside: item.inside,
                    place: item.place,
                    is_resized: false,
                    is_visible: true,
                }
            })
        };
        sys::place(shown.as_slice());
    }

    /// Scrolls a List no further than needed to show the row at a place whole.
    pub fn show_row(&self, list: NodeId, place: usize) {
        let position = {
            let nodes = self.nodes.borrow();
            let Some(entry) = nodes.get(&list) else {
                return;
            };
            let height = entry.list.rows.height.unwrap_or_default();
            let row = Rect {
                y: place as f64 * height,
                height,
                ..Rect::default()
            };
            let view = View {
                axis: ScrollAxis::Vertical,
                position: entry.scroll.position(),
                insets: self.insets(list),
            };
            let around = Around {
                frame: entry.frame,
                view: Some(view),
            };
            let position = positions_to_show(row, [around]).pop();
            let scale = Scale::of(self.surroundings(&nodes, list).dpi);
            position.map(|position| scale.edge(position))
        };
        if let Some(position) = position {
            self.scroll_to(list, position);
        }
    }

    // ------------------------------------------------------ the user -----

    /// What the window around a row is told: most of it by the controls in it.
    pub fn handle_in_part(&self, part: Part, window: HWND, message: Message) -> Option<isize> {
        match (part, message) {
            (Part::Item(row), message) => match message {
                // What had the focus in it is hidden, and it belongs to nobody then.
                Message::Focused => {
                    sys::set_focus(sys::top(window));
                    Some(0)
                }
                Message::CloseRequested => Some(0),
                message => self.handle_in_window(row, window, message),
            },
            (Part::Ring, Message::Erase(context)) => {
                let (width, height) = sys::client_size(window);
                let all = Area {
                    width,
                    height,
                    ..Area::default()
                };
                self.theme().erase(context, all);
                sys::draw_focus(context, window);
                Some(1)
            }
            _ => None,
        }
    }

    /// Shows the line of the focus over the rows of a List, or takes it away.
    pub fn mark_list(&self, list: NodeId, control: HWND, has_focus: bool) {
        let known = |entry: &Node| entry.list.ring;
        let ring = self.nodes.borrow().get(&list).and_then(known);
        if !has_focus || !sys::shows_focus(control) {
            ring.into_iter()
                .for_each(|ring| sys::show_ring(ring, false));
            return;
        }
        let ring = ring.or_else(|| {
            // Without it the List has the focus all the same.
            let ring = self.make(Sort::Ring, Part::Ring, control).ok()?;
            self.names.set_border(ring);
            self.nodes.borrow_mut().get_mut(&list)?.list.ring = Some(ring);
            Some(ring)
        });
        if let Some(ring) = ring {
            sys::place_ring(ring, control);
            sys::show_ring(ring, true);
        }
    }

    /// Has Tab stop at a List itself, or go into it. The dialogs of Windows know only
    /// one of both, so it is chosen for each press. The other half is
    /// [`tab_in_list`](Self::tab_in_list).
    pub fn choose_list_stop(&self, list: NodeId, control: HWND) {
        // One that was kept, and has lost the focus since, is no place to go to.
        self.place_rows(list, 0);
        let focus = sys::focus();
        let is_inside = focus != control && sys::contains(control, focus);
        let enters = sys::is_shift_held() && focus != control;
        let is_container = is_inside || enters && sys::tab_stop_in(control, false).is_some();
        sys::set_stop(control, !is_container && self.takes_focus(list));
    }

    /// Whether neither a node nor what it is in is disabled.
    fn takes_focus(&self, node: NodeId) -> bool {
        let nodes = self.nodes.borrow();
        let is_enabled = nodes.get(&node).is_some_and(Node::is_enabled);
        is_enabled && self.surroundings(&nodes, node).is_enabled
    }

    /// Until the next press of Tab: whoever has the focus in a List, Windows has to find
    /// the way up from there.
    pub fn forget_list_stops(&self) {
        for list in self.lists() {
            if let Some(control) = self.control(list) {
                sys::set_stop(control.handle, false);
            }
        }
    }

    /// Does what Tab does between a List and what is in its rows. Returns whether that
    /// was all.
    pub fn tab_in_list(&self, message: &Taken, target: HWND, window: HWND) -> bool {
        let list = sys::find_above(target, |handle| {
            (self.kind_of(handle) == Some(WidgetKind::List)).then_some(handle)
        });
        let Some(list) = list.filter(|_| message.is_tab_for_dialog(target)) else {
            return false;
        };
        let is_back = sys::is_shift_held();
        let first = sys::tab_stop_in(list, false);
        let next = || sys::next_tab_stop(window, target, is_back);
        let to = match (target == list, is_back) {
            (true, false) => first,
            // Nothing else takes the focus, so it goes around.
            (true, true) if next().is_none_or(|next| next == list) => sys::tab_stop_in(list, true),
            (true, true) => None,
            (false, true) => (first == Some(target)).then_some(list),
            (false, false) => (first.is_some() && next() == first).then_some(list),
        };
        if let Some(to) = to {
            sys::tab_to(window, to);
        }
        to.is_some()
    }
}

/// Cuts what is to be shown of a node in a row of a List to what the row shows: the user
/// cannot scroll to the rest, which would only bring the next row into view. `frame` is
/// that of the node, and `around` goes from its parent upwards, with whether each is a row.
pub(crate) fn cut_to_row(frame: &mut Rect, around: &mut [(Around, bool)], is_row: bool) {
    if is_row {
        // It is all of its row.
        return;
    }
    // What is cut is the node, or the outermost ScrollView in the row, which shows what is
    // in it. `x` and `y` say where the frame that it is relative to is in the row.
    let (mut cut, mut x, mut y) = (None, 0.0, 0.0);
    for index in 0..around.len() {
        let (own, is_row) = (around[index].0.frame, around[index].1);
        if around[index].0.view.is_some() {
            if is_row {
                return;
            }
            (cut, x, y) = (Some(index), 0.0, 0.0);
            continue;
        }
        if is_row {
            let shown = |start: f64, size: f64, most: f64| {
                let from = start.clamp(0.0, most.max(0.0));
                (from, (start + size).clamp(0.0, most.max(0.0)) - from)
            };
            let part = match cut {
                Some(view) => &mut around[view].0.frame,
                None => frame,
            };
            let (left, width) = shown(part.x + x, part.width, own.width);
            let (top, height) = shown(part.y + y, part.height, own.height);
            *part = Rect {
                x: left - x,
                y: top - y,
                width,
                height,
            };
            return;
        }
        x += own.x;
        y += own.y;
    }
}

impl Holder {
    /// The ScrollView, if it is one.
    pub fn view(self) -> Option<NodeId> {
        match self {
            Holder::View(view) => Some(view),
            _ => None,
        }
    }
}
