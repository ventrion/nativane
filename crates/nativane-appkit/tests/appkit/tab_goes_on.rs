//! Where Tab goes on once the control with the focus cannot have it any more: from the
//! place where it was, and the focus is nowhere until then.

use nativane_appkit::objc2_app_kit::NSEventModifierFlags;
use nativane_core::{Align, NodeId, PropertyId, WidgetKind};

use crate::list::list_of;
use crate::native_host::two_fields;
use crate::support::{BACK_TAB, TAB, Ui, handled};

crate::tests![
    tab_goes_on_from_where_the_focus_was,
    every_kind_of_neighbour_is_entered_at_the_right_end,
    in_a_list_it_goes_on_in_the_rows_in_view,
    a_dialog_gives_the_place_back,
    a_view_in_a_native_host_that_had_the_focus_ends_the_place,
];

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
        tab(&self.ui, self.window, is_back);
        self.focused()
    }
}

/// Presses Tab in a window, or Shift and Tab.
fn tab(ui: &Ui, window: NodeId, is_back: bool) {
    match is_back {
        true => ui.press(window, NSEventModifierFlags::Shift, BACK_TAB),
        false => ui.press(window, NSEventModifierFlags::empty(), TAB),
    }
    ui.settle();
}

fn tab_goes_on_from_where_the_focus_was() {
    let scene = Scene::new();
    let ui = &scene.ui;
    ui.settle();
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

/// Where Tab goes from each of some nodes that loses the focus.
struct Ways<'a> {
    ui: &'a Ui,
    window: NodeId,
    nodes: &'a [(&'static str, NodeId)],
    /// From which, and where Shift and Tab go from there, and where Tab does.
    seen: Vec<[&'static str; 3]>,
}

impl Ways<'_> {
    /// Gives a node the focus and takes it away with `lose`.
    fn lose(&mut self, lost: NodeId, lose: impl Fn(bool)) {
        let ui = self.ui;
        let name = |is_it: &dyn Fn(NodeId) -> bool| {
            let mut nodes = self.nodes.iter();
            let found = nodes.find(|(_, node)| is_it(*node));
            found.map_or("nobody", |(name, _)| name)
        };
        let landed = [true, false].map(|is_back| {
            handled(ui.app.focus(lost));
            ui.settle();
            assert!(ui.is_focused(lost));
            lose(true);
            ui.settle();
            assert_eq!(name(&|node| ui.is_focused(node)), "nobody");
            tab(ui, self.window, is_back);
            let landed = name(&|node| ui.is_focused(node));
            lose(false);
            ui.settle();
            landed
        });
        let lost = name(&|node| node == lost);
        self.seen.push([lost, landed[0], landed[1]]);
    }

    fn disable(&mut self, lost: NodeId) {
        let ui = self.ui;
        self.lose(lost, |is_lost| ui.set(lost, PropertyId::Enabled, !is_lost));
    }
}

/// Text fields, at which Tab stops with every setting, and between them what it goes into.
fn every_kind_of_neighbour_is_entered_at_the_right_end() {
    let ui = Ui::new();
    let has_navigation = ui.has_keyboard_navigation();
    let field = || ui.node(WidgetKind::TextInput, &[]);
    let [one, two, four, five, on_page, hidden, last] = [(); 7].map(|()| field());
    let host = ui.node(WidgetKind::NativeHost, &[]);
    let view = ui.node(WidgetKind::ScrollView, &[]);
    let inner = ui.node(WidgetKind::Column, &[]);
    handled(ui.app.append(view, inner));
    handled(ui.app.append(inner, four));
    handled(ui.app.append(inner, five));
    let tabs = ui.node(WidgetKind::Tabs, &[]);
    for (name, field) in [("Page", on_page), ("Other", hidden)] {
        let page = ui.text(WidgetKind::Tab, name);
        handled(ui.app.append(tabs, page));
        handled(ui.app.append(page, field));
    }
    let button = ui.text(WidgetKind::Button, "Button");
    let (window, _) = ui.window(&[one, host, two, view, tabs, button, last]);
    let (around, fields) = two_fields();
    nativane_appkit::attach(&ui.app, host, &around).unwrap();
    ui.settle();

    let nodes = [
        ("one", one),
        ("host", host),
        ("two", two),
        ("view", view),
        ("four", four),
        ("five", five),
        ("tabs", tabs),
        ("field on the page", on_page),
        ("button", button),
        ("last", last),
    ];
    let mut ways = Ways {
        ui: &ui,
        window,
        nodes: &nodes,
        seen: Vec::new(),
    };
    ways.disable(one);
    assert!(fields[0].currentEditor().is_some());
    ways.disable(two);
    // The view in the host loses it, as the application takes it out.
    ways.lose(host, |is_lost| match is_lost {
        true => drop(nativane_appkit::detach(&ui.app, host).unwrap()),
        false => nativane_appkit::attach(&ui.app, host, &around).unwrap(),
    });
    for lost in [four, on_page, button, last] {
        ways.disable(lost);
    }
    // Tab passes over these without the setting.
    let with_setting = |node, or| if has_navigation { node } else { or };
    let wanted = [
        ["one", "last", "host"],
        ["two", "host", "four"],
        ["host", "one", "two"],
        ["four", "two", "five"],
        // Not into the page that is not shown.
        [
            "field on the page",
            with_setting("tabs", "five"),
            with_setting("button", "last"),
        ],
        ["button", "field on the page", "last"],
        // Around at the ends.
        ["last", with_setting("button", "field on the page"), "one"],
    ];
    assert_eq!(ways.seen, wanted);
}

