//! The ScrollViews: where what is in them goes, and what scrolls them.
//!
//! What is out of view is put just outside of it, on the side where it is: Windows
//! counts places in 16 bits, and content may be far larger. So a step of the wheel
//! moves only what is in view before or after it.

use std::collections::HashMap;

use nativane_core::{
    Around, Insets, NodeId, Rect, ScrollAxis, Size, View, WidgetKind, cut_to_row, positions_to_show,
};
use windows::Win32::Foundation::HWND;

use crate::backend::{Node, Shared, area, frame_area};
use crate::controls::Control;
use crate::groups::{Change, Extent};
use crate::list::is_row;
use crate::scale::Scale;
use crate::sys::{self, Area, Bar, Message, Move, ScrollKey, Way};

/// How a ScrollView or a List stands.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Scroll {
    pub axis: ScrollAxis,
    /// In logical pixels, so that it is the same at another scale.
    position: f64,
    /// What the wheel has turned that is less than a physical pixel.
    rest: f64,
    /// What the bar shows.
    bar: Option<Bar>,
}

impl Scroll {
    pub fn on(axis: ScrollAxis) -> Scroll {
        Scroll {
            axis,
            position: 0.0,
            rest: 0.0,
            bar: None,
        }
    }

    /// How far it is scrolled, in logical pixels.
    pub fn position(&self) -> f64 {
        self.position
    }
}

impl Default for Scroll {
    fn default() -> Scroll {
        Scroll::on(ScrollAxis::Vertical)
    }
}

/// What a ScrollView shows of its content, in physical pixels.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Port {
    size: (i32, i32),
    axis: ScrollAxis,
    position: i32,
}

impl Port {
    /// That of a ScrollView whose control is here.
    pub fn new(area: Area, scale: Scale, scroll: &Scroll) -> Port {
        Port {
            size: (area.width, area.height),
            axis: scroll.axis,
            position: scale.edge(scroll.position),
        }
    }

    /// How far the content is moved to the left and up.
    pub fn shift(&self) -> (i32, i32) {
        match self.axis {
            ScrollAxis::Vertical => (0, self.position),
            ScrollAxis::Horizontal => (self.position, 0),
        }
    }

    /// Where a control of the content goes, and whether that is only somewhere
    /// outside the view.
    pub fn place(&self, area: Area) -> (Area, bool) {
        let place = |start: i32, length: i32, end: i32| {
            let start = start.saturating_sub(self.position);
            let beyond = start.clamp(-length, end);
            (beyond, beyond != start)
        };
        match self.axis {
            ScrollAxis::Vertical => {
                let (y, is_beyond) = place(area.y, area.height, self.size.1);
                (Area { y, ..area }, is_beyond)
            }
            ScrollAxis::Horizontal => {
                let (x, is_beyond) = place(area.x, area.width, self.size.0);
                (Area { x, ..area }, is_beyond)
            }
        }
    }

    /// The length of the view on its axis.
    pub fn page(&self) -> i32 {
        match self.axis {
            ScrollAxis::Vertical => self.size.1,
            ScrollAxis::Horizontal => self.size.0,
        }
    }
}

type Nodes = HashMap<NodeId, Node>;

/// Whether a kind has what scrolls in this file.
fn scrolls(kind: WidgetKind) -> bool {
    matches!(kind, WidgetKind::ScrollView | WidgetKind::List)
}

impl Shared {
    /// What a ScrollView shows.
    pub fn port(&self, nodes: &Nodes, view: NodeId) -> Option<Port> {
        let around = self.surroundings(nodes, view);
        let scale = Scale::of(around.dpi);
        let entry = nodes.get(&view)?;
        let area = area(scale, around.corner, entry);
        Some(Port::new(area, scale, &entry.scroll))
    }

    /// What a ScrollView keeps for its bar, also while there is nothing to scroll, and Tabs
    /// for the row of tabs.
    pub fn insets(&self, view: NodeId) -> Insets {
        if let Some(insets) = self.tabs_insets(view) {
            return insets;
        }
        let nodes = self.nodes.borrow();
        let Some(entry) = nodes.get(&view) else {
            return Insets::default();
        };
        let dpi = self.surroundings(&nodes, view).dpi;
        let scale = Scale::of(dpi);
        let (width, height) = sys::bar_sizes(dpi);
        let insets = match entry.scroll.axis {
            ScrollAxis::Vertical => Insets::new(0.0, scale.logical(width), 0.0, 0.0),
            ScrollAxis::Horizontal => Insets::new(0.0, 0.0, scale.logical(height), 0.0),
        };
        insets.unwrap_or_default()
    }

