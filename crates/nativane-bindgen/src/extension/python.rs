//! The binding of an extension for Python.

use std::fmt::Write as _;

use super::files::DO_NOT_EDIT;
use super::shapes::{self, Spelling, Step};
use super::text;
use super::{DRAW, Extension, ExtensionKind, NEW, Shape, ShapeType};
use crate::Type;
use crate::python::{WIDTH, default_value, docstring, method, rst, string};
use crate::rust::{article, snake};

/// Generates `_generated.py` of the package.
pub(super) fn generate(extension: &Extension) -> String {
    let version = extension.version;
    let mut out = format!(
        "# {}\n# {DO_NOT_EDIT}\n",
        extension.is_generated().replace('`', "\"")
    );
    docstring(&mut out, 0, &[&prose(&extension.doc)]);
    out.push_str("\nfrom __future__ import annotations\n\n");
    let builtin = |ty: &Type| !matches!(ty, Type::Enum(_));
    let has_builtins = extension.kinds.iter().any(|kind| {
        let mut calls = extension.kind_calls(kind).flat_map(|call| &call.parameters);
        let mut events = kind
            .events
            .iter()
            .filter_map(|event| event.payload.as_ref());
        extension.kind_properties(kind).any(|p| builtin(&p.ty))
            || calls.any(|p| builtin(&p.ty))
            || events.any(|p| builtin(&p.ty))
            || extension
                .kind_calls(kind)
                .any(|call| !call.returns.is_empty())
            || kind.draws()
    });
    if has_builtins {
        out.push_str("import builtins\n");
    }
    if !extension.enums.is_empty() {
        out.push_str("import enum\n");
    }
    let calls = extension.kinds.iter().any(|kind| !kind.events.is_empty());
    let mut shapes = extension
        .kinds
        .iter()
        .flat_map(|k| extension.kind_shapes(k));
    let points = shapes.any(|s| s.fields.iter().any(|f| f.ty == ShapeType::Points));
    if let Some(names) = match (calls, points) {
        (true, true) => Some("Callable, Sequence"),
        (true, false) => Some("Callable"),
        (false, true) => Some("Sequence"),
        (false, false) => None,
    } {
        let _ = writeln!(out, "from collections.abc import {names}");
    }
    let draws = extension.kinds.iter().any(ExtensionKind::draws);
    let drawing = if draws { "Drawing as _Drawing, " } else { "" };
    let signals = extension
        .kinds
        .iter()
        .any(|kind| !kind.properties.is_empty());
    let signal = if signals { "Signal, " } else { "" };
    let _ = write!(
        out,
        "from typing import Self\n\nfrom nativane import {signal}Ui\n\
         from nativane.extension import {drawing}Extension, Library as _Library\n\n__all__ = [\n"
    );
    let mut names: Vec<_> = extension.enums.iter().map(|one| one.name.clone()).collect();
    for kind in &extension.kinds {
        names.push(kind.name.clone());
        names.extend((!kind.is_internal(NEW)).then(|| snake(&kind.name)));
        let is_seen = kind.draws() && !kind.is_internal(DRAW);
        names.extend(is_seen.then(|| format!("{}Drawing", kind.name)));
    }
    names.sort();
    for name in names {
        let _ = writeln!(out, "    {},", string(&name));
    }
    let _ = write!(
        out,
        "]\n\n_LIBRARY = _Library(__name__, {}, version=({}, {}))\n",
        string(&extension.prefix()),
        version.major,
        version.minor
    );
    for one in &extension.enums {
        let _ = writeln!(out, "\n\nclass {}(enum.Enum):", one.name);
        docstring(&mut out, 4, &[&prose(&one.doc)]);
        for value in &one.values {
            let _ = writeln!(out, "\n    {} = {}", value.name.to_uppercase(), value.code);
            docstring(&mut out, 4, &[&prose(&value.doc)]);
        }
    }
    for kind in &extension.kinds {
        if kind.draws() {
            writer(&mut out, extension, kind);
        }
        class(&mut out, extension, kind);
    }
    out
}

/// A text of the description in a docstring.
fn prose(doc: &str) -> String {
    rst(&text::plain(doc))
}

/// The type of a value. A method of a class may have the name of a built-in type, so it
/// is named with its module.
fn python_type(ty: &Type) -> &str {
    match ty {
        Type::F64 => "builtins.float",
        Type::Bool => "builtins.bool",
        Type::Enum(name) => name,
        _ => "builtins.str",
    }
}

/// The name of a method. One that only the package uses has a `_` at the end.
fn seen(kind: &ExtensionKind, name: &str, method: String) -> String {
    match kind.is_internal(name) {
        true => format!("{method}_"),
        false => method,
    }
}

/// What writes a drawing of a kind.
fn writer(out: &mut String, extension: &Extension, kind: &ExtensionKind) {
    let _ = writeln!(out, "\n\nclass {}Drawing(_Drawing):", kind.name);
    let doc = format!(
        "A drawing of a ``{}``: each method adds a shape on top of those before.",
        kind.name
    );
    docstring(out, 4, &[&doc]);
    out.push_str("\n    __slots__ = ()\n");
    for shape in extension.kind_shapes(kind) {
        add_shape(out, shape);
    }
}

