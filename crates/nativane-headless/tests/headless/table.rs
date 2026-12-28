//! The rows of a Table: which are asked for and when, the selection, the columns.

// The lists of ranges here have one entry more often than not.
#![allow(clippy::single_range_in_vec_init)]

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use nativane_core::{
    Action, ActionError, Align, Application, EventKind, InputEvent, InputSink, Length, NodeId,
    PropertyId, RecordSource, Size, Strings, UsageError, Value, WidgetKind,
};
use nativane_headless::{Headless, HeadlessBackend};

type Asked = Rc<RefCell<Vec<Range<usize>>>>;
type Hook = Rc<RefCell<Option<Box<dyn FnMut(&Application)>>>>;

/// Records that are keys themselves. The first cell is the key, the others the key
/// with the number of the column.
#[derive(Clone, Default)]
struct Names {
    all: Rc<RefCell<Vec<String>>>,
    /// The ranges for which texts were asked.
    cells: Asked,
    /// The same for keys.
    keys: Asked,
    /// How often keys were looked up.
    finds: Rc<Cell<usize>>,
    /// Added to every text.
    mark: Rc<RefCell<String>>,
    /// Whether it cannot look keys up.
    is_simple: bool,
    /// Runs while texts are asked for.
    hook: Hook,
    /// Runs while keys are looked up.
    find_hook: Hook,
}

impl RecordSource for Names {
    fn cells(&mut self, app: &Application, rows: Range<usize>, columns: usize) -> Vec<String> {
        self.cells.borrow_mut().push(rows.clone());
        if let Some(hook) = self.hook.borrow_mut().as_mut() {
            hook(app);
        }
        let (all, mark) = (self.all.borrow(), self.mark.borrow());
        let texts = |name: &String| {
            let (name, mark) = (name.clone(), mark.clone());
            (0..columns).map(move |column| match column {
                0 => format!("{name}{mark}"),
                _ => format!("{name}{mark}/{column}"),
            })
        };
        all[rows].iter().flat_map(texts).collect()
    }

    fn keys(&mut self, _: &Application, rows: Range<usize>) -> Vec<String> {
        self.keys.borrow_mut().push(rows.clone());
        self.all.borrow()[rows].to_vec()
    }

    fn find(&mut self, app: &Application, keys: &[String]) -> Option<Vec<Option<usize>>> {
        self.finds.set(self.finds.get() + 1);
        if let Some(hook) = self.find_hook.borrow_mut().as_mut() {
            hook(app);
        }
        if self.is_simple {
            return None;
        }
        let all = self.all.borrow();
        let place = |key: &String| all.iter().position(|name| name == key);
        Some(keys.iter().map(place).collect())
    }
}

struct Scene {
    app: Application,
    headless: Headless,
    /// For input that the control itself would not send.
    sink: InputSink,
    window: NodeId,
    table: NodeId,
    columns: Vec<NodeId>,
    names: Names,
    /// What the handlers heard.
    log: Rc<RefCell<Vec<String>>>,
}

/// A Table of two columns, 224 high: ten rows are in view.
fn scene(count: usize) -> Scene {
    scene_with(count, false)
}

fn scene_with(count: usize, is_simple: bool) -> Scene {
    let mut outside = None;
    let app = Application::new(|sink| {
        let (backend, headless) = HeadlessBackend::new(sink.clone());
        outside = Some((headless, sink));
        Ok(backend)
    });
    let (app, (headless, sink)) = (app.unwrap(), outside.unwrap());
    let window = app.create(WidgetKind::Window).unwrap();
    let table = app.create(WidgetKind::Table).unwrap();
    let columns: Vec<_> = (0..2)
        .map(|_| app.create(WidgetKind::TableColumn).unwrap())
        .collect();
    for column in &columns {
        app.append(table, *column).unwrap();
    }
    app.append(window, table).unwrap();
    let all = (0..count).map(|n| format!("n{n}")).collect();
    let names = Names {
        all: Rc::new(RefCell::new(all)),
        is_simple,
        ..Names::default()
    };
    app.set_records(table, count, names.clone()).unwrap();
    let log = Rc::new(RefCell::new(Vec::new()));
    let heard = Rc::clone(&log);
    let change = move |event: &nativane_core::Event| {
        let Some(Value::Strings(keys)) = &event.value else {
            panic!("no keys")
        };
        heard
            .borrow_mut()
            .push(format!("change {}", keys.join(" ")));
    };
    app.set_handler(table, EventKind::Change, change).unwrap();
    let heard = Rc::clone(&log);
    app.set_handler(table, EventKind::Submit, move |_| {
        heard.borrow_mut().push("submit".into())
    })
    .unwrap();
    headless.run().unwrap();
    Scene {
        app,
        headless,
        sink,
        window,
        table,
        columns,
        names,
        log,
    }
}

impl Scene {
    fn run(&self) {
        self.headless.run().unwrap();
    }

