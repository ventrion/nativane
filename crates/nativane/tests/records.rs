//! Records and the Table that shows them, through their public interface.

#![allow(clippy::unwrap_used)]
// A list of ranges with one entry.
#![allow(clippy::single_range_in_vec_init)]

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use nativane::headless::Headless;
use nativane::untyped::Application;
use nativane::{App, Records, Signal, State, Table, Ui};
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

/// A running application with a Table of files, `a` to `d`.
struct Scene {
    ui: Ui,
    app: Application,
    headless: Headless,
    files: Records<File>,
    table: Table,
    /// The names for which texts were made since the last look.
    asked: Rc<RefCell<Vec<String>>>,
    errors: Rc<RefCell<Vec<String>>>,
}

fn scene() -> Scene {
    let errors: Rc<RefCell<Vec<String>>> = Rc::default();
    let log = Rc::clone(&errors);
    let asked: Rc<RefCell<Vec<String>>> = Rc::default();
    let seen = Rc::clone(&asked);
    let mut parts = None;
    let (app, headless) = App::new("dev.nativane.Test")
        .on_error(move |error| {
            assert_eq!(error.location.file(), file!());
            let text = format!("{}.{}: {}", error.receiver, error.method, error.source);
            log.borrow_mut().push(text);
        })
        .start_headless(|ui| {
            let all = [file("a", 4), file("b", 3), file("c", 2), file("d", 1)];
            let files = ui.records(all, |file| file.name.clone());
            let table = ui
                .table()
                .child(ui.table_column().text("Name"))
                .child(ui.table_column().text("Size"))
                .multiple(true)
                .records(files, move |file| {
                    seen.borrow_mut().push(file.name.clone());
                    [file.name.clone(), file.size.to_string()]
                });
            ui.window().child(table);
            parts = Some((ui, files, table));
        })
        .unwrap();
    headless.run().unwrap();
    let (ui, files, table) = parts.unwrap();
    asked.take();
    Scene {
        ui,
        app,
        headless,
        files,
        table,
        asked,
        errors,
    }
}

impl Scene {
    /// What the Table shows, such as `a4 b3`, after the turns that were requested.
    fn shown(&self) -> String {
        self.shown_in(self.table)
    }

    fn shown_in(&self, table: Table) -> String {
        self.headless.run().unwrap();
        let rows = self
            .headless
            .control(table.node_id().unwrap())
            .unwrap()
            .rows;
        assert_eq!(rows.count, rows.rows.len());
        let rows = rows.rows.iter().map(|row| row.cells.concat());
        rows.collect::<Vec<_>>().join(" ")
    }

    fn asked(&self) -> String {
        self.asked.take().join("")
    }

    fn errors(&self) -> Vec<String> {
        self.errors.take()
    }
}

#[test]
fn every_change_reaches_the_table() {
    let scene = scene();
    let files = scene.files;
    assert_eq!(scene.shown(), "a4 b3 c2 d1");
    files.put(file("e", 9));
    assert_eq!(scene.shown(), "a4 b3 c2 d1 e9");
    files.put(file("b", 7));
    assert_eq!(scene.shown(), "a4 b7 c2 d1 e9");
    files.insert(0, file("z", 5));
    files.insert(6, file("y", 5));
    assert_eq!(scene.shown(), "z5 a4 b7 c2 d1 e9 y5");
    files.remove("b");
    assert_eq!(scene.shown(), "z5 a4 c2 d1 e9 y5");
    files.sort_by(|a, b| a.size.cmp(&b.size));
    assert_eq!(scene.shown(), "d1 c2 a4 z5 y5 e9");
    // Each is still found by its key.
    for name in ["d", "c", "a", "z", "y", "e"] {
        files.update(name, |file| file.size += 10);
        assert_eq!(files.get(name).unwrap().name, name);
    }
    assert_eq!(scene.shown(), "d11 c12 a14 z15 y15 e19");
    files.set([file("x", 1), file("a", 2)]);
    assert_eq!(scene.shown(), "x1 a2");
    assert_eq!(files.get("a"), Some(file("a", 2)));
    assert_eq!(files.get("b"), None);
    assert_eq!(scene.errors(), [""; 0]);
}

