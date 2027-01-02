//! Reading and validating the TOML form of the spec.

use std::collections::HashSet;

use serde::Deserialize;
use toml::Value;

use crate::rust_binding::{self, NOT_USED};
use crate::{
    AbiVersion, BACKENDS, Capability, Children, Default, Enum, EnumValue, Event, Group, Kind,
    KindEvent, Payload, Property, Spec, SpecError, Type,
};
use crate::{cpp, csharp, go, python, typescript};

/// Enum names that would collide with another type of `nativane-core` (a test
/// compares this list with the crate's exports) or with a standard name the
/// generated code uses.
const RESERVED: &[&str] = &[
    "Action",
    "ActionError",
    "Answer",
    "Application",
    "ApplicationGone",
    "Around",
    "Backend",
    "BackendError",
    "BackendInfo",
    "Capability",
    "CaptureError",
    "Children",
    "CopyRequest",
    "EffectId",
    "EnumId",
    "EnumValue",
    "Event",
    "EventKind",
    "EventSignature",
    "Files",
    "From",
    "Image",
    "InputError",
    "InputEvent",
    "InputSink",
    "Insets",
    "Strings",
    "Bytes",
    "ImageFile",
    "ImageFileError",
    "DecodedFile",
    "FileShown",
    "FilesShown",
    "Part",
    "Parts",
    "Pictures",
    "ShownFile",
    "Shortcut",
    "InvalidShortcut",
    "Key",
    "HostInput",
    "HostKey",
    "InputRequest",
    "InputStep",
    "Inputting",
    "InvalidKey",
    "KeyPress",
    "Modifiers",
    "Place",
    "PointerButton",
    "InvalidValue",
    "LayoutMode",
    "Length",
    "MeasureRequest",
    "Moment",
    "NodeId",
    "None",
    "Observed",
    "Op",
    "Option",
    "OutsideLimits",
    "PasteRequest",
    "Poster",
    "ListRows",
    "RecordSource",
    "Row",
    "RowSource",
    "TableRows",
    "PropertyId",
    "Rect",
    "RootSizes",
    "Scale",
    "Self",
    "SignalId",
    "Size",
    "SliderMove",
    "Some",
    "String",
    "TabOrder",
    "TurnError",
    "UsageError",
    "Value",
    "ValueType",
    "Vec",
    "View",
    "WeakApplication",
    "WidgetKind",
];

