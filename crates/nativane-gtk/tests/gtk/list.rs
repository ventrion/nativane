//! Lists with real controls in their rows: where these are, also at the end of more pixels
//! than GTK counts, and what the keyboard and the wheel do. What the rows are is tested
//! without a screen, in the crate `nativane` and the conformance suite.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

use gtk4::prelude::*;
use nativane_core::{
    Action, Align, Application, EventKind, NodeId, PropertyId, RowSource, ScrollAxis, SignalId,
    UsageError, Value, WidgetKind,
};

use crate::appearance::relation;
use crate::support::{Ui, gtk_test, px, text, wait_until};
use crate::x11::{
    CONTROL, DEAD_ACUTE, DELETE, DOWN, END, ESCAPE, F10, HOME, PAGE_DOWN, PAGE_UP, RETURN, SPACE,
    TAB, UP, User,
};

/// The nodes of a row: a Row with a Checkbox and another control.
#[derive(Clone, Copy)]
pub struct Nodes {
    pub row: NodeId,
    pub check: NodeId,
    pub other: NodeId,
}

struct Source {
    first: Rc<Cell<usize>>,
    kind: WidgetKind,
    align: Option<Align>,
    built: Rc<RefCell<Vec<(usize, Nodes)>>>,
}

impl RowSource for Source {
    fn build(&mut self, app: &Application, list: NodeId, place: usize, _: SignalId) -> bool {
        let number = place + self.first.get();
        let add = |parent, kind, set: &[(PropertyId, Value)]| {
            let node = app.create(kind).unwrap();
            for (property, value) in set {
                app.set(node, *property, value.clone()).unwrap();
            }
            app.append(parent, node).unwrap();
            node
        };
        let name = text(&format!("Task {number}"));
        let row = add(list, WidgetKind::Row, &[]);
        if let Some(align) = self.align {
            app.set(row, PropertyId::Align, align).unwrap();
        }
        let check = add(row, WidgetKind::Checkbox, &[(PropertyId::Text, name)]);
        let other = add(row, self.kind, &[]);
        if self.kind == WidgetKind::ScrollView {
            // Wider than the view, and nothing that takes the focus.
            let long = text(&format!("Long text {number} ").repeat(10));
            add(other, WidgetKind::Label, &[(PropertyId::Text, long)]);
            app.set(other, PropertyId::Axis, ScrollAxis::Horizontal)
                .unwrap();
            app.set(other, PropertyId::Width, px(80.0)).unwrap();
        }
        if self.kind == WidgetKind::Select {
            let options = Value::Strings(["One", "Two"].map(str::to_owned).to_vec().into());
            app.set(other, PropertyId::Options, options).unwrap();
        }
        let nodes = Nodes { row, check, other };
        self.built.borrow_mut().push((number, nodes));
        true
    }

    fn keys(&mut self, _: &Application, rows: Range<usize>) -> Vec<String> {
        let first = self.first.get();
        rows.map(|place| (place + first).to_string()).collect()
    }

    fn find(&mut self, _: &Application, keys: &[String]) -> Option<Vec<Option<usize>>> {
        let place = |key: &String| key.parse::<usize>().unwrap().checked_sub(self.first.get());
        Some(keys.iter().map(place).collect())
    }

    fn refused(&mut self, _: &Application, error: UsageError) {
        panic!("{error}");
    }
}

/// A window of 300 by 230 pixels with a Button, a List of 200 pixels and a Button.
struct Scene {
    ui: Ui,
    window: NodeId,
    before: NodeId,
    list: NodeId,
    after: NodeId,
    records: Records,
}

/// What a test knows about the records of a List.
pub struct Records {
    /// The number of the record at the first place.
    pub first: Rc<Cell<usize>>,
    built: Rc<RefCell<Vec<(usize, Nodes)>>>,
}

