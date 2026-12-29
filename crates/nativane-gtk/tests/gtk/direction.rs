//! A locale that is written from right to left mirrors nothing of the
//! application, and text of that kind is still shaped and ordered.

use gtk4::prelude::*;
use gtk4::{TextDirection, pango};
use nativane_core::{NodeId, PropertyId, WidgetKind};

use crate::support::{Ui, gtk_test, px, text, wait_until};
use crate::table::Names;
use crate::x11::{LEFT, RIGHT, User};

/// GTK's direction of a right-to-left locale, for as long as this lives.
struct RightToLeft(TextDirection);

impl RightToLeft {
    fn new() -> RightToLeft {
        let before = gtk4::Widget::default_direction();
        gtk4::Widget::set_default_direction(TextDirection::Rtl);
        RightToLeft(before)
    }
}

impl Drop for RightToLeft {
    fn drop(&mut self) {
        gtk4::Widget::set_default_direction(self.0);
    }
}

/// Scroll bars that stay, for as long as this lives. GTK's indicators fade out once a
/// view has been scrolled, so that a picture depends on when it is taken.
struct SteadyBars(gtk4::Settings, bool);

impl SteadyBars {
    fn new() -> SteadyBars {
        let settings = gtk4::Settings::default().unwrap();
        let before = settings.is_gtk_overlay_scrolling();
        settings.set_gtk_overlay_scrolling(false);
        SteadyBars(settings, before)
    }
}

impl Drop for SteadyBars {
    fn drop(&mut self) {
        self.0.set_gtk_overlay_scrolling(self.1);
    }
}

/// A window with every kind that GTK could mirror. The texts are set once the
/// controls are there, which makes GTK build new widgets inside them.
fn form(ui: &Ui) -> (NodeId, Vec<NodeId>) {
    let window = ui.window(320.0, 600.0);
    ui.set(window, PropertyId::Title, text("Form"));
    let column = ui.add(window, WidgetKind::Column, &[]);
    let wide = (PropertyId::Width, px(300.0));
    let label = ui.add(column, WidgetKind::Label, std::slice::from_ref(&wide));
    let row = ui.add(column, WidgetKind::Row, &[]);
    let narrow = (PropertyId::Width, px(120.0));
    let first = ui.add(row, WidgetKind::Button, &[narrow]);
    ui.add(
        row,
        WidgetKind::Button,
        &[(PropertyId::Text, text("Second"))],
    );
    let check = ui.add(column, WidgetKind::Checkbox, &[]);
    let input = ui.add(column, WidgetKind::TextInput, &[]);
    let empty = ui.add(column, WidgetKind::TextInput, &[]);
    ui.settle();
    ui.set(
        label,
        PropertyId::Text,
        "A name.\nAnd a second, longer line.",
    );
    ui.set(first, PropertyId::Text, "Add (1).");
    ui.set(check, PropertyId::Text, "Keep it.");
    ui.set(input, PropertyId::Value, "typed.");
    ui.set(empty, PropertyId::Placeholder, "Search...");
    // More rows and columns than there is room for, so that it shows its bars.
    let size = [
        (PropertyId::Width, px(300.0)),
        (PropertyId::Height, px(150.0)),
    ];
    let table = ui.add(column, WidgetKind::Table, &size);
    for (name, width) in [("Name (1)", 200.0), ("Size.", 160.0)] {
        let set = [
            (PropertyId::Text, text(name)),
            (PropertyId::Width, px(width)),
        ];
        ui.add(table, WidgetKind::TableColumn, &set);
    }
    let names = Names::default();
    names
        .all
        .replace((0..50).map(|n| format!("Row {n}.")).collect());
    ui.app.set_records(table, 50, names).unwrap();
    // More tabs than there is room for, so that it shows its buttons.
    let tabs = ui.add(column, WidgetKind::Tabs, &[(PropertyId::Width, px(200.0))]);
    for name in ["First (1)", "Second.", "Third", "Fourth"] {
        let tab = ui.add(tabs, WidgetKind::Tab, &[(PropertyId::Text, text(name))]);
        ui.add(tab, WidgetKind::Label, &[(PropertyId::Text, text(name))]);
    }
    ui.set(tabs, PropertyId::Value, "Second.");
    ui.app.scroll_to_record(table, "Row 30.").unwrap();
    ui.settle();
    (window, vec![label, first, check, input, empty, tabs])
}

/// What the window shows, without a caret or a focus ring.
fn picture(ui: &Ui, window: NodeId) -> Vec<u8> {
    gtk4::prelude::GtkWindowExt::set_focus(&ui.gtk_window(window), None::<&gtk4::Widget>);
    ui.settle();
    ui.app.capture(window).unwrap().png
}