/// Refuses the name if there is something else that a valid one must be.
pub(crate) fn check_name(entry: &str, expected: Option<&'static str>) -> Result<(), SpecError> {
    match expected {
        Some(expected) => Err(SpecError::InvalidName {
            entry: entry.to_owned(),
            expected,
        }),
        None => Ok(()),
    }
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawContextMenu {
    #[serde(default)]
    unfinished: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSpec {
    #[serde(default)]
    abi: AbiVersion,
    #[serde(default)]
    context_menu: RawContextMenu,
    #[serde(default, rename = "capability")]
    capabilities: Vec<RawCoded>,
    #[serde(default, rename = "enum")]
    enums: Vec<RawEnum>,
    #[serde(default, rename = "property")]
    properties: Vec<RawProperty>,
    #[serde(default, rename = "group")]
    groups: Vec<RawGroup>,
    #[serde(default, rename = "event")]
    events: Vec<RawNamed>,
    #[serde(default, rename = "kind")]
    kinds: Vec<RawKind>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawNamed {
    name: String,
    doc: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawCoded {
    name: String,
    code: i32,
    doc: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawEnum {
    name: String,
    doc: String,
    values: Vec<RawCoded>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawProperty {
    pub(crate) name: String,
    pub(crate) spelled: Option<String>,
    doc: String,
    #[serde(rename = "type")]
    ty: String,
    default: Value,
    min: Option<Value>,
    #[serde(default)]
    distinct: bool,
    #[serde(default)]
    affects_size: bool,
    #[serde(default)]
    keeps: bool,
    #[serde(default)]
    kinds: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawGroup {
    name: String,
    doc: String,
    properties: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawKind {
    name: String,
    doc: String,
    children: Children,
    #[serde(default)]
    only_in: Vec<String>,
    #[serde(default)]
    takes: Vec<String>,
    #[serde(default)]
    focusable: bool,
    #[serde(default)]
    owned: bool,
    #[serde(default)]
    unfinished: Vec<String>,
    #[serde(default)]
    groups: Vec<String>,
    #[serde(default)]
    properties: Vec<String>,
    #[serde(default)]
    events: Vec<RawKindEvent>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawKindEvent {
    name: String,
    payload: Option<RawPayload>,
    property: Option<String>,
    #[serde(default)]
    heard: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPayload {
    name: String,
    doc: String,
    #[serde(rename = "type")]
    ty: String,
}

impl Spec {
    /// Parses and validates the TOML text of a spec.
    pub fn parse(text: &str) -> Result<Spec, SpecError> {
        let raw: RawSpec = toml::from_str(text)?;

        let mut codes = HashSet::new();
        let mut names = Names::new("capability", Case::Snake);
        let capabilities = raw
            .capabilities
            .into_iter()
            .map(|c| {
                let entry = names.add(&c.name, &c.doc)?;
                check_code(entry, c.code, &mut codes)?;
                Ok(Capability {
                    name: c.name,
                    code: c.code,
                    doc: c.doc,
                })
            })
            .collect::<Result<_, SpecError>>()?;

        let enums = enums(raw.enums, &mut codes)?;

        let kind_names: Vec<String> = raw.kinds.iter().map(|kind| kind.name.clone()).collect();
        let properties = properties(raw.properties, &enums)?;
        // Only the API spec has kinds that a `node` can be of.
        let known = kind_names.iter().map(String::as_str).collect();
        for property in &properties {
            let entry = format!("property \"{}\"", property.key);
            references(&entry, "kind", &property.kinds, &known)?;
            if (property.ty == Type::Node) == property.kinds.is_empty() {
                return Err(SpecError::InvalidKinds { entry });
            }
            // Our own backends show what they are given.
            if property.keeps {
                return Err(SpecError::InvalidKeeps { entry });
            }
        }
        let property_names: HashSet<&str> = properties.iter().map(|p| p.key.as_str()).collect();

        let mut names = Names::new("group", Case::Snake);
        let groups: Vec<Group> = raw
            .groups
            .into_iter()
            .map(|g| {
                let entry = names.add(&g.name, &g.doc)?;
                references(&entry, "property", &g.properties, &property_names)?;
                Ok(Group {
                    name: g.name,
                    doc: g.doc,
                    properties: g.properties,
                })
            })
            .collect::<Result<_, SpecError>>()?;

        let events = events(raw.events)?;

        let mut names = Names::new("kind", Case::Pascal);
        let kinds = raw
            .kinds
            .into_iter()
            .map(|k| {
                let entry = names.add(&k.name, &k.doc)?;
                kind(
                    &entry,
                    k,
                    &properties,
                    &groups,
                    &events,
                    &enums,
                    &kind_names,
                )
            })
            .collect::<Result<_, SpecError>>()?;

        let backends = BACKENDS.iter().copied().collect();
        let without_context_menus = raw.context_menu.unfinished;
        references("context_menu", "backend", &without_context_menus, &backends)?;

        Ok(Spec {
            abi: raw.abi,
            without_context_menus,
            capabilities,
            enums,
            properties,
            groups,
            events,
            kinds,
        })
    }
}

pub(crate) fn properties(
    raw: Vec<RawProperty>,
    enums: &[Enum],
) -> Result<Vec<Property>, SpecError> {
    let mut names = Names::new("property", Case::Snake);
    raw.into_iter()
        .map(|p| {
            let entry = names.add(&p.name, &p.doc)?;
            let name = p.spelled.unwrap_or_else(|| p.name.clone());
            if !Case::Snake.matches(&name) {
                return Err(SpecError::InvalidName {
                    entry,
                    expected: Case::Snake.description(),
                });
            }
            let expected = rust_binding::expected_property(&name);
            let expected = expected.or_else(|| cpp::expected_property(&name));
            let expected = expected.or_else(|| python::expected_property(&name));
            let expected = expected.or_else(|| go::expected_property(&name));
            let expected = expected.or_else(|| typescript::expected_property(&name));
            let expected = expected.or_else(|| csharp::expected_property(&name));
            check_name(&entry, expected)?;
            let ty = value_type(&entry, &p.ty, enums)?;
            let default = default(&entry, &ty, &p.default, enums)?;
            let min = min(&entry, &ty, p.min.as_ref(), &default)?;
            distinct(&entry, p.distinct, &default)?;
            Ok(Property {
                key: p.name,
                name,
                doc: p.doc,
                ty,
                default,
                min,
                distinct: p.distinct,
                is_shortcut: p.ty == "shortcut",
                affects_size: p.affects_size,
                keeps: p.keeps,
                kinds: p.kinds,
            })
        })
        .collect()
}

pub(crate) fn events(raw: Vec<RawNamed>) -> Result<Vec<Event>, SpecError> {
    let mut names = Names::new("event", Case::Snake);
    raw.into_iter()
        .map(|e| {
            names.add(&e.name, &e.doc)?;
            Ok(Event {
                name: e.name,
                doc: e.doc,
            })
        })
        .collect()
}

/// The C ABI tells every value from zero and from all others by its code.
pub(crate) fn check_code(
    entry: String,
    code: i32,
    codes: &mut HashSet<i32>,
) -> Result<(), SpecError> {
    match code > 0 && codes.insert(code) {
        true => Ok(()),
        false => Err(SpecError::InvalidCode { entry, code }),
    }
}

pub(crate) fn enums(raw: Vec<RawEnum>, codes: &mut HashSet<i32>) -> Result<Vec<Enum>, SpecError> {
    let mut names = Names::new("enum", Case::Pascal);
    raw.into_iter()
        .map(|e| {
            let entry = names.add(&e.name, &e.doc)?;
            let of_core = RESERVED.contains(&e.name.as_str()).then_some(NOT_USED);
            let expected = of_core
                .or_else(|| rust_binding::expected_type(&e.name))
                .or_else(|| cpp::expected_type(&e.name))
                .or_else(|| python::expected_type(&e.name))
                .or_else(|| go::expected_type(&e.name))
                .or_else(|| typescript::expected_type(&e.name))
                .or_else(|| csharp::expected_type(&e.name));
            check_name(&entry, expected)?;
            if e.values.is_empty() {
                return Err(SpecError::EmptyEnum { entry });
            }
            let mut values = Names::new("value", Case::Snake).within(&entry);
            let values = e
                .values
                .into_iter()
                .map(|v| {
                    let entry = values.add(&v.name, &v.doc)?;
                    check_code(entry, v.code, codes)?;
                    Ok(EnumValue {
                        name: v.name,
                        code: v.code,
                        doc: v.doc,
                    })
                })
                .collect::<Result<_, SpecError>>()?;
            Ok(Enum {
                name: e.name,
                doc: e.doc,
                values,
            })
        })
        .collect()
}

fn kind(
    entry: &str,
    raw: RawKind,
    properties: &[Property],
    groups: &[Group],
    events: &[Event],
    enums: &[Enum],
    kinds: &[String],
) -> Result<Kind, SpecError> {
    // Both become types of the binding.
    let of_enum = enums.iter().any(|e| e.name == raw.name);
    let expected = of_enum.then_some("one that no enum has");
    check_name(
        entry,
        expected
            .or_else(|| rust_binding::expected_kind(&raw.name))
            .or_else(|| python::expected_kind(&raw.name)),
    )?;
    let group_names = groups.iter().map(|g| g.name.as_str()).collect();
    references(entry, "group", &raw.groups, &group_names)?;
    let property_names = properties.iter().map(|p| p.key.as_str()).collect();
    references(entry, "property", &raw.properties, &property_names)?;
    let backends = BACKENDS.iter().copied().collect();
    references(entry, "backend", &raw.unfinished, &backends)?;
    let kind_names = kinds.iter().map(String::as_str).collect();
    references(entry, "kind", &raw.only_in, &kind_names)?;
    references(entry, "kind", &raw.takes, &kind_names)?;

    let mut own = HashSet::new();
    let of_groups = raw
        .groups
        .iter()
        .filter_map(|name| groups.iter().find(|g| g.name == *name))
        .flat_map(|g| &g.properties);
    // What the API calls them: two of one kind must not be called alike.
    let mut spellings = HashSet::new();
    for key in of_groups.chain(&raw.properties) {
        let property = properties.iter().find(|p| p.key == *key);
        let name = property.map_or(key.as_str(), |p| p.name.as_str());
        if !own.insert(key.as_str()) || !spellings.insert(name) {
            return Err(SpecError::Duplicate {
                entry: format!("{entry}, property \"{name}\""),
            });
        }
    }
    let expected = cpp::expected_kind(&raw.name, spellings.iter().copied());
    let expected = expected.or_else(|| go::expected_kind(&raw.name));
    let expected = expected.or_else(|| typescript::expected_kind(&raw.name));
    let of_events = raw.events.iter().map(|event| event.name.as_str());
    let expected =
        expected.or_else(|| csharp::expected_kind(&raw.name, spellings.iter().copied(), of_events));
    check_name(entry, expected)?;

    let kind_events = kind_events(entry, raw.events, events, &own, properties, enums)?;
    // The core itself handles what our own backends tell.
    if let Some(event) = kind_events.iter().find(|event| event.heard) {
        let entry = format!("{entry}, event \"{}\"", event.name);
        return Err(SpecError::InvalidHeard { entry });
    }

    Ok(Kind {
        name: raw.name,
        doc: raw.doc,
        children: raw.children,
        only_in: raw.only_in,
        takes: raw.takes,
        focusable: raw.focusable,
        owned: raw.owned,
        unfinished: raw.unfinished,
        groups: raw.groups,
        properties: raw.properties,
        events: kind_events,
    })
}

/// The events of a kind that has the properties `own`.
pub(crate) fn kind_events(
    entry: &str,
    raw: Vec<RawKindEvent>,
    events: &[Event],
    own: &HashSet<&str>,
    properties: &[Property],
    enums: &[Enum],
) -> Result<Vec<KindEvent>, SpecError> {
    let mut seen = HashSet::new();
    raw.into_iter()
        .map(|e| {
            let event = format!("{entry}, event \"{}\"", e.name);
            if !events.iter().any(|known| known.name == e.name) {
                return Err(SpecError::UnknownReference {
                    entry: entry.to_owned(),
                    what: "event",
                    name: e.name,
                });
            }
            if !seen.insert(e.name.clone()) {
                return Err(SpecError::Duplicate { entry: event });
            }
            let payload = match (e.payload, e.property) {
                (Some(_), Some(_)) => return Err(SpecError::PayloadAndProperty { entry: event }),
                (Some(p), None) => {
                    let mut names = Names::new("payload", Case::Snake).within(&event);
                    let entry = names.add(&p.name, &p.doc)?;
                    let ty = value_type(&entry, &p.ty, enums)?;
                    if ty == Type::Node {
                        return Err(SpecError::NodeInEvent { entry });
                    }
                    Some(Payload {
                        name: p.name,
                        doc: p.doc,
                        ty,
                        property: None,
                    })
                }
                (None, Some(name)) => Some(edited(event, name, own, properties)?),
                (None, None) => None,
            };
            Ok(KindEvent {
                name: e.name,
                payload,
                heard: e.heard,
            })
        })
        .collect()
}

/// The payload of an event that reports a user edit of property `name`.
fn edited(
    entry: String,
    name: String,
    of_kind: &HashSet<&str>,
    properties: &[Property],
) -> Result<Payload, SpecError> {
    let Some(property) = properties.iter().find(|p| p.key == name) else {
        return Err(SpecError::UnknownReference {
            entry,
            what: "property",
            name,
        });
    };
    if !of_kind.contains(name.as_str()) {
        return Err(SpecError::NotAKindProperty { entry, name });
    }
    Ok(Payload {
        doc: property.doc.clone(),
        ty: property.ty.clone(),
        name: property.name.clone(),
        property: Some(name),
    })
}

/// Checks that every name of a list is defined and listed once.
pub(crate) fn references(
    entry: &str,
    what: &'static str,
    list: &[String],
    known: &HashSet<&str>,
) -> Result<(), SpecError> {
    let mut seen = HashSet::new();
    for name in list {
        if !known.contains(name.as_str()) {
            return Err(SpecError::UnknownReference {
                entry: entry.to_owned(),
                what,
                name: name.clone(),
            });
        }
        if !seen.insert(name) {
            return Err(SpecError::Duplicate {
                entry: format!("{entry}, {what} \"{name}\""),
            });
        }
    }
    Ok(())
}

pub(crate) fn value_type(entry: &str, name: &str, enums: &[Enum]) -> Result<Type, SpecError> {
    Ok(match name {
        "bool" => Type::Bool,
        "f64" => Type::F64,
        // The core checks the text, for whoever sets it.
        "string" | "shortcut" => Type::String,
        "length" => Type::Length,
        "insets" => Type::Insets,
        "strings" => Type::Strings,
        "bytes" => Type::Bytes,
        "node" => Type::Node,
        _ if enums.iter().any(|e| e.name == name) => Type::Enum(name.to_owned()),
        _ => {
            return Err(SpecError::UnknownType {
                entry: entry.to_owned(),
                name: name.to_owned(),
            });
        }
    })
}

fn default(entry: &str, ty: &Type, value: &Value, enums: &[Enum]) -> Result<Default, SpecError> {
    let mismatch = |expected| SpecError::DefaultMismatch {
        entry: entry.to_owned(),
        expected,
    };
    Ok(match ty {
        Type::Bool => Default::Bool(value.as_bool().ok_or_else(|| mismatch("true or false"))?),
        Type::F64 => Default::F64(number(value).ok_or_else(|| mismatch("a finite number"))?),
        Type::String => Default::String(
            value
                .as_str()
                .ok_or_else(|| mismatch("a string"))?
                .to_owned(),
        ),
        Type::Length => {
            let length = match value.as_str() {
                Some("auto") => Some(None),
                _ => number(value).filter(|n| *n >= 0.0).map(Some),
            };
            Default::Length(length.ok_or_else(|| mismatch("\"auto\" or a finite number >= 0"))?)
        }
        Type::Insets => {
            let sides = match value.as_array() {
                Some(list) => list
                    .iter()
                    .map(number)
                    .collect::<Option<Vec<_>>>()
                    .and_then(|list| <[f64; 4]>::try_from(list).ok()),
                None => number(value).map(|n| [n; 4]),
            };
            Default::Insets(
                sides.ok_or_else(|| mismatch("a finite number or four finite numbers"))?,
            )
        }
        Type::Strings => {
            let texts = value.as_array().and_then(|list| {
                let texts = list.iter().map(|text| text.as_str().map(str::to_owned));
                texts.collect::<Option<Vec<_>>>()
            });
            Default::Strings(texts.ok_or_else(|| mismatch("a list of strings"))?)
        }
        Type::Bytes => {
            let is_none = value.as_array().is_some_and(Vec::is_empty);
            is_none
                .then_some(Default::Bytes)
                .ok_or_else(|| mismatch("[], as only none can be the default"))?
        }
        Type::Node => (value.as_str() == Some("none"))
            .then_some(Default::Node)
            .ok_or_else(|| mismatch("\"none\", as there is no node yet"))?,
        Type::Enum(name) => {
            let value = value
                .as_str()
                .ok_or_else(|| mismatch("the name of an enum value"))?;
            let known = enums
                .iter()
                .filter(|e| e.name == *name)
                .flat_map(|e| &e.values)
                .any(|v| v.name == value);
            if !known {
                return Err(SpecError::UnknownEnumValue {
                    entry: entry.to_owned(),
                    name: name.clone(),
                    value: value.to_owned(),
                });
            }
            Default::Enum(value.to_owned())
        }
    })
}

fn min(
    entry: &str,
    ty: &Type,
    min: Option<&Value>,
    default: &Default,
) -> Result<Option<f64>, SpecError> {
    let Some(min) = min else {
        return Ok(None);
    };
    let min = number(min)
        .filter(|_| matches!(ty, Type::F64 | Type::Insets))
        .ok_or_else(|| SpecError::InvalidMin {
            entry: entry.to_owned(),
        })?;
    let below = match default {
        Default::F64(value) => *value < min,
        Default::Insets(sides) => sides.iter().any(|side| *side < min),
        _ => false,
    };
    if below {
        return Err(SpecError::DefaultBelowMin {
            entry: entry.to_owned(),
            min,
        });
    }
    Ok(Some(min))
}

/// Checks that only a list of texts is `distinct`, and that its default is.
fn distinct(entry: &str, is_distinct: bool, default: &Default) -> Result<(), SpecError> {
    let fits = match default {
        _ if !is_distinct => true,
        Default::Strings(texts) => {
            let mut seen = HashSet::new();
            texts
                .iter()
                .all(|text| !text.is_empty() && seen.insert(text))
        }
        _ => false,
    };
    let entry = entry.to_owned();
    fits.then_some(())
        .ok_or(SpecError::InvalidDistinct { entry })
}

/// A finite number, written as a TOML integer or float.
fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Integer(i) => Some(*i as f64),
        Value::Float(f) if f.is_finite() => Some(*f),
        _ => None,
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Case {
    Snake,
    Pascal,
}

impl Case {
    /// Every `_` must be followed by a letter, so that two different snake_case
    /// names never become the same PascalCase identifier.
    pub(crate) fn matches(self, name: &str) -> bool {
        match self {
            // `self` would become the keyword `Self`, the only one in PascalCase.
            Case::Snake => {
                name != "self"
                    && name.split('_').all(|part| {
                        part.starts_with(|c: char| c.is_ascii_lowercase())
                            && part
                                .chars()
                                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
                    })
            }
            Case::Pascal => {
                name != "Self"
                    && name.starts_with(|c: char| c.is_ascii_uppercase())
                    && name.chars().all(|c| c.is_ascii_alphanumeric())
            }
        }
    }

    fn description(self) -> &'static str {
        match self {
            Case::Snake => "snake_case with a letter after every underscore, and not `self`",
            Case::Pascal => "PascalCase, and not `Self`",
        }
    }
}

/// The names of one list of entries.
pub(crate) struct Names {
    what: &'static str,
    case: Case,
    parent: Option<String>,
    seen: HashSet<String>,
}

impl Names {
    pub(crate) fn new(what: &'static str, case: Case) -> Self {
        Names {
            what,
            case,
            parent: None,
            seen: HashSet::new(),
        }
    }

    pub(crate) fn within(mut self, parent: &str) -> Self {
        self.parent = Some(parent.to_owned());
        self
    }

    /// Checks name and doc of the next entry and returns how to refer to it.
    pub(crate) fn add(&mut self, name: &str, doc: &str) -> Result<String, SpecError> {
        let own = format!("{} \"{name}\"", self.what);
        let entry = match &self.parent {
            Some(parent) => format!("{parent}, {own}"),
            None => own,
        };
        if !self.case.matches(name) {
            return Err(SpecError::InvalidName {
                entry,
                expected: self.case.description(),
            });
        }
        if doc.trim().is_empty() || doc.contains(['\n', '\r']) {
            return Err(SpecError::InvalidDoc { entry });
        }
        if !self.seen.insert(name.to_owned()) {
            return Err(SpecError::Duplicate { entry });
        }
        Ok(entry)
    }
}
