//! The control of a List: an element that scrolls, `role="list"`, with a box in it that is
//! as high as all rows. Only the rows that the core has built are there, each in an
//! element of ours, the *item*, which has its place in the box, cuts off what sticks out
//! and says which row of how many it is. How it is scrolled, also with more rows than a
//! browser has room for, is in [`Scroll`].
//!
//! The items out of view are `inert`, so that Tab goes through those in view and then
//! leaves the List. Only the one with the focus never is.
//!
//! An element that moves in the document loses the focus for a moment, and ends what an
//! input method composes in it. So a row that moves only gets another place in the box, and
//! where the order of the elements has to change, the others move around the one with the
//! focus.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use nativane_core::{BackendError, ListRows, NodeId, Rect};
use wasm_bindgen::JsCast;
use web_sys::{Document, Element, Event, FocusEvent, HtmlElement, KeyboardEvent};

use crate::backend::{create_element, element_around, failed, focused_element, has_box, is_shown};
use crate::dialog::SizeObserver;
use crate::input::{Input, Listener};
use crate::scroll::Scroll;
use crate::table::set_style;

/// How many rows a List is high by nature.
const NATURAL_ROWS: usize = 10;

const ITEM: &str = "nv-item";

pub(crate) struct List {
    node: NodeId,
    input: Rc<Input>,
    document: Document,
    /// What takes the focus and scrolls.
    pub view: HtmlElement,
    /// As high as all rows.
    all: HtmlElement,
    /// Has the natural size, whatever the rows are and whether a bar takes room.
    natural: HtmlElement,
    state: RefCell<State>,
}

#[derive(Default)]
struct State {
    scroll: Scroll,
    /// Whether the core has said how high the rows are.
    is_known: bool,
    /// In the order of their elements, once a batch is over.
    items: Vec<Item>,
    /// The rows in view that were told last.
    told: Option<Range<usize>>,
}

struct Item {
    /// The row that is in it.
    row: NodeId,
    element: HtmlElement,
    place: usize,
    /// What the element says already: how far down it is, its place and the number of
    /// rows, and whether it is out of view.
    top: Option<f64>,
    said: Option<(usize, usize)>,
    is_out: bool,
}

impl List {
    /// With the listeners.
    pub fn new(
        document: &Document,
        node: NodeId,
        input: &Rc<Input>,
    ) -> Result<(Rc<List>, HtmlElement, Vec<Listener>), BackendError> {
        let part = |class: &str| {
            let element = create_element(document, "div")?;
            element.set_class_name(class);
            Ok::<_, BackendError>(element)
        };
        let (element, natural) = (part("nv-list")?, part("nv-natural")?);
        let (view, all) = (part("nv-view")?, part("nv-all")?);
        for (name, value) in [("role", "list"), ("tabindex", "0")] {
            view.set_attribute(name, value).map_err(failed)?;
        }
        element.append_child(&natural).map_err(failed)?;
        element.append_child(&view).map_err(failed)?;
        view.append_child(&all).map_err(failed)?;
        let list = Rc::new(List {
            node,
            input: Rc::clone(input),
            document: document.clone(),
            view,
            all,
            natural,
            state: RefCell::default(),
        });
        let on = |kind, act: fn(&List, &Event)| {
            let list = Rc::clone(&list);
            Listener::new(&list.view.clone(), kind, move |event| act(&list, &event))
        };
        let listeners = [
            on("scroll", |list, _| list.scrolled()),
            on("scrollend", |list, _| list.stopped()),
            on("keydown", |list, event| {
                if let Some(key) = event.dyn_ref() {
                    list.key(key);
                }
            }),
            on("focusin", |list, _| list.row_used()),
            // The browser shows where the user types.
            on("beforeinput", |list, _| list.row_used()),
            on("focusout", |list, event| {
                // The browser is about to give it to this one, which must not be inert.
                let next = event.dyn_ref::<FocusEvent>();
                let next = next.and_then(FocusEvent::related_target);
                let next = next.and_then(|next| next.dyn_into::<Element>().ok());
                list.render(next.or_else(|| focused_element(&list.document)));
            }),
            // An item can be scrolled by the browser alone, which shows what gets the
            // focus, and the user could not scroll it back.
            Listener::capturing(&list.view, "scroll", |event| {
                let target = event.target().and_then(|t| t.dyn_into::<Element>().ok());
                if let Some(item) = target.filter(|t| t.class_name() == ITEM) {
                    item.set_scroll_top(0);
                    item.set_scroll_left(0);
                }
            }),
        ];
        let listeners = listeners.into_iter().flatten().collect();
        Ok((list, element, listeners))
    }