impl Records {
    /// The row of the record with this number that was built last.
    pub fn row(&self, number: usize) -> Nodes {
        let built = self.built.borrow();
        let mut rows = built.iter().rev();
        rows.find(|(n, _)| *n == number).expect("the row").1
    }
}

/// A List of 300 by 200 pixels in `parent`, with `count` records and in each row a
/// Checkbox and a control of `kind`.
pub fn list_in(
    ui: &Ui,
    parent: NodeId,
    count: usize,
    height: f64,
    kind: WidgetKind,
    align: Option<Align>,
) -> (NodeId, Records) {
    let size = [
        (PropertyId::RowHeight, px(height)),
        (PropertyId::Height, px(200.0)),
        (PropertyId::Width, px(300.0)),
    ];
    let list = ui.add(parent, WidgetKind::List, &size);
    (list, fill(&ui.app, list, count, kind, align))
}

/// Gives a List `count` records, and in each row a Checkbox and a control of `kind`.
pub fn fill(
    app: &Application,
    list: NodeId,
    count: usize,
    kind: WidgetKind,
    align: Option<Align>,
) -> Records {
    let (first, built): (Rc<Cell<usize>>, Rc<RefCell<_>>) = Default::default();
    let source = Source {
        first: Rc::clone(&first),
        kind,
        align,
        built: Rc::clone(&built),
    };
    app.set_list_records(list, count, source).unwrap();
    Records { first, built }
}

fn scene(title: &str, count: usize, height: f64, kind: WidgetKind) -> Scene {
    scene_aligned(title, count, height, kind, None)
}

fn scene_aligned(
    title: &str,
    count: usize,
    height: f64,
    kind: WidgetKind,
    align: Option<Align>,
) -> Scene {
    let ui = Ui::new();
    let window = ui.window(300.0, 300.0);
    ui.set(window, PropertyId::Title, title);
    let column = ui.add(window, WidgetKind::Column, &[]);
    let before = ui.add(column, WidgetKind::Button, &[]);
    let (list, records) = list_in(&ui, column, count, height, kind, align);
    let after = ui.add(column, WidgetKind::Button, &[]);
    ui.settle();
    Scene {
        ui,
        window,
        before,
        list,
        after,
        records,
    }
}

impl Scene {
    fn row(&self, number: usize) -> Nodes {
        self.records.row(number)
    }

    fn scroll_to(&self, number: usize) {
        let action = Action::ScrollToKey(number.to_string());
        self.ui.app.perform(self.list, &action).unwrap();
        self.ui.settle();
    }

    fn position(&self) -> f64 {
        let view: gtk4::ScrolledWindow = self.ui.widget(self.list);
        view.vadjustment().value()
    }

    fn has_focus(&self, node: NodeId) -> bool {
        let observed = self.ui.app.observe(node).unwrap();
        observed.is_some_and(|observed| observed.focused)
    }

    /// The widget around a row, which cuts it off.
    fn item(&self, row: Nodes) -> gtk4::Widget {
        self.ui.widget::<gtk4::Widget>(row.row).parent().unwrap()
    }

    fn user(&self) -> User {
        User::at(&self.ui.gtk_window(self.window))
    }
}

