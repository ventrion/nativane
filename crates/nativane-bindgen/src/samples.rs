//! The interface `every` of the suite for bindings: what each binding sets, and
//! what the driver then expects to find. See section 9 of the architecture
//! document.
//!
//! The generator of a binding writes its program from [`every`], and the driver
//! derives its expectations from the same list, so that both agree. A new kind,
//! property, event or enum value is in the list without another line here.
//!
//! The values are chosen so that a binding that confuses two methods is
//! noticed: no two properties of one type have the same value, and none has its
//! default.

use crate::{Default, Kind, Property, Spec, Type};

/// The id of the window that holds every node which is not a window.
pub const WINDOW: &str = "window";

/// The id of the window over which others are opened, so that they are not in front
/// of the rest.
pub const OWNER: &str = "owner";

/// The id of the node that each property refers to whose value is a node. A program keeps it
/// in a variable of this name, before it makes any that refers to it.
pub const REFERRED: &str = "referred";

/// Properties that are each set on a node of its own: those whose value that differs from
/// the default hides a node or keeps the user from it, and one whose value is the same as
/// that of another property of the kind, so that nobody would notice if a method set the other.
const ALONE: &[&str] = &["visible", "enabled", "folder"];

/// The event after which its node is gone.
const CLOSED: &str = "closed";

/// Whether a node of the kind is gone after the event, which so is on one of its own: a
/// Message has only such.
fn ends(kind: &Kind, event: &SampleEvent) -> bool {
    event.name == CLOSED || kind.owned && !kind.is_closable()
}

fn is_window(kind: &Kind) -> bool {
    !kind.groups.iter().any(|group| group == "item")
}

/// A value that a program gives to a property, in the form that its language
/// takes it.
#[derive(Clone, Debug, PartialEq)]
pub enum Sample {
    /// A truth value.
    Bool(bool),
    /// A number, for an `f64`, or for a `length` in pixels.
    Number(f64),
    /// A text.
    Text(String),
    /// The length `auto`.
    Auto,
    /// Insets as four numbers: top, right, bottom, left.
    Insets([f64; 4]),
    /// A list of texts.
    Texts(Vec<String>),
    /// Bytes, which are no picture.
    Bytes(Vec<u8>),
    /// Insets given as one number, for all four sides.
    Uniform(f64),
    /// The node [`REFERRED`].
    Referred,
    /// A value of an enum: its name in the spec, and that of the value.
    Enum(String, String),
}

/// One node of the interface.
#[derive(Clone, Debug, PartialEq)]
pub struct SampleNode {
    /// Unique in the interface, and the value of the property `id`.
    pub id: String,
    /// The name of its kind, in PascalCase.
    pub kind: String,
    /// Whether it is a window, and so not put into another node.
    pub is_window: bool,
    /// Whether it is opened over the window [`OWNER`], after everything else.
    pub is_opened: bool,
    /// The calls of property methods, in their order, apart from that of `id`.
    /// A property may be set twice: the second value is the one that stays.
    pub sets: Vec<(String, Sample)>,
    /// The events that get a handler.
    pub events: Vec<SampleEvent>,
    /// The nodes of the kinds that can only be in this one, such as the columns of a
    /// Table, to be put into it in their order.
    pub parts: Vec<SampleNode>,
}

/// The keys of the records of a Table or a List, which are also the texts of their rows.
pub const RECORD_KEYS: [&str; 2] = ["a", "b"];

/// The name of the part of a NativeHost.
pub const PART: &str = "part é🙂";

impl SampleNode {
    /// The number of columns of a Table that needs records: a program gives it those
    /// of [`RECORD_KEYS`], each in a row that has its key in every column.
    pub fn columns_of_records(&self) -> Option<usize> {
        (self.kind == "Table" && !self.parts.is_empty()).then_some(self.parts.len())
    }

    /// Whether it is a List, which needs records: a program gives it those of
    /// [`RECORD_KEYS`], each in a row that is a Label with its key.
    pub fn has_rows_of_records(&self) -> bool {
        self.kind == "List"
    }

    /// Whether it is the NativeHost with handlers, whose program tells one part: [`PART`], with the text
    /// "text" and a frame with the numbers 1, 2, 3 and 4.
    pub fn has_a_part(&self) -> bool {
        self.kind == "NativeHost" && !self.events.is_empty()
    }
}

