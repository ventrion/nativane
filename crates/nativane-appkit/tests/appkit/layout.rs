//! Sizes of texts and places of controls.

use nativane_appkit::objc2_app_kit::{NSControl, NSFontSetChangedNotification};
use nativane_core::{Align, NodeId, PropertyId, WidgetKind};
use objc2_foundation::NSNotificationCenter;

use crate::support::{Ui, counter, handled, is_ink};

crate::tests![
    a_label_draws_within_the_size_it_is_measured_with,
    a_label_breaks_no_word_and_shows_what_does_not_fit,
    a_button_fills_its_frame,
    the_width_and_height_of_a_window_are_its_content_area,
    neighbours_meet_on_the_pixels_of_the_screen,
    the_controls_are_in_the_order_of_the_tree,
    a_container_hides_and_disables_what_is_in_it,
    other_fonts_are_measured_again,
];

/// The texts have everything that a control could draw in another way than it is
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

type Picture = Vec<Vec<[u8; 3]>>;

fn has_ink(row: &[[u8; 3]], background: [u8; 3]) -> bool {
    row.iter().any(|pixel| is_ink(*pixel, background))
}

/// Whatever a Label draws is inside the size that it was measured with: with more
/// room there is no ink beyond, and the same ink within.
fn a_label_draws_within_the_size_it_is_measured_with() {
    let ui = Ui::new();
    let own = ui.text(WidgetKind::Label, "");
    let roomy = ui.text(WidgetKind::Label, "");
    ui.length(roomy, PropertyId::Height, 200.0);
    let cells = [own, roomy].map(|label| {
        let cell = ui.node(WidgetKind::Column, &[]);
        ui.length(cell, PropertyId::Width, 400.0);
        handled(ui.app.append(cell, label));
        cell
    });
    let row = ui.node(WidgetKind::Row, &[]);
    cells
        .iter()
        .for_each(|cell| handled(ui.app.append(row, *cell)));
    ui.window(&[row]);
    let mut wrong = Vec::new();
    for text in TEXTS {
        for width in [None, Some(60.0), Some(97.0)] {
            for label in [own, roomy] {
                ui.set(label, PropertyId::Text, text);
                match width {
                    Some(width) => ui.length(label, PropertyId::Width, width),
                    None => ui.set(label, PropertyId::Width, nativane_core::Length::AUTO),
                }
            }
            ui.settle();
            let (small, large) = (ui.picture(own), ui.picture(roomy));
            let background = large[large.len() - 1][0];
            let height = small.len();
            let is_blank = !small.iter().any(|row| has_ink(row, background));
            let is_beyond = large[height..].iter().any(|row| has_ink(row, background));
            if is_blank || is_beyond || small[..] != large[..height] {
                let last = large.iter().rposition(|row| has_ink(row, background));
                wrong.push(format!(
                    "{text:?} at {width:?}: {height} high, ink to {last:?}, {:?}",
                    ui.observe(own).frame
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The part of a picture with this many columns less at the left.
fn from_column(picture: &Picture, column: usize) -> Picture {
    picture.iter().map(|row| row[column..].to_vec()).collect()
}

fn a_label_breaks_no_word_and_shows_what_does_not_fit() {
    let ui = Ui::new();
    let word = ui.text(WidgetKind::Label, "incomprehensibilities");
    let narrow = ui.text(WidgetKind::Label, "incomprehensibilities");
    ui.length(narrow, PropertyId::Width, 40.0);
    let line = ui.text(WidgetKind::Label, "not wrapped, whatever it takes");
    ui.set(line, PropertyId::Wrap, false);
    ui.length(line, PropertyId::Width, 40.0);
    let (window, column) = ui.window(&[word, narrow, line]);
    ui.length(window, PropertyId::Width, 300.0);
    ui.settle();
    let [free, cut, unwrapped] = [word, narrow, line].map(|node| ui.observe(node));
    assert_eq!(cut.frame.width, 40.0);
    assert_eq!(cut.frame.height, free.frame.height, "the word was broken");
    assert_eq!(cut.content_size.width, free.frame.width);
    assert!(unwrapped.content_size.width > 150.0 && unwrapped.frame.width == 40.0);
    // The rest of the text is there, beyond the frame.
    let picture = from_column(&ui.picture(column), 45);
    let background = picture[0][picture[0].len() - 1];
    let scale = ui.native(window).backingScaleFactor();
    for node in [narrow, line] {
        let frame = ui.observe(node).window_frame;
        let rows = (frame.y * scale) as usize..((frame.y + frame.height) * scale) as usize;
        let is_shown = picture[rows].iter().any(|row| has_ink(row, background));
        assert!(is_shown, "{node:?} is cut off");
    }
}

/// The usual button has one height, so one with a higher frame would lie in the
/// middle of it.
fn a_button_fills_its_frame() {
    let ui = Ui::new();
    let [natural, high, lines] =
        ["Button", "Button", "Two\nlines"].map(|text| ui.text(WidgetKind::Button, text));
    ui.length(high, PropertyId::Height, 60.0);
    let (window, column) = ui.window(&[natural, high, lines]);
    // One must not have the shadow of another in its picture.
    ui.set(column, PropertyId::Gap, 20.0);
    let padding = nativane_core::Insets::new(20.0, 0.0, 0.0, 0.0);
    ui.set(column, PropertyId::Padding, padding.unwrap());
    ui.settle();
    let scale = ui.native(window).backingScaleFactor();
    assert!(ui.observe(lines).frame.height > ui.observe(natural).frame.height + 8.0);
    // Measured alike, whatever frame it has.
    let sizes = [natural, high].map(|node| ui.observe(node).content_size);
    assert_eq!(sizes[0], sizes[1]);
    for node in [natural, high, lines] {
        let picture = ui.picture(node);
        // The corner is round, so it has the colour of the window.
        let background = picture[0][0];
        let middle = picture[0].len() / 2;
        let near = (3.0 * scale) as usize;
        let differs = |pixel: [u8; 3]| pixel != background;
        assert!(differs(picture[near][middle]), "{node:?} at the top");
        let last = picture.len() - 1 - near;
        assert!(differs(picture[last][middle]), "{node:?} at the bottom");
        let row = &picture[picture.len() / 2];
        assert!(differs(row[near]) && differs(row[row.len() - 1 - near]));
    }
    // And back.
    ui.set(high, PropertyId::Height, nativane_core::Length::AUTO);
    ui.settle();
    assert_eq!(
        ui.observe(high).frame.height,
        ui.observe(natural).frame.height
    );
    assert!(ui.picture(high) == ui.picture(natural));
}

fn the_width_and_height_of_a_window_are_its_content_area() {
    let ui = Ui::new();
    let (window, column) = ui.window(&[]);
    ui.length(window, PropertyId::Width, 420.0);
    ui.length(window, PropertyId::Height, 240.0);
    ui.settle();
    assert_eq!(ui.content(window), (420.0, 240.0));
    assert_eq!(ui.observe(column).frame.width, 420.0);
    let top = |window| {
        let frame = ui.native(window).frame();
        frame.origin.y + frame.size.height
    };
    let before = top(window);
    ui.length(window, PropertyId::Width, 500.0);
    ui.length(window, PropertyId::Height, 200.0);
    ui.settle();
    assert_eq!(ui.content(window), (500.0, 200.0));
    assert_eq!(top(window), before, "the title bar has moved");
}

fn neighbours_meet_on_the_pixels_of_the_screen() {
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
    let (window, column) = ui.window(&[row]);
    ui.set(column, PropertyId::Align, Align::Stretch);
    ui.length(window, PropertyId::Width, 331.0);
    ui.settle();
    let scale = ui.native(window).backingScaleFactor();
    // What one sees of the buttons, as AppKit has them.
    let places: Vec<_> = cells
        .iter()
        .map(|cell| {
            let view = ui.view(*cell);
            view.alignmentRectForFrame(view.frame())
        })
        .collect();
    let right = |n: usize| places[n].origin.x + places[n].size.width;
    for (n, place) in places.iter().enumerate() {
        assert_eq!((place.origin.x * scale).fract(), 0.0, "{place:?}");
        assert!(n == 0 || right(n - 1) == place.origin.x, "{places:?}");
        assert_eq!(place.size.width, ui.observe(cells[n]).frame.width);
    }
    assert_eq!((places[0].origin.x, right(8)), (0.0, 331.0));
}

/// The order of the views is that in which Tab goes and VoiceOver finds them.
fn subviews(ui: &Ui, window: NodeId) -> Vec<usize> {
    let content = ui.native(window).contentView().unwrap();
    let views = content.subviews().to_vec();
    views
        .iter()
        .map(|view| &raw const **view as usize)
        .collect()
}

fn the_controls_are_in_the_order_of_the_tree() {
    let ui = Ui::new();
    let [a, b, c, d] = ["a", "b", "c", "d"].map(|text| ui.text(WidgetKind::Button, text));
    let row = ui.node(WidgetKind::Row, &[]);
    handled(ui.app.append(row, b));
    handled(ui.app.append(row, c));
    let (window, column) = ui.window(&[a, row, d]);
    ui.settle();
    let views = |nodes: &[NodeId]| -> Vec<usize> {
        let views = nodes.iter().map(|node| ui.view(*node));
        views.map(|view| &raw const *view as usize).collect()
    };
    let before = views(&[a, b, c, d]);
    assert_eq!(subviews(&ui, window), before);
    // The controls stay the same when their nodes move.
    handled(ui.app.insert(column, d, 0));
    handled(ui.app.insert(row, c, 0));
    ui.settle();
    assert_eq!(subviews(&ui, window), views(&[d, a, c, b]));
    handled(ui.app.detach(row));
    ui.settle();
    assert_eq!(subviews(&ui, window), views(&[d, a]));
    handled(ui.app.insert(column, row, 1));
    ui.settle();
    assert_eq!(subviews(&ui, window), views(&[d, c, b, a]));
    // Also into another window.
    let (other, target) = ui.window(&[]);
    handled(ui.app.append(target, row));
    ui.settle();
    assert_eq!(subviews(&ui, window), views(&[d, a]));
    assert_eq!(subviews(&ui, other), views(&[c, b]));
    assert_eq!(views(&[a, b, c, d]), before);
}

/// What is in an invisible or disabled container is so for AppKit too.
fn a_container_hides_and_disables_what_is_in_it() {
    let ui = Ui::new();
    let button = ui.text(WidgetKind::Button, "Inside");
    let inner = ui.node(WidgetKind::Row, &[]);
    let outer = ui.node(WidgetKind::Column, &[]);
    handled(ui.app.append(inner, button));
    handled(ui.app.append(outer, inner));
    ui.window(&[outer]);
    ui.settle();
    let control = ui.view(button).downcast::<NSControl>().unwrap();
    let state = || (!control.isHidden(), control.isEnabled());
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

/// macOS tells of fonts that were installed or removed, on any thread.
fn other_fonts_are_measured_again() {
    let ui = Ui::new();
    let label = ui.text(WidgetKind::Label, "Measured twice");
    ui.window(&[label]);
    ui.settle();
    let (turns, count) = counter();
    ui.app.watch(move |_, _| {
        count();
        std::ops::ControlFlow::Continue(())
    });
    let before = ui.observe(label);
    std::thread::spawn(|| {
        let center = NSNotificationCenter::defaultCenter();
        // SAFETY: the notification has nobody that it comes from.
        unsafe { center.postNotificationName_object(NSFontSetChangedNotification, None) };
    });
    ui.wait_for("a turn", || turns.get() > 0);
    ui.settle();
    assert_eq!(ui.observe(label), before);
}
