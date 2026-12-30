//! Tables with a real `GtkColumnView`: the texts of the rows, the selection and the
//! columns as the user works with them, and what GTK keeps when the records change.

use std::cell::{Cell, RefCell};
use std::ffi::{CStr, CString};
use std::ops::Range;
use std::rc::Rc;

use gtk4::prelude::*;
use nativane_core::{
    Action, Application, Event, EventKind, NodeId, PropertyId, RecordSource, SortOrder, Strings,
    TextAlign, Value, WidgetKind,
};

use crate::appearance::has;
use crate::support::{Ui, gtk_test, px, take_warnings, text, wait_until};
use crate::x11::{CONTROL, DOWN, PAGE_DOWN, RETURN, SHIFT, TAB, User};

const LABEL: gtk4::AccessibleProperty = gtk4::AccessibleProperty::Label;

/// Records that are keys themselves. The first text is the key with a mark, the others
/// have the number of their column.
#[derive(Clone, Default)]
pub(crate) struct Names {
    pub all: Rc<RefCell<Vec<String>>>,
    mark: Rc<RefCell<String>>,
    /// How many texts were asked for.
    asked: Rc<Cell<usize>>,
}

impl RecordSource for Names {
    fn cells(&mut self, _: &Application, rows: Range<usize>, columns: usize) -> Vec<String> {
        self.asked.set(self.asked.get() + rows.len());
        let (all, mark) = (self.all.borrow(), self.mark.borrow());
        let texts = |name: &String| {
            let (name, mark) = (name.clone(), mark.clone());
            (0..columns).map(move |column| match column {
                0 => format!("{name}{mark}"),
                _ => format!("{name}/{column}"),
            })
        };
        all[rows].iter().flat_map(texts).collect()
    }

    fn keys(&mut self, _: &Application, rows: Range<usize>) -> Vec<String> {
        self.all.borrow()[rows].to_vec()
    }

    fn find(&mut self, _: &Application, keys: &[String]) -> Option<Vec<Option<usize>>> {
        let all = self.all.borrow();
        let place = |key: &String| all.iter().position(|name| name == key);
        Some(keys.iter().map(place).collect())
    }
}

struct Scene {
    ui: Ui,
    window: NodeId,
    column: NodeId,
    table: NodeId,
    /// The first takes what the second, 90 wide, leaves.
    columns: Vec<NodeId>,
    names: Names,
}

/// A window of 400 x 400 with a Table that is 300 high, and as wide as the window.
fn scene(count: usize) -> Scene {
    let ui = Ui::new();
    let window = ui.window(400.0, 400.0);
    ui.set(window, PropertyId::Title, "Rows");
    let column = ui.add(window, WidgetKind::Column, &[]);
    let set = [
        (PropertyId::Height, px(300.0)),
        (PropertyId::Width, px(400.0)),
        (PropertyId::Multiple, true.into()),
    ];
    let table = ui.add(column, WidgetKind::Table, &set);
    let header = |name: &str| (PropertyId::Text, text(name));
    let name = [header("Name"), (PropertyId::Grow, 1.0.into())];
    let size = [header("Size"), (PropertyId::Width, px(90.0))];
    let columns = [&name, &size].map(|set| ui.add(table, WidgetKind::TableColumn, set));
    let names = Names::default();
    let scene = Scene {
        ui,
        window,
        column,
        table,
        columns: columns.into(),
        names,
    };
    scene.fill(count);
    let (ui, source) = (&scene.ui, scene.names.clone());
    ui.app.set_records(table, count, source).unwrap();
    ui.listen(table, EventKind::Change);
    ui.listen(table, EventKind::Submit);
    ui.settle();
    scene
}

impl Scene {
    fn fill(&self, count: usize) {
        self.names
            .all
            .replace((0..count).map(|n| format!("n{n}")).collect());
    }

    fn change(&self, change: impl FnOnce(&mut Vec<String>)) {
        change(&mut self.names.all.borrow_mut());
        let count = self.names.all.borrow().len();
        self.ui.app.reset_records(self.table, count).unwrap();
        self.ui.settle();
    }

    fn view(&self) -> gtk4::ColumnView {
        let table: gtk4::Widget = self.ui.widget(self.table);
        let scrolled = table.first_child().and_downcast::<gtk4::ScrolledWindow>();
        scrolled.unwrap().child().and_downcast().unwrap()
    }

    fn position(&self) -> f64 {
        self.view().vadjustment().unwrap().value()
    }

    /// The headers, from left to right.
    fn headers(&self) -> Vec<gtk4::Widget> {
        let headers = children(&self.view().first_child().unwrap());
        headers.into_iter().filter(|w| w.is_mapped()).collect()
    }

    /// The rows that GTK has put into view, from top to bottom.
    fn rows(&self) -> Vec<gtk4::Widget> {
        let list = self.view().last_child().unwrap();
        let mut rows = children(&list);
        let top = |row: &gtk4::Widget| row.compute_bounds(&list).unwrap().y() as i32;
        let height = list.height();
        rows.retain(|row| row.is_mapped() && top(row) < height && top(row) + row.height() > 0);
        rows.sort_by_key(top);
        rows
    }

    /// What a screen reader hears of the cell, and what is drawn.
    fn cell(&self, row: usize, column: usize) -> gtk4::Widget {
        let cells = children(&self.rows()[row]);
        cells[column].first_child().unwrap()
    }

    fn selection(&self) -> Vec<String> {
        let Value::Strings(keys) = self.ui.value(self.table, PropertyId::Selection) else {
            panic!("the selection is no list");
        };
        keys.iter().cloned().collect()
    }

    /// The places in view that GTK shows as selected.
    fn selected(&self) -> Vec<usize> {
        let rows = self.rows().into_iter().enumerate();
        let is_selected =
            |row: &gtk4::Widget| row.state_flags().contains(gtk4::StateFlags::SELECTED);
        rows.filter(|(_, row)| is_selected(row))
            .map(|(place, _)| place)
            .collect()
    }

