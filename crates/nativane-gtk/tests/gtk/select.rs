//! A Select, with what its button and its list show, which the conformance
//! suite cannot read.

use gtk4::prelude::*;
use nativane_core::{Action, EventKind, NodeId, PropertyId, Strings, Value, WidgetKind};

use crate::appearance::{has, is_hidden, relation};
use crate::support::{Ui, gtk_test, px, text, wait_until};
use crate::x11::User;

// Keys, as X11 names them.
const RETURN: u32 = 0xff0d;
const END: u32 = 0xff57;
const HOME: u32 = 0xff50;
const PAGE_UP: u32 = 0xff55;
const ESCAPE: u32 = 0xff1b;
const UP: u32 = 0xff52;
const DOWN: u32 = 0xff54;

const LONG: &str = "An option that is much longer than all of the others";

fn list(texts: &[&str]) -> Value {
    texts.iter().copied().collect::<Strings>().into()
}

fn descendants(widget: &gtk4::Widget) -> Vec<gtk4::Widget> {
    let children = std::iter::successors(widget.first_child(), WidgetExt::next_sibling);
    children
        .flat_map(|child| {
            let below = descendants(&child);
            std::iter::once(child).chain(below)
        })
        .collect()
}

/// The GtkDropDown of a Select.
fn drop_down(ui: &Ui, node: NodeId) -> gtk4::DropDown {
    let outer: gtk4::Box = ui.widget(node);
    outer.first_child().and_downcast().unwrap()
}

/// What has the focus of a Select, and shows what is chosen.
fn button(ui: &Ui, node: NodeId) -> gtk4::Widget {
    drop_down(ui, node).first_child().unwrap()
}

/// The label in the button, which is on the screen.
fn shown_label(ui: &Ui, node: NodeId) -> gtk4::Label {
    let shown = descendants(&button(ui, node))
        .into_iter()
        .find(|widget| widget.type_().name() == "NativaneSelectShown")
        .expect("something in the button");
    assert!(shown.is_mapped(), "GTK shows its own text for no choice");
    shown.first_child().and_downcast().unwrap()
}

/// The text that the user reads in the control.
fn shown(ui: &Ui, node: NodeId) -> String {
    shown_label(ui, node).text().into()
}

fn popover(ui: &Ui, node: NodeId) -> gtk4::Popover {
    drop_down(ui, node).last_child().and_downcast().unwrap()
}

/// The rows of the open list that take room, with their texts.
fn rows(ui: &Ui, node: NodeId) -> Vec<(String, gtk4::Widget)> {
    let popover = popover(ui, node);
    let all = descendants(popover.upcast_ref());
    let labels = all.into_iter().filter_map(|widget| {
        let label = widget.downcast::<gtk4::Label>().ok()?;
        let row = label.parent()?.parent()?;
        let is_row = row.css_name() == "row" && row.height() > 0 && label.is_mapped();
        is_row.then(|| (label.text().into(), row))
    });
    labels.collect()
}

fn texts(rows: &[(String, gtk4::Widget)]) -> Vec<&str> {
    rows.iter().map(|(text, _)| text.as_str()).collect()
}

fn row(ui: &Ui, node: NodeId, text: &str) -> gtk4::Widget {
    let found = rows(ui, node).into_iter().find(|(row, _)| row == text);
    found.expect("a row with this text").1
}

fn is_open(ui: &Ui, node: NodeId) -> bool {
    popover(ui, node).is_visible()
}

/// A window with a Select that has these options and this value.
fn select(ui: &Ui, options: &[&str], value: &str) -> (NodeId, NodeId, NodeId) {
    let window = ui.window(300.0, 300.0);
    ui.set(window, PropertyId::Title, "Choices");
    let column = ui.add(window, WidgetKind::Column, &[]);
    let set = [
        (PropertyId::Options, list(options)),
        (PropertyId::Value, text(value)),
    ];
    let select = ui.add(column, WidgetKind::Select, &set);
    ui.listen(select, EventKind::Change);
    ui.settle();
    (window, column, select)
}

