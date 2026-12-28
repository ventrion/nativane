//! A column of a Table, whose element is its header.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use nativane_core::{
    BackendError, COLUMN_WIDTH, EnumValue, NodeId, PropertyId, SortOrder, TextAlign, Value,
};
use wasm_bindgen::JsCast;
use web_sys::{Document, Event, HtmlElement, MouseEvent, PointerEvent};

use super::{Table, line, set_style};
use crate::backend::{create_element, failed};
use crate::input::{Input, Listener};

/// The least width that the user can drag a column to.
const LEAST_WIDTH: f64 = 24.0;

/// The longest length, in pixels (section 5).
const MAX_WIDTH: f64 = 33_554_432.0;

pub(crate) struct Column {
    pub element: HtmlElement,
    pub text: HtmlElement,
    /// The edge that the user drags.
    grip: HtmlElement,
    width: Cell<f64>,
    grow: Cell<f64>,
    align: Cell<TextAlign>,
    is_visible: Cell<bool>,
    is_clickable: Cell<bool>,
    /// The width that the user has given it.
    dragged: Cell<Option<f64>>,
    table: RefCell<Weak<Table>>,
}

/// The user drags the edge of a column.
pub(super) struct Drag {
    column: Rc<Column>,
    pointer: i32,
    /// Where the pointer was at first, and how wide the column.
    start: f64,
    width: f64,
    /// How many pixels of the page one of the application is, in a page that is
    /// scaled.
    scale: f64,
    has_moved: bool,
}

impl Column {
    pub fn new(
        document: &Document,
        node: NodeId,
        input: &Rc<Input>,
    ) -> Result<(Rc<Column>, Vec<Listener>), BackendError> {
        let element = create_element(document, "div")?;
        element
            .set_attribute("role", "columnheader")
            .map_err(failed)?;
        let text = create_element(document, "span")?;
        let grip = create_element(document, "div")?;
        grip.set_class_name("nv-grip");
        element.append_child(&text).map_err(failed)?;
        element.append_child(&grip).map_err(failed)?;
        let column = Rc::new(Column {
            element,
            text,
            grip,
            width: Cell::new(COLUMN_WIDTH),
            grow: Cell::new(0.0),
            align: Cell::new(TextAlign::Start),
            is_visible: Cell::new(true),
            is_clickable: Cell::new(false),
            dragged: Cell::new(None),
            table: RefCell::default(),
        });
        let listeners = Column::listeners(&column, node, input);
        Ok((column, listeners))
    }

