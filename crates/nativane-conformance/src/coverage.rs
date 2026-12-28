//! Which entries of the API spec the scenarios cover.
//!
//! Nothing is declared by hand: a property counts when a check has read it at a
//! value that is not the default, an event when its handler has run because of
//! an action, an action when it was performed, and a capability when a scenario
//! that needs it has passed. Each value of an enum other than the default is an
//! entry of its own, for each property, covered when a check has read it.
//!
//! An entry is written `property Label.text`, `event Button.click`,
//! `action Checkbox.toggle`, `value align.center` or `capability screenshot`.

use std::collections::BTreeSet;

use nativane::untyped::{
    Align, AlignSelf, Capability, EnumId, EnumValue, EventKind, Justify, PropertyId, Value,
    ValueType, WidgetKind,
};
use nativane_inspect::protocol::ActionKind;

/// Properties of which the inspection shows nothing but the value that the core
/// has, and why. With any other, a scenario that reads it has to fail if the
/// backend ignores it. A name is that of a property for all kinds, or of one
/// kind, such as `Label.text`. An entry with an effect that a scenario notices
/// fails the test.
const NO_EFFECT: &[(&str, &str)] = &[
    (
        "id",
        "the inspection finds nodes by it, and no platform has a use for it",
    ),
    ("title", "the inspection does not see the title bar"),
    (
        "accessible_description",
        "the inspection does not see what assistive technology is told",
    ),
    (
        "Label.enabled",
        "a Label takes no input, and the inspection does not see how it looks",
    ),
    (
        "Separator.enabled",
        "a Separator takes no input, and the inspection does not see how it looks",
    ),
    (
        "NativeHost.enabled",
        "it shows in what the widget lets the user do, and there is none without \
         the capability native_host",
    ),
    ("placeholder", "it changes no size, and it is no name"),
    (
        "accessible_label",
        "missing_accessible_name goes by the value of the core",
    ),
];

/// Why it cannot be noticed that a backend ignores this property, such as
/// `Window.title`, if it is on the list.
pub fn no_effect(name: &str) -> Option<&'static str> {
    let is_meant = |entry: &str| entry == name || name.split('.').nth(1) == Some(entry);
    let entry = NO_EFFECT.iter().find(|(entry, _)| is_meant(entry));
    entry.map(|(_, reason)| *reason)
}

/// The entries that scenarios cover.
#[derive(Clone, Debug, Default)]
pub struct Coverage(BTreeSet<String>);

impl Coverage {
    pub(crate) fn property(&mut self, kind: &str, property: &str) {
        self.0.insert(format!("property {kind}.{property}"));
    }

    pub(crate) fn value(&mut self, property: PropertyId, value: &str) {
        self.0.insert(format!("value {}.{value}", property.name()));
    }

    pub(crate) fn event(&mut self, kind: &str, event: &str) {
        self.0.insert(format!("event {kind}.{event}"));
    }

    pub(crate) fn action(&mut self, kind: &str, action: ActionKind) {
        let action = action_name(action);
        self.0.insert(format!("action {kind}.{action}"));
    }

    /// A scenario that needs this has passed.
    pub fn capability(&mut self, capability: Capability) {
        self.0.insert(format!("capability {}", capability.name()));
    }

    /// Adds what another scenario covers.
    pub fn add(&mut self, other: &Coverage) {
        self.0.extend(other.0.iter().cloned());
    }

    /// The values of enums, such as `align.center`.
    pub fn values(&self) -> Vec<String> {
        let names = self.0.iter().filter_map(|e| e.strip_prefix("value "));
        names.map(Into::into).collect()
    }

    /// Whether this value, such as `align.center`, is covered.
    pub fn has_value(&self, name: &str) -> bool {
        self.0.contains(&format!("value {name}"))
    }

    /// The properties, such as `Label.text`.
    pub fn properties(&self) -> Vec<String> {
        let names = self.0.iter().filter_map(|e| e.strip_prefix("property "));
        names.map(Into::into).collect()
    }

    /// Whether this property, such as `Label.text`, is covered.
    pub fn has_property(&self, name: &str) -> bool {
        self.0.contains(&format!("property {name}"))
    }
}

/// As the protocol writes it.
pub(crate) fn action_name(action: ActionKind) -> &'static str {
    match action {
        ActionKind::Click => "click",
        ActionKind::SetValue => "set_value",
        ActionKind::Toggle => "toggle",
        ActionKind::Submit => "submit",
        ActionKind::Focus => "focus",
        ActionKind::Close => "close",
        ActionKind::Resize => "resize",
    }
}

