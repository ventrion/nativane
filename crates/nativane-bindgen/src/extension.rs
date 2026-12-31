//! The description of an extension: its model, and how it is read. Section 11 of the
//! architecture document has the format, which is that of the API spec with calls and
//! shapes.

mod c_header;
mod cpp;
mod files;
mod go;
mod python;
mod rust;

use std::collections::HashSet;

use serde::Deserialize;

pub use self::files::GenerateError;
use crate::parse::{
    self, Case, Names, RawEnum, RawKindEvent, RawNamed, RawProperty, check_code, check_name,
    references, value_type,
};

use crate::rust::snake;
use crate::{AbiVersion, Enum, Event, KindEvent, Property, SpecError, Type};
use crate::{cpp as in_cpp, go as in_go, python as in_python, rust_binding};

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
    /// Whether the widget can take the keyboard focus.
    pub focusable: bool,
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

/// What the generated code calls itself, in snake_case, and so no enum or kind: types and
/// modules in Rust, functions of a package in C.
const NAMES: &[&str] = &[
    "error",
    "part",
    "library",
    "platform",
    "binding",
    "c_abi",
    "generated",
    "version",
    "last_error",
];

/// What generated functions call something else than what the call is given.
const PARAMETERS: &[&str] = &[
    "self", "ui", "where", "control", "handler", "bool", "float", "str", "string",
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
    focusable: bool,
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
        } = raw.extension;
        package(&name, &doc)?;
        let entry = format!("extension \"{name}\"");
        check_name(&entry, go.as_deref().and_then(go_module))?;

        let mut codes = HashSet::new();
        let enums = parse::enums(raw.enums, &mut codes)?;
        let properties = parse::properties(raw.properties, &enums)?;
        for property in &properties {
            let entry = format!("property \"{}\"", property.key);
            method(&entry, &property.name)?;
            allowed(&entry, &property.ty)?;
        }
        for one in &enums {
            unlike_generated(&format!("enum \"{}\"", one.name), &one.name)?;
        }
        let events = parse::events(raw.events)?;

        let mut names = Names::new("call", Case::Snake);
        let calls = raw
            .calls
            .into_iter()
            .map(|c| {
                let entry = names.add(&c.name, &c.doc)?;
                method(&entry, &c.name)?;
                let parameters = fields(&entry, "parameter", c.parameters, &enums)?;
                for one in &parameters {
                    // A text has its length next to it in C.
                    let length = one.name.strip_suffix("_len");
                    let is_taken = PARAMETERS.contains(&one.name.as_str())
                        || parameters.iter().any(|p| Some(p.name.as_str()) == length);
                    let expected = is_taken
                        .then_some("one that the generated code does not use itself")
                        .or_else(|| rust_binding::expected_parameter(&one.name))
                        .or_else(|| in_python::expected_parameter(&one.name))
                        .or_else(|| in_go::expected_parameter(&one.name));
                    check_name(&format!("{entry}, parameter \"{}\"", one.name), expected)?;
                }
                let returns = fields(&entry, "result", c.returns, &enums)?;
                for result in &returns {
                    let entry = format!("{entry}, result \"{}\"", result.name);
                    if !matches!(result.ty, Type::Bool | Type::F64) {
                        return Err(unfit(entry, &result.ty));
                    }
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

    /// The documentation of an event.
    pub fn event_doc(&self, name: &str) -> &str {
        let event = self.events.iter().find(|event| event.name == name);
        event.map_or("", |event| &event.doc)
    }

    fn kind(&self, entry: &str, raw: RawKind) -> Result<ExtensionKind, SpecError> {
        let of_enum = self.enums.iter().any(|e| e.name == raw.name);
        let expected = of_enum.then_some("one that no enum has");
        check_name(
            entry,
            expected
                .or_else(|| rust_binding::expected_type(&raw.name))
                .or_else(|| in_cpp::expected_type(&raw.name))
                .or_else(|| in_python::expected_type(&raw.name))
                .or_else(|| in_go::expected_type(&raw.name)),
        )?;
        unlike_generated(entry, &raw.name)?;
        // It is a function in Rust and Python.
        let own = snake(&raw.name);
        check_name(
            entry,
            rust_binding::expected_parameter(&own).or_else(|| in_python::expected_parameter(&own)),
        )?;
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
        Ok(ExtensionKind {
            name: raw.name,
            doc: raw.doc,
            focusable: raw.focusable,
            properties: raw.properties,
            events,
            calls: raw.calls,
            shapes: raw.shapes,
            value: raw.value,
            parts: raw.parts,
        })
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
    let is_used = PARAMETERS.contains(&name) || name == "extension";
    let expected = is_shared
        .then_some("one that no property of every host has")
        .or_else(|| is_function.then_some("one that no other function of an instance has"))
        .or_else(|| is_used.then_some("one that the generated code does not use itself"))
        .or_else(|| rust_binding::expected_property(name))
        .or_else(|| in_cpp::expected_property(name))
        .or_else(|| in_python::expected_property(name))
        .or_else(|| in_go::expected_property(name));
    check_name(entry, expected)
}

/// Refuses the name of a type that the generated code has already.
fn unlike_generated(entry: &str, name: &str) -> Result<(), SpecError> {
    let is_taken = NAMES.contains(&snake(name).as_str());
    let expected = "one that the generated code does not use itself";
    check_name(entry, is_taken.then_some(expected))
}

/// Refuses the types that only make sense in the layout.
fn allowed(entry: &str, ty: &Type) -> Result<(), SpecError> {
    match ty {
        Type::Length | Type::Insets => Err(unfit(entry.to_owned(), ty)),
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
