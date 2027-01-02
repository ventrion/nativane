//! Keyboard and mouse, and what a screen reader is told.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use nativane_appkit::objc2_app_kit::{
    NSAccessibility, NSAccessibilityButtonRole, NSAccessibilityRoleDescription,
    NSAccessibilityStaticTextRole, NSAccessibilityUnignoredDescendant, NSCell,
    NSEventModifierFlags, NSEventType, NSMenu, NSScrollView,
};
use nativane_core::{Action, Application, EventKind, NodeId, PropertyId, TextStyle, WidgetKind};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadOnly, msg_send};
use objc2_foundation::{NSArray, NSNumber, NSPoint, NSString, NSTimer};

use crate::support::{
    BACK_TAB, Key, RETURN, SPACE, TAB, Ui, handled, is_tracking, main_thread, platform,
    press_in_menu,
};

crate::tests![
    keys_do_what_macos_has_them_do,
    a_control_that_goes_leaves_the_focus_to_nobody,
    a_node_that_moves_keeps_the_focus,
    every_window_remembers_its_focus,
    every_fast_click_counts,
    what_sticks_out_of_its_container_can_be_clicked,
    turns_run_while_the_mouse_is_held_on_a_button,
    a_button_can_go_while_the_mouse_is_held_on_it,
    turns_run_while_a_menu_is_open,
    quit_closes_an_open_menu,
    a_panic_closes_an_open_menu,
    a_run_in_the_loop_of_a_menu_ends,
    actions_leave_the_focus_where_it_is,
    text_fields_get_the_focus_first_and_tab_goes_between_them,
    voice_over_has_the_names,
    a_heading_has_the_font_and_the_role_of_one_also_when_its_style_changes,
    a_column_or_row_with_a_name_is_a_group,
    a_group_follows_its_label_and_says_what_it_is,
    a_label_names_the_control_beside_it,
];

const NONE: NSEventModifierFlags = NSEventModifierFlags::empty();

/// With the setting "Keyboard navigation" Tab reaches the buttons, and without it
/// does not. The test looks at the setting, and the CI runs it with both.
fn keys_do_what_macos_has_them_do() {
    let ui = Ui::new();
    let buttons = ["One", "Two", "Three", "Four"].map(|text| ui.text(WidgetKind::Button, text));
    let [one, two, three, four] = buttons;
    ui.set(three, PropertyId::Enabled, false);
    let label = ui.text(WidgetKind::Label, "Not in the way");
    // The order is that of the tree, not that of creation.
    let (window, _) = ui.window(&[two, label, three, one, four]);
    let clicks = ui.clicks(&buttons);
    ui.settle();
    let focused = || buttons.map(|button| ui.is_focused(button));
    let has_navigation = platform().isFullKeyboardAccessEnabled();
    println!("keyboard navigation: {has_navigation}");
    // AppKit gives a window its first focus.
    assert_eq!(focused(), [false, has_navigation, false, false]);
    let steps: [(NSEventModifierFlags, Key, NodeId); 6] = [
        (NONE, TAB, one),
        (NONE, TAB, four),
        (NONE, TAB, two),
        (NONE, TAB, one),
        (NSEventModifierFlags::Shift, BACK_TAB, two),
        (NSEventModifierFlags::Shift, BACK_TAB, four),
    ];
    for (index, (held, key, target)) in steps.into_iter().enumerate() {
        ui.press(window, held, key);
        let expected = buttons.map(|button| has_navigation && button == target);
        assert_eq!(focused(), expected, "step {index}");
    }
    // `focus` works in any case, and what the user presses then arrives.
    handled(ui.app.focus(one));
    ui.settle();
    assert_eq!(focused(), [true, false, false, false]);
    ui.press(window, NONE, SPACE);
    ui.wait_for("a click with Space", || clicks.count() >= 1);
    // Return does the same, unlike elsewhere on macOS.
    ui.press(window, NONE, RETURN);
    ui.wait_for("one more with Return", || clicks.count() >= 2);
    ui.settle();
    assert!(clicks.are(&[0, 0]));

    // Tab goes on from where one that is gone was, and then around.
    handled(ui.app.destroy(one));
    ui.settle();
    let rest = || [two, three, four].map(|button| ui.is_focused(button));
    assert_eq!(rest(), [false; 3]);
    for target in [four, two, four] {
        ui.press(window, NONE, TAB);
        let expected = [two, three, four].map(|button| has_navigation && button == target);
        assert_eq!(rest(), expected);
    }
}

