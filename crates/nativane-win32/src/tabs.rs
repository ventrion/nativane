//! Tabs: the tab control of Windows, and a window for each page beside it, of which one
//! is shown. The control is before its pages in the order of Tab, and lies over them, so
//! it has a hole where they are.

use std::rc::Rc;

use nativane_core::{Insets, NodeId, WidgetKind};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::HDC;

use crate::backend::{Shared, Signal};
use crate::menu::one_line;
use crate::scale::Scale;
use crate::sys::{self, Area, Message, TabText, TabWay, Taken, Theme};

/// How Tabs stand.
#[derive(Default)]
pub(crate) struct Pages {
    /// The page that is shown: the one that the core has named or the user has chosen,
    /// whichever came last.
    pub shown: Option<NodeId>,
    /// The tabs that the control has, in their order.
    tabs: Vec<Shown>,
    /// The size of the control, and the place of the page in it.
    room: Option<((i32, i32), Area)>,
}

/// A tab as the control and UI Automation know it.
#[derive(Clone, PartialEq)]
struct Shown {
    page: NodeId,
    text: TabText,
    label: String,
    description: String,
}

impl Pages {
    /// The place of the tab of a page.
    fn place(&self, page: NodeId) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.page == page)
    }

    pub fn count(&self) -> usize {
        self.tabs.len()
    }
}

impl Shared {
    fn pages<T>(&self, tabs: NodeId, work: impl FnOnce(&mut Pages) -> T) -> Option<T> {
        let mut nodes = self.nodes.borrow_mut();
        nodes.get_mut(&tabs).map(|entry| work(&mut entry.pages))
    }

    /// The look of what is around a node: a page of Tabs has another colour than a window.
    pub fn theme_of(&self, node: NodeId) -> Rc<Theme> {
        let is_on_page = {
            let nodes = self.nodes.borrow();
            let is_page = |node: &NodeId| {
                let entry = nodes.get(node);
                entry.is_some_and(|entry| entry.kind == WidgetKind::Tab)
            };
            let parent = |node: &NodeId| nodes.get(node).and_then(|entry| entry.parent);
            std::iter::successors(Some(node), parent).any(|node| is_page(&node))
        };
        if is_on_page {
            self.page_theme()
        } else {
            let window = Self::top(&self.nodes.borrow(), node);
            let around = window.and_then(|window| self.embedded_theme(window));
            around.unwrap_or_else(|| self.theme())
        }
    }

    /// The same for a window in the control of a node.
    pub fn theme_at(&self, window: HWND) -> Rc<Theme> {
        let node = sys::find_above(window, |window| self.node_of(window));
        node.map_or_else(|| self.theme(), |node| self.theme_of(node))
    }

    /// Has the tab control of all Tabs follow their pages, once these have their places.
    pub fn settle_tabs(&self) {
        let all: Vec<NodeId> = {
            let nodes = self.nodes.borrow();
            let tabs = nodes.iter();
            let tabs = tabs.filter(|(_, entry)| entry.kind == WidgetKind::Tabs);
            tabs.map(|(node, _)| *node).collect()
        };
        for tabs in all {
            self.settle_row(tabs);
        }
    }

    fn settle_row(&self, node: NodeId) {
        let Some(control) = self.control(node) else {
            return;
        };
        let (new, shown, page_place) = {
            let nodes = self.nodes.borrow();
            let Some(entry) = nodes.get(&node) else {
                return;
            };
            let pages = entry.children.iter();
            let pages = pages.filter_map(|page| Some((*page, nodes.get(page)?)));
            let new = pages.filter(|(_, tab)| tab.visible).map(|(page, tab)| {
                let text = one_line(&tab.text);
                let mut label = tab.label.clone();
                if label.is_empty() && text.contains('&') {
                    // Windows would leave it out of the name.
                    label.clone_from(&text);
                }
                Shown {
                    page,
                    text: TabText {
                        text,
                        is_enabled: tab.is_enabled(),
                    },
                    label,
                    description: tab.description.clone(),
                }
            });
            let shown = entry.pages.shown;
            // While both are out of view, their places say nothing about each other.
            let page = shown.and_then(|page| nodes.get(&page)?.control.as_ref());
            let place = page.map(|page| page.in_content);
            (new.collect::<Vec<_>>(), shown, place)
        };
        let tabs = control.handle;
        let size = (control.place.width, control.place.height);
        let room = page_place.map(|page| {
            let page = Area {
                x: page.x - control.in_content.x,
                y: page.y - control.in_content.y,
                ..page
            };
            (size, page)
        });
        let Some((old, old_room)) = self.pages(node, |pages| {
            let old = std::mem::replace(&mut pages.tabs, new.clone());
            (old, std::mem::replace(&mut pages.room, room))
        }) else {
            return;
        };
        if old != new {
            let texts = |tabs: &[Shown]| -> Vec<String> {
                tabs.iter().map(|tab| tab.text.text.clone()).collect()
            };
            if texts(&old) != texts(&new) {
                sys::set_tabs(tabs, texts(&new).iter().map(String::as_str));
            }
            for (place, tab) in new.iter().enumerate() {
                let count = new.len();
                self.names
                    .set_tab(tabs, place, &tab.label, &tab.description, count);
            }
            for place in new.len()..old.len() {
                self.names.forget_tab(tabs, place);
            }
            if old.is_empty() != new.is_empty() {
                sys::stop_at_tabs(tabs, !new.is_empty());
            }
            sys::repaint(tabs);
        }
        let place = shown.and_then(|page| new.iter().position(|tab| tab.page == page));
        if sys::chosen_tab(tabs) != place {
            sys::choose_tab(tabs, place);
        }
        if old_room != room {
            sys::leave_room(tabs, room.map(|(_, page)| page));
        }
        if old != new || old_room != room {
            sys::reveal_tab(tabs);
        }
    }

