//! The ScrollViews, and what holds for a List too: how far they go, what shows a node in them, and what a control
//! keeps that gets into one or out of it.

use std::collections::HashMap;

use nativane_core::{
    Around, Insets, NodeId, Rect, ScrollAxis, Size, View, WidgetKind, cut_to_row, positions_to_show,
};
use objc2::rc::Retained;
use objc2_app_kit::{NSControl, NSTextField, NSView, NSWindow};
use objc2_foundation::{NSIntersectionRect, NSPoint, NSRange, NSRect};

use crate::backend::{Holder, Node, Shared, retain};
use crate::controls::{Control, Native, area};
use crate::list::is_row;
use crate::scale::Scale;
use crate::sys::{self, AreaView, ScrollingView, TextField, Way};
use crate::text;

type Nodes = HashMap<NodeId, Node>;

/// What had the focus as its control was taken out of a view, to give it back.
pub(crate) struct Kept {
    /// The node, and its window.
    node: NodeId,
    window: Retained<NSWindow>,
    /// The view, or the field whose editor it was.
    view: Retained<NSView>,
    /// In a field: what is selected, and whether the caret is at its beginning.
    selected: Option<(NSRange, bool)>,
}

/// The view of a ScrollView or a List, once there is one.
fn scrolling(node: &Node) -> Option<&ScrollingView> {
    match &node.control.as_ref()?.native {
        Native::View(view) => Some(view),
        _ => None,
    }
}

fn point(axis: ScrollAxis, position: f64) -> NSPoint {
    match axis {
        ScrollAxis::Vertical => NSPoint::new(0.0, position),
        ScrollAxis::Horizontal => NSPoint::new(position, 0.0),
    }
}

impl Shared {
    fn views(&self) -> Vec<NodeId> {
        let nodes = self.nodes.borrow();
        let views = nodes.iter();
        let views = views.filter(|(_, entry)| entry.kind == WidgetKind::ScrollView);
        views.map(|(node, _)| *node).collect()
    }

    pub fn scrolling(&self, view: NodeId) -> Option<Retained<ScrollingView>> {
        match self.native(view)? {
            Native::View(view) => Some(view),
            _ => None,
        }
    }

    /// The view with what a ScrollView or a List scrolls, or with what is on a page.
    pub fn view_content(&self, view: NodeId) -> Option<Retained<NSView>> {
        match self.native(view)? {
            Native::View(view) => Some(retain(view.content())),
            Native::Page(page) => Some(retain(&page)),
            _ => None,
        }
    }

    /// Where what a holder scrolls or shows begins in the content area of the window. That
    /// of the window itself begins at its corner.
    pub fn origin(nodes: &Nodes, holder: Holder) -> Option<NSPoint> {
        let view = match holder {
            Holder::Window => return Some(NSPoint::ZERO),
            Holder::View(view) => view,
            Holder::Row(row) => {
                let entry = nodes.get(&row)?;
                let rows = Self::origin(nodes, Holder::View(entry.parent?))?;
                let own = entry.item.as_ref()?.place.origin;
                return Some(NSPoint::new(rows.x + own.x, rows.y + own.y));
            }
        };
        let place = Self::place_in(nodes, view)?;
        let scrolled = nodes.get(&view).and_then(scrolling);
        let shift = scrolled.map_or(NSPoint::ZERO, |view| point(view.axis(), view.position()));
        Some(NSPoint::new(
            place.origin.x - shift.x,
            place.origin.y - shift.y,
        ))
    }

    /// What a ScrollView keeps for its bar: nothing if that lies over the content. And what
    /// Tabs keep.
    pub fn insets(&self, view: NodeId) -> Insets {
        if self.with_node(view, |entry| entry.kind) == Some(WidgetKind::Tabs) {
            return self.tabs_insets();
        }
        let axis = self.with_node(view, |entry| entry.axis);
        let bar = sys::bar_size(self.main);
        let insets = match axis {
            // Also a List, whose rows are one below the other.
            Some(ScrollAxis::Vertical) => Insets::new(0.0, bar, 0.0, 0.0),
            Some(ScrollAxis::Horizontal) => Insets::new(0.0, 0.0, bar, 0.0),
            None => return Insets::default(),
        };
        insets.unwrap_or_default()
    }

