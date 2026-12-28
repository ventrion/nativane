//! A List: rows of nodes for records, through the public interface.
#![cfg(feature = "headless")]
#![allow(clippy::unwrap_used)]

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use nativane::headless::Headless;
use nativane::headless::fault::{self, Fault};
use nativane::untyped::{Action, Application, NodeId, PropertyId, Value, WidgetKind};
use nativane::{App, Dialog, Label, List, Records, State, Ui, Window};

#[derive(Clone)]
struct Task {
    key: String,
    title: String,
    is_done: bool,
}

fn task(n: usize) -> Task {
    Task {
        key: n.to_string(),
        title: format!("Task {n}"),
        is_done: false,
    }
}

/// A window of 400 by 200 pixels with a List of check boxes, 20 pixels high each.
struct Scene {
    app: Application,
    headless: Headless,
    ui: Ui,
    tasks: Records<Task>,
    list: List,
    window: Window,
    errors: Rc<RefCell<Vec<String>>>,
    /// How many rows there are: each handler has one.
    alive: Rc<()>,
}

fn scene(count: usize) -> Scene {
    let alive = Rc::new(());
    let guard = Rc::clone(&alive);
    scene_with(count, alive, move |ui, tasks, list| {
        let guard = Rc::clone(&guard);
        list.row_height(20).records(tasks, move |task| {
            let guard = Rc::clone(&guard);
            ui.checkbox()
                .text(task.map(|task| task.title.clone()))
                .checked(task.map(|task| task.is_done))
                .on_change(move |on| {
                    let _ = &guard;
                    tasks.update(&task.get().key, |task| task.is_done = on);
                })
        });
    })
}

fn scene_with(
    count: usize,
    alive: Rc<()>,
    fill: impl FnOnce(Ui, Records<Task>, List) + 'static,
) -> Scene {
    let made = Rc::new(Cell::new(None));
    let to = Rc::clone(&made);
    let errors: Rc<RefCell<Vec<String>>> = Rc::default();
    let seen = Rc::clone(&errors);
    let (app, headless) = App::new("dev.nativane.Test")
        .on_error(move |error| seen.borrow_mut().push(error.to_string()))
        .start_headless(move |ui| {
            let tasks = ui.records((0..count).map(task), |task: &Task| task.key.clone());
            let list = ui.list().grow(1);
            fill(ui, tasks, list);
            let column = ui.column().align(nativane::Align::Stretch).child(list);
            let window = ui.window().width(400).height(200).child(column);
            to.set(Some((ui, tasks, list, window)));
        })
        .unwrap();
    headless.run().unwrap();
    let (ui, tasks, list, window) = made.take().unwrap();
    Scene {
        app,
        headless,
        ui,
        tasks,
        list,
        window,
        errors,
        alive,
    }
}

impl Scene {
    fn node(&self) -> NodeId {
        self.list.node_id().unwrap()
    }

    /// The rows there are, by their places, with their texts.
    fn rows(&self) -> BTreeMap<usize, (NodeId, String)> {
        let (rows, _) = self.app.list_rows(self.node()).unwrap();
        let nodes = self.app.children(self.node()).unwrap();
        assert_eq!(rows.places.len(), nodes.len());
        let text = |node| match self.app.property(node, PropertyId::Text) {
            Ok(Value::String(text)) => text,
            other => panic!("{other:?}"),
        };
        let rows = rows.places.into_iter().zip(nodes);
        rows.map(|(place, node)| (place, (node, text(node))))
            .collect()
    }

    fn places(&self) -> (usize, usize) {
        let rows = self.rows();
        let (first, last) = (*rows.keys().next().unwrap(), *rows.keys().last().unwrap());
        assert_eq!(rows.len(), last - first + 1, "no gap");
        (first, last)
    }

    fn scroll(&self, position: f64) {
        self.headless.scroll(self.node(), position);
        self.headless.run().unwrap();
    }

    fn top(&self, node: NodeId) -> f64 {
        self.app.observe(node).unwrap().unwrap().window_frame.y
    }

    fn has_focus(&self, node: NodeId) -> bool {
        let observed = self.app.observe(node).unwrap();
        observed.is_some_and(|observed| observed.focused)
    }

    /// How many rows there are, and how high they are.
    fn count_and_height(&self) -> (usize, Option<f64>) {
        let rows = self.app.list_rows(self.node()).unwrap().0;
        (rows.count, rows.height)
    }

