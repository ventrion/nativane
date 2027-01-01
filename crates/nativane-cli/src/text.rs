//! What is printed. Everything an application says passes through here, so that
//! it cannot drive the terminal.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::sync::LazyLock;

use nativane_inspect::protocol::{Defect, FoundIssue, Node, Pixels, PropertyValue, Row, Tree};
use regex_syntax::hir::{Class, ClassUnicode, Hir, HirKind};

use crate::Front;

/// Whether a character is written as an escape, because it has no visible shape
/// of its own or steers what is around it. Unicode's properties decide: the
/// categories C (controls, format characters, unassigned, private use) and Z
/// (separators and spaces) apart from U+0020, and what is to be ignored by
/// default, such as fillers and variation selectors.
fn is_unsafe(c: char) -> bool {
    static UNSAFE: LazyLock<ClassUnicode> = LazyLock::new(|| {
        let pattern = r"[[\p{C}\p{Z}\p{Default_Ignorable_Code_Point}]--\x20]";
        match regex_syntax::parse(pattern).map(Hir::into_kind) {
            Ok(HirKind::Class(Class::Unicode(class))) => class,
            // The pattern is a constant, and whatever is printed reads it.
            _ => unreachable!("{pattern} is a class of characters"),
        }
    });
    let found = UNSAFE.ranges().binary_search_by(|range| {
        if range.end() < c {
            Ordering::Less
        } else if range.start() > c {
            Ordering::Greater
        } else {
            Ordering::Equal
        }
    });
    found.is_ok()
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
pub(crate) fn argument(target: &str) -> String {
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
            // Byte by byte, as `\u` means another thing in each locale.
            c if is_unsafe(c) => {
                for byte in c.encode_utf8(&mut [0; 4]).bytes() {
                    let _ = write!(out, "\\x{byte:02x}");
                }
            }
            c => out.push(c),
        }
    }
    out.push('\'');
    out
}

/// A target as the argument of a tool takes it: as it is, or as a JSON string
/// if a line could not tell where it ends or what is in it.
fn tool_argument(target: &str) -> String {
    let is_plain = |c: char| !matches!(c, ' ' | '"' | '\\') && !is_unsafe(c);
    if !target.is_empty() && target.chars().all(is_plain) {
        return target.into();
    }
    let mut out = String::from("\"");
    for c in target.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if is_unsafe(c) => json_escape(&mut out, c),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The `\u` escape of JSON, which writes a character beyond the first plane as
/// two halves.
fn json_escape(out: &mut String, c: char) {
    for unit in c.encode_utf16(&mut [0; 2]) {
        let _ = write!(out, "\\u{unit:04x}");
    }
}

/// A target as the one who reads it gives it back.
pub(crate) fn target_argument(front: Front, target: &str) -> String {
    match front {
        Front::Command => argument(target),
        Front::Tools => tool_argument(target),
    }
}

/// A path as an argument. For the command one that starts like an option gets
/// the slash that marks a path.
pub(crate) fn path_argument(front: Front, path: &str) -> String {
    if front == Front::Command && path.starts_with('-') {
        argument(&format!("/{path}"))
    } else {
        target_argument(front, path)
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
            c if is_unsafe(c) => json_escape(&mut out, c),
            c => out.push(c),
        }
    }
    out.push('\n');
    out
}

/// What the tree tells about how to print a single node.
#[derive(Debug, Default)]
pub(crate) struct Targets {
    /// The ids that name their node alone, by the path of that node. An id is
    /// the shorter and more telling target.
    ids: HashMap<String, String>,
    /// Whether the platform shows one window inside something else, such as a
    /// page, which decides the size of a Window.
    is_embedded: bool,
    /// Who the targets are printed for.
    front: Front,
}

impl Targets {
    /// Without a tree, every node is named by its path.
    pub(crate) fn unknown(front: Front) -> Targets {
        Targets {
            front,
            ..Targets::default()
        }
    }

    pub(crate) fn new(tree: &Tree, front: Front) -> Targets {
        let mut nodes = Vec::new();
        let mut left: Vec<&Node> = tree.roots.iter().collect();
        while let Some(node) = left.pop() {
            nodes.push(node);
            left.extend(&node.children);
            left.extend(node.context_menu.as_deref());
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
                && !id.starts_with('/')
                && !(front == Front::Command && id.starts_with('-'))
                && !id.chars().any(is_unsafe)
                && !is_path
        });
        let ids = ids.map(|node| (node.path.clone(), node.id.clone()));
        let mut capabilities = tree.capabilities.iter();
        Targets {
            ids: ids.collect(),
            is_embedded: !capabilities.any(|capability| capability == "multiple_windows"),
            front,
        }
    }

    /// The target to print for a node.
    pub(crate) fn of(&self, id: &str, path: &str) -> String {
        match self.ids.get(path) {
            Some(own) if own == id => target_argument(self.front, id),
            _ => path_argument(self.front, path),
        }
    }
}

