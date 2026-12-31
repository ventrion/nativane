//! The Menus of a Window: the menu of Windows for each, its entries, and the keys of
//! their shortcuts.
//!
//! The menus stay the same ones while their entries change, so that one which is open
//! shows a change at once. Only when the menu of an entry goes away, Windows closes
//! what is open.

use std::collections::HashMap;

use nativane_core::{
    ActionError, BackendError, EnumValue, Key, MenuRole, NodeId, Op, Shortcut, Value, WidgetKind,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::HDC;

use crate::backend::{Node, Shared, Signal};
use crate::sys::{
    self, Area, Composition, Entry, EntryKind, EntryState, FontKey, MenuHandle, Popup, Press,
    Taken, Theme,
};

/// An entry as a menu has it, and what a screen reader is told of it.
#[derive(Clone, PartialEq)]
struct Line {
    node: NodeId,
    entry: Entry,
    label: String,
    description: String,
}

/// What only a Menu, a MenuItem or a Separator in a Menu has.
pub(crate) struct MenuEntry {
    /// The number of the entry, once it has one.
    id: Option<u32>,
    shortcut: Option<Shortcut>,
    role: MenuRole,
    /// Of a Menu.
    popup: Option<Popup>,
    lines: Vec<Line>,
}

/// The bar of a Window. It is the window's from the start, and goes with it.
pub(crate) struct Bar {
    handle: MenuHandle,
    lines: Vec<Line>,
}

impl MenuEntry {
    pub fn new(kind: WidgetKind, theme: &Theme) -> Result<MenuEntry, BackendError> {
        let popup = (kind == WidgetKind::Menu).then(Popup::new).transpose();
        let popup = popup
            .map_err(|error| BackendError::new(format!("Windows cannot make a menu: {error}")))?;
        if let Some(popup) = &popup {
            sys::color_menu(popup.handle(), theme);
        }
        Ok(MenuEntry {
            id: None,
            shortcut: None,
            role: MenuRole::None,
            popup,
            lines: Vec::new(),
        })
    }

    /// The menu of Windows of a Menu.
    pub fn popup(&self) -> Option<&Popup> {
        self.popup.as_ref()
    }

    /// A `shortcut` or a `role`.
    pub fn set(&mut self, value: &Value) {
        match value {
            Value::String(text) => self.shortcut = text.parse().ok(),
            Value::Enum(EnumValue::MenuRole(role)) => self.role = *role,
            _ => {}
        }
    }
}

/// The numbers of the entries, by which Windows says what was chosen.
#[derive(Default)]
pub(crate) struct ItemIds {
    last: u32,
    nodes: HashMap<u32, NodeId>,
}

impl ItemIds {
    /// Windows has 16 bits for them. Its dialogs use the lowest, also for Escape, and the
    /// menu of the icon the highest.
    const ALL: std::ops::Range<u32> = 0x1000..0xf000;

    /// One that nobody has, and that was not used lately: Windows may still be about to
    /// tell of an entry that is gone. 0, which nobody can choose, if there is none.
    fn take(&mut self, node: NodeId) -> u32 {
        let count = Self::ALL.end - Self::ALL.start;
        let mut next = (1..=count).map(|step| Self::ALL.start + (self.last + step) % count);
        let Some(id) = next.find(|id| !self.nodes.contains_key(id)) else {
            return 0;
        };
        self.last = id - Self::ALL.start;
        self.nodes.insert(id, node);
        id
    }
}

/// How the applications of Windows call it.
fn text_of(role: MenuRole) -> &'static str {
    match role {
        MenuRole::None => "",
        MenuRole::About => "About",
        MenuRole::Settings => "Settings",
        MenuRole::Quit => "Exit",
        MenuRole::Undo => "Undo",
        MenuRole::Redo => "Redo",
        MenuRole::Cut => "Cut",
        MenuRole::Copy => "Copy",
        MenuRole::Paste => "Paste",
        MenuRole::SelectAll => "Select all",
    }
}

