//! How long a List with 100,000 records takes, whose rows are a check box, a Label and a
//! Button, and whether its rows are ever seen empty. `scripts/measure/run.sh list` runs it
//! with GTK4 in the container. Without a screen, with `--features headless`, it is the work
//! of the core and the host language alone.
//!
//! A turn is one with all controls that it makes and destroys. The work for a picture is the
//! time of the processor for the UI thread, which draws the pictures too.
#![allow(clippy::unwrap_used)]
#![cfg_attr(
    not(any(feature = "headless", all(feature = "gtk", target_os = "linux"))),
    allow(dead_code, unused_imports)
)]

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use nativane::untyped::{Application, NodeId};
use nativane::{List, Records, Ui};

const COUNT: usize = 100_000;
/// So low that 40 rows are in view on the screen of the container, which is 1,024 high. The
/// Button is cut off a little.
const HEIGHT: usize = 24;
const RUNS: usize = 15;

#[derive(Clone)]
struct Task {
    key: String,
    title: String,
    done: bool,
}

fn task(n: usize) -> Task {
    Task {
        key: n.to_string(),
        title: format!("Task number {n}"),
        done: n.is_multiple_of(3),
    }
}

/// The List with its records.
fn list(ui: Ui) -> (Records<Task>, List) {
    let tasks = ui.records((0..COUNT).map(task), |task: &Task| task.key.clone());
    let list = ui.list().grow(1).row_height(HEIGHT as i32);
    list.records(tasks, move |task| {
        let done = ui
            .checkbox()
            .text(task.map(|task| task.title.clone()))
            .checked(task.map(|task| task.done))
            .on_change(move |on| {
                tasks.update(&task.get().key, |task| task.done = on);
            })
            .grow(1);
        ui.row()
            .gap(8)
            .align(nativane::Align::Center)
            .child(done)
            .child(ui.label().text("Today"))
            .child(ui.button().text("Delete").on_click(|| {}))
    });
    (tasks, list)
}

/// A window in which this many rows are in view.
fn build(ui: Ui, in_view: usize) -> (Records<Task>, List) {
    let (tasks, list) = list(ui);
    ui.window()
        .title("Measure")
        .width(800)
        .height((in_view * HEIGHT) as i32)
        .child(ui.column().align(nativane::Align::Stretch).child(list));
    (tasks, list)
}

/// How many rows in view the application has built no nodes for.
fn empty_rows(app: &Application, list: NodeId, view: std::ops::Range<usize>) -> usize {
    let empty = view.filter(|place| app.list_row(list, *place).unwrap().is_none());
    empty.count()
}

fn ms(time: Duration) -> f64 {
    time.as_secs_f64() * 1e3
}

/// The median and the longest.
fn both(mut times: Vec<Duration>) -> (f64, f64) {
    times.sort();
    (ms(times[times.len() / 2]), ms(times[times.len() - 1]))
}

/// Moves the view with `run`, and runs the turns at once that this causes.
fn measure_turns(app: &Application, in_view: usize, what: &str, run: impl Fn(usize)) {
    let (mut longest, mut all, mut most) = (Vec::new(), Vec::new(), 0);
    for n in 0..RUNS {
        run(n);
        let (mut turns, mut turn, began) = (0, Duration::ZERO, Instant::now());
        while app.is_turn_requested() {
            let start = Instant::now();
            app.run_turn().unwrap();
            turn = turn.max(start.elapsed());
            turns += 1;
        }
        // Most steps of the wheel stay within the margin, and then nothing is built.
        if turns > 0 {
            longest.push(turn);
            all.push(began.elapsed());
            most = most.max(turns);
        }
    }
    let count = longest.len();
    if count == 0 {
        println!("{in_view} in view, {what:<30} no turn");
        return;
    }
    let ((turn, worst), (all, worst_all)) = (both(longest), both(all));
    println!(
        "{in_view} in view, {what:<30} {count:>2} of {RUNS} build, at most {most} turns, the \
         longest {turn:.1} (at most {worst:.1}), all {all:.1} (at most {worst_all:.1}) ms"
    );
}

