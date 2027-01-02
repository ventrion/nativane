//! The description of an extension: its model, and how it is read. Section 11 of the
//! architecture document has the format, which is that of the API spec with calls and
//! shapes.

mod c_header;
mod cpp;
mod csharp;
mod files;
mod go;
mod names;
mod python;
mod rust;
mod shapes;
mod skill;
mod text;
mod typescript;

use std::collections::HashSet;

use serde::Deserialize;

pub use self::files::GenerateError;
use crate::parse::{
    self, Case, Names, RawEnum, RawKindEvent, RawNamed, RawProperty, check_code, check_name,
    references, value_type,
};

use self::names::Role;
use crate::rust::snake;
use crate::{AbiVersion, Enum, Event, KindEvent, Property, SpecError, Type};

/// The description of an extension. All lists keep the order of the file.
#[derive(Clone, Debug, PartialEq)]
pub struct Extension {
    /// Name of the package, in kebab-case. All other names follow from it.
    pub name: String,
    /// One line of documentation.
    pub doc: String,
    /// The version of the functions of the library.
    pub version: AbiVersion,
    /// The path of the module for Go, if there is one.
    pub go: Option<String>,
    /// The name of the package on npm, without which there is no binding for TypeScript.
    pub npm: Option<String>,
    /// The namespace and the name of the package for C#, if there is one.
    pub csharp: Option<String>,
    /// A paragraph of the skill that leads to more, such as a page written by hand.
    pub more: Option<String>,
    /// The enums that properties, events and calls may use.
    pub enums: Vec<Enum>,
    /// Every property. The kinds refer to them.
    pub properties: Vec<Property>,
    /// Every event.
    pub events: Vec<Event>,
    /// Every call.
    pub calls: Vec<Call>,
    /// Every entry of a drawing.
    pub shapes: Vec<Shape>,
    /// The widget kinds.
    pub kinds: Vec<ExtensionKind>,
}

/// Something that the application has a widget do.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    /// Name in snake_case.
    pub name: String,
    /// One line of documentation.
    pub doc: String,
    /// What it takes.
    pub parameters: Vec<Field>,
    /// What it returns: numbers and truth values.
    pub returns: Vec<Field>,
}

/// What a [`Call`] takes or returns.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    /// Name in snake_case.
    pub name: String,
    /// One line of documentation.
    pub doc: String,
    /// The type of the value.
    pub ty: Type,
}

/// One entry of a drawing.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    /// Name in snake_case.
    pub name: String,
    /// Its first number in the list, above zero and unique in the file.
    pub code: i32,
    /// One line of documentation.
    pub doc: String,
    /// What follows the code.
    pub fields: Vec<ShapeField>,
}

/// A part of a [`Shape`].
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeField {
    /// Name in snake_case.
    pub name: String,
    /// One line of documentation.
    pub doc: String,
    /// How it is written into the list.
    pub ty: ShapeType,
}

/// The type of a [`ShapeField`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShapeType {
    /// `bool`, `f64` or an enum: one number.
    Value(Type),
    /// `string`: the number of its bytes, which are in the text of the drawing.
    Text,
    /// `point`: two numbers.
    Point,
    /// `rect`: x, y, width and height.
    Rect,
    /// `points`: their count, then two numbers for each.
    Points,
    /// `color`: one number for a light look and one for a dark one.
    Color,
}

/// A widget kind of an extension.
#[derive(Clone, Debug, PartialEq)]
pub struct ExtensionKind {
    /// Name in PascalCase.
    pub name: String,
    /// One line of documentation.
    pub doc: String,
    /// Names of its properties.
    pub properties: Vec<String>,
    /// The events it emits.
    pub events: Vec<KindEvent>,
    /// Names of its calls.
    pub calls: Vec<String>,
    /// Names of the shapes that a drawing of it may have. None if it draws nothing.
    pub shapes: Vec<String>,
    /// The key of the property that is its value for an agent.
    pub value: Option<String>,
    /// Whether the library tells the parts of the widget.
    pub parts: bool,
    /// What is only for the code that is written by hand in the package, and that an
    /// application does not see: names of events and calls, [`NEW`] and [`DRAW`]. Such an
    /// event is a question that the package answers at once, unless it names a property.
    pub internal: Vec<String>,
}

/// The name in `internal` of the function that makes a node.
pub const NEW: &str = "new";
/// The name in `internal` of the call that takes a drawing, and of what writes one.
pub const DRAW: &str = "draw";

