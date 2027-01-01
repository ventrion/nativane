//! The typed API on the headless backend: what an application writes, and what
//! its user then sees.

#![allow(clippy::unwrap_used)]

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use nativane::headless::Headless;
use nativane::untyped::{Action, ActionError, Application, NodeId, PropertyId, Value, WidgetKind};
use nativane::{
    Align, App, Button, Column, Error, Insets, Label, Length, RunError, State, TextInput, Ui,
    UsageError,
};

mod printed;

/// A started application and what its test needs of it.
struct Running<T> {
    app: Application,
    headless: Headless,
    parts: T,
    errors: Rc<RefCell<Vec<Error>>>,
}

fn try_start<T: 'static>(build: impl FnOnce(Ui) -> T) -> Result<Running<T>, RunError> {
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

fn start<T: 'static>(build: impl FnOnce(Ui) -> T) -> Running<T> {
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
        ui.window().title("Title").child(column.child(label));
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
        let label = ui.label().text(word).visible(&even).grow(count);
        let input = ui.text_input();
        ui.window().child(ui.row().child(label).child(input));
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
fn a_progress_bar_takes_an_unsigned_count() {
    let running = start(|ui| {
        let done = ui.state(3_u32);
        let total = ui.state(8_u32);
        let bar = ui.progress_bar().value(done).maximum(total);
        let fixed = ui.progress_bar().maximum(5_u32).value(2_u32);
        ui.window().child(ui.column().child(bar).child(fixed));
        (done, bar, fixed)
    });
    let (done, bar, fixed) = &running.parts;
    assert_eq!(running.shows(bar.node_id(), PropertyId::Number), 3.0.into());
    assert_eq!(
        running.shows(bar.node_id(), PropertyId::Maximum),
        8.0.into()
    );
    assert_eq!(
        running.shows(fixed.node_id(), PropertyId::Number),
        2.0.into()
    );
    done.set(u32::MAX);
    done.set(8);
    running.headless.run().unwrap();
    assert_eq!(running.shows(bar.node_id(), PropertyId::Number), 8.0.into());
    assert_eq!(running.errors(), Vec::<String>::new());
}