/// The same with each way to move, where `scroll` puts the view to a row.
fn measure_moves(app: &Application, in_view: usize, tasks: Records<Task>, scroll: impl Fn(usize)) {
    let settle = |place| {
        scroll(place);
        while app.is_turn_requested() {
            app.run_turn().unwrap();
        }
    };
    settle(50_000);
    measure_turns(app, in_view, "a step of the wheel, 3 rows", |n| {
        scroll(50_003 + 3 * n);
    });
    settle(60_000);
    measure_turns(app, in_view, "Page Down", |n| {
        scroll(60_000 + in_view * (n + 1));
    });
    measure_turns(app, in_view, "a jump", |n| scroll((n * 7_919) % 90_000));
    settle(0);
    measure_turns(app, in_view, "sort", |n| match n % 2 {
        0 => tasks.sort_by(|a, b| b.title.cmp(&a.title)),
        _ => tasks.sort_by(|a, b| a.title.cmp(&b.title)),
    });
}

#[cfg(feature = "headless")]
fn main() {
    for in_view in [15, 40] {
        let made = Rc::new(Cell::new(None));
        let to = Rc::clone(&made);
        let began = Instant::now();
        let (app, headless) = nativane::App::new("dev.nativane.Measure")
            .start_headless(move |ui| to.set(Some(build(ui, in_view))))
            .unwrap();
        headless.run().unwrap();
        println!("{in_view} in view, open: {:.1} ms", ms(began.elapsed()));
        let (tasks, list) = made.take().unwrap();
        let node = list.node_id().unwrap();
        measure_moves(&app, in_view, tasks, |place| {
            headless.scroll(node, (place * HEIGHT) as f64);
        });
        let (_, view) = app.list_rows(node).unwrap();
        assert_eq!(empty_rows(&app, node, view), 0);
    }
}

#[cfg(all(feature = "gtk", target_os = "linux", not(feature = "headless")))]
fn main() -> Result<(), nativane::RunError> {
    gtk::main()
}

#[cfg(not(any(feature = "headless", all(feature = "gtk", target_os = "linux"))))]
fn main() -> Result<(), nativane::RunError> {
    use nativane::Align;
    // In a browser, where list-web.js moves the view and presses the button.
    nativane::App::new("dev.nativane.Measure").run(|ui| {
        let (tasks, list) = list(ui);
        let is_up = ui.state(true);
        let sort = ui.button().text("sort").on_click(move || {
            is_up.update(|is_up| *is_up = !*is_up);
            match is_up.get() {
                true => tasks.sort_by(|a, b| a.title.cmp(&b.title)),
                false => tasks.sort_by(|a, b| b.title.cmp(&a.title)),
            }
        });
        let content = ui.column().align(Align::Stretch);
        ui.window().child(content.child(list).child(sort));
    })
}

#[cfg(all(feature = "gtk", target_os = "linux", not(feature = "headless")))]
mod gtk {
    use nativane::gtk::gtk4::{self, glib, prelude::*};
    use nativane::{App, RunError};
    use x11rb::connection::Connection as _;
    use x11rb::protocol::xproto::{
        BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, ConnectionExt as _, InputFocus, KEY_PRESS_EVENT,
        KEY_RELEASE_EVENT, MOTION_NOTIFY_EVENT,
    };
    use x11rb::protocol::xtest::ConnectionExt as _;
    use x11rb::rust_connection::RustConnection;

    use super::*;

    const SIZE: (i32, i32) = (800, 600);

    /// What was seen of the pictures of the window.
    #[derive(Default)]
    struct Pictures {
        began: Cell<Option<Instant>>,
        longest: Cell<Duration>,
        count: Cell<usize>,
        /// How many had an empty row in view, how many of these came one after the other at
        /// most, and how many such rows there were at most.
        with_empty: Cell<usize>,
        in_a_row: Cell<usize>,
        most_in_a_row: Cell<usize>,
        most_empty: Cell<usize>,
    }

    struct Scene {
        app: Application,
        tasks: Records<Task>,
        view: gtk4::ScrolledWindow,
        pictures: Rc<Pictures>,
        screen: RustConnection,
        root: u32,
    }

    /// How long this thread has kept a processor busy. Linux counts it in steps of up to 4 ms,
    /// so it is for sums.
    fn busy() -> Duration {
        let times = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap();
        let nanoseconds = times.split_whitespace().next().unwrap().parse().unwrap();
        Duration::from_nanos(nanoseconds)
    }

