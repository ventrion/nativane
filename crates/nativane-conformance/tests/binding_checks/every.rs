//! The check of the interface `every`, which follows from the spec alone, and
//! the ways in which the program in Rust can be broken.

use std::collections::BTreeMap;

use nativane::untyped::{Insets, PropertyId, Value, ValueType, WidgetKind};
use nativane_bindgen::Spec;
use nativane_bindgen::samples::{self, Sample, SampleEvent, SampleNode, WINDOW};
use nativane_conformance::Driver;
use nativane_inspect::protocol::{PropertyValue, Refusal};

fn nodes() -> Vec<SampleNode> {
    let spec = Spec::parse(include_str!("../../../../spec/nativane.toml"));
    samples::every(&spec.expect("the spec of the project is valid"))
}

/// The nodes with all that are only in them.
fn with_parts(nodes: &[SampleNode]) -> Vec<&SampleNode> {
    let mut all = Vec::new();
    for node in nodes {
        all.push(node);
        all.extend(with_parts(&node.parts));
    }
    all
}

pub(crate) fn check(ui: &mut Driver) {
    let nodes = nodes();
    for node in with_parts(&nodes) {
        let properties = expected(node);
        ui.expect_node(&node.id, &node.kind, &properties);
    }
    let inside = nodes.iter().filter(|node| !node.is_window);
    let ids = inside.map(|node| node.id.as_str()).chain(["log"]);
    let around = format!("{WINDOW}/column[0]");
    ui.expect_children(&around, &ids.collect::<Vec<_>>());
    for node in with_parts(&nodes) {
        if node.parts.is_empty() {
            continue;
        }
        let mut ids: Vec<_> = node.parts.iter().map(|part| part.id.as_str()).collect();
        // The Menus of the window, and then the column.
        ids.extend((node.id == WINDOW).then_some(""));
        ui.expect_children(&node.id, &ids);
    }

    let is_there = |node: &&SampleNode| !ui.lacks(&node.kind);
    // Of those that are opened, only the last one can be operated.
    let opened = nodes.iter().rev().filter(|node| node.is_opened);
    let others = with_parts(&nodes)
        .into_iter()
        .filter(|node| !node.is_opened);
    for node in opened.chain(others).filter(is_there).collect::<Vec<_>>() {
        node.events.iter().for_each(|event| cause(ui, node, event));
        // It has only shown its texts, and is in front of the others.
        match (node.id.as_str(), node.events.is_empty()) {
            ("message", true) => ui.answer(&node.id, "confirm", &[]),
            ("open_dialog" | "open_dialog_folder" | "save_dialog", true) => ui.close(&node.id, &[]),
            _ => {}
        }
    }
}

/// Does what makes a node report this event, and expects its handler.
fn cause(ui: &mut Driver, node: &SampleNode, event: &SampleEvent) {
    let (id, name) = (node.id.as_str(), event.name.as_str());
    let line = format!("{id}.{name}");
    let payload = event.payload.as_ref().map(|ty| format!("{ty:?}"));
    match (name, payload.as_deref()) {
        ("click", None) => ui.click(id, &[&line]),
        ("submit", None) => ui.submit(id, &[&line]),
        // The program hears it, but gives the host no other value.
        ("set_value", Some("String")) => {
            ui.leave_value(id, "asked é", &[&format!("{line}: asked é")]);
        }
        ("click_part", Some("String")) => {
            let part = samples::PART;
            ui.expect_parts(id, &[(part, "text", 1.0)]);
            ui.click_part(id, part, &[&format!("{line}: {part}")]);
            ui.refuse_part(id, "another", Refusal::Failed);
        }
        // The platform's dialog for files has no button for the inspection.
        ("cancel", None) if node.kind != "Message" => ui.close(id, &[&line]),
        ("confirm" | "reject" | "cancel", None) => ui.answer(id, name, &[&line]),
        ("confirm", Some("String" | "Strings")) => {
            ui.set_value(id, "/chosen é", &[&format!("{line}: /chosen é")]);
        }
        ("close_requested" | "closed", None) => ui.close(id, &[&line]),
        // One of the options, and not the one that the program has set.
        ("change", Some("String")) if expected(node).contains_key("options") => {
            let Some(PropertyValue::Strings(options)) = expected(node).remove("options") else {
                panic!("{id} has no options");
            };
            ui.set_value(id, &options[1], &[&format!("{line}: {}", options[1])]);
        }
        // The first page is shown, as the `value` of the sample names none.
        ("change", Some("String")) if node.kind == "Tabs" => {
            let page = node.parts.last().expect("a page");
            let Some(PropertyValue::String(key)) = expected(page).remove("key") else {
                panic!("{id} has a page without a key");
            };
            ui.set_value(id, &key, &[&format!("{line}: {key}")]);
        }
        ("change", Some("String")) => {
            ui.set_value(id, "typed é", &[&format!("{line}: typed é")]);
        }
        // Named backwards, and reported in the order of the rows.
        ("change", Some("Strings")) => {
            let [first, second] = samples::RECORD_KEYS;
            let line = format!("{line}: {first} {second}");
            ui.select(id, &[second, first], &[&line]);
        }
        ("change", Some("Bool")) => {
            let property = property(&node.kind, "checked");
            let checked = expected(node).get(property.name()) == Some(&PropertyValue::Bool(true));
            ui.toggle(id, &[&format!("{line}: {}", !checked)]);
        }
        ("change", Some("F64")) => {
            // The sample of a slider is below its minimum: the maximum is
            // somewhere else.
            let Some(&PropertyValue::Number(maximum)) = expected(node).get("maximum") else {
                panic!("{id} has no maximum");
            };
            ui.set_number(id, maximum, &[&format!("{line}: {maximum}")]);
        }
        _ => panic!("the suite has no way to cause {name} of a {}", node.kind),
    }
}

