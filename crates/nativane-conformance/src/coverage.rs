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
    Align, AlignSelf, Capability, EnumId, EnumValue, EventKind, ImageFit, Justify, MenuRole,
    PropertyId, ScrollAxis, SortOrder, TextAlign, TextStyle, Value, ValueType, WidgetKind,
};
use nativane_inspect::protocol::ActionKind;

/// Properties of which the inspection shows nothing but the value that the core
/// has, and why. With any other, a scenario that reads it has to fail if the
/// backend ignores it. A name is that of a property for all kinds, or of one
/// kind, such as `Label.text`. With `without` before it, it is only about a
/// backend that never had the value: that one ignores changes is noticed. An
/// entry with an effect that a scenario notices fails the test.
const NO_EFFECT: &[(&str, &str)] = &[
    (
        "id",
        "the inspection finds nodes by it, and no platform has a use for it",
    ),
    ("title", "the inspection does not see the title bar"),
    (
        "Tab.key",
        "the core finds the page, and the backend is sent the node and not its name",
    ),
    (
        "accessible_description",
        "the inspection does not see what assistive technology is told",
    ),
    (
        "Button.primary",
        "the core finds the button that Enter presses, and the inspection does not see the colour",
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
        "ProgressBar.enabled",
        "a ProgressBar takes no input, and the inspection does not see how it looks",
    ),
    (
        "ProgressBar.value",
        "the inspection does not see how much of the bar is filled",
    ),
    (
        "ProgressBar.maximum",
        "the inspection does not see how much of the bar is filled",
    ),
    (
        "ProgressBar.indeterminate",
        "the inspection does not see the bar move",
    ),
    (
        "Image.enabled",
        "an Image takes no input, and the inspection does not see how it looks",
    ),
    (
        "fit",
        "the inspection does not see where the picture is in its frame",
    ),
    (
        "NativeHost.enabled",
        "it shows in what the widget lets the user do, and there is none without \
         the capability native_host",
    ),
    (
        "text_align",
        "the inspection does not see where a text is in its cell",
    ),
    ("sort", "the inspection does not see the arrow in a header"),
    (
        "TableColumn.text",
        "the inspection does not see the header, and no width depends on it",
    ),
    (
        "Table.selection",
        "the inspection tells of the rows that the core sends, with the selected \
         ones, which the backend gets as places and not as this value",
    ),
    (
        "Table.multiple",
        "the core says what can be selected, and the inspection does not see how \
         the control lets the user select",
    ),
    (
        "shortcut",
        "the inspection presses no keys, so the tests of each platform do",
    ),
    (
        "without Menu.enabled",
        "the core refuses what cannot be operated by itself, and no frame shows it",
    ),
    (
        "without Menu.visible",
        "the core refuses what cannot be operated by itself, and no frame shows it",
    ),
    (
        "without MenuItem.enabled",
        "the core refuses what cannot be operated by itself, and no frame shows it",
    ),
    (
        "without MenuItem.visible",
        "the core refuses what cannot be operated by itself, and no frame shows it",
    ),
    (
        "role",
        "the core does what `quit` means; the text of the platform and the editing are for \
         the tests of each platform",
    ),
    (
        "MenuItem.checked",
        "the inspection does not see a menu, so not the mark either",
    ),
    (
        "MenuItem.text",
        "the inspection does not see a menu, and no size depends on it",
    ),
    (
        "Menu.text",
        "the inspection does not see a menu, and no size depends on it",
    ),
    ("placeholder", "it changes no size, and it is no name"),
    (
        "OpenDialog.visible",
        "the core tells of the dialog, and the inspection does not see that of the platform",
    ),
    (
        "OpenDialog.multiple",
        "the inspection does not see the dialog of the platform",
    ),
    (
        "folder",
        "the inspection does not see the dialog of the platform",
    ),
    (
        "extensions",
        "the inspection does not see the dialog of the platform",
    ),
    (
        "SaveDialog.visible",
        "the core tells of the dialog, and the inspection does not see that of the platform",
    ),
    (
        "file_name",
        "the inspection does not see the dialog of the platform",
    ),
    (
        "TextArea.wrap",
        "it changes no size, and the inspection does not see the lines",
    ),
    (
        "NativeHost.value",
        "it is for the inspection, and the backend is not told of it",
    ),
    (
        "NativeHost.kind_name",
        "it is for the inspection, and the backend is not told of it",
    ),
    (
        "accessible_label",
        "missing_accessible_name goes by the value of the core",
    ),
    (
        "names",
        "the core gives the node the name, and the inspection tells that one",
    ),
];

