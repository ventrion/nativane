//! The button of a Select and its menu. What it shows is read from the control itself,
//! as the tree has the value also when the control cannot show it.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use nativane_appkit::objc2_app_kit::{
    NSAccessibility, NSEvent, NSEventModifierFlags, NSMenuItem, NSPopUpButton,
};
use nativane_core::{Action, Align, EventKind, NodeId, PropertyId, Strings, WidgetKind};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{ClassType, Encoding, RefEncode, msg_send};
use objc2_foundation::NSTimer;

use crate::input::outline;
use crate::support::{Key, RETURN, Seen, Ui, handled, is_ink, is_tracking, press_in_menu};

crate::tests![
    the_button_shows_the_option_that_is_the_value,
    any_text_is_an_option,
    a_choice_that_a_handler_undoes_is_undone_in_the_button,
    a_choice_is_kept_when_the_options_change_before_it_is_handled,
    turns_run_while_the_menu_is_open_and_only_a_taken_option_counts,
    an_open_menu_closes_without_a_choice,
    the_menu_of_another_select_stays_open,
    a_select_is_as_wide_as_its_longest_option_and_keeps_its_arrow,
    a_select_fills_a_higher_frame,
    a_select_has_a_name_and_a_value_for_a_screen_reader,
    the_wheel_changes_nothing,
];

const LONG: &str = "An option that is much longer than all of the others";
const NONE: NSEventModifierFlags = NSEventModifierFlags::empty();
const DOWN: Key = Key("\u{f701}", 125);
const ESCAPE: Key = Key("\u{1b}", 53);

fn list(options: &[&str]) -> Strings {
    options.iter().copied().collect()
}

fn select(ui: &Ui, options: &[&str], value: &str) -> NodeId {
    let node = ui.node(
        WidgetKind::Select,
        &[
            (PropertyId::Options, list(options).into()),
            (PropertyId::Value, value.into()),
        ],
    );
    ui.listen(node, EventKind::Change);
    node
}

/// One in a window, and the window.
fn shown_select(ui: &Ui, options: &[&str], value: &str) -> (NodeId, NodeId) {
    let node = select(ui, options, value);
    let (window, column) = ui.window(&[node]);
    ui.set(column, PropertyId::Align, Align::Start);
    ui.settle();
    (node, window)
}

fn chosen(node: NodeId, value: &str) -> Seen {
    (node, EventKind::Change, Some(value.into()))
}

fn button(ui: &Ui, node: NodeId) -> Retained<NSPopUpButton> {
    ui.view(node).downcast().unwrap()
}

/// The text on the button, and the place of the item with the mark in the menu.
fn shown(ui: &Ui, node: NodeId) -> (String, Option<usize>) {
    let button = button(ui, node);
    let items = button.itemArray().to_vec();
    let is_marked = |item: &Retained<NSMenuItem>| item.state() == 1;
    let marked: Vec<usize> = (0..items.len())
        .filter(|&index| is_marked(&items[index]))
        .collect();
    assert!(marked.len() < 2, "{marked:?}");
    let title = button.titleOfSelectedItem();
    assert_eq!(title.is_some(), !marked.is_empty());
    assert_eq!(title.map_or(-1, |_| button.indexOfSelectedItem()), {
        marked.first().map_or(-1, |index| *index as isize)
    });
    (button.title().to_string(), marked.first().copied())
}

/// Takes an option of the menu, as a click on it does.
fn take(ui: &Ui, node: NodeId, option: isize) {
    let menu = button(ui, node).menu().unwrap();
    menu.performActionForItemAtIndex(option);
}

/// Whether something is drawn in the left half of the button.
fn has_text(ui: &Ui, node: NodeId) -> bool {
    let picture = ui.picture(node);
    let (width, height) = (picture[0].len(), picture.len());
    let ground = picture[height / 2][width / 2];
    let mut rows = picture[height / 4..height * 3 / 4].iter();
    rows.any(|row| row[8..width / 2].iter().any(|p| is_ink(*p, ground)))
}

