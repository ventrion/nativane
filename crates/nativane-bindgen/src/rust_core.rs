//! Generator for the types of `nativane-core`.

use std::fmt::Write as _;
use std::io;

use crate::rust::{HEADER, pascal, rustfmt};
use crate::{Children, Default, Spec, Type};

/// Generates the Rust source of the core's generated module.
///
/// The result is formatted by `rustfmt` (or the program named by `RUSTFMT`),
/// so that `cargo fmt --check` accepts it.
pub fn generate(spec: &Spec) -> io::Result<String> {
    rustfmt(&source(spec))
}

/// The unformatted source.
fn source(spec: &Spec) -> String {
    let mut out = format!(
        "{HEADER}\n//! Types generated from the API spec.\n\n\
         use crate::{{Bytes, Insets, Length, Strings, Value, ValueType}};\n\n"
    );

    let _ = writeln!(
        out,
        "/// The names of the backends that open no context menus yet. There are some only\n\
         /// while a milestone is built.\n\
         pub const WITHOUT_CONTEXT_MENUS: &[&str] = &{:?};\n",
        spec.without_context_menus
    );

    for e in &spec.enums {
        let values = e
            .values
            .iter()
            .map(|v| (v.name.as_str(), v.name.as_str(), v.doc.as_str()));
        named_enum(&mut out, &e.name, &e.doc, values);
        let name = &e.name;
        let _ = write!(
            out,
            "impl From<{name}> for Value {{\n\
             fn from(value: {name}) -> Self {{ Value::Enum(EnumValue::{name}(value)) }}\n}}\n\n"
        );
    }
    enum_types(&mut out, spec);

    named_enum(
        &mut out,
        "Capability",
        "A named feature a backend may or may not have.",
        spec.capabilities
            .iter()
            .map(|c| (c.name.as_str(), c.name.as_str(), c.doc.as_str())),
    );
    named_enum(
        &mut out,
        "EventKind",
        "The kind of an event.",
        spec.events
            .iter()
            .map(|e| (e.name.as_str(), e.name.as_str(), e.doc.as_str())),
    );
    properties(&mut out, spec);
    kinds(&mut out, spec);
    out
}

/// A fieldless enum with `ALL` and `name()`, from `(variant, name, doc)`. The
/// variant becomes a PascalCase identifier; `name` is what `name()` says.
fn named_enum<'a>(
    out: &mut String,
    name: &str,
    doc: &str,
    variants: impl Iterator<Item = (&'a str, &'a str, &'a str)>,
) {
    let variants: Vec<_> = variants.collect();
    let _ = writeln!(
        out,
        "/// {doc}\n#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]\npub enum {name} {{"
    );
    for (variant, _, doc) in &variants {
        let _ = writeln!(out, "/// {doc}\n{},", pascal(variant));
    }
    let _ = writeln!(
        out,
        "}}\n\nimpl {name} {{\n\
         /// Every value, in the order of the spec.\n\
         pub const ALL: &'static [{name}] = &["
    );
    for (variant, _, _) in &variants {
        let _ = write!(out, "{name}::{},", pascal(variant));
    }
    let _ = writeln!(
        out,
        "];\n\n/// The name in the API spec.\n\
         pub const fn name(self) -> &'static str {{ match self {{"
    );
    for (variant, spelled, _) in &variants {
        let _ = writeln!(out, "{name}::{} => {spelled:?},", pascal(variant));
    }
    out.push_str("} }\n}\n\n");
}

/// `EnumId` and `EnumValue`, which let hand-written code handle any spec enum.
fn enum_types(out: &mut String, spec: &Spec) {
    named_enum(
        out,
        "EnumId",
        "Identifies one of the enums of the spec.",
        spec.enums
            .iter()
            .map(|e| (e.name.as_str(), e.name.as_str(), e.doc.as_str())),
    );
    out.push_str(
        "/// A value of one of the enums of the spec.\n\
         #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]\npub enum EnumValue {\n",
    );
    for e in &spec.enums {
        let _ = writeln!(out, "/// {}\n{name}({name}),", e.doc, name = e.name);
    }
    out.push_str(
        "}\n\nimpl EnumValue {\n\
         /// The enum this is a value of.\n\
         pub const fn id(self) -> EnumId { match self {\n",
    );
    for e in &spec.enums {
        let _ = writeln!(
            out,
            "EnumValue::{name}(_) => EnumId::{name},",
            name = e.name
        );
    }
    out.push_str(
        "} }\n\n/// The name of the value in the API spec.\n\
         pub const fn name(self) -> &'static str { match self {\n",
    );
    for e in &spec.enums {
        let _ = writeln!(out, "EnumValue::{}(value) => value.name(),", e.name);
    }
    out.push_str("} }\n}\n\n");
}

