//! What the canvas of GTK4 shows and does, without Nativane around it.
#![allow(clippy::unwrap_used)]

use std::time::{Duration, Instant};

use super::*;
use crate::library::Canvas as _;
use crate::library::ShapeColor::{Rgba, Role};

type Shape = CanvasShape;

const RED: [ShapeColor; 2] = [Rgba(0xff00_00ff), Rgba(0x0000_ffff)];
/// What fills.
const FILL: f64 = -1.0;

/// A canvas in a window that is shown, and what it has told.
struct Shown {
    canvas: crate::platform::Canvas,
    widget: Widget,
    window: gtk4::Window,
    heard: Rc<RefCell<Vec<String>>>,
}

impl Drop for Shown {
    fn drop(&mut self) {
        self.window.destroy();
    }
}

fn wait_until(what: &str, mut is_so: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    let context = glib::MainContext::default();
    // So that the loop wakes to look at the time.
    let alarm = glib::timeout_add_local(Duration::from_millis(100), || glib::ControlFlow::Continue);
    while !is_so() {
        assert!(Instant::now() < deadline, "waited in vain for {what}");
        context.iteration(true);
    }
    alarm.remove();
}

/// As many pictures of the window as its clock makes.
fn pictures(shown: &Shown, count: usize) {
    pictures_of(shown.window.upcast_ref(), count);
}

fn pictures_of(widget: &Widget, count: usize) {
    let left = Rc::new(Cell::new(count));
    let now = Rc::clone(&left);
    widget.add_tick_callback(move |_, _| {
        now.set(now.get() - 1);
        match now.get() {
            0 => glib::ControlFlow::Break,
            _ => glib::ControlFlow::Continue,
        }
    });
    wait_until("pictures", || left.get() == 0);
    while glib::MainContext::default().iteration(false) {}
}

impl Shown {
    fn new(width: i32, height: i32) -> Shown {
        Shown::within(width, height, |widget| widget)
    }

    /// `around` puts the widget into another one.
    fn within(width: i32, height: i32, around: impl FnOnce(Widget) -> Widget) -> Shown {
        let canvas = crate::platform::Canvas::new().unwrap();
        let widget = canvas.widget();
        widget.set_size_request(width, height);
        widget.set_halign(gtk4::Align::Start);
        widget.set_valign(gtk4::Align::Start);
        let heard: Rc<RefCell<Vec<String>>> = Rc::default();
        let log = Rc::clone(&heard);
        canvas
            .on_change(Box::new(move |name| log.borrow_mut().push(name)))
            .unwrap();
        let log = Rc::clone(&heard);
        canvas
            .on_frame(Box::new(move || log.borrow_mut().push("frame".into())))
            .unwrap();
        let window = gtk4::Window::builder()
            .child(&around(widget.clone()))
            .default_width(300)
            .default_height(200)
            .build();
        window.present();
        // It is asked for a drawing with the size, and maybe before that for the first focus.
        wait_until("a size", || widget.width() > 0);
        assert!(heard.take().iter().any(|one| one == "frame"));
        let shown = Shown {
            canvas,
            widget,
            window,
            heard,
        };
        assert_eq!(shown.view().0, f64::from(width));
        shown
    }

    fn view(&self) -> (f64, f64, f64, bool, bool) {
        self.canvas.view().unwrap()
    }

    fn draw(&self, shapes: Vec<Shape>) {
        self.canvas.draw(shapes).unwrap();
    }

    fn picture(&self, scale: f64) -> Picture {
        picture(&self.widget, scale)
    }

    /// The names of the parts with the focus, and with its ring.
    fn focus(&self) -> (Option<String>, bool) {
        let mut child = self
            .widget
            .first_child()
            .and_then(|layer| layer.first_child());
        while let Some(part) = child {
            if part.is_focus() {
                let part = part.downcast::<Place>().unwrap();
                let name = part.imp().name.borrow().clone();
                return (Some(name), part.has_visible_focus());
            }
            child = part.next_sibling();
        }
        (None, false)
    }

    fn move_focus(&self, direction: gtk4::DirectionType) -> Option<String> {
        self.window.child_focus(direction);
        self.focus().0
    }
}

/// Pixels, as red, green, blue and alpha, where alpha has been multiplied in.
struct Picture {
    bytes: Vec<u8>,
    width: usize,
}

