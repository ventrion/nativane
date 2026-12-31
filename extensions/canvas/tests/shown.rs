//! What a user sees and reaches of a canvas with GTK4: the first picture, the first focus, a
//! new size, and what lies beside it.
#![cfg(all(target_os = "linux", feature = "widget"))]
#![allow(clippy::unwrap_used)]

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use nativane::gtk::gtk4::glib::{self, MainContext};
use nativane::gtk::gtk4::prelude::*;
use nativane::gtk::gtk4::{self, Window};
use nativane::{App, Column, Running, State, Ui};
use nativane_canvas::{Color, Pen, Rect, canvas};

mod user;
use user::User;

fn wait_until(what: &str, mut is_so: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    // So that the loop wakes to look at the time.
    let alarm = glib::timeout_add_local(Duration::from_millis(100), || glib::ControlFlow::Continue);
    while !is_so() {
        assert!(Instant::now() < deadline, "waited in vain for {what}");
        MainContext::default().iteration(true);
    }
    alarm.remove();
}

fn window(title: &str) -> Option<Window> {
    let all = Window::list_toplevels().into_iter();
    let mut all = all.filter_map(|one| one.downcast::<Window>().ok());
    all.find(|one| one.is_mapped() && one.title().as_deref() == Some(title))
}

/// Lets the clock of the window make so many pictures, and the loop do the rest.
fn pictures(of: &Window, count: usize) {
    let left = Rc::new(RefCell::new(count));
    let now = Rc::clone(&left);
    of.add_tick_callback(move |_, _| {
        let mut left = now.borrow_mut();
        *left -= 1;
        match *left {
            0 => glib::ControlFlow::Break,
            _ => glib::ControlFlow::Continue,
        }
    });
    wait_until("pictures", || *left.borrow() == 0);
    while MainContext::default().iteration(false) {}
}

/// An application, once its window is there, which is so high.
fn start<T>(title: &str, build: impl FnOnce(Ui) -> T) -> (Running, T, Window) {
    let mut made = None;
    let running = App::new("dev.nativane.Shown")
        .on_error(|error| panic!("{error}"))
        .start(|ui| made = Some(build(ui)))
        .unwrap();
    wait_until("the window", || window(title).is_some());
    (running, made.unwrap(), window(title).unwrap())
}

fn end(running: Running, title: &str) {
    running.quit();
    wait_until("the end", || window(title).is_none());
}

/// What has the focus in a window: the name of a part, or the type of another widget.
fn focus(of: &Window) -> String {
    let Some(focus) = gtk4::prelude::GtkWindowExt::focus(of) else {
        return "nobody".to_owned();
    };
    match focus.type_().name() {
        "NativaneCanvasPart" => "a part".to_owned(),
        other => other.to_owned(),
    }
}

/// Two parts, which show themselves.
fn two(pen: &mut Pen, _: &()) {
    for (x, name) in [(5.0, "a"), (60.0, "b")] {
        let frame = Rect::new(x, 5.0, 40.0, 40.0);
        let color = match pen.part(name, name, frame) {
            true => Color::Accent,
            false => Color::Muted,
        };
        pen.fill(color).rect(frame);
    }
}

fn nothing_to_choose(pen: &mut Pen, _: &()) {
    pen.fill(Color::Muted).circle(10.0, 10.0, 5.0);
}

/// The first widget of this type, in the order of the tree.
fn find(within: &gtk4::Widget, name: &str) -> Option<gtk4::Widget> {
    if within.type_().name() == name {
        return Some(within.clone());
    }
    let mut next = within.first_child();
    while let Some(child) = next {
        if let Some(found) = find(&child, name) {
            return Some(found);
        }
        next = child.next_sibling();
    }
    None
}

/// The mouse of a user at the canvas of a window, whose places it takes.
struct Mouse {
    user: User,
    canvas: [f64; 2],
    height: f64,
}

impl Mouse {
    fn at(window: &Window) -> Mouse {
        let canvas = find(window.upcast_ref(), "NativaneCanvas").unwrap();
        let content = window.child().unwrap();
        let place = canvas.compute_bounds(&content).unwrap();
        Mouse {
            user: User::at(std::process::id()),
            canvas: [place.x().into(), place.y().into()],
            height: content.height().into(),
        }
    }

