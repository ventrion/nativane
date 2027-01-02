//! The context menus of the nodes: a popover at the pointer, or at the control with the
//! focus, with the same model and the same actions as a menu of the bar, see
//! [`crate::menu`].
//!
//! A node that has one listens for the right button after what is in it, so the
//! innermost one opens, and the widget in a NativeHost keeps the clicks that it uses.
//! GTK gives nothing to a disabled control, but goes on with what is around it.

use std::cell::Cell;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{gdk, glib, graphene};
use nativane_core::{NodeId, Op, WidgetKind};

use crate::backend::{Shared, find};
use crate::menu::GROUP;
use crate::table::Table;
use crate::tabs;
use crate::text_area::TextArea;

/// Names the controllers of a node that has one, and the style of one that is open.
pub(crate) const NAME: &str = "nativane-context-menu";

/// One that is open.
pub(crate) struct Open {
    /// What its node is in.
    root: Option<NodeId>,
    menu: NodeId,
    popover: gtk4::PopoverMenu,
    /// What had the focus, which gets it back.
    before: glib::WeakRef<gtk4::Widget>,
    /// Whether it had the focus as GTK closed it, and the application has given it to
    /// nothing since. With the next drawing GTK gives that to any other control.
    had_focus: Cell<bool>,
}

/// Gives the popover of a context menu its size once GTK has put in what it adds
/// only after it has asked for that size, such as the line above a section. GTK
/// gives a popover a new size when its parent is allocated, which a widget with a
/// layout manager does, but not a label or a field, the parents of many of these.
fn fit(popover: &gtk4::PopoverMenu) {
    let popover = popover.downgrade();
    // GTK shows those lines in an idle that it has asked for before this one.
    // It may wait while the loop is never idle: only the size is at stake, which nobody
    // waits for.
    glib::idle_add_local_once(move || {
        if let Some(popover) = popover.upgrade().filter(|popover| popover.is_mapped()) {
            popover.queue_resize();
            popover.present();
        }
    });
}

impl Open {
    /// Whether the focus of its window is there because of it. As it closes, GTK gives it
    /// to what is around it.
    fn has_focus(&self, focus: Option<&gtk4::Widget>) -> bool {
        focus
            .is_none_or(|focus| focus.is_ancestor(&self.popover) || self.popover.is_ancestor(focus))
    }

    pub fn is_in(&self, root: NodeId) -> bool {
        self.root == Some(root)
    }
}

/// One that is to open at a node once a turn has handled the selection of a row.
pub(crate) struct Asked {
    node: NodeId,
    root: glib::WeakRef<gtk4::Widget>,
    at: graphene::Point,
}

impl Shared {
    /// Gives a node a context menu, or takes away the one that it has.
    pub fn set_context_menu(&self, node: NodeId, menu: Option<NodeId>) {
        let old = {
            let mut nodes = self.nodes.borrow_mut();
            if let Some(entry) = menu.and_then(|menu| nodes.get_mut(&menu)) {
                entry.parent = Some(node);
            }
            let mut owners = self.menus.owners.borrow_mut();
            let old = owners.iter().find(|(_, owner)| **owner == node);
            let old = old.map(|(menu, _)| *menu);
            if let Some(old) = old {
                owners.remove(&old);
                if let Some(entry) = nodes.get_mut(&old) {
                    entry.parent = None;
                }
            }
            owners.extend(menu.map(|menu| (menu, node)));
            old
        };
        if self.menus.open.borrow().as_ref().map(|open| open.menu) == old && old.is_some() {
            self.close_context_menu();
        }
        let Some(widget) = self.widget(node) else {
            return;
        };
        let controllers = widget.observe_controllers();
        let all = (0..controllers.n_items()).filter_map(|place| controllers.item(place));
        let all = all.filter_map(|one| one.downcast::<gtk4::EventController>().ok());
        let ours: Vec<_> = all
            .filter(|one| one.name().as_deref() == Some(NAME))
            .collect();
        match menu {
            Some(_) if ours.is_empty() => self.listen_for_menu(node, &widget),
            None => ours.iter().for_each(|one| widget.remove_controller(one)),
            Some(_) => {}
        }
    }

    fn listen_for_menu(&self, node: NodeId, widget: &gtk4::Widget) {
        let id = self.id;
        let is_text = self.kind(node).is_some_and(has_text_menu);
        let click = gtk4::GestureClick::new();
        click.set_button(gdk::BUTTON_SECONDARY);
        click.set_name(Some(NAME));
        if is_text {
            // Before the menu that a GtkText or a GtkTextView has itself.
            click.set_propagation_phase(gtk4::PropagationPhase::Capture);
        }
        click.connect_pressed(move |click, _, x, y| {
            if find(id).is_some_and(|shared| shared.menu_asked(node, x, y)) {
                click.set_state(gtk4::EventSequenceState::Claimed);
            }
        });
        widget.add_controller(click);
        // It selects a word in a text.
        if !is_text {
            let long = gtk4::GestureLongPress::new();
            long.set_touch_only(true);
            long.set_name(Some(NAME));
            long.connect_pressed(move |long, x, y| {
                if find(id).is_some_and(|shared| shared.menu_asked(node, x, y)) {
                    long.set_state(gtk4::EventSequenceState::Claimed);
                }
            });
            widget.add_controller(long);
        }
    }