    /// The ranges of texts asked for since the last call.
    fn asked(&self) -> Vec<Range<usize>> {
        self.names.cells.take()
    }

    fn heard(&self) -> Vec<String> {
        self.log.take()
    }

    fn text(&self, row: usize) -> Option<String> {
        let rows = self.headless.control(self.table).unwrap().rows;
        rows.get(row).map(|row| row.cells[0].clone())
    }

    fn selected(&self) -> Vec<Range<usize>> {
        self.headless
            .control(self.table)
            .unwrap()
            .rows
            .selected
            .to_vec()
    }

    fn selection(&self) -> Vec<String> {
        match self.app.property(self.table, PropertyId::Selection) {
            Ok(Value::Strings(keys)) => keys.to_vec(),
            other => panic!("{other:?}"),
        }
    }

    fn select(&self, keys: &[&str]) {
        self.app
            .set(self.table, PropertyId::Selection, strings(keys))
            .unwrap();
    }

    fn multiple(&self) {
        self.app
            .set(self.table, PropertyId::Multiple, true)
            .unwrap();
        self.run();
    }

    /// The rows in view that have no texts.
    fn empty_rows(&self) -> Vec<usize> {
        let table = self.headless.control(self.table).unwrap();
        let is_empty = |row: &usize| {
            let row = table.rows.get(*row);
            row.is_none_or(|row| row.cells.is_empty())
        };
        table.rows_in_view.filter(is_empty).collect()
    }

    /// Clicks on a header, each of which leaves this many records. They wait for the
    /// next turn.
    fn click_changes_number<const N: usize>(&self, counts: [usize; N]) {
        let (column, table) = (self.columns[0], self.table);
        let (app, mut counts) = (self.app.downgrade(), counts.into_iter());
        let change = move |_: &nativane_core::Event| {
            let count = counts.next().unwrap();
            let app = app.upgrade().unwrap();
            app.set_records(table, count, scene_names(count)).unwrap();
        };
        self.app
            .set_handler(column, EventKind::Click, change)
            .unwrap();
        for _ in 0..N {
            self.sink.push(InputEvent::Click { node: column });
        }
    }

    /// Changes the records and says so.
    fn change(&self, change: impl FnOnce(&mut Vec<String>)) {
        change(&mut self.names.all.borrow_mut());
        let count = self.names.all.borrow().len();
        self.app.reset_records(self.table, count).unwrap();
    }
}

fn strings(keys: &[&str]) -> Value {
    Value::Strings(
        keys.iter()
            .map(|key| (*key).to_owned())
            .collect::<Strings>(),
    )
}

#[test]
fn a_window_opens_with_forty_rows_in_one_batch() {
    let scene = scene(100_000);
    assert_eq!(scene.asked(), [0..40]);
    let table = scene.headless.control(scene.table).unwrap();
    assert_eq!((table.rows.count, table.rows.rows.len()), (100_000, 40));
    assert_eq!(table.rows_in_view, 0..10);
    assert_eq!(table.rows.get(3).unwrap().cells, ["n3", "n3/1"]);
}

#[test]
fn scrolling_asks_only_for_what_is_missing_and_not_at_every_step() {
    let scene = scene(100_000);
    scene.asked();
    let scroll = |row: i32| {
        scene.headless.scroll(scene.table, f64::from(row) * 20.0);
        scene.run();
        scene.asked()
    };
    // Three times the margin in the direction in which the user scrolls, and again when
    // half of it is left.
    assert_eq!(scroll(1), [40..71]);
    for row in 2..=31 {
        assert_eq!(scroll(row), []);
    }
    assert_eq!(scroll(32), [71..102]);
    // Behind the view as much is kept as there is ahead of it at most.
    for row in 33..=62 {
        assert_eq!(scroll(row), []);
    }
    assert_eq!(scroll(63), [102..133]);
    let table = scene.headless.control(scene.table).unwrap();
    assert_eq!((table.rows.first, table.rows.rows.len()), (3, 130));
    // A record that is kept so is fetched again like any other.
    scene.names.mark.replace("!".into());
    scene.app.update_record(scene.table, 3).unwrap();
    scene.run();
    assert_eq!(scene.asked(), [3..4]);
    assert_eq!(scene.text(3).as_deref(), Some("n3!"));
    scene.names.mark.replace(String::new());
    // Far away nothing of it is of use.
    scene.headless.scroll(scene.table, 50_000.0 * 20.0);
    scene.run();
    assert_eq!(scene.asked(), [49_980..50_030]);
    assert_eq!(
        scene.headless.control(scene.table).unwrap().rows.first,
        49_980
    );
}

/// What the moves of a view to each of `rows` ask for, one turn for each.
fn visit(scene: &Scene, rows: &[usize]) -> Vec<Range<usize>> {
    let scroll = |row: &usize| {
        scene.headless.scroll(scene.table, *row as f64 * 20.0);
        scene.run();
        scene.asked()
    };
    rows.iter().flat_map(scroll).collect()
}

