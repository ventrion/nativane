//! How long a List with 100,000 records takes with real controls, and whether its rows are
//! ever seen empty, for section 11 of docs/proposals/m4-controls.md. No test: it prints.
//!
//! `cargo test --release -p nativane-win32 --test win32 -- --ignored --nocapture times_of_a_list`

use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

use nativane_core::{
    Align, Application, NodeId, PropertyId, RowSource, SignalId, UsageError, Value, WidgetKind,
};
use nativane_win32::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use nativane_win32::windows::Win32::Graphics::Gdi::{RDW_ALLCHILDREN, RDW_UPDATENOW, RedrawWindow};
use nativane_win32::windows::Win32::System::Threading::{GR_USEROBJECTS, GetCurrentProcess};
use nativane_win32::windows::Win32::UI::Controls::SetScrollInfo;
use nativane_win32::windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;

use crate::common::scrolling::px;
use crate::support::{Ui, handled, send};

const COUNT: usize = 100_000;
/// So low that 40 rows are in view on the screen of the CI runner, which is 768 high.
const HEIGHT: usize = 18;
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

/// How often the List had to paint itself where a row is missing.
struct Seen {
    app: Application,
    list: NodeId,
    empty: Cell<usize>,
}

unsafe extern "system" fn watch(
    list: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    seen: usize,
) -> LRESULT {
    if message == wm::WM_PAINT {
        // SAFETY: the test keeps it for as long as the window lives.
        let seen = unsafe { &*(seen as *const Seen) };
        let (_, view) = seen.app.list_rows(seen.list).unwrap();
        // The place of the bar is newer than what the core knows.
        let position = place_of(list);
        let first = position / HEIGHT;
        let view = first..(first + view.len()).min(COUNT);
        let is_empty = |place| seen.app.list_row(seen.list, place).unwrap().is_none();
        if view.into_iter().any(is_empty) {
            seen.empty.set(seen.empty.get() + 1);
        }
    }
    // SAFETY: with what this function was called with.
    unsafe { DefSubclassProc(list, message, wparam, lparam) }
}

fn place_of(list: HWND) -> usize {
    let mut info = wm::SCROLLINFO {
        cbSize: size_of::<wm::SCROLLINFO>() as u32,
        fMask: wm::SIF_POS,
        ..Default::default()
    };
    // SAFETY: `info` says how large it is, and is there for the call to write into.
    unsafe { wm::GetScrollInfo(list, wm::SB_VERT, &mut info) }.unwrap();
    info.nPos as usize
}

/// Drags the thumb of the bar to a row.
fn drag_to(list: HWND, row: usize) {
    let info = wm::SCROLLINFO {
        cbSize: size_of::<wm::SCROLLINFO>() as u32,
        fMask: wm::SIF_POS,
        nPos: (row * HEIGHT) as i32,
        ..Default::default()
    };
    // SAFETY: `info` says how large it is.
    unsafe { SetScrollInfo(list, wm::SB_VERT, &info, false) };
    send(list, wm::WM_VSCROLL, wm::SB_THUMBTRACK.0 as usize, 0);
}

fn turn_wheel(list: HWND, steps: i16) {
    let step = usize::from((-120 * steps).cast_unsigned()) << 16;
    send(list, wm::WM_MOUSEWHEEL, step, 0);
}

fn draw(window: HWND) {
    // SAFETY: takes a handle.
    let _ = unsafe { RedrawWindow(Some(window), None, None, RDW_UPDATENOW | RDW_ALLCHILDREN) };
}

/// The median and the longest, in ms.
fn both(times: &mut [Duration]) -> String {
    times.sort();
    let ms = |time: Duration| time.as_secs_f64() * 1e3;
    let (middle, last) = (times[times.len() / 2], times[times.len() - 1]);
    format!("{:.1} ({:.1})", ms(middle), ms(last))
}

