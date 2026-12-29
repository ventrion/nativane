//! When the handler for errors runs: never while a signal or a row is made, so that
//! it can set states and open a Message whatever the error is (section 10 of the
//! architecture document).

#![allow(clippy::unwrap_used)]

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use nativane::headless::Headless;
use nativane::untyped::{Action, Answer, Application, PropertyId, Value};
use nativane::{
    App, Button, Column, Error, Label, List, Message, Records, State, Table, Ui, Window,
};

mod printed;

/// The interface in which something is made to fail.
#[derive(Clone, Copy)]
struct Scene {
    ui: Ui,
    window: Window,
    column: Column,
    /// What the handler has been told, as it has written it into the interface.
    log: State<String>,
    log_label: Label,
    tasks: Records<String>,
    list: List,
    table: Table,
    count: State<i32>,
    button: Button,
}

type Fail = Rc<dyn Fn(Scene)>;

/// A started application whose handler sets a state and opens a Message.
struct Running {
    app: Application,
    headless: Headless,
    scene: Scene,
    told: Rc<RefCell<Vec<String>>>,
    asked: Rc<Cell<Option<Message>>>,
    answered: Rc<Cell<bool>>,
}

fn of(error: &Error) -> String {
    format!("{}.{}", error.receiver, error.method)
}

/// `fail` runs when the button is clicked. `then` runs in the handler, after it has
/// done its part.
fn start_with(fail: impl Fn(Scene) + 'static, then: impl Fn(Scene) + 'static) -> Running {
    let fail: Fail = Rc::new(fail);
    let told: Rc<RefCell<Vec<String>>> = Rc::default();
    let scene: Rc<Cell<Option<Scene>>> = Rc::default();
    let asked: Rc<Cell<Option<Message>>> = Rc::default();
    let answered: Rc<Cell<bool>> = Rc::default();
    let handler = {
        let (told, scene) = (Rc::clone(&told), Rc::clone(&scene));
        let (asked, answered) = (Rc::clone(&asked), Rc::clone(&answered));
        move |error: &Error| {
            told.borrow_mut().push(of(error));
            let scene = scene.get().unwrap();
            scene
                .log
                .update(|log| *log = format!("{log}{} ", of(error)));
            if asked.get().is_none() {
                let answered = Rc::clone(&answered);
                let message = scene
                    .ui
                    .message()
                    .title(error.to_string())
                    .confirm("OK")
                    .on_confirm(move || answered.set(true));
                asked.set(Some(message));
                message.open(scene.window);
            }
            then(scene);
        }
    };
    let to = Rc::clone(&scene);
    let (app, headless) = App::new("dev.nativane.Test")
        .on_error(handler)
        .start_headless(move |ui| {
            let tasks = ui.records(["a".to_owned()], String::clone);
            let count = ui.state(1);
            let log = ui.state(String::new());
            let log_label = ui.label().text(log);
            let list = ui.list().grow(1);
            let table = ui.table().height(100);
            table.child(ui.table_column().text("Title"));
            let button = ui.button();
            let column = ui.column().children([button]);
            column.child(log_label).child(list).child(table);
            let window = ui.window().width(400).height(400).child(column);
            let scene = Scene {
                ui,
                window,
                column,
                log,
                log_label,
                tasks,
                list,
                table,
                count,
                button,
            };
            button.on_click(move || fail(scene));
            to.set(Some(scene));
        })
        .unwrap();
    headless.run().unwrap();
    let scene = scene.get().unwrap();
    Running {
        app,
        headless,
        scene,
        told,
        asked,
        answered,
    }
}

fn start(fail: impl Fn(Scene) + 'static) -> Running {
    start_with(fail, |_| {})
}

impl Running {
    fn click(&self) {
        let button = self.scene.button.node_id().unwrap();
        self.app.perform(button, &Action::Click).unwrap();
        self.headless.run().unwrap();
    }