#[test]
fn a_view_that_turns_back_asks_once_and_comes_to_rest() {
    let scene = scene(100_000);
    visit(&scene, &[1_000, 1_001]);
    assert_eq!(visit(&scene, &[1_000]), [940..980]);
    assert_eq!(visit(&scene, &[1_001, 1_000, 1_001, 1_000]), []);
}

#[test]
fn a_view_that_moves_back_and_forth_comes_to_rest_wherever_it_is() {
    for (count, in_view) in [
        (100_000_usize, 10),
        (100_000, 40),
        (200, 10),
        (55, 10),
        (15, 10),
    ] {
        // By one row, by a page less one, and by a whole page.
        for step in [1, in_view - 1, in_view] {
            let last = count - in_view;
            for from in [0, last / 2, last.saturating_sub(step)] {
                let scene = scene(count);
                let size = Size {
                    width: 400.0,
                    height: 24.0 + in_view as f64 * 20.0,
                };
                scene.headless.resize(scene.window, size).unwrap();
                scene.run();
                let there = [from, from + step.min(last - from)];
                // Once in each direction may ask.
                visit(&scene, &[there, there].concat());
                let asked = visit(&scene, &[there, there, there].concat());
                let case = (count, in_view, step, from);
                assert_eq!(asked, [], "{case:?}");
                assert_eq!(scene.empty_rows(), [], "{case:?}");
            }
        }
    }
}

#[test]
fn several_reports_before_a_turn_are_answered_once() {
    let scene = scene(100_000);
    scene.asked();
    for row in [100.0, 5_000.0, 70_000.0] {
        scene.headless.scroll(scene.table, row * 20.0);
    }
    assert_eq!(scene.app.is_current(scene.window), Ok(false));
    scene.run();
    assert_eq!(scene.asked(), [69_980..70_030]);
    assert_eq!(scene.app.is_current(scene.window), Ok(true));
}

#[test]
fn a_higher_table_asks_for_a_larger_margin() {
    let scene = scene(1_000);
    scene.asked();
    let size = Size {
        width: 400.0,
        height: 24.0 + 40.0 * 20.0,
    };
    scene.headless.resize(scene.window, size).unwrap();
    scene.run();
    assert_eq!(scene.asked(), [40..80]);
}

#[test]
fn one_changed_record_is_asked_for_alone_and_only_where_it_is_held() {
    let scene = scene(1_000);
    scene.asked();
    scene.names.mark.replace("!".into());
    scene.app.update_record(scene.table, 5).unwrap();
    scene.app.update_record(scene.table, 6).unwrap();
    scene.app.update_record(scene.table, 9).unwrap();
    scene.app.update_record(scene.table, 500).unwrap();
    scene.run();
    assert_eq!(scene.asked(), [5..7, 9..10]);
    assert_eq!(scene.text(5).as_deref(), Some("n5!"));
    assert_eq!(scene.text(7).as_deref(), Some("n7"));
    scene.app.update_record(scene.table, 500).unwrap();
    assert!(!scene.app.is_turn_requested());
    let error = scene.app.update_record(scene.table, 1_000).unwrap_err();
    assert_eq!(
        error,
        UsageError::NoSuchRecord {
            index: 1_000,
            count: 1_000
        }
    );
}

#[test]
fn a_range_from_before_a_change_never_asks_for_an_old_place() {
    let scene = scene(1_000);
    scene.headless.scroll(scene.table, 900.0 * 20.0);
    scene.run();
    scene.asked();
    // Reported, not handled, and then there are only 30.
    scene.headless.scroll(scene.table, 950.0 * 20.0);
    scene.change(|names| names.truncate(30));
    scene.run();
    assert_eq!(scene.asked(), [0..30]);
    let table = scene.headless.control(scene.table).unwrap();
    assert_eq!((table.rows_in_view, table.rows.count), (20..30, 30));
    scene.change(Vec::clear);
    scene.run();
    assert_eq!(scene.asked(), []);
    assert_eq!(scene.headless.control(scene.table).unwrap().rows.count, 0);
}

#[test]
fn a_restless_backend_does_not_keep_the_application_from_settling() {
    let scene = scene(100_000);
    scene.asked();
    scene.headless.be_restless(true);
    scene.headless.scroll(scene.table, 5_000.0 * 20.0);
    scene.run();
    assert!(!scene.app.is_turn_requested());
    assert!(scene.asked().len() <= 9);
    assert_eq!(scene.app.is_current(scene.window), Ok(true));
    // It has its rows again as soon as the backend is reasonable.
    scene.headless.be_restless(false);
    scene.headless.scroll(scene.table, 40.0 * 20.0);
    scene.run();
    assert_eq!(scene.empty_rows(), []);
}

