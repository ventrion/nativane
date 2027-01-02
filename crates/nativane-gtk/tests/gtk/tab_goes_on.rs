//! Where Tab goes on once the control with the focus cannot have it any more: from the
//! place where it was, and the focus is nowhere until then.

use nativane_core::{Action, NodeId, PropertyId, WidgetKind};

use crate::support::{Ui, gtk_test, text, wait_until};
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
    let keys = crate::support::key_presses(&scene.ui.gtk_window(scene.window));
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
                    ui.app.perform(lost, &Action::Focus).unwrap();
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
