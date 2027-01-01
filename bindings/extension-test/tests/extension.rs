//! What a library around a widget gets of the binding: a handle of a type of its own, which
//! is used like those of Nativane.

#![allow(clippy::unwrap_used)]
// It looks into the stand-in, which the library with the widget of GTK4 is instead of.
#![cfg(not(all(target_os = "linux", feature = "gtk")))]

use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::time::{Duration, Instant};

use nativane::extension::Extension;
use nativane::headless::Headless;
use nativane::untyped::{Action, Application, PropertyId, Value};
use nativane::{App, Column, Error, RunError, State, Ui};

use nativane_extension_test::library::{self, ShapeColor, StepperShape};
use nativane_extension_test::platform::{self, LIMIT, Widget, made};
use nativane_extension_test::{Stepper, StepperDrawing, Tone, stepper};

struct Running {
    app: Application,
    headless: Headless,
    errors: Rc<RefCell<Vec<Error>>>,
}

impl Running {
    fn turn(&self) {
        self.headless.run().unwrap();
    }

    fn errors(&self) -> Vec<String> {
        self.errors.take().iter().map(Error::to_string).collect()
    }

    fn property(&self, node: Stepper, property: PropertyId) -> String {
        match self.app.property(node.node_id().unwrap(), property) {
            Ok(Value::String(text)) => text,
            other => format!("{other:?}"),
        }
    }

    /// The value for an agent.
    fn value(&self, node: Stepper) -> String {
        self.property(node, PropertyId::HostedValue)
    }
}

/// An application with what `build` returns.
fn start<T>(build: impl FnOnce(Ui) -> T) -> (Running, T) {
    let errors: Rc<RefCell<Vec<Error>>> = Rc::default();
    let log = Rc::clone(&errors);
    let mut parts = None;
    let (app, headless) = App::new("dev.nativane.Test")
        .on_error(move |error| log.borrow_mut().push(error.clone()))
        .start_headless(|ui| parts = Some(build(ui)))
        .unwrap();
    headless.run().unwrap();
    let running = Running {
        app,
        headless,
        errors,
    };
    (running, parts.unwrap())
}

/// One with a Stepper that follows a state, and its widget.
fn following(amount: f64) -> (Running, Stepper, State<f64>, Rc<Widget>) {
    let (running, (stepper, state)) = start(|ui| {
        let state = ui.state(amount);
        let new = stepper(ui).amount(state);
        ui.window().child(ui.column().child(new));
        (new, state)
    });
    let widget = made().pop().unwrap();
    widget.given.take();
    (running, stepper, state, widget)
}

#[test]
fn it_has_what_every_node_has() {
    let (running, new) = start(|ui| {
        let new = stepper(ui);
        let menu = ui.menu().child(ui.menu_item().text("Reset"));
        let is_enabled = ui.state(false);
        let same = new.id("number").width(120).grow(1).enabled(is_enabled);
        let same = same.accessible_label("Amount").context_menu(menu);
        assert_eq!(same.focus().scroll_into_view(), new);
        ui.window().child(ui.column().children([new]));
        new
    });
    assert_eq!(running.property(new, PropertyId::Id), "number");
    assert_eq!(running.property(new, PropertyId::KindName), "Stepper");
    assert_eq!(
        running.property(new, PropertyId::Enabled),
        "Ok(Bool(false))"
    );
    assert_eq!(running.errors(), [""; 0]);
}

#[test]
fn a_property_takes_a_value_at_once_and_follows_a_signal_until_the_next_one() {
    let (running, (stepper, first, second)) = start(|ui| {
        let new = stepper(ui).amount(2);
        ui.window().child(new);
        assert_eq!(made()[0].amount.get(), 2.0);
        let (first, second) = (ui.state(3.0), ui.state(4));
        new.amount(first);
        assert_eq!(made()[0].amount.get(), 2.0, "it follows from the next turn");
        (new, first, second)
    });
    let widget = made().remove(0);
    assert_eq!(widget.amount.get(), 3.0);
    assert_eq!(running.value(stepper), "3");

    stepper.amount(second);
    first.set(30.0);
    running.turn();
    stepper.amount(5.5);
    assert_eq!(widget.amount.get(), 5.5);
    second.set(40);
    running.turn();
    assert_eq!(widget.given.take(), [2.0, 3.0, 4.0, 5.5]);
    assert_eq!(running.value(stepper), "5.5");
    // A number for an agent is written as C writes it, in every language.
    for (amount, text) in [
        (0.000_000_1, "1e-07"),
        (0.0001, "0.0001"),
        (100.0, "100"),
        (1.0 / 3.0, "0.3333333333333333"),
        (1e15, "1e+15"),
        (123_456.789, "123456.789"),
        (1.5e300, "1.5e+300"),
        (f64::INFINITY, "inf"),
    ] {
        stepper.amount(amount);
        assert_eq!(running.value(stepper), text);
    }
    assert_eq!(running.errors(), [""; 0]);
}

