//! When the function of a canvas draws, and which line an error in it names. Without a
//! screen, where a canvas is 300 by 150 pixels large.
#![cfg(not(feature = "widget"))]
#![allow(clippy::unwrap_used)]

use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use nativane::headless::Headless;
use nativane::untyped::{Action, Application, NodeId, PropertyId, Value};
use nativane::{App, Error, State, Ui};
use nativane_canvas::{Canvas, Color, Pen, Rect, canvas};

struct Running {
    app: Application,
    headless: Headless,
    errors: Rc<RefCell<Vec<Error>>>,
}

impl Running {
    fn turn(&self) {
        self.headless.run().unwrap();
    }

    /// Line, type, method and reason of each error.
    fn errors(&self) -> Vec<String> {
        let errors = self.errors.take();
        let text = |error: &Error| {
            assert!(error.location.file().ends_with("tests/pen.rs"), "{error}");
            let (line, of, method) = (error.location.line(), error.receiver, error.method);
            format!("{line} {of}.{method}: {}", error.source)
        };
        errors.iter().map(text).collect()
    }

    fn parts(&self, canvas: Canvas) -> Vec<(String, f64)> {
        let parts = self.app.parts(id(canvas)).unwrap().unwrap().parts;
        let part = |part: nativane::Part| (part.name, part.frame.width);
        parts.into_iter().map(part).collect()
    }
}

fn id(canvas: Canvas) -> NodeId {
    canvas.node_id().unwrap()
}

/// An application with what `build` returns, after its first turn.
fn start<T>(build: impl FnOnce(Ui) -> T) -> (Running, T) {
    let errors: Rc<RefCell<Vec<Error>>> = Rc::default();
    let log = Rc::clone(&errors);
    let mut made = None;
    let (app, headless) = App::new("dev.nativane.Test")
        .on_error(move |error| log.borrow_mut().push(error.clone()))
        .start_headless(|ui| made = Some(build(ui)))
        .unwrap();
    headless.run().unwrap();
    let running = Running {
        app,
        headless,
        errors,
    };
    (running, made.unwrap())
}

/// How often something was drawn since the last question.
type Count = Rc<Cell<usize>>;

fn counted(ui: Ui, width: State<f64>) -> (Canvas, Count) {
    let count = Count::default();
    let drawn = Rc::clone(&count);
    let new = canvas(ui, width, move |pen, width| {
        drawn.set(drawn.get() + 1);
        assert_eq!((pen.width(), pen.height()), (300.0, 150.0));
        for name in ["a", "b"] {
            let wide = if pen.part(name, "", Rect::default()) {
                2.0
            } else {
                1.0
            };
            pen.part(
                &format!("{name} drawn"),
                "",
                Rect::new(0.0, 0.0, wide * width, 1.0),
            );
        }
    });
    (new, count)
}

fn names(parts: &[(String, f64)]) -> Vec<(&str, f64)> {
    parts
        .iter()
        .map(|(name, width)| (&**name, *width))
        .collect()
}

#[test]
fn it_draws_when_something_has_changed_and_not_else() {
    let (running, (width, chosen, other, [first, second])) = start(|ui| {
        let (width, chosen) = (ui.state(3.0), ui.state(String::from("a")));
        let other = ui.state(0);
        let canvases = [counted(ui, width), counted(ui, width)];
        canvases[0]
            .0
            .value(chosen)
            .on_change(move |name| chosen.set(name));
        ui.window()
            .child(ui.row().children([canvases[0].0, canvases[1].0]));
        (width, chosen, other, canvases)
    });
    let ((first, count), (second, second_count)) = (first, second);
    running.turn();
    count.set(0);
    second_count.set(0);
    let shown = running.parts(first);
    assert_eq!(
        names(&shown)[1..],
        [("a drawn", 6.0), ("b", 0.0), ("b drawn", 3.0)]
    );

    // Nothing of it.
    width.set(3.0);
    chosen.set("a".into());
    other.set(1);
    running.turn();
    assert_eq!((count.take(), second_count.take()), (0, 0));

    // Two canvases follow one state.
    width.set(4.0);
    running.turn();
    assert_eq!((count.take(), second_count.take()), (1, 1));
    assert_eq!(names(&running.parts(second))[1], ("a drawn", 4.0));

    // The user chooses, and the state with that. One drawing shows it.
    let click = Action::ClickPart("b".into());
    running.app.perform(id(first), &click).unwrap();
    running.turn();
    assert_eq!((count.take(), second_count.take()), (1, 0));
    assert_eq!(chosen.get(), "b");
    assert_eq!(names(&running.parts(first))[3], ("b drawn", 8.0));
    // The application does.
    chosen.set("a".into());
    running.turn();
    assert_eq!(names(&running.parts(first))[1], ("a drawn", 8.0));
    assert!(count.take() >= 1);
    assert_eq!(running.errors(), [""; 0]);
}