/// Opens the list with the keyboard.
fn open(ui: &Ui, user: &User, node: NodeId) {
    ui.app.perform(node, &Action::Focus).unwrap();
    wait_until("the focus", || button(ui, node).has_focus());
    user.press(RETURN);
    wait_until("the list", || is_open(ui, node));
    ui.settle();
}

fn wait_closed(ui: &Ui, node: NodeId) {
    wait_until("the list to close", || !is_open(ui, node));
    ui.settle();
}

fn chosen(node: NodeId, text: &str) -> (NodeId, EventKind, Option<Value>) {
    (node, EventKind::Change, Some(text.into()))
}

#[test]
fn the_button_shows_the_option_that_is_the_value() {
    gtk_test(|| {
        let ui = Ui::new();
        let (_, _, select) = select(&ui, &["A4", "Letter"], "Letter");
        let holds = |text: &str| {
            ui.settle();
            assert_eq!(shown(&ui, select), text);
        };
        holds("Letter");
        // Not among the options, then one of them again.
        ui.set(select, PropertyId::Value, "A5");
        holds("");
        ui.set(select, PropertyId::Options, list(&["A5", "Letter"]));
        holds("A5");
        // Without its option, and with it again, wherever that is now.
        ui.set(select, PropertyId::Options, list(&["A4", "Letter"]));
        holds("");
        ui.set(select, PropertyId::Options, list(&["Legal", "A4", "A5"]));
        holds("A5");
        // Both in one turn, in either order.
        ui.set(select, PropertyId::Value, "Two");
        ui.set(select, PropertyId::Options, list(&["One", "Two"]));
        holds("Two");
        ui.set(select, PropertyId::Options, list(&["Three", "Four"]));
        ui.set(select, PropertyId::Value, "Four");
        holds("Four");
        ui.set(select, PropertyId::Value, "");
        holds("");
        ui.set(select, PropertyId::Options, list(&[]));
        holds("");
        ui.set(select, PropertyId::Options, list(&["A4"]));
        ui.set(select, PropertyId::Value, "A4");
        holds("A4");
        assert_eq!(ui.take_events(), []);
    });
}

#[test]
fn a_choice_that_is_not_taken_over_is_undone_in_the_button() {
    gtk_test(|| {
        let ui = Ui::new();
        let (_, _, select) = select(&ui, &["A4", "Letter"], "Letter");
        // The value follows what the handler does not change.
        let follow = |_: &nativane_core::Application| Some(text("Letter"));
        ui.app.bind(select, PropertyId::Value, &[], follow).unwrap();
        ui.settle();
        ui.app
            .perform(select, &Action::SetValue("A4".into()))
            .unwrap();
        wait_until("the event", || !ui.events.borrow().is_empty());
        ui.settle();
        assert_eq!(ui.take_events(), [chosen(select, "A4")]);
        assert_eq!(ui.value(select, PropertyId::Value), text("Letter"));
        assert_eq!(shown(&ui, select), "Letter");
    });
}

/// The user's choice is looked up among new options, also before the
/// application has heard of it.
#[test]
fn a_choice_is_kept_when_the_options_change_before_it_is_handled() {
    gtk_test(|| {
        let ui = Ui::new();
        let (_, _, select) = select(&ui, &["A4", "Letter"], "Letter");
        ui.set(
            select,
            PropertyId::Options,
            list(&["Letter", "A4", "Legal"]),
        );
        drop_down(&ui, select).set_selected(0);
        ui.settle();
        assert_eq!(ui.take_events(), [chosen(select, "A4")]);
        assert_eq!(ui.value(select, PropertyId::Value), text("A4"));
        assert_eq!(shown(&ui, select), "A4");

        // The chosen option has just gone: the choice still counts, and
        // nothing is shown until the option is back.
        ui.set(select, PropertyId::Options, list(&["A4", "Letter"]));
        drop_down(&ui, select).set_selected(2);
        ui.settle();
        assert_eq!(ui.take_events(), [chosen(select, "Legal")]);
        assert_eq!(ui.value(select, PropertyId::Value), text("Legal"));
        assert_eq!(shown(&ui, select), "");
        ui.set(select, PropertyId::Options, list(&["Letter", "Legal"]));
        ui.settle();
        assert_eq!(shown(&ui, select), "Legal");
        assert_eq!(ui.take_events(), []);
    });
}

