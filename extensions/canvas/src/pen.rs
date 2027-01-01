//! What an application draws with, written by hand on what is generated.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, Location, catch_unwind, resume_unwind};
use std::rc::Rc;

use nativane::extension::{Computed, report};
use nativane::untyped::Size;
use nativane::{Rect, Signal, Ui};

use crate::generated::{self, Canvas, CanvasDrawing};
use crate::platform::{check_font, check_number, check_places};

/// Makes a [`Canvas`], which shows what `draw` draws of the value of a state or a signal.
///
/// `draw` runs when the value has changed, the size, or which part is chosen, and with each
/// picture while a [`glide`](Pen::glide) is on its way: right before the picture that shows
/// it, so it only draws and does not wait for anything. It begins with an empty drawing each
/// time. What holds for the function of [`Signal::map`] holds for it: it changes no state and
/// reads no other one, so [`combine`](Signal::combine) several. Nor does it destroy the canvas.
///
/// A canvas has no size by itself, so give it one, or let it [`grow`](Canvas::grow).
///
/// ```
/// use nativane_canvas::{Color, canvas};
///
/// # fn build(ui: nativane::Ui) {
/// let level = ui.state(0.3);
/// let gauge = canvas(ui, level, |pen, level| {
///     let (middle, radius) = (pen.width() / 2.0, pen.height() / 2.0);
///     pen.fill(Color::Separator).circle(middle, radius, radius);
///     pen.fill(Color::Accent).circle(middle, radius, radius * level);
/// });
/// ui.window().child(gauge.width(80).height(80));
/// # }
/// ```
#[track_caller]
pub fn canvas<T: 'static>(
    ui: Ui,
    value: impl Into<Signal<T>>,
    draw: impl FnMut(&mut Pen, &T) + 'static,
) -> Canvas {
    let (node, value) = (generated::canvas(ui), value.into());
    let picture = Rc::new(RefCell::new(Picture {
        pen: Pen::new(ui, node),
        value: Computed::new("Canvas", "draw", value.clone()),
        draw,
    }));
    let again = Rc::clone(&picture);
    let show = move |picture: &RefCell<Picture<T, _>>| {
        // Never within itself, as nothing runs while something is only computed.
        if let Ok(mut picture) = picture.try_borrow_mut() {
            picture.show();
        }
    };
    node.on_frame(move || show(&again));
    node.follow(value, move |_| show(&picture))
}

struct Picture<T, F> {
    pen: Pen,
    value: Computed<T>,
    draw: F,
}

impl<T: 'static, F: FnMut(&mut Pen, &T)> Picture<T, F> {
    /// Draws, if there is a reason to.
    fn show(&mut self) {
        let Picture { pen, value, draw } = self;
        let (mut width, mut height, time, is_animated, is_outdated) = pen.node.view();
        let has_reason = is_outdated || pen.glides.get_mut().is_moving || value.is_outdated();
        if !has_reason {
            return;
        }
        if width <= 0.0 || height <= 0.0 {
            // The platform may not have laid it out yet, but the parts are asked for: the
            // layout of Nativane is done by then.
            (width, height) = pen.given_size();
        }
        if width <= 0.0 || height <= 0.0 {
            return;
        }
        (pen.width, pen.height) = (width, height);
        pen.text_size.set(0.0);
        pen.drawing.take();
        pen.wrong.take();
        pen.glides.get_mut().begin(time, is_animated);
        // A panic goes on, but the drawing is brought to its end first.
        let outcome = catch_unwind(AssertUnwindSafe(|| value.run(|value| draw(pen, value))));
        // Only the first error is told, and that of the pen was before every other one.
        let wrong = pen.wrong.take();
        if !pen.has_canvas() {
            if let Some((method, location, why)) = wrong {
                report(pen.ui, "Pen", method, location, why);
            } else if outcome.is_ok() {
                let why = "the drawing has destroyed its canvas";
                report(pen.ui, "Canvas", "draw", pen.made, why);
            }
        } else {
            pen.glides.get_mut().end();
            if outcome.is_ok() && wrong.is_none() {
                pen.node.draw(pen.drawing.get_mut());
                if pen.glides.get_mut().is_moving {
                    pen.node.animate();
                }
            } else {
                // The drawing before stays, until there is another reason to draw.
                pen.glides.get_mut().is_moving = false;
                pen.node.tried(width, height);
                if let Some((method, location, why)) = wrong {
                    report(pen.ui, "Pen", method, location, why);
                }
            }
        }
        if let Err(panic) = outcome {
            resume_unwind(panic);
        }
    }
}