#[test]
fn one_change_asks_for_one_row_and_none_for_nothing() {
    let scene = scene();
    scene.files.update("c", |file| file.size = 5);
    scene.files.put(file("d", 5));
    assert_eq!(scene.shown(), "a4 b3 c5 d5");
    assert_eq!(scene.asked(), "cd");

    scene.files.update("missing", |_| panic!("called"));
    scene.files.remove("missing");
    // They are in this order.
    scene.files.sort_by(|a, b| a.name.cmp(&b.name));
    assert!(!scene.app.is_turn_requested());
}

#[test]
fn all_records_are_read_at_once_as_a_copy() {
    let scene = scene();
    let files = scene.files;
    files.sort_by(|a, b| a.size.cmp(&b.size));
    let mut all = files.all();
    let sorted = [file("d", 1), file("c", 2), file("b", 3), file("a", 4)];
    assert_eq!(all, sorted);
    all.clear();
    assert_eq!(files.all(), sorted);

    // Where `get` may be called: also in what only computes.
    files.sort_by(|a, b| {
        assert_eq!(files.all().len(), 4);
        b.size.cmp(&a.size)
    });
    assert_eq!(scene.shown(), "a4 b3 c2 d1");
    files.set([]);
    assert_eq!(files.all(), []);
    assert_eq!(scene.errors(), [""; 0]);
}

#[test]
fn a_signal_follows_the_records() {
    let scene = scene();
    let runs = Rc::new(Cell::new(0));
    let count = Rc::clone(&runs);
    let sizes = scene.files.map(move |files| {
        count.set(count.get() + 1);
        files.iter().map(|file| file.size).collect::<Vec<_>>()
    });
    assert_eq!(sizes.get(), [4, 3, 2, 1]);
    scene.files.sort_by(|a, b| a.size.cmp(&b.size));
    scene.files.update("a", |file| file.size = 0);
    assert_eq!(sizes.get(), [1, 2, 3, 0]);
    assert_eq!(runs.get(), 2);
}

/// The names of the selected files with their sizes, and how often they were computed.
fn selection(scene: &Scene, chosen: State<Vec<String>>) -> (Signal<String>, Rc<Cell<u32>>) {
    let runs = Rc::new(Cell::new(0));
    let count = Rc::clone(&runs);
    let text = scene.files.selected(&chosen).map(move |files| {
        count.set(count.get() + 1);
        let texts = files.iter().map(|f| format!("{}{}", f.name, f.size));
        texts.collect::<Vec<_>>().join(" ")
    });
    (text, runs)
}

#[test]
fn the_selected_records_are_a_signal_that_follows_both() {
    let scene = scene();
    let chosen = scene
        .ui
        .state(vec!["c".to_owned(), "a".into(), "x".into(), "c".into()]);
    let (text, _) = selection(&scene, chosen);
    // In the order of the records, each once, and none for a key that there is not.
    assert_eq!(text.get(), "a4 c2");
    scene.files.update("c", |file| file.size = 9);
    assert_eq!(text.get(), "a4 c9");
    scene.files.sort_by(|a, b| b.name.cmp(&a.name));
    assert_eq!(text.get(), "c9 a4");
    scene.files.remove("a");
    assert_eq!(text.get(), "c9");
    scene.files.put(file("x", 1));
    assert_eq!(text.get(), "c9 x1");
    chosen.set(vec!["b".into()]);
    assert_eq!(text.get(), "b3");
    scene.files.set([]);
    assert_eq!(text.get(), "");
    assert_eq!(scene.errors(), Vec::<String>::new());
}

#[test]
fn without_a_selection_no_change_of_a_record_is_a_change() {
    let scene = scene();
    let chosen = scene.ui.state(Vec::new());
    let (text, runs) = selection(&scene, chosen);
    scene.files.update("c", |file| file.size = 9);
    assert_eq!((text.get().as_str(), runs.get()), ("", 1));
    chosen.set(vec!["c".into()]);
    assert_eq!((text.get().as_str(), runs.get()), ("c9", 2));
}

/// A record that counts its copies.
struct Counted(String, Rc<Cell<u32>>);

impl Clone for Counted {
    fn clone(&self) -> Self {
        self.1.set(self.1.get() + 1);
        Counted(self.0.clone(), Rc::clone(&self.1))
    }
}

