//! Context menus: whose they are, and which one opens.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use nativane_core::{
    Action, ActionError, Application, EventKind, MAX_DEPTH, NodeId, PropertyId, RecordSource,
    Strings, UsageError, WidgetKind,
};

use crate::support::{Ui, text};

struct Scene {
    ui: Ui,
    window: NodeId,
    outer: NodeId,
    inner: NodeId,
    button: NodeId,
}

impl Scene {
    fn new() -> Scene {
        let ui = Ui::new();
        let window = ui.window(300., 200.);
        let outer = ui.add(window, WidgetKind::Column, &[]);
        let inner = ui.add(outer, WidgetKind::Row, &[]);
        let button = ui.add(inner, WidgetKind::Button, &[text("Go")]);
        ui.run();
        Scene {
            ui,
            window,
            outer,
            inner,
            button,
        }
    }

    fn menu(&self) -> NodeId {
        let menu = self.ui.app.create(WidgetKind::Menu).unwrap();
        self.ui.add(menu, WidgetKind::MenuItem, &[text("Delete")]);
        menu
    }

    fn give(&self, node: NodeId) -> NodeId {
        let menu = self.menu();
        self.ui.app.set_context_menu(node, Some(menu)).unwrap();
        self.ui.run();
        menu
    }

    fn opens_at(&self, node: NodeId) -> Option<NodeId> {
        self.ui.run();
        self.ui.headless.right_click(node, None).unwrap()
    }
}

#[test]
fn it_belongs_to_its_node_and_is_no_child_of_it() {
    let scene = Scene::new();
    let app = &scene.ui.app;
    let menu = scene.give(scene.outer);
    assert_eq!(app.context_menu(scene.outer), Ok(Some(menu)));
    assert_eq!(app.children(scene.outer), Ok(vec![scene.inner]));
    assert_eq!(app.parent(menu), Ok(None));
    // The same once more changes nothing.
    app.set_context_menu(scene.outer, Some(menu)).unwrap();
    assert_eq!(app.context_menu(scene.outer), Ok(Some(menu)));

    // Another one takes its place, and none leaves nothing.
    let other = scene.give(scene.outer);
    assert_eq!(app.kind(menu), Err(UsageError::StaleNode(menu)));
    app.set_context_menu(scene.outer, None).unwrap();
    scene.ui.run();
    assert_eq!(app.kind(other), Err(UsageError::StaleNode(other)));
    assert!(scene.ui.headless.control(other).is_none());

    // One that is taken away lives, and can be put into the bar.
    let menu = scene.give(scene.outer);
    app.detach(menu).unwrap();
    assert_eq!(app.context_menu(scene.outer), Ok(None));
    app.append(scene.window, menu).unwrap();
    scene.ui.run();
    // It goes with the node, however deep that is.
    let menu = scene.give(scene.button);
    let item = app.children(menu).unwrap()[0];
    app.destroy(scene.outer).unwrap();
    scene.ui.run();
    assert_eq!(app.kind(item), Err(UsageError::StaleNode(item)));
    assert!(scene.ui.headless.control(menu).is_none());
}

#[test]
fn what_cannot_be_one_is_refused_and_changes_nothing() {
    let scene = Scene::new();
    let app = &scene.ui.app;
    let menu = scene.give(scene.outer);
    let free = scene.menu();
    let item = app.children(free).unwrap()[0];
    let create = |kind| app.create(kind).unwrap();
    for node in [
        scene.window,
        create(WidgetKind::Dialog),
        create(WidgetKind::Message),
        create(WidgetKind::TableColumn),
        menu,
        item,
    ] {
        let kind = app.kind(node).unwrap();
        let refused = Err(UsageError::NoContextMenu(kind));
        assert_eq!(app.set_context_menu(node, Some(free)), refused);
        assert_eq!(app.set_context_menu(node, None), refused);
    }
    let set = |node, menu| app.set_context_menu(node, Some(menu));
    assert_eq!(
        set(scene.inner, scene.button),
        Err(UsageError::NotAMenu(WidgetKind::Button))
    );
    assert_eq!(set(scene.inner, menu), Err(UsageError::MenuInUse));
    app.append(scene.window, free).unwrap();
    assert_eq!(set(scene.outer, free), Err(UsageError::MenuInUse));
    // Nor is it put elsewhere by accident.
    assert_eq!(
        app.append(scene.window, menu),
        Err(UsageError::MenuInUse),
        "it has a place"
    );
    assert_eq!(app.context_menu(scene.outer), Ok(Some(menu)));

    // A Separator is the one kind that a Menu and a context menu can both be at.
    let line = scene.ui.add(menu, WidgetKind::Separator, &[]);
    assert_eq!(set(line, menu), Err(UsageError::Cycle));
    let around = scene.menu();
    let line = create(WidgetKind::Separator);
    set(line, around).unwrap();
    assert_eq!(app.append(around, line), Err(UsageError::Cycle));

    let mut deep = scene.menu();
    for _ in 0..MAX_DEPTH - 4 {
        let above = create(WidgetKind::Menu);
        app.append(above, deep).unwrap();
        deep = above;
    }
    assert_eq!(set(scene.button, deep), Err(UsageError::TooDeep));
    scene.ui.run();
}