#[test]
fn a_value_that_is_refused_changes_nothing() {
    let (running, stepper, state, widget) = following(3.0);
    stepper.amount(-1);
    state.set(4.0);
    running.turn();
    assert_eq!(widget.amount.get(), 4.0, "it still follows the state");
    let errors = running.errors();
    assert_eq!(errors.len(), 1);
    assert!(errors[0].ends_with("Stepper.amount: the amount cannot be -1"));
}

#[test]
fn a_value_that_waited_and_is_refused_changes_nothing() {
    let (running, stepper, state, widget) = following(1.0);
    stepper.on_change(move |now| state.set(now));
    widget.step(1.0);
    stepper.amount(-1);
    running.turn();
    assert_eq!(widget.amount.get(), 2.0);
    state.set(8.0);
    running.turn();
    assert_eq!(widget.amount.get(), 8.0, "it still follows the state");
    let errors = running.errors();
    assert_eq!(errors.len(), 1);
    assert!(errors[0].ends_with("Stepper.amount: the amount cannot be -1"));
}

#[test]
fn properties_events_and_calls_have_every_type_of_value() {
    let log: Rc<RefCell<Vec<String>>> = Rc::default();
    let handled = Rc::clone(&log);
    let (running, (number, wraps, unit, look)) = start(|ui| {
        let wraps = ui.state(true);
        let unit = ui.state(String::from("m"));
        let look = ui.state(Tone::Strong);
        let number = stepper(ui).wraps(wraps).unit(unit).tone(look);
        let (first, second, third) = (handled.clone(), handled.clone(), handled);
        let other = unit;
        number
            .on_wraps_change(move |now| {
                first.borrow_mut().push(now.to_string());
                wraps.set(now);
            })
            .on_unit_change(move |now| {
                second.borrow_mut().push(now.clone());
                other.set(now);
            })
            .on_tone_change(move |now| {
                third.borrow_mut().push(now.to_string());
                look.set(now);
            });
        ui.window().child(number);
        (number, wraps, unit, look)
    });
    let widget = made().pop().unwrap();
    let has = || {
        (
            widget.wraps.get(),
            widget.unit.borrow().clone(),
            widget.tone.get(),
        )
    };
    assert_eq!(has(), (true, "m".to_string(), Tone::Strong));
    let given = widget.others_given.get();

    number.wrap(false).rename("km").paint(Tone::Plain);
    assert_eq!(has(), (false, "km".to_string(), Tone::Plain));
    assert_eq!(*log.borrow(), [""; 0]);
    running.turn();
    assert_eq!(log.take(), ["false", "km", "plain"]);
    assert_eq!(
        (wraps.get(), unit.get(), look.get()),
        (false, "km".to_string(), Tone::Plain)
    );
    assert_eq!(widget.others_given.get(), given);

    number.wraps(true).unit("s").tone(Tone::Strong);
    assert_eq!(has(), (true, "s".to_string(), Tone::Strong));
    number.unit("a unit that is too long");
    running.turn();
    assert_eq!(has().1, "s");
    let errors = running.errors();
    assert_eq!(errors.len(), 1);
    assert!(errors[0].ends_with("Stepper.unit: the unit \"a unit that is too long\" is too long"));
}

#[test]
fn an_event_may_have_no_value_and_a_call_several() {
    let log: Rc<RefCell<Vec<String>>> = Rc::default();
    let handled = Rc::clone(&log);
    let (running, number, state, widget) = following(LIMIT - 4.0);
    let first = Rc::clone(&log);
    number.on_change(move |now| {
        first.borrow_mut().push(now.to_string());
        state.set(now);
    });
    number.on_limit(move || handled.borrow_mut().push("limit".into()));
    number.step(2.0, 3.0);
    assert_eq!(widget.amount.get(), LIMIT + 2.0);
    running.turn();
    assert_eq!(log.take(), ["98", "100", "limit", "102"]);
    assert_eq!(running.errors(), [""; 0]);
}