    /// What the bar of a ScrollView in a window would show. `None` for other kinds,
    /// and as long as the content has no frame yet.
    fn bar(&self, nodes: &Nodes, view: NodeId) -> Option<Bar> {
        let entry = nodes.get(&view)?;
        // Who asks may set it, and another control has none to set.
        Some(entry).filter(|entry| scrolls(entry.kind))?;
        entry.control.as_ref().filter(|_| entry.has_frame)?;
        let around = self.surroundings(nodes, view);
        // One that is in no window has not its real scale.
        Shared::top(nodes, view)
            .filter(|top| nodes.get(top).is_some_and(|e| e.window.is_some()))?;
        let port = self.port(nodes, view)?;
        let content = entry.children.first().and_then(|child| nodes.get(child));
        let content = content.filter(|content| content.visible);
        let end = match content {
            // As high as all rows, whatever there is of them.
            _ if entry.kind == WidgetKind::List => {
                let rows = &entry.list.rows;
                let height = rows.height.unwrap_or_default();
                Scale::of(around.dpi).edge(rows.count as f64 * height)
            }
            Some(content) if !content.has_frame => return None,
            Some(content) => {
                let area = frame_area(Scale::of(around.dpi), (0.0, 0.0), content.frame);
                match port.axis {
                    ScrollAxis::Vertical => area.y + area.height,
                    ScrollAxis::Horizontal => area.x + area.width,
                }
            }
            None => 0,
        };
        Some(Bar {
            end,
            page: port.page(),
            position: port.position,
        })
    }

    /// Has the bar of each ScrollView follow the frames, and none be scrolled past
    /// its content.
    pub fn settle_views(&self) {
        let views: Vec<NodeId> = {
            let nodes = self.nodes.borrow();
            let views = nodes.iter();
            let views = views.filter(|(_, entry)| scrolls(entry.kind));
            views.map(|(node, _)| *node).collect()
        };
        for view in views {
            let bar = self.bar(&self.nodes.borrow(), view);
            if let Some(bar) = bar {
                self.scroll_to(view, bar.position);
            }
        }
    }

    /// Scrolls a ScrollView to a position in physical pixels, as far as it goes.
    pub fn scroll_to(&self, view: NodeId, position: i32) {
        let (control, kind, axis, old_position, bar, is_moved, is_new) = {
            let mut nodes = self.nodes.borrow_mut();
            let Some(old) = self.bar(&nodes, view) else {
                return;
            };
            let dpi = self.surroundings(&nodes, view).dpi;
            let Some(entry) = nodes.get_mut(&view) else {
                return;
            };
            let Some(control) = entry.control.as_ref().map(|control| control.handle) else {
                return;
            };
            let end = (old.end - old.page).max(0);
            let bar = Bar {
                position: position.clamp(0, end),
                ..old
            };
            let is_moved = bar.position != old.position;
            if is_moved {
                entry.scroll.position = Scale::of(dpi).logical(bar.position);
            }
            let is_new = entry.scroll.bar.replace(bar) != Some(bar);
            let axis = entry.scroll.axis;
            let (kind, before) = (entry.kind, old.position);
            (control, kind, axis, before, bar, is_moved, is_new)
        };
        if is_moved {
            self.close_lists_in(view);
            match kind {
                WidgetKind::List => self.place_rows(view, old_position - bar.position),
                _ => self.move_content(view),
            }
        }
        if is_new {
            sys::set_bar(control, axis, bar);
        }
        if is_moved && kind == WidgetKind::List {
            self.report_list(view);
        }
    }

