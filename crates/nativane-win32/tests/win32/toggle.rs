//! The switch of a Toggle, which is a check box that is drawn here, and the line
//! of a Separator.

use nativane_core::{EventKind, NodeId, PropertyId, Value, WidgetKind};
use nativane_win32::windows::Win32::Graphics::Gdi::{
    COLOR_BTNTEXT, COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, GetSysColor,
    SYS_COLOR_INDEX,
};
use nativane_win32::windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use nativane_win32::windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomationTogglePattern, ToggleState_Off, ToggleState_On,
    UIA_CheckBoxControlTypeId, UIA_TogglePatternId,
};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::VK_SPACE;
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;

use crate::layout::rescale;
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
    // It is a check box for the keyboard, and so for screen readers: a button
    // that is no push button.
    let code = send(ui.handle(toggle), wm::WM_GETDLGCODE, 0, 0);
    assert_ne!(code & wm::DLGC_BUTTON as isize, 0, "{code:x}");
    let push = wm::DLGC_DEFPUSHBUTTON | wm::DLGC_UNDEFPUSHBUTTON;
    assert_eq!(code & push as isize, 0, "{code:x}");
}

#[test]
fn ui_automation_has_the_names_of_a_toggle() {
    let ui = Ui::new();
    let shown = ui.text(WidgetKind::Toggle, "Wi-Fi & more");
    let named = ui.text(WidgetKind::Toggle, "On");
    ui.set(named, PropertyId::AccessibleLabel, "Sound");
    ui.window(&[shown, named]);
    ui.listen(shown, EventKind::Change);
    ui.settle();
    // SAFETY: the class is that of the interface.
    let automation: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }.unwrap();
    let find = |node| {
        // SAFETY: calls of an interface that is there.
        unsafe {
            let element = automation.ElementFromHandle(ui.handle(node)).unwrap();
            let name = String::from_utf16_lossy(&element.CurrentName().unwrap());
            let kind = element.CurrentControlType().unwrap();
            (element, name, kind)
        }
    };
    let (element, name, kind) = find(shown);
    let expected = ("Wi-Fi & more", UIA_CheckBoxControlTypeId);
    assert_eq!((name.as_str(), kind), expected);
    assert_eq!(find(named).1, "Sound");
    // SAFETY: as above.
    unsafe {
        let toggle: IUIAutomationTogglePattern =
            element.GetCurrentPatternAs(UIA_TogglePatternId).unwrap();
        assert_eq!(toggle.CurrentToggleState().unwrap(), ToggleState_Off);
        toggle.Toggle().unwrap();
        assert_eq!(ui.events(1), [change(shown, true)]);
        assert_eq!(toggle.CurrentToggleState().unwrap(), ToggleState_On);
    }
    ui.set(named, PropertyId::AccessibleLabel, "");
    ui.settle();
    assert_eq!(find(named).1, "On");
}

#[test]
fn a_narrow_toggle_cuts_its_text_off_before_the_switch() {
    let ui = Ui::new();
    let long = "A setting with a name that has no room here";
    let [wide, narrow] = [(); 2].map(|()| ui.text(WidgetKind::Toggle, long));
    ui.length(wide, PropertyId::Width, 400.0);
    ui.length(narrow, PropertyId::Width, 150.0);
    let column = ui.app.create(WidgetKind::Column).unwrap();
    ui.set(column, PropertyId::Align, nativane_core::Align::Start);
    ui.app.append(column, wide).unwrap();
    ui.app.append(column, narrow).unwrap();
    ui.window(&[column]);
    ui.settle();
    move_the_pointer_away();
    assert_eq!(ui.observe(narrow).frame.width, 150.0);
    assert_eq!(switch(&ui, narrow), switch(&ui, wide));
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
    let row = ui.app.create(WidgetKind::Row).unwrap();
    ui.app.append(row, bare).unwrap();
    ui.window(&[off, on, disabled, row]);
    ui.settle();
    move_the_pointer_away();
    let pictures = [off, on, disabled].map(|node| switch(&ui, node));
    assert!(differing(&pictures[0], &pictures[1]) > 100);
    assert!(differing(&pictures[0], &pictures[2]) > 20);
    // Without a text it is as large as the switch with the room around it where
    // the focus is shown: 40 by 20, and 3 on each side.
    let size = ui.observe(bare).frame;
    assert_eq!((size.width, size.height), (46.0, 26.0));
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

/// A colour of the system, as a picture has it.
pub fn system(index: SYS_COLOR_INDEX) -> [u8; 3] {
    // SAFETY: takes a constant.
    let [red, green, blue, _] = unsafe { GetSysColor(index) }.to_le_bytes();
    [red, green, blue]
}

/// How many pixels around the switch of a Toggle have about this colour, at a
/// scale.
fn count(ui: &Ui, node: NodeId, color: [u8; 3], scale: usize) -> usize {
    let picture = ui.picture(node);
    let from = picture[0].len() - 40 * scale;
    let pixels = picture.iter().flat_map(|row| &row[from..]);
    let is_near = |pixel: &&[u8; 3]| pixel.iter().zip(color).all(|(a, b)| a.abs_diff(b) <= 24);
    pixels.filter(is_near).count()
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