#[test]
fn the_list_changes_nothing_until_an_option_is_taken() {
    gtk_test(|| {
        let ui = Ui::new();
        let (window, _, select) = select(&ui, &["A4", "Letter", "Legal"], "A4");
        let gtk = ui.gtk_window(window);
        let user = User::at(&gtk);

        open(&ui, &user, select);
        assert_eq!(texts(&rows(&ui, select)), ["A4", "Letter", "Legal"]);
        user.press(DOWN);
        user.press(DOWN);
        user.press(UP);
        ui.settle();
        assert_eq!(ui.take_events(), []);
        assert_eq!(shown(&ui, select), "A4");
        user.press(ESCAPE);
        wait_closed(&ui, select);
        assert_eq!(ui.take_events(), []);
        assert_eq!(shown(&ui, select), "A4");

        // The list opens at the chosen one again.
        open(&ui, &user, select);
        user.press(DOWN);
        user.press(DOWN);
        user.press(RETURN);
        wait_closed(&ui, select);
        assert_eq!(ui.take_events(), [chosen(select, "Legal")]);
        assert_eq!(shown(&ui, select), "Legal");
        assert_eq!(ui.value(select, PropertyId::Value), text("Legal"));
        assert!(ui.app.observe(select).unwrap().unwrap().focused);

        // With the pointer, and what is chosen already is no change.
        user.click(&gtk, &button(&ui, select));
        wait_until("the list", || is_open(&ui, select));
        ui.settle();
        user.click(&gtk, &row(&ui, select, "Legal"));
        wait_closed(&ui, select);
        assert_eq!(ui.take_events(), []);
        user.click(&gtk, &button(&ui, select));
        wait_until("the list", || is_open(&ui, select));
        ui.settle();
        user.click(&gtk, &row(&ui, select, "Letter"));
        wait_closed(&ui, select);
        assert_eq!(ui.take_events(), [chosen(select, "Letter")]);
        assert_eq!(shown(&ui, select), "Letter");
    });
}

#[test]
fn a_list_of_a_select_with_nothing_chosen_has_the_options_only() {
    gtk_test(|| {
        let ui = Ui::new();
        let (window, _, select) = select(&ui, &["A4", "Letter"], "");
        let user = User::at(&ui.gtk_window(window));
        assert_eq!(shown(&ui, select), "");
        open(&ui, &user, select);
        assert_eq!(texts(&rows(&ui, select)), ["A4", "Letter"]);
        user.press(ESCAPE);
        wait_closed(&ui, select);
        assert_eq!(ui.take_events(), []);
        assert_eq!(shown(&ui, select), "");

        // The first of them is one to choose like any other.
        open(&ui, &user, select);
        user.press(DOWN);
        user.press(RETURN);
        wait_closed(&ui, select);
        assert_eq!(ui.take_events(), [chosen(select, "A4")]);
        assert_eq!(shown(&ui, select), "A4");
        open(&ui, &user, select);
        assert_eq!(texts(&rows(&ui, select)), ["A4", "Letter"]);
        user.press(UP);
        user.press(RETURN);
        wait_closed(&ui, select);
        assert_eq!(ui.take_events(), []);
        assert_eq!(shown(&ui, select), "A4");
    });
}

/// The options whose rows have the keyboard.
fn highlighted(ui: &Ui, node: NodeId) -> Vec<String> {
    let rows = rows(ui, node).into_iter();
    rows.filter_map(|(text, row)| row.has_focus().then_some(text))
        .collect()
}

