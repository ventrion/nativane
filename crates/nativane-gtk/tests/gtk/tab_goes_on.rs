//! Where Tab goes on once the control with the focus cannot have it any more: from the
//! place where it was, and the focus is nowhere until then.

use gtk4::prelude::*;
use nativane_core::{Action, NodeId, PropertyId, Value, WidgetKind};

use crate::list::list_in;
use crate::support::{Ui, gtk_test, key_presses, px, text, wait_until};
use crate::x11::{TAB, User};

/// A window with fields, of which those of one group come and go.
struct Scene {
    ui: Ui,
    window: NodeId,
    column: NodeId,
    /// With their names, in the order of the tree.
    fields: Vec<(&'static str, NodeId)>,
}

/// How a control loses the focus.
type Loss = fn(&Ui, NodeId, NodeId);

const LOSSES: [(&str, Loss); 7] = [
    ("disabled", |ui, lost, _| {
        ui.set(lost, PropertyId::Enabled, false)
    }),
    ("hidden", |ui, lost, _| {
        ui.set(lost, PropertyId::Visible, false)
    }),
    ("destroyed", |ui, lost, _| ui.app.destroy(lost).unwrap()),
    ("disabled around it", |ui, _, group| {
        ui.set(group, PropertyId::Enabled, false)
    }),
    ("hidden around it", |ui, _, group| {
        ui.set(group, PropertyId::Visible, false)
    }),
    ("destroyed around it", |ui, _, group| {
        ui.app.destroy(group).unwrap()
    }),
    ("detached around it", |ui, _, group| {
        ui.app.detach(group).unwrap()
    }),
];

impl Scene {
    fn new() -> Scene {
        let ui = Ui::new();
        let window = ui.window(300.0, 300.0);
        ui.set(window, PropertyId::Title, "Tab goes on");
        let column = ui.add(window, WidgetKind::Column, &[]);
        let fields = ["first", "before", "after", "last"];
        let fields = fields.map(|name| (name, ui.add(column, WidgetKind::TextInput, &[])));
        let fields = fields.to_vec();
        Scene {
            ui,
            window,
            column,
            fields,
        }
    }

    /// The name of the field with the focus.
    fn focused(&self) -> &'static str {
        let has_it = |node: NodeId| self.ui.app.observe(node).unwrap().unwrap().focused;
        let mut fields = self.fields.iter();
        fields
            .find(|(_, node)| has_it(*node))
            .map_or("nobody", |(name, _)| name)
    }

    fn user(&self) -> User {
        User::at(&self.ui.gtk_window(self.window))
    }
}

/// Presses Tab, or Shift and Tab, and says who has the focus then.
fn pressed(scene: &Scene, user: &User, is_back: bool) -> &'static str {
    let keys = key_presses(&scene.ui.gtk_window(scene.window));
    match is_back {
        true => user.shift_press(TAB),
        false => user.press(TAB),
    }
    wait_until("the key", || keys.get() > usize::from(is_back));
    scene.ui.settle();
    scene.focused()
}

#[test]
fn tab_goes_on_from_where_the_focus_was() {
    gtk_test(|| {
        let scene = Scene::new();
        let ui = &scene.ui;
        ui.settle();
        let user = scene.user();
        let mut seen = Vec::new();
        let mut wanted = Vec::new();
        for kind in [WidgetKind::Button, WidgetKind::TextInput] {
            for (how, lose) in LOSSES {
                let mut landed = Vec::new();
                for is_back in [false, true] {
                    let group = ui.app.create(WidgetKind::Column).unwrap();
                    let lost = ui.add(group, kind, &[]);
                    if kind == WidgetKind::Button {
                        ui.set(lost, PropertyId::Text, text("Start"));
                    }
                    ui.app.insert(scene.column, group, 2).unwrap();
                    ui.app.focus(lost).unwrap();
                    ui.settle();
                    lose(ui, lost, group);
                    ui.settle();
                    landed.push(scene.focused());
                    landed.push(pressed(&scene, &user, is_back));
                    if ui.app.kind(group).is_ok() {
                        ui.app.destroy(group).unwrap();
                    }
                    ui.settle();
                }
                wanted.push((kind, how, vec!["nobody", "after", "nobody", "before"]));
                seen.push((kind, how, landed));
            }
        }
        assert_eq!(seen, wanted);
    });
}