    fn user(&self) -> User {
        User::at(&self.ui.gtk_window(self.window))
    }

    fn click(&self, user: &User, row: usize) {
        user.click(&self.ui.gtk_window(self.window), &self.rows()[row]);
    }

    /// Waits until this is selected, and that a `change` has said so once.
    #[track_caller]
    fn expect_change(&self, keys: &[&str]) {
        wait_until("a change", || !self.ui.events.borrow().is_empty());
        let events = self.ui.take_events();
        assert_eq!(
            events,
            [(self.table, EventKind::Change, Some(strings(keys)))]
        );
        assert_eq!(self.selection(), keys);
    }

    fn widths(&self) -> Vec<i32> {
        let view = self.view();
        let width = |header: &gtk4::Widget| header.compute_bounds(&view).unwrap().width();
        self.headers().iter().map(|h| width(h) as i32).collect()
    }

    fn is_focused(&self) -> bool {
        self.ui.app.observe(self.table).unwrap().unwrap().focused
    }
}

fn children(widget: &gtk4::Widget) -> Vec<gtk4::Widget> {
    std::iter::successors(widget.first_child(), WidgetExt::next_sibling).collect()
}

fn strings(keys: &[&str]) -> Value {
    Value::Strings(keys.iter().copied().collect::<Strings>())
}

#[track_caller]
fn assert_named(widget: &gtk4::Widget, name: &str) {
    let expected: &CStr = &CString::new(name).unwrap();
    assert!(has(widget, LABEL, expected), "it is not named {name:?}");
}

#[test]
fn the_rows_in_view_have_their_texts() {
    gtk_test(|| {
        let scene = scene(100_000);
        let (rows, view) = scene.ui.app.table_rows(scene.table).unwrap();
        assert_eq!(rows.count, 100_000);
        assert_eq!(view, 0..scene.rows().len());
        for row in 0..view.len() {
            assert_named(&scene.cell(row, 0), &format!("n{row}"));
            assert_named(&scene.cell(row, 1), &format!("n{row}/1"));
        }
        // An object for each row would be here.
        assert!(children(&scene.view().last_child().unwrap()).len() < 300);

        let place = scene.view().vadjustment().unwrap();
        let height = f64::from(scene.rows()[0].height());
        assert_eq!(place.upper(), height * 100_000.0);
        place.set_value(height * 70_000.0 + 5.0);
        scene.ui.settle();
        assert_eq!(scene.position(), height * 70_000.0 + 5.0);
        let (_, view) = scene.ui.app.table_rows(scene.table).unwrap();
        assert_eq!(view, 70_000..70_000 + scene.rows().len());
        assert_named(&scene.cell(0, 0), "n70000");
        assert_named(
            &scene.cell(view.len() - 1, 1),
            &format!("n{}/1", view.end - 1),
        );
    });
}

#[test]
fn a_changed_record_changes_only_its_texts() {
    gtk_test(|| {
        let scene = scene(1_000);
        scene.view().vadjustment().unwrap().set_value(5_000.0);
        scene.ui.settle();
        let rows = scene.rows();
        let (_, view) = scene.ui.app.table_rows(scene.table).unwrap();
        scene.names.asked.set(0);
        scene.names.mark.replace(" (new)".into());
        scene
            .ui
            .app
            .update_record(scene.table, view.start + 2)
            .unwrap();
        scene.ui.settle();
        assert_eq!(scene.names.asked.get(), 1);
        assert_named(&scene.cell(2, 0), &format!("n{} (new)", view.start + 2));
        assert_named(&scene.cell(3, 0), &format!("n{}", view.start + 3));
        assert_eq!(scene.rows(), rows);
        assert_eq!(scene.position(), 5_000.0);
    });
}

#[test]
fn no_text_makes_a_row_higher_or_a_column_wider() {
    gtk_test(|| {
        let scene = scene(20);
        let (heights, widths) = (scene.rows()[0].height(), scene.widths());
        scene.change(|all| {
            all[0] = "long ".repeat(100_000);
            all[1] = "a line\nand another\r\nand one more".into();
            // Letters of other fonts, and marks above each other.
            all[2] = "\u{4f60}\u{597d} \u{e01}\u{e35}\u{e49} A\u{301}\u{302}\u{303}".into();
            all[3] = "\u{5e9}\u{5dc}\u{5d5}\u{5dd}".into();
            all[4] = "a\0b".into();
        });
        for (row, widget) in scene.rows().iter().enumerate() {
            assert_eq!(widget.height(), heights, "row {row}");
        }
        assert_eq!(scene.widths(), widths);
        // Heard as it is, but for what GTK cannot hold.
        assert_named(&scene.cell(1, 0), "a line\nand another\r\nand one more");
        assert_named(&scene.cell(4, 0), "a\u{fffd}b");
    });
}

#[test]
fn clicks_select_rows_like_everywhere() {
    gtk_test(|| {
        let scene = scene(100);
        let user = scene.user();
        scene.click(&user, 2);
        scene.expect_change(&["n2"]);
        assert_eq!(scene.selected(), [2]);
        user.while_held(CONTROL, || {
            scene.click(&user, 5);
            scene.expect_change(&["n2", "n5"]);
            scene.click(&user, 0);
            scene.expect_change(&["n0", "n2", "n5"]);
        });
        user.while_held(SHIFT, || {
            scene.click(&user, 3);
            scene.expect_change(&["n0", "n1", "n2", "n3"]);
        });
        scene.ui.settle();
        assert_eq!(scene.selected(), [0, 1, 2, 3]);
        user.while_held(CONTROL, || {
            scene.click(&user, 1);
            scene.expect_change(&["n0", "n2", "n3"]);
        });

        // One at most, whatever is held.
        scene.ui.set(scene.table, PropertyId::Multiple, false);
        scene.ui.settle();
        assert_eq!(scene.selected(), [0]);
        user.while_held(SHIFT, || {
            scene.click(&user, 4);
            scene.expect_change(&["n4"]);
        });
        user.while_held(CONTROL, || {
            scene.click(&user, 6);
            scene.expect_change(&["n6"]);
        });
        scene.ui.settle();
        assert_eq!(scene.selected(), [6]);
    });
}