fn a_control_that_goes_leaves_the_focus_to_nobody() {
    let ui = Ui::new();
    let row = ui.node(WidgetKind::Row, &[]);
    let buttons = ["One", "Two", "Three"].map(|text| ui.text(WidgetKind::Button, text));
    let [one, two, three] = buttons;
    handled(ui.app.append(row, two));
    let (_, column) = ui.window(&[one, row, three]);
    let changes: [(&str, &dyn Fn(bool)); 5] = [
        ("hidden", &|on| ui.set(two, PropertyId::Visible, !on)),
        ("disabled", &|on| ui.set(two, PropertyId::Enabled, !on)),
        ("hidden with its row", &|on| {
            ui.set(row, PropertyId::Visible, !on)
        }),
        ("disabled with its row", &|on| {
            ui.set(row, PropertyId::Enabled, !on)
        }),
        ("detached with its row", &|on| {
            handled(match on {
                true => ui.app.detach(row),
                false => ui.app.insert(column, row, 1),
            });
        }),
    ];
    for (what, change) in changes {
        handled(ui.app.focus(two));
        ui.settle();
        assert!(ui.is_focused(two), "{what}");
        for is_away in [true, false] {
            change(is_away);
            ui.settle();
            let focused = buttons.map(|button| ui.is_focused(button));
            assert_eq!(focused, [false; 3], "{what}: {is_away}");
        }
    }
    handled(ui.app.focus(two));
    ui.settle();
    handled(ui.app.destroy(two));
    ui.settle();
    assert!(!ui.is_focused(one) && !ui.is_focused(three));
}

fn a_node_that_moves_keeps_the_focus() {
    let ui = Ui::new();
    let [one, two, three] = ["One", "Two", "Three"].map(|text| ui.text(WidgetKind::Button, text));
    let row = ui.node(WidgetKind::Row, &[]);
    let (_, column) = ui.window(&[one, two, three, row]);
    handled(ui.app.focus(two));
    ui.settle();
    handled(ui.app.insert(column, two, 0));
    ui.settle();
    assert!(ui.is_focused(two), "moved in its container");
    handled(ui.app.append(row, two));
    ui.settle();
    assert!(ui.is_focused(two), "moved into another container");
}

fn every_window_remembers_its_focus() {
    let ui = Ui::new();
    let [one, two, other] = ["One", "Two", "Other"].map(|text| ui.text(WidgetKind::Button, text));
    let (first, _) = ui.window(&[one, two]);
    ui.window(&[other]);
    handled(ui.app.focus(two));
    ui.settle();
    handled(ui.app.focus(other));
    ui.settle();
    assert!(ui.is_focused(two) && ui.is_focused(other));
    ui.set(first, PropertyId::Visible, false);
    ui.settle();
    ui.set(first, PropertyId::Visible, true);
    ui.settle();
    assert!(ui.is_focused(two) && !ui.is_focused(one));
}

fn every_fast_click_counts() {
    let ui = Ui::new();
    let button = ui.text(WidgetKind::Button, "Increment");
    let (window, _) = ui.window(&[button]);
    let clicks = ui.clicks(&[button]);
    ui.settle();
    ui.wait_for_mouse(window);
    for _ in 0..5 {
        ui.mouse(window, NSEventType::LeftMouseDown, ui.middle(button));
        ui.mouse(window, NSEventType::LeftMouseUp, ui.middle(button));
    }
    ui.wait_for("five clicks", || clicks.count() >= 5);
    ui.settle();
    assert_eq!(clicks.count(), 5);
}

/// AppKit asks a view for what is under the mouse only within its bounds, so views
/// for the containers would swallow this click.
fn what_sticks_out_of_its_container_can_be_clicked() {
    let ui = Ui::new();
    let button = ui.text(WidgetKind::Button, "Outside of the row");
    let spacer = ui.node(WidgetKind::Column, &[]);
    ui.length(spacer, PropertyId::Width, 60.0);
    ui.set(spacer, PropertyId::Shrink, 0.0);
    let row = ui.node(WidgetKind::Row, &[]);
    ui.length(row, PropertyId::Width, 40.0);
    ui.length(row, PropertyId::Height, 10.0);
    handled(ui.app.append(row, spacer));
    handled(ui.app.append(row, button));
    let (window, _) = ui.window(&[row]);
    ui.length(window, PropertyId::Width, 300.0);
    ui.length(window, PropertyId::Height, 100.0);
    let clicks = ui.clicks(&[button]);
    ui.settle();
    assert!(ui.observe(button).frame.x >= ui.observe(row).frame.width);
    ui.wait_for_mouse(window);
    ui.mouse(window, NSEventType::LeftMouseDown, ui.middle(button));
    ui.mouse(window, NSEventType::LeftMouseUp, ui.middle(button));
    ui.wait_for("the click", || clicks.count() == 1);
}