    /// Has a Slider or a Table leave the right button to the menu that opens there, its own
    /// or that of a node around it. The handle and the headers of GTK would keep it.
    pub fn listen_before(&self, node: NodeId, widget: &gtk4::Widget) {
        let id = self.id;
        let click = gtk4::GestureClick::new();
        click.set_button(gdk::BUTTON_SECONDARY);
        click.set_propagation_phase(gtk4::PropagationPhase::Capture);
        click.connect_pressed(move |click, _, x, y| {
            let opens = |shared: Rc<Shared>| {
                let (owner, _) = shared.sink.context_menu_at(node)?;
                let widget = shared.widget(node).zip(shared.widget(owner));
                let place = graphene::Point::new(x as f32, y as f32);
                let place = widget.and_then(|(from, to)| from.compute_point(&to, &place))?;
                Some(shared.menu_asked(owner, place.x().into(), place.y().into()))
            };
            if find(id).and_then(opens) == Some(true) {
                click.set_state(gtk4::EventSequenceState::Claimed);
            }
        });
        widget.add_controller(click);
    }

    /// The user asks for a menu at a place of a node that has one. Returns whether it
    /// opens.
    fn menu_asked(&self, node: NodeId, x: f64, y: f64) -> bool {
        // One that still waits for a turn is not to open over what is asked for now.
        self.menus.asked.take();
        let is_own = |(owner, _): &(NodeId, NodeId)| *owner == node;
        let Some((_, menu)) = self.sink.context_menu_at(node).filter(is_own) else {
            return false;
        };
        let Some(widget) = self.widget(node) else {
            return false;
        };
        let under = widget.pick(x, y, gtk4::PickFlags::DEFAULT);
        let holder = under.clone().and_then(|under| self.holder(under));
        if holder.is_some_and(|(under, kind)| has_text_menu(kind) && under != node) {
            // It has a menu of its own. At its edge and on its bars, none opens.
            return false;
        }
        let at = graphene::Point::new(x as f32, y as f32);
        let is_bar =
            |under: &gtk4::Widget| under.ancestor(gtk4::Scrollbar::static_type()).is_some();
        if under.as_ref().is_some_and(is_bar) {
            // GTK does what it does with it.
            return false;
        }
        // The caret stays, and so does what is selected.
        if let Some(text) = text_of(&widget) {
            if !text.has_focus() {
                text.grab_focus_without_selecting();
            }
        } else if let Some(area) = widget.downcast_ref::<TextArea>() {
            area.view().grab_focus();
        }
        let table = under.and_then(|under| under.ancestor(Table::static_type()));
        if let Some(table) = table.and_downcast::<Table>()
            && let Some(place) = widget.compute_point(&table, &at)
            && let Some(row) = table.row_at(f64::from(place.y()))
        {
            // That it is the row with the focus gives it to nobody who has none.
            table.focus_row(row);
            table.take_focus();
            let selected = table.selected();
            let is_new = !selected.iter().any(|rows| rows.contains(&row));
            if is_new {
                table.choose(std::iter::once(row..row + 1).collect());
            }
            let node = holder.map_or(node, |(under, _)| under);
            if (is_new || self.is_turn_asked()) && self.open_after_turn(node, &widget, &at) {
                return true;
            }
        }
        self.open_context_menu(node, menu, &at);
        true
    }

    /// Has a menu open at a place in a widget once a turn has told the application what the
    /// user has selected in a Table: the handler may change which menu there is.
    fn open_after_turn(&self, node: NodeId, widget: &gtk4::Widget, at: &graphene::Point) -> bool {
        let root = widget.root();
        let place = root.and_then(|root| Some((widget.compute_point(&root, at)?, root)));
        let asked = place.map(|(at, root)| Asked {
            node,
            root: root.upcast::<gtk4::Widget>().downgrade(),
            at,
        });
        let is_asked = asked.is_some();
        self.menus.asked.replace(asked);
        is_asked
    }

    /// Opens the menu that waits for a turn, after one.
    pub fn open_asked_menu(&self) {
        let Some(asked) = self.menus.asked.take() else {
            return;
        };
        let Some((owner, menu)) = self.sink.context_menu_at(asked.node) else {
            return;
        };
        if let Some((root, widget)) = asked.root.upgrade().zip(self.widget(owner))
            && let Some(at) = root.compute_point(&widget, &asked.at)
        {
            self.open_context_menu(owner, menu, &at);
        }
    }

