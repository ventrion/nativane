//! The defects that the inspection finds by itself: section 7 of the
//! architecture document.
//!
//! A node that is not shown reports nothing, and a defect is reported once, at
//! the node where it can be corrected.

use std::collections::BTreeMap;

use nativane_core::{ImageFileError, PropertyId, Rect, WidgetKind};

use crate::protocol::{Defect, Issue, Pixels, Side};
use crate::snapshot::{Entry, InContextMenu, Snapshot, frame};

/// How many pixels a frame may be off.
const TOLERANCE: f64 = 1.0;

/// What is less wide or high than this cannot be seen or hit.
const SMALLEST: f64 = 1.0;

/// The most things that are wrong with the parts of a host that a message names.
const MAX_WRONG_PARTS: usize = 5;

pub(crate) fn find(snapshot: &mut Snapshot) {
    let mut found: Vec<(usize, Issue)> = Vec::new();
    for (index, entry) in snapshot.entries.iter().enumerate() {
        if entry.observed.is_some() {
            let own = [size(entry), picture(entry), name(entry), mismatch(entry)];
            found.extend(own.into_iter().flatten().map(|issue| (index, issue)));
            overflows(snapshot, index, &mut found);
        } else if has_no_frame(entry) {
            found.extend(name(entry).map(|issue| (index, issue)));
        }
    }
    for (index, entry) in snapshot.entries.iter().enumerate() {
        let wrong = &entry.parts.wrong;
        if !wrong.is_empty() {
            let first = wrong[..wrong.len().min(MAX_WRONG_PARTS)].join(", ");
            let more = match wrong.len() {
                count if count > MAX_WRONG_PARTS => format!(", ... ({count} in all)"),
                _ => String::new(),
            };
            let message =
                format!("What the application tells of the parts is wrong: {first}{more}.");
            found.push((index, issue(Defect::WrongParts, message)));
        }
    }
    shortcuts(snapshot, &mut found);
    for (id, nodes) in snapshot.duplicates() {
        let is_shown = |index: &&usize| {
            let entry = &snapshot.entries[**index];
            entry.observed.is_some() || has_no_frame(entry)
        };
        if let Some(&first) = nodes.iter().find(is_shown) {
            let paths: Vec<_> = nodes.iter().map(|index| snapshot.path(*index)).collect();
            let message = format!(
                "The id {id:?} belongs to {} nodes: give each of them its own id ({}).",
                paths.len(),
                paths.join(", ")
            );
            found.push((first, issue(Defect::DuplicateId { paths }, message)));
        }
    }
    for (index, issue) in found {
        snapshot.entries[index].issues.push(issue);
    }
}

/// Whether a node without a frame can be seen all the same: what is of a menu is outside the
/// content, and of a Tab whose page is not shown there is the tab.
fn has_no_frame(entry: &Entry) -> bool {
    entry.visible && (is_of_menu(entry.kind) || entry.kind == WidgetKind::Tab)
}

/// Several items of a window that can be operated and have the same shortcut: the first
/// alone is chosen with it.
fn shortcuts(snapshot: &Snapshot, found: &mut Vec<(usize, Issue)>) {
    let mut items: BTreeMap<(usize, &str), Vec<usize>> = BTreeMap::new();
    for (index, entry) in snapshot.entries.iter().enumerate() {
        // The shortcuts in a context menu are only shown.
        let is_item = entry.kind == WidgetKind::MenuItem
            && entry.visible
            && entry.enabled
            && entry.place_in_context_menu.is_none();
        let shortcut = entry.text(PropertyId::Shortcut);
        if is_item && !shortcut.is_empty() {
            let same = items.entry((snapshot.root(index), shortcut)).or_default();
            same.push(index);
        }
    }
    for ((_, shortcut), items) in items {
        let [first, _, ..] = items[..] else {
            continue;
        };
        let paths: Vec<_> = items.iter().map(|index| snapshot.path(*index)).collect();
        let message = format!(
            "{} items have the shortcut {shortcut}, which chooses only the first: give each its \
             own ({}).",
            paths.len(),
            paths.join(", ")
        );
        let defect = Defect::DuplicateShortcut { paths };
        found.push((first, issue(defect, message)));
    }
}

fn is_of_menu(kind: WidgetKind) -> bool {
    matches!(kind, WidgetKind::Menu | WidgetKind::MenuItem)
}

fn issue(defect: Defect, message: String) -> Issue {
    Issue { defect, message }
}

fn is_control(kind: WidgetKind) -> bool {
    has_words(kind)
        || matches!(
            kind,
            // It scrolls the words that do not fit.
            WidgetKind::TextArea
                | WidgetKind::Slider
                | WidgetKind::ProgressBar
                | WidgetKind::Table
                | WidgetKind::List
        )
}

