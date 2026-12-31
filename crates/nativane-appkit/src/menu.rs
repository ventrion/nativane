//! The Menus of a Window: an entry of AppKit for each node in them, and the keys that
//! choose an item. What the bar shows of them is in `menu_bar.rs`.
//!
//! The menus and entries stay the same ones while the tree changes, so that a menu which
//! is open shows a change at once. AppKit puts entries of its own into some menus, such as
//! that for the full screen, so an entry is found by itself and not by its place.

use std::collections::HashMap;

use nativane_core::{ActionError, EnumValue, MenuRole, NodeId, Op, Shortcut, Value, WidgetKind};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSAccessibility, NSApplication, NSControlStateValueOff, NSControlStateValueOn, NSEvent,
    NSEventModifierFlags, NSMenu, NSMenuItem, NSRunningApplication, NSWindow,
};
use objc2_foundation::{NSProcessInfo, NSString};

use crate::backend::{Batch, Node, Shared, Signal};
use crate::sys::{self, Listener};
use crate::{keys, menu_bar};

/// What only a Menu, a MenuItem or a Separator in a Menu has.
pub(crate) struct Entry {
    pub item: Retained<NSMenuItem>,
    /// Of a Menu.
    menu: Option<Retained<NSMenu>>,
    /// The entries that the backend has put into that.
    shown: Vec<Retained<NSMenuItem>>,
    /// The name and the description that a screen reader has been told.
    names: (String, String),
    shortcut: Option<Shortcut>,
    role: MenuRole,
}

/// What a Window with Menus has in the bar while it is in front.
#[derive(Clone, Default)]
pub(crate) struct Menus {
    pub entries: Vec<Retained<NSMenuItem>>,
    /// The items that macOS has in the menu of the application.
    pub about: Option<Retained<NSMenuItem>>,
    pub settings: Option<Retained<NSMenuItem>>,
    pub quit: Option<Retained<NSMenuItem>>,
    pub has_copy: bool,
    /// Of all that is shown, disabled or not.
    pub shortcuts: Vec<(Retained<NSMenuItem>, Shortcut)>,
    /// Whether a Dialog was in front of the window when the entries were enabled.
    is_covered: bool,
}

/// What a key that goes down in a window means.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Press {
    /// Nothing for a Menu.
    #[default]
    Free,
    /// An item has it, but the control with the focus gets it.
    Kept,
    /// It has chosen an item, or still does.
    Taken,
}

/// An entry that is to be shown.
struct Line {
    node: NodeId,
    kind: WidgetKind,
    role: MenuRole,
    item: Retained<NSMenuItem>,
    menu: Option<Retained<NSMenu>>,
    text: String,
    /// The name and the description.
    names: (String, String),
    shortcut: Option<Shortcut>,
    is_checked: bool,
    /// Of a Menu.
    lines: Vec<Line>,
}

/// The items that go into the menu of the application, each the first one of its role.
#[derive(Default)]
struct Moved {
    about: Option<Line>,
    settings: Option<Line>,
    quit: Option<Line>,
}

impl Entry {
    /// `None` for a kind that is never in a menu, and for a Separator, which gets one when
    /// it is in one.
    pub fn new(main: MainThreadMarker, listener: &Listener, kind: WidgetKind) -> Option<Entry> {
        match kind {
            WidgetKind::MenuItem => Some(Entry::around(sys::new_entry(main, listener), None)),
            WidgetKind::Menu => {
                let (item, menu) = sys::new_menu_entry(main, listener);
                Some(Entry::around(item, Some(menu)))
            }
            _ => None,
        }
    }

    fn around(item: Retained<NSMenuItem>, menu: Option<Retained<NSMenu>>) -> Entry {
        Entry {
            item,
            menu,
            shown: Vec::new(),
            names: Default::default(),
            shortcut: None,
            role: MenuRole::None,
        }
    }

    /// The menu of AppKit of a Menu.
    pub fn menu(&self) -> Option<Retained<NSMenu>> {
        self.menu.clone()
    }

    /// A `shortcut` or a `role`.
    pub fn set(&mut self, value: &Value) {
        match value {
            Value::String(text) => self.shortcut = text.parse().ok(),
            Value::Enum(EnumValue::MenuRole(role)) => self.role = *role,
            _ => {}
        }
    }

    /// The objects by which AppKit names it.
    pub fn numbers(&self) -> impl Iterator<Item = usize> {
        let menu = self.menu.as_ref().map(|menu| sys::number(menu));
        [Some(sys::number(&self.item)), menu].into_iter().flatten()
    }

