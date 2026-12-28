//! How long a Table with 100,000 records takes without a screen, and what a record
//! costs. Prints one line for each, the median of several runs:
//!
//!     cargo run --release -p nativane --no-default-features --features headless \
//!         --example measure-records

#![allow(clippy::unwrap_used)]

use std::time::Instant;

use nativane::headless::Headless;
use nativane::untyped::{Application, NodeId};
use nativane::{App, Records, Ui};

const COUNT: u64 = 100_000;
const RUNS: usize = 15;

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

struct Scene {
    app: Application,
    headless: Headless,
    files: Records<File>,
    table: NodeId,
}

fn open(all: Vec<File>) -> Scene {
    let mut parts = None;
    let (app, headless) = App::new("dev.nativane.Measure")
        .start_headless(|ui: Ui| {
            let files = ui.records(all, |file: &File| file.path.clone());
            let chosen = ui.state(Vec::new());
            let table = ui.table().multiple(true).height(500);
            table
                .child(ui.table_column().text("Name").grow(1))
                .child(ui.table_column().text("Size").width(90))
                .records(files, |file| {
                    [file.name.clone(), format!("{} kB", file.size)]
                })
                .on_change(move |keys| chosen.set(keys));
            ui.window().child(table);
            parts = Some((files, table.node_id().unwrap()));
        })
        .unwrap();
    headless.run().unwrap();
    let (files, table) = parts.unwrap();
    Scene {
        app,
        headless,
        files,
        table,
    }
}

/// The median and the longest time of `run` in milliseconds.
fn measure(what: &str, run: impl FnMut(usize)) {
    measure_after(what, || (), run);
}

/// The same with something that happens before each run and is not counted.
fn measure_after(what: &str, mut prepare: impl FnMut(), mut run: impl FnMut(usize)) {
    let mut times: Vec<f64> = (0..RUNS)
        .map(|n| {
            prepare();
            let start = Instant::now();
            run(n);
            start.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    times.sort_by(f64::total_cmp);
    println!(
        "{what:<44} {:>9.3} ms {:>9.3} ms",
        times[RUNS / 2],
        times[RUNS - 1]
    );
}

/// The memory of the process, in bytes.
fn memory() -> Option<f64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with("VmRSS:"))?;
    let kilobytes: f64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kilobytes * 1024.0)
}

fn main() {
    let all: Vec<File> = (0..COUNT).map(file).collect();
    let before = memory();
    let scene = open(all.clone());
    if let (Some(before), Some(after)) = (before, memory()) {
        let each = (after - before) / COUNT as f64;
        println!("a record, with the copy of its content: {each:.0} bytes");
        // While they are replaced, the old and the new ones are there. It must not grow
        // after that.
        for times in [2, 20, 20] {
            for _ in 0..times {
                scene.files.set(all.clone());
                scene.headless.run().unwrap();
            }
            let each = (memory().unwrap_or(before) - before) / COUNT as f64;
            println!("all replaced {times} times more: {each:.0} bytes for each record");
        }
    }
    println!("{:<44} {:>12} {:>12}", "", "median", "longest");
    let mut copies: Vec<_> = (0..RUNS).map(|_| all.clone()).collect();
    let mut open_ones = Vec::new();
    measure("open a window with 100,000 records", |_| {
        open_ones.push(open(copies.pop().unwrap()));
    });
    drop(open_ones);
    let run = || scene.headless.run().unwrap();
    let files = scene.files;
    measure("change one record in view", |n| {
        files.update("src/folder/file-3.rs", |file| file.size = n as u64);
        run();
    });
    measure("insert a record at the front", |n| {
        files.insert(0, file(COUNT + n as u64));
        run();
    });
    let by_size = || {
        files.sort_by(|a, b| a.size.cmp(&b.size));
        run();
    };
    let by_name = || {
        files.sort_by(|a, b| a.name.cmp(&b.name));
        run();
    };
    // Each from the other order, so that there is always something to sort.
    measure_after("sort by a number", by_name, |_| by_size());
    measure_after("sort by a text", by_size, |_| by_name());
    measure("scroll by three rows", |n| {
        scene.headless.scroll(scene.table, n as f64 * 60.0);
        run();
    });
    measure("scroll to another place", |n| {
        scene.headless.scroll(scene.table, n as f64 * 100_000.0);
        run();
    });
    let rows = scene.headless.control(scene.table).unwrap().rows.count;
    let select = |count: usize| {
        #[allow(clippy::single_range_in_vec_init)]
        scene.headless.select_rows(scene.table, &[0..count]);
        run();
    };
    measure_after("select all, after one", || select(1), |_| select(rows));
    measure_after("select one, after all", || select(rows), |_| select(1));
    select(rows);
    measure_after("sort by a number, all selected", by_name, |_| by_size());
    measure_after("sort by a text, all selected", by_size, |_| by_name());
    drop(scene.app);
}