#[test]
fn a_handler_runs_in_the_turn_after_the_event_and_replaces_the_one_before() {
    let log: Rc<RefCell<Vec<String>>> = Rc::default();
    let handled = Rc::clone(&log);
    let (running, stepper) = start(|ui| {
        platform::BEGINS_WITH.set(Some(7.0));
        let new = stepper(ui).on_change(|_| panic!("it was replaced"));
        new.on_change(move |now| handled.borrow_mut().push(format!("first {now}")));
        ui.window().child(new);
        new
    });
    let widget = made().remove(0);
    widget.idle();
    widget.step(1.0);
    assert_eq!(*log.borrow(), [""; 0]);
    running.turn();
    assert_eq!(log.take(), ["first 7", "first 8"]);
    assert_eq!(running.value(stepper), "8");

    // One that replaces itself, and is dropped only once it has returned.
    let handled = Rc::clone(&log);
    let held = Rc::new(());
    let is_held = Rc::downgrade(&held);
    stepper.on_change(move |_| {
        let next = Rc::clone(&handled);
        stepper.on_change(move |now| next.borrow_mut().push(format!("next {now}")));
        let count = Rc::strong_count(&held);
        handled.borrow_mut().push(format!("held {count}"));
    });
    widget.step(1.0);
    widget.step(1.0);
    running.turn();
    assert_eq!(log.take(), ["held 1", "next 10"]);
    assert_eq!(widget.functions_given.get(), 5, "each is given once");
    assert!(is_held.upgrade().is_none());
    assert_eq!(running.errors(), [""; 0]);
}

#[test]
fn an_event_that_waits_ends_with_a_value_that_is_set() {
    let log: Rc<RefCell<Vec<f64>>> = Rc::default();
    let heard = Rc::clone(&log);
    let (running, ()) = start(|ui| {
        platform::BEGINS_WITH.set(Some(7.0));
        let new = stepper(ui).amount(5);
        new.on_change(move |now| heard.borrow_mut().push(now));
        ui.window().child(new);
    });
    made().remove(0).idle();
    running.turn();
    assert_eq!(log.take(), [0.0; 0]);
}

#[test]
fn an_event_takes_its_turn_among_what_is_posted() {
    let log: Rc<RefCell<Vec<&str>>> = Rc::default();
    let (heard, posted) = (Rc::clone(&log), Rc::clone(&log));
    let (running, sender) = start(|ui| {
        let new = stepper(ui).on_change(move |_| heard.borrow_mut().push("heard"));
        ui.window().child(new);
        ui.sender(move |text| posted.borrow_mut().push(text))
    });
    let widget = made().remove(0);
    sender.send("before").unwrap();
    widget.step(1.0);
    sender.send("after").unwrap();
    running.turn();
    assert_eq!(*log.borrow(), ["before", "heard", "after"]);
}

#[test]
fn a_handler_that_panics_leaves_nothing_behind() {
    let (running, stepper, state, widget) = following(1.0);
    stepper.on_change(|_| panic!("no"));
    widget.step(1.0);
    assert!(catch_unwind(AssertUnwindSafe(|| running.turn())).is_err());
    running.turn();
    // The edit that nobody has taken over is undone, and the signal is still followed.
    assert_eq!(widget.amount.get(), 1.0);
    stepper.amount(3);
    state.set(4.0);
    running.turn();
    assert_eq!(widget.amount.get(), 3.0);
}

#[test]
fn what_the_user_does_is_not_overwritten_by_what_the_application_has_heard_before() {
    // The handler sets the state: the widget has it all already.
    let (running, stepper, state, widget) = following(1.0);
    stepper.on_change(move |now| state.set(now));
    widget.step(1.0);
    widget.step(1.0);
    running.turn();
    assert_eq!((state.get(), widget.amount.get()), (3.0, 3.0));
    assert_eq!(widget.given.take(), [0.0; 0]);

    // It changes the value, here to what the state has already.
    stepper.on_change(move |now| state.set(now.round()));
    widget.step(0.2);
    widget.step(0.2);
    running.turn();
    assert_eq!((state.get(), widget.amount.get()), (3.0, 3.0));
    assert_eq!(widget.given.take(), [3.0]);
    assert_eq!(running.value(stepper), "3");

    // It gives a value itself: the older of the two is dropped.
    let (running, stepper, _, widget) = following(1.0);
    stepper
        .amount(1)
        .on_change(move |now| _ = stepper.amount(now * 10.0));
    widget.step(1.0);
    widget.step(1.0);
    running.turn();
    assert_eq!(widget.given.take(), [30.0]);

    // One that is given after a call waits for the event of that, and is not lost.
    let (running, stepper, _, widget) = following(1.0);
    stepper.on_change(|_| {}).reset().amount(4);
    running.turn();
    assert_eq!(widget.amount.get(), 4.0);
    assert_eq!(running.value(stepper), "4");
    widget.step(1.0);
    running.turn();
    assert_eq!(widget.amount.get(), 5.0, "it is given once");

    // There is none: an edit that nobody takes over is undone, if a signal is followed.
    let (running, stepper, state, widget) = following(1.0);
    widget.step(1.0);
    widget.step(1.0);
    running.turn();
    assert_eq!(widget.given.take(), [1.0]);
    assert_eq!(running.value(stepper), "1");
    state.set(2.0);
    running.turn();
    assert_eq!(widget.given.take(), [2.0]);
    stepper.reset();
    assert_eq!(
        widget.amount.get(),
        0.0,
        "a call goes to the widget at once"
    );
    running.turn();
    assert_eq!(widget.given.take(), [2.0], "as if the user had done it");
    stepper.amount(5);
    widget.step(1.0);
    running.turn();
    assert_eq!(widget.amount.get(), 6.0);
    assert_eq!(running.value(stepper), "6");
    assert_eq!(running.errors(), [""; 0]);
}

