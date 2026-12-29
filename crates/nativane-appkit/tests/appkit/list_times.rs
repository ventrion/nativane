//! How long a List with 100,000 records takes with real controls, and whether its rows are
//! ever seen empty, for section 11 of docs/proposals/m4-controls.md. No test: it prints.
//!
//! `NATIVANE_MEASURE=1 cargo test --release -p nativane-appkit --test appkit -- times_of_a_list`

use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

use nativane_core::{
    Align, Application, NodeId, PropertyId, RowSource, SignalId, UsageError, Value, WidgetKind,
};
use objc2::rc::{Retained, autoreleasepool};
use objc2::{class, msg_send};
use objc2_app_kit::{NSScrollView, NSWindow};
use objc2_foundation::NSPoint;

use crate::support::{Ui, handled};

crate::tests![times_of_a_list];

const COUNT: usize = 100_000;
const HEIGHT: usize = 24;
const RUNS: usize = 15;

struct Source {
    is_reversed: Rc<Cell<bool>>,
}

impl Source {
    fn number(&self, place: usize) -> usize {
        match self.is_reversed.get() {
            true => COUNT - 1 - place,
            false => place,
        }
    }
}

impl RowSource for Source {
    fn build(&mut self, app: &Application, list: NodeId, place: usize, _: SignalId) -> bool {
        let title = format!("Task number {}", self.number(place));
        let row = app.create(WidgetKind::Row).unwrap();
        app.set(row, PropertyId::Gap, 8.0).unwrap();
        app.set(row, PropertyId::Align, Align::Center).unwrap();
        for (kind, text) in [
            (WidgetKind::Checkbox, title.as_str()),
            (WidgetKind::Label, "Today"),
            (WidgetKind::Button, "Delete"),
        ] {
            let node = app.create(kind).unwrap();
            app.set(node, PropertyId::Text, text).unwrap();
            if kind == WidgetKind::Checkbox {
                app.set(node, PropertyId::Grow, 1.0).unwrap();
            }
            handled(app.append(row, node));
        }
        handled(app.append(list, row));
        true
    }

    fn keys(&mut self, _: &Application, rows: Range<usize>) -> Vec<String> {
        rows.map(|place| self.number(place).to_string()).collect()
    }

    fn find(&mut self, _: &Application, keys: &[String]) -> Option<Vec<Option<usize>>> {
        let place = |key: &String| Some(self.number(key.parse().unwrap()));
        Some(keys.iter().map(place).collect())
    }

    fn refused(&mut self, _: &Application, error: UsageError) {
        panic!("{error}");
    }
}

/// Scrolls to a place in points, as AppKit does for the wheel and the bar.
fn scroll(view: &NSScrollView, y: f64) {
    let last = (COUNT * HEIGHT) as f64 - view.contentView().bounds().size.height;
    let clip = view.contentView();
    clip.scrollToPoint(NSPoint::new(0.0, y.clamp(0.0, last)));
    view.reflectScrolledClipView(&clip);
}

fn position(view: &NSScrollView) -> f64 {
    view.contentView().bounds().origin.y
}

/// Has all that is new drawn and given to the window server, as the loop does before it
/// sleeps.
fn draw(window: &NSWindow) {
    window.displayIfNeeded();
    // SAFETY: a method of the class without arguments.
    let () = unsafe { msg_send![class!(CATransaction), flush] };
}

/// The median and the longest, in ms.
fn both(times: &mut [Duration]) -> String {
    times.sort();
    let ms = |time: Duration| time.as_secs_f64() * 1e3;
    let (middle, last) = (times[times.len() / 2], times[times.len() - 1]);
    format!("{:.1} ({:.1})", ms(middle), ms(last))
}

