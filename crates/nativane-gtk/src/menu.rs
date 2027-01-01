//! The Menus of a Window: GTK's menu bar above its content area, with a menu model
//! and an action for each item.
//!
//! GTK follows the model of a menu item by item, so a menu that is open stays open
//! when something in it changes. The bar itself is made anew when one of its own
//! entries changes, because GTK keeps a pointer to the one under the mouse.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use gtk4::prelude::*;
use gtk4::{accessible, gdk, gio, glib};
use nativane_core::{
    ActionError, EnumValue, Key, MenuRole, NodeId, PropertyId, Shortcut, Value, WidgetKind,
};

use crate::backend::{Shared, Signal};
use crate::context_menu::{Asked, Open};
use crate::controls;
use crate::table::Table;

/// The name under which the windows find the actions of the items.
pub(crate) const GROUP: &str = "nativane";

/// A Menu, or an item of one.
struct Entry {
    kind: WidgetKind,
    text: String,
    label: String,
    description: String,
    is_enabled: bool,
    /// None as long as the application has not set it: such an item has no box.
    checked: Option<bool>,
    shortcut: Option<Shortcut>,
    role: MenuRole,
    /// Of a Menu it is there to be disabled.
    action: gio::SimpleAction,
    /// Whether the user can operate it, apart from what an editing role needs.
    is_on: bool,
    model: gio::Menu,
    /// What `model` has: the lines between two separators, in a model of their own.
    sections: Vec<(gio::Menu, Vec<Line>)>,
}

/// What GTK is told of an entry.
#[derive(Clone, PartialEq)]
struct Line {
    node: NodeId,
    text: String,
    accelerator: Option<glib::GString>,
    /// Of a Menu.
    model: Option<gio::Menu>,
}

/// The bar of a Window.
struct Bar {
    widget: gtk4::PopoverMenuBar,
    /// Its Menus, with their texts.
    shown: Vec<(NodeId, String)>,
    /// What had the focus before a menu was opened: what the editing roles act on, and
    /// what gets the focus back.
    before: glib::WeakRef<gtk4::Widget>,
}

#[derive(Default)]
pub(crate) struct Menus {
    /// Of all windows. An action is there as long as its item.
    pub actions: gio::SimpleActionGroup,
    entries: RefCell<HashMap<NodeId, Entry>>,
    bars: RefCell<HashMap<NodeId, Bar>>,
    /// The Windows whose bars are to be written again, and the context menus.
    stale: RefCell<Vec<NodeId>>,
    /// The Menus that are context menus, with the nodes that have them.
    pub owners: RefCell<HashMap<NodeId, NodeId>>,
    /// The context menu that is open.
    pub open: RefCell<Option<Open>>,
    /// The one that waits for a turn.
    pub asked: RefCell<Option<Asked>>,
}

fn action_name(node: NodeId) -> String {
    format!("item{}", node.to_u64())
}

fn detailed_name(node: NodeId) -> String {
    format!("{GROUP}.{}", action_name(node))
}

/// The action of the control that does an editing role.
fn edit_of(role: MenuRole) -> Option<&'static str> {
    match role {
        MenuRole::Undo => Some("text.undo"),
        MenuRole::Redo => Some("text.redo"),
        MenuRole::Cut => Some("clipboard.cut"),
        MenuRole::Copy => Some("clipboard.copy"),
        MenuRole::Paste => Some("clipboard.paste"),
        MenuRole::SelectAll => Some("selection.select-all"),
        MenuRole::None | MenuRole::About | MenuRole::Settings | MenuRole::Quit => None,
    }
}

/// How the applications of GNOME call it, in the language of the user where the
/// catalogue of GTK has the text. It is looked up as GTK does for the menus of its own,
/// after `gtk_init` has taken the locale of the process.
fn text_of(role: MenuRole) -> String {
    let id = match role {
        MenuRole::None => return String::new(),
        MenuRole::About => "About",
        MenuRole::Settings => "Preferences",
        // Neither GTK nor GLib has the word, only "Quit %s" for macOS.
        MenuRole::Quit => return "Quit".into(),
        MenuRole::Undo => "_Undo",
        MenuRole::Redo => "_Redo",
        MenuRole::Cut => "Cu_t",
        MenuRole::Copy => "_Copy",
        MenuRole::Paste => "_Paste",
        MenuRole::SelectAll => "Select _All",
    };
    without_mnemonic(&glib::dgettext(Some("gtk40"), id))
}

/// A text of GTK without the mark of the letter that it would underline: a `_` before
/// it, or, in languages such as Japanese, the letter behind the text, as in `(_C)`.
fn without_mnemonic(text: &str) -> String {
    let mut text = text.to_owned();
    if let Some(at) = text.find("(_")
        && let Some(letter) = text[at + 2..].chars().next()
        && text[at + 2 + letter.len_utf8()..].starts_with(')')
    {
        text.replace_range(at..at + 3 + letter.len_utf8(), "");
    }
    let mut is_mark = false;
    text.retain(|c| {
        // Of two in a row the second stays.
        is_mark = c == '_' && !is_mark;
        !is_mark
    });
    text.trim().to_owned()
}

