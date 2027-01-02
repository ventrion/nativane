//! The page of an extension for coding agents, which is its reference too: every kind with
//! what it has, for all languages at once, as they differ in the spelling only. Its tables
//! are those of [`crate::reference`].

use std::fmt::Write as _;

use super::shapes::note;
use super::{DRAW, Extension, ExtensionKind, NEW, ShapeType, go_package, text};
use crate::cpp;
use crate::csharp::{handler_name as cs_handler, name as cs_name};
use crate::go::{constant, name as go_name};
use crate::reference::{row, with_note};
use crate::rust::snake;
use crate::typescript::{handler_name as ts_handler, kebab, name as ts_name};
use crate::{Default, Enum, Property, Type, python, rust_binding};

/// Generates `skills/<name>/SKILL.md`.
pub(super) fn generate(extension: &Extension) -> String {
    let (name, prefix) = (&extension.name, extension.prefix());
    let doc = text::plain(&extension.doc);
    let kinds: Vec<_> = extension.kinds.iter().map(|k| k.name.as_str()).collect();
    let mut languages = vec!["Rust", "C++", "Python"];
    languages.extend(extension.go.iter().map(|_| "Go"));
    languages.extend(extension.npm.iter().map(|_| "TypeScript"));
    languages.extend(extension.csharp.iter().map(|_| "C#"));
    let last = languages.pop().unwrap_or_default();
    let languages = format!("{} and {last}", languages.join(", "));
    let description = format!(
        "{doc} An extension of the UI toolkit Nativane for {languages}. Use when an application \
         has, or needs, one of its kinds of node: {}.",
        kinds.join(", ")
    );
    let quoted = description.replace('\\', "\\\\").replace('"', "\\\"");
    let mut out = format!(
        "---\nname: {name}\ndescription: \"{quoted}\"\n---\n\n# {name}\n\n{doc}\n\n\
         An extension of Nativane. The skill `nativane` says how an application is written; \
         this page has what is added.\n\n\
         | Language | It begins with |\n|---|---|\n"
    );
    let first = extension.kinds.first().map_or(String::new(), make);
    row(
        &mut out,
        &[
            "Rust",
            &format!("the crate `{name}`; `use {prefix}::{first};`"),
        ],
    );
    row(
        &mut out,
        &[
            "C++",
            &format!(
                "the CMake target `{name}::{name}`; `#include <{prefix}.hpp>`, after the header of \
                 the platform: `<nativane/gtk.hpp>`, `<nativane/win32.hpp>` or `<nativane/appkit.hpp>`"
            ),
        ],
    );
    row(
        &mut out,
        &[
            "Python",
            &format!("the package `{name}`; `from {prefix} import {first}`"),
        ],
    );
    if let Some(module) = &extension.go {
        let import = format!("`import {} \"{module}\"`", go_package(module));
        row(&mut out, &["Go", &import]);
    }
    if let Some(npm) = &extension.npm {
        let package = format!(
            "the package `{npm}`; `import {{ {} }} from \"{npm}\"`",
            ts_name(&first)
        );
        row(&mut out, &["TypeScript", &package]);
    }
    if let Some(namespace) = &extension.csharp {
        let package = format!("the namespace `{namespace}`; `using {namespace};`");
        row(&mut out, &["C#", &package]);
    }
    out.push_str(
        "\nThe tables have the spelling of Rust, C++ and Python. A property takes a value or a \
         signal, and each method returns the node. An `f64` is a `double` in C++ and a `float` in \
         Python.",
    );
    if extension.go.is_some() {
        out.push_str(
            " In Go it is a `float64`, names are written `LikeThis`, and a signal goes to a method \
             of its own, whose name begins with `Bind`.",
        );
    }
    if extension.npm.is_some() {
        out.push_str(" In TypeScript it is a `number`, and names are written `likeThis`.");
    }
    if extension.csharp.is_some() {
        out.push_str(
            " In C# it is a `double`, and names are written `LikeThis`; what a call gives back is a \
             tuple if it is more than one value.",
        );
    }
    out.push('\n');
    if let Some(more) = &extension.more {
        let _ = writeln!(out, "\n{more}");
    }
    // How one is made by hand is in `making.md`, with an example.
    if let Some(kind) = extension.kinds.iter().find(|k| !k.is_internal(NEW)) {
        chains(&mut out, extension, kind);
    }
    for kind in &extension.kinds {
        section(&mut out, extension, kind);
    }
    for one in &extension.enums {
        values(&mut out, extension, one);
    }
    with_note(&out, &format!("<!-- {} -->", extension.is_generated()))
}

