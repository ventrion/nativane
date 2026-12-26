//! What is printed. Everything an application says passes through here, so that
//! it cannot drive the terminal.

use std::collections::{HashMap, HashSet};
use std::fmt::Write;

use nativane_inspect::protocol::{Defect, FoundIssue, Node, Pixels, PropertyValue};

/// Whether a character does more to a terminal than show itself: controls, the
/// separators of lines and paragraphs, and what reorders the text around it.
fn is_unsafe(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{2028}' | '\u{2029}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

fn escape(out: &mut String, c: char) {
    match c {
        '\n' => out.push_str("\\n"),
        '\r' => out.push_str("\\r"),
        '\t' => out.push_str("\\t"),
        c if is_unsafe(c) => out.extend(c.escape_unicode()),
        c => out.push(c),
    }
}

/// Text on one line, with the unsafe characters written out.
pub(crate) fn visible(text: &str) -> String {
    let mut out = String::new();
    text.chars().for_each(|c| escape(&mut out, c));
    out
}

/// A text in quotes, which shows where it starts and ends.
pub(crate) fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        if matches!(c, '"' | '\\') {
            out.push('\\');
        }
        escape(&mut out, c);
    }
    out.push('"');
    out
}

/// A target as a shell takes it back: as it is, in single quotes, or in the
/// `$'...'` form of bash and zsh if it has unsafe characters.
fn argument(target: &str) -> String {
    let is_plain = |c: char| c.is_ascii_alphanumeric() || "_-./:,+@%".contains(c);
    if !target.is_empty() && target.chars().all(is_plain) {
        return target.into();
    }
    if !target.chars().any(is_unsafe) {
        return format!("'{}'", target.replace('\'', r"'\''"));
    }
    let mut out = String::from("$'");
    for c in target.chars() {
        match c {
            '\'' | '\\' => out.extend(['\\', c]),
            c if is_unsafe(c) && c.is_ascii() => {
                let _ = write!(out, "\\x{:02x}", u32::from(c));
            }
            c if is_unsafe(c) => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('\'');
    out
}

/// A path as an argument. One that starts like an option gets the slash that
/// marks a path.
pub(crate) fn path_argument(path: &str) -> String {
    if path.starts_with('-') {
        argument(&format!("/{path}"))
    } else {
        argument(path)
    }
}

/// The JSON of a result on one line. Nothing but the writing changes: the
/// application leaves some unsafe characters in its strings as they are, and
/// they are escaped here.
pub(crate) fn json_line(json: &str) -> String {
    let mut out = String::with_capacity(json.len() + 1);
    for c in json.chars() {
        match c {
            // Only between the values, where a string cannot have them.
            '\t' | '\r' | '\n' => out.push(' '),
            // All of them are in the first plane.
            c if is_unsafe(c) => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('\n');
    out
}

/// The ids that name their node alone, by the path of that node. An id is the
/// shorter and more telling target.
#[derive(Debug, Default)]
pub(crate) struct Targets(HashMap<String, String>);

impl Targets {
    pub(crate) fn new(roots: &[Node]) -> Targets {
        let mut nodes = Vec::new();
        let mut left: Vec<&Node> = roots.iter().collect();
        while let Some(node) = left.pop() {
            nodes.push(node);
            left.extend(&node.children);
        }
        let mut uses: HashMap<&str, usize> = HashMap::new();
        for node in &nodes {
            *uses.entry(&node.id).or_default() += 1;
        }
        let paths: HashSet<&str> = nodes
            .iter()
            .map(|node| node.path.strip_prefix('/').unwrap_or(&node.path))
            .collect();
        let ids = nodes.iter().filter(|node| {
            let id = node.id.as_str();
            // Another node's path would make the id ambiguous.
            let is_path = id != node.path && paths.contains(id);
            !id.is_empty()
                && uses[id] == 1
                && !id.starts_with(['-', '/'])
                && !id.chars().any(is_unsafe)
                && !is_path
        });
        Targets(
            ids.map(|node| (node.path.clone(), node.id.clone()))
                .collect(),
        )
    }

    /// The target to print for a node.
    fn of(&self, id: &str, path: &str) -> String {
        match self.0.get(path) {
            Some(own) if own == id => argument(id),
            _ => path_argument(path),
        }
    }
}

/// A line for each node, indented by its depth.
pub(crate) fn subtree(out: &mut String, node: &Node, targets: &Targets, all_properties: bool) {
    let mut left = vec![(node, 0)];
    while let Some((node, depth)) = left.pop() {
        out.extend(std::iter::repeat_n("  ", depth));
        out.push_str(&line(node, targets, all_properties));
        out.push('\n');
        left.extend(node.children.iter().rev().map(|child| (child, depth + 1)));
    }
}

/// Target, kind, text or value, frame as `x,y widthxheight`, and states; with
/// `all_properties` also the other properties that differ from the default.
pub(crate) fn line(node: &Node, targets: &Targets, all_properties: bool) -> String {
    let mut parts = vec![targets.of(&node.id, &node.path), visible(&node.kind)];
    let text = if node.kind == "Window" {
        "title"
    } else {
        "text"
    };
    if let Some(text) = node.properties.get(text) {
        parts.push(value(text));
    }
    if let Some(content) = node.properties.get("value") {
        parts.push(format!("value={}", value(content)));
    }
    if all_properties {
        // Those that are on the line already, as a value or as a state.
        let shown = ["id", "value", "checked", "enabled", "visible", text];
        let others = node.properties.iter();
        let others = others.filter(|(name, _)| !shown.contains(&name.as_str()));
        parts.extend(others.map(|(name, set)| format!("{}={}", visible(name), value(set))));
    }
    if let Some(frame) = node.frame {
        let [x, y, width, height]: [Pixels; 4] = frame.into();
        parts.push(format!("{x},{y} {width}x{height}"));
    }
    let checked = node.properties.get("checked") == Some(&PropertyValue::Bool(true));
    let states = [
        (checked, "checked"),
        (node.focused, "focused"),
        (!node.enabled, "disabled"),
        (!node.visible, "hidden"),
        (node.visible && node.frame.is_none(), "not-shown"),
    ];
    let states = states.into_iter().filter(|(is, _)| *is);
    parts.extend(states.map(|(_, state)| state.to_string()));
    parts.join("  ")
}

fn value(value: &PropertyValue) -> String {
    match value {
        PropertyValue::Bool(value) => value.to_string(),
        PropertyValue::Number(value) => value.to_string(),
        PropertyValue::String(value) => quoted(value),
        PropertyValue::Insets([top, right, bottom, left]) => {
            format!("[{top},{right},{bottom},{left}]")
        }
    }
}

/// Target, type and message.
pub(crate) fn issue(found: &FoundIssue, targets: &Targets) -> String {
    let kind = match found.issue.defect {
        Defect::TextClipped { .. } => "text_clipped",
        Defect::Overflow { .. } => "overflow",
        Defect::ZeroSize { .. } => "zero_size",
        Defect::DuplicateId { .. } => "duplicate_id",
        Defect::MissingAccessibleName => "missing_accessible_name",
        Defect::FrameMismatch { .. } => "frame_mismatch",
    };
    let target = targets.of(&found.id, &found.path);
    format!("{target}  {kind}  {}\n", visible(&found.issue.message))
}
