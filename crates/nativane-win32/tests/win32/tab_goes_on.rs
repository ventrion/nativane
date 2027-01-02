//! Where Tab goes on once the control with the focus cannot have it any more: from the
//! place where it was, and the focus is nowhere until then.

use nativane_core::{Action, Align, NodeId, PropertyId, Value, WidgetKind};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_SHIFT, VK_TAB};

use crate::common::list::scene;
use crate::common::scrolling::px;
use crate::native_host::two_fields;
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
        tab(&self.ui, is_back);
        self.focused()
    }
}

/// Presses Tab, or Shift and Tab, until a window has got it.
fn tab(ui: &Ui, is_back: bool) {
    // SAFETY: takes a number. The lowest bit changes with each press that this thread has
    // taken out of its queue, and the highest says that the key is down.
    let state = || unsafe { GetKeyState(VK_TAB.0.into()) };
    let before = state() & 1;
    press(if is_back { &[VK_SHIFT] } else { &[] }, VK_TAB);
    ui.wait_for("the key", || state() == before ^ 1);
    ui.settle();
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

/// Gives a node the focus and takes it away with `lose`, and looks where Shift and Tab go
/// from there, and where Tab does.
#[track_caller]
fn expect(ui: &Ui, lost: NodeId, lose: impl Fn(bool), back: NodeId, forward: NodeId) {
    for (is_back, target) in [(true, back), (false, forward)] {
        handled(ui.app.focus(lost));
        ui.settle();
        assert!(ui.is_focused(lost));
        lose(true);
        ui.settle();
        assert!(!ui.is_focused(lost));
        tab(ui, is_back);
        assert!(ui.is_focused(target), "back: {is_back}");
        lose(false);
        ui.settle();
    }
}

#[track_caller]
fn disabled(ui: &Ui, lost: NodeId, back: NodeId, forward: NodeId) {
    let lose = |is_lost: bool| ui.set(lost, PropertyId::Enabled, !is_lost);
    expect(ui, lost, lose, back, forward);
}

#[test]
fn every_kind_of_neighbour_is_entered_at_the_right_end() {
    let ui = Ui::new();
    let high = (PropertyId::Height, px(60.0));
    let add = |parent, kind, set: &[(PropertyId, Value)]| {
        let node = ui.node(kind, set);
        handled(ui.app.append(parent, node));
        node
    };
    // It scrolls and holds nothing that takes the focus.
    let read = ui.node(WidgetKind::ScrollView, std::slice::from_ref(&high));
    let long = "a long text ".repeat(200);
    add(
        read,
        WidgetKind::Label,
        &[(PropertyId::Text, long.as_str().into())],
    );
    let [one, two, three, last] =
        ["One", "Two", "Three", "Last"].map(|t| ui.text(WidgetKind::Button, t));
    let options = ["One", "Two"].map(str::to_owned).to_vec();
    let options = Value::Strings(options.into());
    let radios = ui.node(WidgetKind::RadioGroup, &[(PropertyId::Options, options)]);
    let host = ui.node(WidgetKind::NativeHost, &[]);
    let view = ui.node(WidgetKind::ScrollView, &[high]);
    let inner = add(view, WidgetKind::Column, &[]);
    let [four, five] = [(); 2].map(|()| add(inner, WidgetKind::TextInput, &[]));
    add(
        inner,
        WidgetKind::Label,
        &[(PropertyId::Text, "one\ntwo\nthree\nfour\nfive\nsix".into())],
    );
    let tabs = ui.node(WidgetKind::Tabs, &[]);
    let fields = ["Page", "Other"].map(|name| {
        let page = add(tabs, WidgetKind::Tab, &[(PropertyId::Text, name.into())]);
        add(page, WidgetKind::TextInput, &[])
    });
    let table = ui.node(WidgetKind::Table, &[(PropertyId::Height, px(60.0))]);
    add(table, WidgetKind::TableColumn, &[]);
    let all = [read, one, radios, two, host, three, view, tabs, table, last];
    let (window, _) = ui.window(&all);
    let (around, _) = two_fields();
    nativane_win32::attach(&ui.app, host, around).unwrap();
    ui.settle();
    bring_to_front(&ui, window);

    disabled(&ui, one, read, radios);
    disabled(&ui, two, radios, host);
    disabled(&ui, three, host, four);
    disabled(&ui, radios, one, two);
    // The window in the host loses it, as the application takes it out.
    let take_out = |is_lost: bool| match is_lost {
        true => drop(nativane_win32::detach(&ui.app, host).unwrap()),
        false => nativane_win32::attach(&ui.app, host, around).unwrap(),
    };
    expect(&ui, host, take_out, two, three);
    // Not the view around it, as something else in it takes the focus.
    disabled(&ui, four, three, five);
    handled(ui.app.destroy(five));
    disabled(&ui, four, view, tabs);
    // Not into the page that is not shown.
    disabled(&ui, fields[0], tabs, table);
    disabled(&ui, table, fields[0], last);
    // Around at the ends.
    disabled(&ui, last, table, read);
}

#[test]
fn in_a_list_it_goes_on_in_the_rows_in_view() {
    let ui = Ui::new();
    let scene = scene(&ui, 1000, 40.0, WidgetKind::Button, Align::Center);
    bring_to_front(&ui, scene.window);
    let scroll_to = |number: usize| {
        let action = Action::ScrollToKey(number.to_string());
        ui.app.perform(scene.list, &action).unwrap();
        ui.settle();
    };
    let first = scene.row(0);
    disabled(&ui, first.check, scene.list, first.other);
    disabled(&ui, first.other, first.check, scene.row(1).check);
    // The row stays, far above what is in view.
    for is_back in [true, false] {
        let lost = scene.row(0).other;
        handled(ui.app.focus(lost));
        ui.settle();
        ui.set(lost, PropertyId::Enabled, false);
        ui.settle();
        scroll_to(500);
        let row = ui.app.list_rows(scene.list).unwrap().1.start;
        tab(&ui, is_back);
        let target = if is_back {
            scene.list
        } else {
            scene.row(row).check
        };
        assert!(ui.is_focused(target), "back: {is_back}");
        scroll_to(0);
    }
    // The List goes with all of it.
    handled(ui.app.focus(scene.row(1).check));
    ui.settle();
    handled(ui.app.destroy(scene.list));
    ui.settle();
    tab(&ui, true);
    assert!(ui.is_focused(scene.before));
}

#[test]
fn a_dialog_gives_the_place_back() {
    let scene = Scene::new();
    let ui = &scene.ui;
    ui.settle();
    bring_to_front(ui, scene.window);
    let before = scene.fields[1].1;
    handled(ui.app.focus(before));
    ui.settle();
    ui.set(before, PropertyId::Enabled, false);
    ui.settle();
    let dialog = ui.node(WidgetKind::Dialog, &[]);
    let column = ui.node(WidgetKind::Column, &[]);
    handled(ui.app.append(dialog, column));
    let inner = [(); 3].map(|()| ui.node(WidgetKind::TextInput, &[]));
    for field in inner {
        handled(ui.app.append(column, field));
    }
    handled(ui.app.open(dialog, scene.window));
    ui.wait_for("the focus in the Dialog", || ui.is_focused(inner[0]));
    handled(ui.app.focus(inner[1]));
    ui.settle();
    ui.set(inner[1], PropertyId::Visible, false);
    ui.settle();
    tab(ui, false);
    assert!(ui.is_focused(inner[2]));
    handled(ui.app.destroy(dialog));
    ui.settle();
    assert_eq!(scene.focused(), "nobody");
    assert_eq!(scene.tab(false), "after");
}