    /// The numbers of the slots that a new node and a new signal get: the first free one,
    /// so they grow if any are left behind.
    fn slots(&self) -> [u64; 2] {
        let node = self.app.create(WidgetKind::Label).unwrap();
        let signal = self.app.create_source().unwrap();
        self.app.destroy(node).unwrap();
        self.app.release_signal(signal).unwrap();
        [node.to_u64(), signal.to_u64()].map(|id| id.get() & 0x3f_ffff)
    }

    /// Does the same again and again, and checks that nothing stays behind.
    fn nothing_is_left_by(&self, what: &str, again: impl Fn(usize)) {
        (0..20).for_each(&again);
        let (before, alive) = (self.slots(), Rc::strong_count(&self.alive));
        (20..60).for_each(&again);
        let after = self.slots();
        // Which of the free slots is the next depends on the order.
        let is_same = |n: usize| after[n].abs_diff(before[n]) < 300;
        assert!(is_same(0) && is_same(1), "{what}: {before:?}, {after:?}");
        let now = Rc::strong_count(&self.alive);
        assert!(now <= alive + 10, "{what}: {alive} handlers, now {now}");
    }
}

#[test]
fn only_the_rows_in_view_and_a_margin_exist() {
    let scene = scene(100_000);
    // As many as come before the List knows what is in view.
    assert_eq!(scene.places(), (0, 39));
    scene.scroll(20.0 * 50_000.0);
    assert_eq!(scene.places(), (49_990, 50_019));
    let rows = scene.rows();
    assert_eq!(rows[&50_000].1, "Task 50000");
    assert_eq!(scene.top(rows[&50_000].0), 0.0);
    assert_eq!(scene.top(rows[&50_009].0), 180.0);
    assert!(scene.errors.borrow().is_empty());
}

#[test]
fn nothing_is_left_of_rows_that_have_gone() {
    let scene = scene(100_000);
    for n in 0..1_000 {
        scene.scroll(200.0 * f64::from(n % 40));
    }
    let before = scene.slots();
    for n in 0..1_100 {
        scene.scroll(200.0 * f64::from(n));
    }
    let rows = scene.rows().len();
    assert_eq!(Rc::strong_count(&scene.alive), rows + 2, "handlers");
    let after = scene.slots();
    assert!(
        after[0] <= before[0] + 60 && after[1] <= before[1] + 200,
        "{before:?} {after:?}"
    );
}

#[test]
fn a_row_follows_its_record_and_moves_with_it() {
    let scene = scene(100);
    let (node, _) = scene.rows()[&3].clone();
    scene
        .tasks
        .update("3", |task| task.title = "Changed".into());
    scene.headless.run().unwrap();
    assert_eq!(scene.rows()[&3], (node, "Changed".into()));
    // The user checks it.
    scene.app.perform(node, &Action::Toggle).unwrap();
    scene.headless.run().unwrap();
    assert!(scene.tasks.get("3").unwrap().is_done);

    scene.app.perform(node, &Action::Focus).unwrap();
    scene.tasks.insert(0, task(1000));
    scene.headless.run().unwrap();
    assert_eq!(scene.rows()[&4], (node, "Changed".into()));
    assert_eq!(scene.top(node), 80.0);
    assert!(scene.app.observe(node).unwrap().unwrap().focused);
    scene.tasks.sort_by(|a, b| b.is_done.cmp(&a.is_done));
    scene.headless.run().unwrap();
    assert_eq!(scene.rows()[&0], (node, "Changed".into()));
    scene.tasks.remove("3");
    scene.headless.run().unwrap();
    assert!(scene.app.kind(node).is_err());
    assert_eq!(scene.rows()[&0].1, "Task 1000");
    // Another record under the same key, all at once.
    let mut other = task(5);
    other.title = "Other".into();
    scene.tasks.set([other]);
    scene.headless.run().unwrap();
    assert_eq!(scene.rows().len(), 1);
    assert_eq!(scene.rows()[&0].1, "Other");
}

#[test]
fn the_row_with_the_focus_stays_and_goes_without_it() {
    let scene = scene(1_000);
    let (node, _) = scene.rows()[&2].clone();
    scene.app.perform(node, &Action::Focus).unwrap();
    scene.scroll(20.0 * 500.0);
    assert_eq!(scene.rows()[&2].0, node);
    assert!(scene.app.is_out_of_view(node).unwrap());
    assert!(scene.app.observe(node).unwrap().unwrap().focused);
    // An action brings it into view again, as in a ScrollView.
    scene.app.perform(node, &Action::Toggle).unwrap();
    scene.headless.run().unwrap();
    assert!(!scene.app.is_out_of_view(node).unwrap());
    scene.app.perform(scene.node(), &Action::Focus).unwrap();
    scene.scroll(20.0 * 500.0);
    assert!(scene.app.kind(node).is_err());
}

