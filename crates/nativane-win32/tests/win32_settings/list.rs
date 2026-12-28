//! The tests of list.rs that change a setting of the session.

use crate::common::list::*;
use crate::common::looks::{contrast, luminance};
use crate::common::scrolling::bar_width;
use crate::select::on_screen;
use crate::support::{Ui, outer, send};
use crate::user::{bring_to_front, press};
use nativane_core::{Action, Align, WidgetKind};
use nativane_win32::windows::Win32::Graphics::Gdi::{
    RDW_ALLCHILDREN, RDW_ERASE, RDW_INVALIDATE, RDW_UPDATENOW, RedrawWindow,
};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::VK_TAB;
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;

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

/// Windows copies the rows that stay in view, on the screen itself.
#[test]
fn what_is_copied_while_a_list_scrolls_looks_as_if_drawn_anew() {
    let ui = Ui::new();
    let scene = scene(&ui, 1_000, 40.0, WidgetKind::Button, Align::Center);
    bring_to_front(&ui, scene.window);
    let list = ui.handle(scene.list);
    let wheel = |steps: i16| {
        let amount = usize::from((-120 * steps).cast_unsigned()) << 16;
        send(list, wm::WM_MOUSEWHEEL, amount, 0);
        ui.settle();
    };
    let shown = || on_screen(outer(list));
    let check = |what: &str| {
        let copied = shown();
        let flags = RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW;
        // SAFETY: takes a handle.
        assert!(unsafe { RedrawWindow(Some(list), None, None, flags) }.as_bool());
        ui.settle();
        // The screen follows with the next picture of the desktop.
        ui.wait_for(what, || shown() == copied);
    };
    ui.app.perform(scene.before, &Action::Focus).unwrap();
    ui.settle();
    for has_line in [false, true] {
        if has_line {
            press(&[], VK_TAB);
            ui.wait_for("the List", || ui.is_focused(scene.list));
            ui.settle();
        }
        for steps in [1, 1, 2, -1, -3, 3] {
            let before = shown();
            wheel(steps);
            ui.wait_for("the rows have moved", || shown() != before);
            check("the same as drawn anew");
        }
    }
}