/// The keys that a menu shows for a role.
fn keys_of(role: MenuRole) -> Option<Shortcut> {
    let key = match role {
        MenuRole::None | MenuRole::About => return None,
        MenuRole::Settings => ',',
        MenuRole::Quit => 'Q',
        MenuRole::Undo => 'Z',
        MenuRole::Redo => 'Y',
        MenuRole::Cut => 'X',
        MenuRole::Copy => 'C',
        MenuRole::Paste => 'V',
        MenuRole::SelectAll => 'A',
    };
    Some(Shortcut {
        ctrl: true,
        alt: false,
        shift: false,
        key: Key::Character(key),
    })
}

/// Whether the control with the focus does it, and not the application or the core.
fn is_edit(role: MenuRole) -> bool {
    match role {
        MenuRole::None | MenuRole::About | MenuRole::Settings | MenuRole::Quit => false,
        MenuRole::Undo
        | MenuRole::Redo
        | MenuRole::Cut
        | MenuRole::Copy
        | MenuRole::Paste
        | MenuRole::SelectAll => true,
    }
}

/// A text as an entry shows it. A tab would begin its keys.
pub(crate) fn one_line(text: &str) -> String {
    text.replace("\r\n", " ").replace(['\r', '\n', '\t'], " ")
}

impl Shared {
    // ------------------------------------------------------ the menus -----

    /// The Menu, or the Window with Menus, whose entries are others after an op.
    pub fn menu_around(&self, op: &Op) -> Option<NodeId> {
        let nodes = self.nodes.borrow();
        let kind = |node: &NodeId| nodes.get(node).map(|entry| entry.kind);
        let (parent, child) = match op {
            Op::Insert { parent, child, .. } | Op::Remove { parent, child } => (*parent, *child),
            Op::Set { node, .. } | Op::Destroy { node } => (nodes.get(node)?.parent?, *node),
            _ => return None,
        };
        // One that a Button has is its context menu, which it does not show itself.
        let has_menus = match kind(&parent)? {
            WidgetKind::Menu => true,
            WidgetKind::Window => kind(&child) == Some(WidgetKind::Menu),
            _ => false,
        };
        has_menus.then_some(parent)
    }

    /// To be called before the window of a bar is destroyed: the Menus outlive it, and
    /// Windows wants the names back.
    pub fn forget_bar(&self, bar: &Bar) {
        self.name_lines(bar.handle, &bar.lines, &[]);
        sys::clear_bar(bar.handle);
    }

    /// Forgets what is destroyed, but for the menu, which something may still show.
    pub fn forget_entry(&self, entry: MenuEntry) -> Option<Popup> {
        if let Some(id) = entry.id {
            self.item_ids.borrow_mut().nodes.remove(&id);
        }
        if let Some(popup) = &entry.popup {
            self.name_lines(popup.handle(), &entry.lines, &[]);
        }
        entry.popup
    }

    /// Has a Menu, or the bar of a Window, show its entries. It may be gone by now.
    pub fn write_menu(&self, parent: NodeId) {
        let found = {
            let mut nodes = self.nodes.borrow_mut();
            let Some(entry) = nodes.get_mut(&parent) else {
                return;
            };
            let popup = entry.entry.popup.as_ref().map(Popup::handle);
            if let Some(popup) = popup {
                Some((popup, std::mem::take(&mut entry.entry.lines)))
            } else {
                let bar = entry.window.as_ref().and_then(|window| window.bar.as_ref());
                bar.map(|bar| (bar.handle, bar.lines.clone()))
            }
        };
        let lines = self.lines(parent);
        let window = self.with_window(parent, |window| window.handle);
        if self.is_embedded(parent) {
            // The menu bar is that of the window around it, and a child window cannot have one.
            return;
        }
        let Some(window) = window else {
            if let Some((menu, has)) = found {
                self.splice(menu, &has, &lines);
                if let Some(entry) = self.nodes.borrow_mut().get_mut(&parent) {
                    entry.entry.lines = lines;
                }
            }
            return;
        };
        match found {
            Some((_, has)) if has == lines => {}
            None if lines.is_empty() => {}
            Some((bar, has)) if lines.is_empty() => {
                sys::close_menu_in(window);
                self.name_lines(bar, &has, &[]);
                self.refit(parent, || {
                    self.with_window(parent, |window| window.bar = None);
                    sys::remove_bar(window, bar);
                });
            }
            found => self.refit(parent, || {
                let new = || {
                    let bar = sys::add_bar(window)?;
                    sys::color_menu(bar, &self.theme());
                    Some((bar, Vec::new()))
                };
                let Some((handle, has)) = found.or_else(new) else {
                    return;
                };
                self.splice(handle, &has, &lines);
                self.with_window(parent, |window| window.bar = Some(Bar { handle, lines }));
                sys::draw_bar(window);
            }),
        }
    }