#[test]
fn an_agent_reads_what_the_widget_keeps_and_not_what_it_was_given() {
    // The signal says 1, and the widget has gone from there to 8.
    let (running, number, state, widget) = following(1.0);
    widget.lead(8.0);
    running.turn();
    assert_eq!((widget.kept.get(), widget.amount.get()), (1, 8.0));
    assert_eq!((state.get(), running.value(number)), (1.0, "8".into()));
    state.set(2.0);
    running.turn();
    assert_eq!(widget.amount.get(), 2.0, "it still follows the state");
    assert_eq!(running.value(number), "2");
    // What it was led to is no longer what it has, so it is given that as any other number.
    state.set(8.0);
    running.turn();
    assert_eq!(widget.given.take(), [2.0, 8.0]);

    // A value, at once and after an event that waits. It takes the place of the signal.
    widget.lead(9.0);
    running.turn();
    number.amount(8);
    assert_eq!((widget.kept.get(), widget.amount.get()), (3, 9.0));
    assert_eq!(running.value(number), "9");
    state.set(3.0);
    running.turn();
    assert_eq!(widget.amount.get(), 9.0);
    widget.lead(10.0);
    number.amount(9);
    running.turn();
    assert_eq!((widget.kept.get(), widget.amount.get()), (4, 10.0));
    assert_eq!(running.value(number), "10");
    number.amount(4);
    assert_eq!(running.value(number), "4");
    assert_eq!(running.errors(), [""; 0]);
}

#[test]
fn a_handler_that_takes_over_what_the_widget_keeps_gives_nothing_back() {
    let (running, number, state, widget) = following(1.0);
    number.on_change(move |now| state.set(now));
    widget.lead(8.0);
    running.turn();
    assert_eq!((state.get(), running.value(number)), (8.0, "8".into()));
    // Also after the widget has kept it: it is known to have it still.
    state.set(1.0);
    running.turn();
    assert_eq!((widget.kept.get(), running.value(number)), (1, "8".into()));
    // Refused, it changes nothing of that.
    number.amount(-1);
    assert_eq!(running.errors().len(), 1);
    assert_eq!(running.value(number), "8");
    state.set(8.0);
    running.turn();
    assert_eq!((widget.kept.get(), widget.amount.get()), (1, 8.0));
    assert_eq!(widget.given.take(), [0.0; 0]);
    assert_eq!(widget.calls.get(), 3, "1 twice, and -1");
    assert_eq!(running.value(number), "8");
}

#[test]
fn the_library_learns_that_an_event_was_handled_after_all_that_this_has_caused() {
    let log: Rc<RefCell<Vec<String>>> = Rc::default();
    let handled = Rc::clone(&log);
    let (running, (ui, stepper)) = start(|ui| {
        // The handler rounds the number, which comes to the widget by three states.
        let (first, second, third) = (ui.state(0.0), ui.state(0.0), ui.state(0.0));
        let new = stepper(ui).amount(third).on_change(move |now: f64| {
            handled.borrow_mut().push(format!("handler {now}"));
            first.set(now.round());
        });
        new.follow(first, move |now| second.set(*now));
        new.follow(second, move |now| third.set(*now));
        ui.window().child(new);
        (ui, new)
    });
    let widget = made().remove(0);
    let running = Rc::new(running);
    let (heard, app) = (Rc::clone(&log), Rc::downgrade(&running));
    let weak = Rc::downgrade(&widget);
    widget.on_heard.replace(Some(Rc::new(move |event| {
        let (amount, value) = (weak.upgrade().unwrap().amount.get(), app.upgrade().unwrap());
        let value = value.value(stepper);
        heard
            .borrow_mut()
            .push(format!("{event} heard {amount} {value}"));
        Ok(())
    })));
    widget.step(2.4);
    assert_eq!(log.take(), [""; 0], "the event waits");
    running.turn();
    assert_eq!(log.take(), ["handler 2.4", "change heard 2 2"]);

    // What the application has taken over stays, and an agent reads it.
    widget.step(3.0);
    running.turn();
    assert_eq!(log.take(), ["handler 5", "change heard 5 5"]);

    // What the handler itself has posted comes before it too.
    let sent = Rc::clone(&log);
    let sender = ui.sender(move |text: &str| sent.borrow_mut().push(text.into()));
    stepper.on_change(move |_| sender.send("posted").unwrap());
    widget.step(1.0);
    running.turn();
    assert_eq!(log.take(), ["posted", "change heard 5 5"]);
    assert_eq!(running.errors(), [""; 0]);
}