    /// Has the control follow its size, until what it returns is dropped.
    pub fn follow_size(list: &Rc<List>) -> Option<SizeObserver> {
        let of = Rc::downgrade(list);
        SizeObserver::new(&list.view, move || {
            if let Some(list) = of.upgrade() {
                list.resized();
            }
        })
    }

    // ------------------------------------------------------------------ rows -----

    /// Puts a row in, or leaves it where it is if it was taken out in the same batch.
    /// [`set_rows`](Self::set_rows) says which place it has.
    pub fn insert(&self, row: NodeId, element: &HtmlElement) -> Result<(), BackendError> {
        if self.rows().contains(&row) {
            return Ok(());
        }
        // The browser may tell of a lost focus out of these, which is not to find the
        // state in use.
        let item = create_element(&self.document, "div")?;
        item.set_class_name(ITEM);
        item.set_attribute("role", "listitem").map_err(failed)?;
        item.append_child(element).map_err(failed)?;
        self.all.append_child(&item).map_err(failed)?;
        self.state.borrow_mut().items.push(Item {
            row,
            element: item,
            place: 0,
            top: None,
            said: None,
            is_out: false,
        });
        Ok(())
    }

    /// Takes these rows over, with `children` at the places that they have, and puts their
    /// elements in order, after [`keep`](Self::keep). [`settle`](Self::settle) shows them.
    /// Returns those that are no longer in it.
    pub fn set_rows(&self, rows: &ListRows, children: &[NodeId]) -> Vec<NodeId> {
        let focused = focused_element(&self.document);
        let (gone, order, fixed) = {
            let mut state = self.state.borrow_mut();
            let state = &mut *state;
            state.scroll.count = rows.count;
            state.scroll.row = rows.height.unwrap_or_default();
            state.is_known = rows.height.is_some();
            let mut old = std::mem::take(&mut state.items);
            for (child, place) in children.iter().zip(&rows.places) {
                if let Some(at) = old.iter().position(|item| item.row == *child) {
                    let mut item = old.swap_remove(at);
                    item.place = *place;
                    state.items.push(item);
                }
            }
            let order: Vec<_> = state.items.iter().map(|i| i.element.clone()).collect();
            let fixed = focused.and_then(|focused| item_around(&state.items, &focused));
            (old, order, fixed)
        };
        for item in &gone {
            item.element.remove();
        }
        self.sort(&order, fixed);
        gone.into_iter().map(|item| item.row).collect()
    }

    /// Puts the elements in this order, in which Tab and a screen reader go through them.
    /// The one with the focus, `fixed`, stays where it is.
    fn sort(&self, order: &[HtmlElement], fixed: Option<usize>) {
        let mut next = self.all.first_element_child();
        for (index, item) in order.iter().enumerate() {
            let item: &Element = item;
            if Some(index) == fixed {
                while let Some(before) = next.take_if(|next| next != item) {
                    next = before.next_element_sibling();
                    let _ = self.all.append_child(&before);
                }
            }
            if next.as_ref() == Some(item) {
                next = item.next_element_sibling();
            } else {
                // Fails only for one that is not in the box, which `next` is.
                let _ = self.all.insert_before(item, next.as_deref());
            }
        }
    }

    /// The rows that are in it.
    pub fn rows(&self) -> Vec<NodeId> {
        let state = self.state.borrow();
        state.items.iter().map(|item| item.row).collect()
    }

    /// Lets the user get to the row that an element is in, also out of view, until the next
    /// change of the view.
    pub fn let_in(&self, element: &Element) {
        let mut state = self.state.borrow_mut();
        if let Some(item) = item_around(&state.items, element) {
            state.items[item].set_out(false);
        }
    }

    /// Where a part of a row is among all rows, no more of it than the row shows.
    pub fn place_of(&self, row: NodeId, part: Rect) -> Rect {
        let state = self.state.borrow();
        let Some(item) = state.items.iter().find(|item| item.row == row) else {
            return part;
        };
        let own = item.element.get_bounding_client_rect();
        let all = self.all.get_bounding_client_rect();
        // A browser says where something is shown, and the core counts in the pixels of
        // the layout.
        let (across, down) = scale(&self.view);
        let start = match state.scroll.row {
            row if row > 0.0 => item.place as f64 * row,
            _ => (own.top() - all.top()) / down,
        };
        let from = (part.y - own.top()).clamp(0.0, own.height());
        let to = (part.y + part.height - own.top()).clamp(0.0, own.height());
        Rect {
            x: (part.x - all.left()) / across,
            y: start + from / down,
            width: part.width / across,
            height: (to - from) / down,
        }
    }

    /// The frame of a row, also of one that sticks out of its item.
    pub fn frame_of(&self, row: NodeId, own: Rect) -> Rect {
        let shown = self.place_of(row, own);
        Rect {
            height: own.height / scale(&self.view).1,
            ..shown
        }
    }