#[test]
fn the_first_row_decides_the_height_of_all() {
    let scene = scene_with(50, Rc::default(), |ui, tasks, list| {
        list.records(tasks, move |task| {
            let is_first = task.get().key == "0";
            let row = ui.column().height(if is_first { 33 } else { 60 });
            row.child(ui.label().text(task.map(|task| task.title.clone())))
        });
    });
    let height = |scene: &Scene| scene.app.list_rows(scene.node()).unwrap().0.height;
    let heights = |scene: &Scene| {
        let rows = scene.app.children(scene.node()).unwrap();
        (scene.top(rows[1]) - scene.top(rows[0]), rows.len())
    };
    assert_eq!(height(&scene), Some(33.0));
    assert_eq!(heights(&scene).0, 33.0);
    scene.tasks.sort_by(|a, b| b.key.cmp(&a.key));
    scene.headless.run().unwrap();
    assert_eq!((height(&scene), heights(&scene).0), (Some(33.0), 33.0));
    scene.list.row_height(50);
    scene.headless.run().unwrap();
    assert_eq!((height(&scene), heights(&scene).0), (Some(50.0), 50.0));
}

#[test]
fn scrolls_to_a_record_also_to_the_last_one() {
    let scene = scene(100_000);
    scene.list.scroll_to("99999");
    scene.headless.run().unwrap();
    let (node, text) = scene.rows()[&99_999].clone();
    assert_eq!((scene.top(node), text), (180.0, "Task 99999".into()));
    // It is there already, so nothing moves.
    scene
        .list
        .scroll_to("99995")
        .scroll_to("99990")
        .scroll_to("no such");
    scene.headless.run().unwrap();
    assert_eq!(scene.top(node), 180.0);
    let key = Action::ScrollToKey("no such".into());
    assert!(scene.app.perform(scene.node(), &key).is_err());
}

#[test]
fn a_function_that_builds_a_row_changes_nothing() {
    let scene = scene_with(1, Rc::default(), |ui, tasks, list| {
        let state = ui.state(0);
        list.row_height(20).records(tasks, move |task| {
            ui.state(1);
            state.set(2);
            tasks.remove("0");
            ui.label().text(task.get().title)
        });
    });
    let errors = scene.errors.borrow();
    assert_eq!(errors.len(), 3, "{errors:?}");
    assert!(errors[0].contains("a state cannot be made in the function that builds a row"));
    assert_eq!(scene.rows()[&0].1, "Task 0");
}

#[test]
fn a_function_that_panics_leaves_the_row_empty_and_no_nodes() {
    let fails = Rc::new(Cell::new(false));
    let asked = Rc::clone(&fails);
    let scene = scene_with(100, Rc::default(), move |ui, tasks, list| {
        list.row_height(20).records(tasks, move |task| {
            let label = ui.label().text(task.get().title);
            assert!(!asked.get() || task.get().key != "72");
            label
        });
    });
    fails.set(true);
    scene.headless.scroll(scene.node(), 20.0 * 70.0);
    let result = catch_unwind(AssertUnwindSafe(|| scene.headless.run()));
    assert!(result.is_err());
    scene.headless.run().unwrap();
    let rows = scene.rows();
    assert!(!rows.contains_key(&72));
    assert_eq!(rows[&73].1, "Task 73");
    let child = scene.app.children(scene.node()).unwrap();
    assert_eq!(child.len(), rows.len());
}

#[test]
fn more_rows_than_layout_can_place_are_refused() {
    let scene = scene_with(9_000, Rc::default(), |ui, tasks, list| {
        list.records(tasks, move |_| ui.column().height(4_000));
    });
    let expected = "a List shows at most 8388 rows of this height, not 9000";
    assert!(
        scene.errors.borrow()[0].contains(expected),
        "{:?}",
        scene.errors
    );
    assert_eq!(scene.errors.borrow().len(), 1);
    assert_eq!(scene.app.list_rows(scene.node()).unwrap().0.count, 8_388);
    // Now it is known, so nothing changes.
    scene.tasks.set((0..10).map(task));
    scene.tasks.set((0..8_389).map(task));
    scene.headless.run().unwrap();
    assert!(scene.errors.borrow()[1].contains("not 8389"));
    assert_eq!(scene.app.list_rows(scene.node()).unwrap().0.count, 10);
}

