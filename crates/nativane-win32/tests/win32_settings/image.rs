//! The picture of an Image with dark applications and a contrast theme: it keeps its
//! colours, and what it leaves free shows the window as it looks now.

use nativane_core::{Bytes, NodeId, PropertyId, WidgetKind};

use crate::common::looks::luminance;
use crate::support::Ui;

const PNG: &[u8] = include_bytes!("../../../nativane-conformance/pictures/quarters.png");

/// A window with an Image in a square, in which the picture lies across the middle.
fn shown(ui: &Ui) -> (NodeId, NodeId) {
    let node = ui.node(
        WidgetKind::Image,
        &[(PropertyId::Data, Bytes::from(PNG).into())],
    );
    ui.length(node, PropertyId::Width, 100.0);
    ui.length(node, PropertyId::Height, 100.0);
    let (window, _) = ui.window(&[node]);
    ui.length(window, PropertyId::Width, 200.0);
    ui.length(window, PropertyId::Height, 200.0);
    (window, node)
}

/// The colours of the window and of the Image on it.
#[track_caller]
fn expect(ui: &Ui, (window, node): (NodeId, NodeId), is_dark: bool) {
    ui.settle();
    let picture = ui.picture(window);
    let ground = *picture.last().unwrap().last().unwrap();
    let is_right = if is_dark {
        luminance(ground) < 0.1
    } else {
        luminance(ground) > 0.7
    };
    assert!(is_right, "dark: {is_dark}, {ground:?}");
    // Above the picture, the middles of its quarters, and below it. The fourth
    // quarter is transparent.
    let picture = ui.picture(node);
    let places = [
        (0.5, 0.1),
        (0.25, 0.375),
        (0.75, 0.375),
        (0.25, 0.625),
        (0.75, 0.625),
        (0.5, 0.9),
    ];
    let actual = places.map(|(x, y): (f64, f64)| {
        let row = &picture[(y * picture.len() as f64) as usize];
        row[(x * row.len() as f64) as usize]
    });
    let [red, green, blue] = [[255, 0, 0], [0, 128, 0], [0, 0, 255]];
    let expected = [ground, red, green, blue, ground, ground];
    let is_near = |(a, b): (&[u8; 3], &[u8; 3])| a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) < 8);
    let is_equal = actual.iter().zip(&expected).all(is_near);
    assert!(is_equal, "{actual:?} instead of {expected:?}");
}

#[test]
fn a_picture_keeps_its_colors_in_dark_mode_and_shows_the_window_through() {
    let ui = Ui::dark();
    let shown = shown(&ui);
    expect(&ui, shown, true);
    // The scaled picture is kept, over the colour that was behind it then.
    ui.choose_dark(false);
    expect(&ui, shown, false);
    ui.choose_dark(true);
    expect(&ui, shown, true);
}

#[test]
fn a_picture_keeps_its_colors_in_a_contrast_theme_and_shows_the_window_through() {
    let ui = Ui::high_contrast();
    let shown = shown(&ui);
    // "High Contrast Black".
    expect(&ui, shown, true);
    ui.choose_contrast(false);
    expect(&ui, shown, false);
    ui.choose_contrast(true);
    expect(&ui, shown, true);
}
