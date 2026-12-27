//! The mark of a Checkbox.

use nativane_appkit::objc2_app_kit::{
    NSButton, NSControlStateValueOn, NSEventModifierFlags, NSEventType,
};
use nativane_core::{Action, EventKind, NodeId, PropertyId, WidgetKind};

use crate::support::{SPACE, Seen, Ui, handled, is_ink};

crate::tests![
    every_click_and_the_space_bar_change_the_mark,
    the_application_has_the_last_word,
    a_checkbox_is_as_large_as_its_text,
];

fn change(node: NodeId, is_on: bool) -> Seen {
    (node, EventKind::Change, Some(is_on.into()))
}

fn is_checked(ui: &Ui, node: NodeId) -> bool {
    let button = ui.view(node).downcast::<NSButton>().unwrap();
    button.state() == NSControlStateValueOn
}

fn every_click_and_the_space_bar_change_the_mark() {
    let ui = Ui::new();
    let checkbox = ui.text(WidgetKind::Checkbox, "Accept");
    let (window, _) = ui.window(&[checkbox]);
    ui.listen(checkbox, EventKind::Change);
    ui.settle();
    ui.wait_for_mouse(window);
    // Fast ones, each of which counts, and no third state after the second.
    for _ in 0..5 {
        ui.mouse(window, NSEventType::LeftMouseDown, ui.middle(checkbox));
        ui.mouse(window, NSEventType::LeftMouseUp, ui.middle(checkbox));
    }
    let expected = [true, false, true, false, true].map(|is_on| change(checkbox, is_on));
    assert_eq!(ui.events(5), expected);
    assert!(is_checked(&ui, checkbox));
    handled(ui.app.focus(checkbox));
    ui.settle();
    ui.press(window, NSEventModifierFlags::empty(), SPACE);
    assert_eq!(ui.events(1), [change(checkbox, false)]);
    for action in [Action::Toggle, Action::Click] {
        ui.app.perform(checkbox, &action).unwrap();
        ui.settle();
    }
    assert_eq!(
        ui.events(2),
        [change(checkbox, true), change(checkbox, false)]
    );
    // Not by the application.
    ui.set(checkbox, PropertyId::Checked, true);
    ui.settle();
    assert!(is_checked(&ui, checkbox));
    assert_eq!(ui.take_events(), []);
}

fn the_application_has_the_last_word() {
    let ui = Ui::new();
    let checkbox = ui.text(WidgetKind::Checkbox, "Always");
    ui.set(checkbox, PropertyId::Checked, true);
    ui.window(&[checkbox]);
    let app = ui.app.downgrade();
    let keep = move |event: &nativane_core::Event| {
        let app = app.upgrade().unwrap();
        handled(app.set(event.node, PropertyId::Checked, true));
    };
    handled(ui.app.set_handler(checkbox, EventKind::Change, keep));
    ui.settle();
    for _ in 0..2 {
        ui.app.perform(checkbox, &Action::Toggle).unwrap();
        assert!(!is_checked(&ui, checkbox));
        ui.settle();
        assert!(is_checked(&ui, checkbox));
    }
}

/// The natural size is the one that the control draws in: nothing is cut off, and
/// next to nothing is left over.
fn a_checkbox_is_as_large_as_its_text() {
    let ui = Ui::new();
    let texts = [
        "I accept the terms",
        "Save & close",
        "two\nlines",
        "WWW",
        "x",
        "",
    ];
    for text in texts {
        let natural = ui.text(WidgetKind::Checkbox, text);
        let wide = ui.text(WidgetKind::Checkbox, text);
        ui.length(wide, PropertyId::Width, 300.0);
        let (window, column) = ui.window(&[natural, wide]);
        let space = nativane_core::Insets::new(5.0, 5.0, 5.0, 5.0).unwrap();
        ui.set(column, PropertyId::Padding, space);
        ui.settle();
        let size = ui.observe(natural).frame;
        println!("{text:?}: {} x {}", size.width, size.height);
        let [own, more] = [natural, wide].map(|node| ui.picture(node));
        let background = more[0][more[0].len() - 1];
        let has_ink =
            |row: &Vec<[u8; 3]>, from: usize| row[from..].iter().any(|p| is_ink(*p, background));
        let width = own[0].len();
        assert_eq!(own.len(), more.len());
        for (y, (row, wide)) in own.iter().zip(&more).enumerate() {
            let other =
                (0..width).find(|x| row[*x].iter().zip(wide[*x]).any(|(a, b)| a.abs_diff(b) > 8));
            assert_eq!(
                other, None,
                "{text:?} is drawn in another way in row {y} of {width}"
            );
            assert!(!has_ink(wide, width), "{text:?} is cut off");
        }
        assert!(more.iter().any(|row| has_ink(row, width - 7)), "{text:?}");
        let is_high = size.height >= 26.0;
        assert_eq!(is_high, text.contains('\n'), "{text:?}");
        handled(ui.app.close(window));
        ui.settle();
    }
}