/// Posts work, and returns whether it has run while AppKit followed the mouse.
pub(crate) fn tracked_work(
    ui: &Ui,
    work: impl FnOnce(&nativane_core::Application) + Send + 'static,
) {
    let post = move |app: &nativane_core::Application| {
        assert!(is_tracking(), "the turn has waited for the user");
        work(app);
    };
    ui.app.poster().post(post).unwrap();
}

fn turns_run_while_the_mouse_is_held_on_a_button() {
    let ui = Ui::new();
    let label = ui.text(WidgetKind::Label, "0");
    let button = ui.text(WidgetKind::Button, "Held");
    let (window, _) = ui.window(&[label, button]);
    let clicks = ui.clicks(&[button]);
    ui.settle();
    ui.wait_for_mouse(window);
    ui.mouse(window, NSEventType::LeftMouseDown, ui.middle(button));
    let mut step = 0;
    let text = |app: &nativane_core::Application| app.property(label, PropertyId::Text).unwrap();
    ui.wait_for("the click", || {
        if step == 0 && is_tracking() {
            step = 1;
            tracked_work(&ui, move |app| {
                handled(app.set(label, PropertyId::Text, "A longer text"));
            });
        } else if step == 1 && text(&ui.app) == "A longer text".into() {
            step = 2;
            assert!(is_tracking() && clicks.count() == 0);
            ui.mouse(window, NSEventType::LeftMouseUp, ui.middle(button));
        }
        clicks.count() == 1
    });
    assert_eq!(step, 2);
}

fn a_button_can_go_while_the_mouse_is_held_on_it() {
    let ui = Ui::new();
    let button = ui.text(WidgetKind::Button, "Gone soon");
    let label = ui.text(WidgetKind::Label, "Stays");
    let (window, _) = ui.window(&[button, label]);
    ui.settle();
    ui.wait_for_mouse(window);
    let place = ui.middle(button);
    ui.mouse(window, NSEventType::LeftMouseDown, place);
    let mut step = 0;
    ui.wait_for("the end", || {
        if step == 0 && is_tracking() {
            step = 1;
            tracked_work(&ui, move |app| handled(app.destroy(button)));
        } else if step == 1 && ui.app.kind(button).is_err() && ui.appkit.view(button).is_none() {
            step = 2;
            ui.mouse(window, NSEventType::LeftMouseUp, place);
        }
        step == 2 && !is_tracking()
    });
    ui.settle();
    assert_eq!(ui.observe(label).frame.y, 0.0);
}

/// A menu that a timer opens on a window, out of the loop, as a click would. Returns
/// the menu, whether it was closed again, and the timer.
fn open_a_menu(ui: &Ui, window: NodeId) -> (Retained<NSMenu>, Rc<Cell<bool>>, Retained<NSTimer>) {
    let title = NSString::from_str("Menu");
    let menu = NSMenu::initWithTitle(NSMenu::alloc(main_thread()), &title);
    // SAFETY: an item without an action.
    unsafe { menu.addItemWithTitle_action_keyEquivalent(&title, None, &NSString::new()) };
    let has_run = Rc::new(Cell::new(false));
    let (own, open, content) = (
        Rc::clone(&has_run),
        menu.clone(),
        ui.native(window).contentView().unwrap(),
    );
    let opener = Cell::new(Some(move || {
        open.popUpMenuPositioningItem_atLocation_inView(None, NSPoint::ZERO, Some(&content));
        own.set(true);
    }));
    let timer = crate::support::repeat(move || {
        if let Some(open) = opener.take() {
            open();
        }
    });
    (menu, has_run, timer)
}

fn turns_run_while_a_menu_is_open() {
    let ui = Ui::new();
    let label = ui.text(WidgetKind::Label, "Below the menu");
    let (window, _) = ui.window(&[label]);
    ui.settle();
    let (menu, has_run, timer) = open_a_menu(&ui, window);
    let mut is_asked = false;
    ui.wait_for("the menu closes", || {
        if !is_asked && is_tracking() {
            is_asked = true;
            tracked_work(&ui, move |app| {
                handled(app.set(label, PropertyId::Text, "Changed"));
            });
        } else if ui.app.property(label, PropertyId::Text) == Ok("Changed".into()) {
            menu.cancelTracking();
        }
        has_run.get()
    });
    timer.invalidate();
    assert!(is_asked);
}