fn add_shape(out: &mut String, shape: &Shape) {
    let spelling = Spelling {
        // A number already, for an array.
        flag: str::to_owned,
        code: |of| format!("{of}.value"),
        text_len: |of| format!("len({of}_)"),
        points_len: |of| format!("len({of})"),
        item: |of, _, at| match at {
            0 => format!("*{of}"),
            _ => String::new(),
        },
    };
    let number = "builtins.float";
    let parameters = shape.fields.iter().map(|field| {
        let ty = match &field.ty {
            ShapeType::Value(ty) => python_type(ty).to_owned(),
            ShapeType::Text => "builtins.str".to_owned(),
            ShapeType::Point | ShapeType::Color => format!("tuple[{number}, {number}]"),
            ShapeType::Rect => format!("tuple[{number}, {number}, {number}, {number}]"),
            ShapeType::Points => format!("Sequence[tuple[{number}, {number}]]"),
        };
        format!("{}: {ty}", field.name)
    });
    let parameters: Vec<_> = parameters.collect();
    define_wrapped(out, &method(&shape.name), &parameters);
    let mut paragraphs = vec![prose(&shape.doc)];
    paragraphs.extend(shape.fields.iter().map(|field| {
        let doc = format!("{}{}", field.doc, shapes::note(&field.ty));
        format!("``{}``: {}", field.name, prose(&doc))
    }));
    let paragraphs: Vec<_> = paragraphs.iter().map(String::as_str).collect();
    docstring(out, 8, &paragraphs);
    for field in shape.fields.iter().filter(|f| f.ty == ShapeType::Text) {
        let _ = writeln!(out, "        {0}_ = {0}.encode()", field.name);
    }
    for step in shapes::steps(shape, str::to_owned, &spelling) {
        let _ = match step {
            Step::Numbers(mut all) => {
                all.retain(|one| !one.is_empty());
                // `fromlist` takes half the time of `extend`, of which a drawing with
                // thousands of shapes is made.
                let line = format!("        self._numbers.fromlist([{}])", all.join(", "));
                match line.chars().count() > WIDTH {
                    true => writeln!(
                        out,
                        "        self._numbers.fromlist(\n            [{}]\n        )",
                        all.join(", ")
                    ),
                    false => writeln!(out, "{line}"),
                }
            }
            Step::Points(of) => writeln!(
                out,
                "        for x_, y_ in {of}:\n            self._numbers.fromlist([x_, y_])"
            ),
            Step::Text(of) => writeln!(out, "        self._text += {of}_"),
        };
    }
    out.push_str("        return self\n");
}

/// The head of a method that returns the object, with a line for each parameter if one line
/// is too short for all.
fn define_wrapped(out: &mut String, name: &str, parameters: &[String]) {
    let given: String = parameters.iter().map(|p| format!(", {p}")).collect();
    let line = format!("    def {name}(self{given}) -> Self:");
    let inner = format!("        self{given}");
    if line.chars().count() <= WIDTH {
        let _ = writeln!(out, "\n{line}");
    } else if inner.chars().count() <= WIDTH {
        let _ = writeln!(out, "\n    def {name}(\n{inner}\n    ) -> Self:");
    } else {
        let given: String = parameters
            .iter()
            .map(|p| format!("        {p},\n"))
            .collect();
        let _ = writeln!(
            out,
            "\n    def {name}(\n        self,\n{given}    ) -> Self:"
        );
    }
}