fn the_button_shows_the_option_that_is_the_value() {
    let ui = Ui::new();
    let (node, _) = shown_select(&ui, &["A4", "Letter"], "Letter");
    ui.length(node, PropertyId::Width, 240.0);
    ui.settle();
    assert_eq!(shown(&ui, node), ("Letter".into(), Some(1)));
    assert!(has_text(&ui, node));
    // Without its option nothing is shown, and the value stays.
    ui.set(node, PropertyId::Options, list(&["A4", "Legal"]));
    ui.settle();
    assert_eq!(shown(&ui, node), (String::new(), None));
    assert!(!has_text(&ui, node));
    assert_eq!(ui.value(node, PropertyId::Value), "Letter".into());
    // It is shown again with the option, wherever that is.
    ui.set(node, PropertyId::Options, list(&["Letter", "A4", "letter"]));
    ui.settle();
    assert_eq!(shown(&ui, node), ("Letter".into(), Some(0)));
    ui.set(node, PropertyId::Value, "letter");
    ui.settle();
    assert_eq!(shown(&ui, node), ("letter".into(), Some(2)));
    // Both in one turn, in either order.
    ui.set(node, PropertyId::Options, list(&["One", "Two"]));
    ui.set(node, PropertyId::Value, "Two");
    ui.settle();
    assert_eq!(shown(&ui, node), ("Two".into(), Some(1)));
    ui.set(node, PropertyId::Value, "Red");
    ui.set(node, PropertyId::Options, list(&["Red", "Two"]));
    ui.settle();
    assert_eq!(shown(&ui, node), ("Red".into(), Some(0)));
    ui.set(node, PropertyId::Value, "");
    ui.settle();
    assert_eq!(shown(&ui, node), (String::new(), None));
    ui.set(node, PropertyId::Options, list(&[]));
    ui.settle();
    assert_eq!(shown(&ui, node), (String::new(), None));
    assert_eq!(ui.take_events(), []);
}

/// AppKit has ways to make a separator or a shortcut of a title.
fn any_text_is_an_option() {
    let ui = Ui::new();
    let options = [
        "-", "--", "&A", "(B", "A/B", "A;B", "<C", " ", "a\0b", "é", "e\u{301}",
    ];
    let (node, _) = shown_select(&ui, &options, "-");
    let items = button(&ui, node).itemArray().to_vec();
    let titles: Vec<String> = items.iter().map(|item| item.title().to_string()).collect();
    assert_eq!(titles, options);
    assert!(items.iter().all(|item| !item.isSeparatorItem()));
    for (index, option) in options.iter().enumerate().rev() {
        take(&ui, node, index as isize);
        assert_eq!(ui.events(1), [chosen(node, option)]);
        assert_eq!(shown(&ui, node).1, Some(index));
    }
}

fn a_choice_that_a_handler_undoes_is_undone_in_the_button() {
    let ui = Ui::new();
    let (node, _) = shown_select(&ui, &["A4", "Letter"], "Letter");
    let app = ui.app.clone();
    let seen = Rc::new(Cell::new(0));
    let count = Rc::clone(&seen);
    handled(ui.app.set_handler(node, EventKind::Change, move |event| {
        count.set(count.get() + 1);
        app.set(event.node, PropertyId::Value, "Letter").unwrap();
    }));
    for times in 1..3 {
        take(&ui, node, 0);
        assert_eq!(shown(&ui, node).0, "A4");
        ui.wait_for("the handler", || seen.get() == times);
        ui.settle();
        assert_eq!(shown(&ui, node), ("Letter".into(), Some(1)));
    }
    // The one that is chosen is no change.
    take(&ui, node, 1);
    ui.pass();
    assert_eq!(seen.get(), 2);
}

fn a_choice_is_kept_when_the_options_change_before_it_is_handled() {
    let ui = Ui::new();
    let (node, _) = shown_select(&ui, &["A4", "Letter"], "Letter");
    ui.set(node, PropertyId::Options, list(&["Letter", "Legal", "A4"]));
    take(&ui, node, 0);
    ui.settle();
    assert_eq!(ui.take_events(), [chosen(node, "A4")]);
    assert_eq!(shown(&ui, node), ("A4".into(), Some(2)));
    // The choice also counts without its option, which is shown when it is back.
    ui.set(node, PropertyId::Options, list(&["Letter", "A4"]));
    take(&ui, node, 1);
    ui.settle();
    assert_eq!(ui.take_events(), [chosen(node, "Legal")]);
    assert_eq!(shown(&ui, node), (String::new(), None));
    ui.set(node, PropertyId::Options, list(&["Letter", "Legal"]));
    ui.settle();
    assert_eq!(shown(&ui, node), ("Legal".into(), Some(1)));
    // A change of anything else leaves it alone.
    take(&ui, node, 0);
    ui.set(node, PropertyId::AccessibleLabel, "Paper");
    ui.length(node, PropertyId::Width, 200.0);
    ui.settle();
    assert_eq!(ui.take_events(), [chosen(node, "Letter")]);
    assert_eq!(shown(&ui, node), ("Letter".into(), Some(0)));
}

