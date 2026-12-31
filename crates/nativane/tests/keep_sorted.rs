//! Records that a click on a header sorts and that stay sorted, through their public
//! interface.

#![allow(clippy::unwrap_used)]
// A list of ranges with one entry.
#![allow(clippy::single_range_in_vec_init)]

use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use nativane::headless::Headless;
use nativane::untyped::{Action, Application, PropertyId};
use nativane::{App, IntoValue, Records, SortOrder, Table, TableColumn, Ui};
use proptest::prelude::*;

#[derive(Clone, Debug, PartialEq)]
struct File {
    name: String,
    size: u64,
}

fn file(name: &str, size: u64) -> File {
    let name = name.into();
    File { name, size }
}

fn by_name(a: &File, b: &File) -> Ordering {
    a.name.cmp(&b.name)
}

fn by_size(a: &File, b: &File) -> Ordering {
    a.size.cmp(&b.size)
}

/// A running application with a Table of files and its two columns.
struct Scene {
    ui: Ui,
    app: Application,
    headless: Headless,
    files: Records<File>,
    table: Table,
    name: TableColumn,
    size: TableColumn,
    errors: Rc<RefCell<Vec<String>>>,
}

/// With the files `c2 a1 d1 b2`.
fn scene() -> Scene {
    let errors: Rc<RefCell<Vec<String>>> = Rc::default();
    let log = Rc::clone(&errors);
    let mut parts = None;
    let (app, headless) = App::new("dev.nativane.Test")
        .on_error(move |error| {
            assert_eq!(error.location.file(), file!());
            let text = format!("{}.{}: {}", error.receiver, error.method, error.source);
            log.borrow_mut().push(text);
        })
        .start_headless(|ui| {
            let all = [file("c", 2), file("a", 1), file("d", 1), file("b", 2)];
            let files = ui.records(all, |file| file.name.clone());
            let name = ui.table_column().text("Name");
            let size = ui.table_column().text("Size");
            let table = ui
                .table()
                .child(name)
                .child(size)
                .multiple(true)
                .records(files, |file| [file.name.clone(), file.size.to_string()]);
            ui.window().child(ui.column().child(table));
            parts = Some((ui, files, table, name, size));
        })
        .unwrap();
    headless.run().unwrap();
    let (ui, files, table, name, size) = parts.unwrap();
    Scene {
        ui,
        app,
        headless,
        files,
        table,
        name,
        size,
        errors,
    }
}

impl Scene {
    fn keep(&self) {
        self.files.keep_sorted(self.name, by_name);
        self.files.keep_sorted(self.size, by_size);
    }

    /// What a Table shows, such as `a1 b2`, after the turns that were requested.
    fn shown_in(&self, table: Table) -> String {
        self.headless.run().unwrap();
        let rows = self
            .headless
            .control(table.node_id().unwrap())
            .unwrap()
            .rows;
        let rows = rows.rows.iter().map(|row| row.cells.concat());
        rows.collect::<Vec<_>>().join(" ")
    }

    fn shown(&self) -> String {
        self.shown_in(self.table)
    }

    fn click(&self, column: TableColumn) {
        self.headless.run().unwrap();
        self.app
            .perform(column.node_id().unwrap(), &Action::Click)
            .unwrap();
        self.headless.run().unwrap();
    }

    /// The arrows of the columns, `^` for ascending, `v` for descending.
    fn arrows(&self, columns: &[TableColumn]) -> String {
        self.headless.run().unwrap();
        let arrow = |column: &TableColumn| {
            let control = self.headless.control(column.node_id().unwrap()).unwrap();
            let value = control.value(PropertyId::Sort).cloned();
            match value {
                Some(value) if value == SortOrder::Ascending.into_value().unwrap() => '^',
                Some(value) if value == SortOrder::Descending.into_value().unwrap() => 'v',
                _ => '-',
            }
        };
        columns.iter().map(arrow).collect()
    }