#[test]
fn the_keyboard_selects_all_and_moves_by_pages() {
    gtk_test(|| {
        let scene = scene(100_000);
        let user = scene.user();
        scene.ui.app.focus(scene.table).unwrap();
        scene.ui.settle();
        assert!(scene.is_focused());
        assert_eq!(scene.ui.take_events(), []);
        user.press(DOWN);
        scene.expect_change(&["n0"]);
        user.press(DOWN);
        scene.expect_change(&["n1"]);
        user.press(PAGE_DOWN);
        // The Table scrolls before it has the selection moved.
        wait_until("a page", || {
            scene.position() > 0.0 && scene.selection() != ["n1"]
        });
        assert_eq!(scene.selection().len(), 1);
        scene.ui.take_events();
        user.while_held(CONTROL, || user.type_text("a"));
        wait_until("all", || scene.selection().len() == 100_000);
        assert_eq!(scene.ui.take_events().len(), 1);
        scene.ui.settle();
        assert_eq!(scene.selected().len(), scene.rows().len());
        // Tab leaves the Table, and does not go through its rows.
        let below = scene.ui.add(scene.column, WidgetKind::Button, &[]);
        scene.ui.settle();
        user.press(TAB);
        let focused = |node| scene.ui.app.observe(node).unwrap().unwrap().focused;
        wait_until("the button", || focused(below));
        user.shift_press(TAB);
        wait_until("the Table again", || scene.is_focused());
    });
}

#[test]
fn what_the_application_selects_is_shown_and_no_change() {
    gtk_test(|| {
        let scene = scene(100);
        let set = |keys: &[&str]| {
            scene
                .ui
                .set(scene.table, PropertyId::Selection, strings(keys));
            scene.ui.settle();
        };
        set(&["n3", "gone", "n1"]);
        assert_eq!(scene.selected(), [1, 3]);
        // The records are what is selected, not the places.
        scene.change(|all| all.reverse());
        assert_eq!(scene.selected(), Vec::<usize>::new());
        scene.change(|all| all.sort_by_key(|name| name.len()));
        scene.change(|all| all.swap(0, 3));
        let place = |name: &str| scene.names.all.borrow().iter().position(|n| n == name);
        let mut places = [place("n1").unwrap(), place("n3").unwrap()];
        places.sort_unstable();
        let in_view = scene.rows().len();
        let shown: Vec<usize> = places.into_iter().filter(|p| *p < in_view).collect();
        assert!(!shown.is_empty());
        assert_eq!(scene.selected(), shown);
        set(&[]);
        assert_eq!(scene.selected(), Vec::<usize>::new());
        assert_eq!(scene.ui.take_events(), []);
    });
}

#[test]
fn a_double_click_and_enter_submit_what_is_selected() {
    gtk_test(|| {
        let scene = scene(100);
        let user = scene.user();
        let submits = || {
            let events = scene.ui.events.borrow();
            events
                .iter()
                .filter(|e| e.kind == EventKind::Submit)
                .count()
        };
        scene.ui.app.focus(scene.table).unwrap();
        scene.ui.settle();
        // Nothing is selected.
        user.press(RETURN);
        scene.click(&user, 4);
        scene.expect_change(&["n4"]);
        scene.click(&user, 4);
        wait_until("the double click", || submits() == 1);
        assert_eq!(scene.selection(), ["n4"]);
        user.press(RETURN);
        wait_until("Enter", || submits() == 2);

        // X11 repeats a key that is held.
        let presses = Rc::new(Cell::new(0));
        let keys = gtk4::EventControllerKey::new();
        keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let pressed = Rc::clone(&presses);
        keys.connect_key_pressed(move |_, _, _, _| {
            pressed.set(pressed.get() + 1);
            gtk4::glib::Propagation::Proceed
        });
        scene.ui.gtk_window(scene.window).add_controller(keys);
        user.while_held(RETURN, || {
            wait_until("the key to repeat", || presses.get() >= 3);
        });
        scene.ui.settle();
        assert_eq!(submits(), 3);
        user.press(RETURN);
        wait_until("Enter again", || submits() == 4);

        // Twice on a header, and twice below the last row, is twice on no row.
        scene.change(|all| all.truncate(3));
        scene.click(&user, 1);
        wait_until("a change", || scene.selection() == ["n1"]);
        let gtk = scene.ui.gtk_window(scene.window);
        let below = scene.view().last_child().unwrap();
        let rows = scene.rows();
        let bounds = rows.last().unwrap().compute_bounds(&below).unwrap();
        assert!(f64::from(bounds.y() + bounds.height()) < f64::from(below.height()) / 2.0);
        for target in [scene.headers()[0].clone(), below] {
            user.click(&gtk, &target);
            user.click(&gtk, &target);
        }
        // What was sent before this has arrived by now.
        user.press(RETURN);
        wait_until("Enter at the end", || submits() >= 5);
        scene.ui.settle();
        assert_eq!(submits(), 5);
    });
}

