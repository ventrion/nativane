//! The Table: its columns, its rows and what the user does with them.
//!
//! The control asks for a text whenever it draws, and gets what the core has sent. So
//! an op only notes what is new, and once the state is that after the batch, the
//! control is told of what has changed, and no more of it is drawn again.

use std::ops::Range;
use std::sync::Arc;

use nativane_core::{
    ActionError, EnumValue, MeasureRequest, NodeId, PropertyId, Size, SortOrder, TableRows,
    TextAlign, Value, WidgetKind, column_widths,
};
use windows::Win32::Foundation::HWND;

use crate::backend::{Node, Shared, Signal, disabled};
use crate::event_loop::FLUSH;
use crate::ranges::mark_rows;
use crate::scale::{MAX_SIZE, Scale};
use crate::sys::{self, Area, HeaderPart, Heading, Message, Notice};

/// How many rows a Table shows by nature.
const NATURAL_ROWS: usize = 10;

/// What only a TableColumn has.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Column {
    width: Option<f64>,
    grow: f64,
    align: TextAlign,
    sort: SortOrder,
    pub is_clickable: bool,
    /// The width that the user has given it, in logical pixels. It holds until the
    /// application says something else about the width.
    dragged: Option<f64>,
}

impl Default for Column {
    fn default() -> Column {
        Column {
            width: None,
            grow: 0.0,
            align: TextAlign::Start,
            sort: SortOrder::None,
            is_clickable: false,
            dragged: None,
        }
    }
}

impl Column {
    pub fn set(&mut self, value: &Value, property: PropertyId) {
        match value {
            Value::Length(width) => self.width = width.as_px(),
            Value::F64(grow) => self.grow = *grow,
            Value::Enum(EnumValue::TextAlign(align)) => self.align = *align,
            Value::Enum(EnumValue::SortOrder(sort)) => self.sort = *sort,
            _ => {}
        }
        if matches!(property, PropertyId::Width | PropertyId::Grow) {
            self.dragged = None;
        }
    }

    /// For [`column_widths`].
    fn width_and_grow(&self) -> (Option<f64>, f64) {
        match self.dragged {
            Some(width) => (Some(width), 0.0),
            None => (self.width, self.grow),
        }
    }
}

/// What only a Table has.
#[derive(Debug, Default)]
pub(crate) struct Table {
    pub is_multiple: bool,
    /// What the core has sent and the control does not have yet.
    pub next: Option<TableRows>,
    /// What the control has. `selected` is what the core knows of.
    rows: TableRows,
    /// The user has selected other rows, and the core does not know yet: what is
    /// selected by all that the control has told.
    untold: Option<Vec<Range<usize>>>,
    /// The columns that the control has.
    shown: Vec<Shown>,
    /// The rows in view that the core was told last.
    reported: Option<Range<usize>>,
}

/// A column that is visible.
#[derive(Clone, Debug, PartialEq)]
struct Shown {
    node: NodeId,
    /// Which of the texts of a row it shows: its place among all columns.
    cell: usize,
    heading: Heading,
    label: String,
    description: String,
}

/// A text in one line.
fn line(text: &str) -> String {
    text.replace(['\r', '\n', '\t'], " ")
}

impl Shared {
    /// The visible columns of a Table as they are to be, and what their widths are made
    /// from.
    fn columns(&self, table: NodeId) -> (Vec<Shown>, Vec<(Option<f64>, f64)>) {
        let nodes = self.nodes.borrow();
        let children = nodes.get(&table).map(|entry| entry.children.as_slice());
        let all = children.unwrap_or_default().iter().enumerate();
        let visible = all.filter_map(|(cell, node)| {
            let entry = nodes.get(node).filter(|entry| entry.visible)?;
            let shown = Shown {
                node: *node,
                cell,
                heading: Heading {
                    text: line(&entry.text),
                    align: entry.column.align,
                    sort: entry.column.sort,
                },
                label: entry.label.clone(),
                description: entry.description.clone(),
            };
            Some((shown, entry.column.width_and_grow()))
        });
        visible.unzip()
    }