    /// What Tabs keep for the row of tabs and the edge of the page.
    pub fn tabs_insets(&self, node: NodeId) -> Option<Insets> {
        let control = {
            let nodes = self.nodes.borrow();
            let entry = nodes.get(&node);
            let entry = entry.filter(|entry| entry.kind == WidgetKind::Tabs)?;
            entry.control.as_ref().map(|c| (c.handle, c.dpi))
        };
        let Some((handle, dpi)) = control else {
            // It is in no window, and nothing is laid out there.
            return Some(Insets::default());
        };
        let scale = Scale::of(dpi);
        let [top, right, bottom, left] = sys::tabs_insets(handle).map(|edge| scale.logical(edge));
        Some(Insets::new(top, right, bottom, left).unwrap_or_default())
    }

    // ------------------------------------------------------ the page -----

    /// Shows another page. The focus that is on the one that goes is that of the Tabs,
    /// unless the application takes it from there.
    pub fn turn_page(&self, tabs: NodeId, page: Option<NodeId>) {
        let old = self.pages(tabs, |pages| pages.shown).flatten();
        if old == page {
            return;
        }
        let window = Self::top(&self.nodes.borrow(), tabs);
        let focus = window.and_then(|window| self.focus_in(window));
        let owner = focus.and_then(|focus| sys::find_above(focus, |window| self.node_of(window)));
        let is_on_old = |owner: &NodeId| {
            let nodes = self.nodes.borrow();
            let parent = |node: &NodeId| nodes.get(node).and_then(|entry| entry.parent);
            let mut path = std::iter::successors(Some(*owner), parent);
            path.any(|node| Some(node) == old && parent(&node) == Some(tabs))
        };
        // While the old one still counts as shown.
        let takes_focus = owner.is_some_and(|owner| is_on_old(&owner) && self.keeps_focus(owner));
        self.pages(tabs, |pages| pages.shown = page);
        if let (true, Some(window), Some(control)) = (takes_focus, window, self.handle(tabs)) {
            if self.handle(window).is_some_and(sys::has_keyboard) {
                sys::set_focus(control);
            } else {
                self.save_focus(window, Some(control));
            }
        }
        if let Some(old) = old.and_then(|old| self.handle(old)) {
            self.close_lists_inside(old);
            sys::release_mouse(old);
        }
        // The new one first, so that nobody sees the window behind them.
        for (page, is_shown) in [(page, true), (old, false)] {
            let handle = page.and_then(|page| {
                let mut nodes = self.nodes.borrow_mut();
                let is_shown = is_shown && self.is_visible_in_tree(&nodes, page);
                let control = nodes.get_mut(&page)?.control.as_mut()?;
                let is_new = control.is_visible != is_shown;
                control.is_visible = is_shown;
                is_new.then_some((control.handle, is_shown))
            });
            if let Some((handle, is_shown)) = handle {
                sys::show_page(handle, is_shown);
            }
        }
    }

    /// The control has another tab because of the user, or of a tool that a screen reader
    /// uses.
    pub fn page_chosen(&self, node: NodeId, control: HWND) {
        let (shown, chosen, place) = {
            let nodes = self.nodes.borrow();
            let Some(entry) = nodes.get(&node) else {
                return;
            };
            let pages = &entry.pages;
            let chosen = sys::chosen_tab(control).and_then(|place| pages.tabs.get(place));
            let shown = pages.shown;
            let chosen = chosen.map(|tab| (tab.page, tab.text.is_enabled));
            (shown, chosen, shown.and_then(|page| pages.place(page)))
        };
        match chosen {
            Some((page, _)) if Some(page) == shown => {}
            Some((page, true)) if sys::is_enabled(control) => {
                self.turn_page(node, Some(page));
                self.settle_row(node);
                self.animate();
                if let Some(entry) = self.nodes.borrow_mut().get_mut(&node) {
                    entry.is_untold = true;
                }
                self.signal(node, Signal::Change);
            }
            // Only a tool can come here.
            _ => sys::choose_tab(control, place),
        }
    }