    fn click(&self, x: f64, y: f64) {
        self.hold(x, y);
        self.let_go(x, y);
    }

    fn hold(&self, x: f64, y: f64) {
        let [left, top] = self.canvas;
        self.user.hold([left + x, top + y], self.height);
    }

    fn let_go(&self, x: f64, y: f64) {
        let [left, top] = self.canvas;
        self.user.let_go([left + x, top + y], self.height);
    }
}

#[test]
fn what_lies_beyond_the_canvas_takes_no_click() {
    gtk4::test_synced(|| {
        let title = "Beside";
        let (running, (clicked, chosen), window) = start(title, |ui| {
            let (clicked, chosen) = (ui.state(String::new()), ui.state(String::new()));
            let button = |name: &'static str| {
                let click = move || clicked.update(|all| all.push_str(name));
                ui.button().text(name).on_click(click)
            };
            let large = canvas(ui, ui.state(()), |pen, ()| {
                pen.part("all", "All", Rect::new(-150.0, -150.0, 400.0, 360.0));
            });
            large
                .value(chosen)
                .on_change(move |name| chosen.set(name))
                .width(100)
                .height(60);
            let middle = ui.row();
            middle.child(button("left").width(80).height(60));
            middle.child(large);
            middle.child(button("right").width(80).height(60));
            let all = ui.column();
            all.child(button("above").width(260).height(40));
            all.child(middle);
            all.child(button("below").width(260).height(40));
            ui.window().title(title).child(all);
            (clicked, chosen)
        });
        pictures(&window, 3);
        let mouse = Mouse::at(&window);
        for (x, y, name) in [
            (50.0, -4.0, "above"),
            (50.0, 64.0, "below"),
            (-4.0, 30.0, "left"),
            (104.0, 30.0, "right"),
        ] {
            mouse.click(x, y);
            pictures(&window, 3);
            assert_eq!((clicked.get(), chosen.get()), (name.into(), String::new()));
            clicked.set(String::new());
        }
        // Nor is it chosen where the button is let go, or was pressed, beside the canvas.
        for [from, to] in [[50.0, 104.0], [104.0, 50.0]] {
            mouse.hold(from, 30.0);
            mouse.let_go(to, 30.0);
            pictures(&window, 3);
            assert_eq!(
                (clicked.get(), chosen.get()),
                (String::new(), String::new())
            );
        }
        mouse.click(96.0, 56.0);
        wait_until("the choice", || chosen.get() == "all");
        end(running, title);
    });
}

#[test]
fn a_click_counts_for_the_name_that_was_pressed() {
    gtk4::test_synced(|| {
        let title = "Shifts";
        let (running, (names, chosen), window) = start(title, |ui| {
            let (names, chosen) = (ui.state(vec!["a", "b"]), ui.state(String::new()));
            // Each 40 wide, one beside the other.
            let row = canvas(ui, names, |pen, names| {
                for (at, name) in names.iter().enumerate() {
                    pen.part(name, name, Rect::new(at as f64 * 40.0, 0.0, 40.0, 40.0));
                }
            });
            row.value(chosen)
                .on_change(move |name| chosen.set(name))
                .width(120)
                .height(40);
            ui.window().title(title).child(ui.column().child(row));
            (names, chosen)
        });
        pictures(&window, 3);
        let mouse = Mouse::at(&window);
        let while_held = |now: Vec<&'static str>, x: f64| {
            names.set(vec!["a", "b"]);
            chosen.set(String::new());
            pictures(&window, 3);
            mouse.hold(10.0, 20.0);
            pictures(&window, 3);
            names.set(now);
            pictures(&window, 3);
            mouse.let_go(x, 20.0);
            pictures(&window, 3);
            chosen.get()
        };
        assert_eq!(while_held(vec!["b", "a"], 10.0), "", "another one is there");
        assert_eq!(while_held(vec!["c", "a", "b"], 50.0), "a", "it has moved");
        assert_eq!(while_held(vec!["a", "b"], 10.0), "a");
        assert_eq!(while_held(vec!["b"], 10.0), "", "it is gone");
        end(running, title);
    });
}

type Draw = fn(&mut Pen, &());

/// The buttons of a question, of which the primary one gets the first focus.
fn keep_or_delete(ui: Ui, all: Column) {
    let delete = ui.button().text("Delete").primary(true);
    all.child(ui.button().text("Keep")).child(delete);
}