/// Every report in a turn counts, however many the changes of the application cause.
#[test]
fn many_changes_in_one_turn_leave_no_row_empty() {
    let scene = scene(1_000);
    let size = Size {
        width: 400.0,
        height: 24.0 + 49.0 * 20.0,
    };
    scene.headless.resize(scene.window, size).unwrap();
    scene.run();
    // A filter is typed and then cleared.
    scene.click_changes_number([19, 18, 17, 16, 15, 14, 13, 12, 1_000]);
    scene.run();
    assert_eq!(scene.empty_rows(), []);

    scene.click_changes_number([19, 18, 17, 16, 15, 14, 13, 12, 11, 1_000]);
    scene.app.scroll_to_record(scene.table, "n900").unwrap();
    scene.app.run_turn().unwrap();
    assert_eq!(scene.empty_rows(), []);
    assert!(!scene.app.is_turn_requested());
}

#[test]
fn records_that_change_while_places_are_looked_up_send_no_old_places() {
    // By another Table that is asked after this one.
    let scene = scene(100);
    let (table, app) = (scene.table, scene.app.clone());
    let second = app.create(WidgetKind::Table).unwrap();
    let column = app.create(WidgetKind::TableColumn).unwrap();
    app.append(second, column).unwrap();
    let rows = app.create(WidgetKind::Column).unwrap();
    app.detach(table).unwrap();
    app.append(rows, table).unwrap();
    app.append(rows, second).unwrap();
    app.append(scene.window, rows).unwrap();
    let source = scene_names(5);
    app.set_records(second, 5, source.clone()).unwrap();
    scene.select(&["n50"]);
    scene.run();
    assert_eq!(scene.selected(), [50..51]);
    let once = |mut change: Box<dyn FnMut(&Application)>| {
        let mut is_done = false;
        Some(Box::new(move |app: &Application| {
            if !std::mem::replace(&mut is_done, true) {
                change(app);
            }
        }) as Box<dyn FnMut(&Application)>)
    };
    let few = scene_names(3);
    let replace = move |app: &Application| app.set_records(table, 3, few.clone()).unwrap();
    source.hook.replace(once(Box::new(replace)));
    scene.app.update_record(table, 0).unwrap();
    scene.app.update_record(second, 0).unwrap();
    scene.run();
    assert_eq!(scene.selected(), []);

    // A selection that is set then is looked up too.
    let select = move |app: &Application| {
        app.set(table, PropertyId::Selection, strings(&["n1"]))
            .unwrap();
    };
    source.hook.replace(once(Box::new(select)));
    scene.app.update_record(table, 0).unwrap();
    scene.app.update_record(second, 0).unwrap();
    scene.run();
    assert_eq!(scene.selected(), [1..2]);

    // By the Table's own function that finds records.
    let all = scene_names(100);
    app.set_records(table, 100, all.clone()).unwrap();
    scene.select(&["n50"]);
    scene.run();
    let few = scene_names(3);
    let replace = move |app: &Application| app.set_records(table, 3, few.clone()).unwrap();
    all.find_hook.replace(once(Box::new(replace)));
    scene.app.reset_records(table, 100).unwrap();
    scene.run();
    assert_eq!(scene.selected(), []);
}

#[test]
fn posted_callbacks_that_share_a_batch_share_the_question() {
    let scene = scene(1_000);
    scene.asked();
    let poster = scene.app.poster();
    for n in 0..50 {
        let table = scene.table;
        poster
            .post(move |app| app.update_record(table, n % 3).unwrap())
            .unwrap();
    }
    scene.app.run_turn().unwrap();
    assert_eq!(scene.asked(), [0..3]);
}

#[test]
fn the_functions_only_compute() {
    let scene = scene(100);
    let source = scene.app.create_source().unwrap();
    let errors = Rc::new(RefCell::new(Vec::new()));
    let (heard, table) = (Rc::clone(&errors), scene.table);
    scene
        .names
        .hook
        .replace(Some(Box::new(move |app: &Application| {
            let mut heard = heard.borrow_mut();
            heard.push(app.source_changed(source));
            heard.push(app.reset_records(table, 5));
            heard.push(app.update_record(table, 5));
            assert!(app.run_turn().is_err());
        })));
    scene.change(|names| names.push("new".into()));
    scene.run();
    assert_eq!(errors.take(), vec![Err(UsageError::Recomputing); 3]);
    assert!(!scene.app.is_turn_requested());
}

#[test]
fn a_function_that_destroys_its_table_or_replaces_the_records_does_no_harm() {
    let scene = scene(100);
    let (table, other) = (scene.table, scene_names(3));
    let names = other.clone();
    let mut is_done = false;
    scene
        .names
        .hook
        .replace(Some(Box::new(move |app: &Application| {
            if !std::mem::replace(&mut is_done, true) {
                app.set_records(table, 3, names.clone()).unwrap();
            }
        })));
    scene.change(|_| {});
    scene.run();
    assert_eq!(other.cells.take(), [0..3]);
    assert_eq!(scene.text(0).as_deref(), Some("n0"));
    other.hook.replace(Some(Box::new(move |app: &Application| {
        let _ = app.destroy(table);
    })));
    scene.app.reset_records(table, 3).unwrap();
    scene.run();
    assert!(scene.headless.control(table).is_none());
}