/// Draws on a [`Canvas`], each shape on top of those before it. All places and sizes are in
/// logical pixels, from the upper left corner of the canvas. What lies beyond its edge is not
/// seen.
///
/// A number that is infinite or none is an error, which names the line, and the drawing
/// before stays. So it is with a place or a size of more than 16,777,216 on either side of 0,
/// and a font of more than 8,192.
// Its methods need no `&mut`, so that one of them can be asked within the call of another, as in
// `pen.fill(color).rect(Rect::new(pen.width() - 10.0, 0.0, 10.0, 10.0))`.
pub struct Pen {
    ui: Ui,
    node: Canvas,
    /// The call that has made the canvas.
    made: &'static Location<'static>,
    width: f64,
    height: f64,
    text_size: Cell<f64>,
    drawing: RefCell<CanvasDrawing>,
    glides: RefCell<Glides>,
    /// The first call that was wrong.
    wrong: RefCell<Option<Wrong>>,
}

/// A method, its line and the reason.
type Wrong = (&'static str, &'static Location<'static>, String);

impl Pen {
    #[track_caller]
    fn new(ui: Ui, node: Canvas) -> Pen {
        Pen {
            ui,
            node,
            made: Location::caller(),
            width: 0.0,
            height: 0.0,
            text_size: Cell::default(),
            drawing: RefCell::default(),
            glides: RefCell::default(),
            wrong: RefCell::default(),
        }
    }

    /// Whether the drawing has left it.
    fn has_canvas(&self) -> bool {
        let id = self.node.node_id();
        let app = self.ui.application();
        app.zip(id).is_some_and(|(app, id)| app.kind(id).is_ok())
    }

    /// The width and the height that the layout has given the canvas, or 0.
    fn given_size(&self) -> (f64, f64) {
        let id = self.node.node_id();
        let app = self.ui.application();
        let frame = app
            .zip(id)
            .and_then(|(app, id)| app.computed_frame(id).ok()?);
        frame.map_or((0.0, 0.0), |frame| (frame.width, frame.height))
    }

    /// The width of the canvas.
    pub fn width(&self) -> f64 {
        self.width
    }

    /// The height of the canvas.
    pub fn height(&self) -> f64 {
        self.height
    }

    /// Fills the next shape: `pen.fill(Color::Accent).rect(bar)`.
    pub fn fill(&self, paint: impl Into<Paint>) -> Brush<'_> {
        self.brush(paint.into(), -1.0)
    }

    /// Draws the outline of the next shape, with a line of this width. Half of it is on each
    /// side of the edge.
    pub fn stroke(&self, paint: impl Into<Paint>, width: f64) -> Brush<'_> {
        // Below 0 is what fills. A line that is less than nothing wide is none.
        self.brush(paint.into(), if width < 0.0 { 0.0 } else { width })
    }

    /// The size of the font of the texts that follow. At first it is that of a Label, to which
    /// 0 returns.
    #[track_caller]
    pub fn text_size(&self, size: f64) {
        match check_font(size) {
            Ok(()) => self.text_size.set(size),
            Err(why) => self.refuse("text_size", why),
        }
    }

    /// The size that this text has.
    pub fn measure(&self, text: &str) -> Size {
        if !self.has_canvas() {
            return Size::default();
        }
        let (width, height) = self.node.measure(text, self.text_size.get());
        Size { width, height }
    }

    /// Makes a place in the drawing a part that the user can choose, with a click, the arrow
    /// keys or a screen reader, as an option of a RadioGroup. The name is the value of the
    /// canvas then, and `text` is what people hear of the part.
    ///
    /// Returns whether it is the chosen one. It shows nothing by itself, but the ring of the
    /// focus.
    #[track_caller]
    pub fn part(&self, name: &str, text: &str, frame: Rect) -> bool {
        let Rect {
            x,
            y,
            width,
            height,
        } = frame;
        let frame = [x, y, width, height];
        if let Err(why) = check_places(&frame) {
            self.refuse("part", why);
            return false;
        }
        self.drawing.borrow_mut().part(name, text, frame);
        self.has_canvas() && self.node.is_chosen(name)
    }

    /// `value`, or a number on the way there: when a value of this name is another one than
    /// in the drawing before, it goes there evenly within so many seconds. It ends at the
    /// value exactly.
    ///
    /// The first value of a name is there at once, and so is each while nobody can see the
    /// canvas or the user has switched animations off.
    #[track_caller]
    pub fn glide(&self, name: &str, value: f64, seconds: f64) -> f64 {
        if let Err(why) = check_number(value).and_then(|()| check_number(seconds)) {
            self.refuse("glide", why);
            return value;
        }
        // Not in a closure, which would lose the line.
        let now = self.glides.borrow_mut().glide(name, value, seconds);
        let Some(now) = now else {
            let why = format!("the name {name:?} has two values in this drawing");
            self.refuse("glide", why);
            return value;
        };
        now
    }

    fn brush(&self, Paint { color, opacity }: Paint, line: f64) -> Brush<'_> {
        Brush {
            pen: self,
            color,
            opacity,
            line,
        }
    }

    #[track_caller]
    fn refuse(&self, method: &'static str, why: String) {
        let location = Location::caller();
        let mut wrong = self.wrong.borrow_mut();
        wrong.get_or_insert((method, location, why));
    }
}

