//! The context menus of the nodes: menus as those of the bar, see [`crate::menu`], that
//! open at the pointer.
//!
//! The window looks at a click before AppKit gives it to a view: a Label or what is
//! disabled does nothing with it, and a button would take one with Ctrl for a click. Only
//! the view in a NativeHost, and the text of a TextInput or a TextArea, get it first.
//!
//! While a menu is open, AppKit runs a loop of its own, and the call that has opened it
//! returns when it is closed. Turns run meanwhile, see [`crate::event_loop`].

use std::collections::HashMap;

use nativane_core::{NodeId, WidgetKind};
use objc2::Message as _;
use objc2::rc::Retained;
use objc2_app_kit::{NSEvent, NSMenu, NSWindow};
use objc2_foundation::NSPoint;

use crate::backend::{Batch, Node, Shared};
use crate::sys;

/// One that is open.
pub(crate) struct Open {
    menu: NodeId,
    native: Retained<NSMenu>,
}

/// What a menu was asked for, before a turn has handled the selection of a row.
pub(crate) struct Asked {
    node: NodeId,
    event: Retained<NSEvent>,
}

impl Shared {
    /// Gives a node a context menu, or takes away the one that it has.
    pub fn set_context_menu(&self, node: NodeId, menu: Option<NodeId>, batch: &mut Batch) {
        let old = {
            let mut nodes = self.nodes.borrow_mut();
            let entry = nodes.get_mut(&node);
            let old = entry.and_then(|entry| std::mem::replace(&mut entry.context_menu, menu));
            for (menu, owner) in [(old, None), (menu, Some(node))] {
                if let Some(entry) = menu.and_then(|menu| nodes.get_mut(&menu)) {
                    entry.parent = owner;
                }
            }
            old
        };
        batch.context_menus.extend(menu);
        if old.is_some_and(|old| self.is_open(old)) {
            self.close_context_menu();
        }
    }

    /// The context menu that a node is, or is in.
    pub fn context_menu_around(nodes: &HashMap<NodeId, Node>, node: NodeId) -> Option<NodeId> {
        let kind = |node: NodeId| nodes.get(&node).map(|entry| entry.kind);
        let mut node = node;
        while let Some(parent) = nodes.get(&node)?.parent {
            if kind(node) == Some(WidgetKind::Menu)
                && !matches!(
                    kind(parent),
                    Some(WidgetKind::Menu | WidgetKind::Window) | None
                )
            {
                return Some(node);
            }
            node = parent;
        }
        None
    }

    /// Has the entries of a context menu follow the state.
    pub fn write_context_menu(&self, menu: NodeId) {
        let has_lost_menu = self.write_entry(menu);
        if !self.is_open(menu) {
            // AppKit asks what can be chosen before it opens.
            return;
        }
        if has_lost_menu {
            self.close_context_menu();
        } else {
            self.enable_menu(menu);
        }
    }

    fn is_open(&self, menu: NodeId) -> bool {
        let open = self.open_menu.borrow();
        open.as_ref().is_some_and(|open| open.menu == menu)
    }

    fn close_context_menu(&self) {
        let open = self.open_menu.take();
        if let Some(open) = open {
            open.native.cancelTrackingWithoutAnimation();
        }
    }

    /// Closes the context menu that is open if it is one in this window.
    pub fn close_context_menu_in(&self, window: NodeId) {
        let menu = self.open_menu.borrow().as_ref().map(|open| open.menu);
        let top = menu.and_then(|menu| Self::top(&self.nodes.borrow(), menu));
        if top == Some(window) {
            self.close_context_menu();
        }
    }

    /// Closes the context menu that is open if the user can no longer see its node.
    pub fn close_lost_menu(&self) {
        let Some(menu) = self.open_menu.borrow().as_ref().map(|open| open.menu) else {
            return;
        };
        let is_shown = {
            let nodes = self.nodes.borrow();
            let owner = nodes.get(&menu).and_then(|entry| entry.parent);
            owner.is_some_and(|owner| {
                let is_visible = nodes.get(&owner).is_some_and(|entry| entry.visible);
                is_visible && Self::surroundings(&nodes, owner).is_visible
            })
        };
        if !is_shown {
            self.close_context_menu();
        }
    }