fn scene_names(count: usize) -> Names {
    let all = (0..count).map(|n| format!("n{n}")).collect();
    Names {
        all: Rc::new(RefCell::new(all)),
        ..Names::default()
    }
}

#[test]
fn a_function_that_panics_leaves_empty_rows_and_is_not_repeated() {
    let scene = scene(100);
    scene
        .names
        .hook
        .replace(Some(Box::new(|_: &Application| panic!("no text"))));
    scene.change(|names| names.push("last".into()));
    assert!(catch_unwind(AssertUnwindSafe(|| scene.app.run_turn())).is_err());
    scene.names.hook.replace(None);
    scene.asked();
    scene.run();
    assert_eq!(scene.asked(), []);
    let rows = scene.headless.control(scene.table).unwrap().rows;
    assert_eq!((rows.count, rows.rows.len()), (101, 30));
    assert!(rows.get(0).unwrap().cells.is_empty());
    scene.app.update_record(scene.table, 0).unwrap();
    scene.run();
    assert_eq!(scene.text(0).as_deref(), Some("n0"));
}

/// Also those that it was not asked for before the panic.
#[test]
fn a_panic_leaves_every_row_empty_that_was_to_be_asked_for() {
    let scene = scene(100);
    let hook: Box<dyn FnMut(&Application)> = Box::new(|_| panic!("no text"));
    scene.names.hook.replace(Some(hook));
    scene.app.update_record(scene.table, 2).unwrap();
    scene.app.update_record(scene.table, 5).unwrap();
    assert!(catch_unwind(AssertUnwindSafe(|| scene.app.run_turn())).is_err());
    scene.names.hook.replace(None);
    scene.run();
    assert_eq!(scene.empty_rows(), [2, 5]);
}

#[test]
fn a_table_takes_a_hundred_million_records_and_no_more() {
    let scene = scene(1);
    let count = nativane_core::MAX_RECORDS;
    let error = scene.app.reset_records(scene.table, count + 1);
    assert_eq!(error, Err(UsageError::TooManyRecords(count + 1)));
    let error = scene
        .app
        .set_records(scene.table, count + 1, scene_names(1))
        .unwrap_err();
    assert_eq!(error, UsageError::TooManyRecords(count + 1));
    assert!(!scene.app.is_turn_requested());

    struct Numbers;
    impl RecordSource for Numbers {
        fn cells(&mut self, _: &Application, rows: Range<usize>, columns: usize) -> Vec<String> {
            let texts = rows.flat_map(|row| vec![row.to_string(); columns]);
            texts.collect()
        }
        fn keys(&mut self, _: &Application, rows: Range<usize>) -> Vec<String> {
            rows.map(|row| row.to_string()).collect()
        }
        fn find(&mut self, _: &Application, keys: &[String]) -> Option<Vec<Option<usize>>> {
            Some(keys.iter().map(|key| key.parse().ok()).collect())
        }
    }
    scene.app.set_records(scene.table, count, Numbers).unwrap();
    let last = (count - 1).to_string();
    scene.app.scroll_to_record(scene.table, &last).unwrap();
    scene.select(&[&last]);
    scene.run();
    assert_eq!(scene.text(count - 1), Some(last));
    assert_eq!(scene.selected(), [count - 1..count]);
}

#[test]
fn sorting_keeps_the_selection_and_asks_for_the_texts_once() {
    let scene = scene(1_000);
    scene.select(&["n3"]);
    scene.run();
    assert_eq!(scene.selected(), [3..4]);
    scene.asked();
    scene.change(|names| names.reverse());
    scene.run();
    assert_eq!(scene.asked(), [0..30]);
    assert_eq!(scene.selected(), [996..997]);
    assert_eq!(
        (scene.selection(), scene.heard()),
        (vec!["n3".into()], vec![])
    );
}

#[test]
fn a_record_that_goes_is_not_selected_until_it_comes_back() {
    let scene = scene_with(10, true);
    scene.select(&["n3"]);
    scene.change(|names| drop(names.remove(3)));
    scene.run();
    assert_eq!(
        (scene.selected(), scene.selection()),
        (vec![], vec!["n3".into()])
    );
    // Enter is about nothing then.
    let node = scene.table;
    assert!(scene.app.perform(node, &Action::Submit).is_err());
    scene.sink.push(InputEvent::Submit { node });
    scene.run();
    assert_eq!(scene.heard(), Vec::<String>::new());
    scene.change(|names| names.insert(0, "n3".into()));
    scene.run();
    assert_eq!((scene.selected(), scene.heard()), (vec![0..1], vec![]));
}

#[test]
fn a_click_that_waits_means_the_row_that_the_user_saw() {
    let scene = scene(100);
    scene.headless.select_rows(scene.table, &[2..3]);
    scene.change(|names| names.reverse());
    scene.run();
    assert_eq!(scene.heard(), ["change n2"]);
    assert_eq!(scene.selected(), [97..98]);
}