#[test]
fn the_library_learns_of_each_event_once_and_without_a_handler() {
    let (running, stepper) = start(|ui| {
        let new = stepper(ui);
        ui.window().child(new);
        new
    });
    let widget = made().remove(0);
    widget.step(60.0);
    widget.step(LIMIT - 60.0);
    widget.step(-1.0);
    running.turn();
    let all = [
        ("change", 99.0),
        ("change", 99.0),
        ("limit", 99.0),
        ("change", 99.0),
    ];
    assert_eq!(widget.heard.take(), all);
    // Others have no such function, and a value that is set is no event.
    stepper
        .amount(3)
        .rename("kg")
        .wrap(true)
        .paint(Tone::Strong);
    running.turn();
    assert_eq!(widget.heard.take(), []);

    // A handler that replaces itself takes none away.
    stepper.on_change(move |_| _ = stepper.on_change(|_| {}));
    widget.step(1.0);
    widget.step(1.0);
    widget.step(1.0);
    running.turn();
    assert_eq!(widget.heard.take(), [("change", 6.0); 3]);

    // Nor does one that fails, here or in the comparison.
    stepper.on_change(|_| panic!("no"));
    widget.step(1.0);
    assert!(catch_unwind(AssertUnwindSafe(|| running.turn())).is_err());
    running.turn();
    assert_eq!(widget.heard.take(), [("change", 7.0)]);
    assert_eq!(running.errors(), [""; 0]);
}

#[test]
fn much_that_is_posted_does_not_bring_the_library_word_before_the_handler() {
    let log: Rc<RefCell<Vec<&str>>> = Rc::default();
    let (handled, posted, heard) = (Rc::clone(&log), Rc::clone(&log), Rc::clone(&log));
    let (running, sender) = start(|ui| {
        ui.window()
            .child(stepper(ui).on_change(move |_| handled.borrow_mut().push("handler")));
        ui.sender(move |text| {
            // Each takes more than all of a turn has.
            let begun = Instant::now();
            while begun.elapsed() <= Duration::from_millis(8) {
                std::hint::spin_loop();
            }
            posted.borrow_mut().push(text);
        })
    });
    let widget = made().remove(0);
    widget.on_heard.replace(Some(Rc::new(move |_| {
        heard.borrow_mut().push("heard");
        Ok(())
    })));
    sender.send("before").unwrap();
    sender.send("before").unwrap();
    widget.step(1.0);
    sender.send("after").unwrap();
    sender.send("after").unwrap();
    running.app.run_turn().unwrap();
    assert_eq!(*log.borrow(), ["before"], "one for each turn");
    running.turn();
    let all = ["before", "before", "handler", "after", "after", "heard"];
    assert_eq!(*log.borrow(), all);
}

#[test]
fn the_library_does_not_learn_of_an_event_once_the_node_has_ended() {
    // Its handler ends the node, or the application, or something does before the library
    // would learn of it.
    for which in 0..3 {
        let (running, stepper) = start(|ui| {
            let new = stepper(ui);
            new.on_change(move |_| match which {
                0 => new.destroy(),
                1 => ui.quit(),
                _ => {}
            });
            ui.window().child(ui.column().child(new));
            new
        });
        let widget = made().pop().unwrap();
        widget.step(1.0);
        running.app.run_turn().unwrap();
        if which == 2 {
            stepper.destroy();
        }
        running.turn();
        assert_eq!(widget.heard.take(), []);
        assert!(widget.is_freed.get());
        assert_eq!(running.errors(), [""; 0]);
    }

    // The instance is there for a while when a function of its own has ended the node.
    let (running, (library, _)) = start(|ui| asking(ui, |node, _| node.host().destroy()));
    library.tell();
    running.turn();
    assert_eq!(library.heard.get(), 1);
    library.tell();
    running.app.run_turn().unwrap();
    library.ask();
    assert_eq!(library.freed_within.get(), None);
    running.turn();
    assert_eq!(library.heard.get(), 1);
    assert_eq!(library.freed_within.get(), Some(false));
}

