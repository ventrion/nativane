//! The Menus of a Window: where they can be, what chooses an item, and the roles.

use std::cell::RefCell;
use std::rc::Rc;

use nativane_core::{
    Action, ActionError, EnumValue, EventKind, MenuRole, NodeId, PropertyId, Strings, UsageError,
    Value, WidgetKind,
};

use crate::support::{Ui, text};

struct Scene {
    ui: Ui,
    window: NodeId,
    input: NodeId,
    menu: NodeId,
    log: Rc<RefCell<Vec<&'static str>>>,
}

fn keys(text: &str) -> (PropertyId, Value) {
    (PropertyId::Shortcut, text.into())
}

fn role(role: MenuRole) -> (PropertyId, Value) {
    (PropertyId::Role, Value::Enum(EnumValue::MenuRole(role)))
}

impl Scene {
    fn new() -> Scene {
        let ui = Ui::new();
        let window = ui.window(300., 200.);
        let menu = ui.add(window, WidgetKind::Menu, &[text("File")]);
        let input = ui.add(window, WidgetKind::TextInput, &[]);
        ui.run();
        let log = Rc::default();
        Scene {
            ui,
            window,
            input,
            menu,
            log,
        }
    }

    fn follow(&self, node: NodeId, event: EventKind, entry: &'static str) {
        let log = Rc::clone(&self.log);
        let note = move |_: &_| log.borrow_mut().push(entry);
        self.ui.app.set_handler(node, event, note).unwrap();
    }

    fn item(&self, name: &'static str, values: &[(PropertyId, Value)]) -> NodeId {
        let item = self.ui.add(self.menu, WidgetKind::MenuItem, values);
        self.follow(item, EventKind::Click, name);
        self.ui.run();
        item
    }

    /// Whether an item was chosen, and what was heard.
    fn press(&self, text: &str) -> (bool, Vec<&'static str>) {
        let is_chosen = self
            .ui
            .headless
            .press_shortcut(self.window, text.parse().unwrap());
        self.ui.run();
        (is_chosen, self.log.take())
    }

    fn click(&self, node: NodeId) -> Result<Vec<&'static str>, ActionError> {
        self.ui.app.perform(node, &Action::Click)?;
        self.ui.run();
        Ok(self.log.take())
    }

    fn set(&self, node: NodeId, property: PropertyId, value: impl Into<Value>) {
        self.ui.app.set(node, property, value.into()).unwrap();
        self.ui.run();
    }

    fn value(&self) -> Value {
        self.ui.app.property(self.input, PropertyId::Value).unwrap()
    }
}

#[test]
fn menus_come_besides_the_one_child() {
    let scene = Scene::new();
    let app = &scene.ui.app;
    let make = |kind| app.create(kind).unwrap();
    let help = make(WidgetKind::Menu);
    app.append(scene.window, help).unwrap();
    let second = make(WidgetKind::Label);
    assert_eq!(
        app.append(scene.window, second),
        Err(UsageError::SecondChild(WidgetKind::Window))
    );
    app.append(scene.menu, make(WidgetKind::Separator)).unwrap();
    app.append(scene.menu, make(WidgetKind::Menu)).unwrap();
    let column = make(WidgetKind::Column);
    let dialog = make(WidgetKind::Dialog);
    let item = make(WidgetKind::MenuItem);
    for (parent, child) in [
        (column, make(WidgetKind::Menu)),
        (dialog, make(WidgetKind::Menu)),
        (scene.window, item),
        (column, item),
        (scene.menu, second),
    ] {
        let refused = app.append(parent, child);
        assert!(matches!(refused, Err(UsageError::InvalidParent { .. })));
    }
    assert_eq!(
        app.add_root(item),
        Err(UsageError::NeverRoot(WidgetKind::MenuItem))
    );
    // The content changes its place among the Menus and keeps its frame.
    app.insert(scene.window, scene.input, 0).unwrap();
    scene.ui.run();
    let frame = scene.ui.headless.control(scene.input).unwrap().frame;
    assert_eq!((frame.width, frame.height), (300., 200.));
    app.detach(scene.input).unwrap();
    app.append(scene.window, second).unwrap();
    app.destroy(scene.menu).unwrap();
    scene.ui.run();
    assert_eq!(app.children(scene.window).unwrap(), [help, second]);
}

