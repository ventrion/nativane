//! Where Tab goes on once the control with the focus cannot have it any more: from the
//! place where it was, and the focus is nowhere until then.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use nativane_core::{
    Application, NodeId, PropertyId, RowSource, SignalId, Size, UsageError, Value, WidgetKind,
};
use nativane_headless::StandIn;

use crate::support::{Ui, length, number};

/// A window with nodes that have names.
struct Scene {
    ui: Ui,
    window: NodeId,
    column: NodeId,
    names: RefCell<Vec<(&'static str, NodeId)>>,
}

impl Scene {
    fn new() -> Scene {
        let ui = Ui::new();
        let window = ui.window(300.0, 400.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let names = RefCell::default();
        Scene {
            ui,
            window,
            column,
            names,
        }
    }

    /// Fields between which there is a group with a Button, the one that is lost.
    fn with_a_group() -> Scene {
        let scene = Scene::new();
        let column = scene.column;
        scene.add(column, WidgetKind::TextInput, "first");
        scene.add(column, WidgetKind::TextInput, "before");
        let group = scene.add(column, WidgetKind::Column, "group");
        scene.add(group, WidgetKind::Button, "lost");
        scene.add(column, WidgetKind::TextInput, "behind");
        scene.add(column, WidgetKind::TextInput, "last");
        scene
    }

    fn add(&self, parent: NodeId, kind: WidgetKind, name: &'static str) -> NodeId {
        let node = self.ui.add(parent, kind, &[]);
        self.names.borrow_mut().push((name, node));
        node
    }

    /// The same, as the child of the column at this place.
    fn insert(&self, index: usize, name: &'static str) -> NodeId {
        let node = self.ui.app.create(WidgetKind::TextInput).unwrap();
        self.ui.app.insert(self.column, node, index).unwrap();
        self.names.borrow_mut().push((name, node));
        node
    }

    fn node(&self, name: &str) -> NodeId {
        let names = self.names.borrow();
        names.iter().find(|(own, _)| *own == name).unwrap().1
    }

    fn set(&self, name: &str, property: PropertyId, value: impl Into<Value>) {
        self.ui.set(self.node(name), property, value);
    }

    fn focus(&self, name: &str) {
        self.ui.run();
        self.ui.app.focus(self.node(name)).unwrap();
        self.ui.run();
        assert_eq!(self.focused(), name);
    }

    /// The name of the node with the focus.
    fn focused(&self) -> &'static str {
        let has_it = |node: NodeId| {
            let control = self.ui.headless.control(node);
            control.is_some_and(|control| control.focused)
        };
        let names = self.names.borrow();
        let focused = names.iter().find(|(_, node)| has_it(*node));
        focused.map_or("nobody", |(name, _)| name)
    }

    fn tab_in(&self, window: NodeId, is_back: bool) -> &'static str {
        self.ui.headless.press_tab(window, is_back);
        self.ui.run();
        self.focused()
    }

    /// Where Tab goes from nowhere, and where Shift and Tab do.
    #[track_caller]
    fn expect(&self, back: &str, forward: &str) {
        self.ui.run();
        assert_eq!(self.focused(), "nobody");
        // The core keeps the place until the next change, so each can be looked at.
        for (is_back, name) in [(true, back), (false, forward)] {
            assert_eq!(self.tab_in(self.window, is_back), name, "back: {is_back}");
            self.ui.headless.leave_focus();
        }
    }
}

/// How a control loses the focus.
type Loss = fn(&Scene);

const LOSSES: [(&str, Loss); 7] = [
    ("disabled", |s| s.set("lost", PropertyId::Enabled, false)),
    ("hidden", |s| s.set("lost", PropertyId::Visible, false)),
    ("destroyed", |s| s.ui.app.destroy(s.node("lost")).unwrap()),
    ("disabled around it", |s| {
        s.set("group", PropertyId::Enabled, false)
    }),
    ("hidden around it", |s| {
        s.set("group", PropertyId::Visible, false)
    }),
    ("destroyed around it", |s| {
        s.ui.app.destroy(s.node("group")).unwrap()
    }),
    ("detached around it", |s| {
        s.ui.app.detach(s.node("group")).unwrap()
    }),
];

