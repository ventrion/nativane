//! Generator for the interface `every` of the Rust program of the suite for
//! bindings, from [`samples`](crate::samples). The generator of another binding
//! does the same in its language.

use std::fmt::Write as _;
use std::io;

use crate::rust::{HEADER, pascal, rustfmt, snake};
use crate::samples::{PART, RECORD_KEYS, REFERRED, Sample, SampleEvent, SampleNode, every};
use crate::{Spec, Type};

/// Generates `every.rs` of the program, formatted by `rustfmt`.
pub fn generate(spec: &Spec) -> io::Result<String> {
    rustfmt(&source(spec))
}

/// The unformatted source.
fn source(spec: &Spec) -> String {
    let nodes = every(spec);
    let mut enums: Vec<&str> = spec.enums.iter().map(|e| e.name.as_str()).collect();
    enums.sort_unstable();
    let mut out = format!(
        "{HEADER}\n\
         //! The scenario `every`: a node of each kind with each property and event, and\n\
         //! one for each value of an enum.\n\n\
         use nativane::{{{}, Insets, Length, Part, Rect, Ui}};\n\
         use nativane_conformance::Log;\n\n\
         pub(crate) fn every(ui: Ui) {{\n\
         let log = Log::new(ui);\n\
         let all = ui.column();\n",
        enums.join(", "),
    );
    for node in &nodes {
        let made = call_chain(node);
        if node.id == crate::samples::WINDOW {
            let _ = writeln!(out, "{made}.child(all);");
        } else if node.is_opened {
            let _ = writeln!(out, "{made}.open(owner);");
        } else if node.id == crate::samples::OWNER {
            let _ = writeln!(out, "let owner = {made};");
        } else if node.id == REFERRED {
            let _ = writeln!(out, "let {REFERRED} = {made}; all.child({REFERRED});");
        } else if node.is_window {
            let _ = writeln!(out, "{made};");
        } else {
            let _ = writeln!(out, "all.child({made});");
        }
    }
    out.push_str("all.child(log.label());\n}\n");
    out
}

/// The call that makes a node, with those of its methods.
fn call_chain(node: &SampleNode) -> String {
    let mut out = format!("ui.{}().id({:?})", snake(&node.kind), node.id);
    for (property, value) in &node.sets {
        let _ = write!(out, ".{property}({})", literal(value));
    }
    for event in &node.events {
        out.push_str(&handler(&node.id, event));
    }
    for part in &node.parts {
        let _ = write!(out, ".child({})", call_chain(part));
    }
    if let Some(columns) = node.columns_of_records() {
        let cells = vec!["key.clone()"; columns].join(", ");
        let _ = write!(
            out,
            ".records(ui.records({RECORD_KEYS:?}.map(String::from), |key: &String| key.clone()), \
             |key: &String| [{cells}])"
        );
    }
    if node.has_rows_of_records() {
        let _ = write!(
            out,
            ".records(ui.records({RECORD_KEYS:?}.map(String::from), |key: &String| key.clone()), \
             move |key| ui.label().text(key))"
        );
    }
    if node.has_a_part() {
        let _ = write!(
            out,
            ".parts(|| vec![Part {{ name: {PART:?}.into(), text: \"text\".into(), \
             frame: Rect {{ x: 1.0, y: 2.0, width: 3.0, height: 4.0 }} }}])"
        );
    }
    out
}

fn handler(id: &str, event: &SampleEvent) -> String {
    let name = &event.name;
    match &event.payload {
        None => format!(".on_{name}(move || log.event({id:?}, {name:?}))"),
        Some(Type::String | Type::Bool | Type::F64) => {
            format!(".on_{name}(move |value| log.event_with({id:?}, {name:?}, value))")
        }
        // The compiler asks for a way to write it, when there is one.
        Some(Type::Strings) => {
            format!(".on_{name}(move |keys| log.event_with({id:?}, {name:?}, keys.join(\" \")))")
        }
        Some(ty) => format!("compile_error!(\"no way to log a payload of {ty:?}\")"),
    }
}

/// A value as Rust code.
fn literal(value: &Sample) -> String {
    match value {
        Sample::Bool(value) => value.to_string(),
        // A whole number as such, as an application would write it.
        Sample::Number(value) | Sample::Uniform(value) => value.to_string(),
        Sample::Text(value) => format!("{value:?}"),
        Sample::Texts(texts) => format!("{texts:?}"),
        Sample::Bytes(bytes) => format!("{bytes:?}"),
        Sample::Referred => REFERRED.into(),
        Sample::Auto => "Length::AUTO".into(),
        Sample::Insets([t, r, b, l]) => format!("Insets::new({t:?}, {r:?}, {b:?}, {l:?})"),
        Sample::Enum(name, value) => format!("{name}::{}", pascal(value)),
    }
}
