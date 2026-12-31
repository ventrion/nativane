//! What is the same on every platform: which part is chosen, and who hears of what. The
//! widget is in the module `view`.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::ffi::c_void;
use std::rc::Rc;

use crate::library::{self, CanvasShape, Error, Part, ShapeColor};
use crate::view::{View, Widget};

/// An instance. When it is dropped, the widget loses what it calls, so nobody is called any
/// more.
pub struct Canvas(pub(crate) Rc<Drawing>);

pub(crate) struct Drawing {
    pub(crate) view: View,
    /// The name of the chosen part, or one that no part has.
    value: RefCell<String>,
    /// Those of the drawing, also those that cannot be chosen, of which the inspection tells
    /// the developer.
    parts: RefCell<Vec<Part>>,
    change: Event<Box<dyn Fn(String)>>,
    frame: Event<Box<dyn Fn()>>,
    /// Whether something has changed since the last drawing.
    is_outdated: Cell<bool>,
}

/// Who is told, and whether something waits to be told.
struct Event<F> {
    tell: RefCell<Option<F>>,
    waits: Cell<bool>,
}

impl<F> Default for Event<F> {
    fn default() -> Event<F> {
        Event {
            tell: RefCell::default(),
            waits: Cell::default(),
        }
    }
}

impl<F> Event<F> {
    /// Tells what waits, if anything does and there is somebody to tell.
    fn tell(&self, how: impl FnOnce(&F)) {
        if let Some(tell) = &*self.tell.borrow()
            && self.waits.take()
        {
            how(tell);
        }
    }
}

/// What the widget calls.
impl Drawing {
    /// The user has chosen the part of this name.
    pub(crate) fn choose(&self, name: &str) {
        if *self.value.borrow() == name {
            return;
        }
        name.clone_into(&mut self.value.borrow_mut());
        self.show_value();
        self.change.waits.set(true);
        self.set_outdated();
        self.wake();
    }

    /// The size or something else that the drawing depends on is another one.
    pub(crate) fn set_outdated(&self) {
        self.is_outdated.set(true);
        self.frame.waits.set(true);
    }

    /// The time has come that `animate` has asked for.
    pub(crate) fn set_due(&self) {
        self.frame.waits.set(true);
    }

    /// Tells what waits. Never within a function that sets something.
    pub(crate) fn wake(&self) {
        let value = || self.value.borrow().clone();
        self.change.tell(|tell| tell(value()));
        self.frame.tell(|tell| tell());
    }

    fn show_value(&self) {
        // A copy, as nothing is borrowed while a platform works.
        let value = self.value.borrow().clone();
        self.view.choose(&value);
    }

    /// Has [`wake`](Self::wake) run from the loop.
    fn wake_later(&self) {
        if !self.view.later() {
            // Without a screen there is no loop either.
            self.wake();
        }
    }
}

/// The parts that can be chosen: those with a name that no part before them has.
fn choosable(parts: &[Part]) -> Vec<Part> {
    let mut names = HashSet::new();
    let mut is_new = |name: &str| !name.is_empty() && names.insert(name.to_owned());
    let mut all = parts.to_vec();
    all.retain(|part| is_new(&part.name));
    all
}

/// Refuses what only this library can: a role that there is not, and a font below 0.
fn check(shapes: &[CanvasShape]) -> Result<(), Error> {
    for (at, shape) in shapes.iter().enumerate() {
        let (CanvasShape::Rect { color, .. }
        | CanvasShape::RoundRect { color, .. }
        | CanvasShape::Circle { color, .. }
        | CanvasShape::Polyline { color, .. }
        | CanvasShape::Polygon { color, .. }
        | CanvasShape::Text { color, .. }) = shape
        else {
            continue;
        };
        let count = at + 1;
        for one in color {
            if let ShapeColor::Role(role) = one
                && !(1..=5).contains(role)
            {
                let why = format!("shape {count} of the drawing: there is no colour -{role}");
                return Err(Error::Value(why));
            }
        }
        if let CanvasShape::Text { size, .. } = shape {
            check_font(*size)
                .map_err(|why| Error::Value(format!("shape {count} of the drawing: {why}")))?;
        }
    }
    Ok(())
}