#[test]
fn tab_goes_on_from_where_the_focus_was() {
    for (how, lose) in LOSSES {
        println!("{how}");
        let scene = Scene::with_a_group();
        scene.focus("lost");
        lose(&scene);
        scene.expect("before", "behind");
    }
}

#[test]
fn at_the_ends_it_goes_around() {
    for (name, back, forward) in [("first", "last", "before"), ("last", "behind", "first")] {
        for is_gone in [false, true] {
            let scene = Scene::with_a_group();
            scene.focus(name);
            match is_gone {
                true => scene.ui.app.destroy(scene.node(name)).unwrap(),
                false => scene.set(name, PropertyId::Enabled, false),
            }
            scene.expect(back, forward);
        }
    }
}

#[test]
fn the_order_is_that_at_the_time_of_the_key() {
    // What comes to the place of one that has gone is the next.
    let scene = Scene::with_a_group();
    scene.focus("lost");
    scene.ui.app.destroy(scene.node("group")).unwrap();
    scene.insert(2, "instead");
    scene.expect("before", "instead");

    // Later, next to one that is still there.
    let scene = Scene::with_a_group();
    scene.focus("lost");
    scene.set("lost", PropertyId::Enabled, false);
    scene.ui.run();
    scene.insert(2, "new before");
    scene.insert(4, "new behind");
    scene.expect("new before", "new behind");
    // It goes now, and then one neighbour after the other.
    scene.ui.app.destroy(scene.node("group")).unwrap();
    scene.expect("new before", "new behind");
    scene.ui.app.destroy(scene.node("new before")).unwrap();
    scene.ui.run();
    scene.ui.app.destroy(scene.node("before")).unwrap();
    scene.ui.app.destroy(scene.node("new behind")).unwrap();
    scene.expect("first", "behind");
    // Without a turn in between.
    scene.ui.app.destroy(scene.node("behind")).unwrap();
    scene.ui.headless.press_tab(scene.window, false);
    assert_eq!(scene.focused(), "last");

    // It moves with the node.
    let scene = Scene::with_a_group();
    scene.focus("lost");
    scene.set("lost", PropertyId::Enabled, false);
    scene.ui.run();
    let (group, column) = (scene.node("group"), scene.column);
    scene.ui.app.insert(column, group, 0).unwrap();
    scene.expect("last", "first");
    // Enabled again, it is passed, as from any control.
    scene.set("lost", PropertyId::Enabled, true);
    scene.expect("last", "first");
}

#[test]
fn what_gets_the_focus_ends_it() {
    let scene = Scene::with_a_group();
    scene.focus("lost");
    scene.set("lost", PropertyId::Enabled, false);
    scene.ui.run();
    scene.focus("last");
    assert_eq!(scene.tab_in(scene.window, true), "behind");
    // From there, and not from the button.
    scene.ui.app.destroy(scene.node("behind")).unwrap();
    scene.expect("before", "last");
}

#[test]
fn the_focus_does_not_come_back_by_itself() {
    let scene = Scene::with_a_group();
    scene.focus("lost");
    scene.set("lost", PropertyId::Enabled, false);
    scene.ui.run();
    scene.set("lost", PropertyId::Enabled, true);
    scene.expect("before", "behind");
}

#[test]
fn a_dialog_gives_the_place_back() {
    for is_lost_before in [true, false] {
        let scene = Scene::with_a_group();
        scene.focus("lost");
        let lose = || scene.set("lost", PropertyId::Enabled, false);
        if is_lost_before {
            lose();
            scene.ui.run();
        }
        let dialog = scene.ui.app.create(WidgetKind::Dialog).unwrap();
        let inner = scene.ui.add(dialog, WidgetKind::Column, &[]);
        scene.add(inner, WidgetKind::TextInput, "one");
        scene.add(inner, WidgetKind::TextInput, "two");
        scene.add(inner, WidgetKind::TextInput, "three");
        scene.ui.app.open(dialog, scene.window).unwrap();
        scene.ui.run();
        assert_eq!(scene.focused(), "one");
        if !is_lost_before {
            lose();
        }
        // The Dialog has a place of its own.
        scene.focus("two");
        scene.set("two", PropertyId::Visible, false);
        scene.ui.run();
        assert_eq!(scene.tab_in(dialog, false), "three");
        scene.ui.app.destroy(dialog).unwrap();
        scene.expect("before", "behind");
    }
    // One that still can has the focus again.
    let scene = Scene::with_a_group();
    scene.focus("lost");
    let dialog = scene.ui.app.create(WidgetKind::Dialog).unwrap();
    scene.add(dialog, WidgetKind::TextInput, "one");
    scene.ui.app.open(dialog, scene.window).unwrap();
    scene.ui.run();
    scene.ui.app.destroy(dialog).unwrap();
    scene.ui.run();
    assert_eq!(scene.focused(), "lost");
}

