//! A List: rows of nodes for records, through the public interface.
#![cfg(feature = "headless")]
#![allow(clippy::unwrap_used)]

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use nativane::headless::Headless;
use nativane::untyped::{Action, Application, NodeId, PropertyId, Value};
use nativane::{App, List, Records, Ui};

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
            ui.window().width(400).height(200).child(column);
            to.set(Some((ui, tasks, list)));
        })
        .unwrap();
    headless.run().unwrap();
    let (ui, tasks, list) = made.take().unwrap();
    Scene {
        app,
        headless,
        ui,
        tasks,
        list,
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
    // A new node or signal gets a free slot, so its number says how many there are.
    let slots = |scene: &Scene| {
        let node = scene
            .app
            .create(nativane::untyped::WidgetKind::Label)
            .unwrap();
        let signal = scene.app.create_source().unwrap();
        scene.app.destroy(node).unwrap();
        scene.app.release_signal(signal).unwrap();
        (
            node.to_u64().get() & 0x3f_ffff,
            signal.to_u64().get() & 0x3f_ffff,
        )
    };
    for n in 0..1_000 {
        scene.scroll(200.0 * f64::from(n % 40));
    }
    let before = slots(&scene);
    for n in 0..1_100 {
        scene.scroll(200.0 * f64::from(n));
    }
    let rows = scene.rows().len();
    assert_eq!(Rc::strong_count(&scene.alive), rows + 2, "handlers");
    let after = slots(&scene);
    assert!(
        after.0 <= before.0 + 60 && after.1 <= before.1 + 200,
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
