//! The mark of a Checkbox, and its text.

use nativane_core::{Action, EventKind, NodeId, PropertyId, Value, WidgetKind};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{VK_RETURN, VK_SPACE};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;

use crate::support::{Ui, handled, send};
use crate::user::{bring_to_front, click, move_the_pointer_away, press};

fn change(node: NodeId, is_on: bool) -> (NodeId, EventKind, Option<Value>) {
    (node, EventKind::Change, Some(is_on.into()))
}

fn is_checked(ui: &Ui, node: NodeId) -> bool {
    send(ui.handle(node), wm::BM_GETCHECK, 0, 0) == 1
}

#[test]
fn every_click_and_the_space_bar_change_the_mark() {
    let ui = Ui::new();
    let checkbox = ui.text(WidgetKind::Checkbox, "On & off");
    let (window, _) = ui.window(&[checkbox]);
    ui.listen(checkbox, EventKind::Change);
    ui.settle();
    bring_to_front(&ui, window);
    click(ui.handle(checkbox), 1);
    assert_eq!(ui.events(1), [change(checkbox, true)]);
    assert!(is_checked(&ui, checkbox) && ui.is_focused(checkbox));
    // Windows takes the second of two for a double click.
    click(ui.handle(checkbox), 5);
    let expected = [false, true, false, true, false].map(|is_on| change(checkbox, is_on));
    assert_eq!(ui.events(5), expected);
    press(&[], VK_SPACE);
    assert_eq!(ui.events(1), [change(checkbox, true)]);
    // Enter is for buttons.
    press(&[], VK_RETURN);
    press(&[], VK_SPACE);
    assert_eq!(ui.events(1), [change(checkbox, false)]);
    // It is still a check box, although it has had the focus.
    let style = send(ui.handle(checkbox), wm::WM_GETDLGCODE, 0, 0);
    assert_eq!(style & wm::DLGC_UNDEFPUSHBUTTON as isize, 0);
}

/// What the user does is undone if the application does not take it over.
#[test]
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

/// The natural width is the one that the control draws in: nothing is cut off, and
/// next to nothing is left over.
#[test]
fn a_checkbox_is_as_wide_as_its_text() {
    let ui = Ui::new();
    move_the_pointer_away();
    let texts = [
        "I accept the terms",
        "Save & close",
        "two\nlines",
        "WWW",
        "x",
    ];
    for text in texts {
        let natural = ui.text(WidgetKind::Checkbox, text);
        let wide = ui.text(WidgetKind::Checkbox, text);
        ui.length(wide, PropertyId::Width, 300.0);
        let empty = ui.text(WidgetKind::Checkbox, "");
        let (window, _) = ui.window(&[natural, wide, empty]);
        ui.settle();
        let width = ui.observe(natural).frame.width as usize;
        let mut pictures = [vec![], vec![]];
        // One that was below the pointer fades into its normal look.
        ui.wait_for(&format!("the same look: {text:?}"), || {
            pictures = [natural, wide].map(|node| ui.picture(node));
            let [own, more] = &pictures;
            let mut rows = own.iter().zip(more);
            own.len() == more.len() && rows.all(|(row, wide)| row[..] == wide[..row.len()])
        });
        let [own, more] = pictures;
        let background = more[0][299];
        let is_ink = |row: &Vec<[u8; 3]>, from: usize| row[from..].iter().any(|p| *p != background);
        for row in &more {
            assert!(!is_ink(row, width), "{text:?} is cut off");
        }
        assert!(more.iter().any(|row| is_ink(row, width - 6)), "{text:?}");
        let [box_width, line] = [ui.observe(empty).frame.width, own.len() as f64];
        assert!(box_width > 8.0 && box_width < 24.0, "{box_width}");
        assert!(line >= if text.contains('\n') { 28.0 } else { 14.0 });
        handled(ui.app.close(window));
        ui.settle();
    }
}