/// Whether a control shows words, which can be cut off.
fn has_words(kind: WidgetKind) -> bool {
    matches!(
        kind,
        WidgetKind::Button
            | WidgetKind::TextInput
            | WidgetKind::Checkbox
            | WidgetKind::Toggle
            | WidgetKind::Select
            | WidgetKind::RadioGroup
    )
}

fn has_area(rect: Rect) -> bool {
    rect.width >= SMALLEST && rect.height >= SMALLEST
}

/// Whether the node is one that `zero_size` reports.
fn is_zero_size(entry: &Entry) -> bool {
    let Some(observed) = entry.observed else {
        return false;
    };
    let has_content = match entry.kind {
        WidgetKind::Label => !entry.text(PropertyId::Text).trim().is_empty(),
        // Also an empty one, where the application meant something to be.
        WidgetKind::NativeHost => true,
        // It has given way so far that nothing of its content can be seen.
        WidgetKind::ScrollView => !entry.children.is_empty(),
        // Without options it is of no size on purpose.
        WidgetKind::RadioGroup => entry.has_options(),
        WidgetKind::Image => entry.image_error.is_none() && entry.has_file(),
        kind => is_control(kind),
    };
    has_content && !has_area(observed.frame)
}

/// `broken_image`.
fn picture(entry: &Entry) -> Option<Issue> {
    entry.observed?;
    let error = entry.image_error?;
    let advice = match error {
        // The file is fine then.
        ImageFileError::Memory => "give a smaller picture, or show fewer large ones at once",
        _ => "give it the bytes of a PNG or JPEG file as `data`, or no `data`",
    };
    let message = format!("The Image shows nothing, as {error}: {advice}.");
    Some(issue(Defect::BrokenImage, message))
}

/// `zero_size`, or else `text_clipped`: a node without area clips everything.
fn size(entry: &Entry) -> Option<Issue> {
    let observed = entry.observed?;
    let (actual, required) = (observed.frame, observed.content_size);
    let (width, height) = (Pixels(actual.width), Pixels(actual.height));
    if is_zero_size(entry) {
        let is_empty = entry.kind == WidgetKind::NativeHost && entry.content.is_none();
        let message = if is_empty {
            format!(
                "Nothing is attached to the NativeHost, which is {width} x {height} in size: \
                 attach a widget of the platform to it, or hide it until there is one."
            )
        } else {
            format!(
                "The {} is shown but only {width} x {height} in size: give it a larger width and \
                 height, or let its container leave it space.",
                entry.kind.name()
            )
        };
        return Some(issue(Defect::ZeroSize { width, height }, message));
    }
    // Only these have a text that can be clipped.
    let has_text = match entry.kind {
        WidgetKind::Label => !entry.text(PropertyId::Text).trim().is_empty(),
        kind => has_words(kind),
    };
    if !has_text {
        return None;
    }
    let too_narrow = required.width - actual.width > TOLERANCE;
    let too_low = required.height - actual.height > TOLERANCE;
    if !too_narrow && !too_low {
        return None;
    }
    let (required_width, required_height) = (Pixels(required.width), Pixels(required.height));
    let kind = entry.kind.name();
    // Its words are the options, and there is no other text to shorten.
    let is_group = entry.kind == WidgetKind::RadioGroup;
    let message = match (too_narrow, too_low) {
        _ if is_group => format!(
            "The options need {required_width} x {required_height} but the {kind} is {width} x \
             {height}: make it at least {required_width} wide and {required_height} high, or give \
             it fewer or shorter options."
        ),
        (true, true) => format!(
            "The text needs {required_width} x {required_height} but the {kind} is {width} x \
             {height}: make it at least {required_width} wide and {required_height} high, or \
             shorten the text."
        ),
        (true, false) => format!(
            "The text needs a width of {required_width} but the {kind} is only {width} wide: make \
             it at least {required_width} wide or shorten the text."
        ),
        // Without the required width: of a text that wraps it is that of the
        // longest word, and the text would not get lower with it.
        (false, _) => format!(
            "At its width of {width} the text needs a height of {required_height} but the {kind} \
             is only {height} high: make it at least {required_height} high or shorten the text."
        ),
    };
    let defect = Defect::TextClipped {
        required_width,
        required_height,
        actual_width: width,
        actual_height: height,
    };
    Some(issue(defect, message))
}