    fn has_bar(&self, window: NodeId) -> bool {
        self.with_window(window, |window| window.bar.is_some()) == Some(true)
    }

    /// What a Menu, or the bar of a Window, is to show.
    fn lines(&self, parent: NodeId) -> Vec<Line> {
        let drawn_with = {
            let nodes = self.nodes.borrow();
            let dpi = self.surroundings(&nodes, parent).dpi;
            self.theme().is_dark.then(|| sys::font_key(dpi))
        };
        let mut edits = Vec::new();
        let mut lines: Vec<Line> = {
            let mut nodes = self.nodes.borrow_mut();
            let Some(entry) = nodes.get(&parent) else {
                return Vec::new();
            };
            let is_bar = entry.window.is_some();
            let children = entry.children.clone().into_iter();
            children
                .filter_map(|node| {
                    let entry = nodes.get_mut(&node)?;
                    if !entry.visible || is_bar && entry.kind != WidgetKind::Menu {
                        return None;
                    }
                    let own = &mut entry.entry;
                    let id = *own
                        .id
                        .get_or_insert_with(|| self.item_ids.borrow_mut().take(node));
                    if is_edit(own.role) {
                        edits.push((node, own.role));
                    }
                    Some(line_of(node, id, entry, drawn_with))
                })
                .collect()
        };
        let window = Self::top(&self.nodes.borrow(), parent);
        for (node, role) in edits {
            let can = window.is_some_and(|window| self.can_edit(window, role));
            if let Some(line) = lines.iter_mut().find(|line| line.node == node) {
                line.entry.is_enabled &= can;
            }
        }
        lines
    }

    /// Has a menu show other entries, and touches only those that change.
    fn splice(&self, menu: MenuHandle, has: &[Line], wanted: &[Line]) {
        // Windows shows no text of an entry that somebody else has drawn before.
        let is_drawn = |line: &Line| line.entry.drawn_with.is_some();
        let is_same = |(a, b): &(&Line, &Line)| a.node == b.node && is_drawn(a) == is_drawn(b);
        let start = has.iter().zip(wanted).take_while(is_same).count();
        let rest = has.len().min(wanted.len()) - start;
        let ends = has.iter().rev().zip(wanted.iter().rev()).take(rest);
        let end = ends.take_while(is_same).count();
        let gone = &has[start..has.len() - end];
        // The menu of one of them may be open.
        if gone
            .iter()
            .any(|line| matches!(line.entry.kind, EntryKind::Menu(_)))
        {
            self.close_menus();
        }
        for _ in gone {
            sys::remove_entry(menu, start);
        }
        let new = start..wanted.len() - end;
        for place in new.clone() {
            sys::insert_entry(menu, place, &wanted[place].entry);
        }
        let had = |place: usize| match place {
            place if place < start => Some(&has[place]),
            place if new.contains(&place) => None,
            place => Some(&has[place + has.len() - wanted.len()]),
        };
        for (place, line) in wanted.iter().enumerate() {
            if had(place).is_some_and(|had| had.entry != line.entry) {
                sys::change_entry(menu, place, &line.entry);
            }
        }
        self.name_lines(menu, has, wanted);
    }

