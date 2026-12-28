//! Sizes of texts and places of controls.

use nativane_core::{Align, NodeId, PropertyId, WidgetKind};

use crate::support::{Ui, client, handled, outer, send};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging::{
    GW_CHILD, GW_HWNDNEXT, GetWindow, WM_DPICHANGED,
};

/// The texts have everything that a `STATIC` could draw in another way than it is
/// measured.
const TEXTS: [&str; 12] = [
    "Word",
    "one two three four five six seven",
    "a      b",
    "  before",
    "after   ",
    "two\nlines",
    "ended\n",
    "tab\tstop",
    "Save & close && more",
    "italics fjf Wg|",
    "incomprehensibilities of antidisestablishmentarianism",
    "多言語のテキストを折り返す",
];

fn is_ink(pixel: &[u8; 3], background: &[u8; 3]) -> bool {
    pixel
        .iter()
        .zip(background)
        .any(|(a, b)| a.abs_diff(*b) > 24)
}

/// Whatever a Label draws is inside the size that it was measured with: with more
/// room there is no ink beyond, and the same ink within.
#[test]
fn a_label_draws_within_the_size_it_is_measured_with() {
    let ui = Ui::new();
    let mut pairs = Vec::new();
    for text in TEXTS {
        for width in [None, Some(60.0), Some(97.0)] {
            let own = ui.text(WidgetKind::Label, text);
            let roomy = ui.text(WidgetKind::Label, text);
            for node in [own, roomy] {
                if let Some(width) = width {
                    ui.length(node, PropertyId::Width, width);
                }
            }
            ui.length(roomy, PropertyId::Height, 150.0);
            pairs.push((text, width, own, roomy));
        }
    }
    let rows: Vec<NodeId> = pairs
        .chunks(6)
        .map(|chunk| {
            let row = ui.node(WidgetKind::Row, &[(PropertyId::Gap, 12.0.into())]);
            for (_, _, own, roomy) in chunk {
                handled(ui.app.append(row, *own));
                handled(ui.app.append(row, *roomy));
            }
            row
        })
        .collect();
    let (window, _) = ui.window(&rows);
    ui.length(window, PropertyId::Width, 3000.0);
    ui.settle();
    let mut wrong = Vec::new();
    for (text, width, own, roomy) in pairs {
        let (small, large) = (ui.picture(own), ui.picture(roomy));
        let background = large[large.len() - 1][0];
        let height = small.len();
        let has_ink = |row: &Vec<[u8; 3]>| row.iter().any(|pixel| is_ink(pixel, &background));
        let is_blank = !small.iter().any(has_ink);
        let is_beyond = large[height..].iter().any(has_ink);
        if is_blank || is_beyond || small[..] != large[..height] {
            let lines = large.iter().rposition(has_ink).map(|row| row + 1);
            wrong.push(format!(
                "{text:?} at {width:?}: {height} high, ink to {lines:?}, {:?}",
                ui.observe(own).frame
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn the_width_and_height_of_a_window_are_its_content_area() {
    let ui = Ui::new();
    let (window, column) = ui.window(&[]);
    ui.length(window, PropertyId::Width, 420.0);
    ui.length(window, PropertyId::Height, 240.0);
    ui.settle();
    let handle = ui.handle(window);
    assert_eq!(client(handle), (420, 240));
    assert_eq!(ui.observe(column).frame.width, 420.0);
    ui.length(window, PropertyId::Width, 500.0);
    ui.settle();
    assert_eq!(client(handle), (500, 240));
}

/// Windows shows the window on a monitor with another scale: this is what it sends.
pub(crate) fn rescale(ui: &Ui, window: NodeId, dpi: u32) {
    let handle = ui.handle(window);
    let mut place = outer(handle);
    // The window still has the frame of its true scale.
    let around = (
        place.right - place.left - client(handle).0,
        place.bottom - place.top - client(handle).1,
    );
    let mut size = nativane_win32::windows::Win32::Foundation::SIZE::default();
    let wanted = send(handle, 740, dpi as usize, &raw mut size as isize);
    assert_eq!(wanted, 1, "it says how large it wants to be");
    let pixels = |length: f64| (length * f64::from(dpi) / 96.0).round() as i32;
    let content = ui.observe(window).frame;
    place.right = place.left + pixels(content.width) + around.0;
    place.bottom = place.top + pixels(content.height) + around.1;
    // The frame has another scale too, so this is only about the same.
    assert!((place.right - place.left - size.cx).abs() < 20, "{size:?}");
    assert!((place.bottom - place.top - size.cy).abs() < 60, "{size:?}");
    let both = (dpi | dpi << 16) as usize;
    send(handle, WM_DPICHANGED, both, &raw const place as isize);
}

#[test]
fn another_scale_keeps_the_logical_sizes_and_leaves_no_gaps() {
    let ui = Ui::new();
    let cells: Vec<_> = (0..9)
        .map(|n| ui.text(WidgetKind::Button, &format!("{n}")))
        .collect();
    let row = ui.node(
        WidgetKind::Row,
        &[(PropertyId::Align, Align::Stretch.into())],
    );
    for cell in &cells {
        ui.set(*cell, PropertyId::Grow, 1.0);
        ui.length(*cell, PropertyId::Width, 0.0);
        ui.length(*cell, PropertyId::MinWidth, 0.0);
        handled(ui.app.append(row, *cell));
    }
    let label = ui.text(WidgetKind::Label, "The quick brown fox");
    let (window, column) = ui.window(&[row, label]);
    ui.set(column, PropertyId::Align, Align::Stretch);
    ui.length(window, PropertyId::Width, 331.0);
    ui.length(window, PropertyId::Height, 200.0);
    ui.settle();
    let line = ui.observe(label).frame.height;
    let order = siblings(&ui, window);
    for dpi in [120, 144, 168, 192, 96] {
        rescale(&ui, window, dpi);
        ui.settle();
        let scale = f64::from(dpi) / 96.0;
        let (width, height) = client(ui.handle(window));
        assert!(
            (f64::from(width) - 331.0 * scale).abs() <= 1.0,
            "{dpi}: {width}"
        );
        assert!(
            (f64::from(height) - 200.0 * scale).abs() <= 1.0,
            "{dpi}: {height}"
        );
        // The same text, with a larger font, whose lines are not exactly as high.
        let now = ui.observe(label).frame.height;
        assert!((now - line).abs() <= 3.0, "{dpi}: {now} for {line}");
        assert_eq!(siblings(&ui, window), order, "{dpi}");
        let picture = ui.picture(label);
        let has_ink = |row: &Vec<[u8; 3]>| row.iter().any(|pixel| is_ink(pixel, &row[0]));
        assert!(picture.iter().any(has_ink), "{dpi}: nothing is drawn");
        let places: Vec<_> = cells.iter().map(|cell| outer(ui.handle(*cell))).collect();
        for pair in places.windows(2) {
            assert_eq!(pair[0].right, pair[1].left, "{dpi}");
        }
        assert_eq!(places[8].right - places[0].left, width, "{dpi}");
    }
}

/// The order of Tab is that of the siblings for Windows.
fn siblings(ui: &Ui, window: NodeId) -> Vec<isize> {
    // SAFETY: takes handles.
    let mut next = unsafe { GetWindow(ui.handle(window), GW_CHILD) };
    let mut all = Vec::new();
    while let Ok(control) = next {
        all.push(control.0 as isize);
        // SAFETY: takes handles.
        next = unsafe { GetWindow(control, GW_HWNDNEXT) };
    }
    all
}

#[test]
fn the_controls_are_in_the_order_of_the_tree() {
    let ui = Ui::new();
    let [a, b, c, d] = ["a", "b", "c", "d"].map(|text| ui.text(WidgetKind::Button, text));
    let row = ui.node(WidgetKind::Row, &[]);
    handled(ui.app.append(row, b));
    handled(ui.app.append(row, c));
    let (window, column) = ui.window(&[a, row, d]);
    ui.settle();
    let handles = |nodes: &[NodeId]| -> Vec<isize> {
        nodes
            .iter()
            .map(|node| ui.handle(*node).0 as isize)
            .collect()
    };
    let before = handles(&[a, b, c, d]);
    assert_eq!(siblings(&ui, window), before);
    // The controls stay the same when their nodes move.
    handled(ui.app.insert(column, d, 0));
    handled(ui.app.insert(row, c, 0));
    ui.settle();
    assert_eq!(siblings(&ui, window), handles(&[d, a, c, b]));
    handled(ui.app.detach(row));
    ui.settle();
    assert_eq!(siblings(&ui, window), handles(&[d, a]));
    handled(ui.app.insert(column, row, 1));
    ui.settle();
    assert_eq!(siblings(&ui, window), handles(&[d, c, b, a]));
    assert_eq!(handles(&[a, b, c, d]), before);
}

/// What is in an invisible or disabled container is so for Windows too.
#[test]
fn a_container_hides_and_disables_what_is_in_it() {
    use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
    use nativane_win32::windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;
    let ui = Ui::new();
    let button = ui.text(WidgetKind::Button, "Inside");
    let inner = ui.node(WidgetKind::Row, &[]);
    let outer = ui.node(WidgetKind::Column, &[]);
    handled(ui.app.append(inner, button));
    handled(ui.app.append(outer, inner));
    ui.window(&[outer]);
    ui.settle();
    let handle = ui.handle(button);
    // SAFETY: takes a handle.
    let state = || unsafe {
        (
            IsWindowVisible(handle).as_bool(),
            IsWindowEnabled(handle).as_bool(),
        )
    };
    assert_eq!(state(), (true, true));
    ui.set(outer, PropertyId::Enabled, false);
    ui.settle();
    assert_eq!(state(), (true, false));
    ui.set(outer, PropertyId::Visible, false);
    ui.set(inner, PropertyId::Enabled, false);
    ui.settle();
    assert_eq!(state(), (false, false));
    ui.set(outer, PropertyId::Visible, true);
    ui.set(outer, PropertyId::Enabled, true);
    ui.settle();
    assert_eq!(state(), (true, false));
    ui.set(inner, PropertyId::Enabled, true);
    ui.settle();
    assert_eq!(state(), (true, true));
}
