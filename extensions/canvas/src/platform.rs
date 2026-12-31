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
    change: Event<dyn Fn(String)>,
    frame: Event<dyn Fn()>,
    /// Whether something has changed since the last drawing, also one with an error.
    is_outdated: Cell<bool>,
    /// Whether there was a drawing already.
    is_drawn: Cell<bool>,
    /// Whether there was one with an error, after which nobody asks for the first one again.
    is_tried: Cell<bool>,
}

/// Who is told, and whether something waits to be told.
struct Event<F: ?Sized> {
    tell: RefCell<Option<Rc<F>>>,
    waits: Cell<bool>,
}

impl<F: ?Sized> Default for Event<F> {
    fn default() -> Event<F> {
        Event {
            tell: RefCell::default(),
            waits: Cell::default(),
        }
    }
}

impl<F: ?Sized> Event<F> {
    /// Whom to tell now, if anything waits and there is somebody.
    fn take(&self) -> Option<Rc<F>> {
        // A copy, as nothing is borrowed while it runs.
        let tell = self.tell.borrow().clone();
        tell.filter(|_| self.waits.take())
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
        self.tell_change();
        self.set_outdated();
        self.draw_later();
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

    /// Whether a drawing is wanted.
    pub(crate) fn is_due(&self) -> bool {
        self.frame.waits.get()
    }

    // The stand-in shows nothing and has no focus.
    #[allow(dead_code)]
    pub(crate) fn is_drawn(&self) -> bool {
        self.is_drawn.get()
    }

    /// Tells of a choice that has waited for the function.
    pub(crate) fn tell_change(&self) {
        if let Some(tell) = self.change.take() {
            let value = self.value.borrow().clone();
            tell(value);
        }
    }

    /// Has the pen draw, if a drawing is wanted: it has given it when this returns. Not
    /// within a function that somebody has called, but where the platform is about to show
    /// the widget.
    pub(crate) fn draw(&self) {
        if let Some(tell) = self.frame.take() {
            tell();
        }
    }

    /// The same before the widget has a place, for whoever wants to know the parts.
    #[allow(dead_code)]
    pub(crate) fn draw_first(&self) {
        if !self.is_drawn() && !self.is_tried.get() {
            self.set_outdated();
            self.draw();
        }
    }

    fn show_value(&self) {
        // A copy, as nothing is borrowed while a platform works.
        let value = self.value.borrow().clone();
        self.view.choose(&value);
    }

    /// Has [`draw`](Self::draw) run before the next picture.
    pub(crate) fn draw_later(&self) {
        if !self.view.draw_later() {
            // Without a screen there is no loop either.
            self.draw();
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

/// The largest place and size, on each side of 0. The engines count in `f32`, which has whole
/// pixels up to here, and far beyond it GTK shows nothing of the whole drawing.
const MAX_PLACE: f64 = 16_777_216.0;

/// The largest font. A text of a few letters in it is as large as Pango can count.
const MAX_FONT: f64 = 8_192.0;

/// Refuses what only this library can: a role that there is not, and what is too large.
fn check(shapes: &[CanvasShape]) -> Result<(), Error> {
    for (at, shape) in shapes.iter().enumerate() {
        check_shape(shape)
            .map_err(|why| Error::Value(format!("shape {} of the drawing: {why}", at + 1)))?;
    }
    Ok(())
}

fn check_shape(shape: &CanvasShape) -> Result<(), String> {
    let color = match shape {
        CanvasShape::Rect {
            color,
            width,
            frame,
            ..
        } => {
            check_places(frame)?;
            Some((color, width))
        }
        CanvasShape::RoundRect {
            color,
            width,
            frame,
            radius,
            ..
        } => {
            check_places(frame)?;
            check_places(&[*radius])?;
            Some((color, width))
        }
        CanvasShape::Circle {
            color,
            width,
            center,
            radius,
            ..
        } => {
            check_places(center)?;
            check_places(&[*radius])?;
            Some((color, width))
        }
        CanvasShape::Polyline {
            color,
            width,
            points,
            ..
        }
        | CanvasShape::Polygon {
            color,
            width,
            points,
            ..
        } => {
            check_places(points.as_flattened())?;
            Some((color, width))
        }
        CanvasShape::Text {
            color,
            width,
            at,
            size,
            ..
        } => {
            check_places(at)?;
            check_font(*size)?;
            Some((color, width))
        }
        CanvasShape::Part { frame, .. } => {
            check_places(frame)?;
            None
        }
    };
    let Some((color, width)) = color else {
        return Ok(());
    };
    check_places(&[*width])?;
    let odd = color.iter().find_map(|one| match one {
        ShapeColor::Role(role) if !(1..=5).contains(role) => Some(role),
        _ => None,
    });
    odd.map_or(Ok(()), |role| Err(format!("there is no colour -{role}")))
}

/// Whether these are places and sizes that every platform can draw with. The pen asks this
/// too, which knows the line of the application.
pub(crate) fn check_places(numbers: &[f64]) -> Result<(), String> {
    for number in numbers {
        check_number(*number)?;
        if number.abs() > MAX_PLACE {
            return Err(format!(
                "{number} is too large to draw with: a place or a size is at most {MAX_PLACE}"
            ));
        }
    }
    Ok(())
}

pub(crate) fn check_number(number: f64) -> Result<(), String> {
    match number.is_finite() {
        true => Ok(()),
        false => Err(format!("{number} is no number to draw with")),
    }
}

pub(crate) fn check_font(size: f64) -> Result<(), String> {
    check_number(size)?;
    match size {
        0.0..=MAX_FONT => Ok(()),
        ..0.0 => Err(format!("a font cannot have the size {size}")),
        _ => Err(format!(
            "a font cannot have the size {size}: it is at most {MAX_FONT}"
        )),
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
            is_drawn: Cell::default(),
            is_tried: Cell::default(),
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
            own.draw_later();
        }
        Ok(())
    }

    fn on_change(&self, tell: Box<dyn Fn(String)>) -> Result<(), Error> {
        let before = self.0.change.tell.replace(Some(tell.into()));
        drop(before);
        if self.0.change.waits.get() {
            self.0.view.wake_later();
        }
        Ok(())
    }

    fn on_frame(&self, tell: Box<dyn Fn()>) -> Result<(), Error> {
        let before = self.0.frame.tell.replace(Some(tell.into()));
        drop(before);
        if self.0.is_due() {
            self.0.view.draw_later();
        }
        Ok(())
    }

    fn view(&self) -> Result<(f64, f64, f64, bool, bool), Error> {
        let view = &self.0.view;
        let [width, height] = view.size();
        let is_outdated = self.0.is_outdated.get();
        Ok((width, height, view.time(), view.is_animated(), is_outdated))
    }

    fn tried(&self, width: f64, height: f64) -> Result<(), Error> {
        self.0.is_outdated.set(false);
        self.0.is_tried.set(true);
        self.0.view.tried([width, height]);
        Ok(())
    }

    fn is_chosen(&self, name: &str) -> Result<bool, Error> {
        Ok(!name.is_empty() && *self.0.value.borrow() == name)
    }

    fn animate(&self) -> Result<(), Error> {
        self.0.view.animate();
        Ok(())
    }

    fn measure(&self, text: &str, size: f64) -> Result<(f64, f64), Error> {
        check_font(size).map_err(Error::Value)?;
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
        own.is_drawn.set(true);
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