#[test]
fn an_enter_held_on_the_way_into_a_table_submits_nothing() {
    gtk_test(|| {
        let scene = scene(100);
        let (ui, app) = (&scene.ui, &scene.ui.app);
        let button = |label: &str| {
            let set = [(PropertyId::Text, text(label))];
            let button = ui.add(scene.column, WidgetKind::Button, &set);
            ui.listen(button, EventKind::Click);
            button
        };
        let (before, primary) = (button("Before"), button("Primary"));
        ui.set(primary, PropertyId::Primary, true);
        let selected = Value::Strings(["n4".to_owned()].into_iter().collect());
        ui.set(scene.table, PropertyId::Selection, selected);
        app.focus(before).unwrap();
        ui.settle();
        let count = |node, kind| {
            let events = ui.events.borrow();
            let is_it = |e: &&Event| e.node == node && e.kind == kind;
            events.iter().filter(is_it).count()
        };
        let submits = || count(scene.table, EventKind::Submit);
        let presses = Rc::new(Cell::new(0));
        let keys = gtk4::EventControllerKey::new();
        keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let pressed = Rc::clone(&presses);
        keys.connect_key_pressed(move |_, _, _, _| {
            pressed.set(pressed.get() + 1);
            gtk4::glib::Propagation::Proceed
        });
        ui.gtk_window(scene.window).add_controller(keys);
        let user = scene.user();
        user.while_held(RETURN, || {
            wait_until("the click", || count(before, EventKind::Click) == 1);
            app.focus(scene.table).unwrap();
            ui.settle();
            // X11 repeats a key that is held.
            let count = presses.get();
            wait_until("the key to repeat", || presses.get() >= count + 3);
        });
        ui.settle();
        assert_eq!((submits(), count(primary, EventKind::Click)), (0, 0));
        user.press(RETURN);
        wait_until("Enter in the Table", || submits() == 1);
        assert_eq!(count(primary, EventKind::Click), 0);

        // Nobody listens, so the key is for the primary button.
        app.remove_handler(scene.table, EventKind::Submit).unwrap();
        user.press(RETURN);
        wait_until("the primary button", || {
            count(primary, EventKind::Click) == 1
        });
        assert_eq!(submits(), 1);
    });
}

#[test]
fn a_header_reacts_only_if_somebody_hears_it() {
    gtk_test(|| {
        let scene = scene(100);
        let [name, size] = scene.columns[..] else {
            panic!("two columns");
        };
        scene.ui.listen(name, EventKind::Click);
        scene.ui.settle();
        let user = scene.user();
        let gtk = scene.ui.gtk_window(scene.window);
        user.click(&gtk, &scene.headers()[1]);
        user.click(&gtk, &scene.headers()[0]);
        wait_until("a click", || !scene.ui.events.borrow().is_empty());
        user.click(&gtk, &scene.headers()[0]);
        wait_until("another", || scene.ui.events.borrow().len() == 2);
        let events = scene.ui.take_events();
        assert!(events.iter().all(|(node, ..)| *node == name), "{events:?}");

        // The arrow is the application's, whatever was clicked.
        let arrow = |header: usize| {
            let inside = scene.headers()[header].first_child().unwrap();
            let arrow = inside.last_child().unwrap();
            let is_shown = arrow.is_visible();
            let classes = ["ascending", "descending"];
            let class = classes.iter().find(|class| arrow.has_css_class(class));
            class.filter(|_| is_shown).copied()
        };
        scene.ui.settle();
        assert_eq!((arrow(0), arrow(1)), (None, None));
        for sort in [SortOrder::Ascending, SortOrder::Descending] {
            scene.ui.set(size, PropertyId::Sort, sort);
            scene.ui.settle();
            user.click(&gtk, &scene.headers()[0]);
            wait_until("a click", || !scene.ui.take_events().is_empty());
            scene.ui.settle();
            let expected = match sort {
                SortOrder::Ascending => "ascending",
                _ => "descending",
            };
            assert_eq!((arrow(0), arrow(1)), (None, Some(expected)));
        }
        scene.ui.set(size, PropertyId::Sort, SortOrder::None);
        scene.ui.settle();
        assert_eq!((arrow(0), arrow(1)), (None, None));
        // Nobody clicks a column that goes.
        scene.ui.app.perform(name, &Action::Click).unwrap();
        scene.ui.app.destroy(name).unwrap();
        scene.ui.settle();
        scene.ui.app.destroy(size).unwrap();
        scene.ui.settle();
        assert_eq!(scene.headers().len(), 0);
    });
}

#[test]
fn the_columns_share_the_width_and_the_user_can_drag_them() {
    gtk_test(|| {
        let scene = scene(100);
        let ui = &scene.ui;
        let more = [(PropertyId::Grow, 2.0.into()), (PropertyId::Width, px(0.0))];
        let last = ui.add(scene.table, WidgetKind::TableColumn, &more);
        ui.settle();
        // 120 and 90 of its own, and a third of the 190 that are left.
        assert_eq!(scene.widths(), [183, 90, 127]);
        let place = |node| ui.app.observe(node).unwrap().unwrap().window_frame;
        assert_eq!(place(scene.columns[1]).x, 183.0);
        assert_eq!(place(last).x + place(last).width, 400.0);

        let user = scene.user();
        let gtk = ui.gtk_window(scene.window);
        // The right edge of the second column, by half its width to the right.
        user.drag(&gtk, &scene.headers()[1], &[0.99, 1.2, 1.5], |_| {
            ui.settle()
        });
        ui.settle();
        let widths = scene.widths();
        assert_eq!(widths[0], 183, "before the edge nothing moves");
        assert!((130..140).contains(&widths[1]), "{widths:?}");
        assert_eq!(widths.iter().sum::<i32>(), 400);
        assert_eq!(ui.take_events(), []);
        assert_eq!(ui.value(scene.columns[1], PropertyId::Width), px(90.0));
        // A double click on the edge gives the column its own width back, and those
        // before it keep theirs.
        for _ in 0..2 {
            user.drag(&gtk, &scene.headers()[1], &[0.99], |_| {});
        }
        wait_until("the double click", || {
            ui.settle();
            scene.widths()[1] == 90
        });
        assert_eq!(scene.widths(), [183, 90, 127]);
        user.drag(&gtk, &scene.headers()[1], &[0.99, 1.2, 1.5], |_| {
            ui.settle()
        });
        ui.settle();
        assert_eq!(scene.widths(), widths);
        // It stays, whatever happens to the rows or the other columns.
        scene.change(|all| all.truncate(3));
        ui.set(last, PropertyId::Text, "Last");
        ui.settle();
        assert_eq!(scene.widths(), widths);
        // What the application says holds again.
        ui.set(scene.columns[1], PropertyId::Width, px(100.0));
        ui.set(scene.columns[0], PropertyId::Grow, 0.0);
        ui.settle();
        assert_eq!(scene.widths(), [120, 100, 180]);
        // Not narrower than what can be found again.
        user.drag(&gtk, &scene.headers()[1], &[0.99, 0.5, -3.0], |_| {
            ui.settle()
        });
        ui.settle();
        assert_eq!(scene.widths(), [120, 40, 240]);
    });
}

