//! What an application draws with, written by hand on what is generated.

use std::cell::RefCell;
use std::collections::HashMap;
use std::panic::Location;
use std::rc::Rc;

use nativane::extension::{Computed, report};
use nativane::untyped::Size;
use nativane::{Rect, Signal, Ui};

use crate::generated::{self, Canvas, CanvasDrawing};

/// Makes a [`Canvas`], which shows what `draw` draws of the value of a state or a signal.
///
/// `draw` runs when the value has changed, the size, or which part is chosen, and with each
/// picture while a [`glide`](Pen::glide) is on its way. It begins with an empty drawing each
/// time. What holds for the function of [`Signal::map`] holds for it: it changes no state and
/// reads no other one, so [`combine`](Signal::combine) several.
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
        let (width, height, time, is_animated, is_outdated) = pen.node.view();
        let has_reason = is_outdated || pen.glides.is_moving || value.is_outdated();
        if !has_reason || width <= 0.0 || height <= 0.0 {
            return;
        }
        (pen.width, pen.height, pen.text_size) = (width, height, 0.0);
        pen.drawing = CanvasDrawing::default();
        pen.glides.begin(time, is_animated);
        value.run(|value| draw(pen, value));
        pen.glides.end();
        if let Some((method, location, why)) = pen.wrong.take() {
            // The drawing before stays, until there is another reason to draw.
            pen.glides.is_moving = false;
            report(pen.ui, "Pen", method, location, why);
            return;
        }
        pen.node.draw(&pen.drawing);
        if pen.glides.is_moving {
            pen.node.animate();
        }
    }
}

/// Draws on a [`Canvas`], each shape on top of those before it. All places and sizes are in
/// logical pixels, from the upper left corner of the canvas. What lies beyond its edge is not
/// seen.
///
/// A number that is infinite or none is an error, which names the line, and the drawing
/// before stays.
pub struct Pen {
    ui: Ui,
    node: Canvas,
    width: f64,
    height: f64,
    text_size: f64,
    drawing: CanvasDrawing,
    glides: Glides,
    /// The first call that was wrong: the method, its line and the reason.
    wrong: Option<(&'static str, &'static Location<'static>, String)>,
}

impl Pen {
    fn new(ui: Ui, node: Canvas) -> Pen {
        Pen {
            ui,
            node,
            width: 0.0,
            height: 0.0,
            text_size: 0.0,
            drawing: CanvasDrawing::default(),
            glides: Glides::default(),
            wrong: None,
        }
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
    pub fn fill(&mut self, paint: impl Into<Paint>) -> Brush<'_> {
        self.brush(paint.into(), -1.0)
    }

    /// Draws the outline of the next shape, with a line of this width. Half of it is on each
    /// side of the edge.
    pub fn stroke(&mut self, paint: impl Into<Paint>, width: f64) -> Brush<'_> {
        // Below 0 is what fills. A line that is less than nothing wide is none.
        self.brush(paint.into(), if width < 0.0 { 0.0 } else { width })
    }

    /// The size of the font of the texts that follow. At first it is that of a Label, to which
    /// 0 returns.
    #[track_caller]
    pub fn text_size(&mut self, size: f64) {
        if self.check("text_size", &[size]) {
            match size < 0.0 {
                true => self.refuse("text_size", format!("a font cannot have the size {size}")),
                false => self.text_size = size,
            }
        }
    }

    /// The size that this text has.
    pub fn measure(&self, text: &str) -> Size {
        let (width, height) = self.node.measure(text, self.text_size);
        Size { width, height }
    }

    /// Makes a place in the drawing a part that the user can choose, with a click, the arrow
    /// keys or a screen reader, as an option of a RadioGroup. The name is the value of the
    /// canvas then, and `text` is what people hear of the part.
    ///
    /// Returns whether it is the chosen one. It shows nothing by itself, but the ring of the
    /// focus.
    #[track_caller]
    pub fn part(&mut self, name: &str, text: &str, frame: Rect) -> bool {
        let Rect {
            x,
            y,
            width,
            height,
        } = frame;
        if !self.check("part", &[x, y, width, height]) {
            return false;
        }
        self.drawing.part(name, text, [x, y, width, height]);
        self.node.is_chosen(name)
    }