fn name(entry: &Entry) -> Option<Issue> {
    let is_blank = |property| entry.text(property).trim().is_empty();
    let has_role = entry.properties.contains_key("role");
    // Nothing shows the text of the Menu itself, which opens at another node.
    let is_shown = entry.place_in_context_menu != Some(InContextMenu::Itself);
    let is_nameless = is_shown
        && (is_control(entry.kind)
            || entry.kind == WidgetKind::Tab
            || is_of_menu(entry.kind) && !has_role)
        && is_blank(PropertyId::Text)
        && is_blank(PropertyId::AccessibleLabel)
        && entry
            .name
            .as_ref()
            .is_none_or(|name| name.trim().is_empty());
    let advice = match entry.kind {
        WidgetKind::TextInput => {
            "set names at the Label beside it, or accessible_label, as a placeholder is not a name"
        }
        WidgetKind::Select => {
            "set names at the Label beside it, or accessible_label, as the chosen option is not a name"
        }
        WidgetKind::RadioGroup => {
            "set names at the Label beside it, or accessible_label, as its options are not its name"
        }
        WidgetKind::TextArea
        | WidgetKind::Slider
        | WidgetKind::ProgressBar
        | WidgetKind::Table
        | WidgetKind::List => "set names at the Label beside it, or accessible_label",
        _ => "set text or accessible_label",
    };
    is_nameless.then(|| {
        let message = format!(
            "The {} has no name for assistive technology: {advice}.",
            entry.kind.name()
        );
        issue(Defect::MissingAccessibleName, message)
    })
}

fn mismatch(entry: &Entry) -> Option<Issue> {
    let actual = entry.observed?.frame;
    let expected = entry.computed?;
    let is_off = |a: f64, b: f64| (a - b).abs() > TOLERANCE;
    let differs = is_off(actual.x, expected.x)
        || is_off(actual.y, expected.y)
        || is_off(actual.width, expected.width)
        || is_off(actual.height, expected.height);
    differs.then(|| {
        let show = |frame: Rect| {
            let [x, y, width, height] = [frame.x, frame.y, frame.width, frame.height].map(Pixels);
            format!("{width} x {height} at {x},{y}")
        };
        let message = format!(
            "The platform shows the {} as {}, but the layout has computed {}: give it a size that \
             the platform's control accepts, or report a bug in the backend.",
            entry.kind.name(),
            show(actual),
            show(expected)
        );
        let defect = Defect::FrameMismatch {
            expected: frame(expected),
            actual: frame(actual),
        };
        issue(defect, message)
    })
}

/// Whether the user can scroll to what sticks out of a node at this side.
fn can_scroll(entry: &Entry, side: Side) -> bool {
    // Its columns.
    if entry.kind == WidgetKind::Table {
        return true;
    }
    if entry.kind == WidgetKind::List {
        return matches!(side, Side::Top | Side::Bottom);
    }
    if entry.kind != WidgetKind::ScrollView {
        return false;
    }
    let is_horizontal = entry.text(PropertyId::Axis) == "horizontal";
    matches!(side, Side::Left | Side::Right) == is_horizontal
}

/// How far children stick out of a node, once for each side.
fn overflows(snapshot: &Snapshot, parent: usize, found: &mut Vec<(usize, Issue)>) {
    let entry = &snapshot.entries[parent];
    let Some(area) = entry.observed.map(|observed| observed.frame) else {
        return;
    };
    let shown: Vec<(usize, Rect)> = entry
        .children
        .iter()
        // Such a node is reported already.
        .filter(|child| !is_zero_size(&snapshot.entries[**child]))
        .filter_map(|child| Some((*child, snapshot.entries[*child].observed?.frame)))
        .collect();
    for side in [Side::Left, Side::Top, Side::Right, Side::Bottom] {
        if can_scroll(entry, side) {
            continue;
        }
        let distance = |child: Rect| match side {
            Side::Left => -child.x,
            Side::Top => -child.y,
            Side::Right => child.x + child.width - area.width,
            Side::Bottom => child.y + child.height - area.height,
        };
        let outside: Vec<(usize, f64)> = shown
            .iter()
            .map(|(child, frame)| (*child, distance(*frame)))
            .filter(|(_, amount)| *amount > TOLERANCE)
            .collect();
        // The first one of those that stick out furthest.
        let furthest = outside
            .iter()
            .copied()
            .reduce(|best, next| if next.1 > best.1 { next } else { best });
        let Some((child, amount)) = furthest else {
            continue;
        };
        let children = outside.len();
        let others = match children {
            1 => String::new(),
            _ => format!(", the furthest of {children} children"),
        };
        let side_name = match side {
            Side::Left => "left",
            Side::Top => "top",
            Side::Right => "right",
            Side::Bottom => "bottom",
        };
        let amount = Pixels(amount);
        let message = format!(
            "The {} sticks out {amount} px at the {side_name} of its parent {}{others}: make the \
             parent larger or its content smaller.",
            snapshot.entries[child].kind.name(),
            snapshot.path(parent)
        );
        let defect = Defect::Overflow {
            side,
            amount,
            children,
        };
        found.push((child, issue(defect, message)));
    }
}