    /// The user wants bars of the other kind.
    pub fn follow_bars(&self) {
        for view in self.views().into_iter().chain(self.lists()) {
            if let Some(view) = self.scrolling(view) {
                view.follow_style();
            }
        }
        for native in self.natives() {
            if let Native::TextArea(frame) = native {
                frame.follow_style();
            }
        }
        self.busy(|| {
            self.follow_bars_of_tables();
            self.settle_views();
            self.settle_lists();
        });
        self.sink.invalidate_measurements();
    }

    /// Has each ScrollView in a window know where its content ends.
    pub fn settle_views(&self) {
        for view in self.views() {
            let end = {
                let nodes = self.nodes.borrow();
                let Some(entry) = nodes.get(&view).filter(|entry| entry.has_frame) else {
                    continue;
                };
                let top = Self::top(&nodes, view).and_then(|top| nodes.get(&top));
                if top.is_none_or(|top| top.window.is_none()) {
                    continue;
                }
                let scale = Self::surroundings(&nodes, view).scale;
                let content = entry.children.first().and_then(|child| nodes.get(child));
                match content.filter(|content| content.visible) {
                    // It gets one within the turn.
                    Some(content) if !content.has_frame => continue,
                    Some(content) => match entry.axis {
                        ScrollAxis::Vertical => scale.edge(content.frame.y + content.frame.height),
                        ScrollAxis::Horizontal => scale.edge(content.frame.x + content.frame.width),
                    },
                    None => 0.0,
                }
            };
            if let Some(view) = self.scrolling(view) {
                view.set_end(end);
            }
        }
    }

    /// A key in a control is for the ScrollViews that it is in.
    pub fn scroll_around(&self, control: &NSView, way: Way) {
        let around = control.enclosingScrollView();
        if let Some(view) = around.and_then(|view| view.downcast::<ScrollingView>().ok()) {
            view.go(ScrollAxis::Vertical, way);
        }
    }

    // ----------------------------------------------------- the focus -----

    /// Notes the focus, if it is in a control that is about to be taken out of its
    /// view, for which AppKit takes it away.
    pub fn keep_focus(&self, node: NodeId, native: &Native) {
        let view = native.view();
        // Goes on however the mouse moves. That of another control in a view that
        // moves as a whole does, too.
        self.end_drags(node, native);
        let Some(window) = view.window().filter(|_| self.kept.borrow().is_none()) else {
            return;
        };
        let responder = window.firstResponder();
        let Some(focus) = responder.and_then(|focus| focus.downcast::<NSView>().ok()) else {
            return;
        };
        if !focus.isDescendantOf(view) {
            return;
        }
        // While it is away, the control itself is not in the state.
        let owner = self.focus_in(&window).unwrap_or(node);
        let field = std::iter::successors(Some(focus.clone()), |view| sys::around(view))
            .find_map(|view| view.downcast::<NSTextField>().ok());
        if let Some(area) = focus.downcast_ref::<AreaView>()
            && sys::marked(area).is_some()
        {
            sys::accept_marked(area);
        }
        let selected = field.as_ref().and_then(|field| {
            if text::is_composing(field) {
                // As a click elsewhere does.
                text::accept(field);
                self.signal(owner, crate::backend::Signal::Change);
            }
            let is_first = field
                .downcast_ref::<TextField>()
                .is_some_and(|field| field.caret().is_first());
            Some((field.currentEditor()?.selectedRange(), is_first))
        });
        self.kept.replace(Some(Kept {
            node: owner,
            window,
            view: field.map_or(focus, |field| field.into_super().into_super()),
            selected,
        }));
    }

    /// Ends what the user drags in a control, or in what is in that.
    fn end_drags(&self, node: NodeId, native: &Native) {
        native.end_drag();
        let mut found = Vec::new();
        if let Native::View(_) | Native::Page(_) = native {
            let nodes = self.nodes.borrow();
            let mut waiting = vec![node];
            while let Some(entry) = waiting.pop().and_then(|node| nodes.get(&node)) {
                found.extend(entry.control.as_ref().map(|control| control.native.clone()));
                waiting.extend(&entry.children);
            }
        }
        found.iter().for_each(Native::end_drag);
    }