/// In each language, a node of this kind with several methods in a chain: what every host
/// has, its first property and its first event that an application sees.
fn chains(out: &mut String, extension: &Extension, kind: &ExtensionKind) {
    let (own, prefix) = (make(kind), extension.prefix());
    let label = &kind.name;
    let property = extension.kind_properties(kind).next();
    let event = kind.events.iter().find(|e| !kind.is_internal(&e.name));
    let takes = event.is_some_and(|event| event.payload.is_some());

    let mut rust = vec![
        format!("id(\"{own}\")"),
        format!("accessible_label(\"{label}\")"),
    ];
    let (mut cpp, mut python) = (rust.clone(), rust.clone());
    if let Some(property) = property {
        let of = &property.name;
        rust.push(format!(
            "{of}({})",
            literal(property, |of, value| {
                rust_binding::enum_value(of, value)
            })
        ));
        cpp.push(format!(
            "{of}({})",
            literal(property, |of, value| {
                format!("{prefix}::{}::{}", cpp::name(of), cpp::name(value))
            })
        ));
        let value = match property.default {
            Default::Bool(true) => "True".to_owned(),
            Default::Bool(false) => "False".to_owned(),
            _ => literal(property, python::enum_value),
        };
        python.push(format!("{of}({value})"));
    }
    if let Some(event) = event {
        let on = format!("on_{}", event.name);
        let (closure, lambda, function) = match takes {
            true => ("|_| {}", "[](const auto&) {}", "lambda _: None"),
            false => ("|| {}", "[] {}", "lambda: None"),
        };
        rust.push(format!("{on}({closure})"));
        cpp.push(format!("{on}({lambda})"));
        python.push(format!("{on}({function})"));
    }
    // The type of an enum is imported with the function.
    let names = match property.map(|property| &property.ty) {
        Some(Type::Enum(of)) => format!("{of}, {own}"),
        _ => own.clone(),
    };
    let in_braces = match names == own {
        true => names.clone(),
        false => format!("{{{names}}}"),
    };
    let _ = write!(
        out,
        "\n## To begin with\n\n```rust\nuse {prefix}::{in_braces};\n\n{own}(ui)\n    .{};\n```\n\n\
         ```cpp\n{prefix}::{}(ui)\n    .{};\n```\n\n\
         ```python\nfrom {prefix} import {names}\n\n(\n    {own}(ui)\n    .{}\n)\n```\n",
        rust.join("\n    ."),
        cpp::name(&kind.name),
        cpp.join("\n    ."),
        python.join("\n    ."),
    );
    if let Some(npm) = &extension.npm {
        typescript_chain(out, extension, kind, npm);
    }
    if let Some(namespace) = &extension.csharp {
        csharp_chain(out, extension, kind, namespace);
    }
    let Some(module) = &extension.go else {
        return;
    };
    let (package, ty) = (go_package(module), go_name(&kind.name));
    let mut go = vec![
        format!("{}(ui)", go_new(package, &ty)),
        format!("ID(\"{own}\")"),
        format!("AccessibleLabel(\"{label}\")"),
    ];
    if let Some(property) = property {
        let value = literal(property, |of, value| {
            format!("{package}.{}", constant(of, value))
        });
        go.push(format!("{}({value})", go_name(&property.name)));
    }
    if let Some(event) = event {
        let gets = event
            .payload
            .as_ref()
            .map_or(String::new(), |payload| match &payload.ty {
                Type::F64 => "float64".to_owned(),
                Type::Enum(of) => format!("{package}.{}", go_name(of)),
                ty => spelled(ty).to_owned(),
            });
        go.push(format!("On{}(func({gets}) {{}})", go_name(&event.name)));
    }
    let _ = write!(out, "\n```go\n{package}.{}\n```\n", go.join(".\n    "));
}

/// The same chain in TypeScript.
fn typescript_chain(out: &mut String, extension: &Extension, kind: &ExtensionKind, npm: &str) {
    let own = ts_name(&make(kind));
    let mut chain = vec![
        format!("id(\"{}\")", make(kind)),
        format!("accessibleLabel(\"{}\")", kind.name),
    ];
    if let Some(property) = extension.kind_properties(kind).next() {
        let value = match property.default {
            // As JavaScript writes it, without a `.0`.
            Default::F64(value) => value.to_string(),
            _ => literal(property, |_, value| format!("\"{}\"", kebab(value))),
        };
        chain.push(format!("{}({value})", ts_name(&property.name)));
    }
    if let Some(event) = kind.events.iter().find(|e| !kind.is_internal(&e.name)) {
        chain.push(format!("{}(() => {{}})", ts_handler(&event.name)));
    }
    let _ = write!(
        out,
        "\n```ts\nimport {{ {own} }} from \"{npm}\";\n\n{own}(ui)\n  .{};\n```\n",
        chain.join("\n  .")
    );
}