fn check_font(size: f64) -> Result<(), Error> {
    match size.is_finite() && size >= 0.0 {
        true => Ok(()),
        false => Err(Error::Value(format!("a font cannot have the size {size}"))),
    }
}

impl library::Canvas for Canvas {
    type Widget = Widget;

    fn new() -> Result<Canvas, Error> {
        let drawing = Rc::new(Drawing {
            view: View::new()?,
            value: RefCell::default(),
            parts: RefCell::default(),
            change: Event::default(),
            frame: Event::default(),
            is_outdated: Cell::new(true),
        });
        drawing.view.connect(Rc::downgrade(&drawing));
        Ok(Canvas(drawing))
    }

    fn widget(&self) -> Widget {
        self.0.view.widget()
    }

    fn widget_address(&self) -> *mut c_void {
        self.0.view.address()
    }

    fn set_value(&self, value: &str) -> Result<(), Error> {
        let own = &self.0;
        // Nobody hears later of what was there before.
        own.change.waits.set(false);
        if *own.value.borrow() != value {
            value.clone_into(&mut own.value.borrow_mut());
            own.show_value();
            own.set_outdated();
            own.wake_later();
        }
        Ok(())
    }

    fn on_change(&self, tell: Box<dyn Fn(String)>) -> Result<(), Error> {
        self.0.change.tell.replace(Some(tell));
        if self.0.change.waits.get() {
            self.0.view.later();
        }
        Ok(())
    }

    fn on_frame(&self, tell: Box<dyn Fn()>) -> Result<(), Error> {
        self.0.frame.tell.replace(Some(tell));
        if self.0.frame.waits.get() {
            self.0.view.later();
        }
        Ok(())
    }

    fn view(&self) -> Result<(f64, f64, f64, bool, bool), Error> {
        let view = &self.0.view;
        let [width, height] = view.size();
        let is_outdated = self.0.is_outdated.get();
        Ok((width, height, view.time(), view.is_animated(), is_outdated))
    }

    fn is_chosen(&self, name: &str) -> Result<bool, Error> {
        Ok(!name.is_empty() && *self.0.value.borrow() == name)
    }

    fn animate(&self) -> Result<(), Error> {
        self.0.view.animate();
        Ok(())
    }

    fn measure(&self, text: &str, size: f64) -> Result<(f64, f64), Error> {
        check_font(size)?;
        let [width, height] = self.0.view.measure(text, size);
        Ok((width, height))
    }

    fn draw(&self, shapes: Vec<CanvasShape>) -> Result<(), Error> {
        check(&shapes)?;
        let mut parts = Vec::new();
        for shape in &shapes {
            if let CanvasShape::Part { name, text, frame } = shape {
                let [x, y, width, height] = *frame;
                parts.push(Part {
                    name: name.clone(),
                    text: text.clone(),
                    x,
                    y,
                    // Less than nothing is nothing, which the keys can still choose.
                    width: width.max(0.0),
                    height: height.max(0.0),
                });
            }
        }
        let own = &self.0;
        own.is_outdated.set(false);
        let can_be_chosen = choosable(&parts);
        own.parts.replace(parts);
        let value = own.value.borrow().clone();
        own.view.show(shapes, can_be_chosen, &value);
        Ok(())
    }

    fn enter(&self, text: &str) -> Result<(), Error> {
        let is_there = {
            let parts = self.0.parts.borrow();
            !text.is_empty() && parts.iter().any(|part| part.name == text)
        };
        if !is_there {
            return Err(Error::Value(format!("there is no part {text:?}")));
        }
        self.0.choose(text);
        Ok(())
    }

    fn parts(&self) -> Vec<Part> {
        self.0.parts.borrow().clone()
    }

    fn click_part(&self, name: &str) -> Result<(), Error> {
        library::Canvas::enter(self, name)
    }
}
