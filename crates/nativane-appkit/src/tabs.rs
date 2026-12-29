//! Tabs: the row of tabs with the box around the pages, and a view for each page beside
//! it, of which one is shown. A page keeps its view, and what is on it stays there.

use std::collections::HashMap;

use nativane_core::{Insets, NodeId, WidgetKind};
use objc2_app_kit::{NSView, NSWindow};

use crate::backend::{Node, Shared, Signal};
use crate::controls::Native;
use crate::menu::one_line;
use crate::sys::{self, Key, TabLook};

type Nodes = HashMap<NodeId, Node>;

/// How Tabs stand.
#[derive(Default)]
pub(crate) struct Pages {
    /// The page that is shown: the one that the core has named or the user has chosen,
    /// whichever came last.
    pub shown: Option<NodeId>,
    /// The tabs that the row has, in their order.
    tabs: Vec<(NodeId, TabLook)>,
}

impl Pages {
    /// The place of the tab of a page.
    fn place(&self, page: NodeId) -> Option<usize> {
        self.tabs.iter().position(|(tab, _)| *tab == page)
    }
}

/// Whether a node is a page that its Tabs do not show.
pub(crate) fn is_hidden_page(nodes: &Nodes, node: NodeId) -> bool {
    let tab = nodes.get(&node);
    let tab = tab.filter(|entry| entry.kind == WidgetKind::Tab);
    let tabs = tab.and_then(|entry| nodes.get(&entry.parent?));
    tabs.is_some_and(|tabs| tabs.pages.shown != Some(node))
}

impl Shared {
    pub fn is_hidden_page(&self, node: NodeId) -> bool {
        is_hidden_page(&self.nodes.borrow(), node)
    }

    pub fn page_shown(&self, tabs: NodeId) -> Option<NodeId> {
        self.with_node(tabs, |entry| entry.pages.shown).flatten()
    }

    /// Has the rows of all Tabs follow their pages.
    pub fn settle_tabs(&self) {
        let all: Vec<NodeId> = {
            let nodes = self.nodes.borrow();
            let tabs = nodes.iter();
            let tabs = tabs.filter(|(_, entry)| entry.kind == WidgetKind::Tabs);
            tabs.map(|(node, _)| *node).collect()
        };
        all.into_iter().for_each(|tabs| self.settle_row(tabs));
    }

    fn settle_row(&self, node: NodeId) {
        let Some(Native::Tabs(view)) = self.native(node) else {
            return;
        };
        let new: Vec<(NodeId, TabLook)> = {
            let nodes = self.nodes.borrow();
            let pages = nodes.get(&node).map(|entry| &entry.children);
            let pages = pages.into_iter().flatten();
            let pages = pages.filter_map(|page| Some((*page, nodes.get(page)?)));
            let pages = pages.filter(|(_, tab)| tab.visible);
            let tabs = pages.map(|(page, tab)| {
                let look = TabLook {
                    text: one_line(&tab.text),
                    label: tab.label.clone(),
                    description: tab.description.clone(),
                    is_enabled: tab.is_enabled(),
                };
                (page, look)
            });
            tabs.collect()
        };
        let place = self.with_node(node, |entry| {
            let is_new = entry.pages.tabs != new;
            if is_new {
                entry.pages.tabs.clone_from(&new);
            }
            let shown = entry.pages.shown;
            (is_new, shown.and_then(|page| entry.pages.place(page)))
        });
        let Some((is_new, place)) = place else {
            return;
        };
        if is_new {
            let tabs: Vec<TabLook> = new.into_iter().map(|(_, look)| look).collect();
            view.set_tabs(&tabs);
            view.arrange();
        }
        view.choose(place);
    }

    /// What Tabs keep for the row of tabs and the edge of the page.
    pub fn tabs_insets(&self) -> Insets {
        let [top, right, bottom, left] = self.rulers.tabs_insets();
        Insets::new(top, right, bottom, left).unwrap_or_default()
    }

    /// Shows another page. The focus that is on the one that goes is that of the Tabs,
    /// unless the application takes it from there.
    pub fn turn_page(&self, tabs: NodeId, page: Option<NodeId>) {
        let old = self.page_shown(tabs);
        if old == page {
            return;
        }
        let window = Self::top(&self.nodes.borrow(), tabs);
        let window = window.and_then(|window| self.window(window));
        let focus = window.as_ref().and_then(|window| self.focus_in(window));
        let is_on_old = |focus: NodeId| {
            let nodes = self.nodes.borrow();
            let parent = |node: &NodeId| nodes.get(node).and_then(|entry| entry.parent);
            let mut path = std::iter::successors(Some(focus), parent);
            path.any(|node| Some(node) == old && parent(&node) == Some(tabs))
        };
        // While the old one still counts as shown.
        let takes_focus = focus.is_some_and(|focus| is_on_old(focus) && self.keeps_focus(focus));
        self.with_node(tabs, |entry| entry.pages.shown = page);
        if let (true, Some(window), Some(row)) = (takes_focus, &window, self.native(tabs)) {
            // It ends a composition as when the focus goes anywhere.
            window.makeFirstResponder(Some(&row.keyed()));
        } else if let (Some(window), Some(old)) = (&window, old)
            && self.is_focus_in_view(window, old)
        {
            // What this batch takes off the page still has its view there, and AppKit
            // would give the focus to another one when that is hidden.
            if let Some(focus) = focus.filter(|focus| self.keeps_focus(*focus))
                && let Some(native) = self.native(focus)
            {
                self.keep_focus(focus, &native);
            }
            window.makeFirstResponder(None);
        }
        if let Some(old) = old {
            self.leave_page(old);
        }
        // The new one first, so that nobody sees the box without a page.
        for (page, is_shown) in [(page, true), (old, false)] {
            let Some(page) = page else {
                continue;
            };
            let is_shown = is_shown && {
                let nodes = self.nodes.borrow();
                let is_visible = nodes.get(&page).is_some_and(|entry| entry.visible);
                is_visible && Self::surroundings(&nodes, page).is_wanted
            };
            let view = self.with_node(page, |entry| {
                let control = entry.control.as_mut()?;
                let is_new = control.is_visible != is_shown;
                control.is_visible = is_shown;
                is_new.then(|| control.native.clone())
            });
            if let Some(native) = view.flatten() {
                native.view().setHidden(!is_shown);
            }
        }
    }