#[test]
fn a_choice_that_no_handler_takes_over_is_undone() {
    let (running, (first, chosen)) = start(|ui| {
        let chosen = ui.state(String::from("a"));
        let (new, _) = counted(ui, ui.state(1.0));
        ui.window().child(new.value(chosen));
        (new, chosen)
    });
    let value = || {
        running
            .app
            .property(id(first), PropertyId::HostedValue)
            .unwrap()
    };
    for _ in 0..2 {
        let action = Action::SetValue("b".into());
        running.app.perform(id(first), &action).unwrap();
        running.turn();
        assert_eq!((value(), chosen.get()), (Value::from("a"), "a".into()));
        assert_eq!(names(&running.parts(first))[1], ("a drawn", 2.0));
    }
}

/// A canvas whose drawing is wrong unless the state is 0, and what an error then says.
fn wrong(draw: impl FnMut(&mut Pen) + 'static) -> Vec<String> {
    let mut draw = draw;
    let (running, (new, state)) = start(|ui| {
        let state = ui.state(0);
        let new = canvas(ui, state, move |pen, state| match state {
            0 => _ = pen.part("before", "", Rect::default()),
            _ => {
                pen.part("after", "", Rect::default());
                draw(pen);
            }
        });
        ui.window().child(new);
        (new, state)
    });
    state.set(1);
    running.turn();
    assert_eq!(names(&running.parts(new)), [("before", 0.0)], "it stays");
    // And all goes on.
    state.set(0);
    running.turn();
    let errors = running.errors();
    // Told of once for each drawing.
    state.set(2);
    running.turn();
    assert_eq!(running.errors(), errors);
    errors
}

