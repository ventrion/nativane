//! Who has the focus. The backend also answers that alone, for the core, which asks it for
//! every node in a row of a List: each call of `observe` in these tests checks that the
//! two agree.

use gtk4::prelude::*;
use nativane_core::{Action, NodeId, PropertyId, ScrollAxis, Value, WidgetKind};

use crate::support::{Ui, gtk_test, px, text, wait_until};
use crate::table::Names;
use crate::x11::{ESCAPE, SPACE, User};

/// A window with a control of every kind.
struct Scene {
    ui: Ui,
    /// All nodes, the window first.
    all: Vec<NodeId>,
}

impl Scene {
    fn add(&mut self, parent: NodeId, kind: WidgetKind) -> NodeId {
        let node = self.ui.add(parent, kind, &[]);
        self.all.push(node);
        node
    }

    /// The nodes that have the focus. Every node is asked.
    fn focused(&self) -> Vec<NodeId> {
        let has_it = |node: &NodeId| {
            let observed = self.ui.app.observe(*node).unwrap();
            observed.is_some_and(|observed| observed.focused)
        };
        self.all.iter().copied().filter(has_it).collect()
    }

    #[track_caller]
    fn expect(&self, focused: &[NodeId]) {
        self.ui.settle();
        let kinds = |nodes: &[NodeId]| {
            let kind = |node: &NodeId| (self.ui.app.kind(*node).unwrap(), *node);
            nodes.iter().map(kind).collect::<Vec<_>>()
        };
        assert_eq!(kinds(&self.focused()), kinds(focused));
    }
}

#[test]
fn has_focus_says_what_observe_says_for_every_kind() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(400.0, 900.0);
        ui.set(window, PropertyId::Title, "Focus");
        let mut scene = Scene {
            ui,
            all: vec![window],
        };
        let column = scene.add(window, WidgetKind::Column);
        let row = scene.add(column, WidgetKind::Row);
        scene.add(row, WidgetKind::Label);
        scene.add(row, WidgetKind::Separator);
        scene.add(row, WidgetKind::ProgressBar);
        let button = scene.add(row, WidgetKind::Button);
        let check = scene.add(column, WidgetKind::Checkbox);
        let toggle = scene.add(column, WidgetKind::Toggle);
        let input = scene.add(column, WidgetKind::TextInput);
        let select = scene.add(column, WidgetKind::Select);
        let radios = scene.add(column, WidgetKind::RadioGroup);
        let slider = scene.add(column, WidgetKind::Slider);
        let host = scene.add(column, WidgetKind::NativeHost);
        let table = scene.add(column, WidgetKind::Table);
        scene.add(table, WidgetKind::TableColumn);
        let list = scene.add(column, WidgetKind::List);
        // One with a control, which alone has the focus, and one with a text.
        let view = scene.add(column, WidgetKind::ScrollView);
        let inner = scene.add(view, WidgetKind::Button);
        let read = scene.add(column, WidgetKind::ScrollView);
        let long = scene.add(read, WidgetKind::Label);
        let ui = &scene.ui;
        for node in [table, list, view] {
            ui.set(node, PropertyId::Height, px(80.0));
        }
        let options = ["One", "Two"].map(str::to_owned).to_vec();
        ui.set(
            select,
            PropertyId::Options,
            Value::Strings(options.clone().into()),
        );
        ui.set(radios, PropertyId::Options, Value::Strings(options.into()));
        ui.set(long, PropertyId::Text, "a long line ".repeat(30).as_str());
        ui.set(read, PropertyId::Axis, ScrollAxis::Horizontal);
        let names = Names::default();
        names
            .all
            .borrow_mut()
            .extend(["a".to_owned(), "b".to_owned()]);
        ui.app.set_records(table, 2, names).unwrap();
        let entry = gtk4::Entry::new();
        let around = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        around.append(&entry);
        nativane_gtk::attach(&ui.app, host, &around).unwrap();
        ui.settle();

        let controls = [
            button, check, toggle, input, select, radios, slider, host, table, list, inner,
        ];
        for node in controls {
            ui.app.perform(node, &Action::Focus).unwrap();
            scene.expect(&[node]);
        }
        // Itself, and not what is around it.
        ui.widget::<gtk4::ScrolledWindow>(read).grab_focus();
        scene.expect(&[read]);
        // The widget of the application, not what is around it.
        entry.grab_focus();
        scene.expect(&[host]);

        // An open list of a Select.
        let user = User::at(&ui.gtk_window(window));
        ui.app.perform(select, &Action::Focus).unwrap();
        ui.settle();
        user.press(SPACE);
        let is_in_list = || {
            let focus = GtkWindowExt::focus(&ui.gtk_window(window));
            focus.is_some_and(|focus| focus.ancestor(gtk4::Popover::static_type()).is_some())
        };
        wait_until("the list", is_in_list);
        scene.expect(&[select]);
        user.press(ESCAPE);
        wait_until("the list to close", || !is_in_list());
        ui.app.perform(button, &Action::Focus).unwrap();
        ui.settle();

        // Its window is left, and keeps the focus.
        user.go_elsewhere();
        wait_until("the window to be left", || {
            !ui.gtk_window(window).is_active()
        });
        scene.expect(&[button]);

        // Behind a Dialog, and in one.
        let dialog = ui.app.create(WidgetKind::Dialog).unwrap();
        ui.set(dialog, PropertyId::Title, "In front");
        let text_of_ok = [(PropertyId::Text, text("OK"))];
        let ok = ui.add(dialog, WidgetKind::Button, &text_of_ok);
        ui.app.open(dialog, window).unwrap();
        ui.settle();
        scene.all.extend([dialog, ok]);
        scene.expect(&[ok]);
    });
}
