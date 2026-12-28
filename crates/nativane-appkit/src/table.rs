//! The Tables: their columns and rows, and what the user does with them.
//!
//! AppKit asks for a text whenever it needs one, and gets what the core has sent. So an
//! op only notes what is new, and once the state is that after the batch, the control is
//! told what has changed.

use std::collections::HashMap;

use nativane_core::{
    ActionError, EnumValue, MeasureRequest, NodeId, PropertyId, Rect, Size, SortOrder, TableRows,
    TextAlign, Value, WidgetKind, column_widths,
};
use objc2::rc::Retained;
use objc2_foundation::{NSPoint, NSRect};

use crate::backend::{Node, Shared};
use crate::controls::Native;
use crate::scale::MAX_SIZE;
use crate::sys::{self, Heading, TableFrame};

type Nodes = HashMap<NodeId, Node>;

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
    /// The width that the user has given it. It holds until the application says
    /// something else about the width.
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
    pub fn set(&mut self, property: PropertyId, value: &Value) {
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
}

impl Shared {
    /// The control of a Table, once there is one.
    pub fn table(&self, node: NodeId) -> Option<Retained<TableFrame>> {
        match self.native(node)? {
            Native::Table(table) => Some(table),
            _ => None,
        }
    }

    /// The visible columns of a Table as they are to be, and what their widths are made
    /// from.
    fn columns(&self, table: NodeId) -> (Vec<Heading>, Vec<(Option<f64>, f64)>) {
        let nodes = self.nodes.borrow();
        let children = nodes.get(&table).map(|entry| entry.children.as_slice());
        let all = children.unwrap_or_default().iter().enumerate();
        let visible = all.filter_map(|(cell, node)| {
            let entry = nodes.get(node).filter(|entry| entry.visible)?;
            let heading = Heading {
                node: *node,
                cell,
                text: entry.text.clone(),
                align: entry.column.align,
                sort: entry.column.sort,
                is_clickable: entry.column.is_clickable,
                label: entry.label.clone(),
                description: entry.description.clone(),
            };
            Some((heading, entry.column.width_and_grow()))
        });
        visible.unzip()
    }

    /// Has the control of each Table follow the state, and tells the core which rows are
    /// in view then.
    pub fn settle_tables(&self) {
        for (node, table) in self.tables() {
            let before = self.writing.replace(Some(node));
            let (headings, _) = self.columns(node);
            table.table().show_columns(headings);
            let news = self.with_node(node, |entry| {
                (entry.table.is_multiple, entry.table.next.take())
            });
            if let Some((is_multiple, next)) = news {
                table.table().setAllowsMultipleSelection(is_multiple);
                if let Some(next) = next {
                    let is_long = |count| count > NATURAL_ROWS;
                    if is_long(table.table().count()) != is_long(next.count)
                        && sys::bar_size(self.main) > 0.0
                    {
                        // Its natural width is another one.
                        self.resized.borrow_mut().insert(node);
                    }
                    table.table().show_rows(next);
                }
            }
            self.settle_widths(node, &table);
            self.writing.set(before);
            table.report();
        }
    }

    fn tables(&self) -> Vec<(NodeId, Retained<TableFrame>)> {
        let nodes = self.nodes.borrow();
        let tables = nodes.iter();
        let tables = tables.filter_map(|(node, entry)| match &entry.control.as_ref()?.native {
            Native::Table(table) => Some((*node, table.clone())),
            _ => None,
        });
        tables.collect()
    }

    /// The user wants bars of the other kind.
    pub fn follow_bars_of_tables(&self) {
        for (_, table) in self.tables() {
            table.follow_style();
        }
        self.settle_tables();
    }