/// Opens the menu out of the loop, as a click does, and does something in its loop.
/// Then waits until the menu is closed.
#[track_caller]
fn with_open_menu(ui: &Ui, node: NodeId, work: impl FnOnce() + 'static) {
    let button = button(ui, node);
    let has_closed = Rc::new(Cell::new(false));
    let own = Rc::clone(&has_closed);
    let opener = Cell::new(Some(move || {
        // SAFETY: there is no sender.
        unsafe { button.performClick(None) };
        own.set(true);
    }));
    let start = crate::support::repeat(move || {
        if let Some(open) = opener.take() {
            open();
        }
    });
    let was_late = Rc::new(Cell::new(false));
    let (late, menu) = (Rc::clone(&was_late), self::button(ui, node).menu().unwrap());
    let (work, since) = (Cell::new(Some(work)), Cell::new(None::<Instant>));
    let worker: Retained<NSTimer> = crate::support::repeat(move || {
        if !is_tracking() {
            return;
        }
        match since.get() {
            None => {
                since.set(Some(Instant::now()));
                if let Some(work) = work.take() {
                    work();
                }
            }
            // So that the test ends without what it tests.
            Some(since) if since.elapsed() > Duration::from_secs(5) => {
                late.set(true);
                menu.cancelTracking();
            }
            _ => {}
        }
    });
    ui.wait_for("the menu closes", || has_closed.get());
    start.invalidate();
    worker.invalidate();
    assert!(!was_late.get(), "nothing has closed the menu");
}

fn turns_run_while_the_menu_is_open_and_only_a_taken_option_counts() {
    let ui = Ui::new();
    let (node, _) = shown_select(&ui, &["One", "Two", "Three"], "Two");
    // A turn runs in the loop of the menu, which the keys that follow it show.
    let app = ui.app.clone();
    with_open_menu(&ui, node, move || {
        app.set(node, PropertyId::Value, "One").unwrap();
        press_in_menu(NONE, ESCAPE);
    });
    ui.settle();
    assert_eq!(shown(&ui, node), ("One".into(), Some(0)));
    assert_eq!(ui.take_events(), []);
    for (last, events) in [(ESCAPE, vec![]), (RETURN, vec![chosen(node, "Two")])] {
        with_open_menu(&ui, node, move || {
            press_in_menu(NONE, DOWN);
            press_in_menu(NONE, last);
        });
        ui.settle();
        assert_eq!(ui.take_events(), events);
    }
    let poster = ui.app.poster();
    let button = button(&ui, node);
    let had = Rc::new(Cell::new(false));
    let own = Rc::clone(&had);
    with_open_menu(&ui, node, move || {
        poster
            .post(move |app| app.set(node, PropertyId::Value, "Three").unwrap())
            .unwrap();
        let since = Instant::now();
        let watcher: Rc<Cell<Option<Retained<NSTimer>>>> = Rc::default();
        let kept = Rc::clone(&watcher);
        watcher.set(Some(crate::support::repeat(move || {
            let is_there = button.indexOfSelectedItem() == 2;
            if (is_there || since.elapsed() > Duration::from_secs(4))
                && let Some(timer) = kept.take()
            {
                own.set(is_there && is_tracking());
                timer.invalidate();
                button.menu().unwrap().cancelTracking();
            }
        })));
    });
    assert!(had.get(), "no turn ran");
    ui.settle();
    assert_eq!(ui.take_events(), []);
}

