//! Generator for the interface `every` of the Blood program of the suite for
//! bindings, from [`samples`](crate::samples).

use std::fmt::Write as _;

use crate::blood::HEADER;
use crate::rust::{pascal, snake};
use crate::samples::{
    OWNER, RECORD_KEYS, REFERRED, Sample, SampleEvent, SampleNode, WINDOW, every,
};
use crate::{Spec, Type};

/// Generates `every.blood` of the program.
pub fn generate(spec: &Spec) -> String {
    let mut out = format!(
        "{HEADER}namespace conformance\n\n\
         /// Has a node of each kind with each property and event, and one for each value of an\n\
         /// enum.\n\
         fn every(mut ui: nativane.Ui<State, Msg>) needs {{ nativane.Lib }} {{\n    \
         let all = ui.column()\n"
    );
    for node in every(spec) {
        let mut made = call_chain(&node);
        let keys = "{ _s => 2 }, { _s, index => record_key(index) }";
        debug_assert_eq!(
            RECORD_KEYS,
            ["a", "b"],
            "as `record_key` of the program has them"
        );
        if let Some(columns) = node.columns_of_records() {
            let cells = vec!["record_key(index)"; columns].join(", ");
            let _ = write!(
                made,
                "\n        .records(mut ui, {keys}, {{ _s, index => [{cells}] }})"
            );
        }
        if node.has_rows_of_records() {
            let _ = write!(
                made,
                "\n        .records(mut ui, {keys}, {{ move row => Msg.Row {{ row }} }})"
            );
        }
        let _ = match (node.id == WINDOW, node.is_window) {
            (true, _) => writeln!(out, "    let _ = {made}\n        .child(all)"),
            (false, true) if node.is_opened => writeln!(out, "    {made}\n        .open(owner)"),
            (false, true) if node.id == OWNER => writeln!(out, "    let owner = {made}"),
            (false, true) => writeln!(out, "    let _ = {made}"),
            (false, false) if node.id == REFERRED => writeln!(
                out,
                "    let {REFERRED} = {made}\n    let _ = all.child({REFERRED})"
            ),
            (false, false) => writeln!(out, "    let _ = all.child({made})"),
        };
    }
    out.push_str(
        "    let _ = all.child(ui.label().id(\"log\").visible(false)\
         .bind_text(mut ui, { s => s.log.clone() }))\n}\n",
    );
    out
}

/// The call that makes a node, with those of its methods.
fn call_chain(node: &SampleNode) -> String {
    let mut out = format!("ui.{}().id({})", snake(&node.kind), text(&node.id));
    for (property, value) in &node.sets {
        let end = match value {
            Sample::Insets(_) => "_insets",
            _ => "",
        };
        let _ = write!(out, "\n        .{property}{end}({})", literal(value));
    }
    for event in &node.events {
        out.push_str(&handler(&node.id, event));
    }
    for part in &node.parts {
        let _ = write!(out, "\n        .child({})", call_chain(part));
    }
    out
}

fn handler(id: &str, event: &SampleEvent) -> String {
    let name = &event.name;
    let line = format!("{id}.{name}");
    let value = match &event.payload {
        None => {
            return format!("\n        .on_{name}(mut ui, Msg.Log {{ line: \"{line}\" }})");
        }
        Some(Type::Strings) => "${values(value)}",
        Some(Type::F64) => "${whole(value)}",
        Some(_) => "$value",
    };
    let value_is = match &event.payload {
        Some(Type::Strings | Type::String) => "move value",
        _ => "value",
    };
    format!(
        "\n        .on_{name}_for(mut ui, \"{line}\", \
         {{ move line, {value_is} => Msg.Log {{ line: \"$line: {value}\" }} }})"
    )
}

/// A number that Blood takes for an `f64`.
fn number(value: f64) -> String {
    format!("{value:?}")
}

/// A value as Blood code.
fn literal(value: &Sample) -> String {
    match value {
        Sample::Bool(value) => value.to_string(),
        Sample::Number(value) | Sample::Uniform(value) => number(*value),
        Sample::Text(value) => text(value),
        Sample::Texts(texts) => format!("[{}]", crate::samples::list(texts, text)),
        Sample::Bytes(bytes) => {
            let all: Vec<_> = bytes.iter().map(u8::to_string).collect();
            format!("[{}]", all.join(", "))
        }
        Sample::Referred => REFERRED.into(),
        Sample::Auto => "nativane.AUTO".into(),
        Sample::Insets([t, r, b, l]) => format!(
            "nativane.Insets {{ top: {}, right: {}, bottom: {}, left: {} }}",
            number(*t),
            number(*r),
            number(*b),
            number(*l)
        ),
        Sample::Enum(_, value) => format!(".{}", pascal(value)),
    }
}

/// A text as Blood code: what is not ASCII as it is, since the source is UTF-8. A `$` would
/// begin a value.
fn text(value: &str) -> String {
    let value = value.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{}\"", value.replace('$', "$$"))
}
