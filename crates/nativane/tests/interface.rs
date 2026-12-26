//! The typed API on the headless backend: what an application writes, and what
//! its user then sees.

#![allow(clippy::unwrap_used)]

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use nativane::headless::Headless;
use nativane::untyped::{Action, ActionError, Application, NodeId, PropertyId, Value};
use nativane::{
    Align, App, Button, Column, Error, Insets, Label, Length, RunError, State, TextInput, Ui,
    UsageError,
};

/// A started application and what its test needs of it.
struct Running<T> {
    app: Application,
    headless: Headless,
    parts: T,
    errors: Rc<RefCell<Vec<Error>>>,
}

fn try_start<T: 'static>(build: impl FnOnce(&Ui) -> T) -> Result<Running<T>, RunError> {
    let errors: Rc<RefCell<Vec<Error>>> = Rc::default();
    let log = Rc::clone(&errors);
    let mut parts = None;
    let (app, headless) = App::new("dev.nativane.Test")
        .on_error(move |error| log.borrow_mut().push(error.clone()))
        .start_headless(|ui| parts = Some(build(ui)))?;
    headless.run().unwrap();
    Ok(Running {
        app,
        headless,
        parts: parts.unwrap(),
        errors,
    })
}

fn start<T: 'static>(build: impl FnOnce(&Ui) -> T) -> Running<T> {
    try_start(build).unwrap()
}

impl<T> Running<T> {
    fn act(&self, node: Option<NodeId>, action: Action) {
        self.app.perform(node.unwrap(), &action).unwrap();
        self.headless.run().unwrap();
    }

    fn click(&self, button: &Button) {
        self.act(button.node_id(), Action::Click);
    }

    /// The value that the control shows.
    fn shows(&self, node: Option<NodeId>, property: PropertyId) -> Value {
        let control = self.headless.control(node.unwrap()).unwrap();
        control.value(property).unwrap().clone()
    }

    /// The texts of the labels in a column.
    fn texts(&self, column: &Column) -> Vec<Value> {
        let column = self.headless.control(column.node_id().unwrap()).unwrap();
        let texts = column.children.iter();
        texts
            .map(|label| self.shows(Some(*label), PropertyId::Text))
            .collect()
    }

    fn errors(&self) -> Vec<String> {
        self.errors.take().iter().map(without_location).collect()
    }
}

/// `Column.gap: ...`, after a check that the error names this file.
fn without_location(error: &Error) -> String {
    let location = format!("{}: ", error.location);
    assert_eq!(error.location.file(), file!());
    error
        .to_string()
        .strip_prefix(&location)
        .unwrap()
        .to_owned()
}

#[test]
fn every_kind_of_value_arrives() {
    let running = start(|ui| {
        let length = Length::px(40.0);
        let column = ui
            .column()
            .padding(Insets::new(1.0, 2.0, 3.0, 4.0))
            .gap(1.5)
            .align(Align::Center)
            .width(length)
            .height(30)
            .min_width(Length::AUTO)
            .enabled(false);
        let label = ui.label().text(String::from("a")).wrap(false);
        ui.window().title("Title").child(column.child(&label));
        (column, label)
    });
    let (column, label) = &running.parts;
    let shows = |property| running.shows(column.node_id(), property);
    let insets = Insets::new(1.0, 2.0, 3.0, 4.0).unwrap();
    assert_eq!(shows(PropertyId::Padding), insets.into());
    assert_eq!(shows(PropertyId::Gap), 1.5.into());
    assert_eq!(shows(PropertyId::Align), Align::Center.into());
    assert_eq!(shows(PropertyId::Width), Length::px(40.0).unwrap().into());
    assert_eq!(shows(PropertyId::Height), Length::px(30.0).unwrap().into());
    assert_eq!(shows(PropertyId::Enabled), false.into());
    assert_eq!(running.shows(label.node_id(), PropertyId::Text), "a".into());
    assert_eq!(
        running.shows(label.node_id(), PropertyId::Wrap),
        false.into()
    );
}