/// The keys that a menu shows for a role.
fn keys_of(role: MenuRole) -> Option<Shortcut> {
    let key = match role {
        MenuRole::None | MenuRole::About => return None,
        MenuRole::Settings => ',',
        MenuRole::Quit => 'Q',
        MenuRole::Undo | MenuRole::Redo => 'Z',
        MenuRole::Cut => 'X',
        MenuRole::Copy => 'C',
        MenuRole::Paste => 'V',
        MenuRole::SelectAll => 'A',
    };
    Some(Shortcut {
        ctrl: true,
        alt: false,
        shift: role == MenuRole::Redo,
        key: Key::Character(key),
    })
}

fn modifiers(shortcut: Shortcut) -> gdk::ModifierType {
    let mut held = gdk::ModifierType::empty();
    held.set(gdk::ModifierType::CONTROL_MASK, shortcut.ctrl);
    held.set(gdk::ModifierType::ALT_MASK, shortcut.alt);
    held.set(gdk::ModifierType::SHIFT_MASK, shortcut.shift);
    held
}

/// The key as GDK has it, and that of the number pad.
fn symbols(key: Key) -> (Option<gdk::Key>, Option<gdk::Key>) {
    let (key, pad) = match key {
        Key::Character(',') => (gdk::Key::comma, None),
        Key::Character(digit) if digit.is_ascii_digit() => {
            let pad = gdk::Key::from_name(format!("KP_{digit}"));
            return (gdk::Key::from_name(digit.to_string()), pad);
        }
        Key::Character(letter) => {
            let name = letter.to_ascii_lowercase().to_string();
            return (gdk::Key::from_name(name), None);
        }
        Key::Function(number) => return (gdk::Key::from_name(format!("F{number}")), None),
        Key::Plus => (gdk::Key::plus, Some(gdk::Key::KP_Add)),
        Key::Minus => (gdk::Key::minus, Some(gdk::Key::KP_Subtract)),
        Key::Delete => (gdk::Key::Delete, Some(gdk::Key::KP_Delete)),
        Key::Enter => (gdk::Key::Return, Some(gdk::Key::KP_Enter)),
        Key::Up => (gdk::Key::Up, Some(gdk::Key::KP_Up)),
        Key::Down => (gdk::Key::Down, Some(gdk::Key::KP_Down)),
        Key::Left => (gdk::Key::Left, Some(gdk::Key::KP_Left)),
        Key::Right => (gdk::Key::Right, Some(gdk::Key::KP_Right)),
        Key::Home => (gdk::Key::Home, Some(gdk::Key::KP_Home)),
        Key::End => (gdk::Key::End, Some(gdk::Key::KP_End)),
        Key::PageUp => (gdk::Key::Page_Up, Some(gdk::Key::KP_Page_Up)),
        Key::PageDown => (gdk::Key::Page_Down, Some(gdk::Key::KP_Page_Down)),
    };
    (Some(key), pad)
}

/// How well a pressed key fits a shortcut. GDK finds the letter in the layout of the
/// keyboard, and fits it in part if only another layout of the user has it, as a Russian
/// keyboard does not.
fn fit(event: &gdk::KeyEvent, shortcut: Shortcut) -> gdk::KeyMatch {
    let wanted = modifiers(shortcut);
    let (key, pad) = symbols(shortcut.key);
    let mut best = gdk::KeyMatch::None;
    for symbol in [key, pad].into_iter().flatten() {
        match event.matches(symbol, wanted) {
            gdk::KeyMatch::Exact => return gdk::KeyMatch::Exact,
            gdk::KeyMatch::Partial => best = gdk::KeyMatch::Partial,
            _ => {}
        }
    }
    let held = event.modifier_state()
        & (gdk::ModifierType::CONTROL_MASK
            | gdk::ModifierType::ALT_MASK
            | gdk::ModifierType::SHIFT_MASK
            | gdk::ModifierType::SUPER_MASK);
    // The key that has `+` above `=`, without the Shift that `+` needs there.
    if shortcut.key == Key::Plus
        && held == wanted
        && event.matches(gdk::Key::equal, wanted) == gdk::KeyMatch::Exact
    {
        return gdk::KeyMatch::Exact;
    }
    // GDK looks for what the key types with Shift, which is no digit on most keyboards.
    if let Key::Character('0'..='9') = shortcut.key
        && shortcut.shift
        && held == wanted
        && let Some(places) = event.display().and_then(|d| d.map_keycode(event.keycode()))
    {
        let layout = i32::try_from(event.layout()).unwrap_or_default();
        let is_digit = |(place, symbol): &(gdk::KeymapKey, gdk::Key)| {
            place.group() == layout && place.level() == 0 && Some(*symbol) == key
        };
        if places.iter().any(is_digit) {
            return gdk::KeyMatch::Exact;
        }
    }
    best
}