    /// The key for a menu, or Shift+F10, was pressed on its way to the control with the
    /// focus, or `after` the widget in a NativeHost has left it. Returns whether that is
    /// done with.
    pub fn menu_key_pressed(
        &self,
        window: &gtk4::Window,
        event: &gdk::KeyEvent,
        after: Option<NodeId>,
    ) -> bool {
        let held = event.modifier_state() & gtk4::accelerator_get_default_mod_mask();
        let is_key = match event.keyval() {
            gdk::Key::Menu => held.is_empty(),
            gdk::Key::F10 => held == gdk::ModifierType::SHIFT_MASK,
            _ => false,
        };
        let focus = gtk4::prelude::GtkWindowExt::focus(window).filter(|_| is_key);
        let Some(focus) = focus else {
            return false;
        };
        let Some((node, kind)) = self.holder(focus.clone()) else {
            return false;
        };
        if kind == WidgetKind::NativeHost && after != Some(node) {
            return false;
        }
        let Some((owner, menu)) = self.sink.context_menu_at(node) else {
            return false;
        };
        // It has a menu of its own.
        if has_text_menu(kind) && owner != node {
            return false;
        }
        let Some((widget, control)) = self.widget(owner).zip(self.widget(node)) else {
            return false;
        };
        let part = control.downcast_ref::<Table>();
        let part = part.and_then(|table| table.focused_part(&focus));
        let below = match part {
            Some((top, height)) => top + height,
            None => f64::from(control.height()),
        };
        let below = below.clamp(0.0, f64::from(control.height()));
        let below = graphene::Point::new(0.0, below as f32);
        let at = control.compute_point(&widget, &below);
        if self.keys.borrow_mut().take() {
            self.menus.asked.take();
            let waits = part.is_some() && self.is_turn_asked();
            if waits && self.open_after_turn(node, &control, &below) {
                return true;
            }
            self.open_context_menu(owner, menu, &at.unwrap_or_else(graphene::Point::zero));
        }
        true
    }

    fn open_context_menu(&self, owner: NodeId, menu: NodeId, at: &graphene::Point) {
        let Some(widget) = self.widget(owner) else {
            return;
        };
        self.close_context_menu();
        let Some(model) = self.model_of(menu) else {
            return;
        };
        let root = self.top(owner);
        let window = root.and_then(|root| Some((root, self.gtk_window(root)?)));
        // Of a program that has embedded the node, its own window.
        let focus = match &window {
            Some((root, window)) => self.focus_of_content(*root, window),
            None => widget.root().and_then(|root| root.focus()),
        };
        let popover = gtk4::PopoverMenu::from_model_full(&model, gtk4::PopoverMenuFlags::NESTED);
        popover.insert_action_group(GROUP, Some(&self.menus.actions));
        popover.add_css_class(NAME);
        popover.set_has_arrow(false);
        popover.set_halign(gtk4::Align::Start);
        popover.set_position(gtk4::PositionType::Bottom);
        let (x, y) = (at.x().round() as i32, at.y().round() as i32);
        popover.set_pointing_to(Some(&gdk::Rectangle::new(x, y, 1, 1)));
        popover.set_parent(&widget);
        let before = glib::WeakRef::new();
        before.set(focus.as_ref());
        self.menus.open.replace(Some(Open {
            root,
            menu,
            popover: popover.clone(),
            before,
            had_focus: Cell::new(false),
        }));
        let id = self.id;
        popover.connect_closed(move |popover| {
            if let Some(shared) = find(id) {
                let open = shared.menus.open.borrow();
                let open = open.as_ref().filter(|open| open.popover == *popover);
                let focus = popover.root().and_then(|root| root.focus());
                open.inspect(|open| open.had_focus.set(open.has_focus(focus.as_ref())));
            }
            let popover = popover.downgrade();
            // GTK is not done with it: it is about to activate the item.
            let close = move |shared: &Shared| {
                let is_open = popover.upgrade().is_some_and(|popover| {
                    let open = shared.menus.open.borrow();
                    open.as_ref().is_some_and(|open| open.popover == popover)
                });
                if is_open {
                    shared.close_context_menu();
                }
            };
            if let Some(shared) = find(id) {
                shared.later(close);
            }
        });
        if let Some((root, window)) = &window {
            self.refresh_edits(*root, window);
        }
        self.name_entries(&popover, root.unwrap_or(owner), menu);
        popover.popup();
        fit(&popover);
    }