    /// Chooses a page as the user does. Returns whether the user can.
    pub fn choose_page(&self, tabs: NodeId, control: HWND, page: NodeId) -> bool {
        let place = self.pages(tabs, |pages| {
            let is_open = |tab: &&Shown| tab.text.is_enabled;
            let place = pages.place(page)?;
            pages.tabs.get(place).filter(is_open).map(|_| place)
        });
        let Some(place) = place.flatten().filter(|_| sys::is_enabled(control)) else {
            return false;
        };
        sys::turn_to_tab(control, place);
        // The control has told of it, unless it was the chosen one already.
        self.page_chosen(tabs, control);
        true
    }

    // ------------------------------------------------------ the keys -----

    /// Shows the page where a key leads, past those that are disabled, and with `wraps`
    /// around at the ends.
    fn go_to_page(&self, tabs: NodeId, control: HWND, way: TabWay, wraps: bool) {
        let page = self.pages(tabs, |pages| {
            let shown = pages.shown.and_then(|page| pages.place(page)).unwrap_or(0);
            let (before, from) = pages.tabs.split_at(shown.min(pages.tabs.len()));
            let after = from.get(1..).unwrap_or_default();
            let around = |rest| if wraps { rest } else { &[][..] };
            let is_open = |tab: &&Shown| tab.text.is_enabled;
            let tab = match way {
                TabWay::After => after.iter().chain(around(before)).find(is_open),
                TabWay::Before => around(after).iter().chain(before).rfind(is_open),
                TabWay::First => pages.tabs.iter().find(is_open),
                TabWay::Last => pages.tabs.iter().rfind(is_open),
            };
            tab.map(|tab| tab.page)
        });
        if let Some(page) = page.flatten() {
            self.choose_page(tabs, control, page);
        }
    }

    /// Ctrl with Tab, Page Up or Page Down shows another page of the innermost Tabs around
    /// the focus, as in the property sheets of Windows. Returns whether that was all.
    pub fn page_key_pressed(&self, message: &Taken, target: HWND) -> bool {
        let Some((is_forward, is_page_key)) = message.page_key() else {
            return false;
        };
        let Some(node) = sys::find_above(target, |window| self.node_of(window)) else {
            return false;
        };
        // A Table has a use of its own for it, and others say so.
        let is_table = self.kind_of(target) == Some(WidgetKind::Table);
        if is_page_key && is_table || message.is_wanted_by(target) {
            return false;
        }
        let tabs = {
            let nodes = self.nodes.borrow();
            let parent = |node: &NodeId| nodes.get(node).and_then(|entry| entry.parent);
            std::iter::successors(Some(node), parent).find_map(|node| {
                let entry = nodes.get(&node)?;
                let entry = Some(entry).filter(|entry| entry.kind == WidgetKind::Tabs)?;
                Some((node, entry.control.as_ref()?.handle))
            })
        };
        let Some((tabs, control)) = tabs else {
            return false;
        };
        let way = if is_forward {
            TabWay::After
        } else {
            TabWay::Before
        };
        self.go_to_page(tabs, control, way, true);
        true
    }

    // -------------------------------------------------- the messages -----

    /// What the tab control asks and tells.
    pub fn handle_in_tabs(&self, node: NodeId, control: HWND, message: Message) -> Option<isize> {
        match message {
            Message::IsDrawnHere => return Some(self.theme().is_dark.into()),
            Message::DrawTabs(context) => self.draw_tabs(node, control, context),
            Message::DrawTabArrows(arrows, context) => {
                sys::draw_tab_arrows(arrows, context, &self.theme());
            }
            // What is beside the tabs is around the Tabs.
            Message::Erase(context) => {
                let around = self.nodes.borrow().get(&node)?.parent?;
                let (width, height) = sys::client_size(control);
                let all = Area {
                    width,
                    height,
                    ..Area::default()
                };
                self.theme_of(around).erase(context, all);
                return Some(1);
            }
            Message::IsTabClosed(tab) => {
                let is_open = self.pages(node, |pages| {
                    let tab = pages.tabs.get(tab);
                    tab.is_none_or(|tab| tab.text.is_enabled)
                });
                return Some((is_open == Some(false)).into());
            }
            Message::TabKey(way) => self.go_to_page(node, control, way, false),
            _ => return None,
        }
        Some(0)
    }

    fn draw_tabs(&self, node: NodeId, control: HWND, context: HDC) {
        let texts = self.pages(node, |pages| {
            let texts = pages.tabs.iter().map(|tab| tab.text.clone());
            texts.collect::<Vec<_>>()
        });
        if let (Some(texts), Some(dpi)) = (texts, self.control(node).map(|control| control.dpi)) {
            let fonts = self.fonts(dpi);
            sys::draw_tabs(control, context, &texts, &fonts.font, &self.theme(), dpi);
        }
    }

    /// What the window of a page is told: most of it by what is on it.
    pub fn handle_in_page(&self, node: NodeId, page: HWND, message: Message) -> Option<isize> {
        match message {
            // Windows would destroy it. A text field with more lines asks for this.
            Message::CloseRequested => Some(0),
            // What had the focus on it is hidden, and it belongs to nobody then.
            Message::Focused => {
                sys::set_focus(self.window_of(page));
                Some(0)
            }
            message => self.handle_in_window(node, page, message),
        }
    }
}
