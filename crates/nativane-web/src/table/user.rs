//! What the user does with the rows of a Table: the keys, the pointer and the selection.

use std::ops::Range;
use std::rc::Rc;

use nativane_core::TableRows;
use wasm_bindgen::JsCast;
use web_sys::{
    Element, Event, KeyboardEvent, MouseEvent, ScrollIntoViewOptions, ScrollLogicalPosition,
};

use super::column::Drag;
use super::{ROW, State, Table};
use crate::input::Listener;

#[derive(Default)]
pub(super) struct User {
    /// The row that the keys go on from.
    active: Option<usize>,
    /// Whether the user has gone to it, and not only into the Table.
    has_chosen: bool,
    /// Where a selection with Shift begins, if the user has chosen a row.
    anchor: Option<usize>,
    /// The row that the mouse has pressed last, until another record is there.
    pressed: Option<usize>,
    pub drag: Option<Drag>,
}

impl User {
    pub fn active(&self) -> Option<usize> {
        self.active
    }

    /// There are these rows now instead of `old`. What is kept as a place stays with its
    /// record, as far as that can be told.
    pub fn rows_changed(&mut self, old: &TableRows, new: &TableRows) {
        let is_deselected = |place| old.is_selected(place) && !new.is_selected(place);
        let is_same = |place| is_same_record(old, new, place);
        // Without the record where the user began, Shift begins at what is selected.
        self.anchor = self
            .anchor
            .filter(|&place| !is_deselected(place) && is_same(place) != Some(false));
        self.pressed = self.pressed.filter(|&place| is_same(place) != Some(false));
        // The keys go after a selected record that has moved. Until the user has gone to
        // a row, they begin at what is selected.
        if let Some(place) = self.active
            && (is_deselected(place) && is_same(place) != Some(true)
                || !self.has_chosen && !new.is_selected(place))
            && let Some(first) = new.selected.first()
        {
            self.active = Some(first.start);
        }
        let last = new.count.checked_sub(1);
        let keep = |place: Option<usize>| place.zip(last).map(|(place, last)| place.min(last));
        self.active = keep(self.active);
        self.anchor = keep(self.anchor);
        // In an empty Table the user has not gone anywhere.
        self.has_chosen &= last.is_some();
    }

    fn go_to(&mut self, place: usize) {
        self.active = Some(place);
        self.has_chosen = true;
    }
}

/// Whether one record is at this place before and after. `None` where that cannot be told,
/// as the Table does not hold the row both times.
fn is_same_record(old: &TableRows, new: &TableRows, place: usize) -> Option<bool> {
    fn key(rows: &TableRows, place: usize) -> Option<&str> {
        let key = rows.get(place).map(|row| row.key.as_str());
        key.filter(|key| !key.is_empty())
    }
    Some(key(old, place)? == key(new, place)?)
}

/// The keys that are held while the user chooses a row.
#[derive(Clone, Copy)]
struct Held {
    /// From where the last choice was made.
    shift: bool,
    /// Beside what is selected.
    ctrl: bool,
}

impl State {
    /// The row that the keys begin at: what is selected, or the first in view.
    fn first_row(&self) -> Option<usize> {
        let last = self.rows.count.checked_sub(1)?;
        let selected = self.rows.selected.first().map(|range| range.start);
        let in_view = (self.scroll.top / ROW).ceil() as usize;
        Some(selected.unwrap_or(in_view.min(last)))
    }

    /// The selection after the user has chosen this row.
    fn chosen(&mut self, place: usize, held: Held) -> Vec<Range<usize>> {
        let only = || std::iter::once(place..place + 1).collect();
        let selected = &self.rows.selected;
        if self.is_multiple && held.shift {
            let first = selected.first().map_or(place, |range| range.start);
            let anchor = *self.user.anchor.get_or_insert(first);
            let range = anchor.min(place)..anchor.max(place) + 1;
            return if held.ctrl {
                with(selected, range)
            } else {
                std::iter::once(range).collect()
            };
        }
        self.user.anchor = Some(place);
        match (held.ctrl, self.rows.is_selected(place)) {
            (true, true) if self.is_multiple => without(selected, place),
            (true, true) => Vec::new(),
            (true, false) if self.is_multiple => with(selected, place..place + 1),
            _ => only(),
        }
    }
}