fn times_of_a_list() {
    let ui = Ui::new();
    let began = Instant::now();
    let list = ui.node(WidgetKind::List, &[(PropertyId::Grow, Value::F64(1.0))]);
    ui.length(list, PropertyId::RowHeight, HEIGHT as f64);
    let is_reversed = Rc::new(Cell::new(false));
    let source = Source {
        is_reversed: Rc::clone(&is_reversed),
    };
    ui.app.set_list_records(list, COUNT, source).unwrap();
    let (window, column) = ui.window(&[list]);
    ui.set(column, PropertyId::Align, Align::Stretch);
    ui.length(window, PropertyId::Width, 800.0);
    ui.length(window, PropertyId::Height, (40 * HEIGHT) as f64);
    ui.settle();
    let opened = began.elapsed().as_secs_f64() * 1e3;
    let native = ui.native(window);
    let view: Retained<NSScrollView> = ui.view(list).downcast().unwrap();
    let in_view = || ui.app.list_rows(list).unwrap().1;
    println!("\n{} in view, open in {opened:.0} ms", in_view().len());

    let measure = |what: &str, start: usize, run: &dyn Fn(usize)| {
        scroll(&view, (start * HEIGHT) as f64);
        ui.settle();
        let (mut moves, mut longest, mut all) = (Vec::new(), Vec::new(), Vec::new());
        let (mut pictures, mut most) = (Vec::new(), 0);
        for n in 0..RUNS {
            autoreleasepool(|_| {
                let began = Instant::now();
                run(n);
                moves.push(began.elapsed());
                let (mut turns, mut turn, mut picture) = (0, Duration::ZERO, Duration::ZERO);
                loop {
                    let start = Instant::now();
                    draw(&native);
                    picture = picture.max(start.elapsed());
                    if !ui.app.is_turn_requested() {
                        break;
                    }
                    let start = Instant::now();
                    autoreleasepool(|_| ui.app.run_turn().unwrap());
                    turn = turn.max(start.elapsed());
                    turns += 1;
                }
                pictures.push(picture);
                if turns > 0 {
                    longest.push(turn);
                    all.push(began.elapsed());
                }
                most = most.max(turns);
            });
            // Has the loop let go of what is dead.
            ui.pass();
        }
        let count = longest.len();
        if count == 0 {
            (longest, all) = (vec![Duration::ZERO], vec![Duration::ZERO]);
        }
        println!(
            "  {what:<12} {count:>2} of {RUNS} build, at most {most:>2} turns: the move {}, \
             the longest turn {}, the longest picture {}, all {}",
            both(&mut moves),
            both(&mut longest),
            both(&mut pictures),
            both(&mut all),
        );
    };
    let page = view.contentView().bounds().size.height;
    let wheel = |steps: usize| scroll(&view, position(&view) + (steps * 3 * HEIGHT) as f64);
    let next_page = || scroll(&view, position(&view) + page - 10.0);
    let jump = |row: usize| scroll(&view, (row * HEIGHT) as f64);
    measure("the wheel", 50_000, &|_| wheel(1));
    measure("Page Down", 60_000, &|_| next_page());
    measure("a jump", 0, &|n| jump((n * 7_919 + 500) % 90_000));
    measure("sorting", 0, &|_| {
        is_reversed.set(!is_reversed.get());
        ui.app.reset_records(list, COUNT).unwrap();
    });

    // How often a picture would be drawn while a row in view is missing.
    let watch = |what: &str, every: u64, steps: usize, run: &dyn Fn(usize)| {
        scroll(&view, 0.0);
        ui.settle();
        let start = Instant::now();
        let (mut next, mut late) = (0, Duration::ZERO);
        let (mut pictures, mut empty) = (0, 0);
        ui.wait_for(what, || {
            pictures += 1;
            // The place of the view is newer than what the core knows.
            let first = (position(&view) / HEIGHT as f64) as usize;
            let shown = first..(first + in_view().len()).min(COUNT);
            let is_empty = |place| ui.app.list_row(list, place).unwrap().is_none();
            empty += usize::from(shown.into_iter().any(is_empty));
            let due = Duration::from_millis(every) * next as u32;
            if start.elapsed() >= due && next < steps {
                late = late.max(start.elapsed() - due);
                run(next);
                next += 1;
            }
            next == steps
        });
        ui.settle();
        println!(
            "  {what:<32} {steps:>3} steps in {:>5} ms: {empty:>3} of {pictures:>4} times round \
             the loop with an empty row, at most {:.1} ms late",
            start.elapsed().as_millis(),
            late.as_secs_f64() * 1e3,
        );
    };
    for steps in [1, 3, 10] {
        let what = format!("the wheel, {steps} steps every 16 ms");
        watch(&what, 16, 120, &|_| wheel(steps));
    }
    for every in [250, 40] {
        watch(&format!("Page Down every {every} ms"), every, 40, &|_| {
            next_page()
        });
    }
    watch("a jump every 250 ms", 250, 15, &|n| {
        jump((n + 1) * COUNT / 20)
    });
    watch("the bar from top to bottom", 16, 100, &|n| {
        jump(n * COUNT / 101)
    });
}