    /// Gives the focus back that [`keep_focus`](Self::keep_focus) has noted, with what
    /// was selected. It does not scroll to it.
    pub fn give_focus_back(&self) {
        let Some(kept) = self.kept.take() else {
            return;
        };
        let Kept {
            node,
            window,
            view,
            selected,
        } = kept;
        if view.window().is_none_or(|now| now != window) {
            return;
        }
        let positions: Vec<_> = {
            let nodes = self.nodes.borrow();
            let above = std::iter::successors(Some(node), |node| nodes.get(node)?.parent);
            let views =
                above.filter_map(|node| match &nodes.get(&node)?.control.as_ref()?.native {
                    Native::View(view) => Some((view.clone(), view.position())),
                    _ => None,
                });
            views.collect()
        };
        window.makeFirstResponder(Some(&view));
        if let Some((range, is_first)) = selected
            && let Some(field) = view.downcast_ref::<NSControl>()
            && let Some(editor) = field.currentEditor()
        {
            editor.setSelectedRange(range);
            if let Some(field) = view.downcast_ref::<TextField>() {
                field.caret().set_first(is_first);
            }
        }
        // AppKit shows the caret where it is.
        for (view, position) in positions {
            view.scroll_to(position);
        }
    }

    /// Has Tab stop at each ScrollView with nothing in it that takes the focus, so that
    /// the keys can scroll it, as GTK and browsers do. `views` are those of a window.
    pub fn choose_stops(&self, views: &[(NodeId, Retained<NSView>)]) {
        // Those further in come later, and count for the others.
        for (view, _) in views.iter().rev() {
            if let Some(scrolled) = self.scrolling(*view)
                && !scrolled.content().is_list()
            {
                let is_stop = scrolled.last() > 0.0 && !self.has_stop_in(*view);
                scrolled.content().set_stop(is_stop);
            }
        }
    }

    fn has_stop_in(&self, view: NodeId) -> bool {
        let mut waiting = self
            .with_node(view, |entry| entry.children.clone())
            .unwrap_or_default();
        while let Some(node) = waiting.pop() {
            if self.is_hidden_page(node) {
                continue;
            }
            let is_shown = self.with_node(node, |entry| {
                waiting.extend(&entry.children);
                entry
                    .control
                    .as_ref()
                    .is_some_and(|control| control.is_visible)
            });
            if is_shown != Some(true) {
                continue;
            }
            let is_stop = match self.native(node) {
                Some(Native::View(view)) => view.content().is_stop(),
                Some(Native::Host(_)) => {
                    let views = self.content(node).map(|content| self.stops_in(&content));
                    views == Some(true)
                }
                Some(native) => native.takes_focus() && native.is_enabled(),
                None => false,
            };
            if is_stop {
                return true;
            }
        }
        false
    }

    // -------------------------------------------------- into view -----

    /// Scrolls the ScrollViews around a node until it is in view, or with `part` this
    /// rectangle in it.
    pub fn show_part(&self, node: NodeId, part: Option<Rect>) {
        let (views, positions) = {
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
            let parent = |node: &NodeId| nodes.get(node).and_then(|entry| entry.parent);
            let bar = sys::bar_size(self.main);
            let mut views = Vec::new();
            let above: Vec<NodeId> = std::iter::successors(parent(&node), parent).collect();
            let row = above.iter().position(|node| is_row(&nodes, *node));
            let around = above.into_iter().filter_map(|node| {
                let entry = nodes.get(&node)?;
                let view = scrolling(entry).map(|view| {
                    let insets = match view.axis() {
                        ScrollAxis::Vertical => Insets::new(0.0, bar, 0.0, 0.0),
                        ScrollAxis::Horizontal => Insets::new(0.0, 0.0, bar, 0.0),
                    };
                    views.push(node);
                    View {
                        axis: view.axis(),
                        position: view.position(),
                        insets: insets.unwrap_or_default(),
                    }
                });
                let frame = entry.frame;
                Some(Around { frame, view })
            });
            let mut around: Vec<Around> = around.collect();
            if let Some(row) = row {
                cut_to_row(&mut frame, &mut around, row);
            }
            (views, positions_to_show(frame, around))
        };
        for (view, position) in views.into_iter().zip(positions) {
            if let Some(view) = self.scrolling(view) {
                view.scroll_to(position);
            }
        }
    }