impl ExtensionKind {
    /// Whether an application does not see this event or call, [`NEW`] or [`DRAW`].
    pub fn is_internal(&self, name: &str) -> bool {
        self.internal.iter().any(|one| one == name)
    }

    /// Whether the package answers this event at once. One that names a property waits for
    /// its turn, also if it is internal.
    pub fn is_answered(&self, event: &KindEvent) -> bool {
        let payload = event.payload.as_ref();
        self.is_internal(&event.name) && payload.is_none_or(|one| one.property.is_none())
    }

    /// Whether an event tells of the changes of this property.
    pub(crate) fn tells_of(&self, property: &str) -> bool {
        let mut payloads = self.events.iter().filter_map(|e| e.payload.as_ref());
        payloads.any(|payload| payload.property.as_deref() == Some(property))
    }

    /// Whether it gets drawings.
    pub fn draws(&self) -> bool {
        !self.shapes.is_empty()
    }
}

/// The properties that the node of every extension has, as a NativeHost has them. A
/// test compares the list with the API spec.
pub const SHARED_PROPERTIES: &[&str] = &[
    "id",
    "visible",
    "accessible_label",
    "accessible_description",
    "enabled",
    "width",
    "height",
    "min_width",
    "min_height",
    "max_width",
    "max_height",
    "grow",
    "shrink",
    "align_self",
    "column_span",
];