#[test]
fn a_property_follows_a_state_and_what_is_derived_from_it() {
    let running = start(|ui| {
        let count = ui.state(1);
        let even = count.map(|n| n % 2 == 0);
        // The signal of a `&'static str`, too, is one of texts.
        let word = even.map(|even| if *even { "even" } else { "odd" });
        let label = ui.label().text(word).visible(&even).grow(&count);
        let input = ui.text_input();
        ui.window().child(ui.row().child(&label).child(&input));
        (count, label, input)
    });
    let (count, label, input) = &running.parts;
    let shows = |property| running.shows(label.node_id(), property);
    assert_eq!(shows(PropertyId::Text), "odd".into());
    assert_eq!(shows(PropertyId::Visible), false.into());
    count.set(2);
    running.headless.run().unwrap();
    assert_eq!(shows(PropertyId::Text), "even".into());
    assert_eq!(shows(PropertyId::Visible), true.into());
    assert_eq!(shows(PropertyId::Grow), 2.0.into());

    // A fixed value ends it, for this property only.
    label.text("fixed");
    count.set(3);
    running.headless.run().unwrap();
    assert_eq!(shows(PropertyId::Text), "fixed".into());
    assert_eq!(shows(PropertyId::Visible), false.into());

    // The same method binds it again, and another node to the same state.
    label.text(count.map(|n| format!("{n}")));
    input.placeholder(count.map(i32::to_string));
    count.set(4);
    running.headless.run().unwrap();
    assert_eq!(shows(PropertyId::Text), "4".into());
    let placeholder = running.shows(input.node_id(), PropertyId::Placeholder);
    assert_eq!(placeholder, "4".into());
}

#[test]
fn an_input_and_its_state_agree() {
    let running = start(|ui| {
        let name = ui.state(String::from("ada"));
        let entered = name.clone();
        let input = ui
            .text_input()
            .value(&name)
            .on_change(move |text| entered.set(text.to_uppercase()));
        let fixed = ui.state(true);
        let checkbox = ui.checkbox().checked(&fixed);
        ui.window().child(ui.row().child(&input).child(&checkbox));
        (name, input, checkbox)
    });
    let (name, input, checkbox) = &running.parts;
    let edit = |text: &str| running.act(input.node_id(), Action::SetValue(text.into()));
    edit("ada l");
    assert_eq!(name.get(), "ADA L");
    let value = || running.shows(input.node_id(), PropertyId::Value);
    assert_eq!(value(), "ADA L".into());
    // The state stays the same, but the control does not.
    edit("ada L");
    assert_eq!(value(), "ADA L".into());
    // Nothing takes this edit over.
    running.act(checkbox.node_id(), Action::Toggle);
    let checked = running.shows(checkbox.node_id(), PropertyId::Checked);
    assert_eq!(checked, true.into());
}

#[test]
fn children_come_move_and_go() {
    let running = start(|ui| {
        let first = ui.column().children(["a", "b"].map(|t| ui.label().text(t)));
        let second = ui.column();
        let add = {
            let (ui, list, count) = (ui.clone(), first.clone(), Cell::new(0));
            ui.clone().button().on_click(move || {
                count.set(count.get() + 1);
                let text = format!("new {}", count.get());
                list.insert(0, ui.label().text(text));
            })
        };
        let content = ui.row().child(&first).child(&second).child(&add);
        ui.window().child(content);
        (ui.clone(), first, second, add)
    });
    let (ui, first, second, add) = &running.parts;
    running.click(add);
    running.click(add);
    assert_eq!(
        running.texts(first),
        ["new 2", "new 1", "a", "b"].map(Value::from)
    );

    let moved = ui.label().text("moved");
    first.child(&moved);
    second.child(&moved);
    first
        .clear()
        .children(["c"].iter().map(|text| ui.label().text(text)));
    running.headless.run().unwrap();
    assert_eq!(running.texts(first), ["c"].map(Value::from));
    assert_eq!(running.texts(second), ["moved"].map(Value::from));

    moved.detach();
    running.headless.run().unwrap();
    assert!(running.texts(second).is_empty());
    second.child(&moved);
    moved.destroy();
    running.headless.run().unwrap();
    assert!(running.texts(second).is_empty());
    assert_eq!(running.errors(), [""; 0]);
}

#[test]
fn the_errors_of_the_interface_surface_together() {
    let foreign = start(|ui| {
        ui.window();
        ui.state(1.0)
    });
    let foreign = foreign.parts;
    let line = line!() + 3;
    let result = try_start(|ui| {
        let other = ui.label();
        let column = ui.column().gap(-8).padding(f64::NAN);
        let window = ui.window().width(-1).child(&column).child(&other);
        column.child(&column).insert(7, &other);
        let [bad, good] = [-1.0, 1.0].map(|n| ui.state(n));
        other.grow(&bad).shrink(bad.map(|n| n * 2.0));
        window.id("late");
        let _ = good.combine(&foreign, |a, b| a + b);
        let refused = bad.clone();
        let _ = good.map(move |n| refused.set(*n));
    });
    let Err(RunError::Interface { errors, returned }) = result else {
        panic!("it was built");
    };
    assert!(returned.is_none());
    let texts: Vec<_> = errors.iter().map(without_location).collect();
    let number = |property| format!("property \"{property}\" takes numbers >= 0, not");
    assert_eq!(
        texts,
        [
            format!("Column.gap: {} -8", number("gap")),
            "Column.padding: each side of insets must be a finite number, not NaN".into(),
            "Window.width: a length must be a finite number >= 0, not -1".into(),
            "Window.child: a Window takes only one child".into(),
            "Column.child: a node cannot be inserted into itself or its own subtree".into(),
            "Column.insert: index 7 is past the end of 0 children".into(),
            format!("Label.grow: {} -1", number("grow")),
            format!("Label.shrink: {} -2", number("shrink")),
            format!("Signal.combine: {}", UsageError::OtherApplication),
            format!("State.set: {}", UsageError::Recomputing),
        ]
    );
    assert_eq!(errors[0].receiver, "Column");
    assert_eq!(errors[0].method, "gap");
    assert_eq!(errors[0].location.line(), line);
    let shown = RunError::Interface {
        errors,
        returned: Some("no such file".into()),
    };
    let shown = format!("{shown:?}");
    let first = format!("\n  {}:{line}:34: Column.gap: property", file!());
    assert!(shown.contains(&first), "{shown}");
    assert!(shown.ends_with("\n  no such file"), "{shown}");
}

