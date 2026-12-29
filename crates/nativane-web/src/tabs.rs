//! The elements of Tabs: a row of buttons with `role="tablist"`, and below it all pages
//! in one place, of which one is visible. A browser has no such control of its own, so
//! what the keys do is that of the ARIA Authoring Practices: Tab has one stop in the row,
//! and the arrows, Home and End choose. A page that is disabled they pass over.
//!
//! The row scrolls where it has too little room, by the wheel, a finger and the focus,
//! and without a bar, which would take room from the pages.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use nativane_core::{BackendError, Insets, NodeId};
use wasm_bindgen::JsCast;
use web_sys::{Document, Element, HtmlElement, KeyboardEvent, WheelEvent};

use crate::backend::{
    create_element, element_around, failed, focus_quietly, focused_element, is_inert, is_shown,
    set_attribute,
};
use crate::dialog::SizeObserver;
use crate::input::{Input, Listener};

/// A page and its button in the row.
struct Entry {
    node: NodeId,
    button: HtmlElement,
    page: HtmlElement,
}

impl Entry {
    /// Whether the user may choose it.
    fn is_open(&self) -> bool {
        let is_disabled = self.button.has_attribute("aria-disabled");
        !self.page.hidden() && !is_disabled
    }
}

pub(crate) struct Tabs {
    node: NodeId,
    /// Holds the buttons.
    pub row: HtmlElement,
    /// Holds the pages.
    pub pages: HtmlElement,
    entries: RefCell<Vec<Entry>>,
    /// The page that the core has named or the user has chosen, whichever came last.
    shown: Cell<Option<NodeId>>,
    /// Whether the tab of that page may be at another place since `settle`.
    is_unsettled: Cell<bool>,
    input: Rc<Input>,
}

/// The page of a Tab, and its button.
pub(crate) fn page(
    document: &Document,
    node: NodeId,
) -> Result<(HtmlElement, HtmlElement), BackendError> {
    let page = create_element(document, "div")?;
    let button = create_element(document, "button")?;
    // Never submits a form, also one the application is put in.
    set_attribute(&button, "type", "button")?;
    set_attribute(&button, "role", "tab")?;
    set_attribute(&page, "role", "tabpanel")?;
    // Unique within the shadow root, which is their scope.
    let number = node.to_u64();
    button.set_id(&format!("nv-tab-{number}"));
    page.set_id(&format!("nv-page-{number}"));
    set_attribute(&button, "aria-controls", &page.id())?;
    set_attribute(&page, "aria-labelledby", &button.id())?;
    Ok((page, button))
}

impl Tabs {
    /// The control, the element that is the item of the layout, and what listens.
    pub fn new(
        document: &Document,
        node: NodeId,
        input: &Rc<Input>,
    ) -> Result<(Rc<Tabs>, HtmlElement, Vec<Listener>), BackendError> {
        let element = create_element(document, "div")?;
        let around = create_element(document, "div")?;
        around.set_class_name("nv-tab-row");
        let row = create_element(document, "div")?;
        set_attribute(&row, "role", "tablist")?;
        let pages = create_element(document, "div")?;
        pages.set_class_name("nv-pages");
        around.append_child(&row).map_err(failed)?;
        element.append_child(&around).map_err(failed)?;
        element.append_child(&pages).map_err(failed)?;
        let tabs = Rc::new(Tabs {
            node,
            row,
            pages,
            entries: RefCell::default(),
            shown: Cell::new(None),
            is_unsettled: Cell::new(false),
            input: Rc::clone(input),
        });
        let listeners = Tabs::listen(&tabs);
        Ok((tabs, element, listeners))
    }

    /// Keeps the tab of the page in view when the row gets narrower.
    pub fn follow_size(tabs: &Rc<Tabs>) -> Option<SizeObserver> {
        let of = Rc::downgrade(tabs);
        SizeObserver::new(&tabs.row, move || {
            of.upgrade().iter().for_each(|tabs| tabs.reveal());
        })
    }

