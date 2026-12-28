//! The Lists: a view that scrolls like that of a ScrollView, with a view in it around each
//! row that there is. That one cuts the row off, and says its place to screen readers.
//!
//! What scrolls is as high as all rows, and each is at its place in it: AppKit and Core
//! Animation count in `f64`. So scrolling moves nothing, and the rows around the view are
//! there already when they come into it.

use std::collections::HashMap;
use std::ops::Range;

use nativane_core::{
    Around, ListRows, NodeId, Rect, ScrollAxis, View, WidgetKind, positions_to_show,
};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSView, NSWindow};
use objc2_foundation::{NSArray, NSIntersectsRect, NSPoint, NSRect, NSSize};

use crate::backend::{Node, Shared, retain};
use crate::controls::Native;
use crate::sys::{self, RowView, ScrollingView};

type Nodes = HashMap<NodeId, Node>;

/// What a List shows.
#[derive(Default)]
pub(crate) struct List {
    pub rows: ListRows,
    /// The rows in view that the core was told of last.
    reported: Option<Range<usize>>,
    /// The height of all rows, and the size of the view and of what it showed of them as
    /// it was told of it. A bar that comes or goes changes only the latter.
    settled: Option<(f64, NSSize, NSSize)>,
}

/// The view around a row.
pub(crate) struct Item {
    pub view: Retained<RowView>,
    /// Where it is among all rows.
    pub place: NSRect,
}

/// Whether a node is a row of a List.
pub(crate) fn is_row(nodes: &Nodes, node: NodeId) -> bool {
    let parent = nodes.get(&node).and_then(|entry| entry.parent);
    let parent = parent.and_then(|parent| nodes.get(&parent));
    parent.is_some_and(|parent| parent.kind == WidgetKind::List)
}

impl Shared {
    pub fn lists(&self) -> Vec<NodeId> {
        let nodes = self.nodes.borrow();
        let lists = nodes.iter();
        let lists = lists.filter(|(_, entry)| entry.kind == WidgetKind::List);
        lists.map(|(node, _)| *node).collect()
    }

    /// The view around a row, which is made when it is needed first.
    pub fn item(&self, row: NodeId) -> Option<Retained<NSView>> {
        self.with_node(row, |entry| {
            let item = entry.item.get_or_insert_with(|| Item {
                view: RowView::new(self.main, &self.listener, row),
                place: NSRect::ZERO,
            });
            retain(&item.view)
        })
    }

    // -------------------------------------------------- the rows -----

    /// Hides the views around rows that have left their List, with all that is in them. The
    /// nodes are destroyed later, or get a place elsewhere. To take a view out of its window
    /// costs as much as to make it, so that is left for then.
    pub fn leave_lists(&self, rows: &[NodeId]) {
        for row in rows {
            let left = {
                let nodes = self.nodes.borrow();
                let entry = nodes.get(row).filter(|entry| entry.parent.is_none());
                entry.and_then(|entry| Some(entry.item.as_ref()?.view.clone()))
            };
            let Some(view) = left else {
                continue;
            };
            let mut has_host = false;
            for native in self.natives_in(*row) {
                has_host |= matches!(native, Native::Host(_));
                native.end_drag();
                if let Native::Select(select) = &native {
                    sys::close_menu(select);
                }
            }
            // A view of the application is to know that it is in no window.
            if has_host {
                view.removeFromSuperview();
            } else {
                view.setHidden(true);
            }
            view.set_left(true);
        }
    }

    /// Takes away a view with nothing in it any more, as the row is somewhere else now.
    pub fn drop_empty_items(&self, nodes: impl Iterator<Item = NodeId>) {
        for node in nodes {
            let is_elsewhere = {
                let nodes = self.nodes.borrow();
                let entry = nodes.get(&node);
                entry.is_some_and(|entry| entry.item.is_some() && entry.parent.is_some())
                    && !is_row(&nodes, node)
            };
            let item = is_elsewhere.then(|| self.with_node(node, |entry| entry.item.take()));
            if let Some(item) = item.flatten().flatten() {
                self.bury_item(item);
            }
        }
    }