    /// Whether the view of a node has the first responder of a window in it.
    fn is_focus_in_view(&self, window: &NSWindow, node: NodeId) -> bool {
        let responder = window.firstResponder();
        let view = responder.and_then(|responder| responder.downcast::<NSView>().ok());
        let around = self.native(node);
        view.zip(around)
            .is_some_and(|(view, around)| view.isDescendantOf(around.view()))
    }

    /// Ends what the user does with the mouse on a page that goes.
    fn leave_page(&self, page: NodeId) {
        let natives: Vec<Native> = {
            let nodes = self.nodes.borrow();
            let mut natives = Vec::new();
            let mut waiting = vec![page];
            while let Some(entry) = waiting.pop().and_then(|node| nodes.get(&node)) {
                natives.extend(entry.control.as_ref().map(|control| control.native.clone()));
                waiting.extend(&entry.children);
            }
            natives
        };
        for native in natives {
            if let Native::Select(select) = &native {
                sys::close_menu(select);
            }
            native.end_drag();
        }
    }

    /// The row of tabs has another one because of the user, or of a tool that a screen
    /// reader uses.
    pub fn page_chosen(&self, node: NodeId) {
        let Some(Native::Tabs(view)) = self.native(node) else {
            return;
        };
        let found = self.with_node(node, |entry| {
            let pages = &entry.pages;
            let chosen = view.chosen().and_then(|place| pages.tabs.get(place));
            let chosen = chosen.map(|(page, look)| (*page, look.is_enabled));
            let shown = pages.shown;
            (shown, chosen, shown.and_then(|page| pages.place(page)))
        });
        let Some((shown, chosen, place)) = found else {
            return;
        };
        match chosen {
            Some((page, _)) if Some(page) == shown => {}
            Some((page, true)) if view.row().isEnabled() => {
                // What is composed on the page is the user's text, as with a click on a
                // button.
                self.accept_composition(node);
                self.turn_page(node, Some(page));
                self.close_lost_menu();
                self.animate();
                self.with_node(node, |entry| entry.is_untold = true);
                self.signal(node, Signal::Change);
            }
            _ => view.choose(place),
        }
        // Also after a click on a tab of which only a part was in view.
        view.reveal();
    }

    /// Chooses a page as the user does. Returns whether the user can.
    pub fn choose_page(&self, tabs: NodeId, page: NodeId) -> bool {
        let Some(Native::Tabs(view)) = self.native(tabs) else {
            return false;
        };
        let place = self.with_node(tabs, |entry| {
            let place = entry.pages.place(page)?;
            let tab = entry.pages.tabs.get(place)?;
            tab.1.is_enabled.then_some(place)
        });
        let place = place.flatten().filter(|_| view.row().isEnabled());
        if place.is_some() {
            view.choose(place);
            // The row does not tell of what it was told.
            self.page_chosen(tabs);
        }
        place.is_some()
    }

    /// A key in the row of tabs shows the page beside, or the first or the last one, past
    /// those that are disabled. Returns whether the key has a use there.
    pub fn step_page(&self, tabs: NodeId, key: Key) -> bool {
        let page = self.with_node(tabs, |entry| {
            let pages = &entry.pages;
            let shown = pages.shown.and_then(|page| pages.place(page)).unwrap_or(0);
            let (before, from) = pages.tabs.split_at(shown.min(pages.tabs.len()));
            let after = from.get(1..).unwrap_or_default();
            let is_open = |tab: &&(NodeId, TabLook)| tab.1.is_enabled;
            let tab = match key {
                Key::Sideways(true) => after.iter().find(is_open),
                Key::Sideways(false) => before.iter().rfind(is_open),
                Key::Edge(false) => pages.tabs.iter().find(is_open),
                Key::Edge(true) => pages.tabs.iter().rfind(is_open),
                _ => None,
            };
            tab.map(|tab| tab.0)
        });
        if let Some(page) = page.flatten() {
            self.choose_page(tabs, page);
        }
        true
    }
}