impl Picture {
    fn at(&self, x: usize, y: usize) -> [u8; 4] {
        let at = (y * self.width + x) * 4;
        let [blue, green, red, alpha] = self.bytes[at..at + 4].try_into().unwrap();
        [red, green, blue, alpha]
    }

    /// The pixels that are not empty: left, top, right and bottom, the last two exclusive.
    fn ink(&self) -> [usize; 4] {
        let mut ink = [usize::MAX, usize::MAX, 0, 0];
        for (at, pixel) in self.bytes.as_chunks::<4>().0.iter().enumerate() {
            if pixel[3] > 0 {
                let (x, y) = (at % self.width, at / self.width);
                ink = [
                    ink[0].min(x),
                    ink[1].min(y),
                    ink[2].max(x + 1),
                    ink[3].max(y + 1),
                ];
            }
        }
        ink
    }
}

/// What a widget shows now, with so many pixels for a logical one.
fn picture(widget: &Widget, scale: f64) -> Picture {
    // A paintable has what the last picture had.
    pictures_of(widget, 2);
    let (width, height) = (f64::from(widget.width()), f64::from(widget.height()));
    let snapshot = gtk4::Snapshot::new();
    snapshot.scale(scale as f32, scale as f32);
    gtk4::WidgetPaintable::new(Some(widget)).snapshot(&snapshot, width, height);
    let [width, height] = [width, height].map(|length| length * scale);
    let node = snapshot.to_node();
    let node = node.unwrap_or_else(|| {
        gsk::ColorNode::new(&gdk::RGBA::TRANSPARENT, &rect([0.0, 0.0, 1.0, 1.0])).upcast()
    });
    let renderer = widget.native().unwrap().renderer().unwrap();
    let texture = renderer.render_texture(&node, Some(&rect([0.0, 0.0, width, height])));
    let width = texture.width() as usize;
    let mut bytes = vec![0; width * texture.height() as usize * 4];
    texture.download(&mut bytes, width * 4);
    Picture { bytes, width }
}

fn bytes(color: gdk::RGBA) -> [u8; 4] {
    let part = |part: f32| (part * color.alpha() * 255.0).round() as u8;
    let alpha = (color.alpha() * 255.0).round() as u8;
    [
        part(color.red()),
        part(color.green()),
        part(color.blue()),
        alpha,
    ]
}

#[track_caller]
fn assert_near(found: [u8; 4], expected: [u8; 4]) {
    let is_near = found.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 2);
    assert!(is_near, "{found:?} instead of {expected:?}");
}

fn filled(color: [ShapeColor; 2], opacity: f64, frame: [f64; 4]) -> Shape {
    let width = FILL;
    Shape::Rect {
        color,
        opacity,
        width,
        frame,
    }
}

fn part(name: &str, frame: [f64; 4]) -> Shape {
    let text = format!("Part {name}");
    Shape::Part {
        name: name.into(),
        text,
        frame,
    }
}

fn row(names: &[&str]) -> Vec<Shape> {
    let one = |(at, name): (usize, &&str)| part(name, [20.0 * at as f64 + 10.0, 10.0, 15.0, 15.0]);
    names.iter().enumerate().map(one).collect()
}