    /// Moves the controls and the groups in a ScrollView to where they belong now. What is
    /// in another one in it moves with that.
    fn move_content(&self, view: NodeId) {
        let (mut moves, changes) = {
            let mut nodes = self.nodes.borrow_mut();
            let Some(port) = self.port(&nodes, view) else {
                return;
            };
            let scale = Scale::of(self.surroundings(&nodes, view).dpi);
            let (mut moves, mut changes) = (Vec::new(), Vec::new());
            let children = nodes.get(&view).map(|entry| entry.children.clone());
            // Each with the corner of its parent, and with that of its group.
            let of = |children: &[NodeId], corner: (f64, f64), origin: (i32, i32)| {
                let children = children.iter().map(|child| (*child, corner, origin));
                children.collect::<Vec<_>>()
            };
            let mut waiting = of(&children.unwrap_or_default(), (0.0, 0.0), (0, 0));
            while let Some((node, corner, mut origin)) = waiting.pop() {
                let is_group = nodes.get(&node).is_some_and(|entry| entry.group.is_some());
                let extent = is_group.then(|| Extent::of(&nodes, node, scale, corner, Some(port)));
                let Some(entry) = nodes.get_mut(&node) else {
                    continue;
                };
                let (place, is_beyond) = port.place(area(scale, corner, entry));
                if let Some((group, extent)) = entry.group.as_mut().zip(extent) {
                    let corner = extent.corner();
                    changes.extend(group.scroll(extent, origin));
                    origin = corner;
                }
                if let Some(control) = &mut entry.control {
                    if (control.place, control.origin) != (place, origin) {
                        moves.push(Move {
                            control: control.handle,
                            inside: control.inside,
                            place: place.seen_from(origin),
                            is_resized: false,
                            is_visible: control.is_visible,
                        });
                    }
                    (control.place, control.is_beyond) = (place, is_beyond);
                    control.origin = origin;
                }
                // The pages of Tabs are beside their control, not in it.
                if entry.control.is_none() || entry.kind == WidgetKind::Tabs {
                    let (x, y) = (corner.0 + entry.frame.x, corner.1 + entry.frame.y);
                    waiting.extend(of(&entry.children, (x, y), origin));
                }
            }
            (moves, changes)
        };
        moves.extend(changes.into_iter().map(Change::carry_out));
        sys::place(&moves);
    }

    // ------------------------------------------------------ the user -----

    /// What the window of a ScrollView is told by Windows.
    pub fn handle_in_view(&self, node: NodeId, view: HWND, message: Message) -> Option<isize> {
        let is_list = self.kind_of(view) == Some(WidgetKind::List);
        match message {
            Message::Bar(axis, way) => {
                self.scroll(node, axis, way);
                Some(0)
            }
            // Else Windows hands it to the window around, and from there on.
            Message::Wheel(axis, steps) => self.turn_wheel(node, axis, steps).then_some(0),
            // The user has come here with Tab, or what had the focus is hidden, and
            // then it belongs to nobody.
            Message::Focused | Message::Unfocused(_) if is_list => {
                self.mark_list(node, view, matches!(message, Message::Focused));
                None
            }
            Message::Focused if !sys::is_tab_stop(view) => {
                sys::set_focus(self.window_of(view));
                Some(0)
            }
            Message::Focused | Message::Unfocused(_) => {
                sys::repaint(view);
                None
            }
            Message::Erase(context) => {
                let answer = self.handle_in_window(node, view, Message::Erase(context));
                if !is_list && sys::shows_focus(view) {
                    sys::draw_focus(context, view);
                }
                answer
            }
            // Windows would destroy it. A text field with more lines asks for this.
            Message::CloseRequested => Some(0),
            // The controls in it tell and ask what those of a window do.
            _ => self.handle_in_window(node, view, message),
        }
    }

    /// The length of a line of text, by which arrows and the wheel count.
    fn line(&self, view: NodeId) -> i32 {
        let dpi = self.surroundings(&self.nodes.borrow(), view).dpi;
        self.fonts(dpi).line_height
    }

    /// Scrolls a ScrollView as its bar or a key says. Returns whether there was
    /// anywhere to go.
    fn scroll(&self, view: NodeId, axis: ScrollAxis, way: Way) -> bool {
        let (bar, control) = {
            let nodes = self.nodes.borrow();
            let entry = nodes.get(&view).filter(|entry| entry.scroll.axis == axis);
            let control = entry.and_then(|entry| entry.control.as_ref());
            let Some((bar, control)) = self.bar(&nodes, view).zip(control) else {
                return false;
            };
            (bar, control.handle)
        };
        let line = self.line(view);
        // A line of the last page stays in view.
        let page = (bar.page - line).max(line);
        let position = match way {
            Way::Line(count) => bar.position + count * line,
            Way::Page(count) => bar.position + count * page,
            Way::Start => 0,
            Way::End => bar.end,
            Way::Thumb => sys::thumb(control, axis).unwrap_or(bar.position),
        };
        self.scroll_to(view, position);
        let new = self.bar(&self.nodes.borrow(), view);
        new.is_some_and(|new| new.position != bar.position)
    }