    /// What the handler was told, after a look at what it has done: its state is
    /// shown, and its Message is there and can be answered.
    fn handled(&self) -> Vec<String> {
        let told = self.told.borrow().clone();
        let label = self.scene.log_label.node_id().unwrap();
        let shown = self.app.property(label, PropertyId::Text).unwrap();
        let written: String = told.iter().map(|one| format!("{one} ")).collect();
        assert_eq!(shown, Value::String(written));
        let message = self.asked.get().unwrap().node_id().unwrap();
        let confirm = Action::Answer(Answer::Confirm);
        self.app.perform(message, &confirm).unwrap();
        self.headless.run().unwrap();
        assert!(self.answered.get());
        told
    }

    /// Makes it fail and returns what the handler was told.
    fn fail(&self) -> Vec<String> {
        self.click();
        self.handled()
    }
}

#[test]
fn after_a_row_of_a_list_is_built() {
    let running = start(|scene| {
        scene.list.records(scene.tasks, move |_| {
            scene.count.set(2);
            scene.ui.row().gap(-1);
            scene.ui.label().text("a")
        });
    });
    assert_eq!(running.fail(), ["State.set", "Row.gap"]);
}

#[test]
fn after_the_texts_of_a_table_are_made() {
    let running = start(|scene| {
        scene.table.records(scene.tasks, move |task| {
            scene.count.set(2);
            [task.clone()]
        });
    });
    assert_eq!(running.fail(), ["State.set"]);
}

#[test]
fn after_a_signal_is_computed() {
    let running = start(|scene| {
        let count = scene.count;
        let text = count.map(move |n| {
            if *n != 1 {
                count.set(1);
            }
            n.to_string()
        });
        scene.column.child(scene.ui.label().text(text));
        count.set(2);
    });
    assert_eq!(running.fail(), ["State.set"]);
}

#[test]
fn after_a_key_and_an_order_of_records_are_made() {
    let running = start(|scene| {
        let count = scene.count;
        let records = scene.ui.records([1, 2], move |n: &i32| {
            count.set(2);
            n.to_string()
        });
        records.sort_by(move |a, b| {
            count.set(3);
            b.cmp(a)
        });
    });
    let told = running.fail();
    assert!(told.len() >= 2 && told.iter().all(|one| one == "State.set"));
}

#[test]
fn for_a_value_that_a_property_does_not_take() {
    let running = start(|scene| {
        let gap = scene.ui.state(1);
        scene.column.child(scene.ui.row().gap(gap));
        gap.set(-1);
    });
    assert_eq!(running.fail(), ["Row.gap"]);
}

#[test]
fn after_a_list_has_too_many_rows() {
    let running = start(|scene| {
        scene.tasks.set((0..100_000).map(|n| n.to_string()));
        scene
            .list
            .row_height(1000)
            .records(scene.tasks, move |task| scene.ui.label().text(task));
    });
    assert_eq!(running.fail().len(), 1);
}

#[test]
fn errors_keep_their_order() {
    let running = start(|scene| {
        let count = scene.count;
        let _ = count.map(move |_| count.set(2));
        scene.ui.row().gap(-1);
    });
    assert_eq!(running.fail(), ["State.set", "Row.gap"]);
}

#[test]
fn what_it_computes_itself_is_printed_and_does_not_call_it_again() {
    let printed = printed::printed_by(
        "what_it_computes_itself_is_printed_and_does_not_call_it_again",
        || {
            let running = start_with(
                |scene| {
                    scene.ui.row().gap(-2);
                },
                |scene| {
                    let ui = scene.ui;
                    let _ = scene.count.map(move |_| {
                        ui.row().gap(-1);
                    });
                },
            );
            assert_eq!(running.fail(), ["Row.gap"]);
        },
    );
    assert_eq!(
        printed,
        ["Row.gap: property \"gap\" takes numbers >= 0, not -1"]
    );
}

#[test]
fn an_error_that_still_waits_at_the_end_is_printed() {
    let printed = printed::printed_by("an_error_that_still_waits_at_the_end_is_printed", || {
        let running = start(|scene| {
            scene.list.records(scene.tasks, move |task| {
                scene.ui.quit();
                scene.ui.row().gap(-1);
                scene.ui.label().text(task)
            });
        });
        running.click();
        assert!(running.app.is_finished());
        assert!(running.told.borrow().is_empty());
        drop(running);
    });
    assert_eq!(
        printed,
        ["Row.gap: property \"gap\" takes numbers >= 0, not -1"]
    );
}
