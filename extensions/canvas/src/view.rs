//! What there is without a screen, and on a platform that has no canvas yet: nothing is
//! shown, but all else is as it is with a widget, which has a fixed size here.

use std::cell::RefCell;
use std::ffi::c_void;
use std::rc::Weak;

use crate::library::{CanvasShape, Error, Part};
use crate::platform::Drawing;

/// Nothing is shown.
pub type Widget = ();

pub struct View(RefCell<Weak<Drawing>>);

impl View {
    pub fn new() -> Result<View, Error> {
        Ok(View(RefCell::default()))
    }

    pub(crate) fn connect(&self, drawing: Weak<Drawing>) {
        self.0.replace(drawing);
    }

    pub fn widget(&self) -> Widget {}

    pub fn address(&self) -> *mut c_void {
        std::ptr::null_mut()
    }

    pub fn show(&self, _: Vec<CanvasShape>, _: Vec<Part>, _: &str) {}

    pub fn choose(&self, _: &str) {}

    /// There is no loop.
    pub fn later(&self) -> bool {
        false
    }

    pub fn size(&self) -> [f64; 2] {
        [300.0, 150.0]
    }

    pub fn time(&self) -> f64 {
        0.0
    }

    pub fn is_animated(&self) -> bool {
        false
    }

    /// No picture comes, so it is told with what comes next.
    pub fn animate(&self) {
        if let Some(drawing) = self.0.borrow().upgrade() {
            drawing.set_due();
        }
    }

    /// As wide and high as a common font, about.
    pub fn measure(&self, text: &str, size: f64) -> [f64; 2] {
        let size = if size == 0.0 { 15.0 } else { size };
        let longest = text.lines().map(|line| line.chars().count()).max();
        let lines = text.lines().count().max(1);
        [
            longest.unwrap_or(0) as f64 * size * 0.6,
            lines as f64 * size * 1.2,
        ]
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::cell::RefCell;
    use std::rc::Rc;

    use crate::library::{Canvas as _, CanvasShape, ShapeColor};
    use crate::platform::Canvas;

    /// A canvas with parts of these names, and what it has told.
    fn with_parts(names: &[&str]) -> (Canvas, Rc<RefCell<Vec<String>>>) {
        let canvas = Canvas::new().unwrap();
        let heard: Rc<RefCell<Vec<String>>> = Rc::default();
        let log = Rc::clone(&heard);
        canvas
            .on_change(Box::new(move |name| log.borrow_mut().push(name)))
            .unwrap();
        let log = Rc::clone(&heard);
        canvas
            .on_frame(Box::new(move || log.borrow_mut().push("frame".into())))
            .unwrap();
        canvas
            .draw(names.iter().map(|name| part(name)).collect())
            .unwrap();
        (canvas, heard)
    }

    fn part(name: &str) -> CanvasShape {
        CanvasShape::Part {
            name: name.into(),
            text: format!("Part {name}"),
            frame: [1.0, 2.0, 3.0, -4.0],
        }
    }

    fn is_outdated(canvas: &Canvas) -> bool {
        canvas.view().unwrap().4
    }

    #[test]
    fn a_choice_is_told_once_and_asks_for_a_drawing() {
        let (canvas, heard) = with_parts(&["a", "b"]);
        assert!(!is_outdated(&canvas) && heard.take().is_empty());
        canvas.click_part("b").unwrap();
        assert_eq!(heard.take(), ["b", "frame"]);
        assert!(is_outdated(&canvas) && canvas.is_chosen("b").unwrap());
        canvas.enter("b").unwrap();
        assert!(heard.take().is_empty());
        // What the application sets is no event but the one for the drawing.
        canvas.set_value("b").unwrap();
        assert!(heard.take().is_empty());
        canvas.set_value("a").unwrap();
        assert_eq!(heard.take(), ["frame"]);
        canvas.draw(vec![part("a")]).unwrap();
        assert!(!is_outdated(&canvas));
    }

    #[test]
    fn a_value_that_names_no_part_chooses_none() {
        let (canvas, heard) = with_parts(&["a", ""]);
        canvas.set_value("z").unwrap();
        assert!(!canvas.is_chosen("a").unwrap());
        canvas.set_value("").unwrap();
        // A part without a name is never the chosen one.
        assert!(!canvas.is_chosen("").unwrap());
        heard.take();
        for wrong in ["z", ""] {
            assert!(canvas.enter(wrong).is_err());
            assert!(canvas.click_part(wrong).is_err());
        }
        assert!(heard.take().is_empty());
    }

    #[test]
    fn what_is_wrong_leaves_the_drawing_before() {
        let (canvas, _) = with_parts(&["a"]);
        let rect = |role| CanvasShape::Rect {
            color: [ShapeColor::Rgba(0xff), ShapeColor::Role(role)],
            opacity: 1.0,
            width: -1.0,
            frame: [0.0; 4],
        };
        canvas.set_value("a").unwrap();
        for role in [0, 6] {
            let error = canvas.draw(vec![part("b"), rect(role)]).unwrap_err();
            assert!(
                error.to_string().starts_with("shape 2 of the drawing"),
                "{error}"
            );
        }
        assert_eq!(canvas.parts()[0].name, "a");
        assert!(is_outdated(&canvas), "nothing was drawn");
        canvas.draw(vec![rect(5)]).unwrap();
        assert!(canvas.parts().is_empty());
        assert!(canvas.measure("a", -1.0).is_err() && canvas.measure("a", f64::NAN).is_err());
    }

    #[test]
    fn a_part_that_is_less_than_nothing_high_is_nothing_high() {
        let (canvas, _) = with_parts(&["a"]);
        let part = &canvas.parts()[0];
        assert_eq!(
            [part.x, part.y, part.width, part.height],
            [1.0, 2.0, 3.0, 0.0]
        );
    }
}