    /// Takes it out of the menu that it is in, for good.
    pub fn remove(&self) {
        sys::silence_entry(&self.item);
        if let Some(menu) = &self.menu {
            menu.cancelTrackingWithoutAnimation();
        }
        if let Some(menu) = sys::menu_of(&self.item) {
            menu.removeItem(&self.item);
        }
    }
}

/// How the applications of macOS call it.
fn text_of(role: MenuRole) -> String {
    match role {
        MenuRole::None => String::new(),
        MenuRole::About => format!("About {}", own_name()),
        MenuRole::Settings => "Settings…".into(),
        MenuRole::Quit => format!("Quit {}", own_name()),
        MenuRole::Undo => "Undo".into(),
        MenuRole::Redo => "Redo".into(),
        MenuRole::Cut => "Cut".into(),
        MenuRole::Copy => "Copy".into(),
        MenuRole::Paste => "Paste".into(),
        MenuRole::SelectAll => "Select All".into(),
    }
}

/// The name of the application as macOS has it.
pub(crate) fn own_name() -> String {
    let own = NSRunningApplication::currentApplication().localizedName();
    own.unwrap_or_else(|| NSProcessInfo::processInfo().processName())
        .to_string()
}

/// The Separators that divide nothing: with nothing before them or after them, or after
/// another one.
fn idle(lines: &[Line]) -> Vec<NodeId> {
    let is_line = |line: &Line| line.kind == WidgetKind::Separator;
    let last = lines.iter().rposition(|line| !is_line(line));
    let mut is_after_line = true;
    let mut found = Vec::new();
    for (place, line) in lines.iter().enumerate() {
        if is_line(line) && (is_after_line || last.is_none_or(|last| place > last)) {
            found.push(line.node);
        }
        is_after_line = is_line(line);
    }
    found
}

/// Takes the items out that macOS has elsewhere, with the Separators and the Menus that are
/// of no use without them. Returns whether there were any.
fn take_moved(lines: &mut Vec<Line>, moved: &mut Moved) -> bool {
    let idle_before = idle(lines);
    let mut has_less = false;
    for mut line in std::mem::take(lines) {
        let place = match line.role {
            MenuRole::About => Some(&mut moved.about),
            MenuRole::Settings => Some(&mut moved.settings),
            MenuRole::Quit => Some(&mut moved.quit),
            _ => None,
        };
        if let Some(place) = place.filter(|place| place.is_none()) {
            *place = Some(line);
            has_less = true;
        } else if take_moved(&mut line.lines, moved) && line.lines.is_empty() {
            has_less = true;
        } else {
            lines.push(line);
        }
    }
    if has_less {
        if lines.iter().all(|line| line.kind == WidgetKind::Separator) {
            lines.clear();
        }
        let idle_now = idle(lines);
        lines.retain(|line| !idle_now.contains(&line.node) || idle_before.contains(&line.node));
    }
    has_less
}

/// Has a menu show the entries `wanted` instead of `shown`, and touches no others. Returns
/// whether a menu in it has gone, which may be open.
pub(crate) fn splice(
    menu: &NSMenu,
    shown: &mut Vec<Retained<NSMenuItem>>,
    wanted: Vec<Retained<NSMenuItem>>,
) -> bool {
    let is_in = |item: &NSMenuItem| {
        let around = sys::menu_of(item);
        around.is_some_and(|around| std::ptr::eq(&*around, menu))
    };
    let mut has = std::mem::take(shown);
    has.retain(|item| is_in(item));
    let is_same =
        |(a, b): &(&Retained<NSMenuItem>, &Retained<NSMenuItem>)| std::ptr::eq(&***a, &***b);
    let start = has.iter().zip(&wanted).take_while(is_same).count();
    let rest = has.len().min(wanted.len()) - start;
    let ends = has.iter().rev().zip(wanted.iter().rev()).take(rest);
    let end = ends.take_while(is_same).count();
    let mut has_lost_menu = false;
    for item in has.drain(start..has.len() - end) {
        let is_wanted = wanted.iter().any(|wanted| std::ptr::eq(&**wanted, &*item));
        has_lost_menu |= item.hasSubmenu() && !is_wanted;
        menu.removeItem(&item);
    }
    for place in start..wanted.len() - end {
        let item = &wanted[place];
        // One menu at a time.
        if let Some(around) = sys::menu_of(item) {
            around.removeItem(item);
        }
        let before = place.checked_sub(1).map(|before| &wanted[before]);
        let index = before.map_or(0, |before| menu.indexOfItem(before) + 1);
        menu.insertItem_atIndex(item, index);
    }
    *shown = wanted;
    has_lost_menu
}