/// The loop of the menu would go on until the user closes it, and `run` with it.
fn quit_closes_an_open_menu() {
    let ui = Ui::new();
    let (window, _) = ui.window(&[]);
    ui.settle();
    let (menu, has_run, timer) = open_a_menu(&ui, window);
    let (app, asked) = (ui.app.poster(), Cell::new(None));
    let was_late = Rc::new(Cell::new(false));
    let own = Rc::clone(&was_late);
    let quitter = crate::support::repeat(move || match asked.get() {
        None if is_tracking() => {
            asked.set(Some(Instant::now()));
            app.quit().unwrap();
        }
        // So that the test ends without what it tests.
        Some(since) if since.elapsed() > Duration::from_secs(5) => {
            own.set(true);
            menu.cancelTracking();
        }
        _ => {}
    });
    crate::support::run_application(&ui.app, &ui.appkit).unwrap();
    quitter.invalidate();
    timer.invalidate();
    assert!(has_run.get() && !was_late.get());
}

/// As with quit: `run` has to end with the panic without the user.
fn a_panic_closes_an_open_menu() {
    let ui = Ui::new();
    let button = ui.text(WidgetKind::Button, "Panics");
    let (window, _) = ui.window(&[button]);
    handled(
        ui.app
            .set_handler(button, EventKind::Click, |_| panic!("on purpose")),
    );
    ui.settle();
    let (menu, has_run, timer) = open_a_menu(&ui, window);
    let (poster, asked) = (ui.app.poster(), Cell::new(None));
    let was_late = Rc::new(Cell::new(false));
    let own = Rc::clone(&was_late);
    let clicker = crate::support::repeat(move || match asked.get() {
        None if is_tracking() => {
            asked.set(Some(Instant::now()));
            let click = move |app: &Application| app.perform(button, &Action::Click).unwrap();
            poster.post(click).unwrap();
        }
        // So that the test ends without what it tests.
        Some(since) if since.elapsed() > Duration::from_secs(5) && !own.get() => {
            own.set(true);
            menu.cancelTracking();
            // A loop that was stopped looks after the next event.
            press_in_menu(NONE, SPACE);
        }
        _ => {}
    });
    let run = || crate::support::run_application(&ui.app, &ui.appkit);
    let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).unwrap_err();
    clicker.invalidate();
    timer.invalidate();
    assert_eq!(panic.downcast_ref::<&str>(), Some(&"on purpose"));
    assert!(has_run.get() && !was_late.get());
}

/// From a timer or a dispatch block, which the loop of a menu calls too. That menu is
/// below the loop of `run`, so it cannot close before `run` has returned.
fn a_run_in_the_loop_of_a_menu_ends() {
    let ui = Ui::new();
    let (window, _) = ui.window(&[]);
    ui.settle();
    let (menu, has_run, timer) = open_a_menu(&ui, window);
    let asked = Rc::new(Cell::new(None));
    let has_ended = Rc::new(Cell::new(false));
    let (own_asked, own_ended) = (Rc::clone(&asked), Rc::clone(&has_ended));
    let runner = crate::support::repeat(move || {
        if own_asked.get().is_none() && is_tracking() {
            own_asked.set(Some(Instant::now()));
            let (app, appkit) = nativane_appkit::application().unwrap();
            app.create(WidgetKind::Window).unwrap();
            app.poster().post(|app| app.quit()).unwrap();
            crate::support::run_application(&app, &appkit).unwrap();
            own_ended.set(true);
            menu.cancelTracking();
        }
    });
    // A test that hangs would say nothing, and nothing else ends these loops.
    let watcher = crate::support::repeat(move || {
        if asked
            .get()
            .is_some_and(|since| since.elapsed() > Duration::from_secs(5))
        {
            eprintln!("the loops in that of the menu do not end");
            std::process::exit(1);
        }
    });
    ui.wait_for("the menu closes", || has_run.get());
    runner.invalidate();
    watcher.invalidate();
    timer.invalidate();
    assert!(has_ended.get());
}

/// Tab goes to text fields on every Mac, and AppKit gives a new window its first focus.
fn text_fields_get_the_focus_first_and_tab_goes_between_them() {
    let ui = Ui::new();
    let button = ui.text(WidgetKind::Button, "Before");
    let checkbox = ui.text(WidgetKind::Checkbox, "Between");
    let [one, two, off] = [(); 3].map(|()| ui.node(WidgetKind::TextInput, &[]));
    ui.set(off, PropertyId::Enabled, false);
    let (window, column) = ui.window(&[button, one, checkbox, off, two]);
    ui.settle();
    let all = [button, one, checkbox, off, two];
    let reached: Vec<NodeId> = match platform().isFullKeyboardAccessEnabled() {
        true => vec![button, one, checkbox, two],
        false => vec![one, two],
    };
    let focused = || all.into_iter().filter(|node| ui.is_focused(*node));
    let is_at = |node: NodeId| focused().eq([node]);
    assert!(is_at(reached[0]));
    let count = reached.len();
    for step in 1..=count {
        ui.press(window, NONE, TAB);
        assert!(is_at(reached[step % count]), "step {step}");
    }
    for step in (0..count).rev() {
        ui.press(window, NSEventModifierFlags::Shift, BACK_TAB);
        assert!(is_at(reached[step]), "step {step} back");
    }
    // The order is that of the tree, also after a change, and one that is new is in it.
    handled(ui.app.insert(column, two, 0));
    let new = ui.node(WidgetKind::TextInput, &[]);
    handled(ui.app.insert(column, new, 1));
    handled(ui.app.focus(two));
    ui.settle();
    assert!(is_at(two));
    ui.press(window, NONE, TAB);
    assert!(ui.is_focused(new));
}