#[test]
fn a_shortcut_chooses_what_can_be_operated() {
    let scene = Scene::new();
    let save = scene.item("save", &[keys("ctrl+s")]);
    let other = scene.item("other", &[keys("Ctrl+S")]);
    assert_eq!(scene.press("Ctrl+S"), (true, vec!["save"]));
    assert_eq!(scene.press("Ctrl+Shift+S"), (false, vec![]));
    scene.set(save, PropertyId::Enabled, false);
    assert_eq!(scene.press("Ctrl+S"), (true, vec!["other"]));
    assert_eq!(scene.click(save), Err(ActionError::Disabled));
    scene.set(save, PropertyId::Enabled, true);
    scene.set(save, PropertyId::Visible, false);
    assert_eq!(scene.press("Ctrl+S"), (true, vec!["other"]));
    scene.set(scene.menu, PropertyId::Enabled, false);
    assert_eq!(scene.press("Ctrl+S"), (false, vec![]));
    assert_eq!(scene.click(other), Err(ActionError::Disabled));
    scene.set(scene.menu, PropertyId::Enabled, true);

    // A click that is on its way when the Message comes chooses nothing.
    scene.ui.app.perform(other, &Action::Click).unwrap();
    let message = scene.ui.app.create(WidgetKind::Message).unwrap();
    scene.ui.app.open(message, scene.window).unwrap();
    scene.ui.run();
    assert_eq!(scene.log.take(), [""; 0]);
    assert_eq!(scene.press("Ctrl+S"), (false, vec![]));
    assert_eq!(scene.click(other), Err(ActionError::Covered(message)));
}

#[test]
fn a_text_input_keeps_delete() {
    let scene = Scene::new();
    scene.item("delete", &[keys("Delete")]);
    scene.ui.app.focus(scene.input).unwrap();
    scene.ui.run();
    assert_eq!(scene.press("Delete"), (false, vec![]));
    scene.set(scene.input, PropertyId::Enabled, false);
    assert_eq!(scene.press("Delete"), (true, vec!["delete"]));
}

#[test]
fn a_radio_group_keeps_the_arrows() {
    let scene = Scene::new();
    let column = scene.ui.app.create(WidgetKind::Column).unwrap();
    scene.ui.app.detach(scene.input).unwrap();
    scene.ui.app.append(scene.window, column).unwrap();
    let group = scene.ui.add(column, WidgetKind::RadioGroup, &[]);
    let options: Strings = ["One", "Both"].into_iter().collect();
    scene.set(group, PropertyId::Options, options);
    scene.item("down", &[keys("Ctrl+Down")]);
    scene.item("alt", &[keys("Alt+Down")]);
    scene.item("home", &[keys("Ctrl+Home")]);
    scene.ui.app.focus(group).unwrap();
    scene.ui.run();
    // The arrows choose an option; with Alt they are not the group's, nor is Home.
    assert_eq!(scene.press("Ctrl+Down"), (false, vec![]));
    assert_eq!(scene.press("Alt+Down"), (true, vec!["alt"]));
    assert_eq!(scene.press("Ctrl+Home"), (true, vec!["home"]));
}

#[test]
fn quit_asks_each_window_and_its_handler_is_not_called() {
    let scene = Scene::new();
    let other = scene.ui.window(100., 100.);
    scene.follow(other, EventKind::CloseRequested, "other asked");
    scene.follow(scene.window, EventKind::Closed, "window closed");
    scene.item("quit", &[role(MenuRole::Quit)]);
    let item = scene.ui.app.children(scene.menu).unwrap()[0];
    assert_eq!(scene.click(item).unwrap(), ["other asked", "window closed"]);
    assert_eq!(scene.ui.app.roots(), [other]);
}

#[test]
fn the_editing_roles_act_on_the_focus() {
    let scene = Scene::new();
    let [all, cut, paste, undo] = [
        MenuRole::SelectAll,
        MenuRole::Cut,
        MenuRole::Paste,
        MenuRole::Undo,
    ]
    .map(|it| scene.item("role", &[role(it)]));
    scene.set(scene.input, PropertyId::Value, "text");
    assert_eq!(scene.click(all), Err(ActionError::Disabled));
    scene.ui.app.focus(scene.input).unwrap();
    scene.ui.run();
    assert_eq!(scene.click(cut), Err(ActionError::Disabled));
    assert_eq!(scene.click(all).unwrap(), [""; 0]);
    scene.click(cut).unwrap();
    assert_eq!(scene.value(), "".into());
    scene.click(paste).unwrap();
    assert_eq!(scene.value(), "text".into());
    assert_eq!(scene.click(undo), Err(ActionError::Disabled));
    // `about` is for the application.
    let about = scene.item("about", &[role(MenuRole::About)]);
    assert_eq!(scene.click(about).unwrap(), ["about"]);
}

#[test]
fn a_menu_takes_no_part_in_the_layout() {
    let scene = Scene::new();
    let separator = scene.ui.add(scene.menu, WidgetKind::Separator, &[]);
    let item = scene.item(
        "item",
        &[text("a text that is much wider than the window is")],
    );
    let area = scene.ui.headless.control(scene.window).unwrap().frame;
    assert_eq!((area.width, area.height), (300., 200.));
    for node in [scene.menu, separator, item] {
        assert_eq!(scene.ui.app.observe(node), Ok(None));
    }
}