    fn listeners(column: &Rc<Column>, node: NodeId, input: &Rc<Input>) -> Vec<Listener> {
        // What is pressed at the edge is no click on the header, wherever it ends.
        let is_at_edge = Rc::new(Cell::new(false));
        let (this, at_edge) = (Rc::clone(column), Rc::clone(&is_at_edge));
        let press = Listener::new(&column.element, "pointerdown", move |event| {
            let is_edge = event.target().as_ref() == Some(this.grip.as_ref());
            at_edge.set(is_edge);
            let event = event.dyn_ref::<PointerEvent>();
            if let Some(event) = event.filter(|e| is_edge && e.button() == 0 && e.is_primary())
                && let Some(table) = this.table.borrow().upgrade()
            {
                table.start_drag(&this, event);
            }
        });
        let (this, input) = (Rc::clone(column), Rc::clone(input));
        let click = Listener::new(&column.element, "click", move |event| {
            // One without a count comes from a script or a screen reader.
            let is_pointer = event
                .dyn_ref::<MouseEvent>()
                .is_some_and(|e| e.detail() > 0);
            if this.is_clickable.get() && !(is_pointer && is_at_edge.get()) {
                input.click(node);
            }
        });
        let on_grip = |kind, act: fn(&Table, &Rc<Column>, &Event)| {
            let this = Rc::clone(column);
            Listener::new(&column.grip, kind, move |event| {
                let table = this.table.borrow().upgrade();
                if let Some(table) = table {
                    act(&table, &this, &event);
                }
            })
        };
        let drag = on_grip("pointermove", |table, _, event| {
            if let Some(event) = event.dyn_ref() {
                table.drag(event);
            }
        });
        let end: fn(&Table, &Rc<Column>, &Event) = |table, _, _| table.end_drag();
        // Its own width again.
        let reset = on_grip("dblclick", |table, column, _| {
            table.end_drag();
            column.dragged.set(None);
            table.settle();
        });
        [
            press,
            click,
            drag,
            on_grip("pointerup", end),
            on_grip("pointercancel", end),
            on_grip("lostpointercapture", end),
            reset,
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    pub fn is_visible(&self) -> bool {
        self.is_visible.get()
    }

    /// The width that it asks for, and its share of what is left.
    pub(super) fn wanted(&self) -> (f64, f64) {
        match self.dragged.get() {
            Some(width) => (width, 0.0),
            None => (self.width.get(), self.grow.get()),
        }
    }

    /// The same without what the user has done.
    pub(super) fn natural(&self) -> (Option<f64>, f64) {
        (Some(self.width.get()), self.grow.get())
    }

    pub(super) fn align(&self) -> &'static str {
        match self.align.get() {
            TextAlign::Start => "left",
            TextAlign::Center => "center",
            TextAlign::End => "right",
        }
    }

    pub fn set_clickable(&self, is_clickable: bool) {
        self.is_clickable.set(is_clickable);
        let class = if is_clickable {
            "nv-header nv-clickable"
        } else {
            "nv-header"
        };
        self.element.set_class_name(class);
    }

    /// The Table that it is in, if it is in one.
    pub fn table(&self) -> Option<Rc<Table>> {
        self.table.borrow().upgrade()
    }

    pub fn move_to(&self, table: Option<&Rc<Table>>) {
        *self.table.borrow_mut() = table.map(Rc::downgrade).unwrap_or_default();
    }

    /// Takes a property of the node.
    pub fn set(&self, property: PropertyId, value: &Value) -> Result<(), BackendError> {
        match (property, value) {
            (PropertyId::Visible, Value::Bool(is_visible)) => {
                if let Some(table) = self.table() {
                    table.end_drag();
                }
                self.is_visible.set(*is_visible);
            }
            (PropertyId::Text, Value::String(text)) => {
                self.text.set_text_content(Some(&line::as_line(text)));
            }
            (PropertyId::Width, Value::Length(width)) => {
                let width = width.as_px().unwrap_or(COLUMN_WIDTH);
                self.width.set(width.min(MAX_WIDTH));
                self.dragged.set(None);
            }
            (PropertyId::Grow, Value::F64(grow)) => {
                self.grow.set(*grow);
                self.dragged.set(None);
            }
            (PropertyId::TextAlign, Value::Enum(EnumValue::TextAlign(align))) => {
                self.align.set(*align);
                let justify = match align {
                    TextAlign::Start => "flex-start",
                    TextAlign::Center => "center",
                    TextAlign::End => "flex-end",
                };
                set_style(&self.element.style(), "justify-content", justify);
            }
            (PropertyId::Sort, Value::Enum(EnumValue::SortOrder(sort))) => {
                let name = "aria-sort";
                match sort {
                    SortOrder::None => self.element.remove_attribute(name),
                    SortOrder::Ascending => self.element.set_attribute(name, "ascending"),
                    SortOrder::Descending => self.element.set_attribute(name, "descending"),
                }
                .map_err(failed)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn shown_width(&self) -> f64 {
        self.element.get_bounding_client_rect().width()
    }
}

impl Table {
    fn start_drag(&self, column: &Rc<Column>, event: &PointerEvent) {
        // Else the browser would select text, or take the focus from where it is.
        event.prevent_default();
        self.end_drag();
        // Fails only if the pointer has gone.
        if column.grip.set_pointer_capture(event.pointer_id()).is_err() {
            return;
        }
        let width = column.shown_width();
        let scale = width / f64::from(column.element.offset_width().max(1));
        self.state.borrow_mut().user.drag = Some(Drag {
            column: Rc::clone(column),
            pointer: event.pointer_id(),
            start: f64::from(event.client_x()),
            width,
            scale: if (scale - 1.0).abs() < 0.02 || scale <= 0.0 {
                1.0
            } else {
                scale
            },
            has_moved: false,
        });
    }

    /// The columns before the one that is dragged keep the width they have, or the edge
    /// would not be where the pointer is. Those after it share what is left.
    fn drag(&self, event: &PointerEvent) {
        {
            let mut state = self.state.borrow_mut();
            let state = &mut *state;
            let drag = state.user.drag.as_mut();
            let Some(drag) = drag.filter(|drag| drag.pointer == event.pointer_id()) else {
                return;
            };
            let way = f64::from(event.client_x()) - drag.start;
            if !drag.has_moved && way == 0.0 {
                return;
            }
            if !drag.has_moved {
                drag.has_moved = true;
                let before = state.columns.iter();
                for column in before.take_while(|column| !Rc::ptr_eq(column, &drag.column)) {
                    if column.is_visible() {
                        column.dragged.set(Some(column.shown_width() / drag.scale));
                    }
                }
            }
            let width = ((drag.width + way) / drag.scale).max(LEAST_WIDTH);
            drag.column.dragged.set(Some(width));
        }
        self.settle();
    }

    /// Ends a drag, if there is one, with the width as it is.
    pub fn end_drag(&self) {
        let drag = self.state.borrow_mut().user.drag.take();
        if let Some(drag) = drag {
            // Fails if the browser has taken the pointer away itself.
            let _ = drag.column.grip.release_pointer_capture(drag.pointer);
        }
    }
}