/// The same chain in C#.
fn csharp_chain(out: &mut String, extension: &Extension, kind: &ExtensionKind, namespace: &str) {
    let mut chain = vec![
        format!("Id(\"{}\")", make(kind)),
        format!("AccessibleLabel(\"{}\")", kind.name),
    ];
    if let Some(property) = extension.kind_properties(kind).next() {
        let value = literal(property, |of, value| format!("{of}.{}", cs_name(value)));
        chain.push(format!("{}({value})", cs_name(&property.name)));
    }
    if let Some(event) = kind.events.iter().find(|e| !kind.is_internal(&e.name)) {
        let handler = match event.payload {
            Some(_) => "_ => { }",
            None => "() => { }",
        };
        chain.push(format!("{}({handler})", cs_handler(&event.name)));
    }
    let _ = write!(
        out,
        "\n```csharp\nusing {namespace};\n\nnew {}(ui)\n    .{};\n```\n",
        kind.name,
        chain.join("\n    .")
    );
}

/// A value of the property: its default, but for a string.
fn literal(property: &Property, of_enum: impl Fn(&str, &str) -> String) -> String {
    match (&property.default, &property.ty) {
        (Default::Bool(value), _) => value.to_string(),
        (Default::F64(value), _) => format!("{value:?}"),
        (Default::Enum(value), Type::Enum(of)) => of_enum(of, value),
        // Not every language escapes alike.
        _ => "\"text\"".to_owned(),
    }
}

/// The name of the function of Go that makes a node of this type.
fn go_new(package: &str, ty: &str) -> String {
    match ty.to_lowercase() == package {
        true => "New".to_owned(),
        false => format!("New{ty}"),
    }
}

/// The function that makes a node, but for Go.
fn make(kind: &ExtensionKind) -> String {
    snake(&kind.name)
}

fn section(out: &mut String, extension: &Extension, kind: &ExtensionKind) {
    let own = make(kind);
    let _ = write!(out, "\n## {}\n\n{}\n\n", kind.name, text::plain(&kind.doc));
    let is_internal = kind.is_internal(NEW);
    let _ = match is_internal {
        // Written by hand, as what makes it is.
        true => write!(out, "[making.md](making.md) says how one is made"),
        false => write!(
            out,
            "To make one: `{own}(ui)`, in C++ `{}::{}(ui)`",
            extension.prefix(),
            cpp::name(&kind.name)
        ),
    };
    if let Some(module) = extension.go.as_ref().filter(|_| !is_internal) {
        let (package, ty) = (go_package(module), go_name(&kind.name));
        let _ = write!(out, ", in Go `{package}.{}(ui)`", go_new(package, &ty));
    }
    if extension.csharp.is_some() && !is_internal {
        let _ = write!(out, ", in C# `new {}(ui)`", kind.name);
    }
    out.push_str(
        ". It has the properties that a NativeHost shares with other kinds, such as `id`, `width` \
         and `accessible_label`, and `follow`, `focus`, `detach`, `destroy` and a context menu.\n",
    );
    let mut properties = extension.kind_properties(kind).peekable();
    if properties.peek().is_some() {
        out.push_str("\n| Property | Default | What it is |\n|---|---|---|\n");
    }
    for property in properties {
        let method = format!("`{}({})`", property.name, spelled(&property.ty));
        row(
            out,
            &[&method, &default(property), &text::plain(&property.doc)],
        );
    }
    let events = || kind.events.iter().filter(|e| !kind.is_internal(&e.name));
    if events().next().is_some() {
        out.push_str("\n| Event | When |\n|---|---|\n");
    }
    for event in events() {
        let gets = event.payload.as_ref().map(|payload| {
            let doc = text::payload(event).map(|(_, doc)| format!(": {}", text::plain(doc)));
            format!(
                " The handler gets `{}`, `{}`{}",
                payload.name,
                spelled(&payload.ty),
                doc.unwrap_or_else(|| ".".to_owned())
            )
        });
        let when = text::plain(extension.event_doc(&event.name));
        row(
            out,
            &[
                &format!("`on_{}(handler)`", event.name),
                &(when + &gets.unwrap_or_default()),
            ],
        );
    }
    let calls = extension.kind_calls(kind);
    let mut calls = calls.filter(|c| !kind.is_internal(&c.name)).peekable();
    if calls.peek().is_some() {
        out.push_str("\n| Call | What it does |\n|---|---|\n");
    }
    for call in calls {
        let mut does = text::plain(&call.doc);
        let mut takes = Vec::new();
        for one in &call.parameters {
            takes.push(format!("{}: {}", one.name, spelled(&one.ty)));
            let _ = write!(does, " `{}`: {}", one.name, text::plain(&one.doc));
        }
        for (at, one) in call.returns.iter().enumerate() {
            let begin = if at == 0 { " It returns" } else { ", then" };
            let doc = text::plain(&one.doc);
            let doc = doc.trim_end_matches('.');
            let _ = write!(
                does,
                "{begin} `{}`, `{}`: {doc}",
                one.name,
                spelled(&one.ty)
            );
        }
        if !call.returns.is_empty() {
            does.push('.');
        }
        row(
            out,
            &[&format!("`{}({})`", call.name, takes.join(", ")), &does],
        );
    }
    if kind.draws() && !kind.is_internal(DRAW) {
        drawing(out, extension, kind);
    }
    let _ = write!(out, "\n`nativane tree` shows it as `{}`", kind.name);
    if let Some(value) = kind.value.as_ref().and_then(|key| extension.property(key)) {
        let _ = write!(
            out,
            " with `{}` as its value, which `nativane set-value <id> <value>` changes",
            value.name
        );
    }
    out.push_str(match kind.parts {
        true => {
            ". `nativane node <id>` has its parts, and `nativane click <id> <part>` clicks one.\n"
        }
        false => ".\n",
    });
}

