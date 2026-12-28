//! What rows of real controls cost to make and to destroy, with a ScrollView and empty
//! Columns in place of the rows that are not there. It was measured before the List was
//! built: section 11 of docs/proposals/m4-controls.md.
#![allow(clippy::unwrap_used)]
use nativane::untyped::{Application, NodeId, PropertyId};
use nativane::{App, Column, State, Ui};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::{Duration, Instant};

const COUNT: usize = 100_000;
const HEIGHT: usize = 40;
const RUNS: usize = 15;

#[derive(Clone, PartialEq)]
struct Task {
    title: String,
    done: bool,
}

fn busy() -> Duration {
    let times = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap();
    Duration::from_nanos(times.split_whitespace().next().unwrap().parse().unwrap())
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum What {
    Label,
    Checkbox,
    Button,
    Row,
}

struct Proto {
    ui: Ui,
    app: Application,
    content: Column,
    top: Column,
    bottom: Column,
    rows: RefCell<VecDeque<(usize, NodeId)>>,
    what: Cell<What>,
    tasks: State<Vec<Task>>,
}

impl Proto {
    fn make(&self, n: usize) -> NodeId {
        let ui = self.ui;
        let text = move |t: &Vec<Task>| format!("{} {n}", t[n % t.len()].title);
        let done = move |t: &Vec<Task>| t[n % t.len()].done;
        let row = ui
            .row()
            .height(HEIGHT as i32)
            .align_self(nativane::AlignSelf::Stretch);
        match self.what.get() {
            What::Label => {
                row.child(ui.label().text(self.tasks.map(text)));
            }
            What::Checkbox => {
                row.child(
                    ui.checkbox()
                        .text(self.tasks.map(text))
                        .checked(self.tasks.map(done))
                        .on_change(|_| {}),
                );
            }
            What::Button => {
                row.child(ui.button().text("Delete").on_click(|| {}));
            }
            What::Row => {
                row.gap(8)
                    .child(
                        ui.checkbox()
                            .text(self.tasks.map(text))
                            .checked(self.tasks.map(done))
                            .on_change(|_| {})
                            .grow(1),
                    )
                    .child(ui.label().text("Today"))
                    .child(ui.button().text("Delete").on_click(|| {}));
            }
        }
        row.node_id().unwrap()
    }
    /// Has these rows and no others, like the List will.
    fn show(&self, first: usize, end: usize) {
        let mut rows = self.rows.borrow_mut();
        rows.retain(|&(n, node)| {
            let keep = (first..end).contains(&n);
            if !keep {
                self.app.destroy(node).unwrap();
            }
            keep
        });
        let content = self.content.node_id().unwrap();
        for n in first..end {
            let at = n - first;
            if rows.get(at).map(|r| r.0) == Some(n) {
                continue;
            }
            let node = self.make(n);
            self.app.insert(content, node, at + 1).unwrap();
            rows.insert(at, (n, node));
        }
        drop(rows);
        self.top.height((first * HEIGHT) as i32);
        self.bottom.height(((COUNT - end) * HEIGHT) as i32);
    }
}

fn build(ui: Ui) -> (Proto, NodeId) {
    let tasks = ui.state(
        (0..50)
            .map(|n| Task {
                title: format!("Task number {n}"),
                done: n % 3 == 0,
            })
            .collect::<Vec<_>>(),
    );
    let (top, bottom) = (ui.column(), ui.column());
    let content = ui
        .column()
        .align(nativane::Align::Stretch)
        .child(top)
        .child(bottom);
    let view = ui.scroll_view().grow(1).child(content);
    ui.window()
        .title("Measure")
        .width(800)
        .height(600)
        .child(ui.column().align(nativane::Align::Stretch).child(view));
    let _ = PropertyId::Text;
    (
        Proto {
            ui,
            app: ui.application().unwrap(),
            content,
            top,
            bottom,
            rows: RefCell::default(),
            what: Cell::new(What::Row),
            tasks,
        },
        view.node_id().unwrap(),
    )
}

fn report(what: &str, mut t: Vec<Duration>, longest: Option<Duration>) {
    t.sort();
    println!(
        "{what:<56} {:>7.2} {:>7.2} ms  {}",
        t[t.len() / 2].as_secs_f64() * 1e3,
        t[t.len() - 1].as_secs_f64() * 1e3,
        longest
            .map(|l| format!("picture {:.2}", l.as_secs_f64() * 1e3))
            .unwrap_or_default()
    );
}

#[cfg(feature = "headless")]
fn main() {
    let made = Rc::new(RefCell::new(None));
    let to = Rc::clone(&made);
    let (_app, headless) = App::new("dev.nativane.Measure")
        .start_headless(move |ui| {
            *to.borrow_mut() = Some(build(ui));
        })
        .unwrap();
    headless.run().unwrap();
    let (proto, _view) = made.take().unwrap();
    for what in [What::Label, What::Checkbox, What::Button, What::Row] {
        proto.what.set(what);
        proto.show(0, 0);
        proto.show(0, 45);
        headless.run().unwrap();
        for step in [1usize, 3, 15, 45] {
            let mut first = 0;
            let mut times = Vec::new();
            for _ in 0..RUNS {
                first += step;
                let s = Instant::now();
                proto.show(first, first + 45);
                headless.run().unwrap();
                times.push(s.elapsed());
            }
            report(
                &format!("{what:?}: {step} rows go and {step} come, 45 there"),
                times,
                None,
            );
        }
    }
    let _ = busy();
}

#[cfg(not(feature = "headless"))]
fn main() -> Result<(), nativane::RunError> {
    use nativane::gtk::gtk4::{self, glib, prelude::*};
    fn find(w: &gtk4::Widget) -> Option<gtk4::ScrolledWindow> {
        let mut c = std::iter::successors(w.first_child(), WidgetExt::next_sibling);
        c.find_map(|c| c.clone().downcast().ok().or_else(|| find(&c)))
    }
    async fn pause(ms: u64) {
        glib::timeout_future(Duration::from_millis(ms)).await;
    }
    App::new("dev.nativane.Measure").run(move |ui: Ui| {
        let (proto, _) = build(ui);
        gtk4::Settings::default().unwrap().set_gtk_enable_animations(false);
        glib::spawn_future_local(async move {
            pause(500).await;
            let window = gtk4::Window::list_toplevels().into_iter().find(|w| w.is_mapped()).unwrap();
            let view = find(&window).unwrap();
            let adj = view.vadjustment();
            let clock = window.frame_clock().unwrap();
            let longest = Rc::new(Cell::new(Duration::ZERO));
            let began = Rc::new(Cell::new(Duration::ZERO));
            let b = Rc::clone(&began);
            clock.connect_before_paint(move |_| b.set(busy()));
            let (b, l) = (Rc::clone(&began), Rc::clone(&longest));
            clock.connect_after_paint(move |_| l.set(l.get().max(busy() - b.get())));
            println!("renderer {}", window.native().unwrap().renderer().unwrap().type_());
            {
                let parent = view.child().unwrap();
                const N: usize = 300;
                let kinds: [(&str, fn() -> gtk4::Widget); 3] = [
                    ("button", || gtk4::Button::with_label("Delete").upcast()),
                    ("check", || gtk4::CheckButton::with_label("Task number").upcast()),
                    ("label", || gtk4::Label::new(Some("Today")).upcast())];
                let each = |d: Duration| d.as_secs_f64() * 1e6 / N as f64;
                for (name, make) in kinds { for _ in 0..2 {
                    let t = busy(); let all: Vec<_> = (0..N).map(|_| make()).collect(); let made = busy() - t;
                    let t = busy(); for w in &all { WidgetExt::set_parent(w, &parent); } let parented = busy() - t;
                    let t = busy(); for w in &all { WidgetExt::measure(w, gtk4::Orientation::Horizontal, -1); WidgetExt::measure(w, gtk4::Orientation::Vertical, 100); } let measured = busy() - t;
                    let t = busy(); for w in &all { WidgetExt::unparent(w); } let un = busy() - t;
                    // Used again.
                    let t = busy(); for w in &all {
                        if let Some(b) = w.downcast_ref::<gtk4::Button>() { b.set_label("Remove"); }
                        if let Some(b) = w.downcast_ref::<gtk4::CheckButton>() { b.set_label(Some("Other task")); }
                        if let Some(b) = w.downcast_ref::<gtk4::Label>() { b.set_text("Other"); }
                        WidgetExt::set_parent(w, &parent); } let again = busy() - t;
                    let t = busy(); for w in &all { WidgetExt::measure(w, gtk4::Orientation::Horizontal, -1); WidgetExt::measure(w, gtk4::Orientation::Vertical, 100); } let measured2 = busy() - t;
                    for w in &all { WidgetExt::unparent(w); }
                    let t = busy(); drop(all); let dropped = busy() - t;
                    println!("{name}: make {:.0} parent {:.0} measure {:.0} unparent {:.0} drop {:.0} us; again: text+parent {:.0} measure {:.0}", each(made), each(parented), each(measured), each(un), each(dropped), each(again), each(measured2));
                } }
            }
            // 15 rows in view and the margins.
            for what in [What::Row] {
                proto.what.set(what);
                proto.show(0, 0); proto.show(0, 45); adj.set_value(0.0); pause(400).await;
                for (step, held) in [(0usize, 45usize), (3, 45), (15, 45), (45, 45), (3, 120), (40, 120)] {
                    adj.set_value(0.0); proto.show(0, held); pause(300).await;
                    let mut first = 0; let mut times = Vec::new(); longest.take();
                    for _ in 0..RUNS {
                        first += step;
                        let s = busy();
                        // The rest of a step of the wheel: 3 rows of scrolling in a view that holds them.
                        adj.set_value(((first + 15) * HEIGHT) as f64 + if step == 0 { 120.0 * (times.len() % 3) as f64 } else { 0.0 });
                        if step > 0 { proto.show(first, first + held); }
                        pause(120).await;
                        times.push(busy() - s);
                    }
                    report(&format!("{what:?}: {step} go and come, {held} there"), times, Some(longest.take()));
                }
                // Jumps, as with a dragged bar.
                let mut times = Vec::new();
                for n in 0..RUNS {
                    let first = (n * 7919) % 90_000; let s = busy();
                    adj.set_value(((first + 15) * HEIGHT) as f64);
                    proto.show(first, first + 45); pause(120).await; times.push(busy() - s);
                }
                report(&format!("{what:?}: jump, 45 anew"), times, Some(longest.take()));
                let mut times = Vec::new();
                for n in 0..RUNS {
                    let first = (n * 7919) % 90_000; let s = busy();
                    adj.set_value((first * HEIGHT) as f64);
                    proto.show(first, first + 16); pause(120).await; times.push(busy() - s);
                }
                report(&format!("{what:?}: jump, only 16 in view anew"), times, Some(longest.take()));
            }
            proto.app.quit();
        });
    })
}