#[test]
fn only_the_selected_records_are_copied() {
    let scene = scene();
    let ui = scene.ui;
    let copies = Rc::new(Cell::new(0));
    let all = (0..1000).map(|n| Counted(n.to_string(), Rc::clone(&copies)));
    let records = ui.records(all.collect::<Vec<_>>(), |one| one.0.clone());
    let chosen = ui.state(vec!["7".to_owned(), "70".into()]);
    let count = records.selected(&chosen).map(Vec::len);
    assert_eq!((count.get(), copies.get()), (2, 2));
}

#[test]
fn several_tables_show_the_same_records_until_they_get_others_or_go() {
    let scene = scene();
    let (ui, files) = (scene.ui, scene.files);
    let second = ui.table().child(ui.table_column());
    second.records(files, |file| [file.name.to_uppercase()]);
    ui.window().child(second);
    assert_eq!(scene.shown_in(second), "A B C D");
    files.remove("a");
    assert_eq!(scene.shown_in(second), "B C D");
    assert_eq!(scene.shown(), "b3 c2 d1");

    let others = ui.records([1, 2], |n| n.to_string());
    scene.table.records(others, |n| [format!("{n}!")]);
    assert_eq!(scene.shown(), "1! 2!");
    // Neither changes what the other one has.
    files.set([]);
    assert_eq!(scene.shown(), "1! 2!");
    assert_eq!(scene.shown_in(second), "");
    others.put(3);
    assert_eq!(scene.shown(), "1! 2! 3!");

    second.destroy();
    files.put(file("e", 1));
    scene.headless.run().unwrap();
    assert_eq!(scene.errors(), [""; 0]);
}

#[test]
fn texts_that_are_missing_are_empty_and_others_are_not_shown() {
    let scene = scene();
    let texts = scene.ui.records([0, 1, 3], |n| n.to_string());
    scene.table.records(texts, |n| vec!["x"; *n]);
    scene.headless.run().unwrap();
    let id = scene.table.node_id().unwrap();
    let rows = scene.headless.control(id).unwrap().rows.rows;
    let cells: Vec<_> = rows.iter().map(|row| row.cells.clone()).collect();
    assert_eq!(cells, [["", ""], ["x", ""], ["x", "x"]]);
}

#[test]
fn a_wrong_call_is_an_error_and_changes_nothing() {
    let scene = scene();
    let files = scene.files;
    files.insert(0, file("b", 1));
    files.insert(5, file("e", 1));
    files.set([file("x", 1), file("y", 1), file("x", 2)]);
    files.update("a", |file| file.name = "b".into());
    let empty = scene.ui.records([1, 1], |n| n.to_string());
    assert_eq!(empty.map(|all| all.len()).get(), 0);
    let errors = [
        r#"Records.insert: two records have the key "b""#,
        "Records.insert: there is no record 5, counted from 0, among 4",
        r#"Records.set: two records have the key "x""#,
        r#"Records.update: the key of a record cannot change from "a" to "b", put another record in"#,
        r#"Ui.records: two records have the key "1""#,
    ];
    assert_eq!(scene.errors(), errors);
    assert!(!scene.app.is_turn_requested());
    assert_eq!(scene.shown(), "a4 b3 c2 d1");
}

#[test]
fn what_only_computes_changes_nothing() {
    let scene = scene();
    let files = scene.files;
    let refused = "nothing can be changed while a signal, a text of a row or an order is computed";
    files.sort_by(|a, b| {
        // Reading is allowed.
        if files.get(&a.name).as_ref() == Some(a) && a.name == "b" {
            files.remove("a");
        }
        a.size.cmp(&b.size)
    });
    assert_eq!(scene.shown(), "d1 c2 b3 a4");
    let errors = scene.errors();
    assert!(!errors.is_empty());
    assert!(
        errors
            .iter()
            .all(|e| *e == format!("Records.remove: {refused}"))
    );

    scene.table.records(files, move |file| {
        files.set([]);
        [file.name.clone(), String::new()]
    });
    assert_eq!(scene.shown(), "d c b a");
    assert_eq!(scene.errors().len(), 4);

    let sum = files.map(move |all| {
        files.sort_by(|a, b| a.name.cmp(&b.name));
        all.len()
    });
    assert_eq!(sum.get(), 4);
    // The handler hears of it in the next turn.
    assert_eq!(scene.errors(), [""; 0]);
    scene.headless.run().unwrap();
    assert_eq!(scene.errors(), [format!("Records.sort_by: {refused}")]);
}