/// A colour by its role, which follows the look of the platform, light or dark, without
/// another drawing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    /// What is chosen or stands out.
    Accent,
    /// A text.
    Text,
    /// What steps back: a remark, or a bar that is not chosen.
    Muted,
    /// What is behind the canvas.
    Background,
    /// A thin line between things.
    Separator,
    /// One of your own, for a light and for a dark look, each as `0xRRGGBB`.
    Own(u32, u32),
}

impl Color {
    /// The colour, through which something is seen: 0 is nothing and 1 the whole colour.
    pub fn opacity(self, opacity: f64) -> Paint {
        Paint {
            color: self,
            opacity,
        }
    }

    /// As the numbers of the drawing.
    fn codes(self) -> Result<[f64; 2], String> {
        let role = match self {
            Color::Accent => -1.0,
            Color::Text => -2.0,
            Color::Muted => -3.0,
            Color::Background => -4.0,
            Color::Separator => -5.0,
            Color::Own(light, dark) => {
                let code = |color: u32| match color <= 0xff_ffff {
                    true => Ok(f64::from(color << 8 | 0xff)),
                    false => Err(format!("{color:#x} is no colour of the form 0xRRGGBB")),
                };
                return Ok([code(light)?, code(dark)?]);
            }
        };
        Ok([role; 2])
    }
}

/// With what a shape is drawn: a [`Color`], or one with an [`opacity`](Color::opacity).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paint {
    color: Color,
    opacity: f64,
}

impl From<Color> for Paint {
    fn from(color: Color) -> Paint {
        color.opacity(1.0)
    }
}

/// Draws shapes with one paint. [`Pen::fill`] and [`Pen::stroke`] make it.
///
/// A shape that is less than nothing wide or high shows nothing, as it comes of itself in a
/// small window.
#[derive(Clone, Copy)]
pub struct Brush<'a> {
    pen: &'a Pen,
    color: Color,
    opacity: f64,
    /// The width of the line, or below 0 to fill.
    line: f64,
}