#[test]
fn rows_are_exact_at_the_end_of_more_pixels_than_gtk_has() {
    gtk_test(|| {
        let scene = scene("Far", 100_000, 300.0, WidgetKind::Button);
        let ui = &scene.ui;
        let top = ui.app.observe(scene.list).unwrap().unwrap().window_frame.y;
        // The one with the focus stays, and is where it was.
        let kept = scene.row(0);
        ui.app.perform(kept.other, &Action::Focus).unwrap();
        scene.scroll_to(99_999);
        // The row is higher than the view, which shows its beginning, and then its end.
        assert_eq!(scene.position(), 29_999_700.0);
        let view: gtk4::ScrolledWindow = ui.widget(scene.list);
        view.vadjustment().set_value(30_000_000.0);
        ui.settle();
        assert_eq!(scene.position(), 29_999_800.0);
        let last = scene.row(99_999);
        let observed = ui.app.observe(last.row).unwrap().unwrap();
        assert_eq!(observed.frame.y, 29_999_700.0);
        assert_eq!(observed.window_frame.y, top + 200.0 - 300.0);
        assert_eq!(observed.frame.height, 300.0);
        let observed = ui.app.observe(kept.row).unwrap().unwrap();
        assert_eq!(observed.frame.y, 0.0);
        assert_eq!(observed.window_frame.y, top - 29_999_800.0);
        assert!(scene.has_focus(kept.other));
        assert!(ui.app.is_out_of_view(kept.other).unwrap());
        // Its keys still reach it, and Tab goes on from its last control to what is in view.
        ui.listen(kept.other, EventKind::Click);
        let user = scene.user();
        user.press(SPACE);
        wait_until("the key", || !ui.events.borrow().is_empty());
        user.press(TAB);
        wait_until("Tab", || scene.has_focus(last.check));
        ui.settle();
        // The view has moved to show it whole.
        assert_eq!(scene.position(), 29_999_700.0);
        ui.take_events();
        ui.listen(last.other, EventKind::Click);
        user.click(
            &ui.gtk_window(scene.window),
            &ui.widget::<gtk4::Widget>(last.other),
        );
        wait_until("the click", || !ui.events.borrow().is_empty());
    });
}

#[test]
fn the_keys_scroll_the_list_and_tab_passes_through_the_rows_in_view() {
    gtk_test(|| {
        // 5 rows are in view, and as many around them exist.
        let scene = scene("Keys", 1_000, 40.0, WidgetKind::Button);
        let ui = &scene.ui;
        let user = scene.user();
        let expect = |what: &str, node| {
            wait_until(what, || scene.has_focus(node));
            ui.settle();
        };
        ui.app.perform(scene.before, &Action::Focus).unwrap();
        user.press(TAB);
        expect("the List", scene.list);
        user.press(DOWN);
        wait_until("a step", || scene.position() == 20.0);
        user.press(UP);
        wait_until("a step back", || scene.position() == 0.0);
        user.press(UP);
        user.press(PAGE_DOWN);
        wait_until("a page", || scene.position() == 180.0);
        user.press(END);
        wait_until("the end", || scene.position() == 39_800.0);
        user.press(PAGE_UP);
        wait_until("a page back", || scene.position() == 39_620.0);
        user.press(HOME);
        wait_until("the start", || scene.position() == 0.0);
        ui.settle();
        assert!(scene.has_focus(scene.list));
        scene.scroll_to(104);
        assert_eq!(scene.position(), 4_000.0);
        for number in 100..105 {
            let row = scene.row(number);
            user.press(TAB);
            expect("the check box", row.check);
            user.press(TAB);
            expect("the button", row.other);
        }
        user.press(TAB);
        expect("what is behind the List", scene.after);
        assert_eq!(scene.position(), 4_000.0);
        for number in (100..105).rev() {
            let row = scene.row(number);
            user.shift_press(TAB);
            expect("the button backwards", row.other);
            user.shift_press(TAB);
            expect("the check box backwards", row.check);
        }
        user.shift_press(TAB);
        expect("the List backwards", scene.list);
        user.shift_press(TAB);
        expect("what is before the List", scene.before);
        // In a control the keys are its own.
        ui.app
            .perform(scene.row(102).check, &Action::Focus)
            .unwrap();
        ui.settle();
        user.press(DOWN);
        expect("the check box below", scene.row(103).check);
        assert_eq!(scene.position(), 4_000.0);
    });
}

#[test]
fn the_wheel_over_a_slider_in_a_row_scrolls_the_list() {
    gtk_test(|| {
        let scene = scene("Wheel", 1_000, 40.0, WidgetKind::Slider);
        let slider = scene.row(1).other;
        scene.ui.listen(slider, EventKind::Change);
        let user = scene.user();
        let window = scene.ui.gtk_window(scene.window);
        user.point(&window, &scene.ui.widget::<gtk4::Widget>(slider));
        user.turn_wheel();
        wait_until("the wheel", || scene.position() > 0.0);
        scene.ui.settle();
        assert!(scene.ui.events.borrow().is_empty());
    });
}