#[test]
fn colours_follow_the_look_without_another_drawing() {
    gtk4::test_synced(|| {
        let shown = Shown::new(80, 20);
        let mut shapes: Vec<_> = (1..=5)
            .map(|role| {
                filled(
                    [Role(role); 2],
                    1.0,
                    [f64::from(role) * 10.0, 0.0, 10.0, 10.0],
                )
            })
            .collect();
        shapes.push(filled(RED, 1.0, [60.0, 0.0, 10.0, 10.0]));
        shapes.push(filled(RED, 0.5, [70.0, 0.0, 10.0, 10.0]));
        // More than all of it is all of it.
        shapes.push(filled(RED, 7.0, [0.0, 10.0, 10.0, 10.0]));
        shown.draw(shapes);
        let settings = shown.widget.settings();
        let was_dark = settings.is_gtk_application_prefer_dark_theme();
        let mut seen = Vec::new();
        for is_dark in [false, true] {
            settings.set_gtk_application_prefer_dark_theme(is_dark);
            pictures(&shown, 2);
            let picture = shown.picture(1.0);
            let text = shown.widget.color();
            assert_eq!(is_light(&text), is_dark);
            assert_near(picture.at(25, 5), bytes(text));
            assert_near(
                picture.at(35, 5),
                bytes(text.with_alpha(0.55 * text.alpha())),
            );
            for (x, names) in [(15, &ACCENT[..]), (45, &BACKGROUND), (55, &SEPARATOR)] {
                assert_near(
                    picture.at(x, 5),
                    bytes(named(&shown.widget, names).unwrap()),
                );
            }
            let own = if is_dark {
                [0, 0, 255, 255]
            } else {
                [255, 0, 0, 255]
            };
            assert_near(picture.at(65, 5), own);
            assert_near(picture.at(75, 5), own.map(|part| part / 2));
            assert_near(picture.at(5, 15), own);
            assert_eq!(picture.at(5, 5), [0; 4], "nothing is there");
            seen.push([15, 25, 45].map(|x| picture.at(x, 5)));

            shown.widget.set_sensitive(false);
            let faded = shown.picture(1.0);
            shown.widget.set_sensitive(true);
            assert_near(faded.at(65, 5), own.map(|part| part / 2));
            assert_near(faded.at(15, 5), picture.at(15, 5).map(|part| part / 2));
            assert_near(shown.picture(1.0).at(65, 5), own);
        }
        settings.set_gtk_application_prefer_dark_theme(was_dark);
        // Text and background change places. The theme has one accent for both.
        assert_ne!(seen[0][1], seen[1][1]);
        assert_ne!(seen[0][2], seen[1][2]);
        assert!(
            !shown.view().4 && shown.heard.take().is_empty(),
            "no other drawing"
        );
    });
}