#[test]
fn the_library_may_be_called_when_it_learns_of_an_event() {
    let ((running, stepper), line) = (
        start(|ui| {
            let new = stepper(ui);
            ui.window().child(new);
            new
        }),
        line!() - 4,
    );
    let widget = made().remove(0);
    let count = Cell::new(0);
    widget.on_heard.replace(Some(Rc::new(move |_| {
        count.set(count.get() + 1);
        match count.get() {
            // It tells of another event within it, and is given a value.
            1 => _ = stepper.step(2.0, 1.0),
            2 => _ = stepper.amount(20),
            _ => return Err(library::Error::State("it has ended".into())),
        }
        Ok(())
    })));
    widget.step(1.0);
    running.turn();
    assert_eq!(widget.heard.take(), [("change", 1.0), ("change", 3.0)]);
    assert_eq!(running.value(stepper), "20");
    assert_eq!(running.errors(), [""; 0]);
    widget.step(1.0);
    running.turn();
    let errors = running.errors.take();
    assert_eq!(errors.len(), 1);
    assert!(
        errors[0]
            .to_string()
            .ends_with("Stepper.change_heard: it has ended")
    );
    assert_eq!(errors[0].location.line(), line);
}

#[test]
fn the_instance_is_freed_when_its_node_ends_whatever_ends_that() {
    // By `destroy`, also in its own handler, with an event that waits.
    let (running, number, _, widget) = following(1.0);
    let calls = Rc::new(Cell::new(0));
    let counted = Rc::clone(&calls);
    number.on_change(move |_| {
        counted.set(counted.get() + 1);
        number.destroy();
    });
    widget.step(1.0);
    widget.step(1.0);
    assert!(!widget.is_freed.get());
    running.turn();
    assert!(widget.is_freed.get());
    assert_eq!(calls.get(), 1);
    assert_eq!(Rc::strong_count(&calls), 1, "the handler is dropped");
    assert_eq!(running.errors(), [""; 0]);
    let line = line!() + 1;
    number.amount(2).on_change(|_| {}).reset().width(1);
    let errors = running.errors();
    assert_eq!(errors.len(), 4, "{errors:?}");
    for error in errors {
        assert!(error.contains(&format!("extension.rs:{line}:")), "{error}");
        assert!(error.contains(": Stepper."), "{error}");
        assert!(error.contains("does not exist"), "{error}");
    }

    // By its window.
    let (running, window) = start(|ui| {
        ui.window().child(ui.label());
        ui.window().child(stepper(ui))
    });
    let widget = made().pop().unwrap();
    window.close();
    running.turn();
    assert!(widget.is_freed.get());

    // By the end of the application.
    let (running, _, state, widget) = following(1.0);
    assert!(!widget.is_freed.get());
    drop(running);
    assert!(widget.is_freed.get());
    assert_eq!(state.get(), 1.0);

    // By an error while the interface is built, also of one that is in no window.
    let error = App::new("dev.nativane.Test").start_headless(|ui| {
        stepper(ui).amount(-1);
        ui.window();
    });
    assert!(matches!(error, Err(RunError::Interface { .. })));
    drop(error);
    assert!(made().iter().all(|widget| widget.is_freed.get()));
}

#[test]
#[rustfmt::skip]
fn an_error_names_the_line_of_the_application() {
    let line = line!() + 5;
    let built = App::new("dev.nativane.Test").start_headless(|ui| {
        let new = stepper(ui);
        ui.window().child(new);
        // The first one is here.
        new.amount(-1);
        new.width(-1);
        new.follow(ui.state(1), |_| {}).amount(-2);
        platform::IS_MISSING.set(true);
        let missing = stepper(ui).amount(-3).on_change(|_| {}).reset().width(-3);
        ui.column().child(missing);
    });
    let Err(RunError::Interface { errors, .. }) = built else {
        panic!("there are errors");
    };
    let told = errors.iter().map(|e| {
        assert!(e.location.file().ends_with("extension.rs"));
        (e.location.line(), format!("{}.{}: {}", e.receiver, e.method, e.source))
    });
    let expected = [
        (line, "Stepper.amount: the amount cannot be -1"),
        (line + 1, "Stepper.width: a length must be a finite number >= 0, not -1"),
        (line + 2, "Stepper.amount: the amount cannot be -2"),
        (line + 4, "Stepper.new: the library was not found"),
    ];
    let expected = expected.map(|(line, text)| (line, text.to_owned()));
    assert_eq!(told.collect::<Vec<_>>(), expected);

    // In a later value of a signal, that of the call which was given the signal.
    platform::IS_MISSING.set(false);
    let (running, (amount, line)) = start(|ui| {
        let amount = ui.state(1);
        ui.window().child(stepper(ui).amount(amount));
        (amount, line!() - 1)
    });
    amount.set(-7);
    running.turn();
    let errors = running.errors.take();
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].location.line(), line);
    assert_eq!((errors[0].receiver, errors[0].method), ("Stepper", "amount"));
}