/// A text as an entry shows it, where GTK reads `_` as the mark of a letter.
fn escape(text: &str) -> String {
    let text = text.replace("\r\n", " ").replace(['\r', '\n'], " ");
    text.replace('_', "__")
}

fn children<W: IsA<gtk4::Widget>>(widget: &W) -> impl Iterator<Item = gtk4::Widget> + use<W> {
    std::iter::successors(widget.as_ref().first_child(), WidgetExt::next_sibling)
}

/// The menu that opens from an entry.
fn popover_of(entry: &gtk4::Widget) -> Option<gtk4::PopoverMenu> {
    children(entry).find_map(|child| child.downcast().ok())
}

/// The entries that a menu shows, in their order, without those of the menus in it.
fn entries_in(widget: &gtk4::Widget, found: &mut Vec<gtk4::Widget>) {
    for child in children(widget) {
        if child.type_().name() == "GtkModelButton" {
            found.push(child);
        } else if !child.is::<gtk4::Popover>() {
            entries_in(&child, found);
        }
    }
}

/// Whether an editing role could do something in this control, as far as GTK says.
fn can_edit(role: MenuRole, focus: &gtk4::Widget) -> bool {
    if let Some(text) = focus.downcast_ref::<gtk4::Text>() {
        // What is hidden as a password cannot be copied: this is not the property of a
        // widget.
        let can_copy = text.selection_bounds().is_some() && gtk4::Text::is_visible(text);
        return match role {
            MenuRole::Copy => can_copy,
            MenuRole::Cut => can_copy && text.is_editable(),
            MenuRole::Paste => text.is_editable() && has_text(focus),
            MenuRole::SelectAll => text.text_length() > 0,
            // It does not say whether it has something to take back.
            _ => text.is_editable() && text.enables_undo(),
        };
    }
    if let Some(view) = focus.downcast_ref::<gtk4::TextView>() {
        let buffer = view.buffer();
        return match role {
            MenuRole::Copy => buffer.has_selection(),
            MenuRole::Cut => buffer.has_selection() && view.is_editable(),
            MenuRole::Paste => view.is_editable() && has_text(focus),
            MenuRole::SelectAll => buffer.char_count() > 0,
            MenuRole::Undo => buffer.can_undo() && view.is_editable(),
            _ => buffer.can_redo() && view.is_editable(),
        };
    }
    if let Some(table) = focus.ancestor(Table::static_type()).and_downcast::<Table>() {
        return role == MenuRole::SelectAll && table.is_multiple();
    }
    // Another widget of the application in a NativeHost, which may have the action.
    focus.ancestor(crate::host::Host::static_type()).is_some()
}

fn has_text(widget: &gtk4::Widget) -> bool {
    let formats = widget.clipboard().formats();
    formats.contains_type(glib::Type::STRING)
}

impl Shared {
    /// Makes what a Menu or an item needs besides its place in the tree.
    pub fn create_entry(self: &Rc<Self>, node: NodeId, kind: WidgetKind) {
        let entry = Entry {
            kind,
            text: String::new(),
            label: String::new(),
            description: String::new(),
            is_enabled: true,
            checked: None,
            shortcut: None,
            role: MenuRole::None,
            action: self.add_action(node, None),
            is_on: false,
            model: gio::Menu::new(),
            sections: Vec::new(),
        };
        self.menus.entries.borrow_mut().insert(node, entry);
    }

    /// The action of an item, with a state if it has a box. It takes the place of an
    /// earlier one, as GTK gives no state to an action that has none.
    fn add_action(self: &Rc<Self>, node: NodeId, checked: Option<bool>) -> gio::SimpleAction {
        let name = action_name(node);
        let action = match checked {
            Some(checked) => gio::SimpleAction::new_stateful(&name, None, &checked.to_variant()),
            None => gio::SimpleAction::new(&name, None),
        };
        action.set_enabled(false);
        let shared: Weak<Shared> = Rc::downgrade(self);
        // GTK changes no state while somebody listens to this.
        action.connect_activate(move |_, _| {
            if let Some(shared) = shared.upgrade() {
                shared.chosen(node);
            }
        });
        self.menus.actions.add_action(&action);
        action
    }

    pub fn forget_entry(&self, node: NodeId) {
        if self.menus.entries.borrow_mut().remove(&node).is_some() {
            self.menus.actions.remove_action(&action_name(node));
        }
        self.menus.bars.borrow_mut().remove(&node);
    }