impl Brush<'_> {
    /// A rectangle.
    #[track_caller]
    pub fn rect(&self, frame: Rect) {
        let frame = [frame.x, frame.y, frame.width, frame.height];
        self.shape("rect", &frame, |drawing, color, opacity, line| {
            drawing.rect(color, opacity, line, frame);
        });
    }

    /// A rectangle with round corners, whose radius is at most half of the shorter side.
    #[track_caller]
    pub fn round_rect(&self, frame: Rect, radius: f64) {
        let Rect {
            x,
            y,
            width,
            height,
        } = frame;
        let numbers = [x, y, width, height, radius];
        self.shape("round_rect", &numbers, |drawing, color, opacity, line| {
            drawing.round_rect(color, opacity, line, [x, y, width, height], radius);
        });
    }

    /// A circle around a point.
    #[track_caller]
    pub fn circle(&self, x: f64, y: f64, radius: f64) {
        self.shape(
            "circle",
            &[x, y, radius],
            |drawing, color, opacity, line| {
                drawing.circle(color, opacity, line, [x, y], radius);
            },
        )
    }

    /// Lines from point to point, with round joints. Filled, it is a
    /// [`polygon`](Self::polygon).
    #[track_caller]
    pub fn polyline(&self, points: &[(f64, f64)]) {
        let points: Vec<_> = points.iter().map(|&(x, y)| [x, y]).collect();
        let numbers = points.as_flattened();
        self.shape("polyline", numbers, |drawing, color, opacity, line| {
            drawing.polyline(color, opacity, line, &points);
        });
    }

    /// Lines from point to point and back to the first, with round joints.
    #[track_caller]
    pub fn polygon(&self, points: &[(f64, f64)]) {
        let points: Vec<_> = points.iter().map(|&(x, y)| [x, y]).collect();
        let numbers = points.as_flattened();
        self.shape("polygon", numbers, |drawing, color, opacity, line| {
            drawing.polygon(color, opacity, line, &points);
        });
    }

    /// A text, whose upper left corner is there. Its size is that of
    /// [`Pen::text_size`].
    #[track_caller]
    pub fn text(&self, x: f64, y: f64, text: &str) {
        let size = self.pen.text_size.get();
        self.shape("text", &[x, y], |drawing, color, opacity, line| {
            drawing.text(color, opacity, line, [x, y], size, text);
        });
    }

    /// Adds a shape, unless something is wrong with it.
    #[track_caller]
    fn shape(
        &self,
        method: &'static str,
        numbers: &[f64],
        add: impl FnOnce(&mut CanvasDrawing, [f64; 2], f64, f64),
    ) {
        let checked = check_places(numbers)
            .and_then(|()| check_number(self.opacity))
            .and_then(|()| check_places(&[self.line]))
            .and_then(|()| self.color.codes());
        match checked {
            Ok(color) => add(
                &mut self.pen.drawing.borrow_mut(),
                color,
                self.opacity,
                self.line,
            ),
            Err(why) => self.pen.refuse(method, why),
        }
    }
}

/// The values that glide, by their names.
#[derive(Default)]
struct Glides {
    all: HashMap<String, Glide>,
    /// The number of this drawing.
    drawing: u64,
    now: f64,
    is_animated: bool,
    /// Whether one of them is on its way, so that another drawing is needed.
    is_moving: bool,
}

struct Glide {
    from: f64,
    to: f64,
    began: f64,
    /// What was drawn last.
    shown: f64,
    /// The drawing that has asked for it last.
    drawing: u64,
}

impl Glides {
    fn begin(&mut self, now: f64, is_animated: bool) {
        self.drawing += 1;
        (self.now, self.is_animated, self.is_moving) = (now, is_animated, false);
    }

    /// `None` if this drawing has another value of this name already.
    fn glide(&mut self, name: &str, value: f64, seconds: f64) -> Option<f64> {
        let now = self.now;
        let glide = match self.all.get_mut(name) {
            Some(glide) => glide,
            None => self.all.entry(name.to_owned()).or_insert(Glide {
                from: value,
                to: value,
                began: now,
                shown: value,
                drawing: 0,
            }),
        };
        if glide.to != value {
            if glide.drawing == self.drawing {
                return None;
            }
            (glide.from, glide.to, glide.began) = (glide.shown, value, now);
        }
        glide.drawing = self.drawing;
        let done = (now - glide.began) / seconds;
        glide.shown = if glide.shown == value || !self.is_animated || seconds <= 0.0 || done >= 1.0
        {
            value
        } else {
            self.is_moving = true;
            glide.from + (value - glide.from) * done.max(0.0)
        };
        Some(glide.shown)
    }