    /// Scrolls a ScrollView by steps of the wheel. Returns whether it goes any
    /// further that way.
    fn turn_wheel(&self, view: NodeId, axis: ScrollAxis, steps: f64) -> bool {
        let line = self.line(view);
        let position = {
            let mut nodes = self.nodes.borrow_mut();
            let Some(bar) = self.bar(&nodes, view) else {
                return false;
            };
            let entry = nodes.get_mut(&view);
            let Some(entry) = entry.filter(|entry| entry.scroll.axis == axis) else {
                return false;
            };
            let is_there = if steps > 0.0 {
                bar.position < bar.end - bar.page
            } else {
                bar.position > 0
            };
            let distance = steps * f64::from(sys::wheel_distance(axis, line, bar.page));
            if !is_there || distance == 0.0 {
                entry.scroll.rest = 0.0;
                return false;
            }
            // What is left from turning it the other way is of no use.
            let rest = Some(entry.scroll.rest).filter(|rest| rest.signum() == steps.signum());
            let distance = distance + rest.unwrap_or(0.0);
            entry.scroll.rest = distance.fract();
            bar.position + distance as i32
        };
        self.scroll_to(view, position);
        true
    }

    /// Scrolls with a key that was pressed in a control which has no use for it.
    /// Returns whether that was all that the key does.
    pub fn scroll_by_key(&self, control: HWND, key: ScrollKey) -> bool {
        // The buttons of a RadioGroup are not nodes.
        let holder = match self.kind_of(sys::parent(control)) {
            Some(WidgetKind::RadioGroup) => sys::parent(control),
            _ => control,
        };
        let Some((node, kind)) = self.node_of(holder).zip(self.kind_of(holder)) else {
            return false;
        };
        let is_arrow = matches!(key.way, Way::Line(_));
        let is_free = match kind {
            WidgetKind::ScrollView | WidgetKind::List => true,
            WidgetKind::Button
            | WidgetKind::Checkbox
            | WidgetKind::Toggle
            | WidgetKind::RadioGroup => !is_arrow,
            // The arrows, Home and End are their own.
            WidgetKind::TextInput | WidgetKind::Tabs => matches!(key.way, Way::Page(_)),
            _ => false,
        };
        if !is_free {
            return false;
        }
        // One that has no further to go leaves it to the one around, as with the
        // wheel. The view with the focus is the first.
        let has_scrolled = self
            .path(node)
            .into_iter()
            .any(|view| self.scroll(view, key.axis, key.way));
        // In a dialog the arrows would take the focus from the view.
        has_scrolled || is_arrow
    }

    /// A node and all that it is in, upwards.
    fn path(&self, node: NodeId) -> Vec<NodeId> {
        let nodes = self.nodes.borrow();
        let parent = |node: &NodeId| nodes.get(node).and_then(|entry| entry.parent);
        std::iter::successors(Some(node), parent).collect()
    }

    /// Has Tab stop at each ScrollView with nothing in it that takes the focus, so
    /// that the keys can scroll it, as GTK and browsers do. Done before Tab moves
    /// the focus: widgets of the application change when they like. The same with each List.
    pub fn choose_tab_stops(&self) {
        let mut views: Vec<(usize, NodeId, WidgetKind, HWND, bool)> = {
            let nodes = self.nodes.borrow();
            let views = nodes.iter();
            let views = views.filter(|(_, entry)| scrolls(entry.kind));
            let views = views.filter_map(|(node, entry)| {
                let parent = |node: &NodeId| nodes.get(node).and_then(|entry| entry.parent);
                let depth = std::iter::successors(Some(*node), parent).count();
                let bar = self.bar(&nodes, *node)?;
                let control = entry.control.as_ref()?;
                Some((depth, *node, entry.kind, control.handle, bar.end > bar.page))
            });
            views.collect()
        };
        // Those further in first, as they count for the others.
        views.sort_by_key(|(depth, ..)| std::cmp::Reverse(*depth));
        for (_, node, kind, view, can_scroll) in views {
            match kind {
                WidgetKind::List => self.choose_list_stop(node, view),
                _ => sys::set_tab_stop(view, can_scroll),
            }
        }
    }

    // -------------------------------------------------- into view -----

    /// Scrolls the ScrollViews around a node until it is in view, or with `part`
    /// this rectangle in it.
    pub fn show_part(&self, node: NodeId, part: Option<Rect>) {
        let (views, positions, dpi) = {
            let nodes = self.nodes.borrow();
            let Some(mut frame) = nodes.get(&node).map(|entry| entry.frame) else {
                return;
            };
            if let Some(part) = part {
                frame = Rect {
                    x: frame.x + part.x,
                    y: frame.y + part.y,
                    ..part
                };
            }
            let mut views = Vec::new();
            let above: Vec<NodeId> = self.path(node).into_iter().skip(1).collect();
            let row = above.iter().position(|node| is_row(&nodes, *node));
            let around = above.into_iter().filter_map(|node| {
                let entry = nodes.get(&node)?;
                let view = scrolls(entry.kind).then(|| {
                    views.push(node);
                    View {
                        axis: entry.scroll.axis,
                        position: entry.scroll.position,
                        insets: self.insets(node),
                    }
                });
                let frame = entry.frame;
                Some(Around { frame, view })
            });
            let mut around: Vec<Around> = around.collect();
            if let Some(row) = row {
                cut_to_row(&mut frame, &mut around, row);
            }
            let dpi = self.surroundings(&nodes, node).dpi;
            (views, positions_to_show(frame, around), dpi)
        };
        for (view, position) in views.into_iter().zip(positions) {
            self.scroll_to(view, Scale::of(dpi).edge(position));
        }
    }