fn properties(out: &mut String, spec: &Spec) {
    named_enum(
        out,
        "PropertyId",
        "Identifies a property.",
        spec.properties
            .iter()
            .map(|p| (p.key.as_str(), p.name.as_str(), p.doc.as_str())),
    );
    out.push_str(
        "impl PropertyId {\n/// The type of the property's value.\n\
         pub const fn value_type(self) -> ValueType { match self {\n",
    );
    for p in &spec.properties {
        let _ = writeln!(
            out,
            "PropertyId::{} => {},",
            pascal(&p.key),
            type_expr(&p.ty)
        );
    }
    out.push_str(
        "} }\n\n/// The smallest number the property allows, if it sets one.\n\
         pub const fn min(self) -> Option<f64> { match self {\n",
    );
    for p in &spec.properties {
        let min = match p.min {
            Some(min) => format!("Some({min:?})"),
            None => "None".to_owned(),
        };
        let _ = writeln!(out, "PropertyId::{} => {min},", pascal(&p.key));
    }
    out.push_str(
        "} }\n\n/// Whether the texts of a list must all be different, and none empty.\n\
         pub const fn is_distinct(self) -> bool { match self {\n",
    );
    for p in &spec.properties {
        let _ = writeln!(out, "PropertyId::{} => {},", pascal(&p.key), p.distinct);
    }
    out.push_str(
        "} }\n\n/// Whether the text is a [`Shortcut`](crate::Shortcut), or empty.\n\
         pub const fn is_shortcut(self) -> bool { match self {\n",
    );
    for p in &spec.properties {
        let _ = writeln!(out, "PropertyId::{} => {},", pascal(&p.key), p.is_shortcut);
    }
    out.push_str(
        "} }\n\n/// Whether the value changes the natural size of a leaf, so that the\n\
         /// layout has to measure it again.\n\
         pub const fn affects_size(self) -> bool { match self {\n",
    );
    for p in &spec.properties {
        let _ = writeln!(out, "PropertyId::{} => {},", pascal(&p.key), p.affects_size);
    }
    out.push_str(
        "} }\n\n/// The kinds of the nodes that a property of the type `node` takes. Empty for any\n\
         /// other type.\n\
         pub const fn takes(self) -> &'static [WidgetKind] { match self {\n",
    );
    for p in &spec.properties {
        let _ = writeln!(
            out,
            "PropertyId::{} => {},",
            pascal(&p.key),
            kind_list(&p.kinds)
        );
    }
    out.push_str(
        "} }\n\n/// The value the property has on a new node.\n\
         pub fn default_value(self) -> Value { match self {\n",
    );
    for p in &spec.properties {
        let _ = writeln!(
            out,
            "PropertyId::{} => {},",
            pascal(&p.key),
            default_expr(&p.ty, &p.default)
        );
    }
    out.push_str("} }\n}\n\n");
}