#[test]
fn shapes_are_where_they_should_be_and_sharp_at_each_scale() {
    gtk4::test_synced(|| {
        let shown = Shown::new(100, 60);
        let (color, opacity) = (RED, 1.0);
        let full = [255, 0, 0, 255];
        let is_dark = is_light(&shown.widget.color());
        assert!(!is_dark, "the tests begin with a light look");
        let only = |shape: Shape, scale: f64| {
            shown.draw(vec![shape]);
            shown.picture(scale)
        };

        // Half a logical pixel is a whole one at twice the scale.
        let sharp = only(filled(RED, 1.0, [10.5, 5.0, 20.0, 10.0]), 2.0);
        assert_eq!(sharp.ink(), [21, 10, 61, 30]);
        assert_eq!(sharp.at(21, 10), full);
        // What lies beyond the canvas is not seen.
        let out = only(filled(RED, 1.0, [-10.0, 50.0, 500.0, 500.0]), 1.0);
        assert_eq!(out.ink(), [0, 50, 100, 60]);
        let around = picture(&shown.window.child().unwrap(), 1.0);
        assert_eq!(around.ink()[2..], [100, 60]);

        let frame = [20.0, 10.0, 30.0, 20.0];
        let corner = |radius: f64, width: f64| {
            let shape = Shape::RoundRect {
                color,
                opacity,
                width,
                frame,
                radius,
            };
            only(shape, 1.0)
        };
        let round = corner(8.0, FILL);
        assert_eq!(round.ink()[2..], [50, 30]);
        assert_eq!((round.at(20, 10)[3], round.at(35, 20)), (0, full));
        // It cannot be rounder than round, and a radius below 0 shows nothing.
        assert_eq!(corner(99.0, FILL).at(35, 10)[3], 255);
        for width in [FILL, 4.0] {
            assert_eq!(corner(-5.0, width).ink()[2..], [0, 0], "with {width}");
        }
        // Half of the line is on each side of the edge.
        for (radius, corner_alpha) in [(0.0, 255), (8.0, 0)] {
            let line = corner(radius, 4.0);
            assert_eq!(line.ink(), [18, 8, 52, 32]);
            assert_eq!(line.at(18, 8)[3], corner_alpha);
            assert_eq!((line.at(35, 11), line.at(35, 13)[3]), (full, 0));
        }

        let circle = |radius: f64, width: f64| {
            let center = [50.0, 30.0];
            let shape = Shape::Circle {
                color,
                opacity,
                width,
                center,
                radius,
            };
            only(shape, 1.0)
        };
        let whole = circle(10.0, FILL);
        assert_eq!(whole.ink(), [40, 20, 60, 40]);
        assert_eq!((whole.at(50, 30), whole.at(41, 21)[3]), (full, 0));
        let ring = circle(10.0, 2.0);
        assert_eq!(ring.ink(), [39, 19, 61, 41]);
        assert_eq!((ring.at(50, 30)[3], ring.at(50, 20)), (0, full));

        // Down, and to the right.
        let points = vec![[10.0, 10.0], [10.0, 50.0], [50.0, 50.0]];
        let polygon = |width: f64| Shape::Polygon {
            color,
            opacity,
            width,
            points: points.clone(),
        };
        let polyline = |width: f64| Shape::Polyline {
            color,
            opacity,
            width,
            points: points.clone(),
        };
        for shape in [polygon(FILL), polyline(FILL)] {
            let area = only(shape, 1.0);
            assert_eq!((area.at(15, 45), area.at(45, 15)[3]), (full, 0));
        }
        let (closed, open) = (only(polygon(4.0), 1.0), only(polyline(4.0), 1.0));
        for line in [&closed, &open] {
            assert_eq!((line.at(10, 30), line.at(30, 50)), (full, full));
            assert_eq!(line.at(18, 42)[3], 0);
            // The joint is round.
            assert_ne!(line.at(8, 51), full);
        }
        assert_eq!((closed.at(30, 30), open.at(30, 30)[3]), (full, 0));

        // Less than nothing, as in a small window, and lines without a width.
        let less = |width: f64, frame: [f64; 4]| Shape::Rect {
            color,
            opacity,
            width,
            frame,
        };
        let less_round = |width: f64, frame: [f64; 4]| Shape::RoundRect {
            color,
            opacity,
            width,
            frame,
            radius: 3.0,
        };
        let nothing = [
            less(FILL, [30.0, 10.0, -8.0, 10.0]),
            less(FILL, [10.0, 30.0, 10.0, -8.0]),
            less(3.0, [30.0, 10.0, -8.0, 10.0]),
            less(3.0, [10.0, 30.0, 10.0, -8.0]),
            less_round(FILL, [30.0, 10.0, -8.0, 10.0]),
            less_round(3.0, [10.0, 30.0, 10.0, -8.0]),
            Shape::Circle {
                color,
                opacity,
                width: 3.0,
                center: [30.0, 30.0],
                radius: -4.0,
            },
            polygon(0.0),
            Shape::Polygon {
                color,
                opacity,
                width: FILL,
                points: Vec::new(),
            },
        ];
        for (at, shape) in nothing.into_iter().enumerate() {
            assert_eq!(only(shape, 1.0).ink()[2..], [0, 0], "shape {at}");
        }
        assert_eq!(circle(-4.0, FILL).ink()[2..], [0, 0]);
    });
}

#[test]
fn a_text_is_that_of_a_label() {
    gtk4::test_synced(|| {
        let label = gtk4::Label::new(Some("Jan 40"));
        let inside = label.clone();
        let shown = Shown::within(100, 40, move |widget| {
            let both = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            inside.set_halign(gtk4::Align::Start);
            both.append(&widget);
            both.append(&inside);
            both.upcast()
        });
        let text = |text: &str, width: f64, at: [f64; 2], size: f64| Shape::Text {
            color: [Role(2); 2],
            opacity: 1.0,
            width,
            at,
            size,
            text: text.into(),
        };
        shown.draw(vec![text("Jan 40", FILL, [0.0, 0.0], 0.0)]);
        let (own, of_label) = (shown.picture(1.0), picture(label.upcast_ref(), 1.0));
        assert_eq!(own.ink(), of_label.ink());
        for y in 0..label.height() as usize {
            for x in 0..label.width() as usize {
                assert_near(own.at(x, y), of_label.at(x, y));
            }
        }
        let (width, height) = shown.canvas.measure("Jan 40", 0.0).unwrap();
        let of_label = [label.width(), label.height()].map(f64::from);
        assert_eq!([width.ceil(), height.ceil()], of_label);

        // Of another size, at another place, and as an outline.
        let (wide, high) = shown.canvas.measure("Jan 40", 20.0).unwrap();
        assert!(wide > width * 1.2 && high > height * 1.2);
        shown.draw(vec![text("Jan 40", FILL, [10.0, 5.0], 20.0)]);
        let [left, top, right, bottom] = shown.picture(1.0).ink();
        // A J begins a little before its place.
        assert!(left >= 7 && top >= 5, "{left} {top}");
        assert!(right as f64 <= 11.0 + wide && right as f64 > 5.0 + wide);
        assert!(bottom as f64 <= 5.0 + high);
        shown.draw(vec![text("I", 1.0, [10.0, 0.0], 30.0)]);
        let outline = shown.picture(1.0);
        let [left, top, right, bottom] = outline.ink();
        assert!(right > left + 3 && bottom > top + 15);
        assert_eq!(outline.at((left + right) / 2, (top + bottom) / 2)[3], 0);
        // Nothing of these is in the way of C.
        shown.draw(vec![text("a\0b\nc", FILL, [0.0, 0.0], 0.0)]);
        let one = shown.canvas.measure("ab", 0.0).unwrap();
        let two = shown.canvas.measure("a\0b\nc", 0.0).unwrap();
        assert!(two.0 == one.0 && two.1 > one.1 * 1.5, "{one:?} {two:?}");
    });
}