    /// Tab has moved the focus of a window: scrolls to what has it now.
    pub fn show_focus(&self, window: &NSWindow) {
        let Some(node) = self.focus_in(window) else {
            return;
        };
        let native = self.native(node);
        let part = match &native {
            // It may be larger than the view, and of Tabs it is the row that has the focus.
            Some(native @ (Native::Host(_) | Native::RadioGroup(_) | Native::Tabs(_))) => {
                let focus = window.firstResponder();
                let focus = focus.and_then(|focus| focus.downcast::<NSView>().ok());
                focus.map(|focus| {
                    let mut place = focus.convertRect_toView(focus.bounds(), Some(native.view()));
                    // A row that is cut off sticks out of its Tabs.
                    if let Native::Tabs(_) = native {
                        place = NSIntersectionRect(place, native.view().bounds());
                    }
                    Rect {
                        x: place.origin.x,
                        y: place.origin.y,
                        width: place.size.width,
                        height: place.size.height,
                    }
                })
            }
            _ => None,
        };
        self.show_part(node, part);
    }

    // ------------------------------------------------ the inspection -----

    /// What a ScrollView would need to show its content across its axis. Along that it
    /// scrolls.
    pub fn size_with_content(&self, nodes: &Nodes, view: &Node, control: &Control) -> Size {
        let bar = sys::bar_size(self.main);
        let around = |child: &NodeId| Self::surroundings(nodes, *child).scale;
        let scale = view.children.first().map_or(Scale(1.0), around);
        let content = view.children.first().and_then(|child| nodes.get(child));
        let content = content.filter(|content| content.visible);
        let needed = content.map_or(NSRect::ZERO, |content| {
            area(scale, (content.frame.x, content.frame.y), content.frame)
        });
        let own = control.place.size;
        match view.axis {
            ScrollAxis::Vertical => Size {
                width: needed.origin.x + needed.size.width + bar,
                height: own.height,
            },
            ScrollAxis::Horizontal => Size {
                width: own.width,
                height: needed.origin.y + needed.size.height + bar,
            },
        }
    }

    /// What the ScrollViews and the row around a node leave of its place in the window.
    pub fn part_in_view(&self, node: NodeId, place: NSRect) -> NSRect {
        let nodes = self.nodes.borrow();
        let parent = |node: &NodeId| nodes.get(node).and_then(|entry| entry.parent);
        // A header may be scrolled out of its Table.
        let table = parent(&node).filter(|_| Self::table_around(&nodes, node).is_some());
        let place = match table.and_then(|table| Self::place_in(&nodes, table)) {
            Some(around) => NSIntersectionRect(place, around),
            None => place,
        };
        let path = std::iter::successors(Some(node), parent);
        let rows = path.filter(|node| is_row(&nodes, *node));
        let place = rows.fold(place, |part, row| {
            let origin = Self::origin(&nodes, Holder::Row(row));
            let item = nodes.get(&row).and_then(|entry| entry.item.as_ref());
            let row = origin.zip(item);
            row.map_or(part, |(origin, item)| {
                NSIntersectionRect(part, NSRect::new(origin, item.place.size))
            })
        });
        let above = std::iter::successors(parent(&node), parent);
        above
            .filter_map(|node| {
                let entry = nodes.get(&node)?;
                if entry.kind == WidgetKind::Tab {
                    return Self::place_in(&nodes, node);
                }
                let page = scrolling(entry)?.contentView().frame().size;
                let place = Self::place_in(&nodes, node)?;
                Some(NSRect::new(place.origin, page))
            })
            .fold(place, |part, view| NSIntersectionRect(part, view))
    }
}