/// Where the lines of a label start, from its left edge.
fn line_starts(label: &gtk4::Label) -> Vec<i32> {
    let (x, _) = label.layout_offsets();
    let mut lines = label.layout().iter();
    let mut starts = Vec::new();
    loop {
        let (_, logical) = lines.line_extents();
        starts.push(x + logical.x() / pango::SCALE);
        if !lines.next_line() {
            return starts;
        }
    }
}

#[test]
fn a_right_to_left_locale_mirrors_nothing() {
    gtk_test(|| {
        let _bars = SteadyBars::new();
        let expected = {
            let ui = Ui::new();
            let (window, _) = form(&ui);
            picture(&ui, window)
        };

        let _locale = RightToLeft::new();
        let ui = Ui::new();
        let (window, nodes) = form(&ui);
        assert_eq!(line_starts(&ui.widget(nodes[0])), [0, 0]);
        assert!(
            picture(&ui, window) == expected,
            "not the picture of a left-to-right locale"
        );

        // The arrow keys move as they look.
        let entry: gtk4::Entry = ui.widget(nodes[3]);
        entry.grab_focus_without_selecting();
        entry.set_position(6);
        let user = User::at(&ui.gtk_window(window));
        user.press(LEFT);
        user.type_text("x");
        wait_until("the letter", || {
            ui.value(nodes[3], PropertyId::Value) == text("typedx.")
        });
        ui.app.focus(nodes[5]).unwrap();
        ui.settle();
        user.press(LEFT);
        wait_until("the first page", || {
            ui.value(nodes[5], PropertyId::Value) == text("First (1)")
        });
        user.press(RIGHT);
        wait_until("the second page", || {
            ui.value(nodes[5], PropertyId::Value) == text("Second.")
        });
    });
}

/// The horizontal position of the character at a byte.
fn x_of(layout: &pango::Layout, byte: usize) -> i32 {
    layout.index_to_pos(i32::try_from(byte).unwrap()).x() / pango::SCALE
}

#[test]
fn right_to_left_text_is_ordered_and_starts_at_the_left_edge() {
    gtk_test(|| {
        // "Hello world." in Hebrew.
        const HELLO: &str = "\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd}.";
        for locale_is_rtl in [false, true] {
            let _locale = locale_is_rtl.then(RightToLeft::new);
            let ui = Ui::new();
            let window = ui.window(320.0, 300.0);
            let column = ui.add(window, WidgetKind::Column, &[]);
            let wide = (PropertyId::Width, px(300.0));
            let lines = format!("{HELLO}\nabc\n{HELLO}");
            let label = ui.add(
                column,
                WidgetKind::Label,
                &[(PropertyId::Text, text(&lines)), wide.clone()],
            );
            let button = ui.add(
                column,
                WidgetKind::Button,
                &[(PropertyId::Text, text(HELLO))],
            );
            let input = ui.add(
                column,
                WidgetKind::TextInput,
                &[(PropertyId::Value, text("abc")), wide.clone()],
            );
            let empty = ui.add(
                column,
                WidgetKind::TextInput,
                &[(PropertyId::Placeholder, text(HELLO)), wide],
            );
            ui.settle();
            let entry: gtk4::Entry = ui.widget(empty);
            let inner = entry.delegate().and_downcast::<gtk4::Text>().unwrap();
            let mut inside = std::iter::successors(inner.first_child(), WidgetExt::next_sibling);
            let placeholder = inside.find_map(|child| child.downcast::<gtk4::Label>().ok());
            assert_eq!(line_starts(&placeholder.unwrap()), [0]);
            let label: gtk4::Label = ui.widget(label);
            assert_eq!(line_starts(&label), [0, 0, 0], "rtl: {locale_is_rtl}");
            let button: gtk4::Button = ui.widget(button);
            let button = button.child().and_downcast::<gtk4::Label>().unwrap();
            for layout in [label.layout(), button.layout()] {
                let shown = layout.text();
                let start = shown.find('\u{5e9}').unwrap();
                let end = shown.find('.').unwrap();
                // The letters run from right to left, and the full stop is
                // on the right of them, as in a left-to-right paragraph.
                assert!(x_of(&layout, start) > x_of(&layout, end - 2));
                assert!(x_of(&layout, end) >= x_of(&layout, start));
            }

            // Also a text that becomes right-to-left later.
            ui.set(input, PropertyId::Value, HELLO);
            ui.settle();
            for (node, position) in [(input, 9), (empty, 0)] {
                let entry: gtk4::Entry = ui.widget(node);
                let inner = entry.delegate().and_downcast::<gtk4::Text>().unwrap();
                let (cursor, _) = inner.compute_cursor_extents(position);
                // GTK orders the content of a text input from the right, so
                // its end is on the left.
                assert!(cursor.x() < 5.0, "rtl: {locale_is_rtl}, {}", cursor.x());
            }
        }
    });
}
