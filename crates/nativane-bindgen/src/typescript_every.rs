//! Generator for the interface `every` of the program in TypeScript for the
//! suite for bindings, from [`samples`](crate::samples).

use std::fmt::Write as _;

use crate::Spec;
use crate::samples::{
    OWNER, PART, RECORD_KEYS, REFERRED, Sample, SampleEvent, SampleNode, WINDOW, every, list,
};
use crate::typescript::{HEADER, kebab, name};

/// Generates `every.ts` of the program.
pub fn generate(spec: &Spec) -> String {
    let mut out = format!(
        "{HEADER}\n\
         // The scenario `every`: a node of each kind with each property and event, and one\n\
         // for each value of an enum.\n\n\
         import type {{ Ui }} from \"nativane\";\n\n\
         import {{ Log }} from \"./log.ts\";\n\n\
         export function every(ui: Ui): void {{\n  \
         const log = new Log(ui);\n  \
         const everything = ui.column();\n"
    );
    for node in &every(spec) {
        let open = match node.is_window {
            true if node.id == OWNER => "const owner = ",
            true => "",
            false if node.id == REFERRED => "const referred = ",
            false => "everything.child(",
        };
        let indent = if open.ends_with('(') { "    " } else { "  " };
        let start = if open.ends_with('(') {
            format!("  {open}\n{indent}")
        } else {
            format!("  {open}")
        };
        let _ = write!(out, "{start}ui.{}()", name(&node.kind));
        for call in methods(node) {
            let call = call.replace('\n', &format!("\n{indent}  "));
            let _ = write!(out, "\n{indent}  {call}");
        }
        if node.id == WINDOW {
            let _ = write!(out, "\n{indent}  .child(everything)");
        }
        if node.is_opened {
            let _ = write!(out, "\n{indent}  .open({OWNER})");
        }
        out.push_str(if open.ends_with('(') {
            ",\n  );\n"
        } else {
            ";\n"
        });
        if node.id == REFERRED {
            let _ = writeln!(out, "  everything.child({REFERRED});");
        }
    }
    out.push_str("  everything.child(log.label());\n}\n");
    out
}

/// The calls of the methods of a node.
fn methods(node: &SampleNode) -> Vec<String> {
    let mut calls = vec![format!(".id({})", string(&node.id))];
    let sets = node.sets.iter();
    calls.extend(sets.map(|(property, value)| format!(".{}({})", name(property), literal(value))));
    calls.extend(node.events.iter().map(|event| handler(&node.id, event)));
    for part in &node.parts {
        let calls_of_it: String = methods(part)
            .iter()
            .map(|call| format!("\n    {}", call.replace('\n', "\n    ")))
            .collect();
        let kind = name(&part.kind);
        calls.push(format!(".child(\n  ui.{kind}(){calls_of_it},\n)"));
    }
    let keys = list(&RECORD_KEYS.map(String::from), string);
    let records = format!("ui.records([{keys}], (key: string) => key)");
    if let Some(columns) = node.columns_of_records() {
        let texts = vec!["key"; columns].join(", ");
        calls.push(format!(".records({records}, (key) => [{texts}])"));
    }
    if node.has_rows_of_records() {
        calls.push(format!(
            ".records({records}, (key) => ui.label().text(key))"
        ));
    }
    if node.has_a_part() {
        calls.push(format!(
            ".parts(() => [\n  {{ name: {}, text: \"text\", frame: {{ x: 1, y: 2, width: 3, height: 4 }} }},\n])",
            string(PART)
        ));
    }
    calls
}

fn handler(id: &str, event: &SampleEvent) -> String {
    let method = name(&format!("on_{}", event.name));
    let event_name = &event.name;
    match &event.payload {
        None => format!(".{method}(() => log.event(\"{id}\", \"{event_name}\"))"),
        // The log knows how to write a value of each type, or does not compile.
        Some(_) => {
            format!(".{method}((value) => log.eventWith(\"{id}\", \"{event_name}\", value))")
        }
    }
}

/// A text as a literal.
fn string(text: &str) -> String {
    format!("{text:?}")
}

/// A value as code.
fn literal(value: &Sample) -> String {
    match value {
        Sample::Bool(value) => value.to_string(),
        Sample::Number(value) | Sample::Uniform(value) => value.to_string(),
        Sample::Text(value) => string(value),
        Sample::Texts(texts) => format!("[{}]", list(texts, string)),
        Sample::Bytes(bytes) => format!("Uint8Array.of({})", join(bytes)),
        Sample::Referred => REFERRED.into(),
        Sample::Auto => string("auto"),
        Sample::Insets(sides) => format!("[{}]", join(sides)),
        Sample::Enum(_, value) => string(&kebab(value)),
    }
}

fn join<T: ToString>(values: &[T]) -> String {
    let values: Vec<_> = values.iter().map(ToString::to_string).collect();
    values.join(", ")
}