    fn with_table<T>(&self, node: NodeId, work: impl FnOnce(&mut Table) -> T) -> Option<T> {
        let mut nodes = self.nodes.borrow_mut();
        nodes.get_mut(&node).map(|entry| work(&mut entry.table))
    }

    // -------------------------------------------------- what is shown -----

    /// Has the control of each Table follow the state, and tells the core which rows
    /// are in view then.
    pub fn settle_tables(&self) {
        let tables: Vec<(NodeId, HWND)> = {
            let nodes = self.nodes.borrow();
            let tables = nodes.iter();
            let tables = tables.filter(|(_, entry)| entry.kind == WidgetKind::Table);
            tables
                .filter_map(|(node, entry)| Some((*node, entry.control.as_ref()?.handle)))
                .collect()
        };
        for (node, list) in tables {
            let is_moved = self.settle_columns(node, list);
            self.settle_rows(node, list, is_moved);
            self.settle_widths(node, list);
            self.report_rows(node);
        }
    }

    /// Returns whether the columns show other cells than before.
    fn settle_columns(&self, node: NodeId, list: HWND) -> bool {
        let (new, _) = self.columns(node);
        let Some(old) = self.with_table(node, |table| table.shown.clone()) else {
            return false;
        };
        if old == new {
            return false;
        }
        // The list view changes neither the order of its columns nor, for the first
        // one, where its texts are.
        let place = |shown: &Shown| (shown.node, shown.heading.align);
        let is_same = old.iter().map(place).eq(new.iter().map(place));
        // New columns have no width until it is settled, which waits for the header
        // to let go of the mouse. What it says while it does is still of the old ones.
        if !is_same && sys::is_heading_dragged(list) {
            sys::release_mouse(list);
        }
        self.with_table(node, |table| table.shown = new.clone());
        if is_same {
            for (place, (old, new)) in old.iter().zip(&new).enumerate() {
                if old.heading != new.heading {
                    sys::set_heading(list, place, &new.heading);
                }
            }
        } else {
            self.clear_names(list, &old);
            let headings: Vec<Heading> = new.iter().map(|shown| shown.heading.clone()).collect();
            sys::quietly(|| sys::set_columns(list, &headings));
        }
        if let Some(header) = sys::header(list) {
            for (place, new) in new.iter().enumerate() {
                let old = old.get(place).filter(|_| is_same);
                let texts = |shown: &Shown| (shown.label.clone(), shown.description.clone());
                let (label, description) = texts(new);
                if old.map(texts).unwrap_or_default() != (label.clone(), description.clone()) {
                    self.names.set_heading(header, place, &label, &description);
                }
            }
        }
        let is_moved = !old
            .iter()
            .map(|old| old.cell)
            .eq(new.iter().map(|new| new.cell));
        if is_moved || !is_same {
            sys::repaint(list);
        }
        is_moved
    }

    /// Windows wants the names back before a control goes.
    pub fn forget_headings(&self, node: &Node) {
        if let Some(control) = &node.control {
            self.clear_names(control.handle, &node.table.shown);
        }
    }

    fn clear_names(&self, list: HWND, shown: &[Shown]) {
        let named = |shown: &&Shown| !shown.label.is_empty() || !shown.description.is_empty();
        if let Some(header) = shown.iter().find(named).and_then(|_| sys::header(list)) {
            for place in 0..shown.len() {
                self.names.set_heading(header, place, "", "");
            }
        }
    }