/// GTK shows nothing chosen only with an item more, whose row the keys can
/// reach.
#[test]
fn the_keys_do_not_leave_the_options_when_nothing_is_chosen() {
    gtk_test(|| {
        let ui = Ui::new();
        let (window, _, select) = select(&ui, &["A4", "Letter", "Legal"], "");
        let user = User::at(&ui.gtk_window(window));
        let press = |key| {
            user.press(key);
            ui.settle();
            highlighted(&ui, select)
        };

        open(&ui, &user, select);
        // Nothing is highlighted, and nothing above can be.
        assert_eq!(highlighted(&ui, select), [""; 0]);
        for key in [UP, HOME, PAGE_UP] {
            assert_eq!(press(key), [""; 0]);
        }
        assert_eq!(press(DOWN), ["A4"]);
        for key in [UP, HOME, PAGE_UP] {
            assert_eq!(press(key), ["A4"]);
        }
        assert_eq!(press(END), ["Legal"]);
        assert_eq!(press(HOME), ["A4"]);
        assert_eq!(press(DOWN), ["Letter"]);
        assert_eq!(press(PAGE_UP), ["A4"]);
        assert_eq!(ui.take_events(), []);
        user.press(ESCAPE);
        wait_closed(&ui, select);

        // Also in a list that opens again.
        open(&ui, &user, select);
        assert_eq!(press(DOWN), ["A4"]);
        assert_eq!(press(UP), ["A4"]);
        user.press(RETURN);
        wait_closed(&ui, select);
        assert_eq!(ui.take_events(), [chosen(select, "A4")]);
        assert_eq!(shown(&ui, select), "A4");
    });
}

/// Which option of how many each row is said to be, and which rows are said
/// not to be there.
fn counted(ui: &Ui, node: NodeId) -> (Vec<(String, i32, i32)>, usize) {
    use gtk4::AccessibleRelation::{PosInSet, SetSize};
    let popover = popover(ui, node);
    let all = descendants(popover.upcast_ref()).into_iter();
    let (hidden, there): (Vec<_>, Vec<_>) = all
        .filter(|widget| widget.css_name() == "row")
        .partition(is_hidden);
    let counted = there.iter().map(|row| {
        let labels = descendants(row).into_iter();
        let text = labels
            .filter_map(|widget| widget.downcast::<gtk4::Label>().ok())
            .map(|label| label.text().into())
            .next();
        let text = text.expect("the text of a row");
        let place = relation(row, PosInSet).expect("the place of a row");
        let count = relation(row, SetSize).expect("the number of rows");
        (text, place, count)
    });
    (counted.collect(), hidden.len())
}

/// `(option, its place, of how many)`, as `counted` gives them.
fn places(options: &[&str]) -> Vec<(String, i32, i32)> {
    let count = i32::try_from(options.len()).unwrap();
    let places = (1..).zip(options);
    places
        .map(|(place, option)| ((*option).to_owned(), place, count))
        .collect()
}

#[test]
fn assistive_technology_counts_the_options_only() {
    gtk_test(|| {
        let ui = Ui::new();
        let (window, _, select) = select(&ui, &["A4", "Letter"], "");
        let user = User::at(&ui.gtk_window(window));
        open(&ui, &user, select);
        assert_eq!(counted(&ui, select), (places(&["A4", "Letter"]), 1));

        // The empty item goes and comes while the list is open.
        ui.set(select, PropertyId::Value, "Letter");
        ui.settle();
        assert_eq!(counted(&ui, select), (places(&["A4", "Letter"]), 0));
        ui.set(select, PropertyId::Value, "");
        ui.settle();
        assert_eq!(counted(&ui, select), (places(&["A4", "Letter"]), 1));
        user.press(ESCAPE);
        wait_closed(&ui, select);

        ui.set(
            select,
            PropertyId::Options,
            list(&["A4", "Letter", "Legal"]),
        );
        ui.set(select, PropertyId::Value, "Legal");
        ui.settle();
        open(&ui, &user, select);
        let all = places(&["A4", "Letter", "Legal"]);
        assert_eq!(counted(&ui, select), (all, 0));
    });
}