    fn both(&self) -> String {
        self.arrows(&[self.name, self.size])
    }

    fn errors(&self) -> Vec<String> {
        self.errors.take()
    }
}

#[test]
fn the_first_column_sorts_and_a_click_changes_it() {
    let scene = scene();
    scene.keep();
    assert_eq!(
        (scene.shown(), scene.both()),
        ("a1 b2 c2 d1".into(), "^-".into())
    );

    scene.click(scene.name);
    assert_eq!(
        (scene.shown(), scene.both()),
        ("d1 c2 b2 a1".into(), "v-".into())
    );
    scene.click(scene.name);
    assert_eq!(
        (scene.shown(), scene.both()),
        ("a1 b2 c2 d1".into(), "^-".into())
    );

    // Those of one size keep their order, also when the order is reversed.
    scene.click(scene.size);
    assert_eq!(
        (scene.shown(), scene.both()),
        ("a1 d1 b2 c2".into(), "-^".into())
    );
    scene.click(scene.size);
    assert_eq!(
        (scene.shown(), scene.both()),
        ("b2 c2 a1 d1".into(), "-v".into())
    );
    scene.click(scene.name);
    assert_eq!(
        (scene.shown(), scene.both()),
        ("a1 b2 c2 d1".into(), "^-".into())
    );
    assert_eq!(scene.errors(), [""; 0]);
}

#[test]
fn the_applications_own_click_still_runs() {
    for is_set_before in [true, false] {
        let scene = scene();
        let files = scene.files;
        let seen: Rc<RefCell<Vec<String>>> = Rc::default();
        let log = Rc::clone(&seen);
        let hear = move || {
            let names = files.all().into_iter().map(|file| file.name);
            log.borrow_mut().push(names.collect());
        };
        if is_set_before {
            scene.size.on_click(hear);
            scene.keep();
        } else {
            scene.keep();
            scene.size.on_click(hear);
        }
        scene.click(scene.size);
        scene.click(scene.size);
        // It sees the new order.
        assert_eq!(*seen.borrow(), ["adbc", "bcad"], "{is_set_before}");
    }
}

#[test]
fn a_new_or_changed_record_goes_to_its_place() {
    let scene = scene();
    let (ui, files) = (scene.ui, scene.files);
    scene.keep();
    scene.click(scene.size);
    let chosen = ui.state(vec!["a".to_owned()]);
    scene.table.selection(chosen);
    let table = scene.table.node_id().unwrap();
    let selected = || scene.headless.control(table).unwrap().rows.selected;
    assert_eq!(scene.shown(), "a1 d1 b2 c2");

    // After those that are equal to it.
    files.put(file("e", 1));
    assert_eq!(scene.shown(), "a1 d1 e1 b2 c2");
    // No further than it has to go: before those equal to it, when it moves down.
    files.update("a", |file| file.size = 2);
    assert_eq!(scene.shown(), "d1 e1 a2 b2 c2");
    assert_eq!(*selected(), [2..3]);
    // And after them, when it moves up.
    files.put(file("c", 1));
    assert_eq!(scene.shown(), "d1 e1 c1 a2 b2");
    // One that may stay does.
    files.put(file("e", 2));
    files.update("e", |file| file.size = 1);
    assert_eq!(scene.shown(), "d1 c1 e1 a2 b2");
    assert!(files.remove("d"));
    assert_eq!(scene.shown(), "c1 e1 a2 b2");
    files.set([file("y", 3), file("x", 1), file("z", 1)]);
    assert_eq!(scene.shown(), "x1 z1 y3");
    assert_eq!(scene.errors(), [""; 0]);

    // The order is theirs: nothing else gives them another.
    files.sort_by(by_name);
    files.insert(0, file("w", 9));
    assert_eq!(scene.shown(), "x1 z1 y3");
    let message = "these records are kept sorted: put gives a record its place, and a click \
                   on a column sorts them";
    let calls = ["Records.sort_by", "Records.insert"];
    assert_eq!(
        scene.errors(),
        calls.map(|call| format!("{call}: {message}"))
    );
}

