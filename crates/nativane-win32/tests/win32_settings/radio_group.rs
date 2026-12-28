//! The looks of a RadioGroup that need a setting of the session, and another scale.

use crate::common::layout::rescale;
use crate::common::looks::{contrast, luminance};
use crate::common::radio::{buttons, radio_group};
use crate::common::toggle::{differing, system};
use crate::support::{Ui, outer};
use crate::user::move_the_pointer_away;
use nativane_core::{Align, NodeId, PropertyId};
use nativane_win32::windows::Win32::Graphics::Gdi::{COLOR_BTNTEXT, COLOR_GRAYTEXT};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;

const TEXT: &str = "Some words";

/// A group with the second of its two options chosen, and a disabled one.
fn shown(ui: &Ui) -> (NodeId, NodeId) {
    let [group, disabled] = [(); 2].map(|()| radio_group(ui, &["Words", TEXT], TEXT));
    ui.set(disabled, PropertyId::Enabled, false);
    for node in [group, disabled] {
        ui.length(node, PropertyId::Width, 160.0);
    }
    ui.window(&[group, disabled]);
    ui.settle();
    move_the_pointer_away();
    (group, disabled)
}

/// The rows of a picture of a group that show the option at this place of two.
fn option(picture: &[Vec<[u8; 3]>], place: usize) -> Vec<Vec<[u8; 3]>> {
    let height = picture.len();
    let row = match place {
        0 => 0..height / 2 - 3,
        _ => height / 2 + 4..height,
    };
    picture[row].to_vec()
}

/// The round box alone.
fn mark(option: &[Vec<[u8; 3]>]) -> Vec<Vec<[u8; 3]>> {
    option.iter().map(|row| row[..16].to_vec()).collect()
}

#[test]
fn the_options_can_be_seen_in_dark_mode() {
    let ui = Ui::dark();
    let (group, disabled) = shown(&ui);
    // With the same text in both, only the marks differ. Two options of one value
    // mark the first.
    ui.set(
        group,
        PropertyId::Options,
        crate::common::radio::strings(&["Words", TEXT]),
    );
    ui.settle();
    let mut hard_to_read = Vec::new();
    for node in [group, disabled] {
        let picture = ui.picture(node);
        let (ground, ratio) = contrast(&picture, 20..picture[0].len() - 3);
        if luminance(ground) > 0.1 || ratio < 3.0 {
            hard_to_read.push(format!("{ratio:.2} on {ground:?}"));
        }
    }
    assert!(hard_to_read.is_empty(), "{hard_to_read:?}");
    let picture = ui.picture(group);
    let [off, on] = [0, 1].map(|place| mark(&option(&picture, place)));
    let count = differing(&off, &on);
    assert!(count > 15, "only {count} pixels differ");
}

/// Windows draws them itself there, as buttons have no theme.
#[test]
fn the_options_have_the_colours_of_a_contrast_theme() {
    let ui = Ui::high_contrast();
    let (group, disabled) = shown(&ui);
    ui.set(
        group,
        PropertyId::Options,
        crate::common::radio::strings(&["Words", TEXT]),
    );
    ui.settle();
    let near = |picture: &[Vec<[u8; 3]>], color: [u8; 3]| {
        let is_near = |pixel: &&[u8; 3]| pixel.iter().zip(color).all(|(a, b)| a.abs_diff(b) <= 24);
        picture.iter().flatten().filter(is_near).count()
    };
    let [text, gray] = [COLOR_BTNTEXT, COLOR_GRAYTEXT].map(system);
    let (picture, off) = (ui.picture(group), ui.picture(disabled));
    assert!(near(&picture, text) > 60, "{}", near(&picture, text));
    let mut colors = std::collections::HashMap::new();
    for pixel in off.iter().flatten() {
        *colors.entry(*pixel).or_insert(0) += 1;
    }
    let mut colors: Vec<_> = colors.into_iter().collect();
    colors.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    colors.truncate(6);
    let enabled: Vec<_> = buttons(&ui, disabled)
        .into_iter()
        // SAFETY: takes a handle, valid or not.
        .map(|button| unsafe { IsWindowEnabled(button) }.as_bool())
        .collect();
    let seen = format!("gray {gray:?}, colors {colors:?}, enabled {enabled:?}");
    assert!(near(&off, gray) > 60, "{seen}");
    let [first, second] = [0, 1].map(|place| mark(&option(&picture, place)));
    assert!(differing(&first, &second) > 15);
}

#[test]
fn the_options_grow_with_the_scale_of_the_monitor() {
    let ui = Ui::new();
    let group = radio_group(&ui, &["One", "Two"], "One");
    let (window, column) = ui.window(&[group]);
    ui.set(column, PropertyId::Align, Align::Start);
    ui.settle();
    let places = || {
        let all = buttons(&ui, group).into_iter().map(outer);
        all.map(|place| {
            (
                place.right - place.left,
                place.bottom - place.top,
                place.top,
            )
        })
        .collect::<Vec<_>>()
    };
    let before = places();
    let size = ui.observe(group).frame;
    rescale(&ui, window, 192);
    ui.settle();
    let after = places();
    let (one, two) = (before[0], after[0]);
    // Windows keeps its box where the scale is only told and not that of the monitor.
    assert!(
        two.0 > one.0 + 16 && two.0 <= 2 * one.0 + 6,
        "{before:?} {after:?}"
    );
    assert!((two.1 - 2 * one.1).abs() <= 3, "{before:?} {after:?}");
    assert_eq!(after[1].2 - (after[0].2 + after[0].1), 14, "{after:?}");
    // In logical pixels nothing has changed, but for the rounding of a font.
    let now = ui.observe(group).frame;
    assert!((now.height - size.height).abs() <= 2.0, "{size:?} {now:?}");
}