#[test]
fn the_innermost_one_that_can_be_operated_opens() {
    let scene = Scene::new();
    let app = &scene.ui.app;
    assert_eq!(scene.opens_at(scene.button), None);
    let outer = scene.give(scene.outer);
    assert_eq!(scene.opens_at(scene.button), Some(outer));
    let own = scene.give(scene.button);
    assert_eq!(scene.opens_at(scene.button), Some(own));
    assert_eq!(scene.opens_at(scene.inner), Some(outer));

    // One that is disabled, itself or by what is around it, is passed over.
    let set = |node, property, value: bool| app.set(node, property, value).unwrap();
    for node in [scene.button, scene.inner] {
        set(node, PropertyId::Enabled, false);
        assert_eq!(scene.opens_at(scene.button), Some(outer));
        set(node, PropertyId::Enabled, true);
    }
    set(scene.outer, PropertyId::Enabled, false);
    assert_eq!(scene.opens_at(scene.button), None);
    set(scene.outer, PropertyId::Enabled, true);

    // So is a Menu that shows nothing.
    let item = app.children(own).unwrap()[0];
    for (node, property) in [
        (own, PropertyId::Visible),
        (own, PropertyId::Enabled),
        (item, PropertyId::Visible),
    ] {
        set(node, property, false);
        assert_eq!(scene.opens_at(scene.button), Some(outer));
        set(node, property, true);
    }
    set(item, PropertyId::Enabled, false);
    assert_eq!(scene.opens_at(scene.button), Some(own));

    let dialog = app.create(WidgetKind::Dialog).unwrap();
    app.open(dialog, scene.window).unwrap();
    assert_eq!(scene.opens_at(scene.button), None);
}

#[test]
fn an_item_is_chosen_while_it_is_closed_and_its_shortcut_does_nothing() {
    let scene = Scene::new();
    let app = &scene.ui.app;
    let menu = scene.give(scene.button);
    let item = app.children(menu).unwrap()[0];
    app.set(item, PropertyId::Shortcut, "Ctrl+D").unwrap();
    let count = Rc::new(RefCell::new(0));
    let clicks = Rc::clone(&count);
    app.set_handler(item, EventKind::Click, move |_| *clicks.borrow_mut() += 1)
        .unwrap();
    scene.ui.run();
    let pressed = "Ctrl+D".parse().unwrap();
    assert!(!scene.ui.headless.press_shortcut(scene.window, pressed));
    app.perform(item, &Action::Click).unwrap();
    scene.ui.run();
    assert_eq!(*count.borrow(), 1);
    assert_eq!(
        app.perform(item, &Action::ScrollTo),
        Err(ActionError::Unsupported)
    );

    app.set(scene.button, PropertyId::Enabled, false).unwrap();
    scene.ui.run();
    assert_eq!(
        app.perform(item, &Action::Click),
        Err(ActionError::Disabled)
    );
    app.set(scene.inner, PropertyId::Visible, false).unwrap();
    scene.ui.run();
    assert_eq!(app.perform(item, &Action::Click), Err(ActionError::Hidden));
}

/// Records whose keys are their places.
struct Numbers;

impl RecordSource for Numbers {
    fn cells(&mut self, _: &Application, rows: Range<usize>, columns: usize) -> Vec<String> {
        vec![String::new(); rows.len() * columns]
    }

    fn keys(&mut self, _: &Application, rows: Range<usize>) -> Vec<String> {
        rows.map(|place| place.to_string()).collect()
    }

    fn find(&mut self, _: &Application, keys: &[String]) -> Option<Vec<Option<usize>>> {
        Some(keys.iter().map(|key| key.parse().ok()).collect())
    }
}

/// The handler of the item finds the row under the pointer in the selection.
#[test]
fn a_right_click_selects_the_row_first_unless_it_is_selected() {
    let scene = Scene::new();
    let app = &scene.ui.app;
    let table = scene.ui.add(scene.outer, WidgetKind::Table, &[]);
    scene
        .ui
        .add(table, WidgetKind::TableColumn, &[text("Name")]);
    app.set(table, PropertyId::Multiple, true).unwrap();
    app.set_records(table, 4, Numbers).unwrap();
    let menu = scene.give(table);
    let selection = || app.property(table, PropertyId::Selection).unwrap();
    let keys = |keys: &[&str]| Strings::from_iter(keys.iter().copied()).into();

    let click = |row| scene.ui.headless.right_click(table, row).unwrap();
    assert_eq!(click(Some(2)), Some(menu));
    assert_eq!(selection(), keys(&["2"]));
    app.set(table, PropertyId::Selection, Strings::from_iter(["1", "2"]))
        .unwrap();
    scene.ui.run();
    assert_eq!(click(Some(1)), Some(menu));
    assert_eq!(selection(), keys(&["1", "2"]));
    assert_eq!(click(Some(3)), Some(menu));
    assert_eq!(selection(), keys(&["3"]));
}