#[test]
fn an_error_in_a_drawing_names_the_line_and_the_drawing_before_stays() {
    let nan = f64::NAN;
    let line = line!() + 1;
    let errors = wrong(move |pen| pen.fill(Color::Text).circle(1.0, nan, 1.0));
    assert_eq!(
        errors,
        [format!("{line} Pen.circle: NaN is no number to draw with")]
    );

    // The first of them alone, as others often follow from it.
    let line = line!() + 2;
    let errors = wrong(move |pen| {
        let high = pen.glide("high", 1.0 / 0.0, 0.2);
        pen.fill(Color::Text).rect(Rect::new(0.0, 0.0, 1.0, high));
    });
    assert_eq!(
        errors,
        [format!("{line} Pen.glide: inf is no number to draw with")]
    );

    let line = line!() + 3;
    let errors = wrong(|pen| {
        pen.glide("high", 1.0, 0.2);
        pen.glide("high", 2.0, 0.2);
    });
    let why = "the name \"high\" has two values in this drawing";
    assert_eq!(errors, [format!("{line} Pen.glide: {why}")]);

    let odd = Color::Own(0xff, 0xff00_00ff);
    let line = line!() + 1;
    let errors = wrong(move |pen| pen.stroke(odd, 1.0).text(0.0, 0.0, ""));
    let why = "0xff0000ff is no colour of the form 0xRRGGBB";
    assert_eq!(errors, [format!("{line} Pen.text: {why}")]);

    let line = line!() + 1;
    let errors = wrong(|pen| pen.text_size(-1.0));
    assert_eq!(
        errors,
        [format!(
            "{line} Pen.text_size: a font cannot have the size -1"
        )]
    );

    // More than a platform can draw, which would show nothing at all.
    let most = 16_777_216.0;
    let line = line!() + 3;
    let errors = wrong(move |pen| {
        pen.fill(Color::Text).circle(-most, most, most);
        pen.fill(Color::Text).circle(0.0, 0.0, 1e39);
    });
    let why = "1000000000000000000000000000000000000000 is too large to draw with: a place or a \
               size is at most 16777216";
    assert_eq!(errors, [format!("{line} Pen.circle: {why}")]);
    let line = line!() + 1;
    let errors = wrong(move |pen| _ = pen.part("a", "", Rect::new(-most - 2.0, 0.0, 1.0, 1.0)));
    let why = "-16777218 is too large to draw with: a place or a size is at most 16777216";
    assert_eq!(errors, [format!("{line} Pen.part: {why}")]);
    let line = line!() + 1;
    let errors = wrong(move |pen| pen.stroke(Color::Text, 1e8).polyline(&[(0.0, 0.0)]));
    let why = "100000000 is too large to draw with: a place or a size is at most 16777216";
    assert_eq!(errors, [format!("{line} Pen.polyline: {why}")]);
    let line = line!() + 3;
    let errors = wrong(|pen| {
        pen.text_size(8192.0);
        pen.text_size(1e10);
    });
    let why = "a font cannot have the size 10000000000: it is at most 8192";
    assert_eq!(errors, [format!("{line} Pen.text_size: {why}")]);

    // What lies in the numbers themselves, not in a small window.
    let (running, _) = start(|ui| {
        let new = canvas(ui, ui.state(()), |pen, ()| {
            let bar = Rect::new(0.0, 0.0, -8.0, -1.0);
            pen.part("bar", "", bar);
            pen.fill(Color::Accent.opacity(7.0)).round_rect(bar, -1.0);
            let line = pen.stroke(Color::Accent, -1.0);
            line.circle(0.0, 0.0, -1.0);
            line.polygon(&[]);
            // The size of the pen within the call of a shape.
            let right = pen.fill(Color::Text);
            right.rect(Rect::new(pen.width() - 10.0, 0.0, 10.0, pen.height()));
            // Of any size, as it is no place.
            assert_eq!(pen.glide("sold", 1e300, 0.2), 1e300);
            pen.text_size(20.0);
            assert!(pen.measure("wide").width > 20.0);
        });
        ui.window().child(new);
    });
    assert_eq!(running.errors(), [""; 0]);
}

#[test]
fn a_state_that_is_read_in_a_drawing_or_set_there_is_an_error() {
    let mut line = 0;
    let (running, (first, second)) = start(|ui| {
        let (first, second) = (ui.state(1), ui.state(1));
        line = line!() + 1;
        let new = canvas(ui, first, move |_, value| {
            assert_eq!(*value, first.get(), "its own may be read");
            second.get();
            second.set(5);
        });
        ui.window().child(new);
        (first, second)
    });
    let errors = running.errors();
    let [read, set] = &errors[..] else {
        panic!("{errors:?}");
    };
    let expected = "this state is read but is no input: name it with `combine`";
    assert_eq!(read, &format!("{line} Canvas.draw: {expected}"));
    assert!(
        set.starts_with(&format!("{} State.set: ", line + 3)),
        "{set}"
    );
    assert_eq!(second.get(), 1);

    // Each line is told of once.
    first.set(2);
    running.turn();
    assert_eq!(running.errors().len(), 1, "the state that is set");
}

#[test]
fn nothing_is_drawn_after_the_end() {
    let (running, (width, new, count)) = start(|ui| {
        let width = ui.state(1.0);
        let (new, count) = counted(ui, width);
        ui.window().child(new);
        (width, new, count)
    });
    count.set(0);
    new.destroy();
    width.set(2.0);
    running.turn();
    assert_eq!(count.get(), 0);
    assert_eq!(running.errors(), [""; 0]);
}