    /// The same frame of the List itself with its size in the pixels of the layout.
    pub fn laid_out(&self, frame: Rect) -> Rect {
        let (across, down) = scale(&self.view);
        Rect {
            width: frame.width / across,
            height: frame.height / down,
            ..frame
        }
    }

    pub fn set_enabled(&self, is_enabled: bool) {
        // These fail only for names that are none.
        let _ = if is_enabled {
            let _ = self.view.set_attribute("tabindex", "0");
            self.view.remove_attribute("aria-disabled")
        } else {
            // Does nothing without the focus.
            let _ = self.view.blur();
            // Without one, a browser would go to it with Tab, as it scrolls.
            let _ = self.view.set_attribute("tabindex", "-1");
            self.view.set_attribute("aria-disabled", "true")
        };
    }

    // -------------------------------------------------------------- position -----

    /// Shows what a batch has changed, after it, and tells which rows are in view.
    pub fn settle(&self) {
        {
            let state = self.state.borrow();
            let (class, height) = match state.is_known {
                true => ("nv-all nv-known", format!("{}px", state.scroll.height())),
                // They have the height that they need, for the core to look at.
                false => ("nv-all", "auto".to_owned()),
            };
            let row = state.scroll.row;
            let natural = state.scroll.count.min(NATURAL_ROWS) as f64 * row;
            self.all.set_class_name(class);
            let style = self.all.style();
            set_style(&style, "height", &height);
            set_style(&style, "--nv-row", &format!("{row}px"));
            let natural = format!("{natural}px");
            set_style(&self.natural.style(), "contain-intrinsic-height", &natural);
        }
        // First what does not depend on the size, so that the browser lays out once.
        self.render(focused_element(&self.document));
        self.restore();
        self.follow();
    }

    /// The browser has given it another size, or shows it again.
    fn resized(&self) {
        if has_box(&self.view) {
            self.state.borrow_mut().scroll.absorb_kept(&self.view);
        }
        self.restore();
        self.follow();
        let has_unknown = {
            let state = self.state.borrow();
            !state.is_known && !state.items.is_empty()
        };
        if has_unknown && is_shown(&self.view) {
            // The page did not show the application when the core looked for the height.
            self.input.drawn();
        }
    }

    /// Notes how far the user has scrolled before it may be moved or hidden, or gets other
    /// rows: the position is one among those so far.
    pub fn keep(&self) {
        if has_box(&self.view) {
            self.state.borrow_mut().scroll.absorb(&self.view);
        }
    }

    /// Takes the position up that a browser forgets of what was hidden or moved.
    pub fn restore(&self) {
        if has_box(&self.view) {
            let mut state = self.state.borrow_mut();
            state.scroll.measure(&self.view, 0.0);
            state.scroll.place(&self.view);
        }
    }

    fn scrolled(&self) {
        {
            let mut state = self.state.borrow_mut();
            state.scroll.absorb(&self.view);
            if !state.scroll.has_room(&state.scroll.in_view()) {
                state.scroll.place(&self.view);
            }
        }
        self.follow();
    }

    fn stopped(&self) {
        let mut state = self.state.borrow_mut();
        state.scroll.absorb(&self.view);
        if state.scroll.is_scaled() {
            state.scroll.place(&self.view);
            drop(state);
            self.follow();
        }
    }

    /// Brings a row into view, no further than needed.
    pub fn scroll_to(&self, place: usize) {
        {
            let mut state = self.state.borrow_mut();
            state.scroll.absorb(&self.view);
            state.scroll.show(place);
            state.scroll.place(&self.view);
        }
        self.follow();
    }

    /// How far it is scrolled, if each row had its room.
    pub fn position(&self) -> f64 {
        let mut state = self.state.borrow_mut();
        state.scroll.absorb(&self.view);
        state.scroll.top
    }

    pub fn set_position(&self, position: f64) {
        {
            let mut state = self.state.borrow_mut();
            state.scroll.top = position.max(0.0);
            state.scroll.place(&self.view);
        }
        self.follow();
    }

    /// The browser scrolls by itself to what gets the focus with Tab, or what the user types
    /// in, but where there is not room for all rows, one far away has not its place in the
    /// box.
    fn row_used(&self) {
        let focused = focused_element(&self.document);
        let far = {
            let state = self.state.borrow();
            let item = focused.as_ref().and_then(|f| item_around(&state.items, f));
            let place = item.map(|item| state.items[item].place);
            place
                .filter(|place| state.scroll.is_scaled() && !state.scroll.in_view().contains(place))
        };
        match far {
            Some(place) => {
                {
                    // Not from where the browser has just scrolled to for it.
                    let mut state = self.state.borrow_mut();
                    state.scroll.show(place);
                    state.scroll.place(&self.view);
                }
                self.follow();
            }
            None => self.render(focused),
        }
    }