/// The inspection does not need the window to be in front.
fn actions_leave_the_focus_where_it_is() {
    let ui = Ui::new();
    let buttons = ["One", "Two"].map(|text| ui.text(WidgetKind::Button, text));
    ui.window(&buttons);
    let clicks = ui.clicks(&buttons);
    ui.settle();
    ui.app.perform(buttons[0], &Action::Focus).unwrap();
    ui.settle();
    assert!(ui.is_focused(buttons[0]));
    for _ in 0..3 {
        ui.app.perform(buttons[1], &Action::Click).unwrap();
        ui.settle();
    }
    assert!(clicks.are(&[1, 1, 1]));
    assert!(ui.is_focused(buttons[0]) && !ui.is_focused(buttons[1]));
    assert!(!platform().isActive(), "the test has come to the front");
}

fn voice_over_has_the_names() {
    let ui = Ui::new();
    let label = ui.text(WidgetKind::Label, "Plain & simple");
    let button = ui.text(WidgetKind::Button, "Save & close");
    let named = ui.text(WidgetKind::Button, "X");
    ui.set(named, PropertyId::AccessibleLabel, "Remove");
    ui.set(named, PropertyId::AccessibleDescription, "Cannot be undone");
    let (window, _) = ui.window(&[label, button, named]);
    ui.set(window, PropertyId::Title, "The title");
    ui.settle();
    let text =
        |text: Option<Retained<NSString>>| text.map(|text| text.to_string()).unwrap_or_default();
    // AppKit gives a screen reader the cell of these controls.
    let seen = |node: NodeId| {
        let view = ui.view(node);
        // SAFETY: a view takes part in the accessibility.
        let element = unsafe { NSAccessibilityUnignoredDescendant(&view) }.unwrap();
        element.downcast::<NSCell>().unwrap()
    };
    let elements = [label, button, named].map(seen);
    assert_eq!(text(elements[2].accessibilityLabel()), "Remove");
    assert_eq!(text(elements[2].accessibilityHelp()), "Cannot be undone");
    ui.set(named, PropertyId::AccessibleLabel, "");
    ui.set(named, PropertyId::AccessibleDescription, "");
    ui.settle();
    let after = seen(named);
    // SAFETY: constants of the system.
    let (text_role, button_role) =
        unsafe { (NSAccessibilityStaticTextRole, NSAccessibilityButtonRole) };
    let roles = elements
        .each_ref()
        .map(|element| element.accessibilityRole());
    assert_eq!(roles[0].as_deref(), Some(text_role));
    assert_eq!(roles[1].as_deref(), Some(button_role));
    assert_eq!(text(elements[1].accessibilityTitle()), "Save & close");
    assert_eq!(text(after.accessibilityTitle()), "X");
    assert_ne!(text(after.accessibilityLabel()), "Remove");
    assert_eq!(text(ui.native(window).accessibilityTitle()), "The title");
}

/// The role, the value and the name of the text of a Label, as a screen reader gets them.
fn heard(ui: &Ui, node: NodeId) -> (String, String, String) {
    let view = ui.view(node);
    // SAFETY: a view takes part in the accessibility.
    let element = unsafe { NSAccessibilityUnignoredDescendant(&view) }.unwrap();
    let cell = element.downcast::<NSCell>().unwrap();
    let role = cell.accessibilityRole().unwrap().to_string();
    let value = cell.accessibilityValue().unwrap();
    let value = match value.downcast_ref::<NSNumber>() {
        Some(number) => number.to_string(),
        None => value.downcast::<NSString>().unwrap().to_string(),
    };
    let name = cell.accessibilityLabel().map(|name| name.to_string());
    (role, value, name.unwrap_or_default())
}