    fn listen(tabs: &Rc<Tabs>) -> Vec<Listener> {
        // The Node that owns the listeners holds the Tabs, too.
        let weak = Rc::downgrade(tabs);
        let of = move |weak: &Weak<Tabs>, event: &web_sys::Event| {
            let tabs = weak.upgrade()?;
            let target = event.target()?.dyn_into::<Element>().ok()?;
            let entries = tabs.entries.borrow();
            let entry = entries
                .iter()
                .find(|entry| entry.button.contains(Some(&target)))?;
            let found = (entry.node, entry.is_open());
            drop(entries);
            Some((tabs, found))
        };
        let clicked = weak.clone();
        let click = Listener::new(&tabs.row, "click", move |event| {
            if let Some((tabs, (page, true))) = of(&clicked, &event) {
                tabs.choose(page);
                // Not every browser gives it to a button that is clicked.
                tabs.focus();
            }
        });
        // A tab that cannot be chosen takes no focus from where it is.
        let pressed = weak.clone();
        let press = Listener::new(&tabs.row, "mousedown", move |event| {
            if let Some((_, (_, false))) = of(&pressed, &event) {
                event.prevent_default();
            }
        });
        let keyed = weak.clone();
        let keys = Listener::new(&tabs.row, "keydown", move |event| {
            let Some(key) = event.dyn_ref::<KeyboardEvent>() else {
                return;
            };
            if key.ctrl_key() || key.alt_key() || key.meta_key() || key.shift_key() {
                return;
            }
            if let Some(tabs) = keyed.upgrade()
                && tabs.go(&key.key())
            {
                event.prevent_default();
            }
        });
        let wheel = Listener::new(&tabs.row, "wheel", move |event| {
            if let (Some(tabs), Some(turned)) = (weak.upgrade(), event.dyn_ref::<WheelEvent>())
                && tabs.scroll(turned)
            {
                event.prevent_default();
            }
        });
        [click, press, keys, wheel].into_iter().flatten().collect()
    }

    /// Takes a page in, whose element the caller has put among the others.
    pub fn insert(
        &self,
        node: NodeId,
        index: usize,
        page: &HtmlElement,
        button: &HtmlElement,
    ) -> Result<(), BackendError> {
        let mut entries = self.entries.borrow_mut();
        let next = entries.get(index).map(|next| next.button.as_ref());
        self.row.insert_before(button, next).map_err(failed)?;
        let index = index.min(entries.len());
        let entry = Entry {
            node,
            button: button.clone(),
            page: page.clone(),
        };
        entries.insert(index, entry);
        drop(entries);
        self.unsettle();
        self.refresh();
        Ok(())
    }

    pub fn remove(&self, node: NodeId) {
        let mut entries = self.entries.borrow_mut();
        entries.retain(|entry| {
            let stays = entry.node != node;
            if !stays {
                entry.button.remove();
            }
            stays
        });
        self.unsettle();
    }

    /// Has [`settle`](Self::settle) look where the tab of the page is.
    pub fn unsettle(&self) {
        self.is_unsettled.set(true);
    }

    /// Shows the tab of the page after a batch that has changed the row. Where the user
    /// has scrolled to stays otherwise.
    pub fn settle(&self) {
        if self.is_unsettled.take() {
            self.reveal();
        }
    }

    /// Shows a page. The focus that was on the one that goes is that of the tabs, before
    /// it can end up nowhere.
    pub fn show(&self, page: Option<NodeId>) {
        let had_focus = self.shown.get() != page && self.has_focus_on_page();
        self.shown.set(page);
        self.unsettle();
        if had_focus {
            self.focus();
        }
        self.refresh();
    }

    /// Chooses a page as the user does.
    pub fn choose(&self, page: NodeId) {
        let is_open = {
            let entries = self.entries.borrow();
            let entry = entries.iter().find(|entry| entry.node == page);
            entry.is_some_and(Entry::is_open)
        };
        if is_open && self.shown.get() != Some(page) {
            self.show(Some(page));
            self.settle();
            self.input.show_page(self.node, page);
        }
    }

    /// Writes which page is shown.
    fn refresh(&self) {
        for entry in self.entries.borrow().iter() {
            let is_shown = self.shown.get() == Some(entry.node);
            let class = if is_shown {
                "nv-tab nv-shown"
            } else {
                "nv-tab"
            };
            entry.page.set_class_name(class);
            // What the page around has put into a NativeHost may make itself visible.
            entry.page.set_inert(!is_shown);
            // Fails only for a name that is none.
            let selected = if is_shown { "true" } else { "false" };
            let _ = entry.button.set_attribute("aria-selected", selected);
            entry.button.set_tab_index(if is_shown { 0 } else { -1 });
        }
    }

