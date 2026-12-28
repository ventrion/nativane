//! The control of a Table: a `role="grid"` of our own, as HTML has nothing like it.
//!
//! The element of the grid scrolls, and in it is a box as high as all rows. Of the rows
//! only those in view and some around them are elements, one after the other in the
//! *slice*, which has its place in the box by the empty element before it. While the
//! user scrolls, those that are left behind get other rows. The slice is `sticky`, so
//! that it stops at its edge where a browser has scrolled further than the rows have
//! followed: then the user sees rows that are late, and never an empty place.
//!
//! A browser does not let an element be as high as very many rows. Then the box is as
//! high as it can be, and the position of the bar stands for one among all rows
//! ([`Table::absorb`]).
//!
//! The focus stays on the grid, and `aria-activedescendant` names the row that the keys
//! go on from. The element of that row is never used for another one while it does.

mod column;
mod line;
mod user;

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use nativane_core::{BackendError, NodeId, TableRows, column_widths};
use web_sys::{CssStyleDeclaration, Document, HtmlElement};

use crate::backend::{create_element, failed, is_shown};
use crate::input::{Input, Listener};
pub(crate) use column::Column;
use line::Line;

/// How high the header is, and each row. The style sheet has the same numbers.
const HEADER: f64 = 28.0;
const ROW: f64 = 28.0;

/// How many rows a Table is high by nature.
const NATURAL_ROWS: usize = 10;

/// The largest height of the box of all rows. Browsers go up to 17 million pixels or
/// twice that, but those are pixels of the screen, of which a page that is zoomed in
/// has several for each of its own; and up to here a position is exact.
const MAX_HEIGHT: f64 = 8_000_000.0;

/// The least number of rows above and below those in view that are elements, too.
const MIN_MARGIN: usize = 10;

pub(crate) struct Table {
    node: NodeId,
    input: Rc<Input>,
    document: Document,
    /// What the user operates, and what scrolls.
    pub grid: HtmlElement,
    /// The row with the headers, which are the elements of the TableColumns.
    pub headers: HtmlElement,
    /// As high as all rows.
    body: HtmlElement,
    /// What is above the slice.
    before: HtmlElement,
    slice: HtmlElement,
    /// Whether something has changed since it was laid out last.
    is_stale: Cell<bool>,
    state: RefCell<State>,
}

#[derive(Default)]
struct State {
    rows: TableRows,
    /// In their order, invisible ones too.
    columns: Vec<Rc<Column>>,
    /// The slice.
    lines: VecDeque<Line>,
    /// The row that the keys go on from, while it is not in the slice.
    apart: Option<Line>,
    /// How many elements for rows were made, for their ids.
    made: usize,
    /// How far down the rows are scrolled, if each had its room.
    top: f64,
    /// What the browser said of the position when it was looked at last.
    seen: i32,
    /// How far the rows were scrolled sideways before a batch of the core.
    left: i32,
    /// How far the browser can scroll.
    reach: f64,
    /// The height that is there for rows, 0 while nothing is shown.
    view: f64,
    /// The rows in view that were told last.
    told: Option<Range<usize>>,
    is_multiple: bool,
    is_disabled: bool,
    user: user::User,
}

impl State {
    /// How far the rows can be scrolled.
    fn most(&self) -> f64 {
        (self.rows.count as f64 * ROW - self.view).max(0.0)
    }

    /// Whether there are more rows than the browser has room for.
    fn is_scaled(&self) -> bool {
        self.most() - self.reach > 1.0
    }

    /// Where there is no room for all rows: how far from either end the bar moves by as
    /// much as the rows. So the rows above the view have their place there, too.
    fn edge(&self) -> f64 {
        (4.0 * self.view + 40.0 * ROW).min(self.reach / 4.0)
    }

    /// Where the browser is to be for the view.
    fn position(&self) -> f64 {
        let (top, most, edge) = (self.top, self.most(), self.edge());
        if !self.is_scaled() || top <= edge {
            top
        } else if most - top <= edge {
            self.reach - (most - top)
        } else {
            let part = (top - edge) / (most - 2.0 * edge);
            edge + part * (self.reach - 2.0 * edge)
        }
    }