    /// Tells screen readers of the entries of a menu, which they know by their places.
    fn name_lines(&self, menu: MenuHandle, has: &[Line], wanted: &[Line]) {
        let names = |lines: &[Line], place: usize| {
            let line = lines.get(place);
            line.map_or_else(Default::default, |line| {
                (line.label.clone(), line.description.clone())
            })
        };
        for place in 0..has.len().max(wanted.len()) {
            let (label, description) = names(wanted, place);
            if names(has, place) != (label.clone(), description.clone()) {
                self.names.set_entry(menu, place, &label, &description);
            }
        }
    }

    /// Has all menus look as they are to look now.
    pub fn renew_menus(&self) {
        let theme = self.theme();
        let menus: Vec<(NodeId, MenuHandle)> = {
            let nodes = self.nodes.borrow();
            let menu = |entry: &Node| {
                let popup = entry.entry.popup.as_ref().map(Popup::handle);
                popup.or_else(|| Some(entry.window.as_ref()?.bar.as_ref()?.handle))
            };
            let menus = nodes.iter();
            menus
                .filter_map(|(node, entry)| Some((*node, menu(entry)?)))
                .collect()
        };
        for (node, menu) in menus {
            sys::color_menu(menu, &theme);
            self.write_menu(node);
        }
    }

    /// The entry with this number, whether it is in the bar, and the scale of the window.
    fn entry(&self, window: NodeId, id: u32) -> Option<(Entry, bool, u32)> {
        let item = self.item_ids.borrow().nodes.get(&id).copied()?;
        let nodes = self.nodes.borrow();
        let bar = nodes.get(&window)?.window.as_ref()?;
        let parent = nodes.get(&item)?.parent?;
        let is_in_bar = parent == window;
        let lines = match &bar.bar {
            Some(bar) if is_in_bar => &bar.lines,
            _ => &nodes.get(&parent)?.entry.lines,
        };
        let line = lines.iter().find(|line| line.node == item);
        // Windows may ask before the entry is noted.
        let entry = match line {
            Some(line) => line.entry.clone(),
            None => line_of(item, id, nodes.get(&item)?, None).entry,
        };
        Some((entry, is_in_bar, bar.dpi))
    }

    pub fn entry_size(&self, window: NodeId, id: u32) -> Option<(i32, i32)> {
        let (entry, is_in_bar, dpi) = self.entry(window, id)?;
        let font = &self.fonts(dpi).font;
        Some(sys::entry_size(&entry, is_in_bar, font, dpi))
    }

    pub fn draw_entry(
        &self,
        window: NodeId,
        id: u32,
        context: HDC,
        area: Area,
        state: EntryState,
    ) -> Option<()> {
        let (entry, is_in_bar, dpi) = self.entry(window, id)?;
        let (font, theme) = (self.fonts(dpi), self.theme());
        let font = (&font.font, dpi);
        sys::draw_entry(context, area, &entry, is_in_bar, state, font, &theme);
        Some(())
    }

    /// Windows has drawn the frame of a window, with a light line below a dark bar.
    pub fn frame_drawn(&self, window: NodeId, handle: HWND) {
        let theme = self.theme();
        if theme.is_dark && self.has_bar(window) {
            sys::draw_below_bar(handle, &theme);
        }
    }

    fn close_menus(&self) {
        for (_, window) in self.windows() {
            sys::close_menu_in(window);
        }
    }

    /// Windows is about to open a menu, whose editing roles depend on the control with
    /// the focus.
    pub fn menu_opens(&self, menu: MenuHandle) {
        let found = {
            let nodes = self.nodes.borrow();
            let is_it = |entry: &Node| {
                let popup = entry.entry.popup.as_ref();
                popup.is_some_and(|popup| popup.handle() == menu)
            };
            nodes
                .iter()
                .find(|(_, entry)| is_it(entry))
                .map(|(node, _)| *node)
        };
        if let Some(node) = found {
            self.write_menu(node);
        }
    }

    // ------------------------------------------------- choosing items -----