#[test]
fn a_dialog_made_for_a_row_goes_with_it() {
    let dialogs = Rc::new(RefCell::new(Vec::new()));
    let made = Rc::clone(&dialogs);
    let scene = scene_with(1_000, Rc::default(), move |ui, tasks, list| {
        list.row_height(20).records(tasks, move |_| {
            let dialog = ui.dialog().title("Really?");
            made.borrow_mut().push(dialog.node_id().unwrap());
            ui.label().text("Row")
        });
    });
    let _ = scene.ui;
    let first = dialogs.borrow()[0];
    assert!(scene.app.kind(first).is_ok());
    scene.scroll(20.0 * 500.0);
    assert!(scene.app.kind(first).is_err());
}

/// A List whose first row has made a Dialog that is open, with a text of its record and one
/// of a state as well. Returns what says how much of the Dialog there is, too.
fn with_an_open_dialog() -> (Scene, Dialog, Label, State<u32>, Rc<()>) {
    let made = Rc::new(Cell::new(None));
    let to = Rc::clone(&made);
    let alive = Rc::new(());
    let guard = Rc::clone(&alive);
    let scene = scene_with(1_000, Rc::default(), move |ui, tasks, list| {
        let unit = ui.state(0);
        list.row_height(20).records(tasks, move |task| {
            if task.get().key == "0" && to.get().is_none() {
                let guard = Rc::clone(&guard);
                let title = task.combine(&unit, move |task: &Task, unit: &u32| {
                    let _ = &guard;
                    format!("{} {unit}", task.title)
                });
                let label = ui.label().text(title);
                let dialog = ui.dialog().child(label);
                to.set(Some((dialog, label, unit)));
            }
            ui.label().text(task.map(|task| task.title.clone()))
        });
    });
    let (dialog, label, unit) = made.get().unwrap();
    dialog.open(scene.window);
    scene.headless.run().unwrap();
    (scene, dialog, label, unit, alive)
}

fn text(scene: &Scene, label: Label) -> Value {
    let label = label.node_id().unwrap();
    scene.app.property(label, PropertyId::Text).unwrap()
}

#[test]
fn an_open_dialog_keeps_the_last_value_of_the_row_that_made_it() {
    for goes_with_its_record in [true, false] {
        let (scene, dialog, label, unit, alive) = with_an_open_dialog();
        scene
            .tasks
            .update("0", |task| task.title = "Changed".into());
        unit.set(1);
        scene.headless.run().unwrap();
        assert_eq!(text(&scene, label), "Changed 1".into());
        // At once, as a handler does it.
        unit.set(2);
        match goes_with_its_record {
            true => drop(scene.tasks.remove("0")),
            false => scene.headless.scroll(scene.node(), 20.0 * 500.0),
        }
        scene.headless.run().unwrap();
        assert_eq!(text(&scene, label), "Changed 2".into());
        // The value of the record stays, and that of the state is followed.
        scene.tasks.update("0", |task| task.title = "Again".into());
        unit.set(3);
        scene.headless.run().unwrap();
        assert_eq!(text(&scene, label), "Changed 3".into());
        assert_eq!(Rc::strong_count(&alive), 3);
        let node = dialog.node_id().unwrap();
        dialog.close();
        scene.headless.run().unwrap();
        assert!(scene.app.kind(node).is_err());
        assert_eq!(Rc::strong_count(&alive), 2);
        assert!(scene.errors.borrow().is_empty(), "{:?}", scene.errors);
    }
}

/// `task` is computed from the signal of the row, so what follows it is not bound to that
/// signal itself: it goes on to follow a signal that does not change any more.
#[test]
fn an_edit_of_what_follows_a_row_that_is_gone_is_taken_back() {
    let made = Rc::new(Cell::new(None));
    let to = Rc::clone(&made);
    let scene = scene_with(10, Rc::default(), move |ui, tasks, list| {
        list.row_height(20).records(tasks, move |task| {
            if task.get().key == "0" && to.get().is_none() {
                let input = ui.text_input().value(task.map(|task| task.title.clone()));
                let dialog = ui.dialog().child(input);
                to.set(Some((dialog, input)));
            }
            ui.label().text(task.map(|task| task.title.clone()))
        });
    });
    let (dialog, input) = made.get().unwrap();
    dialog.open(scene.window);
    scene.headless.run().unwrap();
    assert!(scene.tasks.remove("0"));
    scene.headless.run().unwrap();
    let input = input.node_id().unwrap();
    let edit = Action::SetValue("typed".into());
    scene.app.perform(input, &edit).unwrap();
    scene.headless.run().unwrap();
    let value = scene.app.property(input, PropertyId::Value).unwrap();
    assert_eq!(value, "Task 0".into());
}