/// An event with a handler, which writes `<id>.<event>` to the log, or
/// `<id>.<event>: <payload>` with `true` or `false` for a truth value and a
/// text as it is.
#[derive(Clone, Debug, PartialEq)]
pub struct SampleEvent {
    /// The name in the spec.
    pub name: String,
    /// The type of the payload, if it has one.
    pub payload: Option<Type>,
}

/// The nodes of the interface, in the order in which they are made. The first
/// is the window [`WINDOW`]. Its child is a column without an id, whose
/// children are the other nodes that are no windows, in their order, and after
/// them the log. Those that are opened over [`OWNER`] come last. The nodes of a kind
/// that can only be in another one, such as TableColumn, are not in this list but
/// among the [`parts`](SampleNode::parts) of the main node of that one.
pub fn every(spec: &Spec) -> Vec<SampleNode> {
    let mut nodes = Vec::new();
    for kind in &spec.kinds {
        nodes.push(main_node(spec, kind));
    }
    nodes.sort_by_key(|node| node.id != WINDOW);
    for kind in &spec.kinds {
        for property in properties(spec, kind) {
            if ALONE.contains(&property.name.as_str()) {
                let id = format!("{}_{}", crate::rust::snake(&kind.name), property.name);
                let set = (property.name.clone(), sample(spec, kind, property));
                nodes.push(node(id, kind, vec![set], Vec::new()));
            }
        }
        for event in events(kind).into_iter().filter(|event| ends(kind, event)) {
            let id = format!("{}_{}", crate::rust::snake(&kind.name), event.name);
            // The button of a Message is there only with a text.
            let button = properties(spec, kind).filter(|p| p.name == event.name);
            let sets = button.map(|p| (p.name.clone(), sample(spec, kind, p)));
            nodes.push(node(id, kind, sets.collect(), vec![event]));
        }
    }
    values_of_enums(spec, &mut nodes);
    other_forms(spec, &mut nodes);
    put_parts_in(spec, &mut nodes);
    let referred = spec.properties.iter().find_map(|p| p.kinds.first());
    if let Some(kind) = referred.and_then(|name| spec.kinds.iter().find(|k| k.name == *name)) {
        // The first in the window.
        nodes.insert(1, node(REFERRED.into(), kind, Vec::new(), Vec::new()));
    }
    if let Some(owner) = spec
        .kinds
        .iter()
        .find(|kind| is_window(kind) && !kind.owned)
    {
        nodes.push(node(OWNER.into(), owner, Vec::new(), Vec::new()));
    }
    nodes.sort_by_key(|node| node.is_opened);
    nodes
}

/// The node of a kind that has all but the blocking properties, and the events.
fn main_node(spec: &Spec, kind: &Kind) -> SampleNode {
    let sets = properties(spec, kind)
        .filter(|p| p.name != "id" && !ALONE.contains(&p.name.as_str()))
        .map(|p| (p.name.clone(), sample(spec, kind, p)))
        .collect();
    let is_apart = |event: &SampleEvent| ends(kind, event);
    let events = events(kind).into_iter().filter(|event| !is_apart(event));
    node(crate::rust::snake(&kind.name), kind, sets, events.collect())
}

/// Moves the nodes of each kind that can only be in certain others into the main node
/// of the first of these. The last kinds go first, as they are in those before them.
fn put_parts_in(spec: &Spec, nodes: &mut Vec<SampleNode>) {
    for kind in spec.kinds.iter().rev() {
        let Some(around) = kind.only_in.first() else {
            continue;
        };
        let id = crate::rust::snake(around);
        let (parts, mut others): (Vec<_>, Vec<_>) = std::mem::take(nodes)
            .into_iter()
            .partition(|node| node.kind == kind.name);
        if let Some(around) = others.iter_mut().find(|node| node.id == id) {
            around.parts.extend(parts);
        }
        *nodes = others;
    }
}