/// A line for each node, indented by its depth.
pub(crate) fn subtree(out: &mut String, node: &Node, targets: &Targets, all_properties: bool) {
    let mut left = vec![(node, 0, "")];
    // By the path of its node. A row of a List has a line for that already.
    let mut keys: HashMap<&str, &str> = HashMap::new();
    while let Some((node, depth, note)) = left.pop() {
        out.extend(std::iter::repeat_n("  ", depth));
        out.push_str(&line(node, targets, all_properties));
        if let Some(key) = keys.get(node.path.as_str()) {
            out.push_str(&format!("  row={}", quoted(key)));
        }
        // A Menu that is asked for shows what is in it, any other is one line.
        if node.kind == "Menu" && depth > 0 {
            let items = node.children.iter();
            let count = items.filter(|item| item.kind != "Separator").count();
            let s = if count == 1 { "" } else { "s" };
            let _ = writeln!(out, "  ({note}{count} item{s})");
            continue;
        }
        out.push('\n');
        for part in &node.parts {
            out.extend(std::iter::repeat_n("  ", depth + 1));
            let [x, y, width, height]: [Pixels; 4] = part.frame.into();
            let (name, text) = (quoted(&part.name), quoted(&part.text));
            let _ = writeln!(out, "part {name}: {text}  {x},{y} {width}x{height}");
        }
        if node.more_parts > 0 {
            out.extend(std::iter::repeat_n("  ", depth + 1));
            let _ = writeln!(out, "{} more parts", node.more_parts);
        }
        for row in node.rows.iter().flat_map(|rows| &rows.shown) {
            if let Some(path) = &row.node {
                keys.insert(path.as_str(), row.key.as_str());
                continue;
            }
            out.extend(std::iter::repeat_n("  ", depth + 1));
            out.push_str(&self::row(row));
            out.push('\n');
        }
        let children = node.children.iter().rev();
        left.extend(children.map(|child| (child, depth + 1, "")));
        let menu = node.context_menu.as_deref();
        left.extend(menu.map(|menu| (menu, depth + 1, "context menu, ")));
    }
}

/// The key and the texts of a row, which is no node, so nothing stands for it as a target.
fn row(row: &Row) -> String {
    let texts: Vec<_> = row.cells.iter().map(|text| quoted(text)).collect();
    let selected = if row.selected { "  selected" } else { "" };
    // Without texts until they have come.
    let colon = if texts.is_empty() { "" } else { ": " };
    format!(
        "row {}{colon}{}{selected}",
        quoted(&row.key),
        texts.join(", ")
    )
}