/// Everything that has to be covered, and the capabilities that the backend
/// does not have, which nothing can cover.
fn spec(capabilities: &[String]) -> (BTreeSet<String>, BTreeSet<String>) {
    let mut entries = Coverage::default();
    for kind in WidgetKind::ALL {
        let name = kind.name();
        for property in kind.properties() {
            entries.property(name, property.name());
            for value in enum_values(*property) {
                if property.default_value() != Value::Enum(value) {
                    entries.value(*property, value.name());
                }
            }
        }
        for event in kind.events() {
            entries.event(name, event.kind.name());
            for action in actions_for(event.kind, event.property) {
                entries.action(name, *action);
            }
        }
    }
    let has = |capability: Capability| capabilities.iter().any(|name| name == capability.name());
    let mut impossible = Coverage::default();
    for kind in WidgetKind::ALL.iter().filter(|kind| kind.is_focusable()) {
        // A NativeHost takes the focus only with something in it.
        let can = *kind != WidgetKind::NativeHost || has(Capability::NativeHost);
        let list = if can { &mut entries } else { &mut impossible };
        list.action(kind.name(), ActionKind::Focus);
    }
    // No event stands for it, as it changes nothing in the application. Where
    // one window is shown inside something else, that decides its size.
    let can = has(Capability::MultipleWindows);
    let list = if can { &mut entries } else { &mut impossible };
    list.action(WidgetKind::Window.name(), ActionKind::Resize);
    for capability in Capability::ALL {
        let is_there = has(*capability);
        let list = if is_there {
            &mut entries
        } else {
            &mut impossible
        };
        list.capability(*capability);
    }
    (entries.0, impossible.0)
}

/// Every value that a property of an enum can have; none for any other.
pub fn enum_values(property: PropertyId) -> Vec<EnumValue> {
    let ValueType::Enum(id) = property.value_type() else {
        return Vec::new();
    };
    match id {
        EnumId::Align => Align::ALL.iter().copied().map(EnumValue::Align).collect(),
        EnumId::AlignSelf => {
            let values = AlignSelf::ALL.iter().copied();
            values.map(EnumValue::AlignSelf).collect()
        }
        EnumId::Justify => {
            let values = Justify::ALL.iter().copied();
            values.map(EnumValue::Justify).collect()
        }
    }
}

/// What a user does to cause an event. The spec does not list the actions, but
/// each stands for the input behind one of its events. A new event does not
/// compile here until somebody has decided.
fn actions_for(event: EventKind, property: Option<PropertyId>) -> &'static [ActionKind] {
    match event {
        EventKind::Click => &[ActionKind::Click],
        EventKind::Submit => &[ActionKind::Submit],
        EventKind::CloseRequested => &[ActionKind::Close],
        EventKind::Closed => &[],
        EventKind::Change => match property.map(PropertyId::value_type) {
            // A click on the box does the same.
            Some(ValueType::Bool) => &[ActionKind::Toggle, ActionKind::Click],
            _ => &[ActionKind::SetValue],
        },
    }
}

/// Compares what the scenarios have covered with the spec, in both directions,
/// for a backend with these capabilities. Returns one line for each difference.
pub fn differences(covered: &Coverage, capabilities: &[String]) -> Vec<String> {
    let (spec, impossible) = spec(capabilities);
    let missing = spec.difference(&covered.0);
    let missing = missing.map(|e| format!("{e}: no scenario covers it"));
    let is_known = |e: &&String| spec.contains(*e) || impossible.contains(*e);
    let unknown = covered.0.iter().filter(|e| !is_known(e));
    let unknown = unknown.map(|e| format!("{e}: not in the spec"));
    missing.chain(unknown).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> BTreeSet<String> {
        spec(&[]).0
    }

    #[test]
    fn the_spec_says_what_a_kind_can_do() {
        let is_there = |entry: &str| all().contains(entry);
        assert!(is_there("property Window.title") && is_there("property NativeHost.grow"));
        assert!(is_there("event Window.closed") && is_there("action Window.close"));
        assert!(is_there("action Checkbox.toggle") && is_there("action TextInput.set_value"));
        assert!(is_there("action Button.focus") && !is_there("action Label.focus"));
        assert!(is_there("value align.center") && !is_there("value align.start"));
        assert!(!is_there("capability screenshot"));
        assert!(!is_there("action NativeHost.focus"));
        assert!(!is_there("action Window.resize"));
        assert!(
            spec(&["multiple_windows".into()])
                .0
                .contains("action Window.resize")
        );
        assert!(
            spec(&["native_host".into()])
                .0
                .contains("action NativeHost.focus")
        );
        assert!(
            spec(&["screenshot".into()])
                .0
                .contains("capability screenshot")
        );
    }

    #[test]
    fn every_difference_from_the_spec_is_named() {
        let mut covered = Coverage(all());
        assert_eq!(differences(&covered, &[]), [""; 0]);
        // Whoever has the capability says so.
        covered.0.insert("capability screenshot".into());
        assert_eq!(differences(&covered, &[]), [""; 0]);

        covered.0.remove("property Label.text");
        covered.0.insert("event Label.blink".into());
        assert_eq!(
            differences(&covered, &[]),
            [
                "property Label.text: no scenario covers it",
                "event Label.blink: not in the spec",
            ]
        );
    }
}