#[test]
fn a_row_is_cut_off_and_says_its_place() {
    gtk_test(|| {
        let scene = scene("Places", 1_000, 12.0, WidgetKind::Button);
        let ui = &scene.ui;
        let said = |number| {
            let item = scene.item(scene.row(number));
            [
                relation(&item, gtk4::AccessibleRelation::PosInSet),
                relation(&item, gtk4::AccessibleRelation::SetSize),
            ]
        };
        assert_eq!(said(3), [Some(4), Some(1_000)]);
        // A Button is higher than the row, and does not lie over the next.
        let (item, next) = (scene.item(scene.row(3)), scene.item(scene.row(4)));
        let button: gtk4::Widget = ui.widget(scene.row(3).other);
        assert!(button.height() > item.height());
        let rows = item.parent().unwrap();
        let bounds = button.compute_bounds(&rows).unwrap();
        let below = f64::from(next.compute_bounds(&rows).unwrap().y()) + 2.0;
        let x = f64::from(bounds.x() + bounds.width() / 2.0);
        let hit = rows.pick(x, below, gtk4::PickFlags::DEFAULT).unwrap();
        assert!(hit == next || hit.is_ancestor(&next), "{hit:?}");
        // Without the first record all move, and nothing is built again but the last.
        let kept = scene.row(3).row;
        scene.records.first.set(1);
        ui.app.reset_records(scene.list, 999).unwrap();
        ui.settle();
        assert_eq!(scene.row(3).row, kept);
        assert_eq!(said(3), [Some(3), Some(999)]);
    });
}

/// A drag, an open list: they end with their row, and nothing comes of them.
#[test]
fn a_row_goes_while_its_control_is_at_work() {
    gtk_test(|| {
        for kind in [WidgetKind::Slider, WidgetKind::Select] {
            let scene = scene("At work", 1_000, 40.0, kind);
            let (ui, control) = (&scene.ui, scene.row(1).other);
            ui.listen(control, EventKind::Change);
            let (window, user) = (ui.gtk_window(scene.window), scene.user());
            let widget: gtk4::Widget = ui.widget(control);
            let remove = || {
                scene.records.first.set(500);
                ui.app.reset_records(scene.list, 500).unwrap();
                ui.settle();
                assert!(ui.app.kind(control).is_err());
            };
            if kind == WidgetKind::Slider {
                user.drag(&window, &widget, &[0.2, 0.5, 0.9], |index| match index {
                    0 => ui.settle(),
                    1 => {
                        wait_until("the drag", || !ui.take_events().is_empty());
                        remove();
                    }
                    _ => {}
                });
            } else {
                ui.app.perform(control, &Action::Focus).unwrap();
                user.press(SPACE);
                wait_until("the list", || {
                    let focus = GtkWindowExt::focus(&window);
                    focus
                        .is_some_and(|focus| focus.ancestor(gtk4::Popover::static_type()).is_some())
                });
                // Out of view it stays, as it has the focus.
                scene.scroll_to(700);
                assert!(ui.app.kind(control).is_ok());
                remove();
            }
            ui.settle();
            assert!(ui.take_events().is_empty());
            ui.app.destroy(scene.window).unwrap();
            ui.settle();
        }
    });
}

