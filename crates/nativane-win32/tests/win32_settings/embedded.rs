//! The colours of an embedded Window where the user has chosen others.

use nativane_core::{Insets, PropertyId, WidgetKind};
use nativane_win32::windows::Win32::Graphics::Gdi::{COLOR_BTNFACE, GetSysColor};

use crate::common::around::{Scene, wait_for};
use crate::support::Ui;

fn scene(ui: Ui) -> Scene<Ui> {
    let scene = Scene::with(ui);
    let padding = Insets::uniform(20.0).unwrap();
    scene
        .page
        .set(scene.page.column, PropertyId::Padding, padding);
    let label = scene.page.add(WidgetKind::Label, "Text");
    scene.around.show();
    scene.page.wait_shown(label);
    scene
}

/// Many programs do not follow the choice, and a dark page would look wrong in them.
#[test]
fn in_a_light_window_it_is_light_where_applications_are_dark() {
    let scene = scene(Ui::dark());
    wait_for("the colours of the window", || {
        let (corner, darkest, _) = scene.page.colors();
        corner == [0xff; 3] && darkest < 0x40
    });
}

#[test]
fn a_contrast_theme_that_is_chosen_while_the_page_is_open_has_its_colours() {
    let scene = scene(Ui::new());
    let corner = || scene.page.colors().0;
    wait_for("the colours of the window", || corner() == [0xff; 3]);
    scene.serial.choose_contrast(true);
    // SAFETY: takes a constant.
    let color = unsafe { GetSysColor(COLOR_BTNFACE) }.to_le_bytes();
    assert_ne!(color[..3], [0xff; 3]);
    wait_for("the colours of the theme", || corner() == color[..3]);
    scene.serial.choose_contrast(false);
    wait_for("those of the window again", || corner() == [0xff; 3]);
}

#[test]
fn a_contrast_theme_has_its_own_colours() {
    let scene = scene(Ui::high_contrast());
    // SAFETY: takes a constant.
    let color = unsafe { GetSysColor(COLOR_BTNFACE) }.to_le_bytes();
    assert_ne!(color[..3], [0xff; 3]);
    wait_for("the colours of the theme", || {
        scene.page.colors().0 == color[..3]
    });
}
