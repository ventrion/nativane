//! How long a Table with 100,000 records takes with GTK4, and whether its rows are ever
//! seen without their texts. `scripts/measure/run.sh table` runs it in the container.
//!
//! The times are those that the processor works for the UI thread, from the action until
//! nothing is left to do, with all turns and pictures. The pictures are drawn by the
//! processor too. Waiting for the next picture is not in it, and animations are off.

#[cfg(target_os = "linux")]
#[allow(clippy::unwrap_used)]
mod linux {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    use nativane::gtk::gtk4;
    use nativane::gtk::gtk4::glib;
    use nativane::gtk::gtk4::prelude::*;
    use nativane::untyped::{Application, NodeId};
    use nativane::{App, Records, RunError, TextAlign, Ui};
    use x11rb::connection::Connection as _;
    use x11rb::protocol::xproto::{
        BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, ConnectionExt as _, InputFocus, KEY_PRESS_EVENT,
        KEY_RELEASE_EVENT, MOTION_NOTIFY_EVENT,
    };
    use x11rb::protocol::xtest::ConnectionExt as _;
    use x11rb::rust_connection::RustConnection;

    const COUNT: u64 = 100_000;
    const RUNS: usize = 15;
    const SIZE: (i32, i32) = (800, 600);

    #[derive(Clone)]
    struct File {
        path: String,
        name: String,
        size: u64,
    }

    fn file(n: u64) -> File {
        File {
            path: format!("src/folder/file-{n}.rs"),
            name: format!("file-{n}.rs"),
            // Out of order.
            size: n.wrapping_mul(7_919) % 100_003,
        }
    }

    /// How long this thread has kept a processor busy.
    fn busy() -> Duration {
        let times = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap();
        let nanoseconds = times.split_whitespace().next().unwrap().parse().unwrap();
        Duration::from_nanos(nanoseconds)
    }

    /// What was seen of the pictures of the window.
    #[derive(Default)]
    struct Pictures {
        began: Cell<Duration>,
        longest: Cell<Duration>,
        count: Cell<usize>,
        /// How many had a row without its texts in view, and how many such rows at most.
        with_empty: Cell<usize>,
        most_empty: Cell<usize>,
    }

    struct Scene {
        app: Application,
        files: Records<File>,
        view: gtk4::ColumnView,
        pictures: Rc<Pictures>,
        screen: RustConnection,
        root: u32,
    }

    async fn pause(milliseconds: u64) {
        glib::timeout_future(Duration::from_millis(milliseconds)).await;
    }

    impl Scene {
        fn place(&self) -> gtk4::Adjustment {
            self.view.vadjustment().unwrap()
        }

        /// How many rows in view the picture has no texts of.
        fn empty_rows(app: &Application, node: NodeId, view: &gtk4::ColumnView) -> usize {
            let (rows, _) = app.table_rows(node).unwrap();
            let place = view.vadjustment().unwrap();
            let height = place.upper() / rows.count.max(1) as f64;
            let first = (place.value() / height) as usize;
            let end = ((place.value() + place.page_size()) / height).ceil() as usize;
            let shown = first..end.min(rows.count);
            shown.filter(|row| rows.get(*row).is_none()).count()
        }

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

        /// The median and the longest time, and that of the longest picture.
        async fn measure(&self, what: &str, prepare: impl Fn(), run: impl Fn(usize)) {
            let mut times = Vec::new();
            let mut longest = Duration::ZERO;
            for n in 0..RUNS {
                prepare();
                pause(150).await;
                self.pictures.longest.take();
                let start = busy();
                run(n);
                pause(150).await;
                times.push(busy() - start);
                longest = longest.max(self.pictures.longest.get());
            }
            times.sort();
            println!(
                "{what:<44} {:>8.1} ms {:>8.1} ms {:>8.1} ms",
                times[RUNS / 2].as_secs_f64() * 1e3,
                times[RUNS - 1].as_secs_f64() * 1e3,
                longest.as_secs_f64() * 1e3,
            );
        }

        /// Scrolls without a rest, `steps` times, and looks at each picture.
        async fn watch(&self, what: &str, every: u64, steps: usize, run: impl Fn(usize)) {
            self.place().set_value(0.0);
            pause(200).await;
            let pictures = &self.pictures;
            pictures.count.take();
            pictures.with_empty.take();
            pictures.most_empty.take();
            let start = Instant::now();
            for n in 0..steps {
                run(n);
                let next = Duration::from_millis(every) * (n as u32 + 1);
                let left = next.saturating_sub(start.elapsed());
                glib::timeout_future(left).await;
            }
            println!(
                "{what:<44} {:>4} pictures, {:>3} with empty rows, at most {:>2}, to row {:.0}",
                pictures.count.get(),
                pictures.with_empty.get(),
                pictures.most_empty.get(),
                self.place().value() / self.place().upper() * COUNT as f64,
            );
        }
    }

    fn find(widget: &gtk4::Widget) -> Option<gtk4::ColumnView> {
        let mut children = std::iter::successors(widget.first_child(), WidgetExt::next_sibling);
        children.find_map(|child| child.clone().downcast().ok().or_else(|| find(&child)))
    }