#[test]
fn a_handler_that_changes_the_records_does_not_undo_what_the_user_selects_next() {
    let scene = scene(100);
    scene.multiple();
    let names = scene.names.clone();
    let table = scene.table;
    let app = scene.app.downgrade();
    let log = Rc::clone(&scene.log);
    let change = move |event: &nativane_core::Event| {
        let Some(Value::Strings(keys)) = &event.value else {
            return;
        };
        log.borrow_mut().push(keys.join(" "));
        names
            .all
            .borrow_mut()
            .insert(0, format!("new{}", keys.len()));
        let count = names.all.borrow().len();
        app.upgrade().unwrap().reset_records(table, count).unwrap();
    };
    scene
        .app
        .set_handler(table, EventKind::Change, change)
        .unwrap();
    scene.headless.select_rows(table, &[4..5]);
    scene.headless.select_rows(table, &[4..6]);
    scene.run();
    assert_eq!(scene.heard(), ["n4", "n4 n5"]);
    assert_eq!(scene.selected(), [6..8]);
}

#[test]
fn everything_selected_carries_all_keys_and_makes_no_texts() {
    let scene = scene(100_000);
    scene.multiple();
    scene.asked();
    scene.names.keys.take();
    scene.headless.select_rows(scene.table, &[0..100_000]);
    scene.run();
    assert_eq!((scene.selection().len(), scene.asked()), (100_000, vec![]));
    assert_eq!(scene.names.keys.take(), [40..100_000]);
    // The content of one needs no look at the others.
    let finds = scene.names.finds.get();
    scene.app.update_record(scene.table, 1).unwrap();
    scene.run();
    assert_eq!(scene.names.finds.get(), finds);
}

#[test]
fn a_bound_selection_undoes_what_the_application_does_not_take_over() {
    let scene = scene(100);
    let source = scene.app.create_source().unwrap();
    let value = |_: &Application| Some(strings(&["n1"]));
    scene
        .app
        .bind(scene.table, PropertyId::Selection, &[source], value)
        .unwrap();
    scene.run();
    assert_eq!(scene.selected(), [1..2]);
    scene.headless.select_rows(scene.table, &[5..6]);
    scene.run();
    assert_eq!(
        (scene.selected(), scene.heard()),
        (vec![1..2], vec!["change n5".into()])
    );
}

#[test]
fn without_multiple_the_first_one_is_shown_and_the_value_stays() {
    let scene = scene(100);
    scene.select(&["n7", "n2", "gone"]);
    scene.run();
    assert_eq!(scene.selected(), [2..3]);
    assert_eq!(scene.selection(), ["n7", "n2", "gone"]);
    scene.multiple();
    assert_eq!(scene.selected(), [2..3, 7..8]);
    scene
        .app
        .set(scene.table, PropertyId::Multiple, false)
        .unwrap();
    scene.run();
    assert_eq!(scene.selected(), [2..3]);
    assert_eq!(scene.selection(), ["n7", "n2", "gone"]);
    assert_eq!(scene.heard(), Vec::<String>::new());
}

#[test]
fn actions_name_records_by_their_keys() {
    let scene = scene(1_000);
    let perform = |action: Action| scene.app.perform(scene.table, &action);
    let failed = |result| assert!(matches!(result, Err(ActionError::Failed(_))), "{result:?}");
    failed(perform(Action::Submit));
    failed(perform(Action::SetValue("none".into())));
    failed(perform(Action::SetValue(strings(&["n1", "n2"]))));
    assert!(!scene.app.is_turn_requested());
    perform(Action::SetValue("n2".into())).unwrap();
    scene.run();
    perform(Action::Submit).unwrap();
    scene.run();
    assert_eq!(scene.heard(), ["change n2", "submit"]);
    perform(Action::ScrollToKey("n500".into())).unwrap();
    scene.run();
    let view = scene.headless.control(scene.table).unwrap().rows_in_view;
    assert_eq!(view, 491..501);
    assert!(scene.text(500).is_some());
    scene.multiple();
    perform(Action::SetValue(strings(&["n9", "n1"]))).unwrap();
    scene.run();
    assert_eq!(scene.heard(), ["change n1 n9"]);
}

#[test]
fn a_record_is_scrolled_to_as_soon_as_it_is_there() {
    let scene = scene(1_000);
    scene.change(|names| names.push("last".into()));
    scene.app.scroll_to_record(scene.table, "gone").unwrap();
    scene.app.scroll_to_record(scene.table, "last").unwrap();
    scene.app.run_turn().unwrap();
    assert_eq!(scene.text(1_000).as_deref(), Some("last"));
    assert!(!scene.app.is_turn_requested());
    let error = scene
        .app
        .scroll_to_record(scene.window, "last")
        .unwrap_err();
    assert_eq!(error, UsageError::TakesNoRecords(WidgetKind::Window));
}