fn a_heading_has_the_font_and_the_role_of_one_also_when_its_style_changes() {
    let ui = Ui::new();
    let styles = [TextStyle::Body, TextStyle::Heading, TextStyle::Title];
    let labels = styles.map(|style| {
        let label = ui.text(WidgetKind::Label, "Sound and picture");
        ui.set(label, PropertyId::Style, style);
        label
    });
    let (window, _) = ui.window(&labels);
    ui.settle();
    let size = |node| {
        let frame = ui.observe(node).frame;
        (frame.width, frame.height)
    };
    let own = |role: &str, value: &str, name: &str| (role.into(), value.into(), name.into());
    let text = "Sound and picture";
    let sizes = labels.map(size);
    assert!(sizes[1].0 > sizes[0].0, "{sizes:?}");
    assert!(sizes[2].0 > sizes[1].0 * 1.1, "{sizes:?}");
    assert!(sizes[2].1 > sizes[1].1 * 1.1, "{sizes:?}");
    assert_eq!(heard(&ui, labels[0]), own("AXStaticText", text, ""));
    assert_eq!(heard(&ui, labels[1]), own("AXHeading", "2", text));
    assert_eq!(heard(&ui, labels[2]), own("AXHeading", "1", text));
    // What VoiceOver calls it, also where AppKit has no constant for the role yet. One that
    // it does not know is called by its own name.
    let said = NSAccessibilityRoleDescription(&NSString::from_str("AXHeading"), None);
    assert_ne!(said.unwrap().to_string(), "AXHeading");
    // All of it is drawn in the size that it was measured with.
    for label in labels {
        let picture = ui.picture(label);
        let background = picture[0][picture[0].len() - 1];
        let has_ink = |column: &usize| picture.iter().any(|row| row[*column] != background);
        let last = (0..picture[0].len()).rfind(has_ink).unwrap();
        assert!(
            last + 8 > picture[0].len(),
            "{last} of {}",
            picture[0].len()
        );
    }

    for (place, label) in labels.iter().enumerate() {
        ui.set(*label, PropertyId::Style, styles[(place + 1) % 3]);
    }
    ui.settle();
    assert_eq!(labels.map(size), [sizes[1], sizes[2], sizes[0]]);
    ui.set(labels[0], PropertyId::Text, "Video");
    ui.set(labels[1], PropertyId::AccessibleLabel, "Everything");
    ui.set(labels[2], PropertyId::Text, "Volume");
    ui.set(window, PropertyId::Title, "Headings");
    ui.settle();
    assert_eq!(heard(&ui, labels[0]), own("AXHeading", "2", "Video"));
    assert_eq!(heard(&ui, labels[1]), own("AXHeading", "1", "Everything"));
    assert_eq!(heard(&ui, labels[2]), own("AXStaticText", "Volume", ""));
}

/// What a screen reader finds in an object, with what is in that: the name of a group or
/// the title of a control.
pub(crate) fn outline(object: &AnyObject) -> String {
    // SAFETY: every object of AppKit that is told of takes part in the accessibility.
    let (label, title, children) = unsafe {
        let label: Option<Retained<NSString>> = msg_send![object, accessibilityLabel];
        let title: Option<Retained<NSString>> = msg_send![object, accessibilityTitle];
        let children: Option<Retained<NSArray>> = msg_send![object, accessibilityChildren];
        (label, title, children)
    };
    let mut names = [title, label]
        .into_iter()
        .flatten()
        .map(|name| name.to_string());
    let name = names.find(|name| !name.is_empty());
    let inside = children.map_or_else(Vec::new, |children| {
        let all = (0..children.count()).map(|index| children.objectAtIndex(index));
        all.map(|one| outline(&one)).collect()
    });
    let name = name.unwrap_or_default();
    match inside.is_empty() {
        true => name,
        false => format!("{name}({})", inside.join(" ")),
    }
}