    /// Writes a property of a Menu or an item. Returns false for any other kind.
    pub fn set_entry(self: &Rc<Self>, node: NodeId, property: PropertyId, value: &Value) -> bool {
        let new_state = {
            let mut entries = self.menus.entries.borrow_mut();
            let Some(entry) = entries.get_mut(&node) else {
                return false;
            };
            match (property, value) {
                (PropertyId::Text, _) => entry.text = controls::text(value),
                (PropertyId::AccessibleLabel, _) => entry.label = controls::text(value),
                (PropertyId::AccessibleDescription, _) => {
                    entry.description = controls::text(value);
                }
                (PropertyId::Enabled, &Value::Bool(is_enabled)) => entry.is_enabled = is_enabled,
                (PropertyId::Checked, &Value::Bool(checked)) => entry.checked = Some(checked),
                (PropertyId::Shortcut, Value::String(text)) => entry.shortcut = text.parse().ok(),
                (PropertyId::Role, &Value::Enum(EnumValue::MenuRole(role))) => entry.role = role,
                _ => {}
            }
            // The mark has no effect together with a role.
            let state = entry.checked.filter(|_| entry.role == MenuRole::None);
            match (state, entry.action.state().is_some()) {
                (Some(checked), true) => {
                    entry.action.set_state(&checked.to_variant());
                    None
                }
                (state, has_state) => (state.is_some() != has_state).then_some(state),
            }
        };
        if let Some(state) = new_state {
            let action = self.add_action(node, state);
            if let Some(entry) = self.menus.entries.borrow_mut().get_mut(&node) {
                entry.action = action;
            }
        }
        true
    }

    /// Notes the Window whose bar a node is in, if it is in one, for
    /// [`sync_menus`](Self::sync_menus). Called before and after an op.
    pub fn outdate_menus(&self, node: NodeId) {
        let is_in_menu = {
            let nodes = self.nodes.borrow();
            let parent = nodes.get(&node).and_then(|entry| entry.parent);
            let entries = self.menus.entries.borrow();
            entries.contains_key(&node) || parent.is_some_and(|p| entries.contains_key(&p))
        };
        if !is_in_menu {
            return;
        }
        let context = self.context_menu_around(node);
        let mut stale = self.menus.stale.borrow_mut();
        if let Some(window) = context
            .or_else(|| self.top(node))
            .filter(|window| !stale.contains(window))
        {
            stale.push(window);
        }
    }

    /// Shows what has changed in Menus: at the end of a batch, and before a window is
    /// shown, as its size depends on the bar.
    pub fn sync_menus(&self) {
        let stale = self.menus.stale.take();
        for window in stale {
            if self.menus.owners.borrow().contains_key(&window) {
                self.sync_context_menu(window);
            } else if self.embedded_content(window).is_some() {
                // The menu bar belongs to the window around it.
            } else if let Some(widget) = self.gtk_window(window) {
                self.sync_bar(window, &widget);
            }
        }
    }

    fn sync_bar(&self, window: NodeId, widget: &gtk4::Window) {
        let menus: Vec<(NodeId, bool)> = {
            let nodes = self.nodes.borrow();
            let Some(entry) = nodes.get(&window) else {
                return;
            };
            let menus = entry.children.iter().filter_map(|child| {
                let entry = nodes.get(child)?;
                (entry.kind == WidgetKind::Menu).then_some((*child, entry.is_visible))
            });
            menus.collect()
        };
        let mut shown = Vec::new();
        for (menu, is_visible) in menus {
            let enabled = self.write_menu(menu, is_visible);
            if is_visible {
                let text = self
                    .menus
                    .entries
                    .borrow()
                    .get(&menu)
                    .map(Entry::shown_text);
                shown.push((menu, text.unwrap_or_default(), enabled));
            }
        }
        let is_same = {
            let bars = self.menus.bars.borrow();
            let has = bars.get(&window).map_or(&[][..], |bar| &bar.shown);
            let wanted = shown.iter().map(|(menu, text, _)| (menu, text));
            has.iter().map(|(menu, text)| (menu, text)).eq(wanted)
        };
        if !is_same {
            let named = shown.iter().map(|(menu, text, _)| (*menu, text.clone()));
            self.replace_bar(window, widget, named.collect());
        }
        let bar = self.bar(window);
        for (entry, (menu, _, enabled)) in bar.iter().flat_map(children).zip(shown) {
            entry.set_sensitive(enabled);
            self.name_entry(&entry, menu);
            if let Some(popover) = popover_of(&entry) {
                self.name_entries(&popover, window, menu);
            }
        }
        self.refresh_edits(window, widget);
    }