#[test]
fn a_select_is_measured_again_when_the_font_changes() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(700.0, 300.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let row = ui.add(column, WidgetKind::Row, &[]);
        let set = [(PropertyId::Options, list(&["A4", LONG]))];
        let select = ui.add(row, WidgetKind::Select, &set);
        ui.settle();
        let width = ui.core_place(select)[2];

        let settings = gtk4::Settings::default().unwrap();
        let font = settings.gtk_font_name();
        settings.set_gtk_font_name(Some("DejaVu Sans 20"));
        wait_until("a wider control", || ui.core_place(select)[2] > width);
        ui.settle();
        ui.assert_placed(window, &[select]);
        settings.set_gtk_font_name(font.as_deref());
        wait_until("the width of before", || ui.core_place(select)[2] == width);
    });
}

#[test]
fn the_wheel_over_a_closed_select_scrolls_the_view_around_it() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(300.0, 200.0);
        ui.set(window, PropertyId::Title, "Wheel over a Select");
        let view = ui.add(window, WidgetKind::ScrollView, &[]);
        let column = ui.add(view, WidgetKind::Column, &[]);
        let set = [
            (PropertyId::Options, list(&["A4", "Letter", "Legal"])),
            (PropertyId::Value, text("Letter")),
        ];
        let select = ui.add(column, WidgetKind::Select, &set);
        ui.listen(select, EventKind::Change);
        ui.add(
            column,
            WidgetKind::Button,
            &[(PropertyId::Height, px(900.0))],
        );
        ui.settle();
        ui.app.perform(select, &Action::Focus).unwrap();
        wait_until("the focus", || button(&ui, select).has_focus());
        let gtk = ui.gtk_window(window);
        let user = User::at(&gtk);
        let scrolled: gtk4::ScrolledWindow = ui.widget(view);
        user.point(&gtk, &button(&ui, select));
        user.turn_wheel();
        wait_until("the view to scroll", || {
            scrolled.vadjustment().value() > 0.0
        });
        ui.settle();
        assert_eq!(ui.take_events(), []);
        assert_eq!(shown(&ui, select), "Letter");
    });
}

#[test]
fn a_select_is_as_wide_as_its_longest_option_and_cuts_off_what_does_not_fit() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(700.0, 300.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let row = ui.add(column, WidgetKind::Row, &[]);
        let set = [
            (PropertyId::Options, list(&["A4", LONG])),
            (PropertyId::Value, text("A4")),
        ];
        let natural = ui.add(row, WidgetKind::Select, &set);
        let beside = ui.add(row, WidgetKind::Button, &[]);
        let narrow = ui.add(column, WidgetKind::Select, &set);
        ui.set(narrow, PropertyId::Width, px(100.0));
        ui.settle();
        let wide = ui.place(window, natural)[2];
        let place = ui.place(window, beside);
        let label = shown_label(&ui, natural);
        let long = label.create_pango_layout(Some(LONG)).pixel_size().0;
        assert!(wide > f64::from(long), "{wide} {long}");
        assert!(wide < f64::from(long) + 60.0, "{wide} {long}");
        // A choice moves nothing.
        ui.set(natural, PropertyId::Value, LONG);
        ui.settle();
        assert_eq!(ui.place(window, natural)[2], wide);
        assert_eq!(ui.place(window, beside), place);
        assert!(!shown_label(&ui, natural).layout().is_ellipsized());
        // New options are measured.
        ui.set(natural, PropertyId::Options, list(&["A4"]));
        ui.settle();
        assert!(ui.place(window, natural)[2] < 100.0);

        ui.set(narrow, PropertyId::Value, LONG);
        ui.settle();
        assert_eq!(ui.place(window, narrow)[2], 100.0);
        assert!(shown_label(&ui, narrow).layout().is_ellipsized());
        // The arrow keeps its place inside.
        let outer: gtk4::Widget = ui.widget(narrow);
        let arrow = descendants(&button(&ui, narrow))
            .into_iter()
            .find(|widget| widget.css_name() == "arrow")
            .unwrap();
        let bounds = arrow.compute_bounds(&outer).unwrap();
        assert!(
            bounds.width() > 0.0 && bounds.x() + bounds.width() <= 100.0,
            "{bounds:?}"
        );
        let observed = ui.app.observe(narrow).unwrap().unwrap();
        assert!(observed.content_size.width > 101.0);
    });
}