#[test]
fn an_open_dialog_of_a_row_ends_with_its_window_and_with_quit() {
    for quits in [true, false] {
        let (scene, dialog, _, _, alive) = with_an_open_dialog();
        let closed = Rc::new(Cell::new(0));
        let count = Rc::clone(&closed);
        dialog.on_closed(move || count.set(count.get() + 1));
        let (node, list) = (dialog.node_id().unwrap(), scene.node());
        match quits {
            true => scene.ui.quit(),
            false => scene.window.close(),
        }
        scene.headless.run().unwrap();
        assert_eq!(closed.get(), 1);
        assert!(scene.app.kind(node).is_err() && scene.app.kind(list).is_err());
        assert_eq!(Rc::strong_count(&alive), 1);
        assert!(scene.errors.borrow().is_empty(), "{:?}", scene.errors);
    }
}

/// Rows that are too high for the number of records, which shows only once there are any.
fn over_the_limit() -> Scene {
    scene_with(9_000, Rc::default(), |ui, tasks, list| {
        list.records(tasks, move |task| {
            let title = task.map(|task| task.title.clone());
            ui.checkbox().text(title).height(4_000)
        });
    })
}

#[test]
fn a_list_with_too_many_records_still_follows_them() {
    let scene = over_the_limit();
    let shown = |scene: &Scene| (scene.count_and_height().0, scene.rows()[&0].1.clone());
    assert_eq!(shown(&scene), (8_388, "Task 0".into()));
    scene.tasks.remove("0");
    scene.headless.run().unwrap();
    assert_eq!(shown(&scene), (8_388, "Task 1".into()));
    // The row with the focus gets a place that is not shown.
    let (node, _) = scene.rows()[&0].clone();
    scene.app.perform(node, &Action::Focus).unwrap();
    scene.tasks.sort_by(|a, b| b.key.len().cmp(&a.key.len()));
    scene
        .tasks
        .sort_by(|a, b| (a.key == "1").cmp(&(b.key == "1")));
    scene.headless.run().unwrap();
    assert_eq!(shown(&scene), (8_388, "Task 1000".into()));
    assert!(scene.app.kind(node).is_err());
    let key = Action::ScrollToKey("1".into());
    let error = scene.app.perform(scene.node(), &key).unwrap_err();
    assert!(error.to_string().contains("shows only 8388"), "{error}");
    // Fewer than before are fine, though still too many, and more are not.
    assert_eq!(scene.errors.borrow().len(), 1);
    scene.tasks.set((0..8_500).map(task));
    scene.headless.run().unwrap();
    assert_eq!(shown(&scene), (8_388, "Task 0".into()));
    assert_eq!(scene.errors.borrow().len(), 1);
    scene.tasks.insert(0, task(9_999));
    scene.headless.run().unwrap();
    assert_eq!(scene.errors.borrow().len(), 2);
    scene.tasks.set((0..100).map(task));
    scene.headless.run().unwrap();
    assert_eq!(shown(&scene), (100, "Task 0".into()));
}

#[test]
fn a_row_that_is_past_the_end_with_a_new_height_goes() {
    let scene = scene(1_000_000);
    scene.scroll(f64::MAX);
    let (node, _) = scene.rows()[&999_999].clone();
    scene.app.perform(node, &Action::Focus).unwrap();
    scene.list.row_height(400);
    scene.headless.run().unwrap();
    assert_eq!(scene.count_and_height(), (83_886, Some(400.0)));
    assert!(scene.app.kind(node).is_err());
    assert_eq!(scene.errors.borrow().len(), 1);
}