/// A window with a Column, in which a user presses Tab.
struct Keys {
    ui: Ui,
    window: NodeId,
    column: NodeId,
}

impl Keys {
    fn new() -> Keys {
        let ui = Ui::new();
        let window = ui.window(400.0, 600.0);
        ui.set(window, PropertyId::Title, "Tab goes on");
        let column = ui.add(window, WidgetKind::Column, &[]);
        Keys { ui, window, column }
    }

    fn add(&self, kind: WidgetKind, set: &[(PropertyId, Value)]) -> NodeId {
        self.ui.add(self.column, kind, set)
    }

    fn has_focus(&self, node: NodeId) -> bool {
        let observed = self.ui.app.observe(node).unwrap();
        observed.is_some_and(|observed| observed.focused)
    }

    /// Gives a node the focus and takes it away with `lose`, and looks where Shift and
    /// Tab go from there, and where Tab does.
    #[track_caller]
    fn expect(&self, lost: NodeId, lose: impl Fn(bool), back: NodeId, forward: NodeId) {
        let user = User::at(&self.ui.gtk_window(self.window));
        for (is_back, target) in [(true, back), (false, forward)] {
            self.ui.app.focus(lost).unwrap();
            self.ui.settle();
            lose(true);
            self.ui.settle();
            assert!(!self.has_focus(lost));
            match is_back {
                true => user.shift_press(TAB),
                false => user.press(TAB),
            }
            wait_until("the one where Tab goes", || self.has_focus(target));
            lose(false);
            self.ui.settle();
        }
    }

    #[track_caller]
    fn disabled(&self, lost: NodeId, back: NodeId, forward: NodeId) {
        let lose = |is_lost: bool| self.ui.set(lost, PropertyId::Enabled, !is_lost);
        self.expect(lost, lose, back, forward);
    }
}

#[test]
fn every_kind_of_neighbour_is_entered_at_the_right_end() {
    gtk_test(|| {
        let keys = Keys::new();
        let ui = &keys.ui;
        // Its Menus are no place for Tab.
        let file = ui.add(keys.window, WidgetKind::Menu, &[]);
        ui.set(file, PropertyId::Text, "File");
        ui.add(
            file,
            WidgetKind::MenuItem,
            &[(PropertyId::Text, text("Open"))],
        );
        let button = |name| keys.add(WidgetKind::Button, &[(PropertyId::Text, text(name))]);
        let options = ["One", "Two"].map(str::to_owned).to_vec();
        let options = Value::Strings(options.into());
        let high = (PropertyId::Height, px(60.0));
        // It scrolls and holds nothing that takes the focus.
        let read = keys.add(WidgetKind::ScrollView, std::slice::from_ref(&high));
        let long = ui.add(read, WidgetKind::Label, &[]);
        ui.set(long, PropertyId::Text, "a long text ".repeat(100).as_str());
        let one = button("One");
        let radios = keys.add(WidgetKind::RadioGroup, &[(PropertyId::Options, options)]);
        let two = button("Two");
        let host = keys.add(WidgetKind::NativeHost, &[]);
        let three = button("Three");
        let view = keys.add(WidgetKind::ScrollView, &[high]);
        let inner = ui.add(view, WidgetKind::Column, &[]);
        let [four, five] = [(); 2].map(|()| ui.add(inner, WidgetKind::TextInput, &[]));
        let tabs = keys.add(WidgetKind::Tabs, &[]);
        let mut fields = Vec::new();
        for name in ["Page", "Other"] {
            let page = ui.add(tabs, WidgetKind::Tab, &[(PropertyId::Text, text(name))]);
            fields.push(ui.add(page, WidgetKind::TextInput, &[]));
        }
        let table = keys.add(WidgetKind::Table, &[(PropertyId::Height, px(60.0))]);
        ui.add(table, WidgetKind::TableColumn, &[]);
        let last = button("Last");
        let around = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        let entries = [gtk4::Entry::new(), gtk4::Entry::new()];
        entries.iter().for_each(|entry| around.append(entry));
        nativane_gtk::attach(&ui.app, host, &around).unwrap();
        ui.settle();

        keys.disabled(one, read, radios);
        keys.disabled(two, radios, host);
        assert!(entries[0].has_focus() || entries[0].focus_child().is_some());
        keys.disabled(three, host, four);
        keys.disabled(radios, one, two);
        // The widget in the host loses it, as the application takes it out.
        let take_out = |is_lost: bool| match is_lost {
            true => drop(nativane_gtk::detach(&ui.app, host).unwrap()),
            false => nativane_gtk::attach(&ui.app, host, &around).unwrap(),
        };
        keys.expect(host, take_out, two, three);
        // Not the view around it, as something else in it takes the focus.
        keys.disabled(four, three, five);
        ui.app.destroy(five).unwrap();
        keys.disabled(four, view, tabs);
        // Not into the page that is not shown.
        keys.disabled(fields[0], tabs, table);
        keys.disabled(table, fields[0], last);
        // Around at the ends.
        keys.disabled(last, table, read);
    });
}

