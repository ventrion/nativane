//! The tests of dialog.rs that change a setting of the session.

use nativane_core::{PropertyId, WidgetKind};

use crate::common::looks::{contrast, luminance};
use crate::support::Ui;

#[test]
fn a_primary_button_has_a_colour_on_a_dark_background() {
    let ui = Ui::dark();
    let [plain, primary, disabled] = [(); 3].map(|()| ui.text(WidgetKind::Button, "Rename it"));
    ui.set(primary, PropertyId::Primary, true);
    ui.set(disabled, PropertyId::Primary, true);
    ui.set(disabled, PropertyId::Enabled, false);
    ui.window(&[plain, primary, disabled]);
    ui.settle();
    let look = |node| {
        let picture = ui.picture(node);
        contrast(&picture, 3..picture[0].len() - 3)
    };
    let (ground, ratio) = look(primary);
    assert!(ratio > 4.5, "{ratio} on {ground:?}");
    // Light, and of a colour.
    assert!(
        luminance(ground) > luminance(look(plain).0) + 0.2,
        "{ground:?}"
    );
    assert!(ground.iter().max().unwrap() - ground.iter().min().unwrap() > 30);
    let (ground, ratio) = look(disabled);
    assert!(
        luminance(ground) < 0.2 && ratio > 2.0,
        "{ratio} on {ground:?}"
    );
    // It is one like the others again without the property.
    ui.set(primary, PropertyId::Primary, false);
    ui.settle();
    ui.wait_for("the look", || ui.picture(primary) == ui.picture(plain));
}
