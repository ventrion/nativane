//! The tests of slider.rs that change a setting of the session.

use crate::common::layout::rescale;
use crate::common::toggle::system;
use crate::support::Ui;
use crate::user::move_the_pointer_away;
use nativane_core::{NodeId, PropertyId, Value, WidgetKind};
use nativane_win32::windows::Win32::Graphics::Gdi::{
    COLOR_BTNTEXT, COLOR_GRAYTEXT, COLOR_HIGHLIGHT,
};
use std::time::{Duration, Instant};

type Picture = Vec<Vec<[u8; 3]>>;

/// How far two colours are apart in the channel that differs most.
fn apart(one: [u8; 3], other: [u8; 3]) -> u8 {
    let pairs = one.iter().zip(other);
    pairs.map(|(one, other)| one.abs_diff(other)).max().unwrap()
}

/// The channel, in the right half of the control, and the thumb, in the middle, at
/// a value in the middle.
fn channel_and_thumb(picture: &Picture) -> ([u8; 3], [u8; 3]) {
    let row = &picture[picture.len() / 2];
    (row[row.len() * 3 / 4], row[row.len() / 2])
}

/// How many pixels of a picture have about this colour.
fn count_near(picture: &Picture, color: [u8; 3]) -> usize {
    let pixels = picture.iter().flatten();
    pixels.filter(|pixel| apart(**pixel, color) <= 8).count()
}

/// Two Sliders, of which the second is disabled, and a bar, each half full.
fn samples(ui: &Ui) -> ([NodeId; 3], NodeId) {
    let half = [(PropertyId::Number, Value::F64(50.0))];
    let kinds = [
        WidgetKind::Slider,
        WidgetKind::Slider,
        WidgetKind::ProgressBar,
    ];
    let all = kinds.map(|kind| ui.node(kind, &half));
    ui.set(all[1], PropertyId::Enabled, false);
    for node in all {
        ui.length(node, PropertyId::Width, 200.0);
    }
    let (window, _) = ui.window(&all);
    ui.settle();
    move_the_pointer_away();
    (all, window)
}

#[test]
fn a_slider_and_a_progress_bar_can_be_seen_light_and_dark() {
    for is_dark in [false, true] {
        let ui = if is_dark { Ui::dark() } else { Ui::new() };
        let ([slider, disabled, bar], _) = samples(&ui);
        let [slider, disabled] = [slider, disabled].map(|node| ui.picture(node));
        let behind = slider[0][0];
        let (channel, thumb) = channel_and_thumb(&slider);
        let (dim_channel, dim_thumb) = channel_and_thumb(&disabled);
        let seen = format!(
            "dark {is_dark}: on {behind:?} the channel {channel:?} and the thumb {thumb:?}, \
             disabled {dim_channel:?} and {dim_thumb:?}"
        );
        assert!(apart(thumb, behind) > 40, "{seen}");
        assert!(apart(dim_thumb, behind) > 20, "{seen}");
        assert!(apart(dim_thumb, behind) < apart(thumb, behind), "{seen}");
        if is_dark {
            // As the switch of a Toggle has them, off and disabled.
            assert_eq!(channel, [0x9a; 3], "{seen}");
            assert_eq!((dim_channel, dim_thumb), ([0x45; 3], [0x5c; 3]), "{seen}");
        }

        let picture = ui.picture(bar);
        let (height, width) = (picture.len(), picture[0].len());
        let row = &picture[height / 2];
        let (filled, empty) = (row[width / 4], row[width * 3 / 4]);
        assert!(
            apart(filled, empty) > 40,
            "dark {is_dark}: {filled:?}, {empty:?}"
        );
        // What is not filled is as dark as the window, and so is its edge.
        let edge = [
            picture[0][width * 3 / 4],
            picture[height - 1][width * 3 / 4],
            row[width - 1],
        ];
        for color in edge.into_iter().chain([empty]) {
            let is_dark_too = color.iter().all(|channel| *channel < 100);
            assert_eq!(is_dark_too, is_dark, "{edge:?} {empty:?}");
        }
    }
}

