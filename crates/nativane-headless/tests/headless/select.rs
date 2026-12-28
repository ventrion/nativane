//! What the core does with the options and the value of the kinds that have
//! them: a Select and a RadioGroup.

use std::cell::RefCell;
use std::rc::Rc;

use nativane_core::{
    Action, ActionError, EventKind, NodeId, Op, PropertyId, Strings, Value, WidgetKind,
};

use crate::support::Ui;

const KINDS: [WidgetKind; 2] = [WidgetKind::Select, WidgetKind::RadioGroup];

fn list(texts: &[&str]) -> Value {
    texts.iter().copied().collect::<Strings>().into()
}

fn choose(ui: &Ui, node: NodeId, text: &str) -> Result<(), ActionError> {
    let done = ui.app.perform(node, &Action::SetValue(text.into()));
    ui.run();
    done
}

fn select(ui: &Ui, kind: WidgetKind, options: &[&str], value: &str) -> NodeId {
    let window = ui.window(300.0, 100.0);
    let column = ui.add(window, WidgetKind::Column, &[]);
    let set = [
        (PropertyId::Options, list(options)),
        (PropertyId::Value, value.into()),
    ];
    let select = ui.add(column, kind, &set);
    ui.run();
    select
}

#[test]
fn only_an_option_can_be_chosen() {
    for kind in KINDS {
        let ui = Ui::new();
        let select = select(&ui, kind, &["A4", "Letter"], "A5");
        let changes = Rc::new(RefCell::new(Vec::new()));
        let seen = Rc::clone(&changes);
        let handler =
            move |event: &nativane_core::Event| seen.borrow_mut().push(event.value.clone());
        ui.app
            .set_handler(select, EventKind::Change, handler)
            .unwrap();

        for text in ["", "A5", "a4"] {
            let refused = choose(&ui, select, text);
            assert!(matches!(refused, Err(ActionError::Failed(_))), "{text:?}");
        }
        let value = || ui.app.property(select, PropertyId::Value).unwrap();
        assert_eq!(value(), "A5".into());
        choose(&ui, select, "Letter").unwrap();
        choose(&ui, select, "Letter").unwrap();
        assert_eq!(*changes.borrow(), [Some("Letter".into())]);

        // The value stays without its option, and nobody hears of it.
        ui.set(select, PropertyId::Options, list(&["A4"]));
        ui.run();
        assert_eq!(value(), "Letter".into());
        assert_eq!(changes.borrow().len(), 1);
    }
}

/// The lines of an option become one before it is compared with a value.
#[test]
fn an_option_is_one_line() {
    for kind in KINDS {
        let ui = Ui::new();
        let select = select(&ui, kind, &["A\n4", "Let\r\nter"], "Letter");
        let options = ui.app.property(select, PropertyId::Options).unwrap();
        assert_eq!(options, list(&["A4", "Letter"]));
        choose(&ui, select, "A4").unwrap();
    }
}

#[test]
fn equal_options_are_not_sent_again() {
    for kind in KINDS {
        let ui = Ui::new();
        let options: Vec<_> = (0..5000).map(|n| format!("Option {n}")).collect();
        let options: Vec<_> = options.iter().map(String::as_str).collect();
        let select = select(&ui, kind, &options, "Option 7");
        ui.tap.batches.borrow_mut().clear();
        ui.tap.measured.borrow_mut().clear();
        ui.set(select, PropertyId::Options, list(&options));
        ui.run();
        assert!(ui.tap.batches.borrow().is_empty());
        assert!(ui.tap.measured.borrow().is_empty());
        // One more is a change, and the size may be another.
        ui.set(select, PropertyId::Options, list(&options[1..]));
        ui.run();
        let batches = ui.tap.batches.borrow();
        let ops = batches.iter().flatten();
        let set = ops.filter(|op| matches!(op, Op::Set { .. })).count();
        assert_eq!(set, 1);
        assert!(ui.tap.measured.borrow().contains(&select));
    }
}

/// What the application or an action sets is made one line, as the options are.
#[test]
fn a_value_with_a_line_break_is_the_option_without_it() {
    for kind in KINDS {
        let ui = Ui::new();
        let select = select(&ui, kind, &["A4", "Letter"], "Let\nter");
        let shown = || {
            let control = ui.headless.control(select).unwrap();
            control.value(PropertyId::Value).cloned()
        };
        assert_eq!(shown(), Some("Letter".into()));
        choose(&ui, select, "A\r\n4").unwrap();
        assert_eq!(shown(), Some("A4".into()));
        let value = ui.app.property(select, PropertyId::Value).unwrap();
        assert_eq!(value, "A4".into());
    }
}

/// The user chooses, and before the core has heard of it the application sends
/// other options and another value. The choice is what the control looks up in
/// these, whether they have it or not.
#[test]
fn a_choice_counts_before_the_core_has_handled_it() {
    for kind in KINDS {
        let lists: [&[&str]; 2] = [&["Letter", "A4", "A5"], &["Letter", "A5"]];
        for options in lists {
            let ui = Ui::new();
            let select = select(&ui, kind, &["A4", "Letter"], "Letter");
            let other = ui.window(100.0, 100.0);
            let button = ui.add(other, WidgetKind::Button, &[]);
            ui.run();
            // Handled before the choice, as it comes before it.
            let weak = ui.app.downgrade();
            let change = move |_: &nativane_core::Event| {
                let app = weak.upgrade().unwrap();
                app.set(select, PropertyId::Options, list(options)).unwrap();
                app.set(select, PropertyId::Value, "A5").unwrap();
            };
            ui.app
                .set_handler(button, EventKind::Click, change)
                .unwrap();
            ui.tap.batches.borrow_mut().clear();
            ui.app.perform(button, &Action::Click).unwrap();
            ui.app
                .perform(select, &Action::SetValue("A4".into()))
                .unwrap();
            ui.run();

            let batches = ui.tap.batches.borrow();
            let set = batches.iter().flatten().filter_map(|op| match op {
                Op::Set { property, .. } => Some(*property),
                _ => None,
            });
            assert_eq!(set.collect::<Vec<_>>(), [PropertyId::Options]);
            let control = ui.headless.control(select).unwrap();
            assert_eq!(control.value(PropertyId::Value), Some(&"A4".into()));
            let value = ui.app.property(select, PropertyId::Value).unwrap();
            assert_eq!(value, "A4".into());
        }
    }
}