/// A node for each value of each enum, of the first kind that has a property of
/// it. The default is set after another value, so that a binding that ignores
/// it is noticed.
fn values_of_enums(spec: &Spec, nodes: &mut Vec<SampleNode>) {
    for property in &spec.properties {
        let Type::Enum(name) = &property.ty else {
            continue;
        };
        let values = spec.enums.iter().find(|e| e.name == *name);
        let Some((kind, values)) = first_kind_with(spec, &property.key).zip(values) else {
            continue;
        };
        let value = |value: &str| {
            let sample = Sample::Enum(name.clone(), value.into());
            (property.name.clone(), sample)
        };
        for one in &values.values {
            let mut sets = vec![value(&one.name)];
            let is_default = property.default == Default::Enum(one.name.clone());
            if let Some(other) = values.values.iter().find(|v| v.name != one.name)
                && is_default
            {
                sets.insert(0, value(&other.name));
            }
            let id = format!("{}_{}", property.name, one.name);
            nodes.push(node(id, kind, sets, Vec::new()));
        }
    }
}

/// A second page of Tabs, and the other ways to write a value: `auto` for a length, which is set after a
/// number, and one number for insets.
fn other_forms(spec: &Spec, nodes: &mut Vec<SampleNode>) {
    let is_item = |kind: &&Kind| !is_window(kind);
    let has = |kind: &&Kind, ty: &Type| properties(spec, kind).any(|p| p.ty == *ty);
    if let Some(kind) = spec
        .kinds
        .iter()
        .filter(is_item)
        .find(|k| has(k, &Type::Length))
    {
        let sets = properties(spec, kind)
            .filter(|p| p.ty == Type::Length)
            .flat_map(|p| {
                let number = (p.name.clone(), sample(spec, kind, p));
                [number, (p.name.clone(), Sample::Auto)]
            })
            .collect();
        nodes.push(node("length_auto".into(), kind, sets, Vec::new()));
    }
    // Another page of Tabs, for the user to choose.
    if let Some(kind) = first_kind_with(spec, "key") {
        let sets = vec![("key".into(), Sample::Text("other \u{e9}".into()))];
        let id = format!("{}_other", crate::rust::snake(&kind.name));
        nodes.push(node(id, kind, sets, Vec::new()));
    }
    if let Some(kind) = spec
        .kinds
        .iter()
        .filter(is_item)
        .find(|k| has(k, &Type::Insets))
    {
        let sets = properties(spec, kind)
            .filter(|p| p.ty == Type::Insets)
            .map(|p| (p.name.clone(), Sample::Uniform(number(spec, p))))
            .collect();
        nodes.push(node("insets_uniform".into(), kind, sets, Vec::new()));
    }
}

fn node(
    id: String,
    kind: &Kind,
    sets: Vec<(String, Sample)>,
    events: Vec<SampleEvent>,
) -> SampleNode {
    SampleNode {
        id,
        kind: kind.name.clone(),
        is_window: is_window(kind),
        is_opened: kind.owned,
        sets,
        events,
        parts: Vec::new(),
    }
}

fn properties<'a>(spec: &'a Spec, kind: &'a Kind) -> impl Iterator<Item = &'a Property> {
    spec.properties_of(kind)
}

fn first_kind_with<'a>(spec: &'a Spec, property: &str) -> Option<&'a Kind> {
    let mut kinds = spec.kinds.iter();
    kinds.find(|kind| spec.kind_properties(kind).any(|name| name == property))
}

fn events(kind: &Kind) -> Vec<SampleEvent> {
    let events = kind.events.iter().map(|event| SampleEvent {
        name: event.name.clone(),
        payload: event.payload.as_ref().map(|p| p.ty.clone()),
    });
    events.collect()
}

/// A number of its own for each property, above any default and minimum.
fn number(spec: &Spec, property: &Property) -> f64 {
    let index = spec.properties.iter().position(|p| p.key == property.key);
    let index = u32::try_from(index.unwrap_or_default()).unwrap_or_default();
    let base = match property.ty {
        // Large enough to click on.
        Type::Length => 100.0,
        _ => 2.0,
    };
    base + f64::from(index) + property.min.unwrap_or_default().max(0.0)
}

/// The literals of a list, with commas between them.
pub(crate) fn list(texts: &[String], literal: fn(&str) -> String) -> String {
    let texts: Vec<_> = texts.iter().map(|text| literal(text)).collect();
    texts.join(", ")
}