impl Node {
    fn is_menu(&self) -> bool {
        self.kind == WidgetKind::Menu
    }

    fn role(&self) -> MenuRole {
        self.entry
            .as_ref()
            .map_or(MenuRole::None, |entry| entry.role)
    }
}

/// A text without line breaks.
pub(crate) fn one_line(text: &str) -> String {
    text.replace("\r\n", " ").replace(['\r', '\n'], " ")
}

impl Shared {
    /// Notes the Window whose Menus an op changes, for [`write_menus`](Self::write_menus),
    /// or the context menu, for [`write_context_menu`](Self::write_context_menu).
    /// Called before and after it.
    pub fn note_menus(&self, op: &Op, batch: &mut Batch) {
        let (Op::Insert { child: node, .. }
        | Op::Remove { child: node, .. }
        | Op::Destroy { node }
        | Op::Set { node, .. }) = op
        else {
            return;
        };
        let nodes = self.nodes.borrow();
        if let Some(menu) = Self::context_menu_around(&nodes, *node) {
            batch.context_menus.insert(menu);
        } else if Self::is_entry(&nodes, *node) {
            let top = Self::top(&nodes, *node);
            batch.menus.extend(top.filter(|top| {
                let kind = nodes.get(top).map(|entry| entry.kind);
                // The bar belongs to the program around an embedded Window.
                kind == Some(WidgetKind::Window) && !self.is_embedded(*top)
            }));
        }
    }

    /// Whether a node belongs into a menu and not into a window. A Separator does as long as
    /// it is in a Menu, and keeps what it has for that.
    pub fn is_entry(nodes: &HashMap<NodeId, Node>, node: NodeId) -> bool {
        nodes.get(&node).is_some_and(|entry| {
            let parent = entry.parent.and_then(|parent| nodes.get(&parent));
            let is_of_menus = matches!(entry.kind, WidgetKind::Menu | WidgetKind::MenuItem);
            is_of_menus || parent.is_some_and(Node::is_menu)
        })
    }

    /// The entries that a Menu or a Window is to show, and those in them.
    fn lines(&self, parent: NodeId) -> Vec<Line> {
        let children = {
            let nodes = self.nodes.borrow();
            let children = nodes.get(&parent).map(|entry| entry.children.clone());
            let is_window = nodes
                .get(&parent)
                .is_some_and(|entry| entry.window.is_some());
            let mut children = children.unwrap_or_default();
            children.retain(|child| {
                let shown = nodes.get(child).filter(|child| child.visible);
                shown.is_some_and(|child| child.is_menu() || !is_window)
            });
            children
        };
        let line = |node| self.line(node);
        children.into_iter().filter_map(line).collect()
    }

    /// An entry as it is to be shown, and those in it.
    fn line(&self, node: NodeId) -> Option<Line> {
        let line = self.with_node(node, |entry| {
            let is_checked = entry.has_mark();
            let own = entry
                .entry
                .get_or_insert_with(|| Entry::around(NSMenuItem::separatorItem(self.main), None));
            Line {
                node,
                kind: entry.kind,
                role: own.role,
                item: own.item.clone(),
                menu: own.menu.clone(),
                text: match entry.text.is_empty() {
                    true => text_of(own.role),
                    false => one_line(&entry.text),
                },
                names: (entry.label.clone(), entry.description.clone()),
                shortcut: own.shortcut.or_else(|| keys::of_role(own.role)),
                is_checked: is_checked && own.role == MenuRole::None,
                lines: Vec::new(),
            }
        })?;
        Some(Line {
            lines: self.lines(node),
            ..line
        })
    }

    /// Writes a Menu that is in no other, and what is in it. Returns whether a menu in it
    /// has gone, which may be open.
    pub fn write_entry(&self, menu: NodeId) -> bool {
        let line = self.line(menu);
        line.is_some_and(|line| self.write_line(&line))
    }