fn in_a_list_it_goes_on_in_the_rows_in_view() {
    let ui = Ui::new();
    let [before, after] = [(); 2].map(|()| ui.node(WidgetKind::TextInput, &[]));
    let (list, records) = list_of(&ui, 1000, 40.0, WidgetKind::TextInput, Align::Center);
    let (window, _) = ui.window(&[before, list, after]);
    ui.settle();
    let scroll_to = |number: usize| {
        let action = nativane_core::Action::ScrollToKey(number.to_string());
        ui.app.perform(list, &action).unwrap();
        ui.settle();
    };
    // Tab reaches the Checkbox in a row with the setting alone.
    let has_navigation = ui.has_keyboard_navigation();
    let first_in = |number: usize| {
        let row = records.row(number);
        if has_navigation { row.check } else { row.other }
    };
    let first = records.row(0);
    let nodes = [
        ("list", list),
        ("check", first.check),
        ("field", first.other),
        ("next row", first_in(1)),
    ];
    let mut ways = Ways {
        ui: &ui,
        window,
        nodes: &nodes,
        seen: Vec::new(),
    };
    ways.disable(first.check);
    ways.disable(first.other);
    let back = if has_navigation { "check" } else { "list" };
    let wanted = [["check", "list", "field"], ["field", back, "next row"]];
    assert_eq!(ways.seen, wanted);
    // The row stays, far above what is in view.
    for is_back in [true, false] {
        let lost = records.row(0).other;
        handled(ui.app.focus(lost));
        ui.settle();
        assert!(ui.is_focused(lost));
        ui.set(lost, PropertyId::Enabled, false);
        ui.settle();
        scroll_to(500);
        let row = ui.app.list_rows(list).unwrap().1.start;
        tab(&ui, window, is_back);
        let target = if is_back { list } else { first_in(row) };
        assert!(ui.is_focused(target), "back: {is_back}");
        scroll_to(0);
        ui.set(records.row(0).other, PropertyId::Enabled, true);
        ui.settle();
    }
    // The List goes with all of it.
    handled(ui.app.focus(records.row(1).check));
    ui.settle();
    handled(ui.app.destroy(list));
    ui.settle();
    tab(&ui, window, true);
    assert!(ui.is_focused(before));
}

fn a_dialog_gives_the_place_back() {
    let scene = Scene::new();
    let ui = &scene.ui;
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
    tab(ui, dialog, false);
    assert!(ui.is_focused(inner[2]));
    handled(ui.app.destroy(dialog));
    ui.wait_for("the Window in front", || {
        ui.native(scene.window).attachedSheet().is_none()
    });
    ui.settle();
    assert_eq!(scene.focused(), "nobody");
    assert_eq!(scene.tab(false), "after");
}

/// The user goes into a view of the application, of which the core learns nothing, and the
/// application takes that away.
fn a_view_in_a_native_host_that_had_the_focus_ends_the_place() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let host = ui.node(WidgetKind::NativeHost, &[]);
    handled(ui.app.append(scene.column, host));
    let (around, inner) = two_fields();
    nativane_appkit::attach(&ui.app, host, &around).unwrap();
    ui.settle();
    let before = scene.fields[1].1;
    handled(ui.app.focus(before));
    ui.settle();
    ui.set(before, PropertyId::Enabled, false);
    ui.settle();
    assert_eq!(scene.focused(), "nobody");
    ui.native(scene.window).makeFirstResponder(Some(&inner[0]));
    ui.pass();
    assert!(inner[0].currentEditor().is_some());
    around.removeFromSuperview();
    ui.settle();
    assert_eq!(scene.focused(), "nobody");
    assert_eq!(scene.tab(false), "first");
}