    pub fn bury_item(&self, item: Item) {
        item.view.removeFromSuperview();
        let view = item.view.into_super().into_super().into_super();
        self.dead.borrow_mut().push(view);
    }

    /// The controls of a node and of all in it.
    fn natives_in(&self, node: NodeId) -> Vec<Native> {
        let nodes = self.nodes.borrow();
        let mut found = Vec::new();
        let mut waiting = vec![node];
        while let Some(entry) = waiting.pop().and_then(|node| nodes.get(&node)) {
            found.extend(entry.control.as_ref().map(|control| control.native.clone()));
            waiting.extend(&entry.children);
        }
        found
    }

    /// Has each List in a window show its rows as the core has said it.
    pub fn settle_lists(&self) {
        for list in self.lists() {
            let found = {
                let nodes = self.nodes.borrow();
                let entry = nodes.get(&list).filter(|entry| entry.has_frame);
                // One in no window has not its real scale.
                let is_in_window = Self::top(&nodes, list)
                    .and_then(|top| nodes.get(&top))
                    .is_some_and(|top| top.window.is_some());
                entry.filter(|_| is_in_window).map(|entry| {
                    let height = entry.list.rows.height.unwrap_or_default();
                    let scale = Self::surroundings(&nodes, list).scale;
                    (scale, height, entry.list.rows.count)
                })
            };
            let Some((scale, height, count)) = found else {
                continue;
            };
            let Some(view) = self.scrolling(list) else {
                continue;
            };
            let end = scale.edge(count as f64 * height);
            let now = Some((end, view.frame().size, view.page()));
            // Not each time, as the user may have pulled the rows beyond their end.
            if self.with_node(list, |entry| {
                std::mem::replace(&mut entry.list.settled, now)
            }) != Some(now)
            {
                view.set_end(end);
            }
            let width = view.page().width;
            let rows = self.with_node(list, |entry| {
                let rows = entry.children.iter().copied();
                let rows: Vec<_> = rows.zip(entry.list.rows.places.iter().copied()).collect();
                rows
            });
            let rows = rows.unwrap_or_default();
            // Also around a row without any control.
            rows.iter().for_each(|(row, _)| drop(self.item(*row)));
            let (mut moved, mut back) = (Vec::new(), Vec::new());
            {
                let mut nodes = self.nodes.borrow_mut();
                for (row, place) in rows {
                    let item = nodes.get_mut(&row).and_then(|entry| entry.item.as_mut());
                    let Some(item) = item else {
                        continue;
                    };
                    let top = scale.edge(place as f64 * height);
                    let end = scale.edge((place + 1) as f64 * height);
                    let new = NSRect::new(NSPoint::new(0.0, top), NSSize::new(width, end - top));
                    item.view.set_place(place);
                    if item.view.is_left() {
                        item.view.set_left(false);
                        back.push(item.view.clone());
                    }
                    if item.place != new {
                        item.place = new;
                        moved.push((item.view.clone(), new));
                    }
                }
            }
            back.iter().for_each(|view| view.setHidden(false));
            for (view, place) in moved {
                view.setFrame(place);
            }
            self.report_list(list);
        }
    }

    /// Another part of a List is in view, whoever has scrolled it.
    pub fn list_scrolled(&self, list: NodeId) {
        self.report_list(list);
        if let Some(view) = self.scrolling(list) {
            view.content().follow_ring();
        }
    }

    /// Tells the core which rows of a List are in view, if that has changed.
    fn report_list(&self, list: NodeId) {
        let rows = {
            let mut nodes = self.nodes.borrow_mut();
            let Some(entry) = nodes.get_mut(&list) else {
                return;
            };
            let control = entry.control.as_ref();
            let Some(control) = control.filter(|control| control.is_visible) else {
                return;
            };
            let Native::View(view) = &control.native else {
                return;
            };
            let (position, page) = (view.position(), view.page().height);
            let height = entry.list.rows.height.unwrap_or_default();
            if height <= 0.0 || page <= 0.0 {
                return;
            }
            let count = entry.list.rows.count;
            let first = (position / height).floor() as usize;
            let end = ((position + page) / height).ceil() as usize;
            let rows = first.min(count)..end.min(count);
            let is_new = entry.list.reported.as_ref() != Some(&rows);
            is_new.then(|| {
                entry.list.reported = Some(rows.clone());
                rows
            })
        };
        if let Some(rows) = rows {
            self.sink.rows_in_view(list, rows);
        }
    }

