//! The tests of scrolling.rs that change a setting of the session.

use crate::common::scrolling::*;
use crate::support::{Ui, client, handled};
use nativane_core::NodeId;

/// The colours of the bar of a view, from its dark or light parts, and those beside.
fn bar_colors(ui: &Ui, view: NodeId) -> Vec<[u8; 3]> {
    let picture = ui.picture(view);
    let from = picture[0].len() - bar_width() as usize;
    let rows = picture.iter().map(|row| row[from + 2..].to_vec());
    let mut colors: Vec<_> = rows.flatten().collect();
    colors.sort_unstable();
    colors.dedup();
    colors
}

#[test]
fn the_bar_is_dark_where_the_window_is() {
    let brightness = |color: &[u8; 3]| color.iter().map(|part| u32::from(*part)).sum::<u32>() / 3;
    let ui = Ui::dark();
    let List { view, .. } = list(&ui, 20);
    ui.settle();
    let dark = bar_colors(&ui, view);
    let darkest = dark.iter().map(brightness).min().unwrap();
    assert!(darkest < 64, "{dark:?}");
    let track = ui.picture(view);
    let track = track[150][track[150].len() - 8];
    assert!(brightness(&track) < 100, "the track is {track:?}");
    ui.choose_dark(false);
    let track = ui.picture(view);
    let track = track[150][track[150].len() - 8];
    assert!(brightness(&track) > 200, "the track is {track:?}");
}

#[test]
fn the_bar_can_be_seen_in_a_contrast_theme() {
    let ui = Ui::high_contrast();
    let List { view, buttons, .. } = list(&ui, 20);
    ui.settle();
    assert!(bar_colors(&ui, view).len() > 1);
    for button in &buttons[1..] {
        handled(ui.app.destroy(*button));
    }
    ui.settle();
    assert_eq!(client(ui.handle(view)).0, 300 - bar_width());
}