#[test]
fn a_letter_that_begins_before_its_place_is_whole_at_the_edge() {
    gtk4::test_synced(|| {
        let label = gtk4::Label::new(Some("Jf"));
        let inside = label.clone();
        let shown = Shown::within(60, 30, move |widget| {
            let all = gtk4::Fixed::new();
            all.put(&widget, 20.0, 0.0);
            all.put(&inside, 20.0, 40.0);
            all.upcast()
        });
        let all = shown.window.child().unwrap();
        let text = |text: &str, at: [f64; 2]| Shape::Text {
            color: [Role(2); 2],
            opacity: 1.0,
            width: FILL,
            at,
            size: 0.0,
            text: text.into(),
        };
        let columns = |picture: &Picture, top: usize| {
            let is_ink = |x: usize| (top..top + 30).any(|y| picture.at(x, y)[3] > 0);
            let all: Vec<_> = (0..all.width() as usize).filter(|x| is_ink(*x)).collect();
            (all[0], all[all.len() - 1])
        };
        shown.draw(vec![text("Jf", [0.0, 0.0])]);
        let both = picture(&all, 1.0);
        let of_label = columns(&both, 40);
        assert!(
            of_label.0 < 20,
            "the J of this font begins before its place"
        );
        assert_eq!(columns(&both, 0), of_label);
        for y in 0..label.height() as usize {
            for x in 0..50 {
                assert_near(both.at(x, y), both.at(x, y + 40));
            }
        }
        // As little beyond the end, where the text ends with the canvas.
        let (width, _) = shown.canvas.measure("Jf", 0.0).unwrap();
        shown.draw(vec![text("Jf", [60.0 - width, 0.0])]);
        let (_, right) = columns(&picture(&all, 1.0), 0);
        let expected = 80.0 - width + (of_label.1 - 20) as f64;
        assert!((right as f64 - expected).abs() <= 1.0, "{right} {expected}");
        // What does not fit is cut off, and what is in front of it is not seen.
        shown.draw(vec![
            text("Jan Feb", [-10.0, 0.0]),
            text("Jan Feb", [40.0, 0.0]),
        ]);
        assert_eq!(columns(&picture(&all, 1.0), 0), (20, 79));
    });
}