/// Why it cannot be noticed that a backend ignores this property, such as
/// `Window.title`, if it is on the list. The defect is `without` or `only at first`.
pub fn no_effect(defect: &str, name: &str) -> Option<&'static str> {
    let is_meant = |entry: &str| {
        let of_defect = entry.strip_prefix(defect).and_then(|e| e.strip_prefix(' '));
        entry == name || name.split('.').nth(1) == Some(entry) || of_defect == Some(name)
    };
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
        let name = action_name(action);
        // The same for every kind.
        self.0.insert(match action {
            ActionKind::ScrollTo => format!("action {name}"),
            _ => format!("action {kind}.{name}"),
        });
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
        ActionKind::ScrollTo => "scroll_to",
        ActionKind::Close => "close",
        ActionKind::Resize => "resize",
    }
}

/// Whether a backend does not have this kind yet. The API spec says so, and only
/// while a milestone is built.
pub fn is_unfinished(kind: WidgetKind, backend: &str) -> bool {
    kind.unfinished().contains(&backend)
}

/// Everything that has to be covered, and what nothing can cover on this backend:
/// the capabilities that it does not have, and the kinds that it does not have
/// yet.
fn spec(backend: &str, capabilities: &[String]) -> (BTreeSet<String>, BTreeSet<String>) {
    let has = |capability: Capability| capabilities.iter().any(|name| name == capability.name());
    let is_there = |kind: &&WidgetKind| {
        let needed = match kind {
            WidgetKind::Menu | WidgetKind::MenuItem => Some(Capability::Menus),
            kind if kind.is_file_dialog() => Some(Capability::FileDialogs),
            _ => None,
        };
        !is_unfinished(**kind, backend) && needed.is_none_or(has)
    };
    let mut entries = of_kinds(WidgetKind::ALL.iter().filter(is_there));
    let unfinished = WidgetKind::ALL.iter().filter(|kind| !is_there(kind));
    let mut impossible = of_kinds(unfinished);
    impossible.0.retain(|entry| !entries.0.contains(entry));
    for kind in WidgetKind::ALL.iter().filter(|kind| kind.is_focusable()) {
        // A NativeHost takes the focus only with something in it.
        let can = *kind != WidgetKind::NativeHost || has(Capability::NativeHost);
        let can = can && !is_unfinished(*kind, backend);
        let list = if can { &mut entries } else { &mut impossible };
        list.action(kind.name(), ActionKind::Focus);
    }
    // No event stands for it, as it changes nothing in the application. Where
    // one window is shown inside something else, that decides its size.
    let can = has(Capability::MultipleWindows);
    let list = if can { &mut entries } else { &mut impossible };
    list.action(WidgetKind::Window.name(), ActionKind::Resize);
    let can = can && !is_unfinished(WidgetKind::Dialog, backend);
    let list = if can { &mut entries } else { &mut impossible };
    list.action(WidgetKind::Dialog.name(), ActionKind::Resize);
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

/// What these kinds have, apart from the focus and the capabilities.
fn of_kinds<'a>(kinds: impl Iterator<Item = &'a WidgetKind>) -> Coverage {
    let mut entries = Coverage::default();
    for &kind in kinds {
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
            for action in actions_for(kind, event.kind, event.property) {
                entries.action(name, *action);
            }
        }
        if kind == WidgetKind::ScrollView {
            entries.action(name, ActionKind::ScrollTo);
        }
    }
    entries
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
        EnumId::ScrollAxis => {
            let values = ScrollAxis::ALL.iter().copied();
            values.map(EnumValue::ScrollAxis).collect()
        }
        EnumId::TextAlign => {
            let values = TextAlign::ALL.iter().copied();
            values.map(EnumValue::TextAlign).collect()
        }
        EnumId::TextStyle => {
            let values = TextStyle::ALL.iter().copied();
            values.map(EnumValue::TextStyle).collect()
        }
        EnumId::ImageFit => ImageFit::ALL
            .iter()
            .map(|value| EnumValue::ImageFit(*value))
            .collect(),
        EnumId::MenuRole => MenuRole::ALL
            .iter()
            .map(|value| EnumValue::MenuRole(*value))
            .collect(),
        EnumId::SortOrder => {
            let values = SortOrder::ALL.iter().copied();
            values.map(EnumValue::SortOrder).collect()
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
fn actions_for(
    kind: WidgetKind,
    event: EventKind,
    property: Option<PropertyId>,
) -> &'static [ActionKind] {
    match event {
        EventKind::Confirm if kind.is_file_dialog() => &[ActionKind::SetValue],
        EventKind::Cancel if kind.is_file_dialog() => &[ActionKind::Close],
        EventKind::Click => &[ActionKind::Click],
        EventKind::SetValue => &[ActionKind::SetValue],
        EventKind::ClickPart => &[ActionKind::Click],
        EventKind::Submit => &[ActionKind::Submit],
        EventKind::CloseRequested => &[ActionKind::Close],
        EventKind::Closed => &[],
        EventKind::Confirm | EventKind::Reject | EventKind::Cancel => &[ActionKind::Click],
        EventKind::Change => match property.map(PropertyId::value_type) {
            // A click on the box does the same.
            Some(ValueType::Bool) => &[ActionKind::Toggle, ActionKind::Click],
            _ => &[ActionKind::SetValue],
        },
    }
}