fn an_open_menu_closes_without_a_choice() {
    let ui = Ui::new();
    let options = ["One", "Two", "Three"];
    let (node, window) = shown_select(&ui, &options, "Two");
    type Change = fn(&nativane_core::Application, NodeId, NodeId);
    let changes: [(&str, Change); 5] = [
        ("options", |app, node, _| {
            let options = list(&["Three", "Two"]);
            app.set(node, PropertyId::Options, options).unwrap();
        }),
        ("disabled", |app, node, _| {
            app.set(node, PropertyId::Enabled, false).unwrap();
        }),
        ("hidden", |app, node, _| {
            app.set(node, PropertyId::Visible, false).unwrap();
        }),
        ("window", |app, _, window| {
            app.set(window, PropertyId::Visible, false).unwrap();
        }),
        ("destroyed", |app, node, _| app.destroy(node).unwrap()),
    ];
    for (name, change) in changes {
        ui.set(node, PropertyId::Options, list(&options));
        ui.set(node, PropertyId::Enabled, true);
        ui.set(node, PropertyId::Visible, true);
        ui.set(window, PropertyId::Visible, true);
        ui.settle();
        let poster = ui.app.poster();
        with_open_menu(&ui, node, move || {
            poster.post(move |app| change(app, node, window)).unwrap();
        });
        ui.settle();
        assert_eq!(ui.take_events(), [], "{name}");
        if name != "destroyed" {
            assert_eq!(shown(&ui, node).0, "Two", "{name}");
        }
    }
}

fn the_menu_of_another_select_stays_open() {
    let ui = Ui::new();
    let [open, other] = [(); 2].map(|()| select(&ui, &["One", "Two"], "Two"));
    ui.window(&[open, other]);
    ui.settle();
    let poster = ui.app.poster();
    let changed = button(&ui, other);
    let menu = button(&ui, open).menu().unwrap();
    let was_open = Rc::new(Cell::new(false));
    let own = Rc::clone(&was_open);
    with_open_menu(&ui, open, move || {
        poster
            .post(move |app| {
                app.set(other, PropertyId::Options, list(&["Three"]))
                    .unwrap();
                app.set(other, PropertyId::Value, "Three").unwrap();
            })
            .unwrap();
        let passes = Cell::new(0);
        let watcher: Rc<Cell<Option<Retained<NSTimer>>>> = Rc::default();
        let kept = Rc::clone(&watcher);
        watcher.set(Some(crate::support::repeat(move || {
            // Some time after the turn, in the same loop.
            if changed.title().to_string() == "Three" {
                passes.set(passes.get() + 1);
            }
            if passes.get() > 10
                && let Some(timer) = kept.take()
            {
                own.set(is_tracking());
                timer.invalidate();
                menu.cancelTracking();
            }
        })));
    });
    assert!(was_open.get());
    assert_eq!(ui.take_events(), []);
}

fn a_select_is_as_wide_as_its_longest_option_and_keeps_its_arrow() {
    let ui = Ui::new();
    let [longest, short, none, wide, narrow] =
        [LONG, "A4", "", LONG, LONG].map(|value| select(&ui, &["A4", LONG, "Legal"], value));
    ui.length(wide, PropertyId::Width, 500.0);
    ui.length(narrow, PropertyId::Width, 90.0);
    let (_, column) = ui.window(&[longest, short, none, wide, narrow]);
    ui.set(column, PropertyId::Align, Align::Start);
    ui.settle();
    let width = |node| ui.observe(node).frame.width;
    assert_eq!(width(longest), width(short));
    assert_eq!(width(longest), width(none));
    assert!(width(longest) > 250.0 && width(longest) < 450.0);
    assert_eq!(width(narrow), 90.0);
    assert!(ui.observe(narrow).content_size.width > 250.0);
    // The whole text is there: in the middle, the one with the natural width shows what
    // a wider one does. And the arrow is at the right end of each.
    let [natural, wide, narrow] = [longest, wide, narrow].map(|node| ui.picture(node));
    let scale = natural[0].len() as f64 / width(longest);
    let part = |picture: &[Vec<[u8; 3]>], from: usize, to: usize| -> Vec<_> {
        let rows = picture.iter();
        rows.map(|row| row[from..to].to_vec()).collect()
    };
    let end = (28.0 * scale) as usize;
    let ink = |picture: &[Vec<[u8; 3]>], from: usize, to: usize| {
        let ground = picture[picture.len() / 2][from];
        let part = part(picture, from, to);
        let pixels = part.iter().skip(part.len() / 4).take(part.len() / 2);
        pixels.flatten().filter(|p| is_ink(**p, ground)).count()
    };
    let text_end = natural[0].len() - end;
    let from = (6.0 * scale) as usize;
    let (whole, more) = (ink(&natural, from, text_end), ink(&wide, from, text_end));
    assert!(
        whole > 0 && whole.abs_diff(more) <= more / 50,
        "{whole} {more}"
    );
    let arrow = |picture: &[Vec<[u8; 3]>]| {
        let width = picture[0].len();
        ink(
            picture,
            width - (20.0 * scale) as usize,
            width - (6.0 * scale) as usize,
        )
    };
    let arrows = [&natural, &wide, &narrow].map(|picture| arrow(picture));
    assert!(arrows[0] > 0 && arrows[0] == arrows[1], "{arrows:?}");
    assert!(arrows[2] > 0, "{arrows:?}");
}