#[test]
fn it_asks_for_a_drawing_before_it_shows_or_is_given_the_focus() {
    gtk4::test_synced(|| {
        let canvas = crate::platform::Canvas::new().unwrap();
        let widget = canvas.widget();
        let sizes: Rc<RefCell<Vec<[f64; 2]>>> = Rc::default();
        let log = Rc::clone(&sizes);
        let own = Rc::new(canvas);
        let weak = Rc::downgrade(&own);
        let is_animated = Rc::new(Cell::new(true));
        let animated = Rc::clone(&is_animated);
        own.on_frame(Box::new(move || {
            // Whoever is told of this one may call the library.
            let canvas = weak.upgrade().unwrap();
            let view = canvas.view().unwrap();
            log.borrow_mut().push([view.0, view.1]);
            animated.set(view.3);
            canvas.draw(row(&["a", "b"])).unwrap();
        }))
        .unwrap();
        assert!(sizes.borrow().is_empty(), "not within a function");
        own.set_value("b").unwrap();
        assert!(sizes.borrow().is_empty());
        widget.set_size_request(80, 40);
        let window = gtk4::Window::builder()
            .default_width(300)
            .default_height(200)
            .build();
        let all = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        all.append(&widget);
        window.set_child(Some(&all));
        // Nothing has a place yet, but who asks for the focus wants to know who takes it.
        assert!(widget.grab_focus());
        let focus = gtk4::prelude::GtkWindowExt::focus(&window).and_downcast::<Place>();
        assert_eq!(*focus.unwrap().imp().name.borrow(), "b");
        assert_eq!(sizes.take(), [[80.0, 40.0]], "the natural size");
        window.present();
        wait_until("a size", || widget.width() > 0);
        pictures_of(window.upcast_ref(), 2);
        assert_eq!(sizes.take(), [[300.0, 40.0]]);
        // Nobody has seen what was there before.
        assert!(!is_animated.get());
        own.set_value("a").unwrap();
        assert!(sizes.borrow().is_empty());
        pictures_of(window.upcast_ref(), 2);
        assert_eq!(sizes.take(), [[300.0, 40.0]]);
        assert!(is_animated.get());
        window.destroy();
    });
}

#[test]
fn a_drawing_is_wanted_for_a_reason_only() {
    gtk4::test_synced(|| {
        let shown = Shown::new(60, 40);
        let is_outdated = || shown.view().4;
        assert!(is_outdated());
        shown.draw(row(&["a", "b"]));
        pictures(&shown, 5);
        assert!(!is_outdated() && shown.heard.take().is_empty());

        // Not out of the function, but once the loop comes to it.
        shown.canvas.set_value("a").unwrap();
        assert!(is_outdated() && shown.heard.borrow().is_empty());
        pictures(&shown, 2);
        assert_eq!(shown.heard.take(), ["frame"]);
        shown.canvas.set_value("a").unwrap();
        shown.draw(row(&["a", "b"]));
        shown.widget.set_size_request(70, 40);
        wait_until("another size", || !shown.heard.borrow().is_empty());
        assert!(is_outdated() && shown.view().0 == 70.0);
        shown.draw(Vec::new());
        pictures(&shown, 3);
        assert_eq!(shown.heard.take(), ["frame"]);

        // One for each question, with the time of its picture.
        let before = shown.view().2;
        shown.canvas.animate().unwrap();
        shown.canvas.animate().unwrap();
        assert!(shown.heard.borrow().is_empty());
        pictures(&shown, 4);
        assert_eq!(shown.heard.take(), ["frame"]);
        assert!(!is_outdated() && shown.view().2 > before);

        // Hidden on the way, it is told that it is over.
        assert!(shown.view().3);
        shown.canvas.animate().unwrap();
        shown.widget.set_visible(false);
        assert!(shown.heard.borrow().is_empty() && !shown.view().3);
        pictures(&shown, 3);
        assert_eq!(shown.heard.take(), ["frame"]);
        shown.widget.set_visible(true);
        pictures(&shown, 2);
        assert!(shown.view().3 && shown.heard.take().is_empty());

        // The user has switched animations off.
        let settings = shown.widget.settings();
        settings.set_gtk_enable_animations(false);
        assert!(!shown.view().3);
        settings.set_gtk_enable_animations(true);

        // Another font, on which what was measured depends.
        let font = settings.gtk_font_name();
        settings.set_gtk_font_name(Some("DejaVu Sans 17"));
        wait_until("another drawing", || !shown.heard.borrow().is_empty());
        assert!(is_outdated());
        settings.set_gtk_font_name(font.as_deref());

        // Whoever ends the instance hears nothing more.
        shown.heard.take();
        shown.canvas.set_value("b").unwrap();
        shown.canvas.animate().unwrap();
        let Shown { window, heard, .. } = &shown;
        let other = crate::platform::Canvas::new().unwrap();
        other.on_frame(Box::new(|| panic!("it has ended"))).unwrap();
        window.set_child(Some(&other.widget()));
        other.set_value("b").unwrap();
        drop(other);
        pictures(&shown, 3);
        assert!(heard.borrow().len() <= 1);
    });
}