#[test]
fn columns_come_go_and_hide() {
    let scene = scene(100);
    let (app, table) = (&scene.app, scene.table);
    let width = || scene.headless.control(table).unwrap().frame.width;
    let row = || {
        scene
            .headless
            .control(table)
            .unwrap()
            .rows
            .get(0)
            .unwrap()
            .cells
            .clone()
    };
    assert_eq!(width(), 240.0);
    scene.asked();
    let third = app.create(WidgetKind::TableColumn).unwrap();
    app.set(third, PropertyId::Width, Length::px(50.0).unwrap())
        .unwrap();
    app.append(table, third).unwrap();
    scene.run();
    assert_eq!((scene.asked(), row().len()), (vec![0..30], 3));
    assert_eq!(app.observe(third).unwrap().unwrap().frame.x, 240.0);
    // A hidden one keeps its text, and one that moves gets that of its new place.
    app.set(scene.columns[0], PropertyId::Visible, false)
        .unwrap();
    app.insert(table, third, 0).unwrap();
    scene.run();
    assert_eq!((scene.asked(), row().len()), (vec![], 3));
    assert_eq!(app.observe(third).unwrap().unwrap().frame.x, 0.0);
    assert_eq!(app.observe(scene.columns[0]), Ok(None));
    app.destroy(third).unwrap();
    app.detach(scene.columns[1]).unwrap();
    scene.run();
    assert_eq!(row(), ["n0"]);
}

#[test]
fn the_natural_width_follows_the_columns() {
    let scene = scene(100);
    let row = scene.app.create(WidgetKind::Row).unwrap();
    scene.app.detach(scene.table).unwrap();
    scene.app.append(row, scene.table).unwrap();
    scene.app.append(scene.window, row).unwrap();
    scene.run();
    let frame = || scene.headless.control(scene.table).unwrap().frame;
    assert_eq!((frame().width, frame().height), (240.0, 224.0));
    scene
        .app
        .set(
            scene.columns[0],
            PropertyId::Width,
            Length::px(20.0).unwrap(),
        )
        .unwrap();
    scene.run();
    assert_eq!(frame().width, 140.0);
    // It gives way in both directions, as what scrolls does.
    scene
        .app
        .set(row, PropertyId::Align, Align::Stretch)
        .unwrap();
    scene.run();
    scene
        .headless
        .resize(
            scene.window,
            Size {
                width: 90.0,
                height: 100.0,
            },
        )
        .unwrap();
    scene.run();
    assert_eq!((frame().width, frame().height), (90.0, 100.0));
}

#[test]
fn a_header_reacts_only_if_somebody_hears_it() {
    let scene = scene(10);
    let column = scene.columns[0];
    let is_clickable = || scene.headless.control(column).unwrap().is_clickable;
    let click = || scene.app.perform(column, &Action::Click);
    assert!(!is_clickable());
    assert!(matches!(click(), Err(ActionError::Failed(_))));
    let log = Rc::clone(&scene.log);
    let hear = move |_: &nativane_core::Event| log.borrow_mut().push("click".into());
    scene
        .app
        .set_handler(column, EventKind::Click, hear)
        .unwrap();
    scene.run();
    assert!(is_clickable());
    click().unwrap();
    scene.run();
    assert_eq!(scene.heard(), ["click"]);
    scene.app.remove_handler(column, EventKind::Click).unwrap();
    scene.run();
    assert!(!is_clickable());
}

#[test]
fn a_table_takes_columns_only_and_a_column_nothing_else() {
    let scene = scene(1);
    let label = scene.app.create(WidgetKind::Label).unwrap();
    let error = scene.app.append(scene.table, label).unwrap_err();
    let (parent, child) = (WidgetKind::Table, WidgetKind::Label);
    assert_eq!(error, UsageError::InvalidParent { parent, child });
    let row = scene.app.create(WidgetKind::Row).unwrap();
    assert!(scene.app.append(row, scene.columns[0]).is_err());
    assert_eq!(scene.app.parent(scene.columns[0]), Ok(Some(scene.table)));
}

/// The Table of a scene in a Dialog that is not open yet, before a primary Button. The
/// Window has another Button.
fn in_a_dialog(scene: &Scene) -> (NodeId, NodeId) {
    let app = &scene.app;
    let node = |kind| app.create(kind).unwrap();
    app.detach(scene.table).unwrap();
    app.append(scene.window, node(WidgetKind::Button)).unwrap();
    let (dialog, column) = (node(WidgetKind::Dialog), node(WidgetKind::Column));
    let open = node(WidgetKind::Button);
    app.set(open, PropertyId::Primary, true).unwrap();
    app.append(column, scene.table).unwrap();
    app.append(column, open).unwrap();
    app.append(dialog, column).unwrap();
    for (node, kind, entry) in [
        (open, EventKind::Click, "open"),
        (dialog, EventKind::Closed, "closed"),
    ] {
        let log = Rc::clone(&scene.log);
        let note = move |_: &_| log.borrow_mut().push(entry.into());
        app.set_handler(node, kind, note).unwrap();
    }
    (dialog, open)
}