#[test]
fn an_agent_enters_a_value_and_clicks_a_part() {
    let (running, stepper, state, widget) = following(3.0);
    stepper.on_change(move |now| state.set(now));
    let node = stepper.node_id().unwrap();
    let act = |action| {
        running.app.perform(node, &action).unwrap();
        running.turn();
    };
    act(Action::SetValue("12".into()));
    assert_eq!((widget.amount.get(), state.get()), (12.0, 12.0));
    assert_eq!(running.value(stepper), "12");
    act(Action::ClickPart("more".into()));
    assert_eq!(state.get(), 13.0);
    assert_eq!(running.errors(), [""; 0]);
    act(Action::SetValue("many".into()));
    assert_eq!(state.get(), 13.0);
    assert!(running.errors()[0].ends_with("Stepper.enter: \"many\" is no number"));
}

#[test]
fn a_drawing_goes_to_the_library_with_all_that_is_in_it() {
    let (running, stepper, _, widget) = following(3.0);
    let mut drawing = StepperDrawing::default();
    drawing
        .dot([1.5, -2.0], 3.0, [f64::from(0xff00_00ff_u32), -2.0])
        .panel([1.0, 2.0, 3.0, 4.0], true, Tone::Strong)
        .sign(
            "n\u{e9}",
            &[[5.0, 6.0]],
            "\u{20ac} b",
            &[[7.0, 8.0], [9.0, 10.0]],
            0.5,
        )
        .clear();
    assert_eq!(stepper.draw(&drawing), stepper);
    let shapes = widget.shapes.borrow().clone();
    assert_eq!(
        shapes,
        [
            StepperShape::Dot {
                at: [1.5, -2.0],
                size: 3.0,
                color: [ShapeColor::Rgba(0xff00_00ff), ShapeColor::Role(2)],
            },
            StepperShape::Panel {
                frame: [1.0, 2.0, 3.0, 4.0],
                is_round: true,
                tone: Tone::Strong,
            },
            StepperShape::Sign {
                name: "n\u{e9}".into(),
                line: vec![[5.0, 6.0]],
                text: "\u{20ac} b".into(),
                other: vec![[7.0, 8.0], [9.0, 10.0]],
                width: 0.5,
            },
            StepperShape::Clear,
        ]
    );
    assert_eq!(stepper.count(), 4.0);
    assert_eq!(stepper.find("\u{20ac}"), (3.0, false));
    assert_eq!(stepper.find(" b"), (6.0, true));
    assert_eq!(running.errors(), [""; 0]);

    // What is refused leaves the drawing as it was, and a result that is none is zero.
    drawing.dot([f64::NAN, 0.0], 1.0, [0.0, 0.0]);
    stepper.draw(&drawing);
    assert_eq!(stepper.find(""), (0.0, false));
    assert_eq!(*widget.shapes.borrow(), shapes);
    let errors = running.errors();
    assert!(
        errors[0]
            .ends_with("Stepper.draw: shape 5 of the drawing (`dot`): `at` has the number NaN"),
        "{errors:?}"
    );
    assert!(
        errors[1].ends_with("Stepper.find: nothing is everywhere"),
        "{errors:?}"
    );
}

type Tell = Box<dyn Fn(())>;

/// A library that asks code of the package for something, as that of the canvas asks for a
/// drawing.
#[derive(Default)]
struct Asking {
    ask: RefCell<Option<Tell>>,
    done: RefCell<Option<Tell>>,
    /// How often the application has handled `done`.
    heard: Cell<usize>,
    is_asking: Cell<bool>,
    /// Whether `free` came within that, once it has come.
    freed_within: Cell<Option<bool>>,
}

struct Asks(Rc<Asking>);

impl Asking {
    fn tell(&self) {
        if let Some(done) = &*self.done.borrow() {
            done(());
        }
    }

    fn ask(&self) {
        self.is_asking.set(true);
        if let Some(ask) = &*self.ask.borrow() {
            ask(());
        }
        self.is_asking.set(false);
        assert_eq!(self.freed_within.get(), None, "it is still in its call");
    }
}

impl Drop for Asks {
    fn drop(&mut self) {
        self.0.freed_within.set(Some(self.0.is_asking.get()));
        self.0.done.take();
        // As a library does, which calls nobody any more.
        if !self.0.is_asking.get() {
            self.0.ask.take();
        }
    }
}