#[test]
fn an_error_of_the_application_ends_the_start() {
    // Any error, and the type need not be named.
    let result = App::new("dev.nativane.Test").start_headless(|ui| {
        ui.window();
        String::from_utf8(vec![0xff])?;
        Ok(())
    });
    let Err(RunError::Interface { errors, returned }) = result else {
        panic!("it was built");
    };
    assert!(errors.is_empty());
    let error = returned.unwrap();
    assert!(error.is::<std::string::FromUtf8Error>(), "{error}");
}

/// So that `?` works in a `main` that returns the error type of another crate,
/// and the error can be sent to another thread.
#[test]
fn the_error_of_a_start_is_sent_and_shared() {
    fn boxed(error: RunError) -> Box<dyn std::error::Error + Send + Sync + 'static> {
        error.into()
    }
    let result = App::new("Notes").run(|_| ());
    assert!(boxed(result.unwrap_err()).is::<RunError>());
}

/// What the binding exports hides no name of the standard library.
mod imports {
    use nativane::*;

    use core::fmt;

    #[test]
    fn everything_can_be_imported_at_once() {
        fn text(value: &dyn fmt::Display) -> String {
            format!("{value}")
        }
        assert_eq!(text(&WidgetKind::Label.name()), "Label");
    }
}

#[test]
fn an_application_needs_an_id_and_a_window() {
    let result = try_start(Ui::label);
    assert!(matches!(result, Err(RunError::NoWindow)));
    for id in ["", "Notes", "org.", "org.1st", "org.example.No tes"] {
        let result = App::new(id).start_headless(|_| ());
        assert!(matches!(result, Err(RunError::Start(_))), "{id:?}");
        let result = App::new(id).run(|_| ());
        assert!(matches!(result, Err(RunError::Start(_))), "{id:?}");
    }
}

#[test]
fn later_errors_go_to_the_handler() {
    let running = start(|ui| {
        let size = ui.state(1.0);
        let label = ui.label().shrink(&size).text("text");
        let gone = label.clone();
        let destroy = ui.button().on_click(move || {
            gone.destroy();
            gone.text("too late").text("and again");
        });
        let refused = size.clone();
        let fail = ui.button().on_click({
            let size = size.clone();
            move || {
                let refused = refused.clone();
                let _ = size.map(move |_| refused.set(0.0));
            }
        });
        let column = ui.column().child(&label).child(&destroy).child(&fail);
        ui.window().child(column);
        (size, label, destroy, fail)
    });
    let (size, label, destroy, fail) = &running.parts;
    size.set(-2.0);
    running.headless.run().unwrap();
    assert_eq!(
        running.errors(),
        ["Label.shrink: property \"shrink\" takes numbers >= 0, not -2"]
    );
    // The property keeps the last value it allows.
    assert_eq!(
        running.shows(label.node_id(), PropertyId::Shrink),
        1.0.into()
    );
    size.set(3.0);
    running.headless.run().unwrap();
    assert_eq!(
        running.shows(label.node_id(), PropertyId::Shrink),
        3.0.into()
    );

    running.click(fail);
    let expected = format!("State.set: {}", UsageError::Recomputing);
    assert_eq!(running.errors(), [expected]);
    running.click(destroy);
    let errors = running.errors();
    assert_eq!(errors.len(), 2);
    assert!(errors[0].starts_with("Label.text: node"), "{errors:?}");
}

/// Nobody may be reading what the application prints.
#[test]
fn a_late_error_survives_a_broken_stderr() {
    const IS_CHILD: &str = "NATIVANE_TEST_IS_CHILD";
    if std::env::var_os(IS_CHILD).is_some() {
        let mut label = None;
        let built = App::new("dev.nativane.Test").start_headless(|ui| {
            label = Some(ui.label());
            ui.window();
        });
        let (label, _app) = (label.unwrap(), built.unwrap());
        label.destroy();
        label.text("printed");
        return;
    }
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "a_late_error_survives_a_broken_stderr"])
        .arg("--nocapture")
        .env(IS_CHILD, "1")
        .stderr(writer)
        .output()
        .unwrap();
    let output = String::from_utf8_lossy(&child.stdout);
    assert!(output.contains("1 passed"), "{output}");
}