#[test]
fn a_change_may_change_the_records_itself() {
    let scene = scene();
    let files = scene.files;
    files.update("b", |file| {
        files.remove("a");
        files.insert(0, self::file("z", 0));
        files.insert(0, self::file("y", 0));
        file.size = 8;
    });
    assert_eq!(scene.shown(), "y0 z0 b8 c2 d1");
    files.update("c", |file| {
        files.remove("c");
        file.size = 8;
    });
    assert_eq!(scene.shown(), "y0 z0 b8 d1");
    assert_eq!(scene.errors(), [""; 0]);
}

#[test]
fn a_change_of_a_record_that_was_replaced_meanwhile_is_refused() {
    let scene = scene();
    let files = scene.files;
    files.update("a", |outer| {
        files.update("a", |inner| inner.size = 99);
        outer.size += 1;
    });
    files.update("b", |outer| {
        files.put(file("b", 98));
        outer.size += 1;
    });
    files.update("c", |outer| {
        files.set([file("a", 99), file("b", 98), file("c", 97), file("d", 1)]);
        outer.size += 1;
    });
    files.update("d", |outer| {
        files.remove("d");
        files.put(file("d", 96));
        outer.size += 1;
    });
    assert_eq!(scene.shown(), "a99 b98 c97 d96");
    let errors: Vec<_> = ["a", "b", "c", "d"]
        .map(|key| {
            format!(
                "Records.update: the record {key:?} was replaced while `update` changed \
                 a copy of it: make all of the change in one `update`"
            )
        })
        .into();
    assert_eq!(scene.errors(), errors);
    // What moves a record or changes another one replaces nothing.
    files.update("a", |outer| {
        files.update("b", |file| file.size = 1);
        files.sort_by(|a, b| a.size.cmp(&b.size));
        outer.size = 0;
    });
    assert_eq!(scene.shown(), "b1 d96 c97 a0");
    assert_eq!(scene.errors(), [""; 0]);
}

#[test]
fn a_key_is_not_empty() {
    let scene = scene();
    let files = scene.files;
    files.put(file("", 1));
    files.insert(0, file("", 1));
    files.set([file("x", 1), file("", 1)]);
    let empty = scene.ui.records([1], |_| String::new());
    assert_eq!(empty.map(|all| all.len()).get(), 0);
    let errors = ["put", "insert", "set"]
        .map(|method| format!("Records.{method}: the key of a record cannot be empty"));
    let mut errors = errors.to_vec();
    errors.push("Ui.records: the key of a record cannot be empty".into());
    assert_eq!(scene.errors(), errors);
    assert_eq!(scene.shown(), "a4 b3 c2 d1");
}

#[test]
fn update_and_remove_say_whether_there_was_a_record() {
    let scene = scene();
    let files = scene.files;
    assert!(files.update("a", |file| file.size = 9));
    assert!(!files.update("missing", |_| panic!("called")));
    assert!(files.remove("b"));
    assert!(!files.remove("b"));
    assert!(files.update("c", |_| {
        files.remove("c");
    }));
    assert_eq!(scene.shown(), "a9 d1");
    assert_eq!(scene.errors(), [""; 0]);
}

#[test]
fn the_selection_goes_with_the_record() {
    let scene = scene();
    let (ui, files) = (scene.ui, scene.files);
    let chosen = ui.state(vec!["b".to_owned()]);
    scene
        .table
        .selection(chosen)
        .on_change(move |keys| chosen.set(keys));
    files.sort_by(|a, b| a.size.cmp(&b.size));
    scene.headless.run().unwrap();
    let table = scene.table.node_id().unwrap();
    let selected = || scene.headless.control(table).unwrap().rows.selected;
    assert_eq!(*selected(), [2..3]);
    scene.headless.select_rows(table, &[0..2]);
    scene.headless.run().unwrap();
    assert_eq!(chosen.get(), ["d", "c"]);
}

#[test]
fn a_new_record_is_scrolled_to() {
    let scene = scene();
    let many = (0..200).map(|n| file(&n.to_string(), n));
    scene.files.set(many);
    scene.files.put(file("last", 0));
    scene.table.scroll_to("last");
    scene.headless.run().unwrap();
    let table = scene.table.node_id().unwrap();
    assert_eq!(scene.headless.control(table).unwrap().rows_in_view.end, 201);
}