#[test]
fn a_new_record_is_scrolled_to_where_it_is() {
    let scene = scene();
    scene.keep();
    scene
        .files
        .set((0..200).map(|n| file(&format!("{n:03}"), n)));
    scene.files.put(file("100a", 0));
    scene.table.scroll_to("100a");
    scene.headless.run().unwrap();
    let table = scene.table.node_id().unwrap();
    let view = scene.headless.control(table).unwrap().rows_in_view;
    assert!(view.contains(&101), "{view:?}");
}

#[test]
fn columns_tables_and_lists() {
    let scene = scene();
    let (ui, files) = (scene.ui, scene.files);
    // A column of another Table, of the same records, also sorts them.
    let other = ui.table_column().text("Name");
    let second = ui
        .table()
        .child(other)
        .records(files, |file| [file.name.clone()]);
    let list = ui.list().records(files, move |file| {
        ui.label().text(file.map(|file| file.name.clone()))
    });
    ui.window().child(ui.column().child(second).child(list));
    scene.keep();
    files.keep_sorted(other, by_name);
    assert_eq!(scene.arrows(&[scene.name, scene.size, other]), "^--");
    scene.click(other);
    assert_eq!(scene.arrows(&[scene.name, scene.size, other]), "--^");
    scene.click(other);
    assert_eq!(
        (scene.shown(), scene.shown_in(second)),
        ("d1 c2 b2 a1".into(), "d c b a".into())
    );
    // Only the column that was clicked has the arrow.
    assert_eq!(scene.arrows(&[scene.name, scene.size, other]), "--v");
    let rows = scene
        .headless
        .control(list.node_id().unwrap())
        .unwrap()
        .list;
    assert_eq!(rows.count, 4);

    // Named again, a column has the new order, and keeps its direction.
    files.keep_sorted(other, by_size);
    assert_eq!(scene.shown(), "c2 b2 d1 a1");
    assert_eq!(scene.arrows(&[other]), "v");
    // One that does not sort yet only learns it.
    files.keep_sorted(scene.size, by_name);
    assert_eq!(scene.shown(), "c2 b2 d1 a1");
    scene.click(scene.size);
    assert_eq!(scene.shown(), "a1 b2 c2 d1");

    // Without its column the order stays.
    scene.size.destroy();
    files.put(file("aa", 7));
    assert_eq!(scene.shown(), "a aa b c d");
    scene.click(scene.name);
    assert_eq!(scene.shown(), "a aa b c d");
    assert_eq!(scene.errors(), [""; 0]);
    files.keep_sorted(scene.size, by_size);
    assert_eq!(scene.errors().len(), 1);
    assert_eq!(scene.shown(), "a aa b c d");
}

#[test]
fn a_column_sorts_the_records_that_named_it_last() {
    let scene = scene();
    let (ui, files) = (scene.ui, scene.files);
    let others = ui.records([file("y", 1), file("x", 2)], |file| file.name.clone());
    scene.keep();
    others.keep_sorted(scene.size, by_size);
    others.keep_sorted(scene.name, by_name);
    // The arrow says what sorts `others`.
    assert_eq!(scene.both(), "-^");
    scene
        .table
        .records(others, |file| [file.name.clone(), file.size.to_string()]);
    scene.click(scene.name);
    assert_eq!((scene.shown(), scene.both()), ("x2 y1".into(), "^-".into()));
    let names: Vec<_> = files.all().into_iter().map(|file| file.name).collect();
    assert_eq!(names, ["a", "b", "c", "d"]);
    // `files` keep their order, and name it again with their direction.
    files.keep_sorted(scene.name, by_name);
    assert_eq!(scene.both(), "^-");
}