    /// A key has moved the focus: scrolls to what has it now.
    pub fn show_focus(&self) {
        let focus = sys::focus();
        let node = sys::find_above(focus, |window| Some((window, self.node_of(window)?)));
        let Some((control, node)) = node else {
            return;
        };
        match self.kind_of(control) {
            // It may be larger than the view.
            Some(WidgetKind::NativeHost | WidgetKind::RadioGroup) => {
                self.show_within(node, control, focus);
            }
            // Its tabs have it, and the page may be larger than the view.
            Some(WidgetKind::Tabs) => {
                let width = self
                    .nodes
                    .borrow()
                    .get(&node)
                    .map(|entry| entry.frame.width);
                let row = width.zip(self.tabs_insets(node));
                let row = row.map(|(width, insets)| Rect {
                    x: 0.0,
                    y: 0.0,
                    width,
                    height: insets.top(),
                });
                self.show_part(node, row);
            }
            _ => self.show_part(node, None),
        }
    }

    /// Scrolls until a window that is in the control of a node is in view: that of
    /// an option, or one of the application in a NativeHost.
    pub fn show_within(&self, node: NodeId, control: HWND, part: HWND) {
        let dpi = self.surroundings(&self.nodes.borrow(), node).dpi;
        let scale = Scale::of(dpi);
        let place = sys::place_in(control, part);
        let part = Rect {
            x: scale.logical(place.x),
            y: scale.logical(place.y),
            width: scale.logical(place.width),
            height: scale.logical(place.height),
        };
        self.show_part(node, Some(part));
    }

    // ------------------------------------------------ the inspection -----

    /// What a ScrollView would need to show its content across its axis. Along that
    /// it scrolls.
    pub fn view_content(&self, node: NodeId, control: &Control, children: &[NodeId]) -> Size {
        let scale = Scale::of(control.dpi);
        let insets = self.insets(node);
        let (axis, frames): (_, Vec<Rect>) = {
            let nodes = self.nodes.borrow();
            let frames = children.iter().filter_map(|child| nodes.get(child));
            let axis = nodes.get(&node).map(|entry| entry.scroll.axis);
            (axis, frames.map(|child| child.frame).collect())
        };
        let across = |end: fn(&Rect) -> f64| {
            let ends = frames.iter().map(|frame| scale.edge(end(frame)));
            scale.logical(ends.max().unwrap_or(0))
        };
        let place = control.place;
        if axis == Some(ScrollAxis::Horizontal) {
            Size {
                width: scale.logical(place.width),
                height: across(|frame| frame.y + frame.height) + insets.bottom(),
            }
        } else {
            Size {
                width: across(|frame| frame.x + frame.width) + insets.right(),
                height: scale.logical(place.height),
            }
        }
    }

    /// What the ScrollViews around a node leave of its place in the window.
    pub fn part_in_view(&self, node: NodeId, place: Area) -> Area {
        let views = self.path(node).into_iter().skip(1);
        views
            .filter_map(|node| {
                let (kind, is_row) = {
                    let nodes = self.nodes.borrow();
                    let kind = nodes.get(&node)?.kind;
                    // A page is cut off as a row is.
                    (kind, is_row(&nodes, node) || kind == WidgetKind::Tab)
                };
                let is_view = scrolls(kind) || kind == WidgetKind::Table;
                let (area, _) = self.places(node).filter(|_| is_view || is_row)?;
                if !is_view {
                    return Some(area);
                }
                let (width, height) = sys::client_size(self.control(node)?.handle);
                Some(Area {
                    width,
                    height,
                    ..area
                })
            })
            .fold(place, |part, view| {
                let (x, y) = (part.x.max(view.x), part.y.max(view.y));
                let right = (part.x + part.width).min(view.x + view.width);
                let bottom = (part.y + part.height).min(view.y + view.height);
                Area {
                    x,
                    y,
                    width: right - x,
                    height: bottom - y,
                }
            })
    }
}