#[test]
fn a_drag_ends_with_the_table() {
    gtk_test(|| {
        type Change = fn(&Scene);
        let changes: [Change; 3] = [
            |scene| scene.ui.set(scene.table, PropertyId::Enabled, false),
            |scene| scene.ui.set(scene.column, PropertyId::Visible, false),
            |scene| scene.ui.app.destroy(scene.table).unwrap(),
        ];
        for (n, change) in changes.into_iter().enumerate() {
            let scene = scene(100);
            let ui = &scene.ui;
            let gtk = ui.gtk_window(scene.window);
            let user = scene.user();
            let view = scene.view();
            let header = scene.headers()[1].clone();
            let column = view
                .columns()
                .item(0)
                .and_downcast::<gtk4::ColumnViewColumn>();
            let column = column.unwrap();
            let width = Cell::new(0);
            let first = scene.headers()[0].clone();
            user.drag(&gtk, &first, &[0.995, 0.8, 0.6, 0.3], |step| {
                ui.settle();
                if step == 1 {
                    width.set(column.fixed_width());
                    assert!(width.get() < 300, "the drag has begun");
                    change(&scene);
                    ui.settle();
                }
            });
            ui.settle();
            assert_eq!(column.fixed_width(), width.get(), "change {n}");
            assert_eq!(take_warnings(), Vec::<String>::new());
            drop(header);
        }
    });
}

#[test]
fn a_drag_ends_when_the_columns_are_others() {
    gtk_test(|| {
        type Change = fn(&Scene);
        // The dragged column goes, another one comes before it, and it is hidden.
        let changes: [Change; 3] = [
            |scene| scene.ui.app.destroy(scene.columns[0]).unwrap(),
            |scene| {
                let column = scene.ui.app.create(WidgetKind::TableColumn);
                scene
                    .ui
                    .app
                    .insert(scene.table, column.unwrap(), 0)
                    .unwrap();
            },
            |scene| scene.ui.set(scene.columns[0], PropertyId::Visible, false),
        ];
        for (n, change) in changes.into_iter().enumerate() {
            let scene = scene(100);
            let ui = &scene.ui;
            let width = [(PropertyId::Width, px(60.0))];
            ui.add(scene.table, WidgetKind::TableColumn, &width);
            ui.settle();
            let gtk = ui.gtk_window(scene.window);
            let user = scene.user();
            let first = scene.headers()[0].clone();
            let mut widths = Vec::new();
            user.drag(&gtk, &first, &[0.995, 0.8, 0.6, 0.3], |step| {
                ui.settle();
                if step == 1 {
                    assert!(scene.widths()[0] < 250, "the drag has begun");
                    change(&scene);
                    ui.settle();
                    widths = scene.widths();
                }
            });
            ui.settle();
            assert_eq!(scene.widths(), widths, "change {n}");
            assert_eq!(take_warnings(), Vec::<String>::new(), "change {n}");
        }
    });
}

#[test]
fn a_table_keeps_the_frame_it_is_given() {
    gtk_test(|| {
        for [width, height] in [[5.0, 5.0], [100.0, 20.0], [100.0, 60.0], [390.0, 390.0]] {
            for count in [0, 2, 1_000] {
                let scene = scene(count);
                let ui = &scene.ui;
                ui.set(scene.table, PropertyId::Width, px(width));
                ui.set(scene.table, PropertyId::Height, px(height));
                ui.settle();
                ui.assert_placed(scene.window, &[scene.table]);
                assert_eq!(ui.place(scene.window, scene.table)[2..], [width, height]);
                // As wide as they want, which is reached by scrolling.
                let hidden = 210.0 - width;
                let place = scene.view().hadjustment().unwrap();
                assert_eq!(place.upper() - place.page_size(), f64::max(hidden, 0.0));
                place.set_value(hidden);
                ui.app
                    .scroll_to_record(scene.table, &format!("n{}", count.max(1) - 1))
                    .unwrap();
                ui.settle();
                assert_eq!(take_warnings(), Vec::<String>::new());
            }
        }
        // Narrower than their decoration.
        let scene = scene(3);
        for column in &scene.columns {
            scene.ui.set(*column, PropertyId::Grow, 0.0);
            scene.ui.set(*column, PropertyId::Width, px(0.0));
        }
        scene.ui.settle();
        assert_eq!(take_warnings(), Vec::<String>::new());
    });
}

#[test]
fn a_table_is_ten_rows_high_and_as_wide_as_its_columns_by_nature() {
    gtk_test(|| {
        for count in [0, 100] {
            let scene = scene(count);
            let ui = &scene.ui;
            for length in [PropertyId::Width, PropertyId::Height] {
                ui.set(scene.table, length, nativane_core::Length::AUTO);
            }
            ui.settle();
            let [_, _, width, height] = ui.place(scene.window, scene.table);
            assert_eq!(width, 210.0);
            let place = scene.view().vadjustment().unwrap();
            assert_eq!(place.page_size() % 10.0, 0.0);
            let row = place.page_size() / 10.0;
            if count > 0 {
                assert_eq!(row, f64::from(scene.rows()[0].height()));
            }
            let header = scene.headers()[0].compute_bounds(&scene.view()).unwrap();
            assert_eq!(height, f64::from(header.height()) + 10.0 * row);
        }
    });
}