/// What the application does to a Select, or around it, while its list is open.
#[test]
fn an_open_list_closes_without_a_choice() {
    type Change = fn(&Ui, NodeId, NodeId, NodeId);
    let changes: [(&str, Change); 8] = [
        ("options", |ui, _, _, select| {
            ui.set(select, PropertyId::Options, list(&["Letter", "Legal"]));
            ui.set(select, PropertyId::Value, "Legal");
        }),
        ("disabled", |ui, _, _, select| {
            ui.set(select, PropertyId::Enabled, false);
        }),
        ("disabled around", |ui, _, column, _| {
            ui.set(column, PropertyId::Enabled, false);
        }),
        ("hidden", |ui, _, _, select| {
            ui.set(select, PropertyId::Visible, false);
        }),
        ("hidden around", |ui, _, column, _| {
            ui.set(column, PropertyId::Visible, false);
        }),
        ("destroyed", |ui, _, _, select| {
            ui.app.destroy(select).unwrap();
        }),
        ("destroyed around", |ui, _, column, _| {
            ui.app.destroy(column).unwrap();
        }),
        ("window closed", |ui, window, _, _| {
            let gtk = ui.gtk_window(window);
            // Until the window is gone: the server may drop what a
            // connection that is closed right away has sent.
            let user = User::at(&gtk);
            user.close(&gtk);
            wait_until("the window to close", || ui.app.roots().is_empty());
        }),
    ];
    for (what, change) in changes {
        gtk_test(move || {
            let ui = Ui::new();
            let (window, column, select) = select(&ui, &["A4", "Letter"], "A4");
            let user = User::at(&ui.gtk_window(window));
            open(&ui, &user, select);
            user.press(DOWN);
            let popover = popover(&ui, select);
            change(&ui, window, column, select);
            ui.settle();
            wait_until(what, || !popover.is_mapped());
            assert_eq!(ui.take_events(), [], "{what}");
        });
    }
}

#[test]
fn an_open_list_keeps_open_when_only_the_value_changes() {
    gtk_test(|| {
        let ui = Ui::new();
        let (window, _, select) = select(&ui, &["A4", "Letter"], "A4");
        let user = User::at(&ui.gtk_window(window));
        open(&ui, &user, select);
        ui.set(select, PropertyId::Value, "A5");
        ui.settle();
        assert!(is_open(&ui, select));
        assert_eq!(texts(&rows(&ui, select)), ["A4", "Letter"]);
        user.click(&ui.gtk_window(window), &row(&ui, select, "Letter"));
        wait_closed(&ui, select);
        assert_eq!(ui.take_events(), [chosen(select, "Letter")]);
        assert_eq!(shown(&ui, select), "Letter");
    });
}

#[test]
fn a_select_is_named_by_the_label_of_the_application_and_tells_its_value() {
    use gtk4::AccessibleProperty::{Description, Label, ValueText};
    gtk_test(|| {
        let ui = Ui::new();
        let (_, _, select) = select(&ui, &["A4", "Letter"], "A4");
        ui.set(select, PropertyId::AccessibleLabel, "Paper");
        ui.set(select, PropertyId::AccessibleDescription, "Its size");
        ui.settle();
        for part in [drop_down(&ui, select).upcast(), button(&ui, select)] {
            assert!(has(&part, Label, c"Paper"));
            assert!(has(&part, Description, c"Its size"));
            assert!(has(&part, ValueText, c"A4"));
        }
        ui.app
            .perform(select, &Action::SetValue("Letter".into()))
            .unwrap();
        ui.settle();
        assert!(has(&button(&ui, select), ValueText, c"Letter"));
        ui.set(select, PropertyId::Value, "");
        ui.settle();
        assert!(has(&button(&ui, select), ValueText, c""));
    });
}
