//! Generator for the interface `every` of the program in C# for the suite for
//! bindings, from [`samples`](crate::samples).

use std::fmt::Write as _;

use crate::Spec;
use crate::csharp::{HEADER, handler_name, name};
use crate::samples::{
    OWNER, PART, RECORD_KEYS, REFERRED, Sample, SampleEvent, SampleNode, WINDOW, every,
};

/// Generates `Every.g.cs` of the program.
pub fn generate(spec: &Spec) -> String {
    let mut out = format!(
        "{HEADER}\n\
         using Nativane;\n\n\
         // The scenario `every`: a node of each kind with each property and event, and one for\n\
         // each value of an enum.\n\
         internal static class Every\n{{\n    \
         internal static void Build(Ui ui)\n    {{\n        \
         var log = new Log(ui);\n        \
         var everything = ui.Column();\n"
    );
    for node in &every(spec) {
        let made = made(node).replace('\n', "\n        ");
        let _ = match (node.is_window, node.id.as_str()) {
            (true, WINDOW) => writeln!(out, "        {made}\n            .Child(everything);"),
            (true, OWNER) => writeln!(out, "        var {OWNER} = {made};"),
            (true, _) if node.is_opened => {
                writeln!(out, "        {made}\n            .Open({OWNER});")
            }
            (true, _) => writeln!(out, "        {made};"),
            (false, REFERRED) => writeln!(
                out,
                "        var {REFERRED} = {made};\n        everything.Child({REFERRED});"
            ),
            (false, _) => {
                let made = made.replace('\n', "\n    ");
                writeln!(out, "        everything.Child(\n            {made});")
            }
        };
    }
    out.push_str("        everything.Child(log.Label());\n    }\n}\n");
    out
}

/// The expression that makes a node, with one line for each of its methods.
fn made(node: &SampleNode) -> String {
    let mut calls = vec![format!("Id({})", string(&node.id))];
    let sets = node.sets.iter();
    calls.extend(sets.map(|(property, value)| format!("{}({})", name(property), literal(value))));
    calls.extend(node.events.iter().map(|event| handler(&node.id, event)));
    for part in &node.parts {
        let part = made(part).replace('\n', "\n    ");
        calls.push(format!("Child(\n    {part})"));
    }
    let keys = list(&RECORD_KEYS.map(String::from));
    let records = format!("ui.Records([{keys}], key => key)");
    if let Some(columns) = node.columns_of_records() {
        let texts = vec!["key"; columns].join(", ");
        calls.push(format!("Records({records}, key => [{texts}])"));
    }
    if node.has_rows_of_records() {
        calls.push(format!("Records({records}, key => ui.Label().Text(key))"));
    }
    if node.has_a_part() {
        calls.push(format!(
            "Parts(() => [new Part({}, \"text\", new Rect(1, 2, 3, 4))])",
            string(PART)
        ));
    }
    let mut out = format!("ui.{}()", name(&node.kind));
    for call in calls {
        let _ = write!(out, "\n    .{}", call.replace('\n', "\n    "));
    }
    out
}

fn handler(id: &str, event: &SampleEvent) -> String {
    let (method, event_name) = (handler_name(&event.name), &event.name);
    match &event.payload {
        None => format!("{method}(() => log.Event(\"{id}\", \"{event_name}\"))"),
        // The log knows how to write a value of each type, or this does not compile.
        Some(_) => format!("{method}(value => log.Event(\"{id}\", \"{event_name}\", value))"),
    }
}

/// A value as code.
fn literal(value: &Sample) -> String {
    match value {
        Sample::Bool(value) => value.to_string(),
        // A whole number as such, as an application would write it.
        Sample::Number(value) | Sample::Uniform(value) => value.to_string(),
        Sample::Text(value) => string(value),
        Sample::Texts(texts) => list(texts),
        Sample::Bytes(bytes) => format!("new byte[] {{ {} }}", join(bytes)),
        Sample::Referred => REFERRED.into(),
        Sample::Auto => "Length.Auto".into(),
        Sample::Insets(sides) => format!("new Insets({})", join(sides)),
        Sample::Enum(of, value) => format!("{of}.{}", name(value)),
    }
}

/// A text as a literal: what is not ASCII as it is, since the source is UTF-8.
fn string(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

fn list(texts: &[String]) -> String {
    let texts: Vec<_> = texts.iter().map(|text| string(text)).collect();
    texts.join(", ")
}

fn join<T: ToString>(values: &[T]) -> String {
    let values: Vec<_> = values.iter().map(ToString::to_string).collect();
    values.join(", ")
}