fn property(kind: &str, name: &str) -> PropertyId {
    let mut kinds = WidgetKind::ALL.iter();
    let kind = kinds.find(|one| one.name() == kind).expect("a kind");
    let mut properties = kind.properties().iter().copied();
    properties.find(|p| p.name() == name).expect("a property")
}

/// What the inspection says of a node: the values that differ from the default,
/// those that the user edits, and always the button that a Message has at least.
fn expected(node: &SampleNode) -> BTreeMap<String, PropertyValue> {
    let kind = WidgetKind::ALL.iter().find(|k| k.name() == node.kind);
    let events = kind.expect("a kind").events().iter();
    let mut edited: Vec<_> = events.filter_map(|event| event.property).collect();
    if node.kind == "Message" {
        edited.push(PropertyId::Confirm);
    }
    let default = |property: PropertyId| PropertyValue::from(property.default_value());
    let mut expected: BTreeMap<String, PropertyValue> = edited
        .iter()
        .map(|p| (p.name().into(), default(*p)))
        .collect();
    for (name, sample) in &node.sets {
        let property = property(&node.kind, name);
        let value = match sample {
            Sample::Bool(value) => PropertyValue::Bool(*value),
            Sample::Number(value) => PropertyValue::Number(*value),
            Sample::Text(value) => PropertyValue::String(value.clone()),
            Sample::Texts(texts) => PropertyValue::Strings(texts.clone()),
            Sample::Auto => PropertyValue::String("auto".into()),
            Sample::Insets([t, r, b, l]) => {
                Value::Insets(Insets::new(*t, *r, *b, *l).expect("insets")).into()
            }
            Sample::Uniform(all) => Value::Insets(Insets::uniform(*all).expect("insets")).into(),
            Sample::Bytes(bytes) => PropertyValue::Bytes { bytes: bytes.len() },
            // The first in the window, see `samples::REFERRED`.
            Sample::Referred => {
                let kind = property.takes()[0].name().to_lowercase();
                PropertyValue::String(format!("{WINDOW}/column[0]/{kind}[0]"))
            }
            Sample::Enum(_, value) => PropertyValue::String(value.clone()),
        };
        if value == default(property) && !edited.contains(&property) {
            expected.remove(name);
        } else {
            expected.insert(name.clone(), value);
        }
    }
    expected
}

/// Every way to break the program in Rust that the check must notice: each
/// property that shows left unset, confused with the next of its type, insets
/// in the wrong order, another value of an enum, and each handler left out.
pub(crate) fn faults() -> Vec<String> {
    let mut faults = Vec::new();
    for node in with_parts(&nodes()) {
        let id = &node.id;
        let shown: Vec<_> = expected(node)
            .into_iter()
            .map(|(name, value)| (property(&node.kind, &name), value))
            .filter(|(property, value)| *value != property.default_value().into())
            .collect();
        for (index, (one, value)) in shown.iter().enumerate() {
            let name = one.name();
            faults.push(format!("drop {id}.{name}"));
            let later = shown.iter().skip(index + 1);
            let next = later
                .filter(|(two, other)| two.value_type() == one.value_type() && other != value)
                .map(|(two, _)| two.name())
                .next();
            // The core refuses any other text for a shortcut, so nothing would start.
            let is_checked = |name: &str| name == PropertyId::Shortcut.name();
            if let Some(next) = next.filter(|next| !is_checked(next) && !is_checked(name)) {
                faults.push(format!("swap {id}.{name} {next}"));
            }
            match (one.value_type(), value) {
                (ValueType::Insets, PropertyValue::Insets([t, r, b, l]))
                    if [r, b, l] != [t, t, t] =>
                {
                    faults.push(format!("reverse {id}.{name}"));
                }
                (ValueType::Enum(_), _) => faults.push(format!("other {id}.{name}")),
                _ => {}
            }
        }
        let events = node.events.iter();
        faults.extend(events.map(|event| format!("mute {id}.{}", event.name)));
    }
    faults
}
