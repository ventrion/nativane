//! The binding of an extension for Python.

use std::fmt::Write as _;

use super::files::DO_NOT_EDIT;
use super::text;
use super::{Extension, ExtensionKind};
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
    });
    if has_builtins {
        out.push_str("import builtins\n");
    }
    if !extension.enums.is_empty() {
        out.push_str("import enum\n");
    }
    let calls = extension.kinds.iter().any(|kind| !kind.events.is_empty());
    if calls {
        out.push_str("from collections.abc import Callable\n");
    }
    let signals = extension
        .kinds
        .iter()
        .any(|kind| !kind.properties.is_empty());
    let signal = if signals { "Signal, " } else { "" };
    let _ = write!(
        out,
        "from typing import Self\n\nfrom nativane import {signal}Ui\n\
         from nativane.extension import Extension, Library as _Library\n\n__all__ = [\n"
    );
    let mut names: Vec<_> = extension.enums.iter().map(|one| one.name.clone()).collect();
    for kind in &extension.kinds {
        names.extend([kind.name.clone(), snake(&kind.name)]);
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
        let Some(payload) = &event.payload else {
            continue;
        };
        let property = payload.property.as_ref();
        if let Some(property) = property.and_then(|key| extension.property(key)) {
            let arguments = [
                string(&property.name),
                string(&format!("on_{}", event.name)),
                python_type(&payload.ty).to_owned(),
            ];
            call(out, "self._edits", &arguments);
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
        define(out, &own, &format!("handler: Callable[[{given}], object]"));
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
        call(out, "return self._on", &arguments);
    }
    for one in extension.kind_calls(kind) {
        let parameters = one.parameters.iter();
        let parameters: Vec<_> = parameters
            .map(|p| format!("{}: {}", p.name, python_type(&p.ty)))
            .collect();
        define(out, &method(&one.name), &parameters.join(", "));
        let mut paragraphs = vec![prose(&one.doc)];
        let described = one.parameters.iter();
        paragraphs.extend(described.map(|p| format!("``{}``: {}", p.name, prose(&p.doc))));
        let paragraphs: Vec<_> = paragraphs.iter().map(String::as_str).collect();
        docstring(out, 8, &paragraphs);
        let mut arguments = vec![string(&one.name)];
        let given = one.parameters.iter();
        arguments.extend(given.map(|p| format!("({}, {})", python_type(&p.ty), p.name)));
        call(out, "return self._invoke", &arguments);
    }
    let function = snake(name);
    let _ = writeln!(out, "\n\ndef {function}(ui: Ui) -> {name}:");
    docstring(out, 4, &[&format!("Makes {} ``{name}``.", article(name))]);
    let _ = writeln!(out, "    return {name}(ui)");
}

/// The head of a method that returns the handle.
fn define(out: &mut String, name: &str, parameters: &str) {
    let given = match parameters {
        "" => String::new(),
        _ => format!(", {parameters}"),
    };
    let line = format!("    def {name}(self{given}) -> Self:");
    match line.chars().count() > WIDTH {
        true => {
            let _ = writeln!(
                out,
                "\n    def {name}(\n        self{given}\n    ) -> Self:"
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