#[test]
fn an_order_that_contradicts_itself_loses_nothing() {
    let scene = scene();
    let (ui, files) = (scene.ui, scene.files);
    let numbers = ui.records(0..200_u32, u32::to_string);
    // As `partial_cmp` of a NaN with `unwrap_or(Equal)`, and worse.
    let turn = Cell::new(0_u32);
    numbers.keep_sorted(scene.name, move |_, _| {
        turn.set(turn.get().wrapping_mul(31).wrapping_add(7));
        [Ordering::Less, Ordering::Equal, Ordering::Greater][turn.get() as usize % 3]
    });
    for n in 0..50 {
        scene.click(scene.name);
        numbers.put(200 + n);
        numbers.put(n);
    }
    let mut all = numbers.all();
    all.sort_unstable();
    assert_eq!(all, (0..250).collect::<Vec<_>>());

    let order = |a: &File, b: &File| {
        let number = |file: &File| {
            if file.name == "c" {
                f64::NAN
            } else {
                file.size as f64
            }
        };
        number(a).partial_cmp(&number(b)).unwrap_or(Ordering::Equal)
    };
    files.keep_sorted(scene.size, order);
    scene.click(scene.size);
    files.put(file("e", 3));
    assert_eq!(files.all().len(), 5);
    assert_eq!(scene.errors(), [""; 0]);
}

#[test]
fn one_change_is_no_new_sort() {
    let scene = scene();
    let (ui, column) = (scene.ui, scene.name);
    let numbers = ui.records((0..100_000_u64).map(|n| (n, n)), |(key, _)| key.to_string());
    let compared = Rc::new(Cell::new(0));
    let count = Rc::clone(&compared);
    numbers.keep_sorted(column, move |a, b| {
        count.set(count.get() + 1);
        a.1.cmp(&b.1)
    });
    compared.set(0);
    // It stays: its two neighbours are all that is looked at.
    numbers.update("500", |number| number.1 = 500);
    assert!(compared.get() <= 2, "{}", compared.get());
    compared.set(0);
    numbers.update("500", |number| number.1 = 90_000);
    numbers.put((200_000, 3));
    assert!(compared.get() <= 45, "{}", compared.get());
}

#[test]
fn an_order_that_panics_changes_nothing() {
    let scene = scene();
    let fails: Rc<Cell<bool>> = Rc::default();
    let failing = Rc::clone(&fails);
    let files = scene.files;
    files.keep_sorted(scene.name, by_name);
    files.keep_sorted(scene.size, move |a, b| {
        assert!(!failing.get(), "no order");
        by_size(a, b)
    });
    let unchanged = |scene: &Scene| {
        assert_eq!(scene.shown(), "a1 b2 c2 d1");
        assert_eq!(scene.both(), "^-");
        let names: String = files.all().into_iter().map(|file| file.name).collect();
        assert_eq!(names, "abcd");
    };
    fails.set(true);
    // The click that would sort by size.
    assert!(catch_unwind(AssertUnwindSafe(|| scene.click(scene.size))).is_err());
    unchanged(&scene);
    // It is still by name, and the other order works once it does not fail.
    files.put(file("e", 0));
    assert_eq!(scene.shown(), "a1 b2 c2 d1 e0");
    fails.set(false);
    scene.click(scene.size);
    assert_eq!(scene.shown(), "e0 a1 d1 b2 c2");

    // So does a change of a record, where the order is that which fails.
    fails.set(true);
    let put = AssertUnwindSafe(|| files.put(file("f", 1)));
    assert!(catch_unwind(put).is_err());
    fails.set(false);
    assert_eq!(scene.shown(), "e0 a1 d1 b2 c2");
    assert_eq!(files.all().len(), 5);
    assert_eq!(scene.both(), "-^");
}

