//! The context menus of the nodes: menus as those of a bar, see [`crate::menu`], that
//! Windows opens at the pointer, or at the control with the focus.
//!
//! Windows asks for one with `WM_CONTEXTMENU`: it tells the control, and each one that
//! has none hands it on to the window around it. So the widget in a NativeHost and the
//! text of a TextInput or a TextArea come first, and the window of the application last, which finds
//! out what is there: a Label, a Column and what is disabled hear nothing of the mouse.
//!
//! While a menu is open, Windows runs a loop of its own, and the call that has opened it
//! returns when it is closed. Turns run meanwhile, see [`crate::event_loop`].

use nativane_core::{NodeId, WidgetKind};
use windows::Win32::Foundation::HWND;

use crate::backend::Shared;
use crate::sys::{self, Popup};

/// What a menu was asked for, before a turn has handled the selection of a row.
#[derive(Clone, Copy)]
pub(crate) struct Asked {
    node: NodeId,
    /// On the screen.
    at: (i32, i32),
}

impl Shared {
    /// Gives a node a context menu, or takes away the one that it has.
    pub fn set_context_menu(&self, node: NodeId, menu: Option<NodeId>) {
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
        if old.is_some() && self.open_menu.get() == old {
            self.close_context_menu();
        }
    }

    /// Closes the context menu that is open if the user can no longer see its node.
    pub fn close_lost_menu(&self) {
        let Some(menu) = self.open_menu.get() else {
            return;
        };
        let is_shown = {
            let nodes = self.nodes.borrow();
            let owner = nodes.get(&menu).and_then(|entry| entry.parent);
            owner.is_some_and(|owner| self.is_shown_by_application(&nodes, owner))
        };
        if !is_shown {
            self.close_context_menu();
        }
    }

    fn close_context_menu(&self) {
        if self.open_menu.take().is_some() {
            sys::close_menu();
        }
    }

    /// The user asks a window, a TextInput or a TextArea for a menu: at a place on the screen, or
    /// with the keyboard. Returns whether that is done with. Otherwise the text opens
    /// the menu that Windows has for it.
    pub fn menu_asked(&self, node: NodeId, handle: HWND, place: Option<(i32, i32)>) -> bool {
        let is_text = has_text_menu(self.kind_of(handle));
        if !is_text && self.with_window(node, |_| ()).is_none() || self.busy.get() > 0 {
            return false;
        }
        // One that still waits for a turn is not to open over what is asked for now.
        self.asked_menu.set(None);
        if is_text && place.is_some_and(|place| sys::is_on_bar(handle, place)) {
            return false;
        }
        let asked = match place {
            _ if is_text => Some(node),
            Some(place) => {
                let place = sys::place_in_content(handle, place);
                place.and_then(|place| self.node_at(node, place))
            }
            None => sys::find_above(sys::focus(), |handle| self.node_of(handle)),
        };
        let Some(asked) = asked else {
            return false;
        };
        let Some((owner, menu)) = self.sink.context_menu_at(asked) else {
            return false;
        };
        let control = self.handle(asked);
        let is_on = control.is_some_and(sys::is_enabled);
        let kind = self.nodes.borrow().get(&asked).map(|entry| entry.kind);
        if has_text_menu(kind) && is_on && owner != asked {
            // It has a menu of its own. At its edge neither opens.
            return !is_text;
        }
        if is_text && sys::focus() != handle {
            // The editing roles act on it.
            sys::set_focus(handle);
        }
        let list = control.filter(|_| kind == Some(WidgetKind::Table) && is_on);
        if let (Some(list), Some(place)) = (list, place)
            && let Some(row) = sys::row_at(list, place)
            && !sys::is_selected(list, row)
        {
            // Windows has done that already, unless Ctrl is held.
            let only = row..row + 1;
            self.select_as_user(asked, list, std::slice::from_ref(&only));
        }
        let Some(at) = place.or_else(|| self.menu_place(asked, control, list)) else {
            return false;
        };
        // What the user has selected is told with the next turn. Its handler may change
        // the menu or destroy the Table.
        if list.is_some() && self.is_input_waiting() {
            self.asked_menu.set(Some(Asked { node: asked, at }));
        } else {
            self.open_context_menu(owner, menu, at);
        }
        true
    }

    /// The node that the user sees at a place in the content area of its window, also if
    /// it is disabled.
    fn node_at(&self, node: NodeId, place: (i32, i32)) -> Option<NodeId> {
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
        let is_in = self.places(node)?.0.contains(place);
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

    /// Where the keyboard opens a menu, on the screen: below the control with the focus,
    /// or below the row that has it in a Table.
    fn menu_place(
        &self,
        node: NodeId,
        control: Option<HWND>,
        table: Option<HWND>,
    ) -> Option<(i32, i32)> {
        let area = sys::place_on_screen(control?);
        let row = table.and_then(sys::show_focused_row);
        let below = row.map_or(area.height, |bottom| bottom.clamp(0, area.height));
        let window = Self::top(&self.nodes.borrow(), node);
        let window = window.and_then(|window| self.handle(window))?;
        // A control may be larger than what is seen of it.
        let content = sys::content_on_screen(window);
        let (right, bottom) = (content.x + content.width, content.y + content.height);
        let x = area.x.clamp(content.x, right.max(content.x));
        let y = (area.y + below).clamp(content.y, bottom.max(content.y));
        Some((x, y))
    }

    /// Opens the menu that waits for a turn, after one that has handled all input.
    pub fn open_asked_menu(&self) {
        if !self.held.borrow().is_empty() {
            return;
        }
        let Some(Asked { node, at }) = self.asked_menu.take() else {
            return;
        };
        if let Some((owner, menu)) = self.sink.context_menu_at(node) {
            self.open_context_menu(owner, menu, at);
        }
    }

    /// Opens a menu and returns once it is closed. Windows tells the window what was
    /// chosen in it, as for one of the bar.
    fn open_context_menu(&self, owner: NodeId, menu: NodeId, at: (i32, i32)) {
        let window = Self::top(&self.nodes.borrow(), owner);
        let window = window.and_then(|window| self.handle(window));
        let popup = {
            let nodes = self.nodes.borrow();
            let entry = nodes.get(&menu);
            entry.and_then(|entry| entry.entry.popup().map(Popup::handle))
        };
        if let Some((window, popup)) = window.zip(popup) {
            // The editing roles are written as it opens, see `menu_opens`.
            self.open_menu.set(Some(menu));
            sys::open_menu(window, popup, at);
            self.open_menu.set(None);
        }
    }
}

/// Whether Windows has a menu for the text of a control.
fn has_text_menu(kind: Option<WidgetKind>) -> bool {
    matches!(kind, Some(WidgetKind::TextInput | WidgetKind::TextArea))
}