#[test]
fn in_a_list_it_goes_on_in_the_rows_in_view() {
    gtk_test(|| {
        let keys = Keys::new();
        let ui = &keys.ui;
        let before = keys.add(WidgetKind::TextInput, &[]);
        let button = WidgetKind::Button;
        let (list, records) = list_in(ui, keys.column, 1000, 40.0, button, None);
        let after = keys.add(WidgetKind::TextInput, &[]);
        ui.settle();
        let scroll_to = |number: usize| {
            let action = Action::ScrollToKey(number.to_string());
            ui.app.perform(list, &action).unwrap();
            ui.settle();
        };
        let first = records.row(0);
        keys.disabled(first.check, list, first.other);
        keys.disabled(records.row(4).other, records.row(4).check, after);
        // The row stays, far above what is in view.
        let user = User::at(&ui.gtk_window(keys.window));
        for is_back in [true, false] {
            let lost = records.row(0).other;
            ui.app.focus(lost).unwrap();
            ui.settle();
            assert!(keys.has_focus(lost));
            ui.set(lost, PropertyId::Enabled, false);
            ui.settle();
            scroll_to(500);
            match is_back {
                true => user.shift_press(TAB),
                false => user.press(TAB),
            }
            let row = ui.app.list_rows(list).unwrap().1.start;
            let target = if is_back {
                list
            } else {
                records.row(row).check
            };
            wait_until("the next in view", || keys.has_focus(target));
            scroll_to(0);
            ui.set(records.row(0).other, PropertyId::Enabled, true);
            ui.settle();
        }
        // The List goes with all of it.
        ui.app.focus(records.row(1).check).unwrap();
        ui.settle();
        ui.app.destroy(list).unwrap();
        ui.settle();
        User::at(&ui.gtk_window(keys.window)).shift_press(TAB);
        wait_until("the field before", || keys.has_focus(before));
    });
}

#[test]
fn a_dialog_gives_the_place_back() {
    gtk_test(|| {
        let scene = Scene::new();
        let ui = &scene.ui;
        let before = scene.fields[1].1;
        ui.app.focus(before).unwrap();
        ui.settle();
        ui.set(before, PropertyId::Enabled, false);
        ui.settle();
        let dialog = ui.app.create(WidgetKind::Dialog).unwrap();
        ui.set(dialog, PropertyId::Title, "Dialog");
        let column = ui.add(dialog, WidgetKind::Column, &[]);
        let inner = [(); 3].map(|()| ui.add(column, WidgetKind::TextInput, &[]));
        ui.app.open(dialog, scene.window).unwrap();
        ui.settle();
        ui.app.focus(inner[1]).unwrap();
        ui.settle();
        ui.set(inner[1], PropertyId::Visible, false);
        ui.settle();
        User::at(&ui.gtk_window(dialog)).press(TAB);
        let has_focus = |node| ui.app.observe(node).unwrap().is_some_and(|o| o.focused);
        wait_until("the third in the Dialog", || has_focus(inner[2]));
        ui.app.destroy(dialog).unwrap();
        ui.settle();
        assert_eq!(scene.focused(), "nobody");
        assert_eq!(pressed(&scene, &scene.user(), false), "after");
    });
}