/// Target, kind, content of a NativeHost, the name that a Label gives, text or value, frame as `x,y widthxheight`, and states; with
/// `all_properties` also the other properties that differ from the default.
pub(crate) fn line(node: &Node, targets: &Targets, all_properties: bool) -> String {
    let given = |name| match node.properties.get(name) {
        Some(PropertyValue::String(text)) if !text.is_empty() => Some(text),
        _ => None,
    };
    // What the application calls the widget says more than its class.
    let kind_name = given("kind_name").filter(|_| node.kind == "NativeHost");
    let mut parts = vec![targets.of(&node.id, &node.path)];
    match kind_name.map(|name| visible(name)) {
        // One word, or it would look like something else on the line.
        Some(name) if !name.contains(' ') => parts.push(name),
        Some(name) => parts.push(quoted(&name)),
        None => parts.push(visible(&node.kind)),
    }
    if let Some(content) = &node.content
        && kind_name.is_none()
    {
        parts.push(format!("content={}", quoted(content)));
    }
    if kind_name.is_some() {
        parts.extend(given("accessible_label").map(|label| quoted(label)));
    }
    let owner = node.owner.as_ref();
    parts.extend(owner.map(|owner| format!("owner={}", targets.of("", owner))));
    let name = node.name.as_deref().map(quoted);
    parts.extend(name.map(|name| format!("name={name}")));
    let with_title = ["Window", "Dialog", "Message", "OpenDialog", "SaveDialog"];
    let text = if with_title.contains(&node.kind.as_str()) {
        "title"
    } else {
        "text"
    };
    if let Some(text) = node.properties.get(text) {
        parts.push(value(text));
    }
    // The buttons by the names that `click` takes, and only those that there are.
    let of_question: &[&str] = match node.kind.as_str() {
        "Message" => &["text", "confirm", "reject", "cancel"],
        // What can be answered.
        "OpenDialog" => &["extensions", "multiple", "folder"],
        "SaveDialog" => &["extensions", "file_name"],
        _ => &[],
    };
    for name in of_question {
        let empty = PropertyValue::String(String::new());
        let given = node.properties.get(*name).filter(|text| **text != empty);
        parts.extend(given.map(|text| format!("{name}={}", value(text))));
    }
    if let Some(content) = node.properties.get("value") {
        parts.push(format!("value={}", value(content)));
    }
    let selection = node.properties.get("selection");
    let selection = selection.filter(|keys| **keys != PropertyValue::Strings(Vec::new()));
    for (name, set) in [
        ("selection", selection),
        ("sort", node.properties.get("sort")),
        ("shortcut", node.properties.get("shortcut")),
        ("role", node.properties.get("role")),
    ] {
        parts.extend(set.map(|set| format!("{name}={}", value(set))));
    }
    if all_properties {
        // Those that are on the line already. `enabled` and `visible` are
        // not among them: the states `disabled` and `hidden` also come from a
        // parent, and these say that the node itself is off.
        let shown = [
            "id",
            "value",
            "checked",
            "selection",
            "sort",
            "shortcut",
            "role",
            text,
        ];
        let others = node.properties.iter();
        let others = others.filter(|(name, _)| {
            let is_told =
                kind_name.is_some() && ["kind_name", "accessible_label"].contains(&&***name);
            !shown.contains(&name.as_str()) && !of_question.contains(&name.as_str()) && !is_told
        });
        parts.extend(others.map(|(name, set)| format!("{}={}", visible(name), value(set))));
    }
    if let Some(rows) = &node.rows {
        let last = (rows.first + rows.shown.len()).checked_sub(1);
        let shown = last.filter(|_| !rows.shown.is_empty());
        let shown = shown.map(|last| format!(", {}-{last} shown", rows.first));
        parts.push(format!("{} rows{}", rows.count, shown.unwrap_or_default()));
    }
    if let Some(frame) = node.frame {
        let [x, y, width, height]: [Pixels; 4] = frame.into();
        parts.push(format!("{x},{y} {width}x{height}"));
    }
    let sized_by_platform = targets.is_embedded && has_another_size(node);
    let checked = node.properties.get("checked") == Some(&PropertyValue::Bool(true));
    // What is in a menu never has a frame. No id of a root has a slash in it.
    let is_in_menu = node.path.contains("/menu[");
    let states = [
        (sized_by_platform, "sized-by-platform"),
        (checked, "checked"),
        (node.focused, "focused"),
        (!node.enabled, "disabled"),
        (!node.visible, "hidden"),
        (node.out_of_view, "out-of-view"),
        (
            node.visible && node.frame.is_none() && !is_in_menu,
            "not-shown",
        ),
    ];
    let states = states.into_iter().filter(|(is, _)| *is);
    parts.extend(states.map(|(_, state)| state.to_string()));
    parts.join("  ")
}

/// Whether a Window is not as wide or high as the application asks for.
fn has_another_size(node: &Node) -> bool {
    let Some(frame) = node.frame.filter(|_| node.kind == "Window") else {
        return false;
    };
    let [_, _, width, height]: [Pixels; 4] = frame.into();
    // The tolerance that issues have.
    let differs = |property, actual: Pixels| match node.properties.get(property) {
        Some(PropertyValue::Number(asked)) => (asked - actual.0).abs() > 1.0,
        _ => false,
    };
    differs("width", width) || differs("height", height)
}

/// How many texts of a list are shown; `--json` has all.
const MOST_TEXTS: usize = 12;

fn value(value: &PropertyValue) -> String {
    match value {
        PropertyValue::Bool(value) => value.to_string(),
        PropertyValue::Number(value) => value.to_string(),
        PropertyValue::String(value) => quoted(value),
        PropertyValue::Insets([top, right, bottom, left]) => {
            format!("[{top},{right},{bottom},{left}]")
        }
        PropertyValue::Bytes { bytes } => format!("<{bytes} bytes>"),
        PropertyValue::Strings(texts) => {
            let shown = texts.iter().take(MOST_TEXTS).map(|text| quoted(text));
            let more = texts.len().saturating_sub(MOST_TEXTS);
            let more = (more > 0).then(|| format!("... {more} more"));
            let shown: Vec<_> = shown.chain(more).collect();
            format!("[{}]", shown.join(","))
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
        Defect::DuplicateShortcut { .. } => "duplicate_shortcut",
        Defect::BrokenImage => "broken_image",
        Defect::WrongParts => "wrong_parts",
        Defect::MissingAccessibleName => "missing_accessible_name",
        Defect::FrameMismatch { .. } => "frame_mismatch",
    };
    let target = targets.of(&found.id, &found.path);
    format!("{target}  {kind}  {}\n", visible(&found.issue.message))
}