    /// Forgets those that this drawing did not have.
    fn end(&mut self) {
        let drawing = self.drawing;
        self.all.retain(|_, glide| glide.drawing == drawing);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    /// One drawing with one value, and whether another one is needed.
    fn at(glides: &mut Glides, now: f64, value: f64) -> (f64, bool) {
        glides.begin(now, true);
        let shown = glides.glide("a", value, 0.2).unwrap();
        glides.end();
        (shown, glides.is_moving)
    }

    #[test]
    fn a_value_glides_evenly_and_ends_exactly() {
        let mut glides = Glides::default();
        assert_eq!(
            at(&mut glides, 5.0, 1.0),
            (1.0, false),
            "the first is there"
        );
        assert_eq!(at(&mut glides, 7.0, 0.1), (1.0, true), "it begins now");
        let (half, is_moving) = at(&mut glides, 7.1, 0.1);
        assert!((half - 0.55).abs() < 1e-9 && is_moving);
        assert_eq!(at(&mut glides, 7.21, 0.1), (0.1, false));
        assert_eq!(at(&mut glides, 7.3, 0.1), (0.1, false));
    }

    /// The pens in the other languages are tested with the same numbers.
    #[test]
    fn a_value_glides_as_in_every_language() {
        let mut glides = Glides::default();
        let lines = include_str!("../tests/glide.txt").lines();
        let mut count = 0;
        for line in lines.filter(|line| !line.starts_with('#')) {
            let numbers: Vec<f64> = line.split(' ').map(|n| n.parse().unwrap()).collect();
            let [time, value, seconds, is_animated, shown, is_moving] = numbers[..] else {
                panic!("{line}");
            };
            glides.begin(time, is_animated != 0.0);
            assert_eq!(glides.glide("a", value, seconds), Some(shown), "{line}");
            glides.end();
            assert_eq!(glides.is_moving, is_moving != 0.0, "{line}");
            count += 1;
        }
        assert!(count > 20);
    }

    #[test]
    fn a_new_value_on_the_way_begins_where_it_was() {
        let mut glides = Glides::default();
        at(&mut glides, 0.0, 0.0);
        at(&mut glides, 1.0, 10.0);
        let (half, _) = at(&mut glides, 1.1, 10.0);
        assert_eq!(at(&mut glides, 1.11, 0.0), (half, true));
        let (back, _) = at(&mut glides, 1.21, 0.0);
        assert!((back - half / 2.0).abs() < 1e-9);
        // Back to what is shown already.
        assert_eq!(at(&mut glides, 1.22, back), (back, false));
    }

    #[test]
    fn a_name_that_was_gone_begins_anew() {
        let mut glides = Glides::default();
        at(&mut glides, 0.0, 0.0);
        glides.begin(1.0, true);
        glides.end();
        assert_eq!(at(&mut glides, 2.0, 10.0), (10.0, false));
    }

    #[test]
    fn nothing_moves_without_animations_or_time() {
        let mut glides = Glides::default();
        at(&mut glides, 0.0, 0.0);
        at(&mut glides, 1.0, 10.0);
        glides.begin(1.1, false);
        assert_eq!(glides.glide("a", 10.0, 0.2), Some(10.0));
        assert!(!glides.is_moving);
        for seconds in [0.0, -1.0] {
            glides.begin(2.0, true);
            assert_eq!(
                glides.glide("a", 5.0 + seconds, seconds),
                Some(5.0 + seconds)
            );
            assert!(!glides.is_moving);
        }
    }

    #[test]
    fn a_name_has_one_value_in_a_drawing() {
        let mut glides = Glides::default();
        glides.begin(0.0, true);
        assert_eq!(glides.glide("a", 1.0, 0.2), Some(1.0));
        assert_eq!(glides.glide("a", 1.0, 0.2), Some(1.0));
        assert_eq!(glides.glide("a", 2.0, 0.2), None);
    }
}