#[test]
fn records_that_go_are_freed_and_those_in_use_outlive_the_application() {
    let scene = scene();
    let live = Rc::new(());
    let kept = Rc::clone(&live);
    let records = scene
        .ui
        .records((0..3).map(|n| (n, Rc::clone(&kept))), |(n, _)| {
            n.to_string()
        });
    assert_eq!(Rc::strong_count(&live), 5);
    records.remove("1");
    assert_eq!(Rc::strong_count(&live), 4);
    records.update("2", |_| ());
    assert_eq!(Rc::strong_count(&live), 4);
    records.set([(5, kept)]);
    assert_eq!(Rc::strong_count(&live), 2);

    scene.ui.quit();
    scene.headless.run().unwrap();
    let (files, errors) = (scene.files, Rc::clone(&scene.errors));
    drop(scene);
    assert_eq!(files.get("a"), Some(file("a", 4)));
    assert_eq!(files.all().first(), Some(&file("a", 4)));
    assert_eq!(files.all().len(), 4);
    assert_eq!(errors.take(), [""; 0]);
}

#[test]
fn another_application_has_its_own_records() {
    let (one, two) = (scene(), scene());
    one.table.records(two.files, |file| [file.name.clone()]);
    assert_eq!(one.errors().len(), 1);
    two.files.set([]);
    assert_eq!(one.shown(), "a4 b3 c2 d1");

    let chosen = two.ui.state(vec!["b".to_owned()]);
    let found = one.files.selected(&chosen);
    assert_eq!(one.errors().len(), 1);
    chosen.set(vec!["c".into()]);
    assert_eq!(found.get(), [file("b", 3)]);
}

#[derive(Clone, Copy, Debug)]
enum Step {
    Put(u64, u64),
    Insert(usize, u64),
    Update(u64, u64),
    Remove(u64),
    Sort(bool),
    Turn,
}

fn step() -> impl Strategy<Value = Step> {
    let (key, size) = (0..12_u64, 0..4_u64);
    prop_oneof![
        (key.clone(), size.clone()).prop_map(|(key, size)| Step::Put(key, size)),
        (0..12_usize, key.clone()).prop_map(|(index, key)| Step::Insert(index, key)),
        (key.clone(), size).prop_map(|(key, size)| Step::Update(key, size)),
        key.prop_map(Step::Remove),
        any::<bool>().prop_map(Step::Sort),
        Just(Step::Turn),
    ]
}

proptest! {
    /// Compares with a list that is searched from the start.
    #[test]
    fn any_changes_give_what_a_plain_list_gives(steps in prop::collection::vec(step(), 1..40)) {
        let scene = scene();
        let files = scene.files;
        files.set([]);
        let mut all: Vec<File> = Vec::new();
        for step in steps {
            let place = |key: u64| all.iter().position(|file| file.name == key.to_string());
            match step {
                Step::Put(key, size) => {
                    let new = file(&key.to_string(), size);
                    files.put(new.clone());
                    match place(key) {
                        Some(place) => all[place] = new,
                        None => all.push(new),
                    }
                }
                Step::Insert(index, key) => {
                    let new = file(&key.to_string(), 0);
                    files.insert(index, new.clone());
                    if place(key).is_none() && index <= all.len() {
                        all.insert(index, new);
                    }
                }
                Step::Update(key, size) => {
                    files.update(&key.to_string(), |file| file.size = size);
                    if let Some(place) = place(key) {
                        all[place].size = size;
                    }
                }
                Step::Remove(key) => {
                    files.remove(&key.to_string());
                    if let Some(place) = place(key) {
                        all.remove(place);
                    }
                }
                Step::Sort(is_by_size) => {
                    let order = |a: &File, b: &File| match is_by_size {
                        true => a.size.cmp(&b.size),
                        false => a.name.cmp(&b.name),
                    };
                    files.sort_by(order);
                    all.sort_by(order);
                }
                Step::Turn => scene.headless.run().unwrap(),
            }
            prop_assert_eq!(&files.map(<[File]>::to_vec).get(), &all);
            for key in 0..12_u64 {
                let key = key.to_string();
                let expected = all.iter().find(|file| file.name == key).cloned();
                prop_assert_eq!(files.get(&key), expected);
            }
        }
        let texts = all.iter().map(|file| format!("{}{}", file.name, file.size));
        prop_assert_eq!(scene.shown(), texts.collect::<Vec<_>>().join(" "));
    }
}