    /// Brings the model of a Menu up to date, and the actions of all that is in it.
    /// Returns whether the user can operate it.
    pub fn write_menu(&self, menu: NodeId, is_on: bool) -> bool {
        let children: Vec<(NodeId, WidgetKind, bool)> = {
            let nodes = self.nodes.borrow();
            let children = nodes.get(&menu).map(|entry| entry.children.clone());
            let children = children.unwrap_or_default().into_iter();
            let known = children.filter_map(|child| {
                let entry = nodes.get(&child)?;
                Some((child, entry.kind, entry.is_visible))
            });
            known.collect()
        };
        let is_on = self.switch(menu, is_on);
        let mut sections: Vec<Vec<Line>> = vec![Vec::new()];
        for (child, kind, is_visible) in children {
            match kind {
                WidgetKind::Menu => self.write_menu(child, is_on && is_visible),
                WidgetKind::MenuItem => self.switch(child, is_on && is_visible),
                _ => {
                    if is_visible {
                        sections.push(Vec::new());
                    }
                    continue;
                }
            };
            let line = self
                .menus
                .entries
                .borrow()
                .get(&child)
                .map(|e| e.line(child));
            if let (Some(section), Some(line)) = (sections.last_mut(), line.filter(|_| is_visible))
            {
                section.push(line);
            }
        }
        // GTK draws no line next to an empty one either.
        sections.retain(|section| !section.is_empty());
        let Some((model, mut has)) = ({
            let mut entries = self.menus.entries.borrow_mut();
            let entry = entries.get_mut(&menu);
            entry.map(|entry| (entry.model.clone(), std::mem::take(&mut entry.sections)))
        }) else {
            return is_on;
        };
        // GTK follows each change at once, so nothing is borrowed.
        while has.len() > sections.len() {
            has.pop();
            model.remove(has.len() as i32);
        }
        while has.len() < sections.len() {
            let section = gio::Menu::new();
            model.append_section(None, &section);
            has.push((section, Vec::new()));
        }
        for ((section, lines), wanted) in has.iter_mut().zip(sections) {
            splice(section, lines, wanted);
        }
        if let Some(entry) = self.menus.entries.borrow_mut().get_mut(&menu) {
            entry.sections = has;
        }
        is_on
    }

    pub fn model_of(&self, menu: NodeId) -> Option<gio::Menu> {
        let entries = self.menus.entries.borrow();
        entries.get(&menu).map(|entry| entry.model.clone())
    }

    /// Enables or disables the action of an entry, which also depends on its own
    /// `enabled`. An editing role waits for [`refresh_edits`](Self::refresh_edits).
    fn switch(&self, node: NodeId, is_on: bool) -> bool {
        let found = {
            let mut entries = self.menus.entries.borrow_mut();
            entries.get_mut(&node).map(|entry| {
                entry.is_on = is_on && entry.is_enabled;
                (entry.action.clone(), entry.is_on, edit_of(entry.role))
            })
        };
        let Some((action, is_on, edit)) = found else {
            return false;
        };
        if edit.is_none() || !is_on {
            action.set_enabled(is_on);
        }
        is_on
    }

    fn bar(&self, window: NodeId) -> Option<gtk4::PopoverMenuBar> {
        let bars = self.menus.bars.borrow();
        bars.get(&window).map(|bar| bar.widget.clone())
    }

    /// Whether a window has a menu bar.
    pub fn has_bar(&self, window: NodeId) -> bool {
        self.menus.bars.borrow().contains_key(&window)
    }

    /// Whether a widget is in the menu bar of a window, or in one of its menus.
    pub fn is_in_bar(&self, window: NodeId, widget: &gtk4::Widget) -> bool {
        self.bar(window).is_some_and(|bar| widget.is_ancestor(&bar))
    }

    /// The focus of a window has moved. GTK 4.14 to 4.16 give an entry of the bar the
    /// focus as soon as the mouse is over it, without opening its menu.
    pub fn follow_bar_focus(&self, window: NodeId, widget: &gtk4::Window) {
        let focus = gtk4::prelude::GtkWindowExt::focus(widget);
        if self.focus_before_menu(window, focus.as_ref()).is_some() {
            return;
        }
        if focus.as_ref().is_some_and(|f| self.is_in_bar(window, f)) {
            // Once GTK is done: it may be about to open the menu.
            self.later(move |shared| shared.menu_closed(window));
        } else if focus.is_some() || !self.has_open_menu(window) {
            // An open menu can lose the focus for a moment, as its entries change.
            if let Some(bar) = self.menus.bars.borrow().get(&window) {
                bar.before.set(focus.as_ref());
            }
        }
    }

    fn has_open_menu(&self, window: NodeId) -> bool {
        let is_open = |entry: gtk4::Widget| popover_of(&entry).is_some_and(|p| p.is_mapped());
        self.bar(window)
            .is_some_and(|bar| children(&bar).any(is_open))
    }

    /// While a menu is open, GTK gives the keys to its popover, and they do not pass the
    /// window: a key that is held down would choose again and again.
    fn listen_in_menu(&self, popover: &gtk4::PopoverMenu, window: NodeId) {
        const NAME: &str = "nativane";
        let controllers = popover.observe_controllers();
        let is_ours = |place| {
            let controller = controllers.item(place);
            let controller = controller.and_downcast::<gtk4::EventController>();
            controller.is_some_and(|c| c.name().as_deref() == Some(NAME))
        };
        if (0..controllers.n_items()).any(is_ours) {
            return;
        }
        let id = self.id;
        let keys = controls::keys_first(move || crate::backend::find(id), window);
        keys.set_name(Some(NAME));
        popover.add_controller(keys);
    }