#[test]
fn a_handler_lives_until_it_is_replaced_or_its_node_is_gone() {
    let marker = Rc::new(());
    let held = Rc::clone(&marker);
    let running = start(move |ui| {
        let held = &held;
        let hold = || {
            let held = Rc::clone(held);
            move || drop(Rc::clone(&held))
        };
        let button = ui.button();
        let (later, next) = (button.clone(), hold());
        // It replaces itself while it runs, and holds its own node.
        button.on_click(move || {
            later.on_click(next.clone());
        });
        let input = ui.text_input().on_change({
            let held = Rc::clone(held);
            move |_: String| drop(Rc::clone(&held))
        });
        let window = ui.window().child(ui.row().child(&button).child(&input));
        (window, button, input)
    });
    let (window, button, input) = &running.parts;
    assert_eq!(Rc::strong_count(&marker), 3);
    running.click(button);
    assert_eq!(
        Rc::strong_count(&marker),
        3,
        "one is dropped, its copy is not"
    );
    button.on_click(|| ());
    assert_eq!(Rc::strong_count(&marker), 2);
    input.destroy();
    assert_eq!(Rc::strong_count(&marker), 1);

    window.close();
    running.headless.run().unwrap();
    assert!(running.app.is_finished());
}

/// Handles, states and clones of `Ui` in handlers form no cycle.
#[test]
fn nothing_that_an_application_holds_keeps_it_alive() {
    let marker = Rc::new(());
    let held = Rc::clone(&marker);
    let running = start(move |ui| {
        let text = ui.state(String::new());
        let button = ui.button().text(&text);
        let window = ui.window().child(&button);
        let all = (ui.clone(), text.clone(), window, button.clone(), held);
        button.on_click(move || {
            let _ = &all;
        });
        (ui.clone(), text, button)
    });
    let Running {
        app, parts, errors, ..
    } = running;
    drop(app);
    assert_eq!(Rc::strong_count(&marker), 1);
    let (ui, text, button): &(Ui, State<String>, Button) = &parts;
    assert!(ui.application().is_none());
    text.set("x".into());
    button.text("x");
    // What cannot be made is one error, however much is done with it.
    let label = ui.label().text("x").visible(false);
    assert_eq!(label.node_id(), None);
    assert_eq!(ui.state(1).get(), 1);
    let errors: Vec<_> = errors.take().iter().map(without_location).collect();
    let gone = UsageError::ApplicationGone;
    assert_eq!(
        errors,
        ["State.set", "Button.text", "Ui.label", "Ui.state"].map(|call| format!("{call}: {gone}"))
    );
}

#[test]
fn parts_of_two_applications_do_not_mix() {
    let first = start(|ui| {
        let label = ui.label();
        ui.window().child(&label);
        (label, ui.state(0.0))
    });
    let second = start(|ui| {
        let column = ui.column();
        ui.window().child(&column);
        column
    });
    second.parts.child(&first.parts.0).gap(&first.parts.1);
    let message = UsageError::OtherApplication.to_string();
    assert_eq!(
        second.errors(),
        [
            format!("Column.child: {message}"),
            format!("Column.gap: {message}")
        ]
    );
}

#[test]
fn an_application_moves_the_focus_and_closes_its_window() {
    type Parts = (nativane::Window, TextInput, Label);
    let closed = Rc::new(Cell::new(0));
    let count = Rc::clone(&closed);
    let running: Running<Parts> = start(move |ui| {
        let input = ui.text_input().focus();
        let asked = ui.state(false);
        let shown = asked.clone();
        let label = ui.label().text("Really?").visible(&asked);
        let window = ui
            .window()
            .on_close_requested(move || shown.set(true))
            .on_closed(move || count.set(count.get() + 1))
            .child(ui.column().child(&input).child(&label));
        (window, input, label)
    });
    let (window, input, label) = &running.parts;
    let control = running.headless.control(input.node_id().unwrap());
    assert!(control.unwrap().focused);

    running.act(window.node_id(), Action::Close);
    assert_eq!(
        running.shows(label.node_id(), PropertyId::Visible),
        true.into()
    );
    assert_eq!(closed.get(), 0);
    window.close();
    window.close();
    running.headless.run().unwrap();
    assert_eq!(closed.get(), 1);
    let id = window.node_id().unwrap();
    assert_eq!(
        running.app.perform(id, &Action::Close),
        Err(ActionError::StaleNode(id))
    );
}