    /// `is_drawn` says that all rows are drawn again in any case.
    fn settle_rows(&self, node: NodeId, list: HWND, is_drawn: bool) {
        let changed = self.with_table(node, |table| {
            let next = table.next.take()?;
            let is_untold = table.untold.is_some();
            let old = std::mem::replace(&mut table.rows, next.clone());
            if is_untold {
                // What the user has selected stays until the core has heard of it.
                table.rows.selected = Arc::clone(&old.selected);
            }
            Some((old, next, is_untold))
        });
        let is_multiple = self.with_table(node, |table| table.is_multiple);
        let Some((old, new, is_untold)) = changed.flatten() else {
            // Without several rows that are selected, there is nothing else to do.
            sys::set_multiple(list, is_multiple.unwrap_or_default());
            return;
        };
        let count = new.count;
        if (old.count > NATURAL_ROWS) != (count > NATURAL_ROWS) {
            // Its natural width is another one.
            self.resized.borrow_mut().insert(node);
            sys::post(self.hub, FLUSH);
        }
        sys::quietly(|| {
            let is_choosing = !is_untold && old.selected != new.selected;
            if is_choosing && is_multiple == Some(false) {
                // As long as several can be selected, which this may take back.
                sys::select_rows(list, &old.selected, &[]);
            }
            sys::set_multiple(list, is_multiple.unwrap_or_default());
            if old.count != count {
                sys::set_row_count(list, count);
            }
            if is_choosing {
                // Rows that are gone are not selected any more.
                let left = old
                    .selected
                    .iter()
                    .map(|rows| rows.start..rows.end.min(count));
                let left: Vec<_> = left.filter(|rows| !rows.is_empty()).collect();
                let left = if is_multiple == Some(true) {
                    left
                } else {
                    Vec::new()
                };
                sys::select_rows(list, &left, &new.selected);
            }
        });
        if is_drawn {
            return;
        }
        for row in sys::rows_in_view(list) {
            let is_same = match (old.get(row), new.get(row)) {
                (Some(old), Some(new)) => Arc::ptr_eq(old, new),
                (None, None) => true,
                _ => false,
            };
            if !is_same {
                sys::redraw_row(list, row);
            }
        }
    }

    /// Gives the columns their widths: what is left of the control, without its scroll
    /// bar, is shared by those that grow.
    fn settle_widths(&self, node: NodeId, list: HWND) {
        // The edge would run away from the pointer.
        if sys::is_heading_dragged(list) {
            return;
        }
        let Some(dpi) = self.control(node).map(|control| control.dpi) else {
            return;
        };
        let scale = Scale::of(dpi);
        let (_, sizes) = self.columns(node);
        // Other widths may take a scroll bar away or bring one.
        for _ in 0..3 {
            let width = sys::client_size(list).0;
            let mut end = 0.0;
            for (place, width) in column_widths(&sizes, scale.logical(width))
                .iter()
                .enumerate()
            {
                let start = scale.edge(end);
                end += width;
                let width = (scale.edge(end) - start).clamp(0, MAX_SIZE);
                sys::quietly(|| sys::set_column_width(list, place, width));
            }
            if sys::client_size(list).0 == width {
                break;
            }
        }
    }

    /// Tells the core which rows of a Table are in view, if that has changed.
    pub fn report_rows(&self, node: NodeId) {
        let list = {
            let nodes = self.nodes.borrow();
            let control = nodes.get(&node).and_then(|entry| entry.control.as_ref());
            control
                .filter(|control| control.is_visible)
                .map(|control| control.handle)
        };
        let Some(list) = list else {
            return;
        };
        let rows = sys::rows_in_view(list);
        let is_new = self.with_table(node, |table| {
            table.reported.replace(rows.clone()) != Some(rows.clone())
        });
        if is_new == Some(true) {
            self.sink.rows_in_view(node, rows);
        }
    }

    // ------------------------------------------------------ the user -----