    /// Puts another bar into a window, or none. The content keeps its size.
    fn replace_bar(&self, window: NodeId, widget: &gtk4::Window, shown: Vec<(NodeId, String)>) {
        let Some(place) = widget.child().and_downcast::<gtk4::Box>() else {
            return;
        };
        let size = self.coming_size(window);
        self.close_menus(window);
        let old = self.menus.bars.borrow_mut().remove(&window);
        if let Some(old) = old {
            self.leave_bar(widget, &old.widget, &old.before);
            place.remove(&old.widget);
        }
        if !shown.is_empty() {
            let model = gio::Menu::new();
            for (menu, text) in &shown {
                let entries = self.menus.entries.borrow();
                if let Some(entry) = entries.get(menu) {
                    model.append_submenu(Some(text), &entry.model);
                }
            }
            let bar = gtk4::PopoverMenuBar::from_model(Some(&model));
            widget.insert_action_group(GROUP, Some(&self.menus.actions));
            place.prepend(&bar);
            for (entry, (menu, _)) in children(&bar).zip(&shown) {
                if let Some(popover) = popover_of(&entry) {
                    self.follow_popover(&popover, window, *menu);
                }
            }
            let before = glib::WeakRef::new();
            before.set(self.focus_of_content(window, widget).as_ref());
            let bar = Bar {
                widget: bar,
                shown,
                before,
            };
            self.menus.bars.borrow_mut().insert(window, bar);
        }
        if let Some(size) = size {
            self.keep_size(window, widget, size);
        }
    }

    fn follow_popover(&self, popover: &gtk4::PopoverMenu, window: NodeId, menu: NodeId) {
        let id = self.id;
        popover.connect_map(move |popover| {
            if let Some(shared) = crate::backend::find(id) {
                shared.menu_opens(window);
                shared.name_entries(popover, window, menu);
            }
        });
        popover.connect_unmap(move |_| {
            if let Some(shared) = crate::backend::find(id) {
                shared.later(move |shared| shared.menu_closed(window));
            }
        });
    }

    /// A menu of a window opens.
    fn menu_opens(&self, window: NodeId) {
        if let Some(widget) = self.gtk_window(window) {
            self.refresh_edits(window, &widget);
        }
    }

    /// A menu has closed, or an entry of the bar has the focus without one. GTK leaves
    /// the focus there.
    fn menu_closed(&self, window: NodeId) {
        let Some((widget, bar)) = self.gtk_window(window).zip(self.bar(window)) else {
            return;
        };
        if self.has_open_menu(window) {
            return;
        }
        let before = {
            let bars = self.menus.bars.borrow();
            bars.get(&window).map(|bar| bar.before.clone())
        };
        if let Some(before) = before {
            self.leave_bar(&widget, &bar, &before);
        }
    }

    /// Gives the focus back to what had it before a menu was opened, if a menu has it.
    fn leave_bar(
        &self,
        window: &gtk4::Window,
        bar: &gtk4::PopoverMenuBar,
        before: &glib::WeakRef<gtk4::Widget>,
    ) {
        let focus = gtk4::prelude::GtkWindowExt::focus(window);
        if !focus.is_some_and(|focus| focus.is_ancestor(bar)) {
            return;
        }
        let is_usable = |widget: &gtk4::Widget| {
            let root = widget.root().and_downcast::<gtk4::Window>();
            root.as_ref() == Some(window) && widget.is_mapped() && widget.is_sensitive()
        };
        let before = before.upgrade().filter(is_usable);
        // The focus was never really away: nothing is scrolled to show it again.
        self.busy(|| {
            // GTK would select all of the text, as Tab does.
            match before.and_downcast_ref::<gtk4::Text>() {
                Some(text) => {
                    text.grab_focus_without_selecting();
                }
                None => gtk4::prelude::GtkWindowExt::set_focus(window, before.as_ref()),
            }
        });
    }

    /// Closes the menu of a window that is open.
    pub fn close_menus(&self, window: NodeId) {
        if self
            .menus
            .open
            .borrow()
            .as_ref()
            .is_some_and(|open| open.is_in(window))
        {
            self.close_context_menu();
        }
        let entries = self.bar(window).into_iter().flat_map(|bar| children(&bar));
        let open = entries.filter_map(|entry| popover_of(&entry));
        for popover in open.filter(|popover| popover.is_mapped()) {
            popover.popdown();
        }
    }

    /// What has the focus in a window, or had it before a menu was opened: it gets it
    /// back, so it stays the control with the focus, and the editing roles act on it.
    pub fn focus_of_content(&self, window: NodeId, widget: &gtk4::Window) -> Option<gtk4::Widget> {
        let focus = gtk4::prelude::GtkWindowExt::focus(widget);
        if let Some(before) = self.focus_before_menu(window, focus.as_ref()) {
            return before;
        }
        let bars = self.menus.bars.borrow();
        match bars.get(&window) {
            Some(bar) if focus.as_ref().is_some_and(|f| f.is_ancestor(&bar.widget)) => {
                bar.before.upgrade()
            }
            _ => focus,
        }
    }

