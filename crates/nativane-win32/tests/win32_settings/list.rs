//! The tests of list.rs that change a setting of the session.

use crate::common::list::*;
use crate::common::looks::{contrast, luminance};
use crate::common::scrolling::bar_width;
use crate::support::Ui;
use nativane_core::{Align, WidgetKind};

/// What is behind the text of a Checkbox in a row, how far the text is from it, and what is
/// beside it in the row.
fn look(ui: &Ui, scene: &Scene) -> ([u8; 3], f64, [u8; 3]) {
    let check = ui.picture(scene.row(1).check);
    let (ground, ratio) = contrast(&check, 18..check[0].len());
    let list = ui.picture(scene.list);
    let end = list[0].len() - bar_width() as usize - 4;
    (ground, ratio, list[60][end])
}

#[test]
fn the_rows_can_be_read_in_dark_mode_and_follow_a_change() {
    let ui = Ui::dark();
    let scene = scene(&ui, 1_000, 40.0, WidgetKind::Button, Align::Center);
    let (ground, ratio, beside) = look(&ui, &scene);
    assert!(luminance(ground) < 0.1, "{ground:?}");
    assert!(ratio > 4.5, "{ratio}");
    assert_eq!(beside, ground);
    ui.choose_dark(false);
    let (ground, ratio, beside) = look(&ui, &scene);
    assert!(luminance(ground) > 0.8, "{ground:?}");
    assert!(ratio > 4.5, "{ratio}");
    assert_eq!(beside, ground);
    // Also the rows that were out of view then.
    scene.scroll_to(&ui, 9);
    let row = ui.picture(scene.row(8).check);
    assert_eq!(contrast(&row, 18..row[0].len()).0, ground);
}

#[test]
fn the_rows_can_be_read_in_a_contrast_theme() {
    let ui = Ui::high_contrast();
    let scene = scene(&ui, 1_000, 40.0, WidgetKind::Button, Align::Center);
    let (ground, ratio, beside) = look(&ui, &scene);
    assert!(ratio > 7.0, "{ratio}");
    assert_eq!(beside, ground);
}