    /// What the control of a Table tells the window that it is in, or was made in.
    pub fn table_notified(&self, list: HWND, notice: Notice) -> Option<isize> {
        let node = self.node_of(list)?;
        if self.kind_of(list) != Some(WidgetKind::Table) {
            return None;
        }
        match notice {
            Notice::Text(asked) => {
                let (row, column) = asked.cell();
                let nodes = self.nodes.borrow();
                let table = &nodes.get(&node)?.table;
                let cell = table.shown.get(column).map(|shown| shown.cell);
                let row = table.rows.get(row).zip(cell);
                let text = row.and_then(|(row, cell)| row.cells.get(cell));
                asked.answer(text.map_or("", String::as_str));
            }
            Notice::Selected(rows, is_on) => self.rows_selected(node, rows, is_on),
            Notice::Activated(row) => {
                // It is not if the click before it was one with Ctrl.
                if !sys::is_selected(list, row) {
                    let only = row..row + 1;
                    self.select_as_user(node, list, std::slice::from_ref(&only));
                }
                // A double click alone: what Enter does is for the core to decide.
                if sys::has_selection(list) {
                    self.signal(node, Signal::Submit);
                }
            }
            Notice::Clicked(place) => {
                let column = self.with_table(node, |table| Some(table.shown.get(place)?.node));
                let column = column.flatten()?;
                if self.is_clickable(column) {
                    self.signal(column, Signal::Click);
                }
            }
            Notice::Scrolled => self.report_rows(node),
            Notice::Search => return Some(sys::NOT_FOUND),
            // Where it is dark, Windows has a light ground for one that is disabled,
            // whatever colours it was given.
            Notice::Draw(context, area) if self.theme().is_dark => {
                if !sys::is_enabled(list) {
                    self.theme().erase(context, area);
                }
                return Some(sys::ASK_FOR_ROWS);
            }
            Notice::Draw(..) => return None,
            Notice::DrawRow(colors) => colors.darken(&self.theme()),
        }
        Some(0)
    }

    /// What the control of a Table, or its header, tells or asks itself.
    pub fn handle_in_table(&self, node: NodeId, list: HWND, message: Message) -> Option<isize> {
        match message {
            // While a method runs, this is done at its end.
            Message::Sized if self.busy.get() == 0 => {
                self.settle_widths(node, list);
                self.report_rows(node);
            }
            Message::Sized => {}
            Message::Theme => sys::color_table(list, &self.theme()),
            Message::Widened(place, width) => {
                let dpi = self.control(node)?.dpi;
                let mut nodes = self.nodes.borrow_mut();
                let column = nodes.get(&node)?.table.shown.get(place)?.node;
                nodes.get_mut(&column)?.column.dragged = Some(Scale::of(dpi).logical(width));
            }
            Message::IsClickable(place) => {
                let column = self.with_table(node, |table| Some(table.shown.get(place)?.node));
                return Some(self.is_clickable(column.flatten()?).into());
            }
            Message::KeepsRows => {
                let has_menu = self.sink.context_menu_at(node).is_some();
                return Some(has_menu.into());
            }
            Message::DrawHeader(context, area, part) => {
                let theme = self.theme();
                if !theme.is_dark {
                    return None;
                }
                match part {
                    HeaderPart::Start => return Some(sys::ASK_FOR_HEADINGS),
                    HeaderPart::Rest => sys::draw_behind_headings(context, area, &theme),
                    HeaderPart::Heading(place, state) => {
                        let dpi = self.control(node)?.dpi;
                        let heading =
                            self.with_table(node, |t| Some(t.shown.get(place)?.heading.clone()));
                        let (heading, fonts) = (heading.flatten()?, self.fonts(dpi));
                        let font = &fonts.font;
                        sys::draw_heading(context, area, &heading, state, font, &theme, dpi);
                    }
                }
                return Some(sys::DRAWN);
            }
            _ => return self.handle_in_window(node, list, message),
        }
        Some(0)
    }

    fn is_clickable(&self, column: NodeId) -> bool {
        let nodes = self.nodes.borrow();
        nodes
            .get(&column)
            .is_some_and(|entry| entry.column.is_clickable)
    }

    /// The control tells of each step to another selection, first of what is not
    /// selected any more. So the core hears of it when the user has done what they do,
    /// at the latest with the next turn.
    fn rows_selected(&self, node: NodeId, rows: Option<Range<usize>>, is_on: bool) {
        let is_first = self.with_table(node, |table| {
            let is_first = table.untold.is_none();
            let known = &table.rows.selected;
            let marked = table.untold.get_or_insert_with(|| known.to_vec());
            if rows.is_none() {
                marked.clear();
            }
            mark_rows(marked, &rows.unwrap_or(0..table.rows.count), is_on);
            is_first
        });
        if is_first != Some(true) {
            return;
        }
        self.held.borrow_mut().push((node, Signal::Change));
        if self.busy.get() == 0 {
            self.requests.ask();
        }
    }