/// Compares what the scenarios have covered with the spec, in both directions,
/// for this backend, which has these capabilities. Returns one line for each
/// difference.
pub fn differences(covered: &Coverage, backend: &str, capabilities: &[String]) -> Vec<String> {
    let (spec, impossible) = spec(backend, capabilities);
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
        spec("headless", &[]).0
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
            spec("headless", &["multiple_windows".into()])
                .0
                .contains("action Window.resize")
        );
        assert!(
            spec("headless", &["native_host".into()])
                .0
                .contains("action NativeHost.focus")
        );
        assert!(
            spec("headless", &["screenshot".into()])
                .0
                .contains("capability screenshot")
        );
    }

    #[test]
    fn a_kind_that_is_not_finished_need_not_be_covered() {
        for kind in WidgetKind::ALL {
            for backend in kind.unfinished() {
                let entry = format!("property {}.id", kind.name());
                let (needed, impossible) = spec(backend, &[]);
                assert!(!needed.contains(&entry) && impossible.contains(&entry));
            }
        }
    }

    #[test]
    fn every_difference_from_the_spec_is_named() {
        let mut covered = Coverage(all());
        assert_eq!(differences(&covered, "headless", &[]), [""; 0]);
        // Whoever has the capability says so.
        covered.0.insert("capability screenshot".into());
        assert_eq!(differences(&covered, "headless", &[]), [""; 0]);

        covered.0.remove("property Label.text");
        covered.0.insert("event Label.blink".into());
        assert_eq!(
            differences(&covered, "headless", &[]),
            [
                "property Label.text: no scenario covers it",
                "event Label.blink: not in the spec",
            ]
        );
    }
}
