//! What the windows show.

use nativane_appkit::objc2_app_kit::{
    NSAccessibility, NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua,
    NSAppearanceNameDarkAqua, NSButton, NSTextField,
};
use nativane_core::{PropertyId, WidgetKind};

use crate::support::{Ui, is_ink};

crate::tests![
    the_window_follows_light_and_dark,
    the_first_picture_of_a_window_is_complete,
    a_covered_window_can_be_looked_at,
    what_the_spec_says_by_default_is_so,
];

fn brightness(pixel: [u8; 3]) -> u32 {
    pixel.into_iter().map(u32::from).sum::<u32>() / 3
}

fn the_window_follows_light_and_dark() {
    let ui = Ui::new();
    let label = ui.text(WidgetKind::Label, "Some text");
    let disabled = ui.text(WidgetKind::Label, "Some text");
    ui.set(disabled, PropertyId::Enabled, false);
    let button = ui.text(WidgetKind::Button, "Button");
    let (window, column) = ui.window(&[label, disabled, button]);
    ui.set(
        column,
        PropertyId::Padding,
        nativane_core::Insets::new(9.0, 9.0, 9.0, 9.0).unwrap(),
    );
    ui.settle();
    // SAFETY: constants of the system.
    let names = unsafe { [NSAppearanceNameAqua, NSAppearanceNameDarkAqua] };
    let frames = [label, button].map(|node| ui.observe(node).frame);
    let mut pictures = Vec::new();
    for (name, is_dark) in names.into_iter().zip([false, true]) {
        let appearance = NSAppearance::appearanceNamed(name);
        ui.native(window).setAppearance(appearance.as_deref());
        ui.settle();
        let picture = ui.picture(window);
        // Between the controls and in the corner, which is round on the screen.
        for (row, column) in [(4, 4), (picture.len() - 1, 0)] {
            let background = brightness(picture[row][column]);
            assert!(
                (background < 100) == is_dark,
                "{row}, {column}: {background}"
            );
        }
        // The text is what differs most from the background.
        let contrast = |node| {
            let picture = ui.picture(node);
            let background = brightness(picture[0][0]);
            let all = picture.iter().flatten();
            all.map(|pixel| brightness(*pixel).abs_diff(background))
                .max()
        };
        assert!(
            contrast(label) > Some(120),
            "{is_dark}: {:?}",
            contrast(label)
        );
        assert!(contrast(disabled) < contrast(label), "{is_dark}: disabled");
        pictures.push(picture);
    }
    assert!(pictures[0] != pictures[1]);
    assert_eq!([label, button].map(|node| ui.observe(node).frame), frames);
}

fn the_first_picture_of_a_window_is_complete() {
    let ui = Ui::new();
    let mut first = None;
    for _ in 0..10 {
        let label = ui.text(WidgetKind::Label, "The same in each");
        let (window, _) = ui.window(&[label]);
        ui.settle();
        let picture = ui.picture(window);
        assert!(*first.get_or_insert_with(|| picture.clone()) == picture);
        let background = picture[picture.len() - 1][0];
        assert!(
            picture
                .iter()
                .flatten()
                .any(|pixel| is_ink(*pixel, background))
        );
    }
}

fn a_covered_window_can_be_looked_at() {
    let ui = Ui::new();
    let label = ui.text(WidgetKind::Label, "In the window behind");
    let (behind, _) = ui.window(&[label]);
    ui.settle();
    let before = ui.picture(behind);
    let (front, _) = ui.window(&[]);
    ui.length(front, PropertyId::Width, 600.0);
    ui.length(front, PropertyId::Height, 400.0);
    ui.settle();
    let (behind_native, front_native) = (ui.native(behind), ui.native(front));
    let place = behind_native.frame();
    front_native.setFrameOrigin(objc2_foundation::NSPoint::new(
        place.origin.x - 50.0,
        place.origin.y - 50.0,
    ));
    behind_native.orderBack(None);
    ui.settle();
    assert!(ui.picture(behind) == before);
    // Also what has changed since it was covered.
    ui.set(label, PropertyId::Text, "In the window BEHIND");
    ui.settle();
    assert!(ui.picture(behind) != before);
}

/// Nothing is set, so every property has the default of the spec, where AppKit may
/// start with another one.
fn what_the_spec_says_by_default_is_so() {
    let ui = Ui::new();
    let label = ui.node(WidgetKind::Label, &[]);
    let button = ui.node(WidgetKind::Button, &[]);
    let (window, _) = ui.window(&[label, button]);
    ui.settle();
    let text = |text: Option<objc2::rc::Retained<objc2_foundation::NSString>>| {
        text.map_or_else(String::new, |text| text.to_string())
    };

    let native = ui.native(window);
    assert_eq!(native.title().to_string(), "", "title");
    assert!(native.isVisible(), "visible");
    assert_eq!(text(native.accessibilityLabel()), "", "accessible_label");
    assert_eq!(
        text(native.accessibilityHelp()),
        "",
        "accessible_description"
    );

    let label = ui.view(label).downcast::<NSTextField>().unwrap();
    assert_eq!(label.stringValue().to_string(), "", "text");
    assert!(label.isEnabled() && !label.isHidden());
    assert!(!label.isEditable() && !label.isSelectable());
    let cell = label.cell().unwrap();
    assert!(cell.wraps(), "wrap");
    assert_eq!(text(cell.accessibilityLabel()), "");
    assert_eq!(text(cell.accessibilityHelp()), "");

    let button = ui.view(button).downcast::<NSButton>().unwrap();
    assert_eq!(button.title().to_string(), "", "text");
    assert!(button.isEnabled() && !button.isHidden());
    let cell = button.cell().unwrap();
    assert_eq!(text(cell.accessibilityLabel()), "");
    assert_eq!(text(cell.accessibilityHelp()), "");
}