#[test]
fn it_is_out_of_view_where_a_scrolled_view_does_not_show_it() {
    gtk4::test_synced(|| {
        let view = gtk4::ScrolledWindow::new();
        let inside = view.clone();
        let shown = Shown::within(60, 40, move |widget| {
            let all = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            all.append(&widget);
            let below = gtk4::Label::new(None);
            below.set_size_request(10, 2000);
            all.append(&below);
            inside.set_child(Some(&all));
            inside.upcast()
        });
        assert!(!shown.view().3, "it has shown nothing yet");
        shown.draw(row(&["a"]));
        pictures(&shown, 2);
        assert!(shown.view().3);
        let scroll_to = |place: f64| {
            view.vadjustment().set_value(place);
            pictures(&shown, 2);
        };
        scroll_to(20.0);
        assert!(shown.view().3, "a half of it");
        scroll_to(100.0);
        assert!(!shown.view().3);
        scroll_to(0.0);
        assert!(shown.view().3);
    });
}

#[test]
fn the_focus_goes_to_a_part_as_to_an_option_of_a_radio_group() {
    use gtk4::DirectionType::{Down, Left, Right, TabBackward, TabForward, Up};
    gtk4::test_synced(|| {
        let [before, after] = [(); 2].map(|()| gtk4::Button::with_label("Other"));
        let others = [before.clone(), after.clone()];
        let shown = Shown::within(100, 40, move |widget| {
            let all = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            all.append(&others[0]);
            all.append(&widget);
            all.append(&others[1]);
            all.upcast()
        });
        let nobody = (None, false);
        // Without a part it is passed over.
        before.grab_focus();
        assert_eq!(shown.move_focus(TabForward), None);
        assert!(after.is_focus() && !shown.widget.grab_focus());

        shown.draw(row(&["a", "b", "c"]));
        shown.heard.take();
        // To the first if none is chosen, also from behind, which chooses nothing.
        assert_eq!(shown.move_focus(TabBackward).as_deref(), Some("a"));
        assert!(shown.heard.borrow().is_empty());
        shown.move_focus(TabBackward);
        assert!(before.is_focus());
        shown.canvas.set_value("b").unwrap();
        assert_eq!(shown.focus(), nobody);
        assert_eq!(shown.move_focus(TabForward).as_deref(), Some("b"));

        // The arrows choose, and stay at the ends.
        shown.heard.take();
        for (key, expected) in [
            (Right, "c"),
            (Down, "c"),
            (Left, "b"),
            (Up, "a"),
            (Left, "a"),
        ] {
            assert_eq!(shown.move_focus(key).as_deref(), Some(expected));
            assert!(shown.canvas.is_chosen(expected).unwrap());
        }
        let heard = shown.heard.take();
        let choices: Vec<_> = heard.iter().filter(|one| *one != "frame").collect();
        assert_eq!(choices, ["c", "b", "a"]);
        // It follows what the application chooses.
        shown.canvas.set_value("c").unwrap();
        assert_eq!(shown.focus().0.as_deref(), Some("c"));
        // With other parts it stays in the canvas, on the first if the chosen one is gone.
        shown.draw(row(&["z", "c"]));
        assert_eq!(shown.focus().0.as_deref(), Some("c"));
        shown.draw(row(&["z", "y"]));
        assert_eq!(shown.focus().0.as_deref(), Some("z"));
        shown.draw(Vec::new());
        assert_eq!(shown.focus(), nobody);
        assert!(gtk4::prelude::RootExt::focus(&shown.window).is_none());

        // A name that comes twice, or is none, is one part or none.
        shown.draw(row(&["a", "a", "", "b"]));
        after.grab_focus();
        shown.canvas.set_value("a").unwrap();
        assert_eq!(shown.move_focus(TabBackward).as_deref(), Some("a"));
        assert_eq!(shown.move_focus(Right).as_deref(), Some("b"));
        assert_eq!(shown.canvas.parts().len(), 4, "for the developer");
        shown.widget.set_sensitive(false);
        assert_eq!(shown.focus(), nobody);
        assert!(!shown.widget.grab_focus());
    });
}

