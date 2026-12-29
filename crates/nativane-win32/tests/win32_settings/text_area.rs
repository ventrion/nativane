//! The tests of text_area.rs that change a setting of the session.

use nativane_core::{PropertyId, WidgetKind};

use crate::common::looks::{contrast, luminance};
use crate::common::scrolling::bar_width;
use crate::common::text_area::{area, first_line, lines, scroll_to_line};
use crate::support::{Ui, content, select, selection};

/// The text, the border and both bars, with their corner, and a text that is disabled.
#[test]
fn it_can_be_read_in_dark_mode_and_follows_a_change() {
    let ui = Ui::dark();
    let long = format!("{}\n", "a long line ".repeat(30)).repeat(30);
    let [open, locked] = [(); 2].map(|()| area(&ui, &long));
    ui.set(open, PropertyId::Wrap, false);
    ui.set(locked, PropertyId::Enabled, false);
    let input = ui.node(WidgetKind::TextInput, &[]);
    ui.window(&[open, locked, input]);
    ui.settle();
    let bar = bar_width() as usize;
    let is_dark = |color: [u8; 3]| luminance(color) < 0.1;
    for (node, has_bar_below) in [(open, true), (locked, false)] {
        let picture = ui.picture(node);
        let (width, height) = (picture[0].len(), picture.len());
        let inner = width - bar - 4;
        let text = &picture[..height - if has_bar_below { bar + 4 } else { 0 }];
        let (ground, ratio) = contrast(text, 3..inner);
        assert!(is_dark(ground) && ratio > 4.0, "{ratio} on {ground:?}");
        let track = picture[height / 2][width - 5];
        assert!(is_dark(track), "the bar is {track:?}");
        if has_bar_below {
            let [track, corner] = [
                picture[height - 5][inner - 30],
                picture[height - 5][width - 5],
            ];
            assert!(is_dark(track), "the bar below is {track:?}");
            assert!(is_dark(corner), "the corner is {corner:?}");
        }
        // A line that can be seen, and no white one.
        for edge in [
            picture[0][20],
            picture[height / 2][0],
            picture[height - 1][20],
        ] {
            let light = luminance(edge);
            assert!((0.05..0.6).contains(&light), "the border is {edge:?}");
        }
        let within = picture[1][20];
        assert!(is_dark(within), "within the border is {within:?}");
    }
    println!("the border of a TextInput: {:?}", ui.picture(input)[0][20]);

    select(ui.handle(open), 5, 5);
    scroll_to_line(&ui, open, 12);
    ui.choose_dark(false);
    let picture = ui.picture(open);
    let track = picture[picture.len() / 2][picture[0].len() - 5];
    assert!(luminance(track) > 0.5, "the bar is {track:?}");
    assert!(luminance(contrast(&picture, 3..100).0) > 0.9);
    assert_eq!(first_line(&ui, open), 12);
    assert_eq!(selection(ui.handle(open)), (5, 5));
    assert_eq!(content(ui.handle(open)).replace("\r\n", "\n"), long);
}

#[test]
fn it_can_be_read_in_a_contrast_theme() {
    let ui = Ui::high_contrast();
    let [open, locked] = [(); 2].map(|()| area(&ui, &lines(4)));
    ui.set(locked, PropertyId::Enabled, false);
    ui.window(&[open, locked]);
    ui.settle();
    for node in [open, locked] {
        let picture = ui.picture(node);
        let (ground, ratio) = contrast(&picture, 3..100);
        assert!(
            luminance(ground) < 0.1 && ratio > 4.5,
            "{ratio} on {ground:?}"
        );
    }
}