fn a_column_or_row_with_a_name_is_a_group() {
    let ui = Ui::new();
    let [one, two, three, four] =
        ["one", "two", "three", "four"].map(|text| ui.text(WidgetKind::Button, text));
    let [outer, plain] = [(); 2].map(|()| ui.node(WidgetKind::Column, &[]));
    let inner = ui.node(WidgetKind::Grid, &[]);
    for (parent, child) in [
        (outer, one),
        (outer, plain),
        (plain, inner),
        (inner, two),
        (plain, three),
    ] {
        handled(ui.app.append(parent, child));
    }
    let (window, column) = ui.window(&[outer, four]);
    ui.settle();
    let content = ui.native(window).contentView().unwrap();
    let seen = || outline(&content);
    assert_eq!(seen(), "(one two three four)");
    ui.set(outer, PropertyId::AccessibleLabel, "Outer");
    ui.set(inner, PropertyId::AccessibleLabel, "Inner");
    ui.settle();
    assert_eq!(seen(), "(Outer(one Inner(two) three) four)");
    // The way back, which a screen reader goes from the focus.
    let around = |node: NodeId| {
        let mut names = Vec::new();
        // SAFETY: as above.
        let mut object = unsafe { NSAccessibilityUnignoredDescendant(&ui.view(node)) };
        while let Some(current) = object {
            // SAFETY: as above.
            let (next, label): (Option<Retained<AnyObject>>, Option<Retained<NSString>>) = unsafe {
                (
                    msg_send![&*current, accessibilityParent],
                    msg_send![&*current, accessibilityLabel],
                )
            };
            names.extend(label.map(|label| label.to_string()));
            object = next;
        }
        names.retain(|name| !name.is_empty());
        // Without its own, which not every control has, and that of the application.
        names.pop();
        names.retain(|name| !["one", "two", "three", "four"].contains(&name.as_str()));
        names
    };
    assert_eq!(around(two), ["Inner", "Outer"]);
    assert_eq!(around(three), ["Outer"]);
    assert_eq!(around(four), Vec::<String>::new());
    ui.set(inner, PropertyId::Visible, false);
    handled(ui.app.insert(column, three, 0));
    ui.settle();
    assert_eq!(seen(), "(three Outer(one) four)");
    assert_eq!(around(three), Vec::<String>::new());
    for group in [outer, inner] {
        ui.set(group, PropertyId::AccessibleLabel, "");
    }
    ui.settle();
    assert_eq!(seen(), "(three one four)");
    assert_eq!(around(one), Vec::<String>::new());
}

fn a_group_follows_its_label_and_says_what_it_is() {
    let ui = Ui::new();
    let [one, two] = ["one", "two"].map(|text| ui.text(WidgetKind::Button, text));
    let title = ui.text(WidgetKind::Label, "Title");
    let group = ui.node(WidgetKind::Row, &[]);
    handled(ui.app.append(group, one));
    let (window, column) = ui.window(&[group, two]);
    // It names the group also where it is in no window.
    ui.set(title, PropertyId::Names, group);
    ui.settle();
    let content = ui.native(window).contentView().unwrap();
    let seen = || outline(&content);
    assert_eq!(seen(), "(Title(one) two)");
    // The first thing around a control that is called so.
    let around = |node: NodeId, name: &str| -> Retained<AnyObject> {
        // SAFETY: a view takes part in the accessibility, and so does what is around it.
        unsafe {
            let mut object = NSAccessibilityUnignoredDescendant(&ui.view(node)).unwrap();
            loop {
                object = msg_send![&*object, accessibilityParent];
                let label: Option<Retained<NSString>> = msg_send![&*object, accessibilityLabel];
                if label.is_some_and(|label| label.to_string() == name) {
                    return object;
                }
            }
        }
    };
    let held = around(one, "Title");
    let said = || -> [String; 3] {
        // SAFETY: methods of `NSAccessibility` without arguments, which return a string or
        // nothing.
        let said: [Option<Retained<NSString>>; 3] = unsafe {
            [
                msg_send![&*held, accessibilityRole],
                msg_send![&*held, accessibilityLabel],
                msg_send![&*held, accessibilityHelp],
            ]
        };
        said.map(|text| text.map(|text| text.to_string()).unwrap_or_default())
    };
    let is_enabled = || -> bool {
        // SAFETY: a method of `NSAccessibility` without arguments.
        unsafe { msg_send![&*held, isAccessibilityEnabled] }
    };
    assert_eq!(said(), ["AXGroup", "Title", ""]);
    ui.set(title, PropertyId::Text, "Another");
    ui.set(group, PropertyId::AccessibleDescription, "More");
    ui.settle();
    assert_eq!(said(), ["AXGroup", "Another", "More"]);
    assert!(is_enabled());
    ui.set(column, PropertyId::Enabled, false);
    ui.settle();
    assert!(!is_enabled());
    ui.set(column, PropertyId::Enabled, true);

    // A description alone makes a group, too.
    ui.app.destroy(title).unwrap();
    ui.settle();
    assert_eq!(seen(), "((one) two)");
    // Who still holds it gets nothing, and it is another one that comes later.
    ui.set(group, PropertyId::AccessibleDescription, "");
    ui.settle();
    assert_eq!(seen(), "(one two)");
    assert_eq!(said(), ["", "", ""]);
    assert_eq!(outline(&held), "");
    ui.set(group, PropertyId::AccessibleLabel, "Later");
    ui.settle();
    assert_eq!(seen(), "(Later(one) two)");
    let later = around(one, "Later");
    assert!(!std::ptr::eq(&raw const *later, &raw const *held));
    let held = later;
    handled(ui.app.insert(column, one, 0));
    ui.settle();
    // Also one with nothing in it is there.
    assert_eq!(seen(), "(one Later two)");
    ui.app.destroy(group).unwrap();
    ui.settle();
    assert_eq!(seen(), "(one two)");
    assert_eq!(outline(&held), "");
}