    /// Where the view is for a position of the browser.
    fn top_at(&self, position: f64) -> f64 {
        let (most, edge) = (self.most(), self.edge());
        let left = self.reach - position;
        if position <= edge {
            position
        } else if left <= edge {
            most - left
        } else {
            let part = (position - edge) / (self.reach - 2.0 * edge);
            edge + part * (most - 2.0 * edge)
        }
    }

    /// How far down in the box this row is, so that the first one in view is where the
    /// browser is.
    fn before(&self, row: usize) -> f64 {
        let start = row as f64 * ROW;
        if self.is_scaled() {
            f64::from(self.seen) - self.top + start
        } else {
            start
        }
    }

    /// Whether all rows that are to be elements are in the box.
    fn has_room(&self) -> bool {
        let slice = self.slice();
        self.before(slice.start) >= 0.0 && self.before(slice.end) <= self.reach + self.view + 1.0
    }

    /// The rows in view, also those that are partly.
    fn in_view(&self) -> Range<usize> {
        if self.view <= 0.0 {
            return 0..0;
        }
        // What a browser rounds is no row.
        let first = ((self.top + 1.0) / ROW).floor() as usize;
        let end = ((self.top + self.view - 1.0) / ROW).ceil() as usize;
        let end = end.min(self.rows.count);
        first.min(end)..end
    }

    /// The rows that are to be elements: those that are, as long as they reach far
    /// enough beyond the view.
    fn slice(&self) -> Range<usize> {
        let count = self.rows.count;
        let view = self.in_view();
        let margin = (view.len() / 2).max(MIN_MARGIN);
        let around = |margin: usize| {
            view.start.saturating_sub(margin)..view.end.saturating_add(margin).min(count)
        };
        let least = around(margin / 2);
        if let (Some(first), Some(last)) = (self.lines.front(), self.lines.back())
            && first.place <= least.start
            && last.place + 1 >= least.end
            && last.place < count
            && self.lines.len() <= view.len() + 3 * margin
        {
            return first.place..last.place + 1;
        }
        around(margin)
    }
}

impl Table {
    /// With the element that the node has in the layout, and the listeners.
    pub fn new(
        document: &Document,
        node: NodeId,
        input: &Rc<Input>,
    ) -> Result<(Rc<Table>, HtmlElement, Vec<Listener>), BackendError> {
        let part = |class: &str, role: &str| {
            let element = create_element(document, "div")?;
            element.set_class_name(class);
            if !role.is_empty() {
                element.set_attribute("role", role).map_err(failed)?;
            }
            Ok::<_, BackendError>(element)
        };
        let element = part("nv-table", "")?;
        let grid = part("nv-grid", "grid")?;
        let headers = part("nv-headers", "row")?;
        let body = part("nv-rows", "rowgroup")?;
        let before = part("", "")?;
        let slice = part("nv-slice", "")?;
        for (name, value) in [("tabindex", "0"), ("aria-readonly", "true")] {
            grid.set_attribute(name, value).map_err(failed)?;
        }
        headers
            .set_attribute("aria-rowindex", "1")
            .map_err(failed)?;
        element.append_child(&grid).map_err(failed)?;
        grid.append_child(&headers).map_err(failed)?;
        grid.append_child(&body).map_err(failed)?;
        body.append_child(&before).map_err(failed)?;
        body.append_child(&slice).map_err(failed)?;
        let table = Rc::new(Table {
            node,
            input: Rc::clone(input),
            document: document.clone(),
            grid,
            headers,
            body,
            before,
            slice,
            is_stale: Cell::new(true),
            state: RefCell::default(),
        });
        let listeners = Table::listeners(&table);
        Ok((table, element, listeners))
    }

    // ---------------------------------------------------- what is to be shown -----

    /// Marks it as changed, and says whether it was not.
    pub fn touch(&self) -> bool {
        !self.is_stale.replace(true)
    }

    /// Shows these rows, or says that it has to be laid out for them.
    pub fn set_rows(&self, rows: TableRows) -> bool {
        let is_longer = rows.count != self.state.borrow().rows.count;
        if is_longer {
            // Before there are others, as the position is one among those so far.
            self.absorb();
        }
        {
            let mut state = self.state.borrow_mut();
            let state = &mut *state;
            state.user.rows_changed(&state.rows, &rows);
            // Texts of a row that the Table holds no longer are kept only as long as
            // the rows that it holds are what they were.
            if is_other(&state.rows, &rows) {
                let lines = state.lines.iter_mut().chain(&mut state.apart);
                for line in lines.filter(|line| rows.get(line.place).is_none()) {
                    line.forget();
                }
            }
            state.rows = rows;
        }
        if !is_longer {
            self.render();
        }
        is_longer
    }