#[test]
#[ignore = "it measures"]
fn times_of_a_list() {
    for in_view in [25, 40] {
        let ui = Ui::new();
        let began = Instant::now();
        let list = ui.node(WidgetKind::List, &[(PropertyId::Grow, Value::F64(1.0))]);
        ui.set(list, PropertyId::RowHeight, px(HEIGHT as f64));
        let is_reversed = Rc::new(Cell::new(false));
        let source = Source {
            is_reversed: Rc::clone(&is_reversed),
        };
        ui.app.set_list_records(list, COUNT, source).unwrap();
        let (window, column) = ui.window(&[list]);
        ui.set(column, PropertyId::Align, Align::Stretch);
        ui.length(window, PropertyId::Width, 800.0);
        ui.length(window, PropertyId::Height, (in_view * HEIGHT) as f64);
        ui.settle();
        let opened = began.elapsed().as_secs_f64() * 1e3;
        let (handle, top) = (ui.handle(list), ui.handle(window));
        let (_, view) = ui.app.list_rows(list).unwrap();
        // SAFETY: takes the handle of this process.
        let objects = unsafe {
            nativane_win32::windows::Win32::System::Threading::GetGuiResources(
                GetCurrentProcess(),
                GR_USEROBJECTS,
            )
        };
        println!(
            "{} in view, open in {opened:.0} ms, {objects} windows",
            view.len()
        );

        let measure = |what: &str, start: usize, run: &dyn Fn(usize)| {
            drag_to(handle, start);
            ui.settle();
            let (mut moves, mut longest, mut all) = (Vec::new(), Vec::new(), Vec::new());
            let (mut pictures, mut most) = (Vec::new(), 0);
            for n in 0..RUNS {
                let began = Instant::now();
                run(n);
                moves.push(began.elapsed());
                let (mut turns, mut turn, mut picture) = (0, Duration::ZERO, Duration::ZERO);
                loop {
                    let start = Instant::now();
                    draw(top);
                    picture = picture.max(start.elapsed());
                    if !ui.app.is_turn_requested() {
                        break;
                    }
                    let start = Instant::now();
                    ui.app.run_turn().unwrap();
                    turn = turn.max(start.elapsed());
                    turns += 1;
                }
                pictures.push(picture);
                if turns > 0 {
                    longest.push(turn);
                    all.push(began.elapsed());
                }
                most = most.max(turns);
            }
            let count = longest.len();
            if count == 0 {
                (longest, all) = (vec![Duration::ZERO], vec![Duration::ZERO]);
            }
            println!(
                "  {what:<14} {count:>2} of {RUNS} build, at most {most:>2} turns: the move {}, \
                 the longest turn {}, the longest picture {}, all {}",
                both(&mut moves),
                both(&mut longest),
                both(&mut pictures),
                both(&mut all),
            );
        };
        measure("the wheel", 50_000, &|_| turn_wheel(handle, 1));
        measure("Page Down", 60_000, &|_| {
            send(handle, wm::WM_VSCROLL, wm::SB_PAGEDOWN.0 as usize, 0);
        });
        measure("a jump", 0, &|n| {
            drag_to(handle, (n * 7_919 + 500) % 90_000)
        });
        measure("sorting", 0, &|_| {
            is_reversed.set(!is_reversed.get());
            ui.app.reset_records(list, COUNT).unwrap();
        });

        let seen = Box::new(Seen {
            app: ui.app.clone(),
            list,
            empty: Cell::new(0),
        });
        let data = &raw const *seen as usize;
        // SAFETY: the procedure is a function of this module, and `seen` outlives the window.
        assert!(unsafe { SetWindowSubclass(handle, Some(watch), 7, data) }.as_bool());
        let watch = |what: &str, every: u64, steps: usize, run: &dyn Fn(usize)| {
            drag_to(handle, 0);
            ui.settle();
            seen.empty.set(0);
            let start = Instant::now();
            let (mut next, mut late) = (0, Duration::ZERO);
            ui.wait_for(what, || {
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
                "  {what:<34} {steps:>3} steps in {:>5} ms: painted {:>3} times with an empty row, \
                 at most {:.1} ms late",
                start.elapsed().as_millis(),
                seen.empty.get(),
                late.as_secs_f64() * 1e3,
            );
        };
        for steps in [1, 3, 10] {
            let what = format!("the wheel, {steps} steps every 16 ms");
            watch(&what, 16, 120, &|_| turn_wheel(handle, steps));
        }
        for every in [250, 40] {
            let page = |_| {
                send(handle, wm::WM_VSCROLL, wm::SB_PAGEDOWN.0 as usize, 0);
            };
            watch(&format!("Page Down every {every} ms"), every, 40, &page);
        }
        let jump = |n| drag_to(handle, (n + 1) * COUNT / 20);
        watch("a jump every 250 ms", 250, 15, &jump);
        let drag = |n| drag_to(handle, n * COUNT / 101);
        watch("the bar from top to bottom", 16, 100, &drag);
        drop(ui);
    }
}