fn class(out: &mut String, extension: &Extension, kind: &ExtensionKind) {
    let name = &kind.name;
    let _ = writeln!(out, "\n\nclass {name}(Extension):");
    docstring(out, 4, &[&prose(&kind.doc)]);
    let _ = write!(
        out,
        "\n    __slots__ = ()\n\n    def __init__(self, ui: Ui) -> None:\n\
         \x20       super().__init__(ui, _LIBRARY, {})\n",
        string(&snake(name))
    );
    if let Some(value) = kind.value.as_ref().and_then(|key| extension.property(key)) {
        let _ = writeln!(
            out,
            "        self._value_for_agent({})",
            string(&value.name)
        );
    }
    for event in &kind.events {
        let method = string(&format!("on_{}", event.name));
        let payload = event.payload.as_ref();
        let ty = payload.map_or("None", |payload| python_type(&payload.ty));
        let property = payload.and_then(|payload| payload.property.as_ref());
        if let Some(property) = property.and_then(|key| extension.property(key)) {
            let arguments = [string(&property.name), method.clone(), ty.to_owned()];
            call(out, "self._edits", &arguments);
        }
        if event.heard {
            let heard = string(&format!("{}_heard", event.name));
            call(out, "self._heard", &[method, ty.to_owned(), heard]);
        }
    }
    if kind.parts {
        out.push_str("        self._parts()\n");
    }
    for property in extension.kind_properties(kind) {
        let own = method(&property.name);
        let ty = python_type(&property.ty);
        define(out, &own, &format!("{own}: {ty} | Signal[{ty}]"));
        let default = format!("Default: ``{}``.", text::plain(&default_value(property)));
        docstring(out, 8, &[&prose(&property.doc), &default]);
        call(
            out,
            "return self._set",
            &[string(&property.name), ty.to_owned(), own],
        );
    }
    for event in &kind.events {
        let own = format!("on_{}", event.name);
        let ty = event.payload.as_ref().map(|p| python_type(&p.ty));
        let given = ty.unwrap_or_default();
        let seen_as = seen(kind, &event.name, own.clone());
        define(
            out,
            &seen_as,
            &format!("handler: Callable[[{given}], object]"),
        );
        let mut paragraphs = vec![prose(extension.event_doc(&event.name))];
        if let Some((name, doc)) = text::payload(event) {
            paragraphs.push(format!("``{name}``: {}", prose(doc)));
        }
        let paragraphs: Vec<_> = paragraphs.iter().map(String::as_str).collect();
        docstring(out, 8, &paragraphs);
        let arguments = [
            string(&own),
            ty.unwrap_or("None").to_owned(),
            "handler".to_owned(),
        ];
        let on = match kind.is_answered(event) {
            true => "return self._hear",
            false => "return self._on",
        };
        call(out, on, &arguments);
    }
    for one in extension.kind_calls(kind) {
        let parameters = one.parameters.iter();
        let parameters: Vec<_> = parameters
            .map(|p| format!("{}: {}", p.name, python_type(&p.ty)))
            .collect();
        let types: Vec<_> = one.returns.iter().map(|r| python_type(&r.ty)).collect();
        let returns = match types.as_slice() {
            [] => "Self".to_owned(),
            [one] => (*one).to_owned(),
            _ => format!("tuple[{}]", types.join(", ")),
        };
        let own = seen(kind, &one.name, method(&one.name));
        define_as(out, &own, &parameters.join(", "), &returns);
        let mut paragraphs = vec![prose(&one.doc)];
        let described = text::fields(one);
        paragraphs.extend(described.map(|(name, doc)| format!("``{name}``: {}", prose(&doc))));
        let paragraphs: Vec<_> = paragraphs.iter().map(String::as_str).collect();
        docstring(out, 8, &paragraphs);
        let mut arguments = vec![string(&one.name)];
        let given = one.parameters.iter();
        arguments.extend(given.map(|p| format!("({}, {})", python_type(&p.ty), p.name)));
        if types.is_empty() {
            call(out, "return self._invoke", &arguments);
            continue;
        }
        let comma = if types.len() == 1 { "," } else { "" };
        arguments.insert(1, format!("({}{comma})", types.join(", ")));
        let names: Vec<_> = one.returns.iter().map(|r| format!("{}_", r.name)).collect();
        let names = names.join(", ");
        let all = if types.len() == 1 {
            format!("({names},)")
        } else {
            names.clone()
        };
        call(out, &format!("{all} = self._ask"), &arguments);
        // What the frame returns has no type of its own.
        let _ = match types.as_slice() {
            [one] => writeln!(out, "        return {one}({names})"),
            _ => writeln!(out, "        return {names}"),
        };
    }
    if kind.draws() {
        let own = seen(kind, DRAW, DRAW.to_owned());
        define(out, &own, &format!("drawing: {name}Drawing"));
        docstring(out, 8, &["Shows this drawing instead of the one before."]);
        out.push_str("        return self._show(drawing)\n");
    }
    let function = snake(name);
    let _ = writeln!(out, "\n\ndef {function}(ui: Ui) -> {name}:");
    docstring(out, 4, &[&format!("Makes {} ``{name}``.", article(name))]);
    let _ = writeln!(out, "    return {name}(ui)");
}

/// The head of a method that returns the handle.
fn define(out: &mut String, name: &str, parameters: &str) {
    define_as(out, name, parameters, "Self");
}

fn define_as(out: &mut String, name: &str, parameters: &str, returns: &str) {
    let given = match parameters {
        "" => String::new(),
        _ => format!(", {parameters}"),
    };
    let line = format!("    def {name}(self{given}) -> {returns}:");
    match line.chars().count() > WIDTH {
        true => {
            let _ = writeln!(
                out,
                "\n    def {name}(\n        self{given}\n    ) -> {returns}:"
            );
        }
        false => {
            let _ = writeln!(out, "\n{line}");
        }
    }
}

/// A statement in a method.
fn call(out: &mut String, function: &str, arguments: &[String]) {
    let line = format!("        {function}({})", arguments.join(", "));
    match line.chars().count() > WIDTH {
        true => {
            let _ = writeln!(
                out,
                "        {function}(\n            {}\n        )",
                arguments.join(", ")
            );
        }
        false => {
            let _ = writeln!(out, "{line}");
        }
    }
}