    /// Gives the columns their widths: what is left of the Table, without its bar, is
    /// shared by those that grow.
    fn settle_widths(&self, node: NodeId, table: &TableFrame) {
        let (_, sizes) = self.columns(node);
        let scale = Self::surroundings(&self.nodes.borrow(), node).scale;
        table.settle();
        // Other widths may take a bar away or bring one.
        for _ in 0..3 {
            let width = table.page().width;
            let mut end = 0.0;
            let widths = column_widths(&sizes, width);
            table.table().set_widths(widths.into_iter().map(|width| {
                let start = scale.edge(end);
                end += width;
                (scale.edge(end) - start).clamp(0.0, MAX_SIZE)
            }));
            table.settle();
            #[allow(clippy::float_cmp)]
            if table.page().width == width {
                break;
            }
        }
    }

    // ------------------------------------------------------ the user -----

    /// The user drags the end of a column. Those before it keep the width that they
    /// have, or the end would run away from the mouse, and the others share what is left.
    pub fn widen_column(&self, node: NodeId, column: NodeId, width: f64) {
        let Some(table) = self.table(node) else {
            return;
        };
        let (headings, _) = self.columns(node);
        for (heading, now) in headings.iter().zip(table.table().widths()) {
            let is_last = heading.node == column;
            let width = if is_last { width } else { now };
            self.with_node(heading.node, |entry| entry.column.dragged = Some(width));
            if is_last {
                break;
            }
        }
        self.settle_widths(node, &table);
        table.report();
    }

    /// Gives a column the width back that the application wants.
    pub fn free_column(&self, column: NodeId) {
        let table = self.with_node(column, |entry| {
            entry.column.dragged = None;
            entry.parent
        });
        let table = table.flatten();
        if let Some((node, table)) = table.and_then(|node| Some((node, self.table(node)?))) {
            self.settle_widths(node, &table);
            table.report();
        }
    }

    // ------------------------------------------------ the inspection -----

    /// What a Table takes by nature.
    pub fn table_size(&self, node: NodeId, table: &TableFrame, request: MeasureRequest) -> Size {
        let (_, sizes) = self.columns(node);
        let (header, row) = table.heights();
        // Else a bar that takes room would cover a part of the last column.
        let is_long = table.table().count() > NATURAL_ROWS;
        let bar = if is_long {
            sys::bar_size(self.main)
        } else {
            0.0
        };
        Size {
            width: match request {
                MeasureRequest::MinContent => 0.0,
                _ => column_widths(&sizes, 0.0).iter().sum::<f64>() + bar,
            },
            height: header + NATURAL_ROWS as f64 * row,
        }
    }

    pub fn click_heading(&self, column: NodeId) -> Result<(), ActionError> {
        let table = self.table_of(column).and_then(|table| self.table(table));
        let table = table.ok_or(ActionError::Hidden)?;
        match table.table().press(column) {
            true => Ok(()),
            false => Err(ActionError::Failed("the header does not react".into())),
        }
    }

    /// Scrolls until the header of a column is in view.
    pub fn show_heading(&self, column: NodeId) {
        if let Some(node) = self.table_of(column)
            && let Some(table) = self.table(node)
        {
            table.show_column(column);
            let part = table.heading(column).map(|area| Rect {
                x: area.origin.x,
                y: area.origin.y,
                width: area.size.width,
                height: area.size.height,
            });
            self.show_part(node, part);
        }
    }

    /// The Table that a column is in.
    pub fn table_of(&self, column: NodeId) -> Option<NodeId> {
        self.with_node(column, |entry| {
            let is_column = entry.kind == WidgetKind::TableColumn;
            entry.parent.filter(|_| is_column)
        })?
    }

    /// The control that shows the header of a column.
    pub fn table_around(nodes: &Nodes, column: NodeId) -> Option<&TableFrame> {
        let entry = nodes.get(&column)?;
        let is_column = entry.kind == WidgetKind::TableColumn;
        let table = entry.parent.filter(|_| is_column)?;
        match &nodes.get(&table)?.control.as_ref()?.native {
            Native::Table(table) => Some(table),
            _ => None,
        }
    }
}

/// An area in another one, in what that is in.
pub(crate) fn inside(around: NSRect, area: NSRect) -> NSRect {
    let corner = NSPoint::new(
        around.origin.x + area.origin.x,
        around.origin.y + area.origin.y,
    );
    NSRect::new(corner, area.size)
}