#[test]
fn every_window_has_its_own_place() {
    let scene = Scene::with_a_group();
    let other = scene.ui.window(200.0, 200.0);
    let column = scene.ui.add(other, WidgetKind::Column, &[]);
    for name in ["one", "two", "three"] {
        scene.add(column, WidgetKind::TextInput, name);
    }
    scene.focus("lost");
    scene.set("lost", PropertyId::Enabled, false);
    scene.focus("two");
    scene.ui.app.destroy(scene.node("two")).unwrap();
    scene.expect("before", "behind");
    assert_eq!(scene.tab_in(other, false), "three");
    // Into the other window the node goes without the place.
    let scene = Scene::with_a_group();
    let other = scene.ui.window(200.0, 200.0);
    scene.focus("lost");
    scene.ui.app.append(other, scene.node("group")).unwrap();
    scene.expect("before", "behind");
}

#[test]
fn pages_and_hosts_keep_the_place() {
    let scene = Scene::new();
    let column = scene.column;
    let tabs = scene.add(column, WidgetKind::Tabs, "tabs");
    for (name, fields) in [("page", ["a", "b", "c"]), ("other", ["d", "e", "f"])] {
        let page = scene.add(tabs, WidgetKind::Tab, name);
        scene.ui.set(page, PropertyId::Text, name);
        let inner = scene.ui.add(page, WidgetKind::Column, &[]);
        for field in fields {
            scene.add(inner, WidgetKind::TextInput, field);
        }
    }
    let host = scene.add(column, WidgetKind::NativeHost, "host");
    let widget = StandIn {
        type_name: "Map".into(),
        min_width: 0.0,
        natural: Size {
            width: 30.0,
            height: 30.0,
        },
        takes_focus: true,
    };
    scene.ui.headless.attach(host, widget).unwrap();
    scene.add(column, WidgetKind::TextInput, "last");
    scene.focus("a");
    scene.ui.app.destroy(scene.node("a")).unwrap();
    scene.expect("tabs", "b");
    scene.focus("c");
    scene.set("c", PropertyId::Enabled, false);
    // Not through the page that is not shown.
    scene.expect("b", "host");
    // The focus of a page that goes is that of the Tabs, as before.
    scene.focus("b");
    scene.ui.set(tabs, PropertyId::Value, "other");
    scene.ui.run();
    assert_eq!(scene.focused(), "tabs");
    // The application takes its widget out.
    scene.focus("host");
    scene.ui.headless.detach(host).unwrap();
    scene.expect("f", "last");
}

/// Rows with two fields. The focus is in some row, and the records come and go.
#[derive(Clone, Default)]
struct Rows {
    keys: Rc<RefCell<Vec<usize>>>,
}

impl RowSource for Rows {
    fn build(&mut self, app: &Application, list: NodeId, _: usize, _: SignalId) -> bool {
        let row = app.create(WidgetKind::Row).unwrap();
        for _ in 0..2 {
            let field = app.create(WidgetKind::TextInput).unwrap();
            app.append(row, field).unwrap();
        }
        app.append(list, row).is_ok()
    }

    fn keys(&mut self, _: &Application, rows: Range<usize>) -> Vec<String> {
        let keys = self.keys.borrow();
        keys[rows].iter().map(usize::to_string).collect()
    }

    fn find(&mut self, _: &Application, _: &[String]) -> Option<Vec<Option<usize>>> {
        None
    }

    fn refused(&mut self, _: &Application, error: UsageError) {
        panic!("{error}");
    }
}

/// A List of 1000 records, of which 5 are in view, between two fields.
struct Listed {
    scene: Scene,
    list: NodeId,
    rows: Rows,
}