    /// Enables the items with an editing role that can do something now.
    pub fn refresh_edits(&self, window: NodeId, widget: &gtk4::Window) {
        let focus = self.focus_of_content(window, widget);
        let edits: Vec<(gio::SimpleAction, MenuRole, bool)> = {
            let entries = self.menus.entries.borrow();
            let edits = entries.iter().filter(|(node, entry)| {
                edit_of(entry.role).is_some() && self.top(**node) == Some(window)
            });
            let edits = edits.map(|(_, e)| (e.action.clone(), e.role, e.is_on));
            edits.collect()
        };
        for (action, role, is_on) in edits {
            let can = focus.as_ref().is_some_and(|focus| can_edit(role, focus));
            action.set_enabled(is_on && can);
        }
    }

    /// Chooses an item as the user does, whether its menu is open or not.
    pub fn choose(&self, item: NodeId) -> Result<(), ActionError> {
        let window = self.top(item).ok_or(ActionError::StaleNode(item))?;
        let widget = self.gtk_window(window).ok_or(ActionError::Unsupported)?;
        let embedded = self.embedded_content(window);
        if embedded.is_some() && self.context_menu_around(item).is_none() {
            return Err(ActionError::Unsupported);
        }
        self.refresh_edits(window, &widget);
        let action = {
            let entries = self.menus.entries.borrow();
            let entry = entries.get(&item).ok_or(ActionError::Unsupported)?;
            entry.action.clone()
        };
        if !action.is_enabled() {
            return Err(ActionError::Disabled);
        }
        let undoes = self.undoes(item);
        // The window around an embedded Window has actions of its own.
        let holder = embedded.map_or(widget.clone().upcast(), |content| {
            content.upcast::<gtk4::Widget>()
        });
        if !self.has_bar(window) {
            holder.insert_action_group(GROUP, Some(&self.menus.actions));
        }
        let text = undoes
            .then(|| self.text_with_focus(window, &widget))
            .flatten();
        holder
            .activate_action(&detailed_name(item), None)
            .map_err(|error| ActionError::Failed(error.to_string()))?;
        // The one way in which a GtkText tells that it had nothing to take back.
        if text.is_some() && text == self.text_with_focus(window, &widget) {
            return Err(ActionError::Disabled);
        }
        Ok(())
    }

    fn undoes(&self, item: NodeId) -> bool {
        let entries = self.menus.entries.borrow();
        let role = entries.get(&item).map(|entry| entry.role);
        matches!(role, Some(MenuRole::Undo | MenuRole::Redo))
    }

    fn text_with_focus(&self, window: NodeId, widget: &gtk4::Window) -> Option<glib::GString> {
        let text = self
            .focus_of_content(window, widget)
            .and_downcast::<gtk4::Text>();
        text.map(|text| text.text())
    }

    /// GTK has activated the action of an item.
    fn chosen(&self, item: NodeId) {
        let role = self.menus.entries.borrow().get(&item).map(|e| e.role);
        let Some(edit) = role.and_then(edit_of) else {
            self.signal(item, Signal::Click);
            return;
        };
        let window = self.top(item);
        let window = window.and_then(|window| Some((window, self.gtk_window(window)?)));
        let focus = window.and_then(|(window, widget)| self.focus_of_content(window, &widget));
        if let Some(focus) = focus {
            let is_table = focus.ancestor(Table::static_type()).is_some();
            let edit = if is_table { "list.select-all" } else { edit };
            // Without such an action, there is nothing to do.
            let _ = focus.activate_action(edit, None);
        }
    }

    /// The kind of the control with the focus. A list that is open belongs to it, a menu
    /// of the bar to none.
    fn kind_with_focus(&self, window: NodeId, widget: &gtk4::Window) -> Option<WidgetKind> {
        let focus = gtk4::prelude::GtkWindowExt::focus(widget)?;
        let bar = self.bar(window);
        let nodes = self.nodes.borrow();
        let mut above = std::iter::successors(Some(focus), WidgetExt::parent);
        above.find_map(|above| {
            if bar.as_ref().is_some_and(|bar| above == *bar) || self.is_context_menu(&above) {
                return Some(None);
            }
            let known = nodes.values().find(|entry| entry.widget == above);
            known.map(|entry| Some(entry.kind))
        })?
    }

