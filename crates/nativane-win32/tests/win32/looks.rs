//! What the windows show.

use std::collections::HashMap;

use nativane_core::{PropertyId, WidgetKind};

use crate::support::{Ui, outer};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;

/// Without the current version of the Common Controls a button cannot tell its
/// size and has square corners.
#[test]
fn buttons_have_the_current_look() {
    let ui = Ui::new();
    let button = ui.text(WidgetKind::Button, "Button");
    ui.length(button, PropertyId::Width, 90.0);
    ui.window(&[button]);
    ui.settle();
    let frame = ui.observe(button).frame;
    assert!(frame.height > 18.0 && frame.height < 40.0, "{frame:?}");
    let picture = ui.picture(button);
    // The corner is not painted, the edge next to it is.
    assert_ne!(picture[0][0], picture[picture.len() / 2][1]);
    // The old look has a white edge at the top left and a dark one at the right.
    let row = &picture[picture.len() / 2];
    assert_eq!(row[1], row[row.len() - 2]);
}

/// Windows composes a window for the screen a moment after it has opened, and the
/// picture must not depend on that.
#[test]
fn the_first_picture_of_a_window_is_complete() {
    let ui = Ui::new();
    let mut first = None;
    for _ in 0..15 {
        let label = ui.text(WidgetKind::Label, "The same in each");
        let (window, _) = ui.window(&[label]);
        ui.settle();
        let picture = ui.picture(window);
        assert!(*first.get_or_insert_with(|| picture.clone()) == picture);
        assert_ne!(picture[picture.len() - 1][0], [0; 3]);
    }
}

/// How bright a colour is to the eye, from 0 to 1.
pub fn luminance(color: [u8; 3]) -> f64 {
    let [red, green, blue] = color.map(|part| {
        let part = f64::from(part) / 255.0;
        if part <= 0.040_45 {
            part / 12.92
        } else {
            ((part + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * red + 0.7152 * green + 0.0722 * blue
}

/// What is behind the text in a part of a picture, and how far the pixel that
/// stands out most is from it: from 1, the same, to 21, white on black.
pub fn contrast(picture: &[Vec<[u8; 3]>], columns: std::ops::Range<usize>) -> ([u8; 3], f64) {
    // Without the edges, where a border is.
    let rows = &picture[3..picture.len() - 3];
    let pixels: Vec<[u8; 3]> = rows
        .iter()
        .flat_map(|row| row[columns.clone()].to_vec())
        .collect();
    let mut counts = HashMap::new();
    for pixel in &pixels {
        *counts.entry(*pixel).or_insert(0) += 1;
    }
    let (ground, _) = counts.into_iter().max_by_key(|(_, count)| *count).unwrap();
    let ratio = |pixel: &[u8; 3]| {
        let (one, other) = (luminance(*pixel), luminance(ground));
        (one.max(other) + 0.05) / (one.min(other) + 0.05)
    };
    (ground, pixels.iter().map(ratio).fold(1.0, f64::max))
}

/// What the backend draws itself where Windows has no colours for dark mode.
#[test]
fn texts_and_marks_can_be_seen_in_dark_mode() {
    let ui = Ui::dark();
    let text = "Some words";
    let hint = ui.node(
        WidgetKind::TextInput,
        &[(PropertyId::Placeholder, text.into())],
    );
    let written = ui.node(WidgetKind::TextInput, &[(PropertyId::Value, text.into())]);
    let locked = ui.node(WidgetKind::TextInput, &[(PropertyId::Value, text.into())]);
    ui.set(locked, PropertyId::Enabled, false);
    let [unchecked, checked, disabled] = [(); 3].map(|()| ui.text(WidgetKind::Checkbox, text));
    ui.set(checked, PropertyId::Checked, true);
    ui.set(disabled, PropertyId::Enabled, false);
    let nodes = [hint, written, locked, unchecked, checked, disabled];
    for node in nodes {
        ui.length(node, PropertyId::Width, 160.0);
    }
    ui.window(&nodes);
    ui.settle();
    let inputs = [
        ("placeholder", hint),
        ("text", written),
        ("disabled text", locked),
    ];
    let boxes = [("checkbox", unchecked), ("disabled checkbox", disabled)];
    // The text of a checkbox is beside its box.
    let all = inputs.iter().map(|case| (case, 3));
    let all = all.chain(boxes.iter().map(|case| (case, 20)));
    let mut hard_to_read = Vec::new();
    for ((name, node), from) in all {
        let picture = ui.picture(*node);
        let (ground, ratio) = contrast(&picture, from..picture[0].len() - 3);
        if luminance(ground) > 0.1 || ratio < 3.0 {
            hard_to_read.push(format!("{name}: {ratio:.2} on {ground:?}"));
        }
    }
    assert!(hard_to_read.is_empty(), "{hard_to_read:?}");
    let mark = |node| {
        let picture = ui.picture(node);
        let rows = picture.into_iter().map(|row| row[..16].to_vec());
        rows.collect::<Vec<_>>()
    };
    let (empty, full) = (mark(unchecked), mark(checked));
    let pairs = empty.iter().flatten().zip(full.iter().flatten());
    let differing = pairs.filter(|(one, other)| one != other).count();
    assert!(differing > 20, "only {differing} pixels differ");
}

#[test]
fn a_covered_window_can_be_looked_at() {
    let ui = Ui::new();
    let label = ui.text(WidgetKind::Label, "In the window behind");
    let (behind, _) = ui.window(&[label]);
    ui.settle();
    let before = ui.picture(behind);
    let (front, _) = ui.window(&[]);
    ui.length(front, PropertyId::Width, 600.0);
    ui.length(front, PropertyId::Height, 400.0);
    ui.settle();
    let place = outer(ui.handle(behind));
    let flags = wm::SWP_NOSIZE;
    let (x, y) = (place.left - 50, place.top - 50);
    // SAFETY: takes a handle and numbers.
    unsafe { wm::SetWindowPos(ui.handle(front), Some(wm::HWND_TOP), x, y, 0, 0, flags) }.unwrap();
    ui.settle();
    assert!(ui.picture(behind) == before);
    // Also what has changed since it was covered.
    ui.set(label, PropertyId::Text, "In the window BEHIND");
    ui.settle();
    assert!(ui.picture(behind) != before);
}