    /// Has the entries of a Window follow the state. The bar follows with
    /// [`menu_bar::update`].
    pub fn write_menus(&self, window: NodeId) {
        let mut lines = self.lines(window);
        let mut moved = Moved::default();
        take_moved(&mut lines, &mut moved);
        let mut menus = Menus::default();
        let mut waiting: Vec<&Line> = lines.iter().collect();
        let of_application = [&moved.about, &moved.settings, &moved.quit];
        waiting.extend(of_application.into_iter().flatten());
        while let Some(line) = waiting.pop() {
            menus.has_copy |= line.role == MenuRole::Copy;
            let shortcut = line.shortcut.map(|shortcut| (line.item.clone(), shortcut));
            menus.shortcuts.extend(shortcut);
            waiting.extend(&line.lines);
        }
        let mut has_lost_menu = false;
        for line in &lines {
            has_lost_menu |= self.write_line(line);
        }
        let entry_of = |line: Option<Line>| {
            line.map(|line| {
                self.write_line(&line);
                line.item
            })
        };
        menus.about = entry_of(moved.about);
        menus.settings = entry_of(moved.settings);
        menus.quit = entry_of(moved.quit);
        if has_lost_menu {
            self.close_bar(window);
        }
        menus.entries = lines.into_iter().map(|line| line.item).collect();
        self.with_window(window, |window| window.menus = menus);
        self.enable_entries(window);
        menu_bar::outdate();
    }

    /// Writes an entry and those in it. Returns whether a menu in it has gone.
    fn write_line(&self, line: &Line) -> bool {
        if line.kind == WidgetKind::Separator {
            return false;
        }
        let item = &line.item;
        if item.title().to_string() != line.text {
            let title = NSString::from_str(&line.text);
            item.setTitle(&title);
            // The bar shows that of the menu.
            if let Some(menu) = &line.menu {
                menu.setTitle(&title);
            }
        }
        let told = self.with_node(line.node, |entry| {
            let own = entry.entry.as_mut();
            own.map(|own| std::mem::replace(&mut own.names, line.names.clone()))
        });
        if told.flatten().as_ref() != Some(&line.names) {
            let name = |text: &str| (!text.is_empty()).then(|| NSString::from_str(text));
            item.setAccessibilityLabel(name(&line.names.0).as_deref());
            item.setAccessibilityHelp(name(&line.names.1).as_deref());
        }
        let Some(menu) = &line.menu else {
            let (key, held) = keys::equivalent(line.shortcut);
            keys::show(item, &key, held);
            let state = match line.is_checked {
                true => NSControlStateValueOn,
                false => NSControlStateValueOff,
            };
            if item.state() != state {
                item.setState(state);
            }
            return false;
        };
        let mut has_lost_menu = false;
        for line in &line.lines {
            has_lost_menu |= self.write_line(line);
        }
        let shown = self.with_node(line.node, |entry| {
            let own = entry.entry.as_mut();
            own.map(|own| std::mem::take(&mut own.shown))
        });
        let mut shown = shown.flatten().unwrap_or_default();
        let wanted = line.lines.iter().map(|line| line.item.clone()).collect();
        has_lost_menu |= splice(menu, &mut shown, wanted);
        self.with_node(line.node, |entry| {
            if let Some(own) = &mut entry.entry {
                own.shown = shown;
            }
        });
        has_lost_menu
    }

    // ----------------------------------------------- what can be chosen -----

    /// The Window that an entry is in, if it can be chosen: neither it nor what it is in is
    /// disabled or hidden, and no Dialog is in front. An editing role goes on there, for the
    /// text in the Dialog, and so do the Menus, which may have one.
    fn window_of_entry(&self, node: NodeId) -> Option<NodeId> {
        let (window, goes_on) = {
            let nodes = self.nodes.borrow();
            let parent = |node: &NodeId| nodes.get(node).and_then(|entry| entry.parent);
            let mut top = node;
            for node in std::iter::successors(Some(node), parent) {
                let entry = nodes.get(&node)?;
                if !entry.visible || !(entry.is_enabled() || entry.window.is_some()) {
                    return None;
                }
                top = node;
            }
            nodes.get(&top)?.window.as_ref()?;
            let entry = nodes.get(&node)?;
            (top, entry.is_menu() || sys::edit_of(entry.role()).is_some())
        };
        (goes_on || !self.is_covered(window)).then_some(window)
    }

    /// What an editing role acts on: the window in front of this one, or whatever AppKit
    /// finds, as in a panel of its own. See [`sys::edit`].
    fn edited_window(&self, window: NodeId) -> Option<Retained<NSWindow>> {
        let key = NSApplication::sharedApplication(self.main).keyWindow();
        if key.is_some_and(|key| !menu_bar::is_own(&key)) {
            return None;
        }
        let sheets = std::iter::successors(self.window(window), |over| over.attachedSheet());
        sheets.last()
    }