#[test]
fn an_order_only_computes() {
    let scene = scene();
    let (files, column) = (scene.files, scene.name);
    let refused = "nothing can be changed while a signal, a text of a row or an order is computed";
    files.keep_sorted(column, move |a, b| {
        files.remove("a");
        a.name.cmp(&b.name)
    });
    assert_eq!(scene.shown(), "a1 b2 c2 d1");
    let errors = scene.errors();
    assert!(!errors.is_empty());
    assert!(
        errors
            .iter()
            .all(|e| *e == format!("Records.remove: {refused}"))
    );

    let size = scene.size;
    let sum = files.map(move |all| {
        files.keep_sorted(size, by_size);
        all.len()
    });
    assert_eq!(sum.get(), 4);
    scene.headless.run().unwrap();
    assert_eq!(scene.errors(), [format!("Records.keep_sorted: {refused}")]);
}

#[derive(Clone, Debug)]
enum Step {
    Put(u64, u64),
    Update(u64, u64),
    Remove(u64),
    Click(bool),
}

fn step() -> impl Strategy<Value = Step> {
    let (key, size) = (0..10_u64, 0..4_u64);
    prop_oneof![
        (key.clone(), size.clone()).prop_map(|(key, size)| Step::Put(key, size)),
        (key.clone(), size).prop_map(|(key, size)| Step::Update(key, size)),
        key.prop_map(Step::Remove),
        any::<bool>().prop_map(Step::Click),
    ]
}

/// Where a record goes in a list that is in order but for it, which is taken out at
/// `from`: after those equal to it when it comes from behind, else before them.
fn placed(
    all: &mut Vec<File>,
    record: File,
    from: Option<usize>,
    order: &dyn Fn(&File, &File) -> Ordering,
) {
    let less = |a: &File, b: &File| order(a, b) == Ordering::Less;
    let fits = from.is_some_and(|at| {
        (at == 0 || !less(&record, &all[at - 1]))
            && all.get(at).is_none_or(|next| !less(next, &record))
    });
    let to = match from {
        Some(at) if fits => at,
        Some(at) if at == 0 || !less(&record, &all[at - 1]) => {
            all.iter().take_while(|one| less(one, &record)).count()
        }
        _ => all.iter().take_while(|one| !less(&record, one)).count(),
    };
    all.insert(to, record);
}

proptest! {
    /// Compares with a list that is sorted and searched from the start.
    #[test]
    fn any_changes_keep_the_order(steps in prop::collection::vec(step(), 1..60)) {
        let scene = scene();
        let files = scene.files;
        scene.keep();
        files.set([]);
        let mut all: Vec<File> = Vec::new();
        let (mut is_by_size, mut is_reversed) = (false, false);
        for step in steps {
            let order = move |a: &File, b: &File| {
                let (a, b) = if is_reversed { (b, a) } else { (a, b) };
                if is_by_size { by_size(a, b) } else { by_name(a, b) }
            };
            let place = |key: u64| all.iter().position(|file| file.name == key.to_string());
            match step {
                Step::Put(key, size) | Step::Update(key, size) => {
                    let new = file(&key.to_string(), size);
                    let at = place(key);
                    if matches!(step, Step::Put(..)) {
                        files.put(new.clone());
                    } else {
                        files.update(&new.name, |file| file.size = size);
                        if at.is_none() {
                            continue;
                        }
                    }
                    if let Some(at) = at {
                        all.remove(at);
                    }
                    placed(&mut all, new, at, &order);
                }
                Step::Remove(key) => {
                    files.remove(&key.to_string());
                    if let Some(place) = place(key) {
                        all.remove(place);
                    }
                }
                Step::Click(size) => {
                    scene.click(if size { scene.size } else { scene.name });
                    is_reversed = size == is_by_size && !is_reversed;
                    is_by_size = size;
                    all.sort_by(|a, b| {
                        let (a, b) = if is_reversed { (b, a) } else { (a, b) };
                        if is_by_size { by_size(a, b) } else { by_name(a, b) }
                    });
                }
            }
            prop_assert_eq!(&files.all(), &all);
        }
        let texts = all.iter().map(|file| format!("{}{}", file.name, file.size));
        prop_assert_eq!(scene.shown(), texts.collect::<Vec<_>>().join(" "));
    }
}