/// Else each control would bring a part of the next row into view, to the last record.
#[test]
fn tab_leaves_a_list_whose_controls_are_higher_than_its_rows() {
    gtk_test(|| {
        for align in [Align::Center, Align::Start] {
            // 10 rows are in view, and each Button sticks out of its row.
            let scene = scene_aligned("High", 1_000, 20.0, WidgetKind::Button, Some(align));
            let ui = &scene.ui;
            let user = scene.user();
            let expect = |what: &str, node| {
                wait_until(what, || scene.has_focus(node));
                ui.settle();
            };
            scene.scroll_to(109);
            assert_eq!(scene.position(), 2_000.0);
            let button: gtk4::Widget = ui.widget(scene.row(109).other);
            assert!(button.height() > 20, "{}", button.height());
            ui.app.perform(scene.before, &Action::Focus).unwrap();
            user.press(TAB);
            expect("the List", scene.list);
            for number in 100..110 {
                let row = scene.row(number);
                user.press(TAB);
                expect("the check box", row.check);
                user.press(TAB);
                expect("the button", row.other);
            }
            user.press(TAB);
            expect("what is behind the List", scene.after);
            for number in (100..110).rev() {
                let row = scene.row(number);
                user.shift_press(TAB);
                expect("the button backwards", row.other);
                user.shift_press(TAB);
                expect("the check box backwards", row.check);
            }
            user.shift_press(TAB);
            expect("the List backwards", scene.list);
            assert_eq!(scene.position(), 2_000.0);
            // The same for the core, which scrolls no further than the row.
            let last = scene.row(110).other;
            ui.app.perform(last, &Action::ScrollTo).unwrap();
            ui.settle();
            assert_eq!(scene.position(), 2_020.0);
            ui.app.perform(last, &Action::Focus).unwrap();
            ui.settle();
            assert_eq!(scene.position(), 2_020.0);
            ui.app.destroy(scene.window).unwrap();
            ui.settle();
        }
    });
}

/// A window with a Dialog over it that has a List, a Button and a primary Button.
struct InDialog {
    ui: Ui,
    dialog: NodeId,
    list: NodeId,
    records: Records,
    other: NodeId,
    ok: NodeId,
}

fn in_dialog() -> InDialog {
    let ui = Ui::new();
    let window = ui.window(400.0, 400.0);
    ui.set(window, PropertyId::Title, "owner");
    ui.settle();
    let dialog = ui.app.create(WidgetKind::Dialog).unwrap();
    ui.set(dialog, PropertyId::Title, "with a list");
    let column = ui.add(dialog, WidgetKind::Column, &[]);
    let (list, records) = list_in(&ui, column, 100, 40.0, WidgetKind::Button, None);
    let other = ui.add(column, WidgetKind::Button, &[]);
    let primary = [(PropertyId::Primary, true.into())];
    let ok = ui.add(column, WidgetKind::Button, &primary);
    ui.listen(ok, EventKind::Click);
    ui.app.open(dialog, window).unwrap();
    ui.settle();
    InDialog {
        ui,
        dialog,
        list,
        records,
        other,
        ok,
    }
}

impl InDialog {
    fn has_focus(&self, node: NodeId) -> bool {
        let observed = self.ui.app.observe(node).unwrap();
        observed.is_some_and(|observed| observed.focused)
    }
}

#[test]
fn a_list_that_is_first_in_a_dialog_gets_the_focus_each_time() {
    gtk_test(|| {
        let scene = in_dialog();
        let ui = &scene.ui;
        wait_until("the List", || scene.has_focus(scene.list));
        ui.app.perform(scene.other, &Action::Focus).unwrap();
        ui.settle();
        assert!(!scene.has_focus(scene.list));
        ui.set(scene.dialog, PropertyId::Visible, false);
        ui.settle();
        ui.set(scene.dialog, PropertyId::Visible, true);
        ui.settle();
        wait_until("the List again", || scene.has_focus(scene.list));
    });
}