    /// Closes the context menu that is open in a node that these ops take out of its
    /// parent, while the focus can still go back to the rest of the window.
    pub fn close_menu_of_removed(&self, ops: &[Op]) {
        let open = self.menus.open.borrow().as_ref().map(|o| o.popover.clone());
        if open.is_some_and(|open| self.removed(ops).any(|widget| open.is_ancestor(&widget))) {
            self.close_context_menu();
        }
    }

    /// The application has given the focus, as with the handler of an item: it stays
    /// there, also if the menu has yet to close.
    pub fn keep_given_focus(&self) {
        if let Some(open) = self.menus.open.borrow().as_ref() {
            open.had_focus.set(false);
        }
    }

    /// The focus that comes back when the menu closes may be on a page that has gone
    /// meanwhile: then it is that of its Tabs, as without a menu.
    pub fn follow_page(&self) {
        if let Some(open) = self.menus.open.borrow().as_ref()
            && let Some(before) = open.before.upgrade()
            && let Some(tabs) = tabs::hiding(&before)
        {
            open.before.set(Some(tabs.notebook().upcast_ref()));
        }
    }

    /// Closes the context menu that is open, and gives the focus back.
    pub fn close_context_menu(&self) {
        let Some(open) = self.menus.open.take() else {
            return;
        };
        let root = open.popover.root();
        let focus = root.as_ref().and_then(|root| root.focus());
        let is_lost = open.had_focus.get() || open.has_focus(focus.as_ref());
        open.popover.popdown();
        let before = open.before.upgrade();
        let is_usable = |widget: &gtk4::Widget| {
            widget.root() == root && widget.is_mapped() && widget.is_sensitive()
        };
        if let Some(root) = root.as_ref().filter(|_| is_lost) {
            let before = before.filter(is_usable);
            self.busy(|| match before.as_ref().and_then(text_of) {
                // GTK would select all of the text, as Tab does.
                Some(text) => {
                    text.grab_focus_without_selecting();
                }
                None => root.set_focus(before.as_ref()),
            });
        }
        open.popover.unparent();
    }

    /// Shows in the menu that is open what has changed in a context menu.
    pub fn sync_context_menu(&self, menu: NodeId) {
        self.write_menu(menu, true);
        let open = {
            let open = self.menus.open.borrow();
            let open = open.as_ref().filter(|open| open.menu == menu);
            open.map(|open| (open.popover.clone(), open.root))
        };
        if let Some((popover, root)) = open {
            fit(&popover);
            self.name_entries(&popover, root.unwrap_or(menu), menu);
            // The entry that had it may be gone, and the keys would go past the menu.
            let focus = popover.root().and_then(|root| root.focus());
            if !focus.is_some_and(|focus| focus.is_ancestor(&popover)) {
                popover.child_focus(gtk4::DirectionType::TabForward);
            }
            if let Some((root, window)) = root.and_then(|r| Some((r, self.gtk_window(r)?))) {
                self.refresh_edits(root, &window);
            }
        }
    }

    /// The context menu that a node is, or is in.
    pub fn context_menu_around(&self, node: NodeId) -> Option<NodeId> {
        let nodes = self.nodes.borrow();
        let owners = self.menus.owners.borrow();
        let above = |id: &NodeId| nodes.get(id)?.parent;
        let mut path = std::iter::successors(Some(node), above);
        path.find(|id| owners.contains_key(id))
    }

    /// Whether a widget is the context menu that is open.
    pub fn is_context_menu(&self, widget: &gtk4::Widget) -> bool {
        let open = self.menus.open.borrow();
        open.as_ref().is_some_and(|open| open.popover == *widget)
    }

    pub fn is_in_context_menu(&self, widget: &gtk4::Widget) -> bool {
        let open = self.menus.open.borrow();
        open.as_ref()
            .is_some_and(|open| widget.is_ancestor(&open.popover))
    }

    /// What had the focus in a window before its context menu was opened, as long as that
    /// has it.
    pub fn focus_before_menu(
        &self,
        root: NodeId,
        focus: Option<&gtk4::Widget>,
    ) -> Option<Option<gtk4::Widget>> {
        let open = self.menus.open.borrow();
        let open = open.as_ref().filter(|open| open.root == Some(root))?;
        open.has_focus(focus).then(|| open.before.upgrade())
    }
}

/// Whether GTK has a menu for the text of a control.
fn has_text_menu(kind: WidgetKind) -> bool {
    matches!(kind, WidgetKind::TextInput | WidgetKind::TextArea)
}

/// The text of a TextInput, or the widget itself if it is one.
fn text_of(widget: &gtk4::Widget) -> Option<gtk4::Text> {
    let text = widget.downcast_ref::<gtk4::Entry>();
    let text = text.and_then(|entry| entry.delegate()).and_downcast();
    text.or_else(|| widget.clone().downcast().ok())
}
