//! The switch of a Toggle, which is a check box that is drawn here, and the line
//! of a Separator.

use nativane_core::{EventKind, NodeId, PropertyId, Value, WidgetKind};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::VK_SPACE;
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;

use crate::support::{Ui, send};
use crate::user::{bring_to_front, click, move_the_pointer_away, press};

fn change(node: NodeId, is_on: bool) -> (NodeId, EventKind, Option<Value>) {
    (node, EventKind::Change, Some(is_on.into()))
}

fn is_checked(ui: &Ui, node: NodeId) -> bool {
    send(ui.handle(node), wm::BM_GETCHECK, 0, 0) == 1
}

/// The columns at the right end of a picture, where the switch is.
fn switch(ui: &Ui, node: NodeId) -> Vec<Vec<[u8; 3]>> {
    let picture = ui.picture(node);
    let from = picture[0].len() - 40;
    picture.iter().map(|row| row[from..].to_vec()).collect()
}

fn differing(one: &[Vec<[u8; 3]>], other: &[Vec<[u8; 3]>]) -> usize {
    let pairs = one.iter().flatten().zip(other.iter().flatten());
    pairs.filter(|(one, other)| one != other).count()
}

#[test]
fn a_click_between_the_text_and_the_switch_and_the_space_bar_switch_it() {
    let ui = Ui::new();
    let toggle = ui.text(WidgetKind::Toggle, "On & off");
    ui.length(toggle, PropertyId::Width, 240.0);
    let (window, _) = ui.window(&[toggle]);
    ui.listen(toggle, EventKind::Change);
    ui.settle();
    bring_to_front(&ui, window);
    click(ui.handle(toggle), 1);
    assert_eq!(ui.events(1), [change(toggle, true)]);
    assert!(is_checked(&ui, toggle) && ui.is_focused(toggle));
    press(&[], VK_SPACE);
    assert_eq!(ui.events(1), [change(toggle, false)]);
    // It is a check box for the keyboard, and so for screen readers.
    let style = send(ui.handle(toggle), wm::WM_GETDLGCODE, 0, 0);
    assert_eq!(style & wm::DLGC_UNDEFPUSHBUTTON as isize, 0);
}

#[test]
fn the_switch_is_drawn_and_shows_its_state() {
    let ui = Ui::new();
    let [off, on, disabled] = [(); 3].map(|()| ui.text(WidgetKind::Toggle, "Words"));
    ui.set(on, PropertyId::Checked, true);
    ui.set(disabled, PropertyId::Enabled, false);
    for node in [off, on, disabled] {
        ui.length(node, PropertyId::Width, 200.0);
    }
    let bare = ui.node(WidgetKind::Toggle, &[]);
    ui.window(&[off, on, disabled, bare]);
    ui.settle();
    move_the_pointer_away();
    let pictures = [off, on, disabled].map(|node| switch(&ui, node));
    assert!(differing(&pictures[0], &pictures[1]) > 100);
    assert!(differing(&pictures[0], &pictures[2]) > 20);
    // Without a text it is as wide as the switch, which is more than twice as
    // wide as high.
    let frame = ui.observe(bare).frame;
    assert!(frame.height >= 20.0, "{frame:?}");
    ui.set(off, PropertyId::Checked, true);
    ui.settle();
    assert_eq!(switch(&ui, off), pictures[1]);
}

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
