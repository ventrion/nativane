//! The tests of toggle.rs that change a setting of the session.

use crate::common::layout::rescale;
use crate::common::toggle::*;
use crate::support::{Ui, send};
use crate::user::move_the_pointer_away;
use nativane_core::{PropertyId, WidgetKind};
use nativane_win32::windows::Win32::Graphics::Gdi::{
    COLOR_BTNTEXT, COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT,
};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;

#[test]
fn the_switch_can_be_seen_in_dark_mode() {
    let ui = Ui::dark();
    let [off, on] = [(); 2].map(|()| ui.text(WidgetKind::Toggle, "Words"));
    ui.set(on, PropertyId::Checked, true);
    for node in [off, on] {
        ui.length(node, PropertyId::Width, 200.0);
    }
    ui.window(&[off, on]);
    ui.settle();
    move_the_pointer_away();
    let (off, on) = (switch(&ui, off), switch(&ui, on));
    assert!(differing(&off, &on) > 100);
    // The corner is the window behind it, which is dark.
    assert!(
        off[0][0].iter().all(|channel| *channel < 80),
        "{:?}",
        off[0][0]
    );
}

/// Windows has no switch, so this one is drawn here also where the user wants
/// the colours of a contrast theme.
#[test]
fn the_switch_has_the_colours_of_a_contrast_theme() {
    let ui = Ui::high_contrast();
    let [off, on, disabled] = [(); 3].map(|()| ui.text(WidgetKind::Toggle, "Words"));
    ui.set(on, PropertyId::Checked, true);
    ui.set(disabled, PropertyId::Enabled, false);
    for node in [off, on, disabled] {
        ui.length(node, PropertyId::Width, 200.0);
    }
    let (window, _) = ui.window(&[off, on, disabled]);
    ui.settle();
    move_the_pointer_away();
    let [mark, on_mark, text, gray] = [
        COLOR_HIGHLIGHT,
        COLOR_HIGHLIGHTTEXT,
        COLOR_BTNTEXT,
        COLOR_GRAYTEXT,
    ]
    .map(system);
    // What is seen, for a failure.
    let seen = [off, on, disabled].map(|node| {
        let picture = ui.picture(node);
        let from = picture[0].len() - 40;
        let mut colors = std::collections::HashMap::new();
        for pixel in picture.iter().flat_map(|row| &row[from..]) {
            *colors.entry(*pixel).or_insert(0) += 1;
        }
        let mut colors: Vec<_> = colors.into_iter().collect();
        colors.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        colors.truncate(5);
        colors
    });
    let seen = format!(
        "mark {mark:?}, on it {on_mark:?}, text {text:?}, gray {gray:?}; off, on and \
         disabled: {seen:?}"
    );
    // Off: the knob and the border in the colour of a text, no highlight.
    assert!(count(&ui, off, text, 1) > 60, "{seen}");
    assert_eq!(count(&ui, off, mark, 1), 0, "{seen}");
    // On: a track that is filled with the highlight, and a knob on it.
    let filled = count(&ui, on, mark, 1);
    assert!(filled > 300, "{seen}");
    assert!(count(&ui, on, on_mark, 1) > 50, "{seen}");
    assert!(count(&ui, disabled, gray, 1) > 60, "{seen}");
    assert_eq!(count(&ui, disabled, mark, 1), 0, "{seen}");

    rescale(&ui, window, 192);
    ui.settle();
    let larger = count(&ui, on, mark, 2);
    assert!(larger > 3 * filled, "{filled} {larger}");

    // Pressed, the knob has the highlight, and is wider than below the pointer.
    send(ui.handle(off), wm::BM_SETSTATE, 1, 0);
    let pressed = count(&ui, off, mark, 2);
    assert!(pressed > 300, "{pressed}");
    send(ui.handle(off), wm::BM_SETSTATE, 0, 0);
    assert_eq!(count(&ui, off, mark, 2), 0);
}

#[test]
fn a_thick_separator_is_a_thin_line_in_the_middle_of_its_frame() {
    for is_dark in [false, true] {
        let ui = if is_dark { Ui::dark() } else { Ui::new() };
        let flat = ui.node(WidgetKind::Separator, &[]);
        let upright = ui.node(WidgetKind::Separator, &[]);
        ui.length(flat, PropertyId::Height, 21.0);
        ui.length(upright, PropertyId::Width, 41.0);
        let row = ui.app.create(WidgetKind::Row).unwrap();
        ui.length(row, PropertyId::Height, 16.0);
        ui.app.append(row, upright).unwrap();
        ui.window(&[flat, row]);
        ui.settle();
        assert_eq!(ui.observe(flat).frame.height, 21.0);
        assert_eq!(ui.observe(upright).frame.width, 41.0);
        // The rows of the one and the columns of the other that are not the
        // background: one or two of them, in the middle.
        let picture = ui.picture(flat);
        let background = picture[0][0];
        let rows = picture.iter().enumerate();
        let rows: Vec<_> = rows
            .filter(|(_, row)| row.iter().any(|pixel| *pixel != background))
            .map(|(index, _)| index)
            .collect();
        assert!(matches!(rows[..], [9 | 10] | [9, 10]), "{rows:?}");
        let picture = ui.picture(upright);
        assert_eq!(picture[0][0], background);
        let columns: Vec<_> = (0..picture[0].len())
            .filter(|column| picture.iter().any(|row| row[*column] != background))
            .collect();
        assert!(matches!(columns[..], [19 | 20] | [19, 20]), "{columns:?}");
    }
}

#[test]
fn a_separator_is_a_line_across_its_container() {
    // One after the other, as only one application at a time runs in the tests.
    for is_dark in [false, true] {
        let ui = if is_dark { Ui::dark() } else { Ui::new() };
        let flat = ui.node(WidgetKind::Separator, &[]);
        let upright = ui.node(WidgetKind::Separator, &[]);
        let row = ui.app.create(WidgetKind::Row).unwrap();
        ui.length(row, PropertyId::Height, 40.0);
        ui.app
            .append(row, ui.text(WidgetKind::Label, "Left"))
            .unwrap();
        ui.app.append(row, upright).unwrap();
        let (_, column) = ui.window(&[flat, row]);
        ui.settle();
        let [across, down] = [flat, upright].map(|node| ui.observe(node).frame);
        assert_eq!(across.width, ui.observe(column).frame.width);
        assert!(across.height >= 1.0 && across.height <= 3.0, "{across:?}");
        assert!(down.width >= 1.0 && down.width <= 3.0, "{down:?}");
        assert_eq!(down.height, 40.0);
        // Each is one line along it, and not the same all through.
        let picture = ui.picture(flat);
        assert!(
            picture
                .iter()
                .all(|row| row.iter().all(|pixel| *pixel == row[0]))
        );
        assert_ne!(picture[0], picture[picture.len() - 1]);
        let picture = ui.picture(upright);
        assert!(picture.iter().all(|row| *row == picture[0]));
        assert_ne!(picture[0][0], picture[0][picture[0].len() - 1]);
        // Moved to the Column it lies flat again.
        ui.app.append(column, upright).unwrap();
        ui.settle();
        assert_eq!(ui.observe(upright).frame.width, across.width);
        let picture = ui.picture(upright);
        assert_ne!(picture[0], picture[picture.len() - 1]);
    }
}
