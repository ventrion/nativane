//! The control of a Select: a GtkDropDown with a GtkStringList, in a widget of
//! the node's frame, which keeps the options and the value.
//!
//! The value is what the control has been given or what the user has chosen,
//! whichever came last, and it is looked up among the options whenever these
//! change. A GtkDropDown chooses one of its items whenever it has any, and is as
//! wide as that one. So while the value names no option, an empty item is in
//! front of the options, which the list does not show; and what the button shows
//! the chosen text in is as wide as the longest option.
//!
//! The row of the empty item has the keyboard when a list with nothing chosen
//! opens, so that Down goes to the first option. It cannot be made one that
//! takes no focus, as the list then has none at all and no key moves in it. So
//! the highlight is sent back when it returns there, and assistive technology is
//! told that the row is not there.

use std::cell::Cell;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::subclass::prelude::*;
use gtk4::{accessible, glib};
use nativane_core::Strings;

use crate::controls::{keep_left_to_right, left_to_right, without_nul};

/// The class of the row of the empty item, which takes no room.
pub(crate) const NO_ROW: &str = "nativane-no-option";

/// The class of a row that says anew whether it is there when it is shown.
const WATCHED_ROW: &str = "nativane-watched-row";

mod imp {
    use std::cell::{Cell, RefCell};

    use gtk4::glib;
    use gtk4::prelude::*;
    use gtk4::subclass::prelude::*;
    use nativane_core::Strings;

    pub struct Select {
        pub drop_down: gtk4::DropDown,
        pub model: gtk4::StringList,
        pub options: RefCell<Strings>,
        pub value: RefCell<String>,
        /// Set while the control is written, so that nothing is heard of it.
        pub is_writing: Cell<bool>,
    }