    async fn pause(milliseconds: u64) {
        glib::timeout_future(Duration::from_millis(milliseconds)).await;
    }

    impl Scene {
        fn send(&self, kind: u8, detail: u8, x: i16, y: i16) {
            let sent =
                self.screen
                    .xtest_fake_input(kind, detail, x11rb::CURRENT_TIME, self.root, x, y, 0);
            sent.unwrap();
            self.screen.flush().unwrap();
        }

        fn turn_wheel(&self, steps: usize) {
            for _ in 0..steps {
                self.send(BUTTON_PRESS_EVENT, 5, 0, 0);
                self.send(BUTTON_RELEASE_EVENT, 5, 0, 0);
            }
        }

        fn press(&self, symbol: u32) {
            let setup = self.screen.setup();
            let (first, last) = (setup.min_keycode, setup.max_keycode);
            let keys = self.screen.get_keyboard_mapping(first, last - first + 1);
            let keys = keys.unwrap().reply().unwrap();
            let per = usize::from(keys.keysyms_per_keycode);
            let mut keys = (first..=last).zip(keys.keysyms.chunks(per));
            let (key, _) = keys.find(|(_, symbols)| symbols[0] == symbol).unwrap();
            self.send(KEY_PRESS_EVENT, key, 0, 0);
            self.send(KEY_RELEASE_EVENT, key, 0, 0);
        }

        /// Gives the window the keyboard and points at the middle of the rows.
        fn sit_down(&self) {
            let tree = self.screen.query_tree(self.root).unwrap().reply().unwrap();
            for window in tree.children {
                let size = self.screen.get_geometry(window).unwrap().reply().unwrap();
                if i32::from(size.width) >= SIZE.0 && i32::from(size.height) >= SIZE.1 {
                    let time = x11rb::CURRENT_TIME;
                    let given = self
                        .screen
                        .set_input_focus(InputFocus::PARENT, window, time);
                    given.unwrap().check().unwrap();
                    let (x, y) = (size.x + 300, size.y + 300);
                    self.send(MOTION_NOTIFY_EVENT, 0, x, y);
                }
            }
        }

        /// How many rows are in view, how high one is, and which is the first.
        fn in_view(&self) -> (usize, f64, f64) {
            let place = self.view.vadjustment();
            let height = HEIGHT as f64;
            (
                (place.page_size() / height) as usize,
                height,
                place.value() / height,
            )
        }

        /// Scrolls without a rest, `steps` times, and looks at each picture.
        async fn watch(&self, what: &str, every: u64, steps: usize, run: impl Fn(usize)) {
            self.view.vadjustment().set_value(0.0);
            pause(300).await;
            let pictures = &self.pictures;
            pictures.longest.take();
            for number in [
                &pictures.count,
                &pictures.with_empty,
                &pictures.most_in_a_row,
                &pictures.most_empty,
            ] {
                number.take();
            }
            let (start, worked) = (Instant::now(), busy());
            for n in 0..steps {
                run(n);
                let next = Duration::from_millis(every) * (n as u32 + 1);
                let left = next.saturating_sub(start.elapsed());
                glib::timeout_future(left).await;
            }
            let (took, worked) = (start.elapsed(), busy() - worked);
            println!(
                "{:>2} in view, {what:<36} {:>3} pictures in {:>5.0} ms, {:>5.1} ms of work each, the \
                 longest drawn in {:>4.1}; {:>3} with empty rows, {} one after the other, at \
                 most {:>2} rows; to row {:.0}",
                self.in_view().0,
                pictures.count.get(),
                ms(took),
                ms(worked) / pictures.count.get().max(1) as f64,
                ms(pictures.longest.get()),
                pictures.with_empty.get(),
                pictures.most_in_a_row.get(),
                pictures.most_empty.get(),
                self.in_view().2,
            );
        }
    }

    fn find(widget: &gtk4::Widget) -> Option<gtk4::ScrolledWindow> {
        let mut children = std::iter::successors(widget.first_child(), WidgetExt::next_sibling);
        children.find_map(|child| child.clone().downcast().ok().or_else(|| find(&child)))
    }