#[test]
fn enter_in_a_table_is_a_submit_or_presses_the_primary_button() {
    let scene = scene(10);
    let (dialog, _) = in_a_dialog(&scene);
    scene.app.open(dialog, scene.window).unwrap();
    scene.run();
    let table = scene.table;
    let enter = || {
        scene.headless.press_enter(dialog);
        scene.run();
        scene.heard()
    };
    let double_click = || {
        scene.sink.push(InputEvent::Submit { node: table });
        scene.run();
        scene.heard()
    };
    // Nothing is selected.
    assert_eq!(enter(), ["open"]);
    scene.select(&["n3"]);
    scene.run();
    assert_eq!(enter(), ["submit"]);
    assert_eq!(double_click(), ["submit"]);
    // Handled in the order in which the user did it.
    scene.select(&[]);
    scene.run();
    scene.headless.select_rows(table, &[2..3]);
    assert_eq!(enter(), ["change n2", "submit"]);

    // No row has what is selected.
    scene.change(|names| drop(names.remove(2)));
    scene.run();
    assert_eq!(enter(), ["open"]);
    scene.select(&["n3"]);
    scene.run();

    // Nobody has a use for the key, and a double click is none.
    scene.app.remove_handler(table, EventKind::Submit).unwrap();
    assert_eq!(enter(), ["open"]);
    assert_eq!(double_click(), Vec::<String>::new());
    scene.app.perform(table, &Action::Submit).unwrap();
    scene.run();
    assert_eq!(scene.heard(), ["open"]);

    // It was pressed in a Table that the user cannot operate any more.
    scene.headless.press_enter(dialog);
    scene.app.set(table, PropertyId::Enabled, false).unwrap();
    scene.run();
    assert_eq!(scene.heard(), Vec::<String>::new());
}

#[test]
fn a_dialog_comes_up_with_the_rows_of_its_table_and_gives_it_the_focus() {
    let scene = scene(10);
    let (dialog, _) = in_a_dialog(&scene);
    scene.change(|names| *names = (0..1_000).map(|n| format!("n{n}")).collect());
    scene.app.scroll_to_record(scene.table, "n900").unwrap();
    scene.app.open(dialog, scene.window).unwrap();
    scene.run();
    let table = scene.headless.control(scene.table).unwrap();
    assert!(
        table.rows_in_view.contains(&900),
        "{:?}",
        table.rows_in_view
    );
    assert_eq!(scene.empty_rows(), Vec::<usize>::new());
    assert!(table.focused);

    // The application may give it to another control.
    let scene = self::scene(10);
    let (dialog, open) = in_a_dialog(&scene);
    scene.app.open(dialog, scene.window).unwrap();
    scene.app.focus(open).unwrap();
    scene.run();
    assert!(scene.headless.control(open).unwrap().focused);
}

#[test]
fn rows_can_be_scrolled_to_behind_a_dialog() {
    let scene = scene(1_000);
    let dialog = scene.app.create(WidgetKind::Dialog).unwrap();
    scene.app.open(dialog, scene.window).unwrap();
    scene.run();
    scene.app.scroll_to_record(scene.table, "n900").unwrap();
    scene.run();
    let table = scene.headless.control(scene.table).unwrap();
    assert!(
        table.rows_in_view.contains(&900),
        "{:?}",
        table.rows_in_view
    );
    assert_eq!(scene.empty_rows(), Vec::<usize>::new());
    // The user cannot select any there.
    let select = Action::SetValue(strings(&["n900"]));
    let covered = Err(ActionError::Covered(dialog));
    assert_eq!(scene.app.perform(scene.table, &select), covered);
}

#[test]
fn a_dialog_that_closes_stores_the_selection_and_asks_for_no_more_rows() {
    let scene = scene(100);
    let (dialog, open) = in_a_dialog(&scene);
    scene.app.open(dialog, scene.window).unwrap();
    scene.run();
    let app = scene.app.downgrade();
    let close = move |_: &_| app.upgrade().unwrap().close(dialog).unwrap();
    scene
        .app
        .set_handler(open, EventKind::Click, close)
        .unwrap();
    // The place for an application to let go of its records, without a word.
    let (all, log) = (Rc::clone(&scene.names.all), Rc::clone(&scene.log));
    let closed = move |_: &_| {
        all.borrow_mut().clear();
        log.borrow_mut().push("closed".into());
    };
    scene
        .app
        .set_handler(dialog, EventKind::Closed, closed)
        .unwrap();
    scene.asked();
    // The click on the Button and what the user did to the rows wait together.
    scene.sink.push(InputEvent::Click { node: open });
    scene.headless.select_rows(scene.table, &[2..3]);
    scene.headless.press_enter(dialog);
    scene.run();
    assert_eq!(scene.heard(), ["change n2", "closed"]);
    assert_eq!(scene.asked(), Vec::<Range<usize>>::new());
    // Only the test has the records.
    assert_eq!(Rc::strong_count(&scene.names.finds), 1);
}