    /// Whether the user can choose an entry now.
    pub fn is_entry_on(&self, node: NodeId) -> bool {
        let Some(window) = self.window_of_entry(node) else {
            return false;
        };
        let role = self.with_node(node, |entry| entry.role());
        role.and_then(sys::edit_of).is_none_or(|edit| {
            let window = self.edited_window(window);
            sys::can_edit(self.main, window.as_deref(), edit)
        })
    }

    /// Enables what a menu shows, before the user sees it.
    pub fn enable_menu(&self, menu: NodeId) {
        let children = self.with_node(menu, |entry| entry.children.clone());
        for child in children.unwrap_or_default() {
            let item = self.with_node(child, |entry| {
                let is_line = entry.kind == WidgetKind::Separator;
                let own = entry.entry.as_ref().filter(|_| !is_line);
                own.map(|own| own.item.clone())
            });
            if let Some(item) = item.flatten() {
                let is_on = self.is_entry_on(child);
                if item.isEnabled() != is_on {
                    item.setEnabled(is_on);
                }
            }
        }
    }

    /// Enables the entries of a Window. What an editing role can do is asked when its menu
    /// opens.
    fn enable_entries(&self, window: NodeId) {
        let is_covered = self.is_covered(window);
        self.with_window(window, |window| window.menus.is_covered = is_covered);
        let items: Vec<(NodeId, Retained<NSMenuItem>)> = {
            let nodes = self.nodes.borrow();
            let mut found = Vec::new();
            let mut waiting = vec![window];
            while let Some(entry) = waiting.pop().and_then(|node| nodes.get(&node)) {
                for child in &entry.children {
                    let own = nodes.get(child).and_then(|child| child.entry.as_ref());
                    if let Some(own) = own {
                        waiting.push(*child);
                        found.push((*child, own.item.clone()));
                    }
                }
            }
            found
        };
        for (node, item) in items {
            let is_on = self.window_of_entry(node).is_some();
            if !item.isSeparatorItem() && item.isEnabled() != is_on {
                item.setEnabled(is_on);
            }
        }
    }

    /// The same for the Windows that a Dialog has come in front of, or has left.
    pub fn follow_dialogs(&self) {
        for (node, _) in self.windows() {
            let is_covered = self.is_covered(node);
            let is_new = self.with_window(node, |window| {
                !window.menus.entries.is_empty() && window.menus.is_covered != is_covered
            });
            if is_new == Some(true) {
                self.enable_entries(node);
            }
        }
    }

    // --------------------------------------------------- the choice -----

    /// AppKit says that the user has chosen an entry, with the mouse or a key.
    pub fn entry_chosen(&self, item: &NSMenuItem) {
        let Some(node) = self.node_of(item) else {
            return;
        };
        // The inspection chooses without a key.
        if !self.is_acting.get()
            && let Some((key, repeats)) = sys::key_at_hand(self.main)
        {
            // It repeats what is typed in a text, but chooses an item once.
            let role = self.with_node(node, |entry| entry.role());
            if repeats && role.and_then(sys::edit_of).is_none() {
                return;
            }
            self.chosen_with.set(Some(key));
        }
        // AppKit goes by the shortcuts of any menu that is open. Those of a context menu
        // are only shown, so it is asked for the one that the bar has.
        let context_menu = Self::context_menu_around(&self.nodes.borrow(), node);
        if !self.is_acting.get()
            && context_menu.is_some()
            && let Some(event) = self.shortcut_at_hand(node)
        {
            if let Some(bar) = NSApplication::sharedApplication(self.main).mainMenu() {
                bar.performKeyEquivalent(&event);
            }
            return;
        }
        self.choose_item(node, item);
    }

    /// The event that AppKit is at, if it is the shortcut of an item.
    fn shortcut_at_hand(&self, node: NodeId) -> Option<Retained<NSEvent>> {
        let shortcut = self.with_node(node, |entry| {
            let own = entry.entry.as_ref()?;
            let of_role = keys::of_role(own.role).filter(|_| sys::edit_of(own.role).is_none());
            own.shortcut.or(of_role)
        });
        let event = NSApplication::sharedApplication(self.main).currentEvent()?;
        let shortcut = shortcut.flatten()?;
        (sys::repeats(&event).is_some() && keys::fits(&event, shortcut)).then_some(event)
    }