    /// A key that has been pressed in a window, `at` a control that gets it before its
    /// Menus do, or on its way to any other one. Chooses the item with this shortcut, if
    /// there is one. Returns whether that was the meaning of the key.
    pub fn shortcut_pressed(
        &self,
        root: NodeId,
        window: &gtk4::Window,
        event: &gdk::KeyEvent,
        at: Option<WidgetKind>,
    ) -> bool {
        if !self.has_bar(root) {
            return false;
        }
        let kind = match at {
            Some(kind) => Some(kind),
            None => {
                let kind = self.kind_with_focus(root, window);
                // They get the key first: an input method may take it, or the widget of
                // the application.
                if matches!(
                    kind,
                    Some(WidgetKind::TextInput | WidgetKind::TextArea | WidgetKind::NativeHost)
                ) {
                    return false;
                }
                kind
            }
        };
        // The control does the other editing keys itself.
        let of_role = |role| keys_of(role).filter(|_| edit_of(role).is_none());
        let mut items = self.sink.shortcuts(root, of_role);
        items.retain(|(_, shortcut)| !kind.is_some_and(|kind| kind.keeps(shortcut)));
        let with = |wanted| {
            let mut items = items.iter();
            items.find(|(_, shortcut)| fit(event, *shortcut) == wanted)
        };
        let found = with(gdk::KeyMatch::Exact).or_else(|| with(gdk::KeyMatch::Partial));
        let Some(&(item, _)) = found else {
            return false;
        };
        if self.keys.borrow_mut().take() {
            self.close_menus(root);
            // One that can do nothing takes the key all the same.
            let _ = self.choose(item);
        }
        true
    }

    /// Tells assistive technology of the entries of a menu, which GTK has made.
    pub fn name_entries(&self, popover: &gtk4::PopoverMenu, window: NodeId, menu: NodeId) {
        self.listen_in_menu(popover, window);
        let lines: Vec<NodeId> = {
            let entries = self.menus.entries.borrow();
            let sections = entries.get(&menu).into_iter().flat_map(|e| &e.sections);
            sections
                .flat_map(|(_, lines)| lines.iter().map(|line| line.node))
                .collect()
        };
        let mut shown = Vec::new();
        entries_in(popover.upcast_ref(), &mut shown);
        for (widget, node) in shown.iter().zip(lines) {
            self.name_entry(widget, node);
            if let Some(popover) = popover_of(widget) {
                self.name_entries(&popover, window, node);
            }
        }
    }

    fn name_entry(&self, widget: &gtk4::Widget, node: NodeId) {
        let names = {
            let entries = self.menus.entries.borrow();
            entries
                .get(&node)
                .map(|e| (e.label.clone(), e.description.clone()))
        };
        let Some((label, description)) = names else {
            return;
        };
        controls::describe_one(widget, &label, &description);
        // The text names it, which wins over a label.
        let mut texts = children(widget).filter(|child| child.is::<gtk4::Label>());
        if !label.is_empty() {
            widget.reset_relation(gtk4::AccessibleRelation::LabelledBy);
        } else if let Some(text) = texts.next() {
            let text: &gtk4::Accessible = text.upcast_ref();
            widget.update_relation(&[accessible::Relation::LabelledBy(&[text])]);
        }
    }
}

impl Entry {
    fn shown_text(&self) -> String {
        if self.text.is_empty() {
            escape(&text_of(self.role))
        } else {
            escape(&self.text)
        }
    }

    fn line(&self, node: NodeId) -> Line {
        let keys = self.shortcut.or_else(|| keys_of(self.role));
        let accelerator = keys.and_then(|keys| {
            let key = symbols(keys.key).0?;
            Some(gtk4::accelerator_name(key, modifiers(keys)))
        });
        Line {
            node,
            text: self.shown_text(),
            accelerator,
            model: (self.kind == WidgetKind::Menu).then(|| self.model.clone()),
        }
    }
}

impl Line {
    fn to_item(&self) -> gio::MenuItem {
        let action = detailed_name(self.node);
        let Some(model) = &self.model else {
            let item = gio::MenuItem::new(Some(&self.text), Some(&action));
            let keys = self.accelerator.as_ref().map(|keys| keys.to_variant());
            item.set_attribute_value("accel", keys.as_ref());
            return item;
        };
        let item = gio::MenuItem::new_submenu(Some(&self.text), model);
        // Only to be disabled.
        item.set_action_and_target_value(Some(&action), None);
        item
    }
}

/// Makes `model` have the lines `wanted` instead of `has`, and touches no others.
fn splice(model: &gio::Menu, has: &mut Vec<Line>, wanted: Vec<Line>) {
    let same = |(a, b): &(&Line, &Line)| a == b;
    let start = has.iter().zip(&wanted).take_while(same).count();
    let rest = has.len().min(wanted.len()) - start;
    let ends = has.iter().rev().zip(wanted.iter().rev()).take(rest);
    let end = ends.take_while(same).count();
    for _ in start..has.len() - end {
        model.remove(start as i32);
    }
    for (index, line) in wanted
        .iter()
        .enumerate()
        .take(wanted.len() - end)
        .skip(start)
    {
        model.insert_item(index as i32, &line.to_item());
    }
    *has = wanted;
}