    /// The user has chosen an entry of a menu. Returns whether it is one of the window.
    pub fn commanded(&self, window: NodeId, id: u32) -> bool {
        let item = self.item_ids.borrow().nodes.get(&id).copied();
        let is_in = |item: &NodeId| Self::top(&self.nodes.borrow(), *item) == Some(window);
        let Some(item) = item.filter(is_in) else {
            return false;
        };
        // Windows tells of it once the menu has closed. It may be disabled since.
        if self.is_operable(window, item) {
            let role = self.role(item);
            if is_edit(role) {
                self.edit(window, role);
            } else {
                self.signal(item, Signal::Click);
            }
        }
        true
    }

    fn is_operable(&self, window: NodeId, item: NodeId) -> bool {
        let nodes = self.nodes.borrow();
        let parent = |node: &NodeId| nodes.get(node).and_then(|entry| entry.parent);
        let mut around = std::iter::successors(Some(item), parent).filter_map(|n| nodes.get(&n));
        let is_on = around.all(|entry| entry.visible && entry.is_enabled());
        drop(nodes);
        is_on && !self.is_behind_dialog(window)
    }

    fn role(&self, item: NodeId) -> MenuRole {
        let nodes = self.nodes.borrow();
        nodes
            .get(&item)
            .map_or(MenuRole::None, |entry| entry.entry.role)
    }

    /// Chooses an item as the user does, whether its menu is open or not.
    pub fn choose_item(&self, item: NodeId) -> Result<(), ActionError> {
        let window = Self::top(&self.nodes.borrow(), item);
        let window = window.ok_or(ActionError::StaleNode(item))?;
        let handle = self.with_window(window, |window| window.handle);
        let handle = handle.ok_or(ActionError::Unsupported)?;
        if self.is_embedded(window) && !self.is_in_context_menu(item) {
            return Err(ActionError::Unsupported);
        }
        let role = self.role(item);
        let can = !is_edit(role) || self.can_edit(window, role);
        if !can || !self.is_operable(window, item) {
            return Err(ActionError::Disabled);
        }
        let nodes = self.nodes.borrow();
        let id = nodes.get(&item).and_then(|entry| entry.entry.id);
        drop(nodes);
        sys::command(handle, id.ok_or(ActionError::Hidden)?);
        Ok(())
    }

    /// Whether an item is in a context menu, and not in a Menu of a Window.
    fn is_in_context_menu(&self, item: NodeId) -> bool {
        let nodes = self.nodes.borrow();
        let parent = |node: &NodeId| nodes.get(node).and_then(|entry| entry.parent);
        std::iter::successors(Some(item), parent).any(|menu| {
            let owner = parent(&menu).and_then(|owner| nodes.get(&owner));
            owner.is_some_and(|owner| owner.context_menu == Some(menu))
        })
    }

    /// What the editing roles act on: the control with the focus, which keeps it while a
    /// menu is open.
    fn edited(&self, window: NodeId) -> Option<(WidgetKind, HWND)> {
        let focus = self.focus_in(window)?;
        let kind = sys::find_above(focus, |handle| self.kind_of(handle))?;
        Some((kind, focus))
    }

    fn can_edit(&self, window: NodeId, role: MenuRole) -> bool {
        match self.edited(window) {
            Some((WidgetKind::TextInput | WidgetKind::TextArea, input)) => {
                sys::can_edit(input, role) == Some(true)
            }
            // Nobody can say what a widget of the application makes of it.
            Some((WidgetKind::NativeHost, widget)) => sys::can_edit(widget, role) != Some(false),
            Some((WidgetKind::Table, table)) => {
                role == MenuRole::SelectAll && sys::takes_all_rows(table)
            }
            _ => false,
        }
    }

    fn edit(&self, window: NodeId, role: MenuRole) {
        if !self.can_edit(window, role) {
            return;
        }
        match self.edited(window) {
            Some((WidgetKind::Table, table)) => sys::select_all_rows(table),
            Some((_, control)) => sys::edit(control, role),
            None => {}
        }
    }

    // -------------------------------------------------------- the keys -----

    /// The item of a window that these keys choose, if the control with the focus does
    /// not keep them.
    fn item_for(&self, window: NodeId, press: Press, focus: Option<WidgetKind>) -> Option<NodeId> {
        // The control does the other editing keys itself.
        let of_role = |role| keys_of(role).filter(|_| !is_edit(role));
        let items = self.sink.shortcuts(window, of_role).into_iter();
        let mut items = items.filter(|(_, keys)| !focus.is_some_and(|kind| kind.keeps(keys)));
        items.find(|(_, keys)| press.is(keys)).map(|(item, _)| item)
    }