    /// `value`, or a number on the way there: when a value of this name is another one than
    /// in the drawing before, it goes there evenly within so many seconds. It ends at the
    /// value exactly.
    ///
    /// The first value of a name is there at once, and so is each while nobody can see the
    /// canvas or the user has switched animations off.
    #[track_caller]
    pub fn glide(&mut self, name: &str, value: f64, seconds: f64) -> f64 {
        if !self.check("glide", &[value, seconds]) {
            return value;
        }
        // Not in a closure, which would lose the line.
        let Some(now) = self.glides.glide(name, value, seconds) else {
            let why = format!("the name {name:?} has two values in this drawing");
            self.refuse("glide", why);
            return value;
        };
        now
    }

    fn brush(&mut self, Paint { color, opacity }: Paint, line: f64) -> Brush<'_> {
        Brush {
            pen: self,
            color,
            opacity,
            line,
        }
    }

    /// Whether these are numbers that can be drawn.
    #[track_caller]
    fn check(&mut self, method: &'static str, numbers: &[f64]) -> bool {
        match numbers.iter().find(|number| !number.is_finite()) {
            Some(odd) => {
                self.refuse(method, format!("{odd} is no number to draw with"));
                false
            }
            None => true,
        }
    }

    #[track_caller]
    fn refuse(&mut self, method: &'static str, why: String) {
        let location = Location::caller();
        self.wrong.get_or_insert((method, location, why));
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
pub struct Brush<'a> {
    pen: &'a mut Pen,
    color: Color,
    opacity: f64,
    /// The width of the line, or below 0 to fill.
    line: f64,
}

impl Brush<'_> {
    /// A rectangle.
    #[track_caller]
    pub fn rect(&mut self, frame: Rect) {
        let frame = [frame.x, frame.y, frame.width, frame.height];
        self.shape("rect", &frame, |drawing, color, opacity, line| {
            drawing.rect(color, opacity, line, frame);
        });
    }

    /// A rectangle with round corners, whose radius is at most half of the shorter side.
    #[track_caller]
    pub fn round_rect(&mut self, frame: Rect, radius: f64) {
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
    pub fn circle(&mut self, x: f64, y: f64, radius: f64) {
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
    pub fn polyline(&mut self, points: &[(f64, f64)]) {
        let points: Vec<_> = points.iter().map(|&(x, y)| [x, y]).collect();
        let numbers = points.as_flattened();
        self.shape("polyline", numbers, |drawing, color, opacity, line| {
            drawing.polyline(color, opacity, line, &points);
        });
    }

    /// Lines from point to point and back to the first, with round joints.
    #[track_caller]
    pub fn polygon(&mut self, points: &[(f64, f64)]) {
        let points: Vec<_> = points.iter().map(|&(x, y)| [x, y]).collect();
        let numbers = points.as_flattened();
        self.shape("polygon", numbers, |drawing, color, opacity, line| {
            drawing.polygon(color, opacity, line, &points);
        });
    }

    /// A text, whose upper left corner is there. Its size is that of
    /// [`Pen::text_size`].
    #[track_caller]
    pub fn text(&mut self, x: f64, y: f64, text: &str) {
        let size = self.pen.text_size;
        self.shape("text", &[x, y], |drawing, color, opacity, line| {
            drawing.text(color, opacity, line, [x, y], size, text);
        });
    }

    /// Adds a shape, unless something is wrong with it.
    #[track_caller]
    fn shape(
        &mut self,
        method: &'static str,
        numbers: &[f64],
        add: impl FnOnce(&mut CanvasDrawing, [f64; 2], f64, f64),
    ) {
        let pen = &mut *self.pen;
        if pen.check(method, numbers) && pen.check(method, &[self.opacity, self.line]) {
            match self.color.codes() {
                Ok(color) => add(&mut pen.drawing, color, self.opacity, self.line),
                Err(why) => pen.refuse(method, why),
            }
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