    /// Whether the focus is on the page that is shown, and not in what the application has
    /// just hidden or disabled: a browser takes it from there only later.
    fn has_focus_on_page(&self) -> bool {
        let entries = self.entries.borrow();
        let entry = entries
            .iter()
            .find(|entry| self.shown.get() == Some(entry.node));
        let document = self.row.owner_document();
        let focused = document.and_then(|document| focused_element(&document));
        let Some((page, focused)) = entry.map(|entry| &entry.page).zip(focused) else {
            return false;
        };
        let is_seen = match focused.dyn_ref::<HtmlElement>() {
            Some(focused) => is_shown(focused),
            None => true,
        };
        let is_disabled = focused
            .matches(":disabled, [aria-disabled]")
            .unwrap_or(false);
        is_seen && !is_disabled && !is_inert(&focused) && is_around(page, focused)
    }

    /// Gives the focus to the tabs if they lack it because the page that `focused` is on,
    /// which had it, has moved and is no longer shown. Returns whether that is so.
    pub fn take_focus_of(&self, focused: &HtmlElement) -> bool {
        let entries = self.entries.borrow();
        let hidden = entries.iter().find(|entry| {
            entry.page.contains(Some(focused)) && self.shown.get() != Some(entry.node)
        });
        // It has no box if the application hides it, too.
        let is_hidden_only_here =
            hidden.is_some() && focused.get_client_rects().length() > 0 && is_shown(&self.row);
        drop(entries);
        if is_hidden_only_here {
            self.focus();
        }
        is_hidden_only_here
    }

    /// The tab that takes the focus: that of the page that is shown.
    pub fn target(&self) -> Option<HtmlElement> {
        let entries = self.entries.borrow();
        let entry = entries
            .iter()
            .find(|entry| self.shown.get() == Some(entry.node));
        entry.map(|entry| entry.button.clone())
    }

    fn focus(&self) {
        if let Some(target) = self.target() {
            // Not if the Tabs are disabled.
            let _ = focus_quietly(&target);
        }
    }

    /// Scrolls the row, if it has too little room, until the tab of the page is in view.
    fn reveal(&self) {
        let Some(tab) = self.target() else {
            return;
        };
        let start = tab.offset_left();
        let last = start + tab.offset_width() - self.row.client_width();
        let position = self.row.scroll_left();
        let to = position.max(last).min(start);
        if to != position {
            self.row.set_scroll_left(to);
        }
    }

    /// Turns the wheel over the row. Returns whether that has scrolled it.
    fn scroll(&self, turned: &WheelEvent) -> bool {
        if turned.ctrl_key() {
            return false;
        }
        let (across, along) = (turned.delta_x(), turned.delta_y());
        let by = if across.abs() > along.abs() {
            across
        } else {
            along
        };
        let unit = match turned.delta_mode() {
            WheelEvent::DOM_DELTA_LINE => 20.0,
            WheelEvent::DOM_DELTA_PAGE => f64::from(self.row.client_width()),
            _ => 1.0,
        };
        let before = self.row.scroll_left();
        self.row
            .set_scroll_left(before + (by * unit).round() as i32);
        self.row.scroll_left() != before
    }

    /// Does what a key does to the tabs. Returns whether it is one of theirs.
    fn go(&self, key: &str) -> bool {
        let entries = self.entries.borrow();
        let shown = self.shown.get();
        let place = entries.iter().position(|entry| shown == Some(entry.node));
        let (before, after) = entries.split_at(place.unwrap_or(0));
        // Around at the ends.
        let mut others = after.iter().skip(1).chain(before);
        let page = match key {
            "ArrowRight" => others.find(|entry| entry.is_open()),
            "ArrowLeft" => others.rfind(|entry| entry.is_open()),
            "Home" => entries.iter().find(|entry| entry.is_open()),
            "End" => entries.iter().rev().find(|entry| entry.is_open()),
            _ => return false,
        };
        let page = page.map(|entry| entry.node);
        drop(entries);
        if let Some(page) = page {
            self.choose(page);
            self.focus();
        }
        true
    }

    /// The row of tabs and the frame around the pages.
    pub fn insets(&self) -> Insets {
        const FRAME: f64 = 1.0;
        let row = f64::from(self.row.offset_height());
        Insets::new(row + FRAME, FRAME, FRAME, FRAME).unwrap_or_default()
    }
}

/// Whether `inner` is `outer` or in it, as the page is shown: what is in a NativeHost is in
/// a slot.
fn is_around(outer: &HtmlElement, inner: Element) -> bool {
    std::iter::successors(Some(inner), element_around).any(|inner| inner.is_same_node(Some(outer)))
}