/// What has the focus, as [`focus`] says, or the text of a Button.
fn focused(of: &Window) -> String {
    let button = gtk4::prelude::GtkWindowExt::focus(of).and_downcast::<gtk4::Button>();
    let label = button.and_then(|button| button.label());
    // Nativane has marks for the direction around it.
    let plain = |label: gtk4::glib::GString| label.replace(|one: char| !one.is_alphabetic(), "");
    label.map_or_else(|| focus(of), plain)
}

#[test]
fn it_takes_the_first_focus_of_a_dialog() {
    gtk4::test_synced(|| {
        let title = "Behind";
        type Work = Box<dyn FnOnce()>;
        let work: Rc<RefCell<Option<Work>>> = Rc::default();
        let next = Rc::clone(&work);
        // Opens a Dialog with a canvas for each of these, and then other controls.
        let dialog = |ui: Ui, title: &str, drawings: &[Draw], is_question: bool| {
            let all = ui.column();
            for draw in drawings {
                all.child(canvas(ui, ui.state(()), *draw).width(120).height(50));
            }
            match is_question {
                true => keep_or_delete(ui, all),
                false => _ = all.child(ui.text_input().width(200)),
            }
            ui.dialog().title(title).child(all)
        };
        // With what they draw, whether there are buttons below, and what gets the focus.
        let kinds: [(&str, &'static [Draw], bool, &str); 6] = [
            ("Parts", &[two], false, "a part"),
            ("No parts", &[nothing_to_choose], false, "GtkText"),
            ("Question", &[nothing_to_choose], true, "Delete"),
            (
                "Two",
                &[nothing_to_choose, nothing_to_choose],
                true,
                "Delete",
            ),
            ("Later parts", &[nothing_to_choose, two], true, "a part"),
            ("Parts in question", &[two], true, "a part"),
        ];
        let (running, (ui, main, early), behind) = start(title, |ui| {
            let open = move || {
                let work = next.take();
                work.into_iter().for_each(|work| work());
            };
            let main = ui.window().title(title).width(300).height(200);
            main.child(ui.button().text("Open").on_click(open));
            let early = kinds
                .map(|(title, drawings, is_question, _)| dialog(ui, title, drawings, is_question));
            (ui, main, early)
        });
        pictures(&behind, 2);
        let in_a_handler = |handler: Work| {
            work.replace(Some(handler));
            let button = find(behind.upcast_ref(), "GtkButton").unwrap();
            button.downcast::<gtk4::Button>().unwrap().emit_clicked();
        };
        let expect = |title: &str, expected: &str, when: &str| {
            wait_until("the dialog", || window(title).is_some());
            let shown = window(title).unwrap();
            pictures(&shown, 3);
            assert_eq!(focused(&shown), expected, "{title}, {when}");
            shown.close();
            wait_until("the end of it", || window(title).is_none());
        };
        for ((title, drawings, is_question, expected), early) in kinds.into_iter().zip(early) {
            early.open(main);
            expect(title, expected, "made before");
            // As most are: made and opened in one turn.
            in_a_handler(Box::new(move || {
                dialog(ui, title, drawings, is_question).open(main);
            }));
            expect(title, expected, "made in a handler");
        }

        // The question of the platform has its own first focus, also if what it is over is made
        // in the same turn, and leaves the right one behind.
        in_a_handler(Box::new(move || {
            let below = dialog(ui, "Below", &[nothing_to_choose], true);
            below.open(main);
            let message = ui.message().title("Erase all?");
            message.confirm("Erase").cancel("Stop").open(below);
        }));
        wait_until("both", || window("Below").is_some());
        let below = window("Below").unwrap();
        let question = || {
            let all = Window::list_toplevels().into_iter();
            let mut all = all.filter_map(|one| one.downcast::<Window>().ok());
            all.find(|one| one.is_mapped() && *one != below && *one != behind)
        };
        wait_until("the question", || question().is_some());
        let asked = question().unwrap();
        pictures(&asked, 3);
        assert_eq!(focused(&asked), "Erase");
        let erase = gtk4::prelude::GtkWindowExt::focus(&asked).unwrap();
        erase.downcast::<gtk4::Button>().unwrap().emit_clicked();
        wait_until("the answer", || question().is_none());
        expect("Below", "Delete", "after the question");
        end(running, title);
    });
}

#[test]
fn it_takes_the_focus_that_it_is_given_while_the_interface_is_built() {
    gtk4::test_synced(|| {
        let title = "Focus";
        for grows in [false, true] {
            let (running, _, window) = start(title, |ui| {
                let new = canvas(ui, ui.state(()), two);
                match grows {
                    true => new.width(120).grow(1.0),
                    false => new.width(120).height(50),
                };
                let all = ui.column().child(ui.text_input()).child(new);
                ui.window().title(title).width(300).height(200).child(all);
                new.focus();
            });
            pictures(&window, 3);
            assert_eq!(focus(&window), "a part", "grows: {grows}");
            end(running, title);
        }
        // Not if there is nothing to choose, and not if another one is asked for later.
        let (running, _, window) = start(title, |ui| {
            let (empty, new) = (ui.state(()), canvas(ui, ui.state(()), two));
            let input = ui.text_input();
            let empty = canvas(ui, empty, nothing_to_choose).width(50).height(50);
            let all = ui.column().child(new.width(120).height(50));
            all.child(input).child(empty);
            ui.window().title(title).child(all);
            new.focus();
            input.focus();
        });
        pictures(&window, 3);
        assert_eq!(focus(&window), "GtkText");
        end(running, title);
    });
}

const BLUE: Color = Color::Own(0x0000ff, 0x0000ff);
const GREEN: Color = Color::Own(0x00ff00, 0x00ff00);

/// How many pixels of a picture are blue, and up to where, counted from 1, it is green.
fn blue_and_green(user: &User) -> (usize, usize, usize) {
    let (width, data) = user.sees();
    let (mut blue, mut green) = (0, 0);
    for (at, pixel) in data.as_chunks::<4>().0.iter().enumerate() {
        match pixel[..3] {
            [0xff, 0, 0] => blue += 1,
            [0, 0xff, 0] => green = green.max(at % width + 1),
            _ => {}
        }
    }
    (width, blue, green)
}

#[test]
fn no_picture_is_without_the_drawing_or_has_that_of_another_size() {
    gtk4::test_synced(|| {
        let title = "Pictures";
        let drawn = Rc::new(RefCell::new(0));
        let count = Rc::clone(&drawn);
        let mut made = None;
        let running = App::new("dev.nativane.Shown")
            .on_error(|error| panic!("{error}"))
            .start(|ui| {
                let level = ui.state(40.0);
                let new = canvas(ui, level, move |pen, level| {
                    *count.borrow_mut() += 1;
                    pen.fill(BLUE).rect(Rect::new(20.0, 10.0, *level, 40.0));
                    let right = Rect::new(pen.width() - 10.0, 60.0, 10.0, 10.0);
                    pen.fill(GREEN).rect(right);
                });
                let main = ui.window().title(title).width(300).height(200);
                main.child(new);
                made = Some((main, level));
            })
            .unwrap();
        let (_, level) = made.unwrap();
        let all = Window::list_toplevels().into_iter();
        let mut all = all.filter_map(|one| one.downcast::<Window>().ok());
        let window = all
            .find(|one| one.title().as_deref() == Some(title))
            .unwrap();
        // Each picture, as it is on the screen.
        let seen: Rc<RefCell<Vec<(usize, usize, usize)>>> = Rc::default();
        let (log, display) = (Rc::clone(&seen), WidgetExt::display(&window));
        let user = RefCell::new(None);
        let clock = window.surface().unwrap().frame_clock();
        clock.connect_after_paint(move |_| {
            display.sync();
            let mut user = user.borrow_mut();
            let user = user.get_or_insert_with(|| User::at(std::process::id()));
            log.borrow_mut().push(blue_and_green(user));
        });
        pictures(&window, 4);
        let first = seen.take();
        assert!(first.len() > 1);
        assert_eq!(first, vec![(300, 1600, 300); first.len()]);
        // Once more for whoever gives the first focus, which is before the layout.
        assert_eq!(drawn.take(), 2);

        window.set_default_size(420, 200);
        wait_until("the new size", || {
            seen.borrow().iter().any(|one| one.0 == 420)
        });
        pictures(&window, 3);
        for (width, blue, green) in seen.take() {
            assert_eq!((blue, green), (1600, width), "at {width}");
        }
        assert_eq!(drawn.take(), 1, "once for the new size");

        // A state and a size together are one drawing or two, but no picture is in between.
        level.set(20.0);
        pictures(&window, 3);
        let last = seen.take();
        assert_eq!(last.last(), Some(&(420, 800, 420)));
        end(running, title);
    });
}

#[test]
fn an_error_in_the_drawing_for_a_new_size_is_told_in_a_turn() {
    gtk4::test_synced(|| {
        let title = "Wrong";
        let told: Rc<RefCell<Vec<String>>> = Rc::default();
        let (log, heard) = (
            Rc::clone(&told),
            Rc::new(RefCell::new(None::<State<usize>>)),
        );
        let count = Rc::clone(&heard);
        let mut first_line = 0;
        let running = App::new("dev.nativane.Shown")
            .on_error(move |error| {
                // A handler may set a state, which it could not within the drawing.
                let count = count.borrow().unwrap();
                count.set(count.get() + 1);
                let line = error.location.line();
                let text = format!("{line} {}.{}", error.receiver, error.method);
                log.borrow_mut().push(text);
            })
            .start(|ui| {
                let number = ui.state(0);
                heard.replace(Some(number));
                first_line = line!() + 2;
                let new = canvas(ui, ui.state(()), move |pen, ()| {
                    if pen.width() > 350.0 {
                        number.set(100);
                        pen.fill(BLUE).circle(f64::NAN, 0.0, 1.0);
                    }
                    pen.fill(GREEN).rect(Rect::new(0.0, 0.0, 10.0, 10.0));
                });
                ui.window().title(title).width(300).height(200).child(new);
            })
            .unwrap();
        wait_until("the window", || window(title).is_some());
        let window = window(title).unwrap();
        pictures(&window, 3);
        assert_eq!(told.take(), [""; 0]);
        window.set_default_size(420, 200);
        wait_until("the errors", || told.borrow().len() == 2);
        pictures(&window, 3);
        let expected = [
            format!("{} State.set", first_line + 1),
            format!("{} Pen.circle", first_line + 2),
        ];
        assert_eq!(told.take(), expected);
        assert_eq!(heard.borrow().unwrap().get(), 2);
        // The drawing before stays.
        assert_eq!(blue_and_green(&User::at(std::process::id())).2, 10);
        end(running, title);
    });
}

#[test]
fn a_drawing_with_an_error_is_tried_once_for_a_state_a_size_and_a_choice() {
    gtk4::test_synced(|| {
        let title = "Fails";
        let told = Rc::new(RefCell::new(0));
        let log = Rc::clone(&told);
        let mut made = None;
        let running = App::new("dev.nativane.Shown")
            .on_error(move |error| {
                assert_eq!((error.receiver, error.method), ("Pen", "circle"));
                *log.borrow_mut() += 1;
            })
            .start(|ui| {
                let (state, chosen) = (ui.state(0), ui.state(String::new()));
                let new = canvas(ui, state, |pen, _| {
                    pen.part("a", "a", Rect::new(0.0, 0.0, 10.0, 10.0));
                    pen.fill(BLUE).circle(f64::NAN, 0.0, 1.0);
                });
                let all = ui.column().child(new.value(chosen).width(100).grow(1.0));
                all.child(ui.button().text("A"))
                    .child(ui.button().text("B"));
                ui.window().title(title).width(300).height(200).child(all);
                made = Some((state, chosen));
            })
            .unwrap();
        let (state, chosen) = made.unwrap();
        wait_until("the window", || window(title).is_some());
        let window = window(title).unwrap();
        let expect = |count: usize, what: &str| {
            pictures(&window, 3);
            assert_eq!(told.take(), count, "{what}");
        };
        expect(1, "at the start");
        for _ in 0..4 {
            window.child_focus(gtk4::DirectionType::TabForward);
            expect(0, "Tab passes");
        }
        state.set(1);
        expect(1, "another state");
        chosen.set("a".into());
        expect(1, "another choice");
        window.set_default_size(300, 280);
        wait_until("the new size", || window.height() == 280);
        expect(1, "another size");
        window.child_focus(gtk4::DirectionType::TabForward);
        expect(0, "nothing else");
        end(running, title);
    });
}