#[test]
fn an_input_and_its_state_agree() {
    let running = start(|ui| {
        let name = ui.state(String::from("ada"));
        let input = ui
            .text_input()
            .value(name)
            .on_change(move |text| name.set(text.to_uppercase()));
        let fixed = ui.state(true);
        let checkbox = ui.checkbox().checked(fixed);
        ui.window().child(ui.row().child(input).child(checkbox));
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

/// Without a `clone`, as `State`, `Ui` and nodes are `Copy`.
#[test]
fn any_number_of_handlers_use_the_same_handles() {
    let running = start(|ui| {
        let count = ui.state(0);
        let list = ui.column();
        let more = ui.button().on_click(move || count.update(|n| *n += 1));
        let reset = ui.button().on_click(move || count.set(0));
        let add = ui.button().on_click(move || {
            list.child(ui.label().text(format!("{}", count.get())));
        });
        let clear = ui.button().on_click(move || {
            list.clear();
        });
        let buttons = [more, reset, add, clear];
        ui.window().child(ui.column().children(buttons).child(list));
        (buttons, list, count)
    });
    let ([more, reset, add, clear], list, count) = running.parts;
    for button in [add, more, more, add, reset, add] {
        running.click(&button);
    }
    assert_eq!(running.texts(&list), ["0", "2", "0"].map(Value::from));
    running.click(&clear);
    assert!(running.texts(&list).is_empty());
    assert_eq!(count.get(), 0);
}

/// Properties and children take handles by reference too, as an iterator over a
/// list gives them.
#[test]
fn handles_are_taken_by_reference_too() {
    let running = start(|ui| {
        let states = ["a", "b"].map(|text| ui.state(text));
        let signals = states.map(|state| state.map(|text| format!("{text}!")));
        let first = states.iter().map(|state| ui.label().text(state));
        let second = signals.iter().map(|signal| ui.label().text(signal));
        let labels: Vec<_> = first.chain(second).collect();
        let list = ui.column().children(&labels);
        ui.window().child(list);
        list
    });
    let expected = ["a", "b", "a!", "b!"].map(Value::from);
    assert_eq!(running.texts(&running.parts), expected);
}

#[test]
fn children_come_move_and_go() {
    let running = start(|ui| {
        let first = ui.column().children(["a", "b"].map(|t| ui.label().text(t)));
        let second = ui.column();
        let count = Cell::new(0);
        let add = ui.button().on_click(move || {
            count.set(count.get() + 1);
            let text = format!("new {}", count.get());
            first.insert(0, ui.label().text(text));
        });
        let content = ui.row().child(first).child(second).child(add);
        ui.window().child(content);
        (ui, first, second, add)
    });
    let (ui, first, second, add) = &running.parts;
    running.click(add);
    running.click(add);
    assert_eq!(
        running.texts(first),
        ["new 2", "new 1", "a", "b"].map(Value::from)
    );

    let moved = ui.label().text("moved");
    first.child(moved);
    second.child(moved);
    first
        .clear()
        .children(["c"].iter().map(|text| ui.label().text(text)));
    running.headless.run().unwrap();
    assert_eq!(running.texts(first), ["c"].map(Value::from));
    assert_eq!(running.texts(second), ["moved"].map(Value::from));

    moved.detach();
    running.headless.run().unwrap();
    assert!(running.texts(second).is_empty());
    second.child(moved);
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
        let window = ui.window().width(-1).child(column).child(other);
        column.child(column).insert(7, other);
        let [bad, good] = [-1.0, 1.0].map(|n| ui.state(n));
        other.grow(bad).shrink(bad.map(|n| n * 2.0));
        window.id("late");
        let _ = good.combine(&foreign, |a, b| a + b);
        let _ = good.map(move |n| bad.set(*n));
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
fn a_label_names_one_node_that_can_have_a_name() {
    let foreign = start(|ui| {
        ui.window();
        ui.text_input()
    });
    let foreign = foreign.parts;
    let result = try_start(|ui| {
        let (city, label) = (ui.text_input(), ui.label().text("City"));
        ui.window()
            .child(ui.column().child(label.names(city)).child(city));
        ui.label().names(city);
        ui.label().names(ui.separator()).names(label);
        ui.label().names(foreign);
        // It is free again.
        label.destroy();
        ui.label().names(city);
    });
    let Err(RunError::Interface { errors, .. }) = result else {
        panic!("it was built");
    };
    let texts: Vec<_> = errors.iter().map(without_location).collect();
    let property = PropertyId::Names;
    let kinds = [WidgetKind::Separator, WidgetKind::Label];
    let [separator, label] = kinds.map(|kind| UsageError::WrongNode { property, kind });
    let expected = [
        UsageError::AlreadyNamed(WidgetKind::TextInput),
        separator,
        label,
        UsageError::OtherApplication,
    ];
    assert_eq!(texts, expected.map(|error| format!("Label.names: {error}")));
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

/// Checked by the compiler.
mod handles {
    use nativane::*;

    macro_rules! are_copy_but_not_send {
        ($($handle:ty),*) => { $(
            const _: () = {
                const fn is_copy<T: Copy>() {}
                is_copy::<$handle>();
            };
            is_not_send!($handle);
        )* };
    }
    /// Names an item that two traits have if the type is `Send`, and then does
    /// not compile.
    macro_rules! is_not_send {
        ($handle:ty) => {
            const _: () = {
                trait Ambiguous<A> {
                    const OK: () = ();
                }
                impl<T: ?Sized> Ambiguous<()> for T {}
                impl<T: ?Sized + Send> Ambiguous<u8> for T {}
                <$handle as Ambiguous<_>>::OK
            };
        };
    }
    struct NotCopy;
    are_copy_but_not_send!(Ui, State<bool>, State<String>, State<NotCopy>);
    are_copy_but_not_send!(Window, Column, Row, Label, Button);
    are_copy_but_not_send!(TextInput, Checkbox, NativeHost);
    is_not_send!(Signal<bool>);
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
    let result = try_start(|ui| ui.label());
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
        let label = ui.label().shrink(size).text("text");
        let destroy = ui.button().on_click(move || {
            label.destroy();
            label.text("too late").text("and again");
        });
        let fail = ui.button().on_click(move || {
            let _ = size.map(move |_| size.set(0.0));
        });
        let column = ui.column().child(label).child(destroy).child(fail);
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
    if printed::is_child() {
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
    let mut child = printed::child("a_late_error_survives_a_broken_stderr");
    let output = child.stderr(writer).output().unwrap();
    let output = String::from_utf8_lossy(&output.stdout);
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
        let next = hold();
        // It replaces itself while it runs, and holds its own node.
        button.on_click(move || {
            button.on_click(next.clone());
        });
        let input = ui.text_input().on_change({
            let held = Rc::clone(held);
            move |_: String| drop(Rc::clone(&held))
        });
        let window = ui.window().child(ui.row().child(button).child(input));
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

/// Handles, states and `Ui` in handlers form no cycle.
#[test]
fn nothing_that_an_application_holds_keeps_it_alive() {
    const NAME: &str = "nothing_that_an_application_holds_keeps_it_alive";
    let printed = printed::printed_by(NAME, || {
        let marker = Rc::new(());
        let held = Rc::clone(&marker);
        let running = start(move |ui| {
            let text = ui.state(String::new());
            let button = ui.button().text(text);
            let window = ui.window().child(button);
            let all = (ui, text, window, button, held);
            button.on_click(move || {
                let _ = &all;
            });
            (ui, text, button)
        });
        let Running {
            app, parts, errors, ..
        } = running;
        drop(app);
        assert_eq!(Rc::strong_count(&marker), 1);
        let (ui, text, button): (Ui, State<String>, Button) = parts;
        assert!(ui.application().is_none());
        text.set("x".into());
        button.text("x");
        // What cannot be made is one error, however much is done with it.
        let label = ui.label().text("x").visible(false);
        assert_eq!(label.node_id(), None);
        assert_eq!(ui.state(1).get(), 1);
        assert!(errors.take().is_empty(), "the handler is gone");
    });
    let gone = UsageError::ApplicationGone;
    assert_eq!(
        printed,
        ["State.set", "Button.text", "Ui.label", "Ui.state"].map(|call| format!("{call}: {gone}"))
    );
}

/// The core, the closures and the derived signals go; the states stay.
#[test]
fn the_end_of_an_application_frees_all_but_the_last_value_of_a_state() {
    let [closures, signals, values, closed, on_error] = [(); 5].map(|()| Rc::new(()));
    let [in_handler, in_signal, value, last] =
        [&closures, &signals, &values, &closed].map(Rc::clone);
    let (in_error_handler, slot) = (Rc::clone(&on_error), Rc::new(Cell::new(None)));
    let shared = Rc::clone(&slot);
    let mut parts = None;
    let (app, headless) = App::new("dev.nativane.Test")
        .on_error(move |_| {
            let _ = (&in_error_handler, shared.take());
        })
        .start_headless(|ui| {
            let kept = ui.state((7, Some(value)));
            let emptied = ui.state(Some(last));
            let number = kept.map(move |(number, _)| {
                let _ = &in_signal;
                f64::from(*number)
            });
            let button = ui.button().grow(&number).on_click({
                let number = number.clone();
                move || {
                    let _ = (&in_handler, number.get());
                }
            });
            let window = ui
                .window()
                .child(button)
                .on_closed(move || emptied.set(None));
            // Neither a state nor a signal there forms a cycle.
            slot.set(Some((kept, number.clone())));
            parts = Some((window, kept, number));
        })
        .unwrap();
    let (window, kept, number) = parts.unwrap();
    kept.update(|(number, _)| *number += 1);
    headless.run().unwrap();
    assert_eq!(Rc::strong_count(&values), 2, "an earlier value is dropped");
    let held = [&closures, &signals, &on_error].map(Rc::strong_count);
    assert_eq!(held, [2; 3]);

    window.close();
    headless.run().unwrap();
    assert_eq!(Rc::strong_count(&closed), 1);
    drop((app, headless));
    let held = [&closures, &signals, &on_error].map(Rc::strong_count);
    assert_eq!(held, [1; 3]);
    assert_eq!((kept.get().0, number.get()), (8, 8.0));
    assert_eq!(Rc::strong_count(&values), 2);
}

#[test]
fn parts_of_two_applications_do_not_mix() {
    let first = start(|ui| {
        let label = ui.label();
        ui.window().child(label);
        (label, ui.state(0.0))
    });
    let second = start(|ui| {
        let column = ui.column();
        ui.window().child(column);
        column
    });
    second.parts.child(first.parts.0).gap(first.parts.1);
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
        let label = ui.label().text("Really?").visible(asked);
        let window = ui
            .window()
            .on_close_requested(move || asked.set(true))
            .on_closed(move || count.set(count.get() + 1))
            .child(ui.column().child(input).child(label));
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

#[test]
fn an_application_quits_from_inside() {
    let closed = Rc::new(RefCell::new(Vec::new()));
    let names = Rc::clone(&closed);
    let running = start(move |ui| {
        for name in ["first", "second"] {
            let names = Rc::clone(&names);
            ui.window()
                .on_close_requested(|| panic!("nobody asks the window"))
                .on_closed(move || {
                    names.borrow_mut().push(name);
                    ui.window().title("The next one");
                });
        }
        let quit = ui.button().text("Quit").on_click(move || ui.quit());
        ui.window().child(quit);
        (ui, quit)
    });
    let (ui, quit) = &running.parts;
    running.click(quit);
    assert_eq!(*closed.borrow(), ["first", "second"]);
    assert!(running.app.is_finished());
    assert_eq!(running.errors(), [""; 0]);
    let ui = *ui;
    drop(running);
    // Nothing is left to end, which is no error.
    ui.quit();
}

#[test]
fn a_text_goes_over_the_clipboard() {
    let running = start(|ui| {
        let found = ui.state(String::new());
        let copy = ui.button().on_click(move || ui.copy_text("a link"));
        let paste = ui.button().on_click(move || {
            ui.paste_text(move |text| found.set(text));
        });
        let wrong = ui.button().on_click(move || {
            // What computes a signal changes nothing outside of it.
            let _ = ui.state(1).map(move |_| {
                ui.copy_text("computed");
                ui.paste_text(|_| ());
            });
        });
        let buttons = [copy, paste, wrong];
        ui.window().child(ui.row().children(buttons));
        (found, buttons)
    });
    let (found, [copy, paste, wrong]) = &running.parts;
    running.click(copy);
    assert_eq!(running.headless.clipboard(), "a link");
    running.click(paste);
    assert_eq!(found.get(), "a link");
    running.click(wrong);
    let errors = running.errors.take();
    let errors: Vec<_> = errors.iter().map(without_location).collect();
    let refused = UsageError::Recomputing;
    assert_eq!(
        errors,
        [
            format!("Ui.copy_text: {refused}"),
            format!("Ui.paste_text: {refused}")
        ]
    );
    assert_eq!(running.headless.clipboard(), "a link");
}

/// `parts` only computes, so the error handler waits until it has returned, and may
/// then set a state.
#[test]
fn the_error_of_parts_waits_for_a_handler_that_sets_a_state() {
    let told: Rc<Cell<Option<State<String>>>> = Rc::default();
    let shown = Rc::clone(&told);
    let mut found = None;
    let (app, headless) = App::new("dev.nativane.Test")
        .on_error(move |error| {
            if let Some(state) = shown.get() {
                state.set(without_location(error));
            }
        })
        .start_headless(|ui| {
            let error = ui.state(String::new());
            let other = ui.state(0);
            told.set(Some(error));
            let host = ui.native_host().parts(move || {
                other.set(1);
                Vec::new()
            });
            ui.window().child(host);
            found = Some((host, error));
        })
        .unwrap();
    headless.run().unwrap();
    let (host, error) = found.unwrap();
    app.parts(host.node_id().unwrap()).unwrap();
    headless.run().unwrap();
    let refused = UsageError::Recomputing;
    assert_eq!(error.get(), format!("State.set: {refused}"));
}