/// What writes a drawing, with its shapes.
fn drawing(out: &mut String, extension: &Extension, kind: &ExtensionKind) {
    let name = format!("{}Drawing", kind.name);
    let _ = write!(
        out,
        "\n`draw(drawing)` shows a drawing instead of the one before. A `{name}`, in C++ `{}_drawing`, \
         is empty at first, and each of its methods adds a shape on top of those before:\n\n\
         | Shape | What it is |\n|---|---|\n",
        cpp::name(&kind.name)
    );
    for shape in extension.kind_shapes(kind) {
        let mut does = text::plain(&shape.doc);
        let mut takes = Vec::new();
        for one in &shape.fields {
            let ty = match &one.ty {
                ShapeType::Value(ty) => spelled(ty),
                ShapeType::Text => "string",
                ShapeType::Point => "point",
                ShapeType::Rect => "rect",
                ShapeType::Points => "points",
                ShapeType::Color => "color",
            };
            takes.push(format!("{}: {ty}", one.name));
            let doc = text::plain(&one.doc);
            let _ = write!(does, " `{}`: {doc}{}", one.name, note(&one.ty));
        }
        let method = format!("`{}({})`", shape.name, takes.join(", "));
        row(out, &[&method, &does]);
    }
}

/// The type in the spelling of Rust, whose name of an enum the other languages have too.
fn spelled(ty: &Type) -> &str {
    match ty {
        Type::F64 => "f64",
        Type::Bool => "bool",
        Type::Enum(of) => of,
        // Nothing else is generated.
        _ => "string",
    }
}

fn default(property: &Property) -> String {
    match &property.default {
        Default::Bool(value) => format!("`{value}`"),
        Default::F64(value) => format!("`{value}`"),
        // One ` would end the code.
        Default::String(text) if text.contains('`') => format!("`` {text:?} ``"),
        Default::String(text) => format!("`{text:?}`"),
        Default::Enum(value) => format!("`{value}`"),
        // Nothing else is generated.
        _ => String::new(),
    }
}

fn values(out: &mut String, extension: &Extension, one: &Enum) {
    let _ = write!(
        out,
        "\n## {}\n\n{}\n\n| Value | Rust | C++ | Python |",
        one.name,
        text::plain(&one.doc)
    );
    let go = extension.go.as_deref().map(go_package);
    let mut columns = 5;
    if go.is_some() {
        out.push_str(" Go |");
        columns += 1;
    }
    if extension.npm.is_some() {
        out.push_str(" TypeScript |");
        columns += 1;
    }
    if extension.csharp.is_some() {
        out.push_str(" C# |");
        columns += 1;
    }
    let _ = writeln!(out, " What it means |\n|{}", "---|".repeat(columns));
    for value in &one.values {
        let mut cells = vec![
            value.name.clone(),
            format!("`{}`", rust_binding::enum_value(&one.name, &value.name)),
            format!(
                "`{}::{}::{}`",
                extension.prefix(),
                cpp::name(&one.name),
                cpp::name(&value.name)
            ),
            format!("`{}`", python::enum_value(&one.name, &value.name)),
        ];
        cells.extend(go.map(|package| format!("`{package}.{}`", constant(&one.name, &value.name))));
        let typed = extension.npm.as_ref();
        cells.extend(typed.map(|_| format!("`\"{}\"`", kebab(&value.name))));
        let csharp = extension.csharp.as_ref();
        cells.extend(csharp.map(|_| format!("`{}.{}`", one.name, cs_name(&value.name))));
        cells.push(text::plain(&value.doc));
        let cells: Vec<_> = cells.iter().map(String::as_str).collect();
        row(out, &cells);
    }
}