impl Table {
    pub(super) fn listeners(table: &Rc<Table>) -> Vec<Listener> {
        let on = |target: &Element, kind, act: fn(&Table, &Event)| {
            let table = Rc::clone(table);
            Listener::new(target, kind, move |event| act(&table, &event))
        };
        [
            on(&table.grid, "scroll", |table, _| table.scrolled()),
            on(&table.grid, "scrollend", |table, _| table.stopped()),
            on(&table.grid, "focus", |table, _| table.entered()),
            on(&table.grid, "keydown", |table, event| {
                if let Some(key) = event.dyn_ref() {
                    table.key(key);
                }
            }),
            on(&table.body, "mousedown", |table, event| {
                if let Some(event) = event.dyn_ref::<MouseEvent>()
                    && event.button() == 0
                    && let Some(place) = place_of(event)
                {
                    let held = Held {
                        shift: event.shift_key(),
                        ctrl: event.ctrl_key() || event.meta_key(),
                    };
                    table.state.borrow_mut().user.pressed = Some(place);
                    table.choose_row(place, held);
                }
            }),
            on(&table.body, "dblclick", |table, event| {
                if let Some(place) = place_of(event) {
                    // Another record that has come there is not the one to open. The
                    // one that was pressed is selected wherever it is now.
                    let is_pressed = {
                        let state = table.state.borrow();
                        state.user.pressed == Some(place) && !state.rows.is_selected(place)
                    };
                    if is_pressed {
                        let held = Held {
                            shift: false,
                            ctrl: false,
                        };
                        table.choose_row(place, held);
                    }
                    table.input.submit(table.node);
                }
            }),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// Has the control follow its size, until what it returns is dropped.
    pub fn follow_size(table: &Rc<Table>) -> Option<crate::dialog::SizeObserver> {
        let of = Rc::downgrade(table);
        crate::dialog::SizeObserver::new(&table.grid, move || {
            if let Some(table) = of.upgrade() {
                table.resized();
            }
        })
    }

    /// The focus has come.
    fn entered(&self) {
        {
            let mut state = self.state.borrow_mut();
            if !state.user.has_chosen || state.user.active.is_none() {
                state.user.active = state.first_row();
                state.user.has_chosen = false;
            }
        }
        self.render();
    }

    fn key(&self, event: &KeyboardEvent) {
        let ctrl = event.ctrl_key() || event.meta_key();
        let shift = event.shift_key();
        if event.alt_key() || self.state.borrow().is_disabled {
            return;
        }
        let key = event.key();
        if key == "Enter" {
            if !ctrl && !shift {
                // Neither the window of the Table nor a page around the application
                // takes it as well.
                event.prevent_default();
                // A key that is held down submits once.
                if !event.repeat() {
                    self.input.enter(self.node);
                }
            }
            return;
        }
        if ctrl && !shift && key.eq_ignore_ascii_case("a") {
            event.prevent_default();
            let count = {
                let state = self.state.borrow();
                state.rows.count * usize::from(state.is_multiple)
            };
            if count > 0 {
                self.choose(std::iter::once(0..count).collect());
            }
            return;
        }
        let (active, is_new, count, page) = {
            let state = self.state.borrow();
            let active = state.user.active.or_else(|| state.first_row());
            let active = active.unwrap_or(0);
            // A row that the user only came to with the focus is the first to choose.
            let is_new = !state.user.has_chosen && !state.rows.is_selected(active);
            let page = (state.scroll.view / ROW).floor() as usize;
            let page = page.saturating_sub(1).max(1);
            (active, is_new, state.rows.count, page)
        };
        let last = count.saturating_sub(1);
        let to = match key.as_str() {
            " " => active,
            "ArrowUp" | "ArrowDown" if is_new => active,
            "ArrowUp" => active.saturating_sub(1),
            "ArrowDown" => active + 1,
            "PageUp" => active.saturating_sub(page),
            "PageDown" => active + page,
            "Home" => 0,
            "End" => last,
            _ => return,
        };
        // Else the browser scrolls.
        event.prevent_default();
        if count == 0 {
            return;
        }
        let to = to.min(last);
        if key == " " {
            if !event.repeat() {
                self.choose_row(to, Held { shift, ctrl });
            }
        } else if ctrl && !shift {
            self.state.borrow_mut().user.go_to(to);
            self.render();
        } else {
            self.choose_row(to, Held { shift, ctrl });
        }
        self.scroll_to(to);
        self.show_active();
    }

    /// Scrolls what is around the Table until the active row is in view.
    fn show_active(&self) {
        let element = {
            let state = self.state.borrow();
            let mut lines = state.lines.iter();
            let line = lines.find(|line| Some(line.place) == state.user.active);
            line.map(|line| line.element.clone())
        };
        if let Some(element) = element {
            let options = ScrollIntoViewOptions::new();
            options.set_block(ScrollLogicalPosition::Nearest);
            options.set_inline(ScrollLogicalPosition::Nearest);
            element.scroll_into_view_with_scroll_into_view_options(&options);
        }
    }

    fn choose_row(&self, place: usize, held: Held) {
        let selected = {
            let mut state = self.state.borrow_mut();
            if place >= state.rows.count {
                return;
            }
            state.user.go_to(place);
            state.chosen(place, held)
        };
        self.choose(selected);
    }

    /// Selects these rows as the user does.
    pub fn choose(&self, selected: Vec<Range<usize>>) {
        let is_new = {
            let mut state = self.state.borrow_mut();
            let is_new = *state.rows.selected != *selected;
            if is_new {
                state.rows.selected = selected.into();
            }
            is_new
        };
        self.render();
        if is_new {
            let rows = self.state.borrow().rows.selected.clone();
            self.input.select_rows(self.node, rows);
        }
    }
}

/// The place of the row that an event is on.
fn place_of(event: &Event) -> Option<usize> {
    let target = event.target()?.dyn_into::<Element>().ok()?;
    let row = target.closest("[role=row]").ok()??;
    // The header is the first, and they are counted from 1.
    let index: usize = row.get_attribute("aria-rowindex")?.parse().ok()?;
    index.checked_sub(2)
}

/// The ranges and one more, in ascending order and not touching each other.
fn with(ranges: &[Range<usize>], range: Range<usize>) -> Vec<Range<usize>> {
    let start = ranges.partition_point(|other| other.end < range.start);
    let end = ranges.partition_point(|other| other.start <= range.end);
    let mut all = ranges[..start].to_vec();
    let touched = &ranges[start..end];
    let first = touched
        .first()
        .map_or(range.start, |t| t.start.min(range.start));
    let last = touched.last().map_or(range.end, |t| t.end.max(range.end));
    all.push(first..last);
    all.extend_from_slice(&ranges[end..]);
    all
}

/// The ranges without a row that is in one of them.
fn without(ranges: &[Range<usize>], place: usize) -> Vec<Range<usize>> {
    let split = |range: &Range<usize>| {
        if range.contains(&place) {
            [range.start..place, place + 1..range.end]
        } else {
            [range.clone(), 0..0]
        }
    };
    let parts = ranges.iter().flat_map(split);
    parts.filter(|range| !range.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_selection_stays_in_order_and_without_gaps() {
        let ranges = [2..4, 6..8, 10..11];
        assert_eq!(with(&ranges, 4..5), [2..5, 6..8, 10..11]);
        assert_eq!(with(&ranges, 4..6), [2..8, 10..11]);
        let one = |range: Range<usize>| vec![range];
        assert_eq!(with(&ranges, 0..20), one(0..20));
        assert_eq!(with(&ranges, 12..13), [2..4, 6..8, 10..11, 12..13]);
        assert_eq!(with(&[], 3..4), one(3..4));
        assert_eq!(without(&ranges, 7), [2..4, 6..7, 10..11]);
        assert_eq!(without(&ranges, 10), [2..4, 6..8]);
        assert_eq!(without(&one(0..5), 2), [0..2, 3..5]);
    }
}
