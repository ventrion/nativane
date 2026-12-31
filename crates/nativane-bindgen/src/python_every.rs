//! Generator for the interface `every` of the program in Python for the suite
//! for bindings, from [`samples`](crate::samples).

use std::fmt::Write as _;

use crate::Spec;
use crate::python::{HEADER, method, string};
use crate::samples::{
    OWNER, PART, RECORD_KEYS, REFERRED, Sample, SampleEvent, SampleNode, WINDOW, every,
};

/// Generates `every.py` of the program.
pub fn generate(spec: &Spec) -> String {
    let mut enums: Vec<&str> = spec.enums.iter().map(|e| e.name.as_str()).collect();
    enums.extend(["Insets", "Length", "Part", "Rect", "Ui"]);
    enums.sort_unstable();
    let mut out = format!(
        "{HEADER}\"\"\"The scenario `every`: a node of each kind with each property and event, and one\n\
         for each value of an enum.\"\"\"\n\n\
         from log import Log\n\n\
         from nativane import {}\n\n\n\
         def every(ui: Ui) -> None:\n    \
         log = Log(ui)\n    \
         everything = ui.column()\n",
        enums.join(", "),
    );
    for node in &every(spec) {
        let is_first = node.id == WINDOW;
        let open = match node.is_window {
            true if node.id == OWNER => "owner = (",
            true => "(",
            false if node.id == REFERRED => "referred = (",
            false => "everything.child(",
        };
        let _ = write!(out, "    {open}\n        ui.{}()\n", method(&node.kind));
        for line in methods(node) {
            let _ = writeln!(out, "        {line}");
        }
        if is_first {
            out.push_str("        .child(everything)\n");
        }
        if node.is_opened {
            out.push_str("        .open(owner)\n");
        }
        out.push_str("    )\n");
        if node.id == REFERRED {
            let _ = writeln!(out, "    everything.child({REFERRED})");
        }
    }
    out.push_str("    everything.child(log.label())\n");
    out
}

/// The calls of the methods of a node.
fn methods(node: &SampleNode) -> Vec<String> {
    let mut calls = vec![format!(".id({})", string(&node.id))];
    let sets = node.sets.iter();
    calls
        .extend(sets.map(|(property, value)| format!(".{}({})", method(property), literal(value))));
    calls.extend(node.events.iter().map(|event| handler(&node.id, event)));
    for part in &node.parts {
        let lines: Vec<_> = methods(part)
            .iter()
            .map(|call| format!("\n            {call}"))
            .collect();
        let (kind, lines) = (method(&part.kind), lines.concat());
        calls.push(format!(
            ".child(\n            ui.{kind}(){lines}\n        )"
        ));
    }
    if let Some(columns) = node.columns_of_records() {
        let keys = crate::samples::list(&RECORD_KEYS.map(String::from), string);
        calls.push(format!(
            ".records(\n            ui.records([{keys}], str), lambda key: [key] * {columns}\n        )"
        ));
    }
    if node.has_rows_of_records() {
        let keys = crate::samples::list(&RECORD_KEYS.map(String::from), string);
        calls.push(format!(
            ".records(\n            ui.records([{keys}], str), lambda key: ui.label().text(key)\n        )"
        ));
    }
    if node.has_a_part() {
        calls.push(format!(
            ".parts(lambda: [Part({}, \"text\", Rect(1, 2, 3, 4))])",
            string(PART)
        ));
    }
    calls
}

fn handler(id: &str, event: &SampleEvent) -> String {
    let name = &event.name;
    match &event.payload {
        None => format!(".on_{name}(lambda: log.event(\"{id}\", \"{name}\"))"),
        // The log knows how to write a value of each type, or fails.
        Some(_) => {
            format!(
                ".on_{name}(\n            lambda value: log.event_with(\"{id}\", \"{name}\", value)\n        )"
            )
        }
    }
}

/// A value as code.
fn literal(value: &Sample) -> String {
    match value {
        Sample::Bool(true) => "True".into(),
        Sample::Bool(false) => "False".into(),
        // A whole number as such, as an application would write it.
        Sample::Number(value) | Sample::Uniform(value) => value.to_string(),
        Sample::Text(value) => string(value),
        Sample::Texts(texts) => format!("[{}]", crate::samples::list(texts, string)),
        Sample::Bytes(bytes) => format!("bytes({bytes:?})"),
        Sample::Referred => REFERRED.into(),
        Sample::Auto => "Length.AUTO".into(),
        Sample::Insets([t, r, b, l]) => format!("Insets({t}, {r}, {b}, {l})"),
        Sample::Enum(name, value) => format!("{name}.{}", value.to_uppercase()),
    }
}