    fn choose_item(&self, node: NodeId, item: &NSMenuItem) {
        let Some(window) = self.window_of_entry(node) else {
            return;
        };
        let role = self.with_node(node, |entry| entry.role());
        match role.and_then(sys::edit_of) {
            Some(edit) => {
                let window = self.edited_window(window);
                // A key comes without a menu that has asked for it before.
                if sys::can_edit(self.main, window.as_deref(), edit) {
                    sys::edit(self.main, window.as_deref(), edit, item);
                }
            }
            None => self.signal(node, Signal::Click),
        }
    }

    /// Chooses an item for the inspection, whether its menu is open or not.
    pub fn click_item(&self, node: NodeId) -> Result<(), ActionError> {
        let is_in_embedded = {
            let nodes = self.nodes.borrow();
            let top = Self::top(&nodes, node);
            top.is_some_and(|top| self.is_embedded(top))
                && Self::context_menu_around(&nodes, node).is_none()
        };
        if is_in_embedded {
            return Err(ActionError::Unsupported);
        }
        let item = self.with_node(node, |entry| Some(entry.entry.as_ref()?.item.clone()));
        let item = item.flatten().ok_or(ActionError::StaleNode(node))?;
        if !self.is_entry_on(node) {
            return Err(ActionError::Disabled);
        }
        match sys::choose_entry(self.main, &item) {
            true => Ok(()),
            false => Err(ActionError::Failed("the entry has told nobody".into())),
        }
    }

    // ----------------------------------------------------- the keys -----

    /// Whether a view of the application has the focus of a window.
    pub fn is_in_host(&self, window: &NSWindow) -> bool {
        let focus = self.focus_in(window);
        let kind = focus.and_then(|focus| self.with_node(focus, |entry| entry.kind));
        kind == Some(WidgetKind::NativeHost)
    }

    /// Looks what an event means for the Menus, before anything in the window gets it, and
    /// chooses the item if there is one. `is_left` says that a view of the application had
    /// the key and has left it.
    pub fn press(&self, window: &NSWindow, event: &NSEvent, is_left: bool) -> Press {
        let Some(repeats) = sys::repeats(event) else {
            return Press::Free;
        };
        let key = Some(event.keyCode());
        if !repeats {
            self.chosen_with.set(None);
        } else if self.chosen_with.get() == key {
            // Until it is let go, whatever has the focus by now.
            return Press::Taken;
        }
        let Some(root) = self.node_of(window) else {
            return Press::Free;
        };
        let shortcut = self.with_window(self.window_below(root), |window| {
            let mut shown = window.menus.shortcuts.iter().map(|(_, shortcut)| *shortcut);
            shown.find(|shortcut| keys::fits(event, *shortcut))
        });
        let Some(shortcut) = shortcut.flatten() else {
            return Press::Free;
        };
        let focus = self.focus_in(window);
        let kind = focus.and_then(|focus| self.with_node(focus, |entry| entry.kind));
        let is_kept = kind.is_some_and(|kind| {
            kind.keeps(&shortcut) || kind == WidgetKind::NativeHost && !is_left
        });
        if is_kept {
            return Press::Kept;
        }
        if sys::is_composing(window) {
            // One for Chinese takes a letter with Command for a part of the word.
            let held = event.modifierFlags();
            return match held.contains(NSEventModifierFlags::Command) {
                true => Press::Taken,
                false => Press::Kept,
            };
        }
        // The editing roles are for AppKit, with the menu that `menu_bar.rs` has for them.
        let of_role = |role| keys::of_role(role).filter(|_| sys::edit_of(role).is_none());
        let items = self.sink.shortcuts(root, of_role);
        let mut items = items.into_iter();
        let Some((item, _)) = items.find(|(_, shortcut)| keys::fits(event, *shortcut)) else {
            return Press::Free;
        };
        if !repeats {
            self.chosen_with.set(key);
            let own = self.with_node(item, |entry| Some(entry.entry.as_ref()?.item.clone()));
            if let Some(own) = own.flatten() {
                self.choose_item(item, &own);
            }
        }
        Press::Taken
    }

    /// Closes what is open of the bar, if a Window has it.
    pub fn close_bar(&self, window: NodeId) {
        let menus = self.with_window(window, |window| window.menus.entries.clone());
        for entry in menus.unwrap_or_default() {
            if let Some(menu) = entry.submenu() {
                menu.cancelTrackingWithoutAnimation();
            }
        }
        menu_bar::close(self, window);
    }
}