    async fn drive(scene: Rc<Scene>) {
        let none = || {};
        println!(
            "{:<44} {:>11} {:>11} {:>11}",
            "", "median", "longest", "a picture"
        );
        let page = scene.place().page_size();
        scene.sit_down();
        scene
            .measure("turn the wheel by a step", none, |_| scene.turn_wheel(1))
            .await;
        let end = scene.place().upper() - page;
        let jump = |n: usize| scene.place().set_value(end * (n + 1) as f64 / 20.0);
        scene
            .measure("drag the bar to another place", none, jump)
            .await;
        scene.place().set_value(0.0);
        let files = scene.files;
        let update = |n| {
            files.update("src/folder/file-3.rs", |file| file.size = n as u64);
        };
        scene
            .measure("change one record in view", none, update)
            .await;
        let insert = |n| files.insert(0, file(COUNT + n as u64));
        scene
            .measure("insert a record at the front", none, insert)
            .await;
        let by_size = || files.sort_by(|a, b| a.size.cmp(&b.size));
        let by_name = || files.sort_by(|a, b| a.name.cmp(&b.name));
        scene
            .measure("sort by a number", by_name, |_| by_size())
            .await;
        scene
            .measure("sort by a text", by_size, |_| by_name())
            .await;
        let model = scene.view.model().unwrap();
        let one = || {
            model.select_item(3, true);
        };
        let all = || {
            model.select_all();
        };
        scene.measure("select all, after one", one, |_| all()).await;
        scene.measure("select one, after all", all, |_| one()).await;
        let sort_by_name = || {
            by_name();
            all();
        };
        scene
            .measure("sort by a number, all selected", sort_by_name, |_| {
                by_size()
            })
            .await;

        println!();
        scene.view.child_focus(gtk4::DirectionType::TabForward);
        for steps in [1, 3, 10] {
            let what = format!("the wheel, {steps} steps every 10 ms");
            scene
                .watch(&what, 10, 200, |_| scene.turn_wheel(steps))
                .await;
        }
        // The rate at which X11 repeats a key that is held.
        let page_down = |_| scene.press(0xff56);
        scene.watch("Page Down, held", 40, 50, page_down).await;
        let drag = |n| scene.place().set_value(end * n as f64 / 100.0);
        scene
            .watch("the bar from top to bottom in 1.6 s", 16, 100, drag)
            .await;
        let slowly = |n| scene.place().set_value(n as f64 * page);
        scene
            .watch("the bar by a page every 16 ms", 16, 100, slowly)
            .await;
        scene.app.quit();
    }

    pub fn main() -> Result<(), RunError> {
        let start = Instant::now();
        App::new("dev.nativane.Measure").run(move |ui: Ui| {
            let ready = start.elapsed();
            let all: Vec<File> = (0..COUNT).map(file).collect();
            let opening = Instant::now();
            let files = ui.records(all, |file: &File| file.path.clone());
            let chosen = ui.state(Vec::new());
            let table = ui.table().multiple(true).grow(1);
            table
                .child(ui.table_column().text("Name").grow(1))
                .child(
                    ui.table_column()
                        .text("Size")
                        .width(90)
                        .text_align(TextAlign::End),
                )
                .child(ui.table_column().text("Path").grow(2))
                .records(files, |file| {
                    [
                        file.name.clone(),
                        format!("{} kB", file.size),
                        file.path.clone(),
                    ]
                })
                .on_change(move |keys| chosen.set(keys));
            let (width, height) = SIZE;
            ui.window()
                .title("Measure")
                .width(width)
                .height(height)
                .child(table);

            let (app, node) = (ui.application().unwrap(), table.node_id().unwrap());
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
                let clock = window.frame_clock().unwrap();
                let view = find(&window).unwrap();
                let pictures = Rc::new(Pictures::default());
                let seen = Rc::clone(&pictures);
                clock.connect_before_paint(move |_| seen.began.set(busy()));
                let seen = Rc::clone(&pictures);
                let opened = Cell::new(false);
                let (shown, of) = (view.clone(), app.clone());
                clock.connect_after_paint(move |_| {
                    if seen.count.get() == 0 && !opened.replace(true) {
                        println!(
                            "open: {:.0} ms with the records, {:.0} ms with the start of GTK",
                            opening.elapsed().as_secs_f64() * 1e3,
                            (opening.elapsed() + ready).as_secs_f64() * 1e3,
                        );
                    }
                    let took = busy() - seen.began.get();
                    seen.longest.set(seen.longest.get().max(took));
                    seen.count.set(seen.count.get() + 1);
                    let empty = Scene::empty_rows(&of, node, &shown);
                    if empty > 0 {
                        seen.with_empty.set(seen.with_empty.get() + 1);
                        seen.most_empty.set(seen.most_empty.get().max(empty));
                    }
                });
                let (screen, number) = x11rb::connect(None).unwrap();
                let root = screen.setup().roots[number].root;
                let app = app.clone();
                let scene = Scene {
                    app,
                    files,
                    view,
                    pictures,
                    screen,
                    root,
                };
                glib::spawn_future_local(async move {
                    pause(500).await;
                    drive(Rc::new(scene)).await;
                });
                glib::ControlFlow::Break
            });
        })
    }
}

#[cfg(target_os = "linux")]
fn main() -> Result<(), nativane::RunError> {
    linux::main()
}

#[cfg(not(target_os = "linux"))]
fn main() {}
