//! Where Tab goes on once the control with the focus cannot have it any more: from the
//! place where it was, and the focus is nowhere until then.

use nativane_core::{NodeId, PropertyId, WidgetKind};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_SHIFT, VK_TAB};

use crate::support::{Ui, handled};
use crate::user::{bring_to_front, press};

/// A window with fields, and between them a group that comes and goes.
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
    ("destroyed", |ui, lost, _| handled(ui.app.destroy(lost))),
    ("disabled around it", |ui, _, group| {
        ui.set(group, PropertyId::Enabled, false)
    }),
    ("hidden around it", |ui, _, group| {
        ui.set(group, PropertyId::Visible, false)
    }),
    ("destroyed around it", |ui, _, group| {
        handled(ui.app.destroy(group))
    }),
    ("detached around it", |ui, _, group| {
        handled(ui.app.detach(group))
    }),
];

impl Scene {
    fn new() -> Scene {
        let ui = Ui::new();
        let fields = ["first", "before", "after", "last"];
        let fields = fields.map(|name| (name, ui.node(WidgetKind::TextInput, &[])));
        let (window, column) = ui.window(&fields.map(|(_, field)| field));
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
        let mut fields = self.fields.iter();
        let focused = fields.find(|(_, node)| self.ui.is_focused(*node));
        focused.map_or("nobody", |(name, _)| name)
    }

    /// Presses Tab, or Shift and Tab, and says who has the focus then.
    fn tab(&self, is_back: bool) -> &'static str {
        // SAFETY: takes a number. The lowest bit changes with each press that this thread
        // has taken out of its queue, and the highest says that the key is down.
        let state = || unsafe { GetKeyState(VK_TAB.0.into()) };
        let before = state() & 1;
        press(if is_back { &[VK_SHIFT] } else { &[] }, VK_TAB);
        self.ui.wait_for("the key", || state() == before ^ 1);
        self.ui.settle();
        self.focused()
    }
}

#[test]
fn tab_goes_on_from_where_the_focus_was() {
    let scene = Scene::new();
    let ui = &scene.ui;
    ui.settle();
    bring_to_front(ui, scene.window);
    let mut seen = Vec::new();
    let mut wanted = Vec::new();
    for kind in [WidgetKind::Button, WidgetKind::TextInput] {
        for (how, lose) in LOSSES {
            let mut landed = Vec::new();
            for is_back in [false, true] {
                let group = ui.node(WidgetKind::Column, &[]);
                let lost = match kind {
                    WidgetKind::Button => ui.text(kind, "Start"),
                    _ => ui.node(kind, &[]),
                };
                handled(ui.app.append(group, lost));
                handled(ui.app.insert(scene.column, group, 2));
                handled(ui.app.focus(lost));
                ui.settle();
                lose(ui, lost, group);
                ui.settle();
                landed.push(scene.focused());
                landed.push(scene.tab(is_back));
                if ui.app.kind(group).is_ok() {
                    handled(ui.app.destroy(group));
                }
                ui.settle();
            }
            wanted.push((kind, how, vec!["nobody", "after", "nobody", "before"]));
            seen.push((kind, how, landed));
        }
    }
    assert_eq!(seen, wanted);
}