#[test]
fn another_font_makes_other_rows() {
    gtk_test(|| {
        struct Reset(gtk4::Settings, Option<gtk4::glib::GString>);
        impl Drop for Reset {
            fn drop(&mut self) {
                self.0.set_gtk_font_name(self.1.as_deref());
            }
        }
        let scene = scene(1_000);
        let ui = &scene.ui;
        ui.set(scene.table, PropertyId::Height, nativane_core::Length::AUTO);
        ui.set(scene.window, PropertyId::Height, px(700.0));
        let sizes = || {
            ui.settle();
            let row = scene.rows()[0].height();
            let page = scene.view().vadjustment().unwrap().page_size();
            assert_eq!(page, f64::from(row) * 10.0);
            (row, ui.place(scene.window, scene.table)[3])
        };
        let (row, height) = sizes();
        let choice = Action::SetValue(strings(&["n1", "n3"]));
        ui.app.perform(scene.table, &choice).unwrap();
        let settings = gtk4::Settings::default().unwrap();
        let reset = Reset(settings.clone(), settings.gtk_font_name());
        settings.set_gtk_font_name(Some("DejaVu Sans 22"));
        let (larger, higher) = sizes();
        assert!(larger > row && higher > height);
        assert_eq!(scene.selected(), [1, 3]);
        drop(reset);
        assert_eq!(sizes(), (row, height));
    });
}

#[test]
fn a_bar_that_takes_room_takes_it_from_the_columns() {
    gtk_test(|| {
        struct Reset(gtk4::Settings);
        impl Drop for Reset {
            fn drop(&mut self) {
                self.0.set_gtk_overlay_scrolling(true);
            }
        }
        let scene = scene(3);
        let settings = Reset(gtk4::Settings::default().unwrap());
        settings.0.set_gtk_overlay_scrolling(false);
        scene.ui.settle();
        assert_eq!(scene.widths(), [310, 90]);
        scene.change(|all| all.extend((3..100).map(|n| format!("n{n}"))));
        let sideways = scene.view().hadjustment().unwrap();
        wait_until("the bar to grow", || {
            sideways.upper() == sideways.page_size() && sideways.page_size() < 400.0
        });
        assert_eq!(scene.widths()[1], 90);
        assert_eq!(f64::from(scene.widths()[0]) + 90.0, sideways.page_size());
        settings.0.set_gtk_overlay_scrolling(true);
        scene.ui.settle();
        assert_eq!(scene.widths(), [310, 90]);
    });
}

#[test]
fn a_row_is_scrolled_to_no_further_than_needed() {
    gtk_test(|| {
        let scene = scene(1_000);
        let ui = &scene.ui;
        let row = f64::from(scene.rows()[0].height());
        let page = scene.view().vadjustment().unwrap().page_size();
        let scroll = |key: &str| {
            ui.app.scroll_to_record(scene.table, key).unwrap();
            ui.settle();
            scene.position()
        };
        assert_eq!(scroll("n1"), 0.0);
        assert_eq!(scroll("n500"), 501.0 * row - page);
        assert_eq!(scroll("n499"), 501.0 * row - page);
        assert_eq!(scroll("n100"), 100.0 * row);
        assert_eq!(scroll("n999"), 1000.0 * row - page);
        // A record that comes with the same turn.
        scene.names.all.borrow_mut().push("new".into());
        ui.app.reset_records(scene.table, 1_001).unwrap();
        assert_eq!(scroll("new"), 1001.0 * row - page);
        // One that is not shown keeps its place.
        ui.set(scene.table, PropertyId::Visible, false);
        assert_eq!(scroll("n1"), 1001.0 * row - page);
        ui.set(scene.table, PropertyId::Visible, true);
        ui.settle();
        assert_eq!(scene.position(), 1001.0 * row - page);
        assert_named(&scene.cell(scene.rows().len() - 1, 0), "new");
    });
}

#[test]
fn a_table_that_has_its_size_scrolls_in_the_turn() {
    gtk_test(|| {
        let scene = scene(1_000);
        let app = &scene.ui.app;
        let row = f64::from(scene.rows()[0].height());
        let page = scene.view().vadjustment().unwrap().page_size();
        // One turn and no picture: GTK has not laid anything out since.
        let scroll = |key: &str| {
            app.scroll_to_record(scene.table, key).unwrap();
            app.run_turn().unwrap();
            let (rows, view) = app.table_rows(scene.table).unwrap();
            let is_key = |place| rows.get(place).is_some_and(|row| row.key == key);
            assert!(view.clone().any(is_key), "{key}: {view:?}");
            scene.position()
        };
        assert_eq!(scroll("n500"), 501.0 * row - page);
        assert_eq!(scroll("n100"), 100.0 * row);
        // A record that comes with the same turn.
        scene.names.all.borrow_mut().push("new".into());
        app.reset_records(scene.table, 1_001).unwrap();
        assert_eq!(scroll("new"), 1001.0 * row - page);
        // The picture that follows changes nothing.
        scene.ui.settle();
        assert_eq!(scene.position(), 1001.0 * row - page);
    });
}

#[test]
fn a_row_is_shown_before_gtk_has_laid_it_out() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(300.0, 200.0);
        let table = ui.add(window, WidgetKind::Table, &[]);
        ui.add(table, WidgetKind::TableColumn, &[]);
        let names = Names::default();
        names
            .all
            .replace((0..1_000).map(|n| format!("n{n}")).collect());
        ui.app.set_records(table, 1_000, names).unwrap();
        ui.app.scroll_to_record(table, "n500").unwrap();
        ui.app.focus(table).unwrap();
        ui.settle();
        let (_, view) = ui.app.table_rows(table).unwrap();
        assert_eq!(view.end, 501, "{view:?}");
        assert!(ui.app.observe(table).unwrap().unwrap().focused);
    });
}