    pub fn set_columns(&self, columns: Vec<Rc<Column>>) {
        self.end_drag();
        self.state.borrow_mut().columns = columns;
    }

    pub fn set_multiple(&self, is_multiple: bool) -> Result<(), BackendError> {
        self.state.borrow_mut().is_multiple = is_multiple;
        let name = "aria-multiselectable";
        if is_multiple {
            self.grid.set_attribute(name, "true").map_err(failed)
        } else {
            self.grid.remove_attribute(name).map_err(failed)
        }
    }

    pub fn set_enabled(&self, is_enabled: bool) {
        self.state.borrow_mut().is_disabled = !is_enabled;
        // These fail only for names that are none.
        let _ = if is_enabled {
            let _ = self.grid.set_attribute("tabindex", "0");
            self.grid.remove_attribute("aria-disabled")
        } else {
            self.end_drag();
            // Does nothing without the focus.
            let _ = self.grid.blur();
            // Without one, a browser would go to it with Tab, as it scrolls.
            let _ = self.grid.set_attribute("tabindex", "-1");
            self.grid.set_attribute("aria-disabled", "true")
        };
    }

    // ---------------------------------------------------------------- layout -----

    /// Shows all that has changed, and tells which rows are in view.
    pub fn settle(&self) {
        self.is_stale.set(false);
        self.absorb();
        self.show_columns();
        let count = self.state.borrow().rows.count;
        let height = (count as f64 * ROW).min(MAX_HEIGHT);
        set_style(&self.body.style(), "height", &format!("{height}px"));
        let _ = self
            .grid
            .set_attribute("aria-rowcount", &(count + 1).to_string());
        self.measure();
        self.place();
        self.render();
        self.tell();
    }

    /// The browser has given it another size, or shows it again.
    fn resized(&self) {
        self.absorb();
        self.measure();
        self.place();
        self.render();
        self.tell();
    }

    /// Notes how far the user has scrolled before it may be moved or hidden.
    pub fn keep(&self) {
        if is_shown(&self.grid) {
            self.absorb();
            self.state.borrow_mut().left = self.grid.scroll_left();
        }
    }

    /// Takes the position up that a browser forgets of what was hidden or moved.
    pub fn restore(&self) {
        if is_shown(&self.grid) {
            self.measure();
            self.place();
            self.render();
            let left = self.state.borrow().left;
            if self.grid.scroll_left() != left {
                self.grid.set_scroll_left(left);
            }
        }
    }

    /// Reads the size, which has the browser lay out.
    fn measure(&self) {
        let (width, height) = (self.grid.client_width(), self.grid.client_height());
        let sideways = self.grid.scroll_width() > width;
        let mut state = self.state.borrow_mut();
        state.view = (f64::from(height) - HEADER).max(0.0);
        state.reach = f64::from((self.grid.scroll_height() - height).max(0));
        let is_scrolling = state.most() > 0.0;
        // At its end the wheel is not for what is around it, but where there is
        // nothing to scroll at all.
        let style = self.grid.style();
        for (name, is_scrolling) in [
            ("overscroll-behavior-x", sideways),
            ("overscroll-behavior-y", is_scrolling),
        ] {
            let value = if is_scrolling { "contain" } else { "auto" };
            set_style(&style, name, value);
        }
    }

