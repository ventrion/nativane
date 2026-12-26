//! Which entries of the API spec the scenarios cover.
//!
//! Nothing is declared by hand: a property counts when a check has read it at a
//! value that is not the default, an event when its handler has run because of
//! an action, an action when it was performed, and a capability when a scenario
//! that needs it has passed.
//!
//! An entry is written `property Label.text`, `event Button.click`,
//! `action Checkbox.toggle` or `capability screenshot`.

use std::collections::BTreeSet;

use nativane::untyped::{Capability, EventKind, PropertyId, ValueType, WidgetKind};
use nativane_inspect::protocol::ActionKind;

/// What no scenario covers yet: names after what they belong to. It may only
/// get shorter. An entry that is covered, or that is not in the spec, fails the
/// test, and so does one that is missing here and not covered.
const OWED: &[(&str, &str)] = &[
    (
        "property Button",
        "accessible_description accessible_label align_self enabled grow height id \
         max_height max_width min_height min_width shrink text visible width",
    ),
    (
        "property Checkbox",
        "accessible_description accessible_label align_self enabled grow height \
         max_height max_width min_height min_width shrink visible width",
    ),
    (
        "property Column",
        "accessible_description accessible_label align align_self enabled gap justify \
         max_height max_width min_height min_width padding shrink",
    ),
    (
        "property Label",
        "accessible_description accessible_label align_self enabled grow height \
         max_height max_width min_height min_width shrink visible width wrap",
    ),
    (
        "property NativeHost",
        "accessible_description accessible_label align_self enabled max_height max_width \
         min_height min_width shrink visible",
    ),
    (
        "property Row",
        "accessible_description accessible_label align align_self enabled grow max_height \
         max_width min_height min_width shrink visible",
    ),
    (
        "property TextInput",
        "accessible_description align_self enabled grow height max_height max_width \
         min_height min_width shrink visible width",
    ),
    (
        "property Window",
        "accessible_description accessible_label height width",
    ),
    ("event Button", "click"),
    ("action Button", "click focus"),
    ("action Checkbox", "focus"),
    ("capability", "multiple_windows screenshot"),
];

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
        }
        for event in kind.events() {
            entries.event(name, event.kind.name());
            for action in actions_for(event.kind, event.property) {
                entries.action(name, *action);
            }
        }
        if kind.is_focusable() {
            entries.action(name, ActionKind::Focus);
        }
    }
    let mut impossible = Coverage::default();
    for capability in Capability::ALL {
        let is_there = capabilities.iter().any(|name| name == capability.name());
        let list = if is_there {
            &mut entries
        } else {
            &mut impossible
        };
        list.capability(*capability);
    }
    (entries.0, impossible.0)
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
    compare(&covered.0, capabilities, OWED)
}

fn compare(
    covered: &BTreeSet<String>,
    capabilities: &[String],
    owed: &[(&str, &str)],
) -> Vec<String> {
    let (spec, impossible) = spec(capabilities);
    let owed = owed.iter().flat_map(|(of, names)| {
        let names = names.split_whitespace();
        names.map(move |name| match *of {
            "capability" => format!("capability {name}"),
            _ => format!("{of}.{name}"),
        })
    });
    let owed: BTreeSet<String> = owed.collect();

    let missing = spec
        .iter()
        .filter(|e| !covered.contains(*e) && !owed.contains(*e));
    let missing = missing.map(|e| format!("{e}: no scenario covers it"));
    let paid = owed.intersection(covered);
    let paid = paid.map(|e| format!("{e}: covered now, so take it off the list OWED"));
    let is_known = |e: &&String| spec.contains(*e) || impossible.contains(*e);
    let unknown = covered.union(&owed).filter(|e| !is_known(e));
    let unknown = unknown.map(|e| format!("{e}: not in the spec"));
    missing.chain(paid).chain(unknown).collect()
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
        assert!(!is_there("capability screenshot"));
        assert!(
            spec(&["screenshot".into()])
                .0
                .contains("capability screenshot")
        );
    }

    #[test]
    fn every_difference_from_the_spec_is_named() {
        let mut covered = all();
        assert_eq!(compare(&covered, &[], &[]), [""; 0]);
        // Whoever has the capability says so.
        let owed = [("capability", "screenshot")];
        assert_eq!(compare(&covered, &[], &owed), [""; 0]);

        covered.remove("property Label.text");
        covered.insert("event Label.blink".into());
        let owed = [("event Button", "click"), ("property Label", "color")];
        assert_eq!(
            compare(&covered, &[], &owed),
            [
                "property Label.text: no scenario covers it",
                "event Button.click: covered now, so take it off the list OWED",
                "event Label.blink: not in the spec",
                "property Label.color: not in the spec",
            ]
        );
    }
}