    /// The first and the last of all rows are where the keys say, also where the bar
    /// stands for more than a browser has room for. Elsewhere the browser does that
    /// itself: only it ends a movement of an earlier key, which goes on whatever the
    /// position is set to meanwhile.
    fn key(&self, event: &KeyboardEvent) {
        let has_modifier =
            event.ctrl_key() || event.alt_key() || event.meta_key() || event.shift_key();
        let is_own = event
            .composed_path()
            .get(0)
            .dyn_into::<Element>()
            .is_ok_and(|target| target == *self.view.unchecked_ref::<Element>());
        if has_modifier
            || !is_own
            || event.default_prevented()
            || !self.state.borrow().scroll.is_scaled()
        {
            return;
        }
        let to = match event.key().as_str() {
            "Home" => 0.0,
            "End" => f64::INFINITY,
            _ => return,
        };
        event.prevent_default();
        self.set_position(to);
    }

    /// Has everything be where the view is now.
    fn follow(&self) {
        self.render(focused_element(&self.document));
        self.tell();
    }

    /// Tells which rows are in view, if that has changed. Those of a List that is not
    /// shown stay as they were, and before the height is known nobody can say it.
    fn tell(&self) {
        let view = {
            let mut state = self.state.borrow_mut();
            let view = state.scroll.in_view();
            let is_known = state.scroll.view > 0.0 && state.scroll.row > 0.0;
            if !is_known || state.told.as_ref() == Some(&view) {
                return;
            }
            state.told = Some(view.clone());
            view
        };
        self.input.rows_in_view(self.node, view);
    }

    /// Puts each row to its place, and says of each whether the user can get to it.
    fn render(&self, focused: Option<Element>) {
        let mut state = self.state.borrow_mut();
        let state = &mut *state;
        let focused = focused.and_then(|focused| item_around(&state.items, &focused));
        let scroll = &state.scroll;
        let view = scroll.in_view();
        let is_known = scroll.row > 0.0;
        let last = (scroll.reach + scroll.view - scroll.row).max(0.0);
        for (index, item) in state.items.iter_mut().enumerate() {
            let place = scroll.before(item.place);
            let top = match scroll.is_scaled() {
                // One that is kept far away may have no place in the box.
                true => place.clamp(0.0, last),
                false => place,
            };
            let top = is_known.then_some(top);
            if item.top != top {
                item.top = top;
                let top = top.map_or_else(|| "auto".to_owned(), |top| format!("{top}px"));
                set_style(&item.element.style(), "top", &top);
            }
            let says = Some((item.place, scroll.count));
            if item.said != says {
                item.said = says;
                // These fail only for names that are none.
                let place = (item.place + 1).to_string();
                let _ = item.element.set_attribute("aria-posinset", &place);
                let count = scroll.count.to_string();
                let _ = item.element.set_attribute("aria-setsize", &count);
            }
            // One that is not shown keeps what it had.
            if is_known && scroll.view > 0.0 {
                item.set_out(!view.contains(&item.place) && Some(index) != focused);
            }
        }
    }
}

impl Item {
    fn set_out(&mut self, is_out: bool) {
        if std::mem::replace(&mut self.is_out, is_out) != is_out {
            // Fails only for a name that is none.
            let _ = match is_out {
                true => self.element.set_attribute("inert", ""),
                false => self.element.remove_attribute("inert"),
            };
        }
    }
}

/// How much larger than its layout has it CSS `zoom` or `transform` show an element, across
/// and down.
fn scale(element: &HtmlElement) -> (f64, f64) {
    let shown = element.get_bounding_client_rect();
    let style = web_sys::window().and_then(|window| window.get_computed_style(element).ok()?);
    // With all decimals, as `offsetHeight` has none.
    let by = |property: &str, shown: f64| {
        let value = style
            .as_ref()
            .and_then(|style| style.get_property_value(property).ok());
        let laid_out = value.and_then(|value| value.strip_suffix("px")?.parse::<f64>().ok());
        match laid_out {
            Some(laid_out) if laid_out > 0.0 && shown > 0.0 => shown / laid_out,
            _ => 1.0,
        }
    };
    (by("width", shown.width()), by("height", shown.height()))
}

/// Which of the items an element is in, also one of the page in a NativeHost.
fn item_around(items: &[Item], element: &Element) -> Option<usize> {
    let above = std::iter::successors(Some(element.clone()), element_around);
    let mut found = above.filter_map(|element| {
        let mut items = items.iter();
        items.position(|item| *item.element.unchecked_ref::<Element>() == element)
    });
    found.next()
}
