//! The tests of table.rs that change a setting of the session.

use crate::common::looks::{contrast, luminance};
use crate::common::scrolling::window_of;
use crate::common::table::*;
use crate::support::{Ui, handled};
use crate::user::bring_to_front;
use nativane_core::PropertyId;
use nativane_win32::windows::Win32::Foundation::RECT;

/// How well a part of a Table can be read, and what is behind its text.
fn read(ui: &Ui, files: &Files, area: RECT) -> ([u8; 3], f64) {
    let picture = ui.picture(files.node);
    let rows = picture[area.top as usize..area.bottom as usize].to_vec();
    contrast(&rows, area.left as usize + 3..area.right as usize - 3)
}

#[test]
fn a_table_can_be_read_in_dark_mode_and_in_a_contrast_theme() {
    for is_dark in [true, false] {
        let ui = if is_dark {
            Ui::dark()
        } else {
            Ui::high_contrast()
        };
        let files = files(&ui, 3);
        files.select(&ui, &["k1"]);
        let window = window_of(&ui, files.node);
        ui.settle();
        let list = ui.handle(files.node);
        let mut wrong = Vec::new();
        let mut check = |what: &str, area: RECT, least: f64| {
            let (ground, ratio) = read(&ui, &files, area);
            if ratio < least || is_dark && luminance(ground) > 0.2 {
                wrong.push(format!("{what}: {ratio:.2} on {ground:?}"));
            }
        };
        check("a heading", heading_area(list, 0), 4.5);
        check("a row", cell_area(list, 0, 0), 4.5);
        check("its second text", cell_area(list, 0, 1), 4.5);
        check("a selected row", cell_area(list, 1, 0), 4.5);
        // It can be told from the others, with the focus and without it.
        for has_focus in [false, true] {
            if has_focus {
                bring_to_front(&ui, window);
                handled(ui.app.focus(files.node));
                ui.settle();
                assert!(ui.is_focused(files.node));
            }
            let of = |row| luminance(read(&ui, &files, cell_area(list, row, 0)).0) + 0.05;
            let (selected, other) = (of(1), of(0));
            assert!(
                selected / other > 1.2,
                "dark: {is_dark}, {selected} on {other}"
            );
        }
        ui.set(files.node, PropertyId::Enabled, false);
        ui.settle();
        check("a disabled row", cell_area(list, 0, 0), 3.0);
        // Below the rows.
        let last = cell_area(list, 2, 0);
        let picture = ui.picture(files.node);
        let below = picture[last.bottom as usize + 20][50];
        if is_dark && luminance(below) > 0.1 {
            wrong.push(format!("below the rows of a disabled one: {below:?}"));
        }
        assert!(wrong.is_empty(), "dark: {is_dark}, {wrong:?}");
    }
}

/// What is behind the first row of a Table, and what is below the last.
fn grounds(ui: &Ui, files: &Files) -> [[u8; 3]; 2] {
    let list = ui.handle(files.node);
    let last = cell_area(list, 2, 0);
    let picture = ui.picture(files.node);
    let below = picture[last.bottom as usize + 20][50];
    [read(ui, files, cell_area(list, 0, 0)).0, below]
}

#[test]
fn a_disabled_table_has_the_ground_of_its_window() {
    for is_dark in [false, true] {
        let ui = if is_dark { Ui::dark() } else { Ui::new() };
        let files = files(&ui, 3);
        // From the start, and later.
        ui.set(files.node, PropertyId::Enabled, false);
        window_of(&ui, files.node);
        ui.settle();
        let (enabled, disabled) = match is_dark {
            true => ([0x19; 3], [0x20; 3]),
            false => ([0xff; 3], [0xf0; 3]),
        };
        assert_eq!(grounds(&ui, &files), [disabled; 2], "dark: {is_dark}");
        ui.set(files.node, PropertyId::Enabled, true);
        ui.settle();
        assert_eq!(grounds(&ui, &files), [enabled; 2], "dark: {is_dark}");
        ui.set(files.node, PropertyId::Enabled, false);
        ui.settle();
        assert_eq!(grounds(&ui, &files), [disabled; 2], "dark: {is_dark}");
    }
}

#[test]
fn a_table_follows_a_change_to_dark_and_back() {
    let ui = Ui::dark();
    let files = files(&ui, 3);
    window_of(&ui, files.node);
    ui.settle();
    let list = ui.handle(files.node);
    let both =
        || [heading_area(list, 0), cell_area(list, 0, 0)].map(|area| read(&ui, &files, area).0);
    assert!(both().iter().all(|ground| luminance(*ground) < 0.2));
    ui.choose_dark(false);
    ui.settle();
    assert!(both().iter().all(|ground| luminance(*ground) > 0.8));
}
