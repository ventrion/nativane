//! Lists with real controls in their rows: where these are, also at the end of more pixels
//! than GTK counts, and what the keyboard and the wheel do. What the rows are is tested
//! without a screen, in the crate `nativane` and the conformance suite.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

use gtk4::prelude::*;
use nativane_core::{
    Action, Application, EventKind, NodeId, PropertyId, RowSource, SignalId, UsageError, Value,
    WidgetKind,
};

use crate::appearance::relation;
use crate::support::{Ui, gtk_test, px, text, wait_until};
use crate::x11::{DOWN, END, HOME, PAGE_DOWN, PAGE_UP, SPACE, TAB, UP, User};

/// The nodes of a row: a Row with a Checkbox and another control.
#[derive(Clone, Copy)]
struct Nodes {
    row: NodeId,
    check: NodeId,
    other: NodeId,
}

struct Source {
    first: Rc<Cell<usize>>,
    kind: WidgetKind,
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
        let check = add(row, WidgetKind::Checkbox, &[(PropertyId::Text, name)]);
        let other = add(row, self.kind, &[]);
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
    first: Rc<Cell<usize>>,
    built: Rc<RefCell<Vec<(usize, Nodes)>>>,
}

fn scene(title: &str, count: usize, height: f64, kind: WidgetKind) -> Scene {
    let ui = Ui::new();
    let window = ui.window(300.0, 300.0);
    ui.set(window, PropertyId::Title, title);
    let column = ui.add(window, WidgetKind::Column, &[]);
    let before = ui.add(column, WidgetKind::Button, &[]);
    let size = [
        (PropertyId::RowHeight, px(height)),
        (PropertyId::Height, px(200.0)),
        (PropertyId::Width, px(300.0)),
    ];
    let list = ui.add(column, WidgetKind::List, &size);
    let after = ui.add(column, WidgetKind::Button, &[]);
    let (first, built): (Rc<Cell<usize>>, Rc<RefCell<_>>) = Default::default();
    let source = Source {
        first: Rc::clone(&first),
        kind,
        built: Rc::clone(&built),
    };
    ui.app.set_list_records(list, count, source).unwrap();
    ui.settle();
    Scene {
        ui,
        window,
        before,
        list,
        after,
        first,
        built,
    }
}

impl Scene {
    /// The row of the record with this number that was built last.
    fn row(&self, number: usize) -> Nodes {
        let built = self.built.borrow();
        let mut rows = built.iter().rev();
        rows.find(|(n, _)| *n == number).expect("the row").1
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
        scene.first.set(1);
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
                scene.first.set(500);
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