/// The name of a control as a screen reader finds it: its own, or the text of the element
/// that is its title.
fn called(ui: &Ui, node: NodeId) -> (Option<String>, Option<String>) {
    // The text of a TextArea is in what scrolls.
    let view = match ui.view(node).downcast::<NSScrollView>() {
        Ok(scroll) => scroll.documentView().unwrap(),
        Err(view) => view,
    };
    // SAFETY: a view takes part in the accessibility.
    let element = unsafe { NSAccessibilityUnignoredDescendant(&view) }.unwrap();
    let string = |object: Option<Retained<AnyObject>>| {
        object.map(|object| object.downcast::<NSString>().unwrap().to_string())
    };
    // SAFETY: both are methods of `NSAccessibility` without arguments, which return an
    // object.
    unsafe {
        let name: Option<Retained<AnyObject>> = msg_send![&*element, accessibilityLabel];
        let title: Option<Retained<AnyObject>> = msg_send![&*element, accessibilityTitleUIElement];
        let title = title.and_then(|title| msg_send![&*title, accessibilityValue]);
        (string(name), string(title))
    }
}

fn a_label_names_the_control_beside_it() {
    let ui = Ui::new();
    let own = |text: &str| (Some(text.to_string()), None);
    let titled = |text: &str| (None, Some(text.to_string()));
    let with_title = [
        WidgetKind::TextInput,
        WidgetKind::TextArea,
        WidgetKind::Select,
        WidgetKind::Slider,
        WidgetKind::ProgressBar,
    ];
    let with_text = [WidgetKind::Checkbox, WidgetKind::Button, WidgetKind::Toggle];
    let pair = |kind: WidgetKind| {
        let label = ui.text(WidgetKind::Label, "City");
        let node = ui.node(kind, &[]);
        if kind.has_property(PropertyId::Text) {
            ui.set(node, PropertyId::Text, "own");
        }
        ui.set(label, PropertyId::Names, node);
        (kind, label, node)
    };
    let (titles, texts) = (with_title.map(pair), with_text.map(pair));
    // The control comes before its Label, which is not made yet then.
    let all: Vec<NodeId> = titles
        .iter()
        .chain(&texts)
        .flat_map(|(_, label, node)| [*node, *label])
        .collect();
    let (_, column) = ui.window(&all);
    ui.settle();
    for (kind, label, node) in titles {
        let called = || called(&ui, node);
        assert_eq!(called(), titled("City"), "{kind:?}");
        ui.set(label, PropertyId::Text, "Town");
        ui.settle();
        assert_eq!(called(), titled("Town"), "{kind:?}");
        // The value of a heading is its level.
        ui.set(label, PropertyId::Style, TextStyle::Heading);
        ui.settle();
        assert_eq!(called(), own("Town"), "{kind:?}");
        ui.set(label, PropertyId::Style, TextStyle::Body);
        ui.set(label, PropertyId::Visible, false);
        ui.settle();
        assert_eq!(called(), own("Town"), "{kind:?}");
        ui.set(label, PropertyId::Visible, true);
        handled(ui.app.detach(label));
        ui.settle();
        assert_eq!(called(), own("Town"), "{kind:?}");
        handled(ui.app.append(column, label));
        ui.set(node, PropertyId::AccessibleLabel, "Mine");
        ui.settle();
        assert_eq!(called(), own("Mine"), "{kind:?}");
        ui.set(node, PropertyId::AccessibleLabel, "");
        ui.settle();
        assert_eq!(called(), titled("Town"), "{kind:?}");
        // One that says nothing is no title.
        ui.set(label, PropertyId::Text, "");
        ui.settle();
        assert_eq!(called().1, None, "{kind:?}");
        ui.set(label, PropertyId::Text, "Town");
        ui.settle();
        assert_eq!(called(), titled("Town"), "{kind:?}");
        handled(ui.app.destroy(label));
        ui.settle();
        assert_eq!(called().1, None, "{kind:?}");
        assert_ne!(called().0.as_deref(), Some("Town"), "{kind:?}");
    }
    for (kind, label, node) in texts {
        assert_eq!(called(&ui, node), own("City"), "{kind:?}");
        ui.set(label, PropertyId::Text, "Town");
        ui.settle();
        assert_eq!(called(&ui, node), own("Town"), "{kind:?}");
    }
}