#[test]
fn a_drawing_that_destroys_its_canvas_is_an_error_at_the_line_of_the_application() {
    let mut line = 0;
    let (running, state) = start(|ui| {
        let state = ui.state(0);
        let own: Rc<Cell<Option<Canvas>>> = Rc::default();
        let made = Rc::clone(&own);
        line = line!() + 1;
        let new = canvas(ui, state, move |pen, state| {
            if *state > 0 {
                own.take().unwrap().destroy();
                // What the pen does after it is no other error.
                assert!(!pen.part("a", "", Rect::default()));
                assert_eq!(pen.measure("a"), nativane_canvas::Size::default());
            }
            pen.fill(Color::Text).circle(0.0, 0.0, 1.0);
        });
        made.set(Some(new));
        ui.window().child(new);
        state
    });
    assert_eq!(running.errors(), [""; 0]);
    state.set(1);
    running.turn();
    let errors = running.errors();
    let [error] = &errors[..] else {
        panic!("{errors:?}");
    };
    let why = "the drawing has destroyed its canvas";
    assert_eq!(error, &format!("{line} Canvas.draw: {why}"));
    // It is over, without another one.
    state.set(2);
    running.turn();
    assert_eq!(running.errors(), [""; 0]);
}

#[derive(Clone, Copy, Debug)]
enum Step {
    Wrong,
    OtherWrong,
    End,
    Panic,
}

#[derive(Clone, Copy)]
enum Told {
    /// The wrong call of [`Step::Wrong`].
    Wrong,
    /// That the drawing has destroyed its canvas.
    End,
    Nothing,
}

/// The same table as in the tests of the other languages. A panic in Rust is not told as an
/// error: it goes on.
#[test]
fn a_drawing_tells_the_first_error_only() {
    use Step::{End, OtherWrong, Panic, Wrong};
    let cases: [(&[Step], Told); 10] = [
        (&[Wrong], Told::Wrong),
        (&[Wrong, OtherWrong], Told::Wrong),
        (&[Wrong, End], Told::Wrong),
        (&[End, Wrong], Told::Wrong),
        (&[Wrong, Panic], Told::Wrong),
        (&[Wrong, End, Panic], Told::Wrong),
        (&[End, Wrong, Panic], Told::Wrong),
        (&[End], Told::End),
        (&[End, Panic], Told::Nothing),
        (&[Panic], Told::Nothing),
    ];
    for (steps, told) in cases {
        let (mut made, wrong_at) = (0, Rc::new(Cell::new(0)));
        let (running, (state, new, good)) = start(|ui| {
            let state = ui.state(0);
            let own: Rc<Cell<Option<Canvas>>> = Rc::default();
            let (mine, at) = (Rc::clone(&own), Rc::clone(&wrong_at));
            made = line!() + 1;
            let new = canvas(ui, state, move |pen, state| {
                pen.part(&state.to_string(), "", Rect::default());
                if *state != 1 {
                    return;
                }
                for step in steps {
                    match step {
                        Wrong => {
                            at.set(line!() + 1);
                            pen.text_size(-1.0);
                        }
                        OtherWrong => pen.fill(Color::Text).circle(0.0, 0.0, f64::NAN),
                        End => mine.take().unwrap().destroy(),
                        Panic => panic!("as the test wants it"),
                    }
                }
            });
            own.set(Some(new));
            // One that draws well whatever became of the other one.
            let good = canvas(ui, state, |pen, state| {
                pen.part(&state.to_string(), "", Rect::default());
            });
            ui.window().child(new);
            ui.window().child(good);
            (state, new, good)
        });
        state.set(1);
        let outcome = catch_unwind(AssertUnwindSafe(|| running.turn()));
        let panics = steps.iter().any(|step| matches!(step, Panic));
        assert_eq!(outcome.is_err(), panics, "{steps:?}");
        running.turn();
        let expected = match told {
            Told::Wrong => vec![format!(
                "{} Pen.text_size: a font cannot have the size -1",
                wrong_at.get()
            )],
            Told::End => vec![format!(
                "{made} Canvas.draw: the drawing has destroyed its canvas"
            )],
            Told::Nothing => Vec::new(),
        };
        assert_eq!(running.errors(), expected, "{steps:?}");
        state.set(2);
        running.turn();
        assert_eq!(running.errors(), [""; 0], "{steps:?}");
        assert_eq!(names(&running.parts(good)), [("2", 0.0)], "{steps:?}");
        if !steps.iter().any(|step| matches!(step, End)) {
            assert_eq!(names(&running.parts(new)), [("2", 0.0)], "{steps:?}");
        }
    }
}
