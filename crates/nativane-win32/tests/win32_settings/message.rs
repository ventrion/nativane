//! The tests of message.rs that change a setting of the session.

use nativane_core::{NodeId, PropertyId, WidgetKind};

use crate::common::looks::{contrast, luminance};
use crate::common::message::{ask, parts};
use crate::support::{Ui, outer};

fn question(ui: &Ui) -> NodeId {
    let (window, _) = ui.window(&[ui.text(WidgetKind::Label, "below")]);
    let message = ask(
        ui,
        window,
        &[
            (PropertyId::Title, "Save the changes?"),
            (PropertyId::Text, "They are lost otherwise."),
            (PropertyId::Confirm, "Save it"),
            (PropertyId::Cancel, "Cancel"),
        ],
    );
    ui.settle();
    message
}

/// What is behind each part, from the title to the last button, and how well it can
/// be read.
fn looks(ui: &Ui, message: NodeId) -> Vec<([u8; 3], f64)> {
    let handle = ui.handle(message);
    let picture = ui.picture(message);
    let all = parts(handle);
    // The frame is not in the picture. Both have the margin on the left.
    let (whole, size) = (outer(handle), ui.observe(message).frame);
    let border = (whole.right - whole.left - size.width as i32) / 2;
    let top = whole.bottom - border - size.height as i32;
    let look = |place: nativane_win32::windows::Win32::Foundation::RECT| {
        let rows = (place.top - top) as usize..(place.bottom - top) as usize;
        let left = (place.left - whole.left - border) as usize;
        let columns = left + 3..left + (place.right - place.left) as usize - 3;
        contrast(&picture[rows], columns)
    };
    all.iter().map(|part| look(part.2)).collect()
}

#[test]
fn a_message_can_be_read_in_dark_mode() {
    let ui = Ui::dark();
    let message = question(&ui);
    let looks = looks(&ui, message);
    for (ground, ratio) in &looks {
        assert!(*ratio > 4.5, "{looks:?}");
        // The button that confirms has a light colour, as a primary one.
        let is_light = luminance(*ground) > 0.2;
        assert_eq!(is_light, *ground == looks[2].0, "{looks:?}");
    }
    // The user chooses the other look while it is open.
    ui.choose_dark(false);
    ui.wait_for("the light look", || {
        ui.settle();
        self::looks(&ui, message)[0].0 == [255; 3]
    });
    for (ground, ratio) in self::looks(&ui, message) {
        assert!(luminance(ground) > 0.7 && ratio > 4.5, "{ground:?} {ratio}");
    }
    // And then a contrast theme.
    ui.choose_contrast(true);
    ui.wait_for("the contrast theme", || {
        ui.settle();
        luminance(self::looks(&ui, message)[0].0) < 0.1
    });
    for (ground, ratio) in self::looks(&ui, message) {
        assert!(luminance(ground) < 0.1 && ratio > 7.0, "{ground:?} {ratio}");
    }
}

#[test]
fn a_message_can_be_read_in_a_contrast_theme() {
    let ui = Ui::high_contrast();
    let message = question(&ui);
    for (ground, ratio) in looks(&ui, message) {
        assert!(luminance(ground) < 0.1 && ratio > 7.0, "{ground:?} {ratio}");
    }
}