/// The number that a screen reader is told of a part, if it is that.
fn is_told(part: &Place, relation: gtk4::AccessibleRelation, number: i32) -> bool {
    use glib::translate::{IntoGlib as _, ToGlibPtr as _};
    let part: &gtk4::Accessible = part.upcast_ref();
    // SAFETY: the part is alive, such a relation has one number as its value, and the answer
    // is ours to free.
    #[allow(unsafe_code)]
    unsafe {
        let part = part.to_glib_none();
        let relation = relation.into_glib();
        let wrong = gtk4::ffi::gtk_test_accessible_check_relation(part.0, relation, number);
        let is_right = wrong.is_null();
        glib::ffi::g_free(wrong.cast());
        is_right
    }
}

#[test]
fn a_screen_reader_is_told_the_place_of_a_part_and_their_number() {
    use gtk4::AccessibleRelation::{PosInSet, SetSize};
    gtk4::test_synced(|| {
        let shown = Shown::new(100, 40);
        // More, fewer, and as many in another order.
        for names in [&["a", "b", "c"][..], &["b"], &["c", "a"], &["a", "c"]] {
            shown.draw(row(names));
            let layer = shown.widget.first_child().unwrap();
            assert_eq!(layer.accessible_role(), gtk4::AccessibleRole::RadioGroup);
            let mut child = layer.first_child();
            for (place, name) in (1..).zip(names) {
                let part = child.unwrap().downcast::<Place>().unwrap();
                assert_eq!(part.name(), **name);
                assert!(is_told(&part, PosInSet, place) && !is_told(&part, PosInSet, 9));
                assert!(is_told(&part, SetSize, names.len() as i32));
                child = part.next_sibling();
            }
            assert!(child.is_none());
        }
    });
}

#[test]
fn the_ring_is_around_the_part_with_the_focus() {
    gtk4::test_synced(|| {
        let shown = Shown::new(100, 40);
        shown.draw(vec![
            part("a", [0.0, 0.0, 10.0, 10.0]),
            part("b", [30.5, 10.0, 20.0, 15.0]),
        ]);
        shown.canvas.set_value("b").unwrap();
        pictures(&shown, 2);
        assert_eq!(shown.picture(2.0).ink()[2..], [0, 0]);
        shown.move_focus(gtk4::DirectionType::TabForward);
        gtk4::prelude::GtkWindowExt::set_focus_visible(&shown.window, true);
        wait_until("the window to be active", || {
            // Without a window manager nobody says so.
            shown.focus().0.is_some()
        });
        pictures(&shown, 2);
        assert!(shown.focus().1);
        assert_eq!(shown.picture(2.0).ink(), [55, 14, 107, 56]);
        // As with a control of GTK, not after a click.
        gtk4::prelude::GtkWindowExt::set_focus_visible(&shown.window, false);
        pictures(&shown, 2);
        assert_eq!(shown.picture(2.0).ink()[2..], [0, 0]);
    });
}

#[test]
fn the_largest_numbers_leave_the_rest_of_the_drawing() {
    gtk4::test_synced(|| {
        let shown = Shown::new(100, 60);
        let (color, opacity, most) = ([Rgba(0x00ff_00ff); 2], 1.0, 16_777_216.0);
        let small = || filled(RED, 1.0, [90.0, 50.0, 10.0, 10.0]);
        let is_there = |shape: Shape| {
            shown.draw(vec![shape.clone(), small()]);
            assert_eq!(shown.picture(1.0).at(95, 58), [255, 0, 0, 255], "{shape:?}");
        };
        for far in [most, -most] {
            for width in [FILL, most] {
                let points = vec![[far, far], [0.0, far], [far, 0.0]];
                is_there(Shape::RoundRect {
                    color,
                    opacity,
                    width,
                    frame: [far, far, most, most],
                    radius: most,
                });
                is_there(Shape::Circle {
                    color,
                    opacity,
                    width,
                    center: [far, far],
                    radius: most,
                });
                is_there(Shape::Polygon {
                    color,
                    opacity,
                    width,
                    points,
                });
            }
            is_there(part("a", [far, far, most, most]));
        }
        // More than Pango can count, which measures it wrongly.
        for text in ["ab".to_owned(), "wide ".repeat(400)] {
            is_there(Shape::Text {
                color,
                opacity,
                width: FILL,
                at: [0.0, 0.0],
                size: 8_192.0,
                text,
            });
        }
    });
}