#[test]
fn enter_in_a_list_of_a_dialog_presses_the_button_that_is_meant() {
    gtk_test(|| {
        let scene = in_dialog();
        let ui = &scene.ui;
        let user = User::at(&ui.gtk_window(scene.dialog));
        let row = scene.records.row(1);
        ui.listen(row.other, EventKind::Click);
        ui.listen(row.check, EventKind::Change);
        let clicked = |node, pressed| {
            ui.app.perform(node, &Action::Focus).unwrap();
            ui.settle();
            user.press(RETURN);
            let mut events = Vec::new();
            wait_until("Enter", || {
                events.extend(ui.take_events());
                !events.is_empty()
            });
            assert_eq!(events, [(pressed, EventKind::Click, None)]);
        };
        // The List and a Checkbox do not take it, a Button in a row does.
        clicked(scene.list, scene.ok);
        clicked(row.check, scene.ok);
        clicked(row.other, row.other);
    });
}

/// The row that the input method composes in is kept while it has the focus: it moves,
/// leaves the view, and what was composed goes with it when its record goes.
#[test]
fn a_composition_survives_what_happens_to_its_row_and_ends_with_it() {
    gtk_test(|| {
        let scene = scene("Composing", 1_000, 40.0, WidgetKind::TextInput);
        let ui = &scene.ui;
        let user = scene.user();
        let compose = |node: NodeId| {
            let entry: gtk4::Entry = ui.widget(node);
            // As a click behind the text: nothing is selected.
            entry.grab_focus_without_selecting();
            entry.set_position(-1);
            ui.settle();
            let inner = entry.delegate().and_downcast::<gtk4::Text>().unwrap();
            let preedit = Rc::new(RefCell::new(String::new()));
            let seen = Rc::clone(&preedit);
            inner.connect_preedit_changed(move |_, now| *seen.borrow_mut() = now.to_owned());
            user.press(DEAD_ACUTE);
            wait_until("the composition", || !preedit.borrow().is_empty());
            preedit
        };
        let composes = |node: NodeId, preedit: &RefCell<String>, expected: &str| {
            assert!(!preedit.borrow().is_empty(), "the composition is gone");
            user.type_text("e");
            wait_until("the composed letter", || {
                ui.value(node, PropertyId::Value) == text(expected)
            });
        };

        let moved = scene.row(3).other;
        let preedit = compose(moved);
        scene.records.first.set(1);
        ui.app.reset_records(scene.list, 999).unwrap();
        ui.settle();
        assert_eq!(scene.row(3).other, moved);
        composes(moved, &preedit, "é");

        let preedit = compose(moved);
        scene.scroll_to(700);
        assert!(ui.app.is_out_of_view(moved).unwrap());
        composes(moved, &preedit, "éé");

        let preedit = compose(moved);
        ui.listen(moved, EventKind::Change);
        ui.take_events();
        scene.records.first.set(500);
        ui.app.reset_records(scene.list, 500).unwrap();
        ui.settle();
        assert!(ui.app.kind(moved).is_err());
        assert!(ui.take_events().is_empty(), "{preedit:?}");
        // Nothing of it reaches another row.
        scene.scroll_to(500);
        let next = scene.row(500).other;
        ui.app.perform(next, &Action::Focus).unwrap();
        ui.settle();
        user.type_text("e");
        wait_until("the letter", || {
            ui.value(next, PropertyId::Value) == text("e")
        });
        assert!(ui.take_events().is_empty());
    });
}

#[test]
fn a_bar_that_takes_room_takes_it_from_the_rows() {
    gtk_test(|| {
        let settings = gtk4::Settings::default().unwrap();
        struct Reset(gtk4::Settings);
        impl Drop for Reset {
            fn drop(&mut self) {
                self.0.set_gtk_overlay_scrolling(true);
            }
        }
        let _reset = Reset(settings.clone());
        let scene = scene("Bar", 1_000, 40.0, WidgetKind::Button);
        let ui = &scene.ui;
        let row = scene.row(1).row;
        let width = |node| ui.app.computed_frame(node).unwrap().unwrap().width;
        // As the control is, and as it cuts the row off.
        let shown = || scene.item(scene.row(1)).width();
        assert_eq!((width(row), shown()), (300.0, 300));
        settings.set_gtk_overlay_scrolling(false);
        ui.settle();
        let room = 300.0 - width(row);
        assert!(room > 5.0, "{room}");
        wait_until("the bar to grow", || f64::from(shown()) == width(row));
        ui.assert_placed(scene.window, &[scene.list]);
        let observed = ui.app.observe(row).unwrap().unwrap();
        assert_eq!(observed.frame.width, width(row));
        // Also without anything to scroll.
        ui.app.reset_records(scene.list, 2).unwrap();
        ui.settle();
        assert_eq!(width(scene.row(1).row), 300.0 - room);
        settings.set_gtk_overlay_scrolling(true);
        ui.settle();
        wait_until("the bar to lie over", || shown() == 300);
        assert_eq!(width(scene.row(1).row), 300.0);
    });
}