#[test]
fn nothing_is_left_behind_by_a_list() {
    // Each row has a Dialog that is not shown.
    let alive = Rc::new(());
    let guard = Rc::clone(&alive);
    let row = move |ui: Ui, task: nativane::Signal<Task>| {
        let guard = Rc::clone(&guard);
        let button = ui.button().on_click(move || {
            let _ = &guard;
        });
        ui.dialog().child(button);
        ui.checkbox()
            .text(task.map(|task| task.title.clone()))
            .checked(task.map(|task| task.is_done))
    };
    let own = row.clone();
    let scene = scene_with(500, alive, move |ui, tasks, list| {
        list.row_height(20)
            .records(tasks, move |task| own(ui, task));
    });
    let (ui, tasks) = (scene.ui, scene.tasks);

    scene.nothing_is_left_by("scrolling", |n| {
        scene.scroll(((n * 97) % 480) as f64 * 20.0);
    });
    scene.nothing_is_left_by("a window that closes", |_| {
        let row = row.clone();
        let list = ui.list().records(tasks, move |task| row(ui, task));
        let window = ui.window().child(list);
        scene.headless.run().unwrap();
        window.close();
        scene.headless.run().unwrap();
    });
    scene.nothing_is_left_by("a List that is destroyed", |_| {
        let row = row.clone();
        let list = ui.list().records(tasks, move |task| row(ui, task));
        scene.headless.run().unwrap();
        scene.app.destroy(list.node_id().unwrap()).unwrap();
    });
    scene.nothing_is_left_by("other records", |_| {
        let row = row.clone();
        scene.list.records(tasks, move |task| row(ui, task));
        scene.headless.run().unwrap();
    });
    scene.nothing_is_left_by("a sorted List", |n| {
        tasks.sort_by(|a, b| match n % 2 {
            0 => a.key.cmp(&b.key),
            _ => b.key.cmp(&a.key),
        });
        scene.headless.run().unwrap();
    });
    scene.nothing_is_left_by("a function that fails", |n| {
        let row = row.clone();
        scene.list.records(tasks, move |task| {
            let is_broken = task.get().key.ends_with('7');
            let made = row(ui, task);
            assert!(!is_broken || n % 2 == 0);
            made
        });
        while catch_unwind(AssertUnwindSafe(|| scene.headless.run())).is_err() {}
    });
    assert!(scene.errors.borrow().is_empty(), "{:?}", scene.errors);
}

/// What the user has done to a row counts, also if the row is far away by then.
#[test]
fn a_row_stays_while_something_waits_for_it() {
    let scene = scene(1_000);
    let nodes: Vec<NodeId> = scene.rows().values().map(|(node, _)| *node).collect();
    scene.app.perform(nodes[0], &Action::Toggle).unwrap();
    scene.app.perform(nodes[1], &Action::Toggle).unwrap();
    scene.app.perform(nodes[2], &Action::Toggle).unwrap();
    scene.scroll(20.0 * 500.0);
    let done = |key: &str| scene.tasks.get(key).unwrap().is_done;
    assert!(done("0") && done("1") && done("2"));
    // Then they go, without another step of the user.
    assert!(!scene.rows().contains_key(&0) && !scene.rows().contains_key(&2));

    scene.scroll(0.0);
    let (node, _) = scene.rows()[&3].clone();
    scene.app.focus(node).unwrap();
    scene.scroll(20.0 * 500.0);
    assert!(scene.has_focus(node));

    scene.app.perform(scene.node(), &Action::Focus).unwrap();
    scene.scroll(0.0);
    let (node, _) = scene.rows()[&4].clone();
    scene.app.scroll_into_view(node).unwrap();
    scene.scroll(20.0 * 500.0);
    assert!(!scene.app.is_out_of_view(node).unwrap());
}

/// A window of the platform, which does the layout.
fn with_platform_layout(count: usize, row: impl Fn(&Task) -> (bool, u16) + 'static) -> Scene {
    fault::break_next(Fault::Nothing);
    scene_with(count, Rc::default(), move |ui, tasks, list| {
        list.records(tasks, move |task| {
            let (is_visible, height) = row(&task.get());
            ui.checkbox()
                .text(task.map(|task| task.title.clone()))
                .visible(is_visible)
                .height(f64::from(height))
        });
    })
}

#[test]
fn with_the_layout_of_the_platform_the_first_row_that_is_shown_decides() {
    let scene = with_platform_layout(500, |task| (task.key != "0", 33));
    assert_eq!(scene.count_and_height(), (500, Some(33.0)));
    let rows = scene.rows();
    assert_eq!(scene.top(rows[&2].0) - scene.top(rows[&1].0), 33.0);
    scene.scroll(33.0 * 100.0);
    // 200 pixels are 6 rows and a bit, and as many on both sides.
    assert_eq!(scene.places(), (93, 113));
    let node = scene.rows()[&100].0;
    assert_eq!(scene.top(node), 0.0);
}

#[test]
fn a_row_without_a_height_does_not_decide_that_of_all() {
    for with_platform in [false, true] {
        let row = |task: &Task| (true, if task.key == "0" { 0 } else { 25 });
        let scene = if with_platform {
            with_platform_layout(100, row)
        } else {
            scene_with(100, Rc::default(), move |ui, tasks, list| {
                list.records(tasks, move |task| {
                    let height = row(&task.get()).1;
                    let title = task.map(|task| task.title.clone());
                    ui.checkbox().text(title).height(f64::from(height))
                });
            })
        };
        assert_eq!(scene.count_and_height(), (100, Some(25.0)));
    }
}