    /// The columns share the width by the rule of the core, which is that of flexbox:
    /// each has its own width and a part of what is left. The cells take their part
    /// from the grid, by the place of their column.
    fn show_columns(&self) {
        let state = self.state.borrow();
        let style = self.grid.style();
        let shown = || state.columns.iter().filter(|column| column.is_visible());
        let most = shown().fold(0.0, |most: f64, column| most.max(column.wanted().1));
        let mut all = 0.0;
        for (place, column) in state.columns.iter().enumerate() {
            let (width, grow) = column.wanted();
            // Together at least 1, or not all would be given away.
            let grow = if most > 0.0 { grow / most } else { 0.0 };
            let display = if column.is_visible() { "block" } else { "none" };
            all += if column.is_visible() { width } else { 0.0 };
            set_style(
                &style,
                &format!("--nv-flex-{place}"),
                &format!("{grow} 0 {width}px"),
            );
            set_style(&style, &format!("--nv-align-{place}"), column.align());
            set_style(&style, &format!("--nv-display-{place}"), display);
            let flex = format!("var(--nv-flex-{place})");
            set_style(&column.element.style(), "flex", &flex);
        }
        set_style(&style, "--nv-width", &format!("{all}px"));
        let natural: Vec<_> = shown().map(|column| column.natural()).collect();
        let natural: f64 = column_widths(&natural, 0.0).iter().sum();
        let height = HEADER + NATURAL_ROWS as f64 * ROW;
        // A bar that takes room comes on top, in the browser.
        let size = format!("{natural}px {height}px");
        set_style(&style, "contain-intrinsic-size", &size);
        let _ = self
            .grid
            .set_attribute("aria-colcount", &shown().count().to_string());
    }

    // -------------------------------------------------------------- position -----

    /// Takes over how far the user has scrolled.
    ///
    /// Where the browser has no room for all rows, a small step is one of the wheel or
    /// a finger, and moves the rows by as much. A large one is the bar, which at its
    /// smallest moves by many times what is in view: its place in its way is that of
    /// the view among all rows. After steps the bar is not where it belongs, which
    /// [`place`](Self::place) repairs once the user has stopped.
    fn absorb(&self) {
        let seen = self.grid.scroll_top();
        let mut state = self.state.borrow_mut();
        // A browser puts what it does not show to the start.
        if state.view <= 0.0 || seen == state.seen || self.grid.client_height() == 0 {
            return;
        }
        let step = f64::from(seen) - f64::from(state.seen);
        state.seen = seen;
        let most = state.most();
        state.top = if !state.is_scaled() {
            // Not held to what was there when the size was looked at last: the browser
            // may know a new one already, and place() holds it to that one.
            f64::from(seen)
        } else if step.abs() < state.reach / state.view / 4.0 {
            (state.top + step).clamp(0.0, most)
        } else {
            state.top_at(f64::from(seen))
        };
    }

    /// Has the browser scroll to where the view is.
    fn place(&self) {
        let mut state = self.state.borrow_mut();
        // One that is hidden keeps its place.
        if state.view <= 0.0 {
            return;
        }
        state.top = state.top.min(state.most());
        let to = state.position();
        // Not for less, as it ends a movement of the browser.
        if (to - f64::from(self.grid.scroll_top())).abs() >= 1.0 {
            self.grid.set_scroll_top(to.round() as i32);
        }
        state.seen = self.grid.scroll_top();
    }

    fn scrolled(&self) {
        self.absorb();
        if !self.state.borrow().has_room() {
            self.place();
        }
        self.render();
        self.tell();
    }

    fn stopped(&self) {
        self.absorb();
        if self.state.borrow().is_scaled() {
            self.place();
            self.render();
        }
    }

    /// Brings a row into view, no further than needed.
    pub fn scroll_to(&self, row: usize) {
        self.absorb();
        {
            let mut state = self.state.borrow_mut();
            let start = row as f64 * ROW;
            let least = (start + ROW - state.view).min(start);
            state.top = state.top.clamp(least.max(0.0), start);
        }
        self.place();
        self.render();
        self.tell();
    }

    /// Tells which rows are in view, if that has changed. Those of a Table that is not
    /// shown stay as they were.
    fn tell(&self) {
        let view = {
            let mut state = self.state.borrow_mut();
            let view = state.in_view();
            if state.view <= 0.0 || state.told.as_ref() == Some(&view) {
                return;
            }
            state.told = Some(view.clone());
            view
        };
        self.input.rows_in_view(self.node, view);
    }

    // ------------------------------------------------------------------ rows -----

