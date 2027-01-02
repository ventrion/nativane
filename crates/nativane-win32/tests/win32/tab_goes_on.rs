//! Where Tab goes on once the control with the focus cannot have it any more: from the
//! place where it was, and the focus is nowhere until then.

use nativane_core::{Action, Align, NodeId, PropertyId, Value, WidgetKind};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{VK_SHIFT, VK_TAB};

use crate::around::focus;
use crate::common::list::scene;
use crate::common::scrolling::px;
use crate::native_host::{destroy, tab_field, two_fields};
use crate::support::{Ui, content, handled};
use crate::user::{bring_to_front, click, press};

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

    /// Presses Tab, or Shift and Tab, while nobody has the focus, and says who has the focus then.
    fn tab(&self, is_back: bool) -> &'static str {
        tab(&self.ui, self.window, is_back);
        self.focused()
    }
}

/// Presses Tab, or Shift and Tab, while nothing has the focus, until something has it.
#[track_caller]
fn tab(ui: &Ui, window: NodeId, is_back: bool) {
    assert_eq!(focus(), ui.handle(window), "the window has the keys");
    press(if is_back { &[VK_SHIFT] } else { &[] }, VK_TAB);
    ui.wait_for("the focus somewhere", || focus() != ui.handle(window));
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
    let long = "a line\n".repeat(20);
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

    let nodes = [
        ("read", read),
        ("one", one),
        ("radios", radios),
        ("two", two),
        ("host", host),
        ("three", three),
        ("view", view),
        ("four", four),
        ("five", five),
        ("tabs", tabs),
        ("field on the page", fields[0]),
        ("table", table),
        ("last", last),
    ];
    let mut ways = Ways {
        ui: &ui,
        window,
        nodes: &nodes,
        seen: Vec::new(),
    };
    for lost in [one, two, three, radios] {
        ways.disable(lost);
    }
    // The window in the host loses it, as the application takes it out.
    ways.lose(host, |is_lost| match is_lost {
        true => drop(nativane_win32::detach(&ui.app, host).unwrap()),
        false => nativane_win32::attach(&ui.app, host, around).unwrap(),
    });
    ways.disable(four);
    ui.set(five, PropertyId::Visible, false);
    for lost in [four, fields[0], table, last] {
        ways.disable(lost);
    }
    let wanted = [
        ["one", "read", "radios"],
        ["two", "radios", "host"],
        ["three", "host", "four"],
        ["radios", "one", "two"],
        ["host", "two", "three"],
        // Not the view around it, as something else in it takes the focus.
        ["four", "three", "five"],
        ["four", "view", "tabs"],
        // Not into the page that is not shown.
        ["field on the page", "tabs", "table"],
        ["table", "field on the page", "last"],
        // Around at the ends.
        ["last", "table", "read"],
    ];
    assert_eq!(ways.seen, wanted);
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
    let nodes = [
        ("list", scene.list),
        ("check", first.check),
        ("button", first.other),
        ("next row", scene.row(1).check),
    ];
    let mut ways = Ways {
        ui: &ui,
        window: scene.window,
        nodes: &nodes,
        seen: Vec::new(),
    };
    ways.disable(first.check);
    ways.disable(first.other);
    let wanted = [["check", "list", "button"], ["button", "check", "next row"]];
    assert_eq!(ways.seen, wanted);
    // The row stays, far above what is in view.
    for is_back in [true, false] {
        let lost = scene.row(0).other;
        handled(ui.app.focus(lost));
        ui.settle();
        assert!(ui.is_focused(lost));
        ui.set(lost, PropertyId::Enabled, false);
        ui.settle();
        scroll_to(500);
        let row = ui.app.list_rows(scene.list).unwrap().1.start;
        tab(&ui, scene.window, is_back);
        let target = if is_back {
            scene.list
        } else {
            scene.row(row).check
        };
        assert!(ui.is_focused(target), "back: {is_back}");
        scroll_to(0);
        ui.set(scene.row(0).other, PropertyId::Enabled, true);
        ui.settle();
    }
    // The List goes with all of it.
    handled(ui.app.focus(scene.row(1).check));
    ui.settle();
    handled(ui.app.destroy(scene.list));
    ui.settle();
    tab(&ui, scene.window, true);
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
    tab(ui, dialog, false);
    assert!(ui.is_focused(inner[2]));
    handled(ui.app.destroy(dialog));
    ui.settle();
    assert_eq!(scene.focused(), "nobody");
    assert_eq!(scene.tab(false), "after");
}

/// The last control that Tab stops at takes that key for itself, and is not the one that the
/// user has pressed it in.
#[test]
fn a_field_at_the_end_in_which_tab_is_typed_does_not_get_the_key() {
    for is_back in [false, true] {
        let ui = Ui::new();
        let other = ui.text(WidgetKind::Button, "Other");
        let host = ui.node(WidgetKind::NativeHost, &[]);
        let save = ui.text(WidgetKind::Button, "Save");
        let (window, column) = ui.window(&match is_back {
            false => [other, host, save],
            true => [save, host, other],
        });
        let field = tab_field("text");
        nativane_win32::attach(&ui.app, host, field).unwrap();
        ui.settle();
        bring_to_front(&ui, window);
        let lose = || {
            handled(ui.app.focus(save));
            ui.settle();
            assert!(ui.is_focused(save));
            ui.set(save, PropertyId::Enabled, false);
            ui.settle();
        };
        // Around, to the other end.
        lose();
        tab(&ui, window, is_back);
        assert_eq!(
            (ui.is_focused(other), content(field)),
            (true, "text".into())
        );
        // There it is the only one.
        ui.set(save, PropertyId::Enabled, true);
        handled(ui.app.detach(other));
        lose();
        tab(&ui, window, is_back);
        assert_eq!((focus(), content(field)), (field, "text".into()));
        // The application needs it no more.
        handled(ui.app.append(column, other));
        ui.settle();
    }
}

/// The user goes into a window of the application, of which the core learns nothing, and the
/// application takes that away.
#[test]
fn a_click_into_a_native_host_ends_the_place() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let host = ui.node(WidgetKind::NativeHost, &[]);
    handled(ui.app.append(scene.column, host));
    let (around, inner) = two_fields();
    nativane_win32::attach(&ui.app, host, around).unwrap();
    ui.settle();
    bring_to_front(ui, scene.window);
    let before = scene.fields[1].1;
    handled(ui.app.focus(before));
    ui.settle();
    ui.set(before, PropertyId::Enabled, false);
    ui.settle();
    assert_eq!(scene.focused(), "nobody");
    click(inner[0], 1);
    ui.wait_for("the focus in the host", || focus() == inner[0]);
    destroy(around);
    ui.settle();
    assert_eq!(scene.tab(false), "first");
}