/// The functions of an instance that are there without being described.
const FUNCTIONS: &[&str] = &[
    "new",
    "widget",
    "enter",
    "parts",
    "click_part",
    "draw",
    "free",
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFile {
    extension: RawExtension,
    #[serde(default, rename = "enum")]
    enums: Vec<RawEnum>,
    #[serde(default, rename = "property")]
    properties: Vec<RawProperty>,
    #[serde(default, rename = "event")]
    events: Vec<RawNamed>,
    #[serde(default, rename = "call")]
    calls: Vec<RawCall>,
    #[serde(default, rename = "shape")]
    shapes: Vec<RawShape>,
    #[serde(default, rename = "kind")]
    kinds: Vec<RawKind>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawExtension {
    name: String,
    doc: String,
    version: AbiVersion,
    go: Option<String>,
    npm: Option<String>,
    csharp: Option<String>,
    more: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawField {
    name: String,
    doc: String,
    #[serde(rename = "type")]
    ty: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawCall {
    name: String,
    doc: String,
    #[serde(default)]
    parameters: Vec<RawField>,
    #[serde(default)]
    returns: Vec<RawField>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawShape {
    name: String,
    code: i32,
    doc: String,
    #[serde(default)]
    fields: Vec<RawField>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawKind {
    name: String,
    doc: String,
    #[serde(default)]
    properties: Vec<String>,
    #[serde(default)]
    events: Vec<RawKindEvent>,
    #[serde(default)]
    calls: Vec<String>,
    #[serde(default)]
    shapes: Vec<String>,
    value: Option<String>,
    #[serde(default)]
    parts: bool,
    #[serde(default)]
    internal: Vec<String>,
}

impl Extension {
    /// Parses and validates the TOML text of a description.
    pub fn parse(text: &str) -> Result<Extension, SpecError> {
        let raw: RawFile = toml::from_str(text)?;
        let RawExtension {
            name,
            doc,
            version,
            go,
            npm,
            csharp,
            more,
        } = raw.extension;
        package(&name, &doc)?;
        let entry = format!("extension \"{name}\"");
        check_name(&entry, go.as_deref().and_then(go_module))?;
        check_name(&entry, npm.as_deref().and_then(npm_package))?;
        names::package(&entry, &name.replace('-', "_"), go.as_deref())?;

        let mut codes = HashSet::new();
        let enums = parse::enums(raw.enums, &mut codes)?;
        for one in &enums {
            let entry = format!("enum \"{}\"", one.name);
            names::check(&entry, &one.name, Role::Type)?;
            for value in &one.values {
                let entry = format!("{entry}, value \"{}\"", value.name);
                names::check(&entry, &value.name, Role::Other)?;
            }
        }
        // First, so that the message is that of an extension and not of the core.
        for property in &raw.properties {
            let entry = format!("property \"{}\"", property.name);
            method(&entry, property.spelled.as_ref().unwrap_or(&property.name))?;
        }
        let properties = parse::properties(raw.properties, &enums)?;
        for property in &properties {
            let entry = format!("property \"{}\"", property.key);
            allowed(&entry, &property.ty)?;
            if !property.kinds.is_empty() {
                return Err(SpecError::InvalidKinds { entry });
            }
        }
        let events = parse::events(raw.events)?;
        for event in &events {
            let entry = format!("event \"{}\"", event.name);
            names::check(&entry, &event.name, Role::Other)?;
        }

        let mut names = Names::new("call", Case::Snake);
        let calls = raw
            .calls
            .into_iter()
            .map(|c| {
                let entry = names.add(&c.name, &c.doc)?;
                method(&entry, &c.name)?;
                let parameters = fields(&entry, "parameter", c.parameters, &enums)?;
                for one in &parameters {
                    let entry = format!("{entry}, parameter \"{}\"", one.name);
                    names::check(&entry, &one.name, Role::Parameter)?;
                    // A text has its length next to it in C.
                    let length = one.name.strip_suffix("_len");
                    let is_length = parameters.iter().any(|p| Some(p.name.as_str()) == length);
                    let expected = "one that is not the length of a text of the same call";
                    check_name(&entry, is_length.then_some(expected))?;
                }
                let returns = fields(&entry, "result", c.returns, &enums)?;
                for result in &returns {
                    let entry = format!("{entry}, result \"{}\"", result.name);
                    if !matches!(result.ty, Type::Bool | Type::F64) {
                        return Err(unfit(entry, &result.ty));
                    }
                    // In C it is a parameter too.
                    names::check(&entry, &result.name, Role::Parameter)?;
                    let is_taken = parameters.iter().any(|p| p.name == result.name);
                    let expected = "one that no parameter of the call has";
                    check_name(&entry, is_taken.then_some(expected))?;
                }
                Ok(Call {
                    name: c.name,
                    doc: c.doc,
                    parameters,
                    returns,
                })
            })
            .collect::<Result<Vec<_>, SpecError>>()?;

        let mut names = Names::new("shape", Case::Snake);
        let mut codes = HashSet::new();
        let shapes = raw
            .shapes
            .into_iter()
            .map(|s| {
                let entry = names.add(&s.name, &s.doc)?;
                names::check(&entry, &s.name, Role::Shape)?;
                check_code(entry.clone(), s.code, &mut codes)?;
                Ok(Shape {
                    fields: shape_fields(&entry, s.fields, &enums)?,
                    name: s.name,
                    code: s.code,
                    doc: s.doc,
                })
            })
            .collect::<Result<Vec<_>, SpecError>>()?;

        let mut names = Names::new("kind", Case::Pascal);
        let mut extension = Extension {
            name,
            doc,
            version,
            go,
            npm,
            csharp,
            more,
            enums,
            properties,
            events,
            calls,
            shapes,
            kinds: Vec::new(),
        };
        for raw in raw.kinds {
            let entry = names.add(&raw.name, &raw.doc)?;
            let kind = extension.kind(&entry, raw)?;
            extension.kinds.push(kind);
        }
        names::distinct(&extension)?;
        csharp::check(&extension)?;
        // What the widget keeps, an event has told.
        for property in extension.properties.iter().filter(|p| p.keeps) {
            let mut kinds = extension.kinds.iter();
            let is_told = |kind: &ExtensionKind| {
                !kind.properties.contains(&property.key) || kind.tells_of(&property.key)
            };
            if !kinds.all(is_told) {
                let entry = format!("property \"{}\"", property.key);
                return Err(SpecError::InvalidKeeps { entry });
            }
        }
        Ok(extension)
    }

    /// The property of the entry `key`.
    pub fn property(&self, key: &str) -> Option<&Property> {
        self.properties.iter().find(|property| property.key == key)
    }

    /// The name of the package as an identifier: the prefix of all functions in C, and
    /// the name of the library and of the package in Python and C++.
    pub fn prefix(&self) -> String {
        self.name.replace('-', "_")
    }

    /// The enum of this name.
    pub fn enum_named(&self, name: &str) -> Option<&Enum> {
        self.enums.iter().find(|one| one.name == name)
    }

    /// The properties of a kind, in its order.
    pub fn kind_properties<'a>(
        &'a self,
        kind: &'a ExtensionKind,
    ) -> impl Iterator<Item = &'a Property> {
        kind.properties.iter().filter_map(|key| self.property(key))
    }

    /// The calls of a kind, in its order.
    pub fn kind_calls<'a>(&'a self, kind: &'a ExtensionKind) -> impl Iterator<Item = &'a Call> {
        let named = |name: &String| self.calls.iter().find(|call| call.name == *name);
        kind.calls.iter().filter_map(named)
    }

    /// The shapes of a kind, in its order.
    pub fn kind_shapes<'a>(&'a self, kind: &'a ExtensionKind) -> impl Iterator<Item = &'a Shape> {
        let named = |name: &String| self.shapes.iter().find(|shape| shape.name == *name);
        kind.shapes.iter().filter_map(named)
    }

    /// The documentation of an event.
    pub fn event_doc(&self, name: &str) -> &str {
        let event = self.events.iter().find(|event| event.name == name);
        event.map_or("", |event| &event.doc)
    }

    fn kind(&self, entry: &str, raw: RawKind) -> Result<ExtensionKind, SpecError> {
        let of_enum = self.enums.iter().any(|e| e.name == raw.name);
        check_name(entry, of_enum.then_some("one that no enum has"))?;
        names::check(entry, &raw.name, Role::Type)?;
        // It is also a function, in Rust and Python.
        let own = snake(&raw.name);
        let known = self.properties.iter().map(|p| p.key.as_str()).collect();
        references(entry, "property", &raw.properties, &known)?;
        let known = self.calls.iter().map(|c| c.name.as_str()).collect();
        references(entry, "call", &raw.calls, &known)?;
        let known = self.shapes.iter().map(|s| s.name.as_str()).collect();
        references(entry, "shape", &raw.shapes, &known)?;

        // Properties and calls are methods of one type.
        let of_properties = raw.properties.iter().filter_map(|key| self.property(key));
        let mut methods = HashSet::new();
        for name in of_properties.map(|p| &p.name).chain(&raw.calls) {
            if !methods.insert(name) {
                return Err(SpecError::Duplicate {
                    entry: format!("{entry}, method \"{name}\""),
                });
            }
        }
        // What a class of C++ and a parameter in C cannot be called.
        let called = self
            .calls
            .iter()
            .filter(|call| raw.calls.contains(&call.name));
        let parameters = called.flat_map(|call| call.parameters.iter().map(|p| &p.name));
        if methods
            .iter()
            .copied()
            .chain(parameters)
            .any(|name| *name == own)
        {
            let expected = "one that none of its properties, calls and their parameters has";
            check_name(entry, Some(expected))?;
        }
        let own: HashSet<&str> = raw.properties.iter().map(String::as_str).collect();
        let (all, enums) = (&self.properties, &self.enums);
        let events = parse::kind_events(entry, raw.events, &self.events, &own, all, enums)?;
        for event in &events {
            if let Some(payload) = &event.payload {
                let entry = format!("{entry}, payload \"{}\"", payload.name);
                names::check(&entry, &payload.name, Role::Other)?;
                allowed(&format!("{entry}, event \"{}\"", event.name), &payload.ty)?;
            }
        }
        if let Some(value) = &raw.value {
            if !own.contains(value.as_str()) {
                return Err(SpecError::NotAKindProperty {
                    entry: format!("{entry}, value"),
                    name: value.clone(),
                });
            }
            let ty = self.property(value).map(|property| &property.ty);
            if let Some(ty @ (Type::Strings | Type::Bytes)) = ty {
                return Err(unfit(format!("{entry}, value"), ty));
            }
        }
        let mut known: HashSet<&str> = [NEW].into();
        known.extend((!raw.shapes.is_empty()).then_some(DRAW));
        known.extend(events.iter().map(|event| event.name.as_str()));
        known.extend(raw.calls.iter().map(String::as_str));
        references(entry, "event or call", &raw.internal, &known)?;
        let kind = ExtensionKind {
            name: raw.name,
            doc: raw.doc,
            properties: raw.properties,
            events,
            calls: raw.calls,
            shapes: raw.shapes,
            value: raw.value,
            parts: raw.parts,
            internal: raw.internal,
        };
        // The library knows when the package has answered: its call has returned.
        let mut events = kind.events.iter();
        match events.find(|event| event.heard && kind.is_answered(event)) {
            Some(event) => Err(SpecError::InvalidHeard {
                entry: format!("{entry}, event \"{}\"", event.name),
            }),
            None => Ok(kind),
        }
    }
}

/// Checks the name of the package, and its documentation.
fn package(name: &str, doc: &str) -> Result<(), SpecError> {
    let entry = format!("extension \"{name}\"");
    // Each `-` becomes a `_`, and what holds for the other names holds for the result.
    let is_kebab = !name.contains('_') && Case::Snake.matches(&name.replace('-', "_"));
    // Nativane's own names in C, and those of the packages of its bindings.
    let is_taken = ["nativane", "nva", "nativane-ffi", "nativane-gtk"].contains(&name);
    let expected = (!is_kebab)
        .then_some("in lower case, with a `-` between words that begin with a letter")
        .or_else(|| is_taken.then_some("one that Nativane itself does not have"));
    check_name(&entry, expected)?;
    match doc.trim().is_empty() || doc.contains(['\n', '\r']) {
        true => Err(SpecError::InvalidDoc { entry }),
        false => Ok(()),
    }
}

/// What the path of the module for Go must be instead.
fn go_module(path: &str) -> Option<&'static str> {
    let name = go_package(path);
    let is_name = name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    let is_path = path.contains('/') && !path.contains(char::is_whitespace);
    (!is_name || !is_path)
        .then_some("that of a module for Go whose last part is letters in lower case and digits")
}

/// What the name of the package on npm must be instead.
fn npm_package(name: &str) -> Option<&'static str> {
    let part = |part: &str| {
        part.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
            && part
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-._".contains(c))
    };
    let is_name = match name.strip_prefix('@') {
        Some(scoped) => scoped
            .split_once('/')
            .is_some_and(|(scope, name)| part(scope) && part(name)),
        None => part(name),
    };
    (!is_name).then_some("that of a package on npm, such as `@acme/gauge`")
}

/// The name of the package in the module of this path: its last part, or the one before
/// it if that is only `go`.
pub fn go_package(path: &str) -> &str {
    let path = path.strip_suffix("/go").unwrap_or(path);
    path.rsplit('/').next().unwrap_or(path)
}

/// Checks the name of a method that an extension adds to those that every host has.
fn method(entry: &str, name: &str) -> Result<(), SpecError> {
    let is_shared = SHARED_PROPERTIES.contains(&name);
    let is_function = FUNCTIONS.contains(&name) || name.starts_with("set_");
    let by = is_shared
        .then_some("a property of every host, in every language")
        .or_else(|| is_function.then_some("a function of every instance, in every language"));
    match by {
        Some(by) => Err(SpecError::TakenName {
            entry: entry.to_owned(),
            name: name.to_owned(),
            by,
        }),
        None => names::check(entry, name, Role::Method),
    }
}

/// Refuses the types that only make sense in the layout, and `node`: a widget of a
/// library cannot refer to another node.
fn allowed(entry: &str, ty: &Type) -> Result<(), SpecError> {
    match ty {
        Type::Length | Type::Insets | Type::Node => Err(unfit(entry.to_owned(), ty)),
        _ => Ok(()),
    }
}

fn unfit(entry: String, ty: &Type) -> SpecError {
    let name = match ty {
        Type::Bool => "bool",
        Type::F64 => "f64",
        Type::String => "string",
        Type::Length => "length",
        Type::Insets => "insets",
        Type::Strings => "strings",
        Type::Bytes => "bytes",
        Type::Node => "node",
        Type::Enum(name) => name,
    };
    SpecError::UnfitType {
        entry,
        name: name.to_owned(),
    }
}

fn fields(
    entry: &str,
    what: &'static str,
    raw: Vec<RawField>,
    enums: &[Enum],
) -> Result<Vec<Field>, SpecError> {
    let mut names = Names::new(what, Case::Snake).within(entry);
    raw.into_iter()
        .map(|field| {
            let entry = names.add(&field.name, &field.doc)?;
            let ty = value_type(&entry, &field.ty, enums)?;
            allowed(&entry, &ty)?;
            Ok(Field {
                name: field.name,
                doc: field.doc,
                ty,
            })
        })
        .collect()
}

fn shape_fields(
    entry: &str,
    raw: Vec<RawField>,
    enums: &[Enum],
) -> Result<Vec<ShapeField>, SpecError> {
    let mut names = Names::new("field", Case::Snake).within(entry);
    raw.into_iter()
        .map(|field| {
            let entry = names.add(&field.name, &field.doc)?;
            names::check(&entry, &field.name, Role::Parameter)?;
            let ty = match field.ty.as_str() {
                "string" => ShapeType::Text,
                "point" => ShapeType::Point,
                "rect" => ShapeType::Rect,
                "points" => ShapeType::Points,
                "color" => ShapeType::Color,
                name => match value_type(&entry, name, enums)? {
                    ty @ (Type::Bool | Type::F64 | Type::Enum(_)) => ShapeType::Value(ty),
                    ty => return Err(unfit(entry, &ty)),
                },
            };
            Ok(ShapeField {
                name: field.name,
                doc: field.doc,
                ty,
            })
        })
        .collect()
}