#[test]
fn a_list_in_a_scroll_view_scrolls_by_itself_and_with_it() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(300.0, 200.0);
        ui.set(window, PropertyId::Title, "Nested");
        let view = ui.add(window, WidgetKind::ScrollView, &[]);
        let column = ui.add(view, WidgetKind::Column, &[]);
        let high = [(PropertyId::Height, px(150.0))];
        ui.add(column, WidgetKind::Button, &high);
        let (list, records) = list_in(
            &ui,
            column,
            1_000,
            20.0,
            WidgetKind::Button,
            Some(Align::Center),
        );
        ui.add(column, WidgetKind::Button, &high);
        ui.settle();
        let outer: gtk4::ScrolledWindow = ui.widget(view);
        let inner: gtk4::ScrolledWindow = ui.widget(list);
        let positions = || [&outer, &inner].map(|view| view.vadjustment().value());
        let top = |node| {
            let observed = ui.app.observe(node).unwrap().unwrap();
            observed.window_frame.y
        };

        // The wheel over a row scrolls the List, and not what is around it.
        let user = User::at(&ui.gtk_window(window));
        user.point(
            &ui.gtk_window(window),
            &ui.widget::<gtk4::Widget>(records.row(0).other),
        );
        user.turn_wheel();
        wait_until("the wheel", || positions()[1] > 0.0);
        ui.settle();
        assert_eq!(positions()[0], 0.0);
        inner.vadjustment().set_value(0.0);
        ui.settle();

        // The last row of the List that is in view: the outer view shows as much of it as
        // the row does, and the List stays.
        let last = records.row(9);
        ui.app.perform(last.other, &Action::Focus).unwrap();
        ui.settle();
        assert_eq!(positions(), [150.0, 0.0]);
        assert_eq!(top(last.row), 180.0);
        // And the next one scrolls the List alone.
        ui.app
            .perform(records.row(10).other, &Action::Focus)
            .unwrap();
        ui.settle();
        assert_eq!(positions(), [150.0, 20.0]);
        assert_eq!(top(records.row(10).row), 180.0);
    });
}

/// Nothing in it takes the focus, so the ScrollView itself does.
#[test]
fn the_row_whose_scroll_view_has_the_focus_stays() {
    gtk_test(|| {
        let scene = scene("Viewing", 1_000, 40.0, WidgetKind::ScrollView);
        let ui = &scene.ui;
        let row = scene.row(0);
        // Its connection has to last: what it has sent may be dropped with it.
        let user = scene.user();
        ui.app.perform(row.check, &Action::Focus).unwrap();
        ui.settle();
        user.press(TAB);
        wait_until("Tab", || scene.has_focus(row.other));
        scene.scroll_to(500);
        assert!(ui.app.kind(row.other).is_ok(), "the row has gone");
        assert!(scene.has_focus(row.other));
        assert!(!scene.has_focus(scene.list));
    });
}