#[test]
fn a_platform_that_lays_out_with_its_next_picture_tells_the_height_then() {
    let scene = with_platform_layout(0, |_| (true, 33));
    scene.headless.draw_later();
    scene.tasks.set((0..500).map(task));
    scene.headless.run().unwrap();
    assert_eq!(scene.count_and_height(), (500, None));
    let window = scene.window.node_id().unwrap();
    assert!(scene.headless.is_drawing_wanted(window));
    scene.headless.draw(window);
    scene.headless.run().unwrap();
    assert_eq!(scene.count_and_height(), (500, Some(33.0)));
}

#[test]
fn a_restless_backend_does_not_keep_the_application_from_settling() {
    let scene = scene(100_000);
    scene.headless.be_restless(true);
    scene.scroll(20.0 * 5_000.0);
    assert!(!scene.app.is_turn_requested());
    let window = scene.window.node_id().unwrap();
    assert_eq!(scene.app.is_current(window), Ok(true));
    // It has its rows again as soon as the backend is reasonable.
    scene.headless.be_restless(false);
    scene.scroll(20.0 * 40.0);
    assert_eq!(scene.places(), (30, 59));
}

/// Behind a Dialog no control has the focus, which comes back when it closes.
#[test]
fn the_row_with_the_focus_stays_behind_a_dialog() {
    let scene = scene(1_000);
    let (node, _) = scene.rows()[&2].clone();
    scene.app.perform(node, &Action::Focus).unwrap();
    scene.scroll(20.0 * 500.0);
    let dialog = || {
        let dialog = scene.ui.dialog().child(scene.ui.button());
        dialog.open(scene.window);
        scene.headless.run().unwrap();
        dialog
    };
    let first = dialog();
    assert!(!scene.has_focus(node));
    let (other, _) = scene.rows()[&500].clone();
    scene.tasks.insert(0, task(1_000));
    scene.scroll(20.0 * 700.0);
    assert_eq!(scene.rows()[&3].0, node);
    assert!(scene.app.kind(other).is_err());
    first.close();
    scene.headless.run().unwrap();
    assert!(scene.has_focus(node));
    // Now another one has it, before the next Dialog.
    let (other, _) = scene.rows()[&700].clone();
    scene.app.perform(other, &Action::Focus).unwrap();
    let second = dialog();
    scene.scroll(20.0 * 300.0);
    assert!(scene.app.kind(node).is_err());
    assert_eq!(scene.rows()[&700].0, other);
    second.close();
    scene.headless.run().unwrap();
    assert!(scene.has_focus(other));
}

#[test]
fn a_list_in_a_row_is_refused_but_not_in_the_dialog_of_one() {
    let lists = Rc::new(RefCell::new(Vec::new()));
    let made = Rc::clone(&lists);
    let scene = scene_with(2, Rc::default(), move |ui, tasks, list| {
        list.row_height(20).records(tasks, move |task| {
            let numbers = move || {
                let label = move |_| ui.label().text("Inner");
                ui.list().row_height(20).records(tasks, label)
            };
            let in_dialog = numbers();
            ui.dialog().child(in_dialog);
            made.borrow_mut().push(in_dialog.node_id().unwrap());
            let row = ui.column().child(ui.label().text(task.get().title));
            match &*task.get().key {
                "0" => row.child(numbers()),
                _ => row,
            }
        });
    });
    let errors = scene.errors.borrow();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].contains("a List cannot be in a row of another List"));
    assert_eq!(scene.app.list_rows(scene.node()).unwrap().0.places, [1]);
    // Nothing is left of the row that was refused.
    let [of_refused, in_dialog] = lists.borrow()[..] else {
        panic!("two rows were built");
    };
    assert!(scene.app.kind(of_refused).is_err());
    assert_eq!(scene.app.children(in_dialog).unwrap().len(), 2);
}