    impl Default for Select {
        fn default() -> Select {
            Select {
                drop_down: glib::Object::new(),
                model: glib::Object::new(),
                options: RefCell::default(),
                value: RefCell::default(),
                is_writing: Cell::new(false),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Select {
        const NAME: &'static str = "NativaneSelect";
        type Type = super::Select;
        type ParentType = gtk4::Box;
    }

    impl ObjectImpl for Select {}
    impl WidgetImpl for Select {
        // Also when a container of it is hidden or disabled: its list would
        // stay.
        fn unmap(&self) {
            self.obj().close_list();
            self.parent_unmap();
        }

        fn state_flags_changed(&self, old: &gtk4::StateFlags) {
            if !self.obj().is_sensitive() {
                self.obj().close_list();
            }
            self.parent_state_flags_changed(old);
        }
    }
    impl BoxImpl for Select {}

    /// What the button shows the chosen option in. By nature it is as wide as
    /// the longest one, and it cuts a text off where it has less.
    #[derive(Default)]
    pub struct Shown {
        pub label: gtk4::Label,
        pub select: glib::WeakRef<super::Select>,
        /// The width of the longest option, and the serial of the Pango
        /// context that it was laid out in: it changes with the font. To lay
        /// out every option takes long where there are many.
        pub longest: Cell<Option<(u32, i32)>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Shown {
        const NAME: &'static str = "NativaneSelectShown";
        type Type = super::Shown;
        type ParentType = gtk4::Widget;
    }

    impl ObjectImpl for Shown {
        fn dispose(&self) {
            self.label.unparent();
        }
    }

    impl WidgetImpl for Shown {
        fn measure(&self, orientation: gtk4::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let (min, natural, ..) = self.label.measure(orientation, for_size);
            if orientation == gtk4::Orientation::Vertical {
                return (min, natural, -1, -1);
            }
            (min, natural.max(self.longest()), -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            let area = gtk4::Allocation::new(0, 0, width, height);
            self.label.size_allocate(&area, baseline);
        }
    }

    impl Shown {
        fn longest(&self) -> i32 {
            let serial = self.label.pango_context().serial();
            if let Some((laid_out_with, width)) = self.longest.get()
                && laid_out_with == serial
            {
                return width;
            }
            let Some(select) = self.select.upgrade() else {
                return 0;
            };
            let layout = self.label.create_pango_layout(None);
            let options = select.imp().options.borrow();
            let widths = options.iter().map(|option| {
                layout.set_text(&super::as_shown(option));
                layout.pixel_size().0
            });
            let width = widths.max().unwrap_or(0);
            self.longest.set(Some((serial, width)));
            width
        }
    }
}

glib::wrapper! {
    pub struct Select(ObjectSubclass<imp::Select>)
        @extends gtk4::Box, gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget, gtk4::Orientable;
}

glib::wrapper! {
    pub struct Shown(ObjectSubclass<imp::Shown>)
        @extends gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

impl Shown {
    fn new(select: &Select) -> Shown {
        let shown: Shown = glib::Object::new();
        let imp = shown.imp();
        imp.select.set(Some(select));
        imp.label.set_xalign(0.0);
        imp.label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        imp.label.set_parent(&shown);
        shown.set_hexpand(true);
        keep_left_to_right(shown.upcast_ref());
        shown
    }
}

/// An option as the controls show it.
fn as_shown(option: &str) -> String {
    left_to_right(without_nul(option))
}

impl Select {
    pub(crate) fn new() -> Select {
        let select: Select = glib::Object::new();
        let drop_down = select.drop_down();
        // The list keeps the rows of GTK, with its mark at the chosen one.
        let rows = drop_down.factory();
        drop_down.set_list_factory(rows.as_ref());
        if let Some(rows) = rows.and_downcast::<gtk4::SignalListItemFactory>() {
            let select = select.downgrade();
            rows.connect_bind(move |_, item| {
                if let Some(select) = select.upgrade() {
                    select.tell_row(item);
                }
            });
        }
        drop_down.set_factory(Some(&button_factory(&select)));
        drop_down.set_model(Some(&select.imp().model));
        drop_down.set_hexpand(true);
        select.append(drop_down);
        select.watch_the_highlight();
        select.sync(true);
        select
    }

    pub(crate) fn drop_down(&self) -> &gtk4::DropDown {
        &self.imp().drop_down
    }

    /// What has the keyboard focus while the list is closed.
    pub(crate) fn button(&self) -> Option<gtk4::Widget> {
        self.drop_down().first_child()
    }

    /// Calls `heard` when the user has chosen an option.
    pub(crate) fn connect_choice(&self, heard: impl Fn() + 'static) {
        let select = self.downgrade();
        self.drop_down().connect_selected_notify(move |_| {
            let Some(select) = select.upgrade() else {
                return;
            };
            let chosen = select.chosen();
            if select.imp().is_writing.get() || chosen.is_empty() {
                return;
            }
            select.imp().value.replace(chosen);
            select.tell_value();
            // The empty item has had its day. Not from inside of the signal of
            // the model. It may wait while the loop is never idle: the value has
            // been told, and the item only shows in the list.
            let later = select.downgrade();
            glib::idle_add_local_once(move || {
                if let Some(select) = later.upgrade() {
                    select.sync(false);
                }
            });
            heard();
        });
    }

    /// The value, whether the control can show it or not.
    pub(crate) fn value(&self) -> String {
        self.imp().value.borrow().clone()
    }

    /// The option that the control shows, or `""`.
    fn chosen(&self) -> String {
        let position = self.drop_down().selected() as usize;
        let position = position.checked_sub(usize::from(self.has_empty_item()));
        let options = self.imp().options.borrow();
        position
            .and_then(|position| options.get(position).cloned())
            .unwrap_or_default()
    }

    /// Chooses an option as the user does. Nothing happens if there is no such
    /// option, or if it is chosen.
    pub(crate) fn choose(&self, option: &str) {
        if let Some(position) = self.position(option) {
            let before = usize::from(self.has_empty_item());
            self.drop_down().set_selected(to_u32(position + before));
        }
    }

    pub(crate) fn set_options(&self, options: &Strings) {
        // The rows of an open list would change under the pointer.
        self.close_list();
        self.imp().options.replace(options.clone());
        self.sync(true);
        if let Some(shown) = self.shown() {
            shown.imp().longest.set(None);
            shown.queue_resize();
        }
    }

    pub(crate) fn set_value(&self, value: &str) {
        self.imp().value.replace(value.to_owned());
        self.sync(false);
    }

    /// Closes the list without a choice, if it is open.
    pub(crate) fn close_list(&self) {
        if let Some(popover) = self.popover()
            && popover.is_visible()
        {
            popover.popdown();
        }
    }

    fn popover(&self) -> Option<gtk4::Popover> {
        self.drop_down().last_child().and_downcast()
    }

    /// Puts the highlight of the list where it belongs. GTK keeps that of a
    /// list that was left without a choice where it was, and Return in the next
    /// one would take that option. And Up and Home lead from the options to the
    /// row of the empty item, where nothing shows it and Return does nothing.
    fn watch_the_highlight(&self) {
        let Some(popover) = self.popover() else {
            return;
        };
        let Some(list) = find::<gtk4::ListView>(popover.upcast_ref()) else {
            return;
        };
        let highlight = list.model().and_downcast::<gtk4::SingleSelection>();
        let Some(highlight) = highlight else {
            return;
        };
        let before = Rc::new(Cell::new(0));
        let (was, open) = (Rc::clone(&before), popover.downgrade());
        let (select, rows) = (self.downgrade(), list.downgrade());
        highlight.connect_selected_notify(move |highlight| {
            let was = was.replace(highlight.selected());
            let is_back = highlight.selected() == 0 && was != 0;
            let is_open = open.upgrade().is_some_and(|open| open.is_visible());
            let has_empty_item = select
                .upgrade()
                .is_some_and(|select| select.has_empty_item());
            if !(is_back && is_open && has_empty_item) {
                return;
            }
            // Once GTK has moved the focus there.
            let rows = rows.clone();
            glib::idle_add_local_full(glib::Priority::HIGH, move || {
                if let Some(rows) = rows.upgrade() {
                    let flags = gtk4::ListScrollFlags::FOCUS | gtk4::ListScrollFlags::SELECT;
                    rows.scroll_to(1, flags, None);
                }
                glib::ControlFlow::Break
            });
        });
        let drop_down = self.drop_down().downgrade();
        popover.connect_show(move |_| {
            if let Some(drop_down) = drop_down.upgrade() {
                // Where the list opens, not where the user has moved to.
                before.set(0);
                highlight.set_selected(drop_down.selected());
            }
        });
    }

    /// Makes the row of the empty item one that takes no room, and tells
    /// assistive technology which of the options every other row is.
    fn tell_row(&self, item: &glib::Object) {
        let Some(item) = item.downcast_ref::<gtk4::ListItem>() else {
            return;
        };
        let string = item.item().and_downcast::<gtk4::StringObject>();
        let Some((string, child)) = string.zip(item.child()) else {
            return;
        };
        let is_empty = string.string().is_empty();
        // Which option the row is stays, also when the empty item comes or
        // goes in front of it.
        let before = u32::from(self.has_empty_item());
        let number = (item.position() + 1).saturating_sub(before);
        let count = |number: usize| i32::try_from(number).unwrap_or(i32::MAX);
        let place = (!is_empty).then(|| {
            let of = self.imp().options.borrow().len();
            (count(number as usize), count(of))
        });
        keep_left_to_right(&child);
        child.set_visible(!is_empty);
        item.set_activatable(!is_empty);
        // Not yet: a new row has no owner while it is bound, and a reference
        // from here would be its last.
        let child = child.clone();
        glib::idle_add_local_full(glib::Priority::HIGH, move || {
            if let Some(row) = child.parent() {
                match child.get_visible() {
                    true => row.remove_css_class(NO_ROW),
                    false => row.add_css_class(NO_ROW),
                }
                // GTK says of a row that it is there whenever it shows it.
                if !row.has_css_class(WATCHED_ROW) {
                    row.add_css_class(WATCHED_ROW);
                    row.connect_map(|row| {
                        // Not yet: it is said after the signal.
                        let row = row.clone();
                        glib::idle_add_local_full(glib::Priority::HIGH, move || {
                            tell_whether_there(&row);
                            glib::ControlFlow::Break
                        });
                    });
                }
                tell_whether_there(&row);
                if let Some((place, of)) = place {
                    let relations = [
                        accessible::Relation::PosInSet(place),
                        accessible::Relation::SetSize(of),
                    ];
                    row.update_relation(&relations);
                }
            }
            glib::ControlFlow::Break
        });
    }

    fn position(&self, option: &str) -> Option<usize> {
        let options = self.imp().options.borrow();
        options.iter().position(|one| one == option)
    }

    fn has_empty_item(&self) -> bool {
        let first = self.imp().model.string(0);
        first.is_some_and(|first| first.is_empty())
    }

    /// Brings the control to the options and the value.
    fn sync(&self, has_new_options: bool) {
        let imp = self.imp();
        let position = self.position(&imp.value.borrow());
        let needs_empty_item = position.is_none();
        let was_writing = imp.is_writing.replace(true);
        let empty_item: &[&str] = if needs_empty_item { &[""] } else { &[] };
        if has_new_options {
            let options: Vec<String> = imp.options.borrow().iter().map(|o| as_shown(o)).collect();
            let items = empty_item.iter().copied();
            let items: Vec<&str> = items.chain(options.iter().map(String::as_str)).collect();
            imp.model.splice(0, imp.model.n_items(), &items);
        } else if needs_empty_item != self.has_empty_item() {
            // Only this one, so that an open list keeps its other rows.
            let removed = u32::from(self.has_empty_item());
            imp.model.splice(0, removed, empty_item);
        }
        self.drop_down().set_selected(to_u32(position.unwrap_or(0)));
        imp.is_writing.set(was_writing);
        self.tell_value();
    }

    /// Tells assistive technology what is chosen, as a label of the application
    /// takes the place of the chosen text in the name.
    fn tell_value(&self) {
        let chosen = without_nul(&self.chosen());
        let value = [accessible::Property::ValueText(&chosen)];
        self.drop_down().update_property(&value);
        if let Some(button) = self.button() {
            button.update_property(&value);
        }
    }

    /// The widget of the button that shows the chosen option, once it exists.
    fn shown(&self) -> Option<Shown> {
        find(&self.button()?)
    }
}

/// The first widget of this type in a widget.
fn find<W: IsA<gtk4::Widget>>(widget: &gtk4::Widget) -> Option<W> {
    let mut children = std::iter::successors(widget.first_child(), WidgetExt::next_sibling);
    children.find_map(|child| {
        child
            .downcast::<W>()
            .or_else(|child| find(&child).ok_or(()))
            .ok()
    })
}

/// Tells assistive technology whether a row is one to count.
fn tell_whether_there(row: &gtk4::Widget) {
    let is_hidden = row.has_css_class(NO_ROW);
    row.update_state(&[accessible::State::Hidden(is_hidden)]);
}

fn to_u32(position: usize) -> u32 {
    u32::try_from(position).unwrap_or(gtk4::INVALID_LIST_POSITION)
}

/// What shows the chosen option in the button.
fn button_factory(select: &Select) -> gtk4::SignalListItemFactory {
    let factory = gtk4::SignalListItemFactory::new();
    let select = select.downgrade();
    factory.connect_setup(move |_, item| {
        if let Some(item) = item.downcast_ref::<gtk4::ListItem>()
            && let Some(select) = select.upgrade()
        {
            item.set_child(Some(&Shown::new(&select)));
        }
    });
    factory.connect_bind(|_, item| {
        if let Some(item) = item.downcast_ref::<gtk4::ListItem>()
            && let Some(shown) = item.child().and_downcast::<Shown>()
            && let Some(string) = item.item().and_downcast::<gtk4::StringObject>()
        {
            shown.imp().label.set_text(&string.string());
        }
    });
    factory
}