/// An open menu has the focus of the window. What had it before gets it back, so its row
/// stays until then.
#[test]
fn the_row_with_the_focus_stays_while_a_menu_is_open() {
    gtk_test(|| {
        let scene = scene("Choosing", 1_000, 40.0, WidgetKind::Button);
        let ui = &scene.ui;
        let menu = ui.add(
            scene.window,
            WidgetKind::Menu,
            &[(PropertyId::Text, text("File"))],
        );
        ui.add(
            menu,
            WidgetKind::MenuItem,
            &[(PropertyId::Text, text("Save"))],
        );
        ui.settle();
        let row = scene.row(0);
        let user = scene.user();
        ui.app.perform(row.other, &Action::Focus).unwrap();
        ui.settle();
        let gtk = ui.gtk_window(scene.window);
        let button: gtk4::Widget = ui.widget(row.other);
        let focus = || gtk4::prelude::GtkWindowExt::focus(&gtk);
        user.press(F10);
        wait_until("the menu", || focus().is_some_and(|focus| focus != button));
        ui.settle();
        assert!(scene.has_focus(row.other));
        scene.scroll_to(500);
        assert!(ui.app.kind(row.other).is_ok(), "the row has gone");
        assert!(scene.has_focus(row.other));
        // The menu, and then the bar.
        user.press(ESCAPE);
        wait_until("the focus", || focus().as_ref() == Some(&button));
        // Back in its place it goes as always.
        ui.app.perform(scene.list, &Action::Focus).unwrap();
        ui.settle();
        scene.scroll_to(0);
        scene.scroll_to(500);
        assert!(ui.app.kind(row.other).is_err());
    });
}

/// The keys that scroll a List are its own while it has the focus itself. In a row the
/// control decides, and an item may take that away with its row.
#[test]
fn a_shortcut_finds_the_control_in_the_row() {
    gtk_test(|| {
        let scene = scene("Shortcuts", 1_000, 40.0, WidgetKind::TextInput);
        let ui = &scene.ui;
        let add = |keys: &str| {
            let menu = ui.add(
                scene.window,
                WidgetKind::Menu,
                &[(PropertyId::Text, text(keys))],
            );
            let set = [
                (PropertyId::Text, text(keys)),
                (PropertyId::Shortcut, text(keys)),
            ];
            let item = ui.add(menu, WidgetKind::MenuItem, &set);
            ui.listen(item, EventKind::Click);
            item
        };
        let [end, page, delete] = ["Ctrl+End", "Ctrl+PageDown", "Delete"].map(add);
        ui.settle();
        let user = scene.user();
        let clicks = || -> Vec<NodeId> {
            ui.settle();
            let events = ui.take_events().into_iter();
            let clicks = events.filter(|event| event.1 == EventKind::Click);
            clicks.map(|event| event.0).collect()
        };
        let press_all = |node| {
            ui.app.perform(node, &Action::Focus).unwrap();
            ui.settle();
            user.chord(&[CONTROL], END);
            user.chord(&[CONTROL], PAGE_DOWN);
            user.press(DELETE);
            // Nothing takes this one, so it says that the others are through.
            let is_done = Rc::new(Cell::new(false));
            let done = Rc::clone(&is_done);
            let keys = gtk4::EventControllerKey::new();
            keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
            keys.connect_key_released(move |_, key, _, _| {
                done.set(done.get() || key == gtk4::gdk::Key::F9);
            });
            let gtk = ui.gtk_window(scene.window);
            gtk.add_controller(keys.clone());
            user.press(0xffc6);
            wait_until("the keys", || is_done.get());
            gtk.remove_controller(&keys);
            clicks()
        };
        assert_eq!(press_all(scene.list), [delete]);
        let row = scene.row(0);
        assert_eq!(press_all(row.other), [page]);
        assert_eq!(press_all(row.check), [end, page, delete]);

        // The record with the focus goes, and the next key is as good as this one.
        scene.records.first.set(1);
        ui.app.reset_records(scene.list, 999).unwrap();
        ui.settle();
        assert!(ui.app.kind(row.check).is_err());
        user.press(DELETE);
        wait_until("the key", || !ui.events.borrow().is_empty());
        assert_eq!(clicks(), [delete]);
    });
}