    /// The rows that the user has selected, if they are others than the core knows of.
    pub fn take_selection(&self, node: NodeId, list: HWND) -> Option<Arc<[Range<usize>]>> {
        let marked = self.with_table(node, |table| table.untold.take())??;
        let selected = sys::selected_rows(list, &marked);
        self.with_table(node, |table| {
            if *table.rows.selected == *selected {
                return None;
            }
            let selected: Arc<[Range<usize>]> = selected.into();
            table.rows.selected = Arc::clone(&selected);
            Some(selected)
        })?
    }

    /// Selects these rows and no other, which the control tells like any choice.
    pub fn select_as_user(&self, node: NodeId, list: HWND, rows: &[Range<usize>]) {
        let known = self.with_table(node, |table| match &table.untold {
            Some(marked) => marked.clone(),
            None => table.rows.selected.to_vec(),
        });
        let selected = sys::selected_rows(list, &known.unwrap_or_default());
        sys::select_rows(list, &selected, rows);
    }

    // ------------------------------------------------ the inspection -----

    /// The Table of a visible column, and its place in that.
    fn heading(&self, column: NodeId) -> Option<(NodeId, usize)> {
        let nodes = self.nodes.borrow();
        let table = nodes.get(&column)?.parent?;
        let shown = &nodes.get(&table)?.table.shown;
        let place = shown.iter().position(|shown| shown.node == column)?;
        Some((table, place))
    }

    pub fn click_heading(&self, column: NodeId) -> Result<(), ActionError> {
        let (table, place) = self.heading(column).ok_or(ActionError::Hidden)?;
        let list = self.control(table).ok_or(ActionError::Hidden)?.handle;
        if !sys::is_enabled(list) {
            return Err(disabled());
        }
        sys::click_heading(list, place);
        Ok(())
    }

    /// See [`Shared::places`].
    pub fn heading_place(&self, column: NodeId) -> Option<(Area, Area)> {
        let (table, place) = self.heading(column)?;
        let (around, _) = self.places(table)?;
        let area = sys::heading_area(self.control(table)?.handle, place)?;
        let area = Area {
            x: around.x + area.x,
            y: around.y + area.y,
            ..area
        };
        Some((area, around))
    }

    /// What a heading needs to show its text.
    pub fn heading_size(&self, column: NodeId, dpi: u32) -> Size {
        let nodes = self.nodes.borrow();
        let text = nodes.get(&column).map(|entry| line(&entry.text));
        let (width, height) =
            sys::text_size(&self.fonts(dpi).font, &text.unwrap_or_default(), None);
        let scale = Scale::of(dpi);
        Size {
            width: scale.logical(width) + 2.0 * sys::HEADING_MARGIN,
            height: scale.logical(height),
        }
    }

    /// What a Table takes by nature.
    pub fn table_size(&self, node: NodeId, list: HWND, dpi: u32, request: MeasureRequest) -> Size {
        let (_, sizes) = self.columns(node);
        let (header, row) = sys::table_heights(list);
        let count = self.with_table(node, |table| table.rows.count);
        let scale = Scale::of(dpi);
        // Else the bar would cover a part of the last column, and one for that a row.
        let bar = if count.unwrap_or_default() > NATURAL_ROWS {
            scale.logical(sys::bar_sizes(dpi).0)
        } else {
            0.0
        };
        Size {
            width: match request {
                MeasureRequest::MinContent => 0.0,
                _ => column_widths(&sizes, 0.0).iter().sum::<f64>() + bar,
            },
            height: scale.logical(header + NATURAL_ROWS as i32 * row),
        }
    }
}
