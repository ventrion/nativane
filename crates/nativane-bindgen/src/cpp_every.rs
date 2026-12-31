//! Generator for the interface `every` of the C++ program of the suite for
//! bindings, from [`samples`](crate::samples).

use std::fmt::Write as _;

use crate::cpp::{HEADER, name};
use crate::samples::{
    OWNER, PART, RECORD_KEYS, REFERRED, Sample, SampleEvent, SampleNode, WINDOW, every,
};
use crate::{Spec, Type};

/// Generates `every.hpp` of the program.
pub fn generate(spec: &Spec) -> String {
    let mut out = format!(
        "{HEADER}//\n// The scenario `every`: a node of each kind with each property and event, and one\n\
         // for each value of an enum.\n\
         #ifndef EVERY_HPP\n#define EVERY_HPP\n\n#include <array>\n#include <cstddef>\n\n#include <nativane.hpp>\n\n#include \"log.hpp\"\n\n\
         inline void every(nativane::ui ui)\n{{\n    const event_log log(ui);\n    \
         const auto all = ui.column();\n"
    );
    for node in &every(spec) {
        let made = call_chain(node);
        let _ = match (node.id == WINDOW, node.is_window) {
            (true, _) => writeln!(out, "    {made}\n        .child(all);"),
            (false, true) if node.is_opened => writeln!(out, "    {made}\n        .open(owner);"),
            (false, true) if node.id == OWNER => writeln!(out, "    const auto owner = {made};"),
            (false, true) => writeln!(out, "    {made};"),
            (false, false) if node.id == REFERRED => writeln!(
                out,
                "    const auto {REFERRED} = {made};\n    all.child({REFERRED});"
            ),
            (false, false) => writeln!(out, "    all.child({made});"),
        };
    }
    out.push_str("    all.child(log.label());\n}\n\n#endif\n");
    out
}

/// The call that makes a node, with those of its methods.
fn call_chain(node: &SampleNode) -> String {
    let mut out = format!("ui.{}().id({})", name(&node.kind), text(&node.id));
    for (property, value) in &node.sets {
        let _ = write!(out, "\n        .{}({})", name(property), literal(value));
    }
    for event in &node.events {
        out.push_str(&handler(&node.id, event));
    }
    for part in &node.parts {
        let _ = write!(out, "\n        .child({})", call_chain(part));
    }
    if let Some(columns) = node.columns_of_records() {
        let keys = crate::samples::list(&RECORD_KEYS.map(String::from), text);
        let _ = write!(
            out,
            "\n        .records(\n            ui.records(std::vector<std::string>{{{keys}}}, \
             [](const std::string& key) {{ return key; }}),\n            \
             [](const std::string& key) {{ return std::vector<std::string>({columns}, key); }})"
        );
    }
    if node.has_rows_of_records() {
        let keys = crate::samples::list(&RECORD_KEYS.map(String::from), text);
        let _ = write!(
            out,
            "\n        .records(\n            ui.records(std::vector<std::string>{{{keys}}}, \
             [](const std::string& key) {{ return key; }}),\n            \
             [=](const nativane::signal<std::string>& key) {{ return ui.label().text(key); }})"
        );
    }
    if node.has_a_part() {
        let _ = write!(
            out,
            "\n        .parts([] {{ return std::vector<nativane::part>{{{{{}, \"text\", {{1, 2, 3, 4}}}}}}; }})",
            text(PART)
        );
    }
    out
}

fn handler(id: &str, event: &SampleEvent) -> String {
    let of = &event.name;
    match &event.payload {
        None => format!("\n        .on_{of}([=] {{ log.event(\"{id}\", \"{of}\"); }})"),
        Some(Type::String) => format!(
            "\n        .on_{of}([=](const std::string& value) {{ log.event(\"{id}\", \"{of}\", value); }})"
        ),
        Some(Type::Bool) => {
            format!(
                "\n        .on_{of}([=](bool value) {{ log.event(\"{id}\", \"{of}\", value); }})"
            )
        }
        Some(Type::F64) => {
            format!(
                "\n        .on_{of}([=](double value) {{ log.event(\"{id}\", \"{of}\", value); }})"
            )
        }
        Some(Type::Strings) => format!(
            "\n        .on_{of}([=](const std::vector<std::string>& value) {{ log.event(\"{id}\", \"{of}\", value); }})"
        ),
        // The compiler asks for a way to write it, when there is one.
        Some(ty) => format!("\n#error no way to log a payload of {ty:?}\n"),
    }
}

/// A value as C++ code.
fn literal(value: &Sample) -> String {
    match value {
        Sample::Bool(value) => value.to_string(),
        // A whole number as such, as an application would write it.
        Sample::Number(value) | Sample::Uniform(value) => value.to_string(),
        Sample::Text(value) => text(value),
        Sample::Texts(texts) => format!("{{{}}}", crate::samples::list(texts, text)),
        Sample::Bytes(bytes) => {
            let all: Vec<_> = bytes.iter().map(|b| format!("std::byte{{{b}}}")).collect();
            format!("std::array{{{}}}", all.join(", "))
        }
        Sample::Referred => REFERRED.into(),
        Sample::Auto => "nativane::length::auto_".into(),
        Sample::Insets([t, r, b, l]) => format!("nativane::insets{{{t}, {r}, {b}, {l}}}"),
        Sample::Enum(of, value) => format!("nativane::{}::{}", name(of), name(value)),
    }
}

/// A text as C++ code: what is not ASCII as it is, since the source is UTF-8.
fn text(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}