/// Like a Button, which has a look for that too.
fn a_select_fills_a_higher_frame() {
    let ui = Ui::new();
    let (node, _) = shown_select(&ui, &["A4", "Letter"], "A4");
    ui.length(node, PropertyId::Width, 160.0);
    let natural = ui.observe(node).frame.height;
    ui.length(node, PropertyId::Height, 60.0);
    ui.settle();
    assert_eq!(ui.observe(node).frame.height, 60.0);
    assert_eq!(ui.observe(node).content_size.height, natural);
    assert_eq!(shown(&ui, node).0, "A4");
    // The button is there from the top to the bottom, and not in the middle only.
    let picture = ui.picture(node);
    let (width, height) = (picture[0].len(), picture.len());
    let [top, middle, bottom] =
        [height / 10, height / 2, height - height / 10].map(|row| picture[row][width / 2]);
    assert_eq!((top, bottom), (middle, middle));
}

fn a_select_has_a_name_and_a_value_for_a_screen_reader() {
    let ui = Ui::new();
    let node = select(&ui, &["A4", "Letter"], "Letter");
    let beside = ui.text(WidgetKind::Button, "Print");
    let (window, _) = ui.window(&[node, beside]);
    ui.set(node, PropertyId::AccessibleLabel, "Paper");
    ui.set(node, PropertyId::AccessibleDescription, "Of the printer");
    ui.settle();
    let cell = button(&ui, node).cell().unwrap();
    let texts = || {
        let value = cell.accessibilityValue();
        let value = value.and_then(|value| value.downcast::<objc2_foundation::NSString>().ok());
        [cell.accessibilityLabel(), value, cell.accessibilityHelp()]
            .map(|text| text.map(|text| text.to_string()).unwrap_or_default())
    };
    assert_eq!(texts(), ["Paper", "Letter", "Of the printer"]);
    let content = ui.native(window).contentView().unwrap();
    assert_eq!(outline(&content), "(Paper Print)");
    ui.app
        .perform(node, &Action::SetValue("A4".into()))
        .unwrap();
    assert_eq!(ui.events(1), [chosen(node, "A4")]);
    assert_eq!(texts()[1], "A4");
    ui.app
        .perform(node, &Action::SetValue("A4".into()))
        .unwrap();
    ui.pass();
    assert_eq!(ui.take_events(), []);
    // For Tab the setting "Keyboard navigation" decides, as for a Button.
    let [own, other] = [node, beside].map(|node| ui.view(node).canBecomeKeyView());
    assert_eq!(own, other);
    handled(ui.app.focus(node));
    ui.settle();
    assert!(ui.is_focused(node));
}

#[repr(C)]
struct CGEvent {
    _private: [u8; 0],
}

// SAFETY: that is how the methods of AppKit have it.
unsafe impl RefEncode for CGEvent {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("__CGEvent", &[]));
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventCreateScrollWheelEvent2(
        source: *const AnyObject,
        units: u32,
        wheels: u32,
        one: i32,
        two: i32,
        three: i32,
    ) -> *mut AnyObject;
}

fn the_wheel_changes_nothing() {
    let ui = Ui::new();
    let (node, _) = shown_select(&ui, &["One", "Two", "Three"], "Two");
    for lines in [-3, 3] {
        // SAFETY: a new event that nobody posts, and that `NSEvent` holds.
        let event: Option<Retained<NSEvent>> = unsafe {
            let event = CGEventCreateScrollWheelEvent2(std::ptr::null(), 1, 1, lines, 0, 0);
            let event = Retained::from_raw(event).unwrap();
            let place = Retained::as_ptr(&event).cast::<CGEvent>();
            msg_send![NSEvent::class(), eventWithCGEvent: place]
        };
        button(&ui, node).scrollWheel(&event.unwrap());
        ui.pass();
        assert_eq!(shown(&ui, node), ("Two".into(), Some(1)));
    }
    assert_eq!(ui.take_events(), []);
}