#[test]
fn the_rows_stay_where_they_are_when_the_records_change() {
    gtk_test(|| {
        let scene = scene(1_000);
        let ui = &scene.ui;
        let user = scene.user();
        let place = scene.view().vadjustment().unwrap();
        place.set_value(3_000.0);
        ui.settle();
        scene.click(&user, 3);
        wait_until("a change", || !ui.take_events().is_empty());
        let gtk = ui.gtk_window(scene.window);
        let focus = || gtk4::prelude::GtkWindowExt::focus(&gtk);
        let (rows, focused) = (scene.rows(), focus());
        assert!(focused.is_some());
        let chosen = scene.selection();
        scene.change(|all| all.reverse());
        assert_eq!((scene.rows(), focus()), (rows.clone(), focused.clone()));
        assert_eq!(scene.position(), 3_000.0);
        scene.change(|all| all.insert(0, "new".into()));
        scene.change(|all| all.truncate(500));
        assert_eq!((scene.rows(), focus()), (rows, focused));
        assert_eq!(scene.position(), 3_000.0);
        assert_eq!(scene.selection(), chosen);

        // At the end, where they are fewer than that, with the focus.
        scene.change(|all| all.truncate(20));
        assert_eq!(scene.position(), place.upper() - place.page_size());
        assert!(scene.position() > 0.0);
        assert!(scene.is_focused());
        let last = scene.rows().len() - 1;
        let name = scene.names.all.borrow()[19].clone();
        assert_named(&scene.cell(last, 0), &name);
        scene.change(Vec::clear);
        assert_eq!(scene.rows().len(), 0);
        scene.change(|all| all.extend(["a".into(), "b".into()]));
        assert_named(&scene.cell(1, 0), "b");
        assert_eq!(scene.position(), 0.0);
        assert_eq!(ui.take_events(), []);
    });
}

#[test]
fn a_table_that_moves_keeps_its_position_and_widths() {
    gtk_test(|| {
        let scene = scene(1_000);
        let ui = &scene.ui;
        let user = scene.user();
        let gtk = ui.gtk_window(scene.window);
        user.drag(&gtk, &scene.headers()[0], &[0.995, 0.8, 0.5], |_| {
            ui.settle()
        });
        scene.view().vadjustment().unwrap().set_value(3_000.0);
        ui.settle();
        scene.click(&user, 3);
        wait_until("a change", || !ui.take_events().is_empty());
        ui.settle();
        let (selected, widths) = (scene.selected(), scene.widths());
        assert!(widths[0] < 200, "{widths:?}");
        let name = scene.selection().remove(0);
        let other = ui.add(scene.column, WidgetKind::Column, &[]);
        ui.app.insert(other, scene.table, 0).unwrap();
        ui.settle();
        assert_eq!(scene.position(), 3_000.0);
        assert_eq!((scene.selected(), scene.widths()), (selected, widths));
        assert_named(&scene.cell(3, 0), &name);
    });
}

#[test]
fn a_table_and_its_parts_have_names() {
    gtk_test(|| {
        let scene = scene(100);
        let ui = &scene.ui;
        let description = gtk4::AccessibleProperty::Description;
        ui.set(scene.table, PropertyId::AccessibleLabel, "Files");
        ui.set(
            scene.table,
            PropertyId::AccessibleDescription,
            "All of them",
        );
        ui.set(scene.columns[1], PropertyId::AccessibleLabel, "Size in kB");
        ui.set(
            scene.columns[1],
            PropertyId::AccessibleDescription,
            "Rounded",
        );
        // A mark for GTK that nobody is to hear.
        ui.set(scene.columns[0], PropertyId::Text, "\u{5e9}\u{5dd}");
        ui.settle();
        let view = scene.view();
        assert!(has(&view, LABEL, c"Files"));
        assert!(has(&view, description, c"All of them"));
        let headers = scene.headers();
        let title = |header: usize| headers[header].first_child()?.first_child();
        assert_named(&title(0).unwrap(), "\u{5e9}\u{5dd}");
        assert_named(&headers[1], "Size in kB");
        assert!(has(&headers[1], description, c"Rounded"));
        ui.set(scene.columns[1], PropertyId::AccessibleLabel, "");
        ui.settle();
        assert!(!gtk4::test_accessible_has_property(&headers[1], LABEL));
        assert_named(&title(1).unwrap(), "Size");

        // In the order of the columns, however they came there.
        let first = ui.app.create(WidgetKind::TableColumn).unwrap();
        ui.set(first, PropertyId::Text, "First");
        ui.app.insert(scene.table, first, 0).unwrap();
        ui.settle();
        let texts = |expected: [&str; 3]| {
            for (column, text) in expected.into_iter().enumerate() {
                assert_named(&scene.cell(0, column), text);
            }
        };
        texts(["n0", "n0/1", "n0/2"]);
        for column in [first, scene.columns[0]] {
            ui.set(column, PropertyId::Visible, false);
            ui.settle();
        }
        assert_named(&scene.cell(0, 0), "n0/2");
        for column in [scene.columns[0], first] {
            ui.set(column, PropertyId::Visible, true);
            ui.settle();
        }
        texts(["n0", "n0/1", "n0/2"]);
        assert_named(
            &scene.headers()[0]
                .first_child()
                .unwrap()
                .first_child()
                .unwrap(),
            "First",
        );
        // A column that moves takes the text of its new place.
        ui.app.insert(scene.table, first, 2).unwrap();
        ui.settle();
        texts(["n0", "n0/1", "n0/2"]);
        let last = &scene.headers()[2];
        assert_named(&last.first_child().unwrap().first_child().unwrap(), "First");
    });
}

#[test]
fn the_texts_are_where_the_column_says() {
    gtk_test(|| {
        let scene = scene(1);
        let ui = &scene.ui;
        ui.set(scene.columns[1], PropertyId::Visible, false);
        ui.set(scene.columns[0], PropertyId::Text, "n0");
        let mut pictures = Vec::new();
        for align in [TextAlign::Start, TextAlign::Center, TextAlign::End] {
            ui.set(scene.columns[0], PropertyId::TextAlign, align);
            ui.settle();
            // The part of the row that is not of its background.
            let cell = scene.cell(0, 0);
            let ink = ink(&cell);
            let label = scene.headers()[0].first_child().unwrap();
            let header = label.compute_bounds(&scene.headers()[0]).unwrap();
            pictures.push((ink, header.x() + header.width() / 2.0));
        }
        let [start, center, end] = pictures[..] else {
            panic!("three");
        };
        assert!(start.0 < 30.0 && start.1 < 30.0, "{start:?}");
        assert!(
            (center.0 - 200.0).abs() < 15.0 && (center.1 - 200.0).abs() < 15.0,
            "{center:?}"
        );
        assert!(end.0 > 360.0 && end.1 > 360.0, "{end:?}");
    });
}