    async fn drive(scene: Rc<Scene>, window: gtk4::Window) {
        for in_view in [25, 40] {
            window.set_default_size(SIZE.0, (in_view * HEIGHT) as i32);
            pause(500).await;
            scene.sit_down();
            let place = scene.view.vadjustment();
            let (rows, height, _) = scene.in_view();
            measure_moves(&scene.app, rows, scene.tasks, |row| {
                place.set_value(row as f64 * height);
            });
            pause(300).await;
            let _ = scene.view.child_focus(gtk4::DirectionType::TabForward);
            for steps in [1, 3, 10] {
                let what = format!("the wheel, {steps} steps every 16 ms");
                scene
                    .watch(&what, 16, 120, |_| scene.turn_wheel(steps))
                    .await;
            }
            // Once for a hand, and at the rate at which X11 repeats a key that is held.
            for every in [250, 40] {
                let what = format!("Page Down every {every} ms");
                let page_down = |_| scene.press(0xff56);
                scene.watch(&what, every, 40, page_down).await;
            }
            let end = place.upper() - place.page_size();
            let jump = |n: usize| place.set_value(end * (n + 1) as f64 / 20.0);
            scene.watch("a jump every 250 ms", 250, 15, jump).await;
            let drag = |n| place.set_value(end * n as f64 / 100.0);
            scene
                .watch("the bar from top to bottom in 1.6 s", 16, 100, drag)
                .await;
        }
        scene.app.quit();
    }

    pub fn main() -> Result<(), RunError> {
        let start = Instant::now();
        App::new("dev.nativane.Measure").run(move |ui: Ui| {
            let (ready, opening) = (start.elapsed(), Instant::now());
            let (tasks, list) = build(ui, SIZE.1 as usize / HEIGHT);
            let (app, node) = (ui.application().unwrap(), list.node_id().unwrap());
            let settings = gtk4::Settings::default().unwrap();
            settings.set_gtk_enable_animations(false);
            // Before GTK draws for the first time.
            let soon = (Duration::from_millis(1), glib::Priority::HIGH);
            glib::timeout_add_local_full(soon.0, soon.1, move || {
                let window = gtk4::Window::list_toplevels().into_iter();
                let mut windows = window.filter(|window| window.is_mapped());
                let Some(window) = windows.next() else {
                    return glib::ControlFlow::Continue;
                };
                let window: gtk4::Window = window.downcast().unwrap();
                let clock = window.frame_clock().unwrap();
                let view = find(window.upcast_ref()).unwrap();
                let pictures = Rc::new(Pictures::default());
                let seen = Rc::clone(&pictures);
                clock.connect_before_paint(move |_| seen.began.set(Some(Instant::now())));
                let seen = Rc::clone(&pictures);
                let opened = Cell::new(false);
                let (shown, of) = (view.clone(), app.clone());
                clock.connect_after_paint(move |_| {
                    if !opened.replace(true) {
                        println!(
                            "open: {:.0} ms with the records, {:.0} ms with the start of GTK",
                            ms(opening.elapsed()),
                            ms(opening.elapsed() + ready),
                        );
                    }
                    // By the clock: `busy` is too coarse for one picture.
                    let took = seen
                        .began
                        .get()
                        .map_or(Duration::ZERO, |began| began.elapsed());
                    seen.longest.set(seen.longest.get().max(took));
                    seen.count.set(seen.count.get() + 1);
                    let place = shown.vadjustment();
                    let height = HEIGHT as f64;
                    let first = (place.value() / height) as usize;
                    let end = ((place.value() + place.page_size()) / height).ceil() as usize;
                    let empty = empty_rows(&of, node, first..end.min(COUNT));
                    let is_empty = usize::from(empty > 0);
                    seen.with_empty.set(seen.with_empty.get() + is_empty);
                    seen.in_a_row.set((seen.in_a_row.get() + 1) * is_empty);
                    let most = seen.most_in_a_row.get().max(seen.in_a_row.get());
                    seen.most_in_a_row.set(most);
                    seen.most_empty.set(seen.most_empty.get().max(empty));
                });
                let (screen, number) = x11rb::connect(None).unwrap();
                let root = screen.setup().roots[number].root;
                let scene = Rc::new(Scene {
                    app: app.clone(),
                    tasks,
                    view,
                    pictures,
                    screen,
                    root,
                });
                glib::spawn_future_local(drive(scene, window));
                glib::ControlFlow::Break
            });
        })
    }
}