    /// Looks whether an event in a window asks for a context menu, before a view gets it,
    /// or once the views of the application have left it (`is_left`). Returns whether that
    /// is done with.
    pub fn menu_asked(
        &self,
        root: NodeId,
        window: &NSWindow,
        event: &NSEvent,
        is_left: bool,
    ) -> bool {
        if !sys::asks_for_menu(event) || self.busy.get() > 0 || sys::is_on_bar(window, event) {
            return false;
        }
        let Some(content) = self.with_window(root, |window| window.content.clone()) else {
            return false;
        };
        if self.is_embedded(root) {
            // Something of the program may lie over it, or beside it.
            let under = sys::view_under(window, event);
            if !under.is_some_and(|under| under.isDescendantOf(&content)) {
                return false;
            }
        }
        // One that still waits for a turn is not to open over what is asked for now.
        self.asked_menu.take();
        let place = content.convertPoint_fromView(event.locationInWindow(), None);
        let Some(node) = self.node_at(root, place) else {
            return false;
        };
        let Some((owner, menu)) = self.sink.context_menu_at(node) else {
            return false;
        };
        let kind = self.with_node(node, |entry| entry.kind);
        let kind = kind.filter(|_| self.is_reachable(node));
        let mut waits = false;
        match kind {
            Some(WidgetKind::NativeHost) if !is_left => return false,
            // It has a menu of its own.
            Some(WidgetKind::TextInput | WidgetKind::TextArea) if owner != node => return false,
            // The editing roles act on it.
            Some(WidgetKind::TextInput | WidgetKind::TextArea) => {
                let _ = self.give_focus(node);
            }
            Some(WidgetKind::Table) => {
                let _ = self.give_focus(node);
                waits = self.requests.is_asked();
                if let Some(table) = self.table(node)
                    && let Some(row) = table.row_under(event)
                    && !table.table().isRowSelected(row.cast_signed())
                {
                    let only = row..row + 1;
                    table.table().choose(std::slice::from_ref(&only));
                    waits = true;
                }
            }
            _ => {}
        }
        // What the user has selected is told with the next turn. Its handler may change
        // the menu or destroy the Table.
        if waits {
            let event = event.retain();
            self.asked_menu.replace(Some(Asked { node, event }));
        } else {
            self.open_context_menu(owner, menu, event);
        }
        true
    }

    /// The node that the user sees at a place in the content area of its window, also if
    /// it is disabled.
    fn node_at(&self, node: NodeId, place: NSPoint) -> Option<NodeId> {
        let (kind, children) = {
            let nodes = self.nodes.borrow();
            let entry = nodes.get(&node).filter(|entry| entry.shows_children())?;
            let children = match entry.kind {
                // Its headings are no place of their own for a menu.
                WidgetKind::Table => Vec::new(),
                WidgetKind::Tabs => entry.pages.shown.into_iter().collect(),
                _ => entry.children.clone(),
            };
            (entry.kind, children)
        };
        let area = self.place(node)?;
        let is_in = |place: f64, start: f64, length: f64| (start..start + length).contains(&place);
        let is_in = is_in(place.x, area.origin.x, area.size.width)
            && is_in(place.y, area.origin.y, area.size.height);
        // What is scrolled out of view or cut off may have its place over something else.
        let cuts_off = matches!(
            kind,
            WidgetKind::ScrollView | WidgetKind::List | WidgetKind::Tab
        );
        if cuts_off && !is_in {
            return None;
        }
        let mut children = children.into_iter().rev();
        let found = children.find_map(|child| self.node_at(child, place));
        found.or(is_in.then_some(node))
    }

    /// Has the menu that waits for a turn open, after one that has handled all input. Not
    /// from within the turn's place in the loop: none would run while the menu is open.
    pub fn open_asked_menu(&self) {
        if self.asked_menu.borrow().is_none() || self.has_input() {
            return;
        }
        let own = self.own.clone();
        sys::later(move || {
            let Some(shared) = own.upgrade() else {
                return;
            };
            let asked = shared.asked_menu.take();
            let found = asked.and_then(|asked| {
                let (owner, menu) = shared.sink.context_menu_at(asked.node)?;
                Some((owner, menu, asked.event))
            });
            if let Some((owner, menu, event)) = found {
                shared.open_context_menu(owner, menu, &event);
            }
        });
    }

    /// Opens a menu and returns once it is closed.
    fn open_context_menu(&self, owner: NodeId, menu: NodeId, event: &NSEvent) {
        let window = Self::top(&self.nodes.borrow(), owner);
        let content = window.and_then(|w| self.with_window(w, |window| window.content.clone()));
        let native = self.with_node(menu, |entry| entry.entry.as_ref()?.menu());
        if let Some((content, native)) = content.zip(native.flatten()) {
            let open = Open {
                menu,
                native: native.clone(),
            };
            self.open_menu.replace(Some(open));
            sys::pop_up(&native, event, &content);
            self.open_menu.take();
        }
    }
}
