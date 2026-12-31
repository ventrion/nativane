//! Generator for the interface `every` of the Go program of the suite for
//! bindings, from [`samples`](crate::samples).

use std::fmt::Write as _;

use crate::go::{HEADER, constant, name};
use crate::samples::{
    OWNER, PART, RECORD_KEYS, REFERRED, Sample, SampleEvent, SampleNode, WINDOW, every,
};
use crate::{Spec, Type};

/// Generates `every.go` of the program.
pub fn generate(spec: &Spec) -> String {
    let mut out = format!(
        "{HEADER}\npackage main\n\n\
         import nativane \"github.com/ventrion/nativane/bindings/go\"\n\n\
         // every has a node of each kind with each property and event, and one for each value\n\
         // of an enum.\n\
         func every(ui nativane.UI) error {{\n\tlog := newEventLog(ui)\n\tall := ui.Column()\n"
    );
    for (number, node) in every(spec).iter().enumerate() {
        let mut made = call_chain(node);
        // `TableRecords` is a function, and returns the Table.
        if let Some(columns) = node.columns_of_records() {
            let keys = crate::samples::list(&RECORD_KEYS.map(String::from), text);
            let cells = vec!["key"; columns].join(", ");
            let _ = write!(
                out,
                "\ttable{number} := {made}\n\
                 \trecords{number} := nativane.NewRecords(ui, []string{{{keys}}}, \
                 func(key string) string {{ return key }})\n\
                 \tnativane.TableRecords(table{number}, records{number}, \
                 func(key string) []string {{\n\
                 \t\treturn []string{{{cells}}}\n\t}})\n"
            );
            made = format!("table{number}");
        }
        // So is `ListRecords`.
        if node.has_rows_of_records() {
            let keys = crate::samples::list(&RECORD_KEYS.map(String::from), text);
            let _ = write!(
                out,
                "\tlist{number} := {made}\n\
                 \trows{number} := nativane.NewRecords(ui, []string{{{keys}}}, \
                 func(key string) string {{ return key }})\n\
                 \tnativane.ListRecords(list{number}, rows{number}, \
                 func(key nativane.Signal[string]) nativane.Child {{\n\
                 \t\treturn ui.Label().BindText(key)\n\t}})\n"
            );
            made = format!("list{number}");
        }
        let _ = match (node.id == WINDOW, node.is_window) {
            (true, _) => writeln!(out, "\t{made}.\n\t\tChild(all)"),
            (false, true) if node.is_opened => writeln!(out, "\t{made}.\n\t\tOpen(owner)"),
            (false, true) if node.id == OWNER => writeln!(out, "\towner := {made}"),
            (false, true) => writeln!(out, "\t{made}"),
            (false, false) if node.id == REFERRED => {
                writeln!(out, "\t{REFERRED} := {made}\n\tall.Child({REFERRED})")
            }
            // A name for the node keeps the lines as gofmt wants them.
            (false, false) => writeln!(out, "\tall.Child({made})"),
        };
    }
    out.push_str("\tall.Child(log.label())\n\treturn nil\n}\n");
    out
}

/// The call that makes a node, with those of its methods.
fn call_chain(node: &SampleNode) -> String {
    let mut out = format!("ui.{}().ID({:?})", name(&node.kind), node.id);
    for (property, value) in &node.sets {
        let method = match value {
            Sample::Insets(_) => name(property) + "Insets",
            _ => name(property),
        };
        let _ = write!(out, ".\n\t\t{method}({})", literal(value));
    }
    for event in &node.events {
        out.push_str(&handler(&node.id, event));
    }
    if node.has_a_part() {
        let _ = write!(
            out,
            ".\n\t\tParts(func() []nativane.Part {{\n\t\t\treturn []nativane.Part{{{{Name: {}, \
             Text: \"text\", Frame: nativane.Rect{{X: 1, Y: 2, Width: 3, Height: 4}}}}}}\n\t\t}})",
            text(PART)
        );
    }
    for part in &node.parts {
        // One level further in, as gofmt wants it in an argument.
        let part = call_chain(part).replace("\n\t\t", "\n\t\t\t");
        let _ = write!(out, ".\n\t\tChild({part})");
    }
    out
}

fn handler(id: &str, event: &SampleEvent) -> String {
    let (of, method) = (&event.name, name(&event.name));
    match &event.payload {
        None => format!(".\n\t\tOn{method}(func() {{ log.event(\"{id}\", \"{of}\") }})"),
        Some(Type::String) => format!(
            ".\n\t\tOn{method}(func(value string) {{ log.eventWith(\"{id}\", \"{of}\", value) }})"
        ),
        Some(Type::Bool) => format!(
            ".\n\t\tOn{method}(func(value bool) {{ log.eventWith(\"{id}\", \"{of}\", value) }})"
        ),
        Some(Type::F64) => format!(
            ".\n\t\tOn{method}(func(value float64) {{ log.eventWith(\"{id}\", \"{of}\", value) }})"
        ),
        Some(Type::Strings) => format!(
            ".\n\t\tOn{method}(func(value []string) {{ log.eventWith(\"{id}\", \"{of}\", value) }})"
        ),
        // The compiler asks for a way to write it, when there is one.
        Some(ty) => format!(".\n\t\tnoWayToLogAPayloadOf{ty:?}()"),
    }
}

/// A value as Go code.
fn literal(value: &Sample) -> String {
    match value {
        Sample::Bool(value) => value.to_string(),
        // A whole number as such, as an application would write it.
        Sample::Number(value) | Sample::Uniform(value) => value.to_string(),
        Sample::Text(value) => text(value),
        Sample::Texts(texts) => crate::samples::list(texts, text),
        Sample::Bytes(bytes) => {
            let all: Vec<_> = bytes.iter().map(u8::to_string).collect();
            format!("[]byte{{{}}}", all.join(", "))
        }
        Sample::Referred => REFERRED.into(),
        Sample::Auto => "nativane.Auto".into(),
        Sample::Insets([t, r, b, l]) => {
            format!("nativane.Insets{{Top: {t}, Right: {r}, Bottom: {b}, Left: {l}}}")
        }
        Sample::Enum(of, value) => format!("nativane.{}", constant(of, value)),
    }
}

/// A text as Go code: what is not ASCII as it is, since the source is UTF-8.
fn text(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}