/// 40 rows of ten nodes each are more than one turn builds.
#[test]
fn many_nodes_come_in_pieces_those_in_view_first() {
    let built: Rc<RefCell<Vec<usize>>> = Rc::default();
    let log = Rc::clone(&built);
    let scene = scene_with(10_000, Rc::default(), move |ui, tasks, list| {
        list.row_height(20).records(tasks, move |task| {
            log.borrow_mut().push(task.get().key.parse().unwrap());
            let labels = (0..9).map(|_| ui.label());
            labels.fold(ui.column(), |column, label| column.child(label))
        });
    });
    let window = scene.window.node_id().unwrap();
    let places = || {
        let rows = scene.app.list_rows(scene.node()).unwrap().0;
        rows.places
    };
    // The first ones come at once, before anything is shown.
    assert_eq!(built.take(), (0..40).collect::<Vec<usize>>());

    scene.headless.scroll(scene.node(), 20.0 * 1_000.0);
    scene.app.run_turn().unwrap();
    assert_eq!(built.take(), (1_000..1_007).collect::<Vec<_>>());
    assert_eq!(places(), (1_000..1_007).collect::<Vec<_>>());
    assert_eq!(scene.app.is_current(window), Ok(false));
    assert!(scene.app.is_turn_requested());
    // The next one goes on, with the rest of those in view and then around them.
    scene.app.run_turn().unwrap();
    let expected = [1_007, 1_008, 1_009, 999, 1_010, 998, 1_011];
    assert_eq!(built.take(), expected);
    assert_eq!(scene.app.is_current(window), Ok(false));

    // The user goes on meanwhile. What is far away now is not built any more, and what
    // was goes.
    scene.headless.scroll(scene.node(), 20.0 * 2_000.0);
    scene.app.run_turn().unwrap();
    assert_eq!(built.take(), (2_000..2_007).collect::<Vec<_>>());
    assert_eq!(places(), (2_000..2_007).collect::<Vec<_>>());
    scene.headless.run().unwrap();
    assert_eq!(built.borrow().len(), 23);
    assert_eq!(places(), (1_990..2_020).collect::<Vec<_>>());
    assert_eq!(scene.app.is_current(window), Ok(true));
}

/// Which item of the bar a key chooses is up to the control in the row, not to the List
/// around it. The handler of one takes the row with the focus away.
#[test]
fn a_shortcut_comes_after_the_control_in_a_row() {
    let chosen: Rc<RefCell<Vec<String>>> = Rc::default();
    let seen = Rc::clone(&chosen);
    let scene = scene_with(100, Rc::new(()), move |ui, tasks, list| {
        list.row_height(20).records(tasks, move |_| {
            let choice = ui.select().options(["One", "Two"]).value("One");
            ui.row()
                .child(ui.checkbox().text("Done"))
                .child(ui.text_input())
                .child(ui.slider())
                .child(choice)
        });
    });
    let (ui, tasks) = (scene.ui, scene.tasks);
    let item = |keys: &'static str| {
        let (seen, next) = (Rc::clone(&seen), Cell::new(0));
        ui.menu_item().text(keys).shortcut(keys).on_click(move || {
            seen.borrow_mut().push(keys.to_owned());
            if keys == "Ctrl+Alt+R" {
                tasks.remove(&next.replace(next.get() + 1).to_string());
            }
        })
    };
    let menu = ui.menu().text("Go");
    let all = [
        "Ctrl+Home",
        "Ctrl+PageDown",
        "Alt+Down",
        "Delete",
        "Ctrl+Alt+R",
    ];
    scene.window.child(
        all.into_iter()
            .fold(menu, |menu, keys| menu.child(item(keys))),
    );
    scene.headless.run().unwrap();

    // Those that are left for the items, with the focus on a node.
    let left = |node: NodeId| -> Vec<String> {
        scene.app.perform(node, &Action::Focus).unwrap();
        for keys in &all[..4] {
            let window = scene.window.node_id().unwrap();
            let keys = keys.parse().unwrap();
            scene.headless.press_shortcut(window, keys);
        }
        scene.headless.run().unwrap();
        assert!(scene.has_focus(node));
        chosen.take()
    };
    let row = scene.app.children(scene.node()).unwrap()[0];
    let [check, input, slider, choice] = scene.app.children(row).unwrap()[..] else {
        panic!("another row");
    };
    assert_eq!(left(scene.node()), ["Alt+Down", "Delete"]);
    assert_eq!(left(check), all[..4]);
    assert_eq!(left(input), ["Ctrl+PageDown"]);
    assert_eq!(left(slider), ["Alt+Down", "Delete"]);
    assert_eq!(left(choice), ["Delete"]);

    // The row goes with its focus, and the next key does its work without one.
    let remove = || {
        let keys = "Ctrl+Alt+R".parse().unwrap();
        let window = scene.window.node_id().unwrap();
        assert!(scene.headless.press_shortcut(window, keys));
        scene.headless.run().unwrap();
        assert_eq!(chosen.take(), ["Ctrl+Alt+R"]);
    };
    remove();
    assert!(scene.app.kind(choice).is_err());
    remove();
    let first = scene.app.children(scene.node()).unwrap()[0];
    assert_eq!(scene.count_and_height().0, 98);
    let check = scene.app.children(first).unwrap()[0];
    assert_eq!(left(check), all[..4]);
}