/// The middle of what a widget draws, from its left edge.
fn ink(widget: &gtk4::Widget) -> f32 {
    let snapshot = gtk4::Snapshot::new();
    let paintable = gtk4::WidgetPaintable::new(Some(widget));
    paintable.snapshot(&snapshot, widget.width().into(), widget.height().into());
    let bounds = snapshot.to_node().unwrap().bounds();
    bounds.x() + bounds.width() / 2.0
}

#[test]
fn a_table_in_a_scroll_view_scrolls_first_and_shows_the_row_with_the_focus() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(300.0, 200.0);
        ui.set(window, PropertyId::Title, "Both");
        let outer = ui.add(window, WidgetKind::ScrollView, &[]);
        let column = ui.add(outer, WidgetKind::Column, &[]);
        ui.add(
            column,
            WidgetKind::Button,
            &[(PropertyId::Height, px(50.0))],
        );
        let set = [
            (PropertyId::Height, px(500.0)),
            (PropertyId::Width, px(300.0)),
        ];
        let table = ui.add(column, WidgetKind::Table, &set);
        ui.add(
            table,
            WidgetKind::TableColumn,
            &[(PropertyId::Grow, 1.0.into())],
        );
        ui.add(
            column,
            WidgetKind::Button,
            &[(PropertyId::Height, px(300.0))],
        );
        let names = Names::default();
        names
            .all
            .replace((0..100).map(|n| format!("n{n}")).collect());
        ui.app.set_records(table, 100, names.clone()).unwrap();
        ui.settle();
        let place = |node| {
            let widget: gtk4::Widget = ui.widget(node);
            let scrolled = match widget.downcast::<gtk4::ScrolledWindow>() {
                Ok(outer) => outer,
                Err(table) => table.first_child().and_downcast().unwrap(),
            };
            scrolled.vadjustment()
        };
        let user = User::at(&ui.gtk_window(window));
        user.point(&ui.gtk_window(window), &ui.gtk_window(window));
        user.turn_wheel();
        wait_until("the Table to scroll", || place(table).value() > 0.0);
        ui.settle();
        assert_eq!(place(outer).value(), 0.0);

        // Also at the end of the Table the wheel is not for the view around it.
        let end = place(table).upper() - place(table).page_size();
        place(table).set_value(end);
        ui.settle();
        let turns = Rc::new(Cell::new(0));
        let wheel = gtk4::EventControllerScroll::new(gtk4::EventControllerScrollFlags::VERTICAL);
        wheel.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let turned = Rc::clone(&turns);
        wheel.connect_scroll(move |_, _, _| {
            turned.set(turned.get() + 1);
            gtk4::glib::Propagation::Proceed
        });
        ui.gtk_window(window).add_controller(wheel);
        for _ in 0..3 {
            user.turn_wheel();
        }
        wait_until("the wheel", || turns.get() >= 3);
        ui.settle();
        assert_eq!((place(table).value(), place(outer).value()), (end, 0.0));
        place(table).set_value(0.0);
        ui.settle();

        // The keys move through the rows, of which only some are in the outer view.
        ui.app.focus(table).unwrap();
        ui.settle();
        for _ in 0..30 {
            user.press(DOWN);
        }
        let chosen = || ui.value(table, PropertyId::Selection);
        wait_until("the row", || chosen() == strings(&["n29"]));
        ui.settle();
        let gtk = ui.gtk_window(window);
        let focus = gtk4::prelude::GtkWindowExt::focus(&gtk).unwrap();
        let bounds = focus.compute_bounds(&ui.content(window)).unwrap();
        assert!(
            bounds.y() >= 0.0 && bounds.y() + bounds.height() <= 200.0,
            "{bounds:?}"
        );
        assert!(place(table).value() > 0.0 && place(outer).value() > 0.0);

        // Where all rows fit there is nothing to scroll, and the wheel is for the view.
        names.all.borrow_mut().truncate(3);
        ui.app.reset_records(table, 3).unwrap();
        ui.settle();
        place(outer).set_value(0.0);
        ui.settle();
        user.turn_wheel();
        wait_until("the view to scroll", || place(outer).value() > 0.0);
    });
}

#[test]
fn more_rows_than_gtk_can_count_pixels_for() {
    gtk_test(|| {
        struct Many;
        impl RecordSource for Many {
            fn cells(&mut self, _: &Application, rows: Range<usize>, _: usize) -> Vec<String> {
                rows.map(|row| row.to_string()).collect()
            }
            fn keys(&mut self, _: &Application, rows: Range<usize>) -> Vec<String> {
                rows.map(|row| row.to_string()).collect()
            }
            fn find(&mut self, _: &Application, keys: &[String]) -> Option<Vec<Option<usize>>> {
                Some(keys.iter().map(|key| key.parse().ok()).collect())
            }
        }
        let ui = Ui::new();
        let window = ui.window(300.0, 200.0);
        let table = ui.add(window, WidgetKind::Table, &[]);
        ui.add(table, WidgetKind::TableColumn, &[]);
        ui.app.set_records(table, 100_000_000, Many).unwrap();
        ui.settle();
        ui.app.scroll_to_record(table, "50000000").unwrap();
        ui.settle();
        let (_, view) = ui.app.table_rows(table).unwrap();
        assert_eq!(view.end, 50_000_001);
        ui.app.scroll_to_record(table, "99999999").unwrap();
        ui.settle();
        let (_, view) = ui.app.table_rows(table).unwrap();
        assert!(view.end > 60_000_000 && view.end < 100_000_000, "{view:?}");
    });
}