    /// Whether a key that is held has done its work: it has chosen something in a menu.
    fn is_used_up(&self, press: Press) -> bool {
        if press.is_first {
            self.chosen_key.set(None);
        }
        self.chosen_key.get() == Some(press.number())
    }

    /// Looks for an item that a key chooses, before the control with the focus gets it.
    /// Returns whether that was all.
    pub fn shortcut_pressed(&self, message: &Taken, target: HWND, window: HWND) -> bool {
        let Some(press) = message.press() else {
            return false;
        };
        if self.is_used_up(press) {
            return true;
        }
        // A widget of the application gets its keys before a menu does.
        let kind = || sys::find_above(target, |handle| self.kind_of(handle));
        if press.is_menu_key_held() && kind() != Some(WidgetKind::NativeHost) {
            return true;
        }
        let Some(root) = self.node_of(window).filter(|root| self.has_bar(*root)) else {
            return false;
        };
        let holder = sys::find_above(target, |handle| {
            Some((self.node_of(handle)?, self.kind_of(handle)?))
        });
        let (node, kind) = holder.unzip();
        let is_text = matches!(
            kind,
            Some(WidgetKind::TextInput | WidgetKind::TextArea | WidgetKind::NativeHost)
        );
        let is_composing = node.is_some_and(|node| self.composition(node) != Composition::None);
        if is_text && press.is_typing() || is_composing {
            return false;
        }
        let Some(item) = self.item_for(root, press, kind) else {
            return false;
        };
        message.note_with_alt(window);
        if press.is_first {
            self.chosen_key.set(Some(press.number()));
            // One that can do nothing takes the key all the same.
            let _ = self.choose_item(item);
        }
        true
    }

    /// A key has gone down while a menu of a window is open. Returns whether that is all.
    pub fn key_in_menu(&self, window: NodeId, handle: HWND, message: &Taken) -> bool {
        let Some(press) = message.press() else {
            return false;
        };
        if self.is_used_up(press) || press.is_menu_key_held() {
            return true;
        }
        let Some(item) = self.item_for(window, press, None) else {
            // Windows chooses again with each repetition, also in the menu that has just
            // opened, or that has opened with this key.
            let is_choice = press.is_choice();
            if is_choice {
                self.chosen_key.set(Some(press.number()));
            }
            return is_choice && !press.is_first;
        };
        if press.is_first {
            self.chosen_key.set(Some(press.number()));
            sys::close_menu_in(handle);
            let _ = self.choose_item(item);
        }
        true
    }
}

fn line_of(node: NodeId, id: u32, entry: &Node, drawn_with: Option<FontKey>) -> Line {
    let own = &entry.entry;
    let kind = match (entry.kind, &own.popup) {
        (WidgetKind::Menu, Some(popup)) => EntryKind::Menu(popup.handle()),
        (WidgetKind::Separator, _) => EntryKind::Separator,
        _ => EntryKind::Item,
    };
    let mut text = match entry.text.as_str() {
        "" => text_of(own.role).to_owned(),
        text => one_line(text),
    };
    let keys = own.shortcut.or_else(|| keys_of(own.role));
    let mut label = entry.label.clone();
    if label.is_empty() && text.contains('&') {
        // Windows would leave it out of the name.
        label.clone_from(&text);
    }
    if let Some(keys) = keys {
        text.push('\t');
        text.push_str(&sys::shown_keys(keys));
    }
    let is_item = kind == EntryKind::Item;
    Line {
        node,
        entry: Entry {
            id,
            kind,
            text,
            is_enabled: entry.is_enabled() || kind == EntryKind::Separator,
            // The mark has no effect together with a role.
            drawn_with,
            is_checked: is_item && own.role == MenuRole::None && entry.is_checked(),
        },
        label,
        description: entry.description.clone(),
    }
}