/// A node of this library in a Column, which does this with both when it is asked.
fn asking(
    ui: Ui,
    answer: impl Fn(Extension<Asks>, Column) + 'static,
) -> (Rc<Asking>, Extension<Asks>) {
    let library = Rc::new(Asking::default());
    let own = Asks(Rc::clone(&library));
    let node = Extension::new(ui, "Asks", || Ok::<_, String>(own), |_| ());
    let around = ui.column().child(node);
    node.hear(
        "on_ask",
        move |()| answer(node, around),
        |own, tell| {
            own.0.ask.replace(Some(tell));
            Ok::<_, String>(())
        },
    );
    node.heard(
        "on_done",
        |own, tell| {
            own.0.done.replace(Some(tell));
            Ok::<_, String>(())
        },
        "done_heard",
        |own| {
            own.0.heard.set(own.0.heard.get() + 1);
            Ok::<_, String>(())
        },
    );
    ui.window().child(around);
    (library, node)
}

#[test]
fn an_instance_is_never_freed_within_an_internal_event() {
    // Its own code has destroyed the node, or what is around it.
    for with_parent in [false, true] {
        let (running, (library, node)) = start(|ui| {
            asking(ui, move |node, around| match with_parent {
                true => around.destroy(),
                false => node.host().destroy(),
            })
        });
        library.ask();
        assert!(running.app.kind(node.host().node_id().unwrap()).is_err());
        running.turn();
        assert_eq!(library.freed_within.get(), Some(false), "freed soon after");
        assert_eq!(running.errors(), [""; 0]);
    }

    // Also after a panic, which the platform may survive.
    let (running, (library, _)) = start(|ui| {
        asking(ui, |node, _| {
            node.host().destroy();
            panic!("a fault");
        })
    });
    library.ask();
    assert_eq!(library.freed_within.get(), None);
    // It goes on as one in a posted callback does, so with a turn.
    assert!(catch_unwind(AssertUnwindSafe(|| running.turn())).is_err());
    running.turn();
    assert_eq!(library.freed_within.get(), Some(false));

    // Nobody runs a turn any more, so that the end of the application frees it.
    let (running, (library, _)) = start(|ui| asking(ui, |node, _| node.host().destroy()));
    library.ask();
    drop(running);
    assert_eq!(library.freed_within.get(), Some(false));

    // The application has ended within it. The next one on this thread frees it.
    let own: Rc<RefCell<Option<Running>>> = Rc::default();
    let last = Rc::clone(&own);
    let (running, (library, _)) = start(|ui| asking(ui, move |_, _| drop(last.take())));
    own.replace(Some(running));
    library.ask();
    assert!(own.borrow().is_none());
    let (_running, ()) = start(|ui| _ = ui.window().child(stepper(ui)));
    assert_eq!(library.freed_within.get(), Some(false));

    // In a call of the application the library is not done before that has returned.
    let (running, (library, node)) = start(|ui| asking(ui, |node, _| node.host().destroy()));
    node.call("ask", |own| {
        own.0.ask();
        Ok::<_, String>(())
    });
    assert_eq!(library.freed_within.get(), Some(false));
    assert_eq!(running.errors(), [""; 0]);
}

#[test]
fn an_internal_event_does_not_run_after_it_has_ended_its_node() {
    let calls: Rc<Cell<usize>> = Rc::default();
    let called = Rc::clone(&calls);
    let (running, (_, node)) = start(|ui| {
        asking(ui, move |node, _| {
            called.set(called.get() + 1);
            node.host().destroy();
        })
    });
    // The library has not returned from its call when it asks again.
    node.call("ask", |own| {
        own.0.ask();
        own.0.ask();
        Ok::<_, String>(())
    });
    assert_eq!(calls.get(), 1);
    assert_eq!(running.errors(), [""; 0]);
}

#[test]
fn an_event_that_waits_does_not_run_after_an_internal_event_has_ended_its_node() {
    let tell: Rc<RefCell<Option<Tell>>> = Rc::default();
    let log: Rc<Cell<usize>> = Rc::default();
    let (given, heard) = (Rc::clone(&tell), Rc::clone(&log));
    let (running, (library, _)) = start(|ui| {
        let (library, node) = asking(ui, |node, _| node.host().destroy());
        node.on(
            "on_done",
            move |()| heard.set(heard.get() + 1),
            |_, new| {
                given.replace(Some(new));
                Ok::<_, String>(())
            },
        );
        (library, node)
    });
    // It waits for its turn when the code of the package ends the node.
    tell.borrow().as_ref().unwrap()(());
    library.ask();
    running.turn();
    assert_eq!(log.get(), 0);
    assert_eq!(running.errors(), [""; 0]);
}
