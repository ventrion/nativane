//! The control of a Table: a `role="grid"` of our own, as HTML has nothing like it.
//!
//! The element of the grid scrolls, and in it is a box as high as all rows. Of the rows
//! only those in view and some around them are elements, one after the other in the
//! *slice*, which has its place in the box by the empty element before it. While the
//! user scrolls, those that are left behind get other rows. The slice is `sticky`, so
//! that it stops at its edge where a browser has scrolled further than the rows have
//! followed: then the user sees rows that are late, and never an empty place.
//!
//! How it is scrolled, also with more rows than a browser has room for, is in
//! [`Scroll`].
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

use crate::backend::{create_element, failed, has_box};
use crate::input::{Input, Listener};
use crate::scroll::Scroll;
pub(crate) use column::Column;
use line::Line;

/// How high the header is, and each row. The style sheet has the same numbers.
const HEADER: f64 = 28.0;
const ROW: f64 = 28.0;

/// How many rows a Table is high by nature.
const NATURAL_ROWS: usize = 10;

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
    scroll: Scroll,
    /// How far the rows were scrolled sideways before a batch of the core.
    left: i32,
    /// The rows in view that were told last.
    told: Option<Range<usize>>,
    is_multiple: bool,
    is_disabled: bool,
    user: user::User,
}

impl State {
    /// The rows in view, also those that are partly.
    fn in_view(&self) -> Range<usize> {
        self.scroll.in_view()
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
            state: RefCell::new(State {
                scroll: Scroll {
                    row: ROW,
                    ..Scroll::default()
                },
                ..State::default()
            }),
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
            state.scroll.count = rows.count;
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
        let (count, height) = {
            let state = self.state.borrow();
            (state.rows.count, state.scroll.height())
        };
        set_style(&self.body.style(), "height", &format!("{height}px"));
        let _ = self
            .grid
            .set_attribute("aria-rowcount", &(count + 1).to_string());
        // Not of one that is not shown: it has no size, and what it had is what says
        // how far the user was.
        if has_box(&self.grid) {
            self.measure();
        }
        self.place();
        self.render();
        self.tell();
    }

    /// The browser has given it another size, or shows it again.
    fn resized(&self) {
        if !has_box(&self.grid) {
            return;
        }
        self.state.borrow_mut().scroll.absorb_kept(&self.grid);
        self.measure();
        self.place();
        self.render();
        self.tell();
    }

    /// Notes how far the user has scrolled before it may be moved or hidden.
    pub fn keep(&self) {
        if has_box(&self.grid) {
            self.absorb();
            self.state.borrow_mut().left = self.grid.scroll_left();
        }
    }

    /// Takes the position up that a browser forgets of what was hidden or moved.
    pub fn restore(&self) {
        if has_box(&self.grid) {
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
        let sideways = self.grid.scroll_width() > self.grid.client_width();
        let mut state = self.state.borrow_mut();
        state.scroll.measure(&self.grid, HEADER);
        let is_scrolling = state.scroll.most() > 0.0;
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
    fn absorb(&self) {
        self.state.borrow_mut().scroll.absorb(&self.grid);
    }

    /// Has the browser scroll to where the view is.
    fn place(&self) {
        self.state.borrow_mut().scroll.place(&self.grid);
    }

    fn scrolled(&self) {
        self.absorb();
        let has_room = {
            let state = self.state.borrow();
            state.scroll.has_room(&state.slice())
        };
        if !has_room {
            self.place();
        }
        self.render();
        self.tell();
    }

    fn stopped(&self) {
        self.absorb();
        if self.state.borrow().scroll.is_scaled() {
            self.place();
            self.render();
        }
    }

    /// Brings a row into view, no further than needed.
    pub fn scroll_to(&self, row: usize) {
        self.absorb();
        self.state.borrow_mut().scroll.show(row);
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
            if !has_box(&self.grid)
                || state.scroll.view <= 0.0
                || state.told.as_ref() == Some(&view)
            {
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
        let before = state.scroll.before(slice.start);
        set_style(&self.before.style(), "height", &format!("{before}px"));
        // It stops where its last row is the last one in view, or its first the first.
        let beyond = (slice.len() as f64 * ROW - state.scroll.view).max(0.0);
        let style = self.slice.style();
        set_style(&style, "top", &format!("{}px", HEADER - beyond));
        set_style(&style, "bottom", &format!("{}px", -beyond));
        if let Some(line) = &state.apart {
            let top = before + line.place as f64 * ROW - start;
            let top = top.clamp(0.0, (state.scroll.reach + state.scroll.view - ROW).max(0.0));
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

pub(crate) fn set_style(style: &CssStyleDeclaration, name: &str, value: &str) {
    // Fails only for a declaration that cannot be written.
    let _ = style.set_property(name, value);
}