    /// Scrolls a List no further than needed to show the row at a place whole.
    pub fn show_list_row(&self, list: NodeId, place: usize) {
        let Some(view) = self.scrolling(list) else {
            return;
        };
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
            let around = Around {
                frame: Rect {
                    height: view.page().height,
                    ..Rect::default()
                },
                view: Some(View {
                    axis: ScrollAxis::Vertical,
                    position: view.position(),
                    insets: nativane_core::Insets::default(),
                }),
            };
            let scale = Self::surroundings(&nodes, list).scale;
            let position = positions_to_show(row, [around]).pop();
            position.map(|position| scale.edge(position))
        };
        if let Some(position) = position {
            view.scroll_to(position);
        }
    }

    // ---------------------------------- what the user can get to -----

    /// The rows of a List that are in view, also in part, and the one with the focus of its
    /// window. Tab and screen readers find no others.
    pub fn rows_at_hand(&self, list: NodeId) -> Vec<NodeId> {
        let window = Self::top(&self.nodes.borrow(), list);
        let window = window.and_then(|window| self.window(window));
        let focus = window.and_then(|window| self.focus_in(&window));
        let nodes = self.nodes.borrow();
        let parent = |node: &NodeId| nodes.get(node).and_then(|entry| entry.parent);
        let mut path = std::iter::successors(focus, parent);
        let focused = path.find(|node| parent(node) == Some(list));
        let Some(entry) = nodes.get(&list) else {
            return Vec::new();
        };
        let Some(Native::View(view)) = entry.control.as_ref().map(|control| &control.native) else {
            return Vec::new();
        };
        let page = NSRect::new(NSPoint::new(0.0, view.position()), view.page());
        let rows = entry.children.iter().copied();
        let rows = rows.filter(|row| {
            let item = nodes.get(row).and_then(|entry| entry.item.as_ref());
            let is_in_view = item.is_some_and(|item| NSIntersectsRect(item.place, page));
            is_in_view || focused == Some(*row)
        });
        rows.collect()
    }

    /// How many rows a List has, with those that no node stands for.
    pub fn row_count(&self, list: NodeId) -> Option<usize> {
        let count = self.with_node(list, |entry| {
            (entry.kind == WidgetKind::List).then_some(entry.list.rows.count)
        });
        count.flatten()
    }

    /// What a screen reader finds in a List.
    pub fn accessible_rows(&self, list: NodeId) -> Retained<NSArray> {
        let rows = self.rows_at_hand(list).into_iter();
        let rows = rows.filter_map(|row| {
            let nodes = self.nodes.borrow();
            let entry = nodes.get(&row).filter(|entry| entry.visible);
            let view: Retained<AnyObject> = entry?.item.as_ref()?.view.clone().into();
            Some(view)
        });
        sys::told(&rows.collect::<Vec<_>>())
    }

    /// The views of the Lists in a window, and how far each is scrolled. AppKit scrolls to the
    /// caret of a field that gets the focus with Tab, also to what its row cuts off, so the
    /// Lists are put back before the backend scrolls to the field.
    pub fn list_positions(&self, window: &NSWindow) -> Vec<(Retained<ScrollingView>, f64)> {
        let own = self.node_of(window);
        let lists = self.lists().into_iter().filter(|list| {
            let nodes = self.nodes.borrow();
            Self::top(&nodes, *list) == own
        });
        let views = lists.filter_map(|list| self.scrolling(list));
        views
            .map(|view| {
                let position = view.position();
                (view, position)
            })
            .collect()
    }
}