    /// Has the elements show the rows that are in view now, and those around them.
    fn render(&self) {
        let mut state = self.state.borrow_mut();
        let state = &mut *state;
        let slice = state.slice();
        let active = state.user.active();
        self.move_lines(state, &slice, active);
        for line in state.lines.iter_mut().chain(&mut state.apart) {
            line.show(&self.document, &state.rows, state.columns.len(), active);
        }
        let start = slice.start as f64 * ROW;
        let before = state.before(slice.start);
        set_style(&self.before.style(), "height", &format!("{before}px"));
        // It stops where its last row is the last one in view, or its first the first.
        let beyond = (slice.len() as f64 * ROW - state.view).max(0.0);
        let style = self.slice.style();
        set_style(&style, "top", &format!("{}px", HEADER - beyond));
        set_style(&style, "bottom", &format!("{}px", -beyond));
        if let Some(line) = &state.apart {
            let top = before + line.place as f64 * ROW - start;
            let top = top.clamp(0.0, (state.reach + state.view - ROW).max(0.0));
            set_style(&line.element.style(), "top", &format!("{top}px"));
        }
        let mut lines = state.lines.iter().chain(&state.apart);
        let active = lines.find(|line| Some(line.place) == active);
        let _ = match active {
            Some(line) => {
                let id = line.element.id();
                self.grid.set_attribute("aria-activedescendant", &id)
            }
            None => self.grid.remove_attribute("aria-activedescendant"),
        };
    }

    /// Makes the lines be those of `slice`, with the elements of those that are not in
    /// it any more. That of the active row stays with it.
    fn move_lines(&self, state: &mut State, slice: &Range<usize>, active: Option<usize>) {
        let outside = active.filter(|place| !slice.contains(place));
        let mut spare = Vec::new();
        let lines = &mut state.lines;
        let is_out = |line: Option<&Line>| line.is_some_and(|line| !slice.contains(&line.place));
        while is_out(lines.front()) {
            spare.extend(lines.pop_front());
        }
        while is_out(lines.back()) {
            spare.extend(lines.pop_back());
        }
        if let Some(line) = state.apart.take_if(|line| Some(line.place) != outside) {
            line.element.set_class_name("nv-line");
            spare.push(line);
        }
        let made = &mut state.made;
        // The one that shows the row already, if there is one.
        let mut take = |place: usize| {
            let same = spare.iter().position(|line| line.place == place);
            let line = match same {
                Some(index) => Some(spare.swap_remove(index)),
                None => {
                    // Not one that shows the active row.
                    let free = spare.iter().rposition(|line| Some(line.place) != active);
                    free.map(|index| spare.swap_remove(index))
                }
            };
            let line = match line {
                Some(line) => Ok(line),
                None => {
                    *made += 1;
                    let id = format!("nv-row-{}-{made}", self.node.to_u64());
                    Line::new(&self.document, &id)
                }
            };
            line.map(|mut line| {
                line.place = place;
                line
            })
        };
        // A browser makes every `div`; without one there would be a row less.
        if let Some(place) = outside
            && state.apart.is_none()
            && let Ok(line) = take(place)
        {
            line.element.set_class_name("nv-line nv-apart");
            // In the order of the rows, in which a screen reader finds them.
            let next = if place < slice.start {
                Some(self.before.clone().into())
            } else {
                self.slice.next_sibling()
            };
            let _ = self.body.insert_before(&line.element, next.as_ref());
            state.apart = Some(line);
        }
        let first = lines.front().map_or(slice.end, |line| line.place);
        for place in (slice.start..first).rev() {
            if let Ok(line) = take(place) {
                let _ = self
                    .slice
                    .insert_before(&line.element, self.slice.first_child().as_ref());
                lines.push_front(line);
            }
        }
        let end = lines.back().map_or(slice.start, |line| line.place + 1);
        for place in end..slice.end {
            if let Ok(line) = take(place) {
                let _ = self.slice.append_child(&line.element);
                lines.push_back(line);
            }
        }
        for line in spare {
            line.element.remove();
        }
    }
}

/// Whether there is another number of records, or a row that is held both times has
/// changed.
fn is_other(old: &TableRows, new: &TableRows) -> bool {
    let mut held = new.first..new.first + new.rows.len();
    old.count != new.count
        || held.any(|place| {
            let both = old.get(place).zip(new.get(place));
            both.is_some_and(|(old, new)| !Arc::ptr_eq(old, new))
        })
}

fn set_style(style: &CssStyleDeclaration, name: &str, value: &str) {
    // Fails only for a declaration that cannot be written.
    let _ = style.set_property(name, value);
}