#[test]
fn the_look_follows_what_the_user_chooses_meanwhile() {
    let ui = Ui::dark();
    let (nodes, _) = samples(&ui);
    let pictures = |nodes: [NodeId; 3]| nodes.map(|node| ui.picture(node));
    // Not at once, as Windows has a bar run up to its value.
    let expect = |nodes: [NodeId; 3], expected: &[Picture; 3], when: &str| {
        for (node, expected) in nodes.into_iter().zip(expected) {
            let since = Instant::now();
            let differing = || {
                let picture = ui.picture(node);
                let pixels = picture.iter().flatten().zip(expected.iter().flatten());
                let differing = pixels.filter(|(one, other)| one != other);
                let first = differing.clone().next().map(|(one, other)| (*one, *other));
                (differing.count(), first)
            };
            ui.wait_for(when, || {
                differing().0 == 0 || since.elapsed() > Duration::from_secs(5)
            });
            assert_eq!(differing(), (0, None), "{when}, {:?}", ui.app.kind(node));
        }
    };
    let dark = pictures(nodes);
    ui.choose_dark(false);
    let light = pictures(nodes);
    assert!(light.iter().zip(&dark).all(|(one, other)| one != other));
    // The same as if they had been made now.
    let (new, _) = samples(&ui);
    expect(new, &light, "light, as if made now");
    ui.choose_dark(true);
    expect(nodes, &dark, "dark again");
    expect(new, &dark, "dark later");

    ui.choose_contrast(true);
    let [slider, disabled, bar] = nodes.map(|node| ui.picture(node));
    let [mark, text, gray] = [COLOR_HIGHLIGHT, COLOR_BTNTEXT, COLOR_GRAYTEXT].map(system);
    let parts = [&slider, &disabled].map(channel_and_thumb);
    assert_eq!(parts, [(text, mark), (gray, gray)]);
    let row = &bar[bar.len() / 2];
    assert_eq!(row[row.len() / 4], mark);
    // Its edge says where an empty one is.
    assert_ne!(bar[0][0], slider[0][0]);
    let (later, _) = samples(&ui);
    expect(later, &[slider, disabled, bar], "contrast, as if made now");
    ui.choose_contrast(false);
    // Windows may also take back the choice of dark applications with the theme.
    ui.choose_dark(true);
    expect(nodes, &dark, "dark after the theme");
}

#[test]
fn both_have_the_colours_of_a_contrast_theme_at_each_scale() {
    let ui = Ui::high_contrast();
    let (nodes, window) = samples(&ui);
    let [mark, text, gray] = [COLOR_HIGHLIGHT, COLOR_BTNTEXT, COLOR_GRAYTEXT].map(system);
    let look = || {
        let [slider, disabled, bar] = nodes.map(|node| ui.picture(node));
        let parts = [&slider, &disabled].map(channel_and_thumb);
        let seen = format!("{parts:?}; mark {mark:?}, text {text:?}, gray {gray:?}");
        assert_eq!(parts, [(text, mark), (gray, gray)], "{seen}");
        let row = &bar[bar.len() / 2];
        let (filled, empty) = (row[row.len() / 4], row[row.len() * 3 / 4]);
        assert_eq!(filled, mark, "{empty:?}, {seen}");
        assert!(apart(filled, empty) > 40, "{filled:?} and {empty:?}");
        (count_near(&slider, mark), count_near(&bar, mark))
    };
    let small = look();
    rescale(&ui, window, 192);
    ui.settle();
    let large = look();
    assert!(large.0 > 3 * small.0, "{small:?} {large:?}");
    assert!(large.1 > 3 * small.1, "{small:?} {large:?}");
}

#[test]
fn both_grow_with_the_scale_in_dark_mode() {
    let ui = Ui::dark();
    let (nodes, window) = samples(&ui);
    let thumb = || count_near(&ui.picture(nodes[1]), [0x5c; 3]);
    let small = thumb();
    rescale(&ui, window, 192);
    ui.settle();
    let large = thumb();
    assert!(small > 100 && large > 3 * small, "{small} {large}");
    let bar = ui.picture(nodes[2]);
    assert_eq!((bar.len(), bar[0].len()), (30, 400));
}