fn text(name: &str, kind: &Kind) -> String {
    format!("{name} of {} é🙂", kind.name)
}

/// The value that the method of a property gets, which is not the default.
fn sample(spec: &Spec, kind: &Kind, property: &Property) -> Sample {
    match &property.ty {
        Type::Bool => Sample::Bool(property.default != Default::Bool(true)),
        Type::F64 | Type::Length => Sample::Number(number(spec, property)),
        Type::String if property.is_shortcut => Sample::Text("Ctrl+Shift+S".into()),
        // With characters of two and four bytes.
        Type::String => Sample::Text(text(&property.name, kind)),
        Type::Insets => {
            let first = number(spec, property);
            Sample::Insets([first, first + 1.0, first + 2.0, first + 3.0])
        }
        // No other text is one.
        Type::Strings if property.name == "extensions" => {
            Sample::Texts(["txt", "md"].map(String::from).to_vec())
        }
        // The first is what a user can choose: the sample of `value`.
        Type::Strings => {
            let texts = ["value", property.name.as_str(), "last"];
            Sample::Texts(texts.map(|name| text(name, kind)).to_vec())
        }
        Type::Bytes => Sample::Bytes(vec![137, 0, 255]),
        Type::Node => Sample::Referred,
        Type::Enum(name) => {
            let values = spec.enums.iter().find(|e| e.name == *name);
            let mut values = values.into_iter().flat_map(|e| &e.values);
            let other = values.find(|v| property.default != Default::Enum(v.name.clone()));
            let other = other.map_or_else(std::string::String::new, |v| v.name.clone());
            Sample::Enum(name.clone(), other)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    fn spec() -> Spec {
        let text = include_str!("../../../spec/nativane.toml");
        Spec::parse(text).expect("the spec of the project is valid")
    }

    #[test]
    fn every_property_and_event_of_every_kind_is_used() {
        let spec = spec();
        let nodes = every(&spec);
        let mut with_parts: Vec<&SampleNode> = nodes.iter().collect();
        let mut next = 0;
        while let Some(node) = with_parts.get(next).copied() {
            with_parts.extend(&node.parts);
            next += 1;
        }
        let all = || with_parts.iter().copied();
        for kind in &spec.kinds {
            let of_kind = || all().filter(|n| n.kind == kind.name);
            for property in properties(&spec, kind).filter(|p| p.name != "id") {
                let is_set = of_kind().any(|n| n.sets.iter().any(|s| s.0 == property.name));
                assert!(is_set, "{}.{}", kind.name, property.name);
            }
            for event in &kind.events {
                let is_handled = of_kind().any(|n| n.events.iter().any(|e| e.name == event.name));
                assert!(is_handled, "{}.{}", kind.name, event.name);
            }
        }
        assert!(nodes.first().is_some_and(|n| n.id == WINDOW));
        let ids: BTreeSet<_> = all().map(|n| &n.id).collect();
        assert_eq!(ids.len(), all().count(), "the ids are unique");
    }

    #[test]
    fn a_method_that_is_confused_with_another_changes_the_tree() {
        let spec = spec();
        for kind in &spec.kinds {
            let samples: Vec<_> = properties(&spec, kind)
                .filter(|p| !ALONE.contains(&p.name.as_str()))
                .map(|p| (p, sample(&spec, kind, p)))
                .collect();
            for (index, (property, value)) in samples.iter().enumerate() {
                let is_default = match (&property.default, value) {
                    (Default::Bool(a), Sample::Bool(b)) => a == b,
                    (Default::F64(a), Sample::Number(b)) => a == b,
                    (Default::String(a), Sample::Text(b)) => a == b,
                    (Default::Length(a), Sample::Number(b)) => *a == Some(*b),
                    (Default::Insets(a), Sample::Insets(b)) => a == b,
                    (Default::Enum(a), Sample::Enum(_, b)) => a == b,
                    _ => false,
                };
                assert!(!is_default, "{} has its default", property.name);
                for (other, its_value) in &samples[index + 1..] {
                    assert!(
                        value != its_value,
                        "{}.{} and {} have the same value",
                        kind.name,
                        property.name,
                        other.name
                    );
                }
            }
        }
    }
}