impl Listed {
    fn new() -> Listed {
        let scene = Scene::new();
        scene.add(scene.column, WidgetKind::TextInput, "before");
        let list = scene.add(scene.column, WidgetKind::List, "list");
        scene.ui.set(
            list,
            PropertyId::RowHeight,
            length(PropertyId::RowHeight, 40.0).1,
        );
        scene.ui.set(
            list,
            PropertyId::Height,
            length(PropertyId::Height, 200.0).1,
        );
        scene
            .ui
            .set(list, PropertyId::Shrink, number(PropertyId::Shrink, 0.0).1);
        scene.add(scene.column, WidgetKind::TextInput, "behind");
        let rows = Rows::default();
        rows.keys.borrow_mut().extend(0..1000);
        scene
            .ui
            .app
            .set_list_records(list, 1000, rows.clone())
            .unwrap();
        scene.ui.run();
        Listed { scene, list, rows }
    }

    /// The application tells of its records.
    fn changed(&self) {
        let ui = &self.scene.ui;
        let count = self.rows.keys.borrow().len();
        ui.app.reset_records(self.list, count).unwrap();
        ui.run();
    }

    fn fields(&self, key: usize) -> Vec<NodeId> {
        let app = &self.scene.ui.app;
        let place = self.rows.keys.borrow().iter().position(|k| *k == key);
        let row = app.list_row(self.list, place.unwrap()).unwrap();
        app.children(row.unwrap().1.unwrap()).unwrap()
    }

    fn scroll_to(&self, row: usize) {
        self.scene.ui.headless.scroll(self.list, row as f64 * 40.0);
        self.scene.ui.run();
    }

    fn focus(&self, node: NodeId) {
        self.scene.ui.app.focus(node).unwrap();
        self.scene.ui.run();
        assert!(self.has_focus(node));
    }

    fn has_focus(&self, node: NodeId) -> bool {
        self.scene.ui.headless.control(node).unwrap().focused
    }

    /// Where Shift and Tab go, and where Tab does.
    #[track_caller]
    fn expect(&self, back: NodeId, forward: NodeId) {
        for (is_back, node) in [(true, back), (false, forward)] {
            self.scene.ui.headless.press_tab(self.scene.window, is_back);
            assert!(self.has_focus(node), "back: {is_back}");
            self.scene.ui.headless.leave_focus();
        }
    }
}

#[test]
fn the_rows_of_a_list_come_and_go() {
    let listed = Listed::new();
    let ui = &listed.scene.ui;
    let node = |name| listed.scene.node(name);
    listed.scroll_to(100);
    listed.focus(listed.fields(102)[0]);
    ui.set(listed.fields(102)[0], PropertyId::Enabled, false);
    ui.run();
    listed.expect(listed.fields(101)[1], listed.fields(102)[1]);

    // Its row stays as one with the focus does, and the place with it.
    listed.scroll_to(500);
    assert_eq!(listed.fields(102).len(), 2);
    listed.expect(listed.list, listed.fields(500)[0]);
    listed.scroll_to(10);
    listed.expect(listed.fields(14)[1], node("behind"));
    listed.scroll_to(100);
    listed.expect(listed.fields(101)[1], listed.fields(102)[1]);

    // Its record goes, and then those around it.
    listed.rows.keys.borrow_mut().retain(|key| *key != 102);
    listed.changed();
    listed.expect(listed.fields(101)[1], listed.fields(103)[0]);
    listed
        .rows
        .keys
        .borrow_mut()
        .retain(|key| *key != 101 && *key != 103);
    listed.changed();
    listed.expect(listed.fields(100)[1], listed.fields(104)[0]);

    // Once the user is elsewhere, the row is one like the others.
    listed.focus(listed.fields(104)[0]);
    let lost = listed.fields(104)[1];
    listed.focus(lost);
    ui.set(lost, PropertyId::Enabled, false);
    ui.run();
    listed.focus(node("behind"));
    listed.scroll_to(500);
    assert!(ui.app.kind(lost).is_err());

    // The List itself goes.
    listed.focus(listed.fields(500)[0]);
    ui.app.destroy(listed.list).unwrap();
    ui.run();
    listed.expect(node("before"), node("behind"));
}
