//! The texts of a description in the generated files. Everything that a description says
//! about itself goes through one of these, so that no text ends a comment or continues a
//! line. Those of Python are in docstrings, which `crate::python::docstring` escapes.

use std::fmt::Write as _;

use super::shapes::note;
use super::{Call, Extension, Shape};
use crate::KindEvent;

/// Without what a compiler or an editor takes for more than a character of a line:
/// control characters, other line breaks and the marks that turn the direction.
pub(super) fn plain(doc: &str) -> String {
    let odd =
        |c: char| c.is_control() || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    doc.chars().map(|c| if odd(c) { ' ' } else { c }).collect()
}

/// In a comment of C, `/* ... */`, which it cannot end. More lines may follow in it, so what
/// holds for the end of a [`line`] holds here too.
pub(super) fn block(doc: &str) -> String {
    line(doc).replace("*/", "* /").replace("/*", "/ *")
}

/// In a comment to the end of the line, of C++ or Rust. A `\` at the end, also written as
/// a trigraph, would make the next line a part of it in C++.
pub(super) fn line(doc: &str) -> String {
    let mut text = plain(doc);
    let end = text.trim_end();
    if end.ends_with('\\') || end.ends_with("??/") {
        text.push('.');
    }
    text
}

/// In a comment of Go, where `gofmt` would turn two quotes into one of another kind, and
/// an indented line into code.
pub(super) fn go(doc: &str) -> String {
    let text = plain(doc).replace("``", "` `").replace("''", "' '");
    text.trim().to_owned()
}

/// The name and the documentation of the value that an event has of its own. One that
/// is a property has that of the property.
pub(super) fn payload(event: &KindEvent) -> Option<(&str, &str)> {
    let payload = event.payload.as_ref()?;
    payload
        .property
        .is_none()
        .then_some((payload.name.as_str(), payload.doc.as_str()))
}

/// Lines of a comment, each after `mark`: the text, and what is said about each value.
fn comment<'a>(
    doc: &str,
    values: impl Iterator<Item = (&'a str, impl AsRef<str>)>,
    mark: &str,
    safe: fn(&str) -> String,
) -> String {
    let mut out = format!("{mark} {}\n", safe(doc));
    for (name, doc) in values {
        let _ = writeln!(out, "{mark}\n{mark} `{name}`: {}", safe(doc.as_ref()));
    }
    out
}

/// The comment of the method of an event, with its value.
pub(super) fn documented(
    extension: &Extension,
    event: &KindEvent,
    mark: &str,
    safe: fn(&str) -> String,
) -> String {
    let doc = extension.event_doc(&event.name);
    comment(doc, payload(event).into_iter(), mark, safe)
}

/// The comment of the method of a call, with its parameters and results.
pub(super) fn parameters(call: &Call, mark: &str, safe: fn(&str) -> String) -> String {
    comment(&call.doc, fields(call), mark, safe)
}

/// The end of a comment of Go: the text, which is safe already, and what is said about
/// each value.
pub(super) fn documented_go(
    doc: &str,
    values: impl Iterator<Item = (impl AsRef<str>, impl AsRef<str>)>,
) -> String {
    let mut out = format!("{doc}\n");
    for (name, doc) in values {
        let _ = writeln!(out, "//\n// {}: {}", name.as_ref(), go(doc.as_ref()));
    }
    out
}

/// What a call takes, and what it returns.
pub(super) fn fields(call: &Call) -> impl Iterator<Item = (&str, String)> {
    let taken = call.parameters.iter();
    let taken = taken.map(|p| (p.name.as_str(), p.doc.clone()));
    let returned = call.returns.iter();
    taken.chain(returned.map(|r| (r.name.as_str(), format!("Returned. {}", r.doc))))
}

/// The comment of the method of a writer that adds a shape.
pub(super) fn shape(shape: &Shape, mark: &str, safe: fn(&str) -> String) -> String {
    let fields = shape.fields.iter();
    let fields = fields.map(|f| (f.name.as_str(), format!("{}{}", f.doc, note(&f.ty))));
    comment(&shape.doc, fields, mark, safe)
}