fn kinds(out: &mut String, spec: &Spec) {
    out.push_str(
        "/// How many children a widget kind takes.\n\
         #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]\npub enum Children {\n\
         /// A leaf.\nNone,\n/// Exactly one child.\nOne,\n/// Any number of children.\nAny,\n}\n\n\
         /// An event as one widget kind emits it.\n\
         #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]\npub struct EventSignature {\n\
         /// The kind of the event.\npub kind: EventKind,\n\
         /// The type of the value it carries, if any.\npub payload: Option<ValueType>,\n\
         /// The property a user edit changed, whose new value the event carries.\n\
         pub property: Option<PropertyId>,\n}\n\n",
    );
    named_enum(
        out,
        "WidgetKind",
        "The type of a node.",
        spec.kinds
            .iter()
            .map(|k| (k.name.as_str(), k.name.as_str(), k.doc.as_str())),
    );
    out.push_str(
        "impl WidgetKind {\n/// How many children a node of this kind takes.\n\
         pub const fn children(self) -> Children { match self {\n",
    );
    for k in &spec.kinds {
        let children = match k.children {
            Children::None => "None",
            Children::One => "One",
            Children::Any => "Any",
        };
        let _ = writeln!(
            out,
            "WidgetKind::{} => Children::{children},",
            pascal(&k.name)
        );
    }
    out.push_str(
        "} }\n\n/// Whether the control of this kind can take the keyboard focus.\n\
         pub const fn is_focusable(self) -> bool { match self {\n",
    );
    for k in &spec.kinds {
        let _ = writeln!(out, "WidgetKind::{} => {},", pascal(&k.name), k.focusable);
    }
    out.push_str(
        "} }\n\n/// Whether it is shown in a window of its own over another one, its owner, by\n\
         /// [`Application::open`](crate::Application::open), and is no root before.\n\
         pub const fn is_owned(self) -> bool { match self {\n",
    );
    for k in &spec.kinds {
        let _ = writeln!(out, "WidgetKind::{} => {},", pascal(&k.name), k.owned);
    }
    out.push_str(
        "} }\n\n/// Whether it takes part in the layout of a container, as every kind does that\n\
         /// any container takes as a child.\n\
         pub const fn is_item(self) -> bool { match self {\n",
    );
    for k in &spec.kinds {
        let is_item = k.is_item();
        let _ = writeln!(out, "WidgetKind::{} => {is_item},", pascal(&k.name));
    }
    out.push_str(
        "} }\n\n/// The only kinds that this one can be in, and it is never a root. Empty for one\n\
         /// that any container takes, and for a Window.\n\
         pub const fn only_in(self) -> &'static [WidgetKind] { match self {\n",
    );
    for k in &spec.kinds {
        let _ = writeln!(
            out,
            "WidgetKind::{} => {},",
            pascal(&k.name),
            kind_list(&k.only_in)
        );
    }
    out.push_str(
        "} }\n\n/// The only kinds that this one takes as children. Empty if any can be one that\n\
         /// may be here at all.\n\
         pub const fn takes(self) -> &'static [WidgetKind] { match self {\n",
    );
    for k in &spec.kinds {
        let _ = writeln!(
            out,
            "WidgetKind::{} => {},",
            pascal(&k.name),
            kind_list(&k.takes)
        );
    }
    out.push_str(
        "} }\n\n/// The names of the backends that do not have this kind yet, and show an empty\n\
         /// place for it. There are some only while a milestone is built.\n\
         pub const fn unfinished(self) -> &'static [&'static str] { match self {\n",
    );
    for k in &spec.kinds {
        let _ = writeln!(
            out,
            "WidgetKind::{} => &{:?},",
            pascal(&k.name),
            k.unfinished
        );
    }
    out.push_str(
        "} }\n\n/// The properties a node of this kind has.\n\
         pub const fn properties(self) -> &'static [PropertyId] { match self {\n",
    );
    for k in &spec.kinds {
        let _ = write!(out, "WidgetKind::{} => &[", pascal(&k.name));
        for property in spec.kind_properties(k) {
            let _ = write!(out, "PropertyId::{},", pascal(property));
        }
        out.push_str("],\n");
    }
    out.push_str(
        "} }\n\n/// The events a node of this kind emits.\n\
         pub const fn events(self) -> &'static [EventSignature] { match self {\n",
    );
    for k in &spec.kinds {
        let _ = write!(out, "WidgetKind::{} => &[", pascal(&k.name));
        for event in &k.events {
            let payload = match &event.payload {
                Some(payload) => format!("Some({})", type_expr(&payload.ty)),
                None => "None".to_owned(),
            };
            let property = match event.payload.as_ref().and_then(|p| p.property.as_ref()) {
                Some(property) => format!("Some(PropertyId::{})", pascal(property)),
                None => "None".to_owned(),
            };
            let _ = write!(
                out,
                "EventSignature {{ kind: EventKind::{}, payload: {payload}, property: {property} }},",
                pascal(&event.name)
            );
        }
        out.push_str("],\n");
    }
    out.push_str(
        "} }\n\n/// Whether a node of this kind has the property.\n\
         pub fn has_property(self, property: PropertyId) -> bool {\n\
         self.properties().contains(&property)\n}\n\n\
         /// The signature of an event, if a node of this kind emits it.\n\
         pub fn event(self, kind: EventKind) -> Option<EventSignature> {\n\
         self.events().iter().copied().find(|event| event.kind == kind)\n}\n}\n",
    );
}

/// These kinds as a constant.
fn kind_list(kinds: &[String]) -> String {
    let kinds = kinds.iter().map(|of| format!("WidgetKind::{of}"));
    format!("&[{}]", kinds.collect::<Vec<_>>().join(", "))
}

fn type_expr(ty: &Type) -> String {
    match ty {
        Type::Bool => "ValueType::Bool".to_owned(),
        Type::F64 => "ValueType::F64".to_owned(),
        Type::String => "ValueType::String".to_owned(),
        Type::Length => "ValueType::Length".to_owned(),
        Type::Insets => "ValueType::Insets".to_owned(),
        Type::Strings => "ValueType::Strings".to_owned(),
        Type::Bytes => "ValueType::Bytes".to_owned(),
        Type::Node => "ValueType::Node".to_owned(),
        Type::Enum(name) => format!("ValueType::Enum(EnumId::{name})"),
    }
}

/// The `Value` expression for a default. The spec is validated, so the
/// unchecked constructors of the core are safe to use here.
fn default_expr(ty: &Type, default: &Default) -> String {
    match default {
        Default::Bool(v) => format!("Value::Bool({v})"),
        Default::F64(v) => format!("Value::F64({v:?})"),
        Default::String(v) if v.is_empty() => "Value::String(String::new())".to_owned(),
        Default::String(v) => format!("Value::String(String::from({v:?}))"),
        Default::Length(None) => "Value::Length(Length::AUTO)".to_owned(),
        Default::Length(Some(v)) => format!("Value::Length(Length::from_spec({v:?}))"),
        Default::Insets([t, r, b, l]) => {
            format!("Value::Insets(Insets::from_spec({t:?}, {r:?}, {b:?}, {l:?}))")
        }
        Default::Strings(v) if v.is_empty() => "Value::Strings(Strings::default())".to_owned(),
        Default::Strings(v) => format!("Value::Strings(Strings::from({v:?}))"),
        Default::Bytes => "Value::Bytes(Bytes::default())".to_owned(),
        Default::Node => "Value::Node(None)".to_owned(),
        Default::Enum(v) => {
            let name = match ty {
                Type::Enum(name) => name.as_str(),
                // `Spec::parse` only produces enum defaults for enum types.
                _ => "",
            };
            format!("Value::from({name}::{})", pascal(v))
        }
    }
}
