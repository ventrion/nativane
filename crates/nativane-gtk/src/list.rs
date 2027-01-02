//! The control of a List: a GtkScrolledWindow with a widget in it that holds the rows
//! that there are. That widget is only as large as the view and puts the rows relative to
//! it, as GTK counts sizes in 32 bits and positions in `f32`, and all rows together may
//! be 33,554,432 pixels high. How far it is scrolled is an `f64` of the GtkAdjustment.
//!
//! Each row is in a widget of its own, which cuts off the rest of it and says its place
//! to assistive technology.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Weak;

use gtk4::prelude::*;
use gtk4::subclass::prelude::*;
use gtk4::{accessible, gdk, glib};
use nativane_core::{Around, Insets, ListRows, NodeId, Rect, ScrollAxis, View, positions_to_show};

use crate::backend::{Shared, fit, round};
use crate::controls::place_of;

/// How far from the view a row may be put, in pixels. One that is kept further away is put
/// here, out of sight, so that GTK's positions stay exact.
const FAR: i32 = 1 << 20;

/// The CSS name of what holds the rows and takes the focus.
pub(crate) const CSS_NAME: &str = "nativane-rows";

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Rows {
        pub(crate) shared: RefCell<Weak<Shared>>,
        pub node: Cell<Option<NodeId>>,
        horizontal: RefCell<Option<gtk4::Adjustment>>,
        pub vertical: RefCell<Option<(gtk4::Adjustment, glib::SignalHandlerId)>>,
        pub shown: RefCell<ListRows>,
        /// The height of the view.
        pub page: Cell<f64>,
        /// Which pixel of all rows is the first in view, as GTK has it.
        pub first_pixel: Cell<i32>,
        /// The rows in view that the core was told of last.
        pub reported: RefCell<Option<Range<usize>>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Rows {
        const NAME: &'static str = "NativaneListRows";
        type Type = super::Rows;
        type ParentType = gtk4::Widget;
        type Interfaces = (gtk4::Scrollable,);

        fn class_init(class: &mut Self::Class) {
            class.set_css_name(CSS_NAME);
            class.set_accessible_role(gtk4::AccessibleRole::List);
        }
    }

    impl ObjectImpl for Rows {
        fn properties() -> &'static [glib::ParamSpec] {
            static PROPERTIES: std::sync::OnceLock<Vec<glib::ParamSpec>> =
                std::sync::OnceLock::new();
            PROPERTIES.get_or_init(|| {
                let names = [
                    "hadjustment",
                    "vadjustment",
                    "hscroll-policy",
                    "vscroll-policy",
                ];
                let of_interface = glib::ParamSpecOverride::for_interface::<gtk4::Scrollable>;
                names.into_iter().map(of_interface).collect()
            })
        }

        fn property(&self, _: usize, property: &glib::ParamSpec) -> glib::Value {
            match property.name() {
                "hadjustment" => self.horizontal.borrow().to_value(),
                "vadjustment" => self.adjustment().to_value(),
                // Both sizes are those of the view.
                _ => gtk4::ScrollablePolicy::Minimum.to_value(),
            }
        }

        fn set_property(&self, _: usize, value: &glib::Value, property: &glib::ParamSpec) {
            let adjustment = || value.get::<Option<gtk4::Adjustment>>().ok().flatten();
            match property.name() {
                "hadjustment" => drop(self.horizontal.replace(adjustment())),
                "vadjustment" => {
                    if let Some((old, handler)) = self.vertical.take() {
                        old.disconnect(handler);
                    }
                    let rows = self.obj().downgrade();
                    let vertical = adjustment().map(|adjustment| {
                        let handler = adjustment.connect_value_changed(move |_| {
                            if let Some(rows) = rows.upgrade() {
                                rows.scrolled();
                            }
                        });
                        (adjustment, handler)
                    });
                    self.vertical.replace(vertical);
                    self.obj().configure();
                }
                _ => {}
            }
        }

        fn constructed(&self) {
            self.parent_constructed();
            let rows = self.obj();
            rows.set_focusable(true);
            rows.set_overflow(gtk4::Overflow::Hidden);
        }

        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl ScrollableImpl for Rows {}

    impl WidgetImpl for Rows {
        /// The view has the size that the core gives it.
        fn measure(&self, _: gtk4::Orientation, _: i32) -> (i32, i32, i32, i32) {
            (0, 0, -1, -1)
        }

        fn size_allocate(&self, _: i32, _: i32, _: i32) {
            let shared = self.shared.borrow().upgrade();
            let (Some(shared), Some(node)) = (shared, self.node.get()) else {
                return;
            };
            let first = round(self.obj().position());
            self.first_pixel.set(first);
            for (row, place) in shared.places(node) {
                let Some(item) = row.parent().and_downcast::<super::Item>() else {
                    continue;
                };
                // GTK wants to have asked before it allocates.
                item.measure(gtk4::Orientation::Horizontal, -1);
                let y = (place.y() - first).clamp(-FAR - place.height(), FAR);
                let place = gtk4::Allocation::new(0, y, place.width(), place.height());
                item.size_allocate(&place, -1);
            }
        }

        /// Only what is in view, as most rows of the margin are never seen.
        fn snapshot(&self, snapshot: &gtk4::Snapshot) {
            let rows = self.obj();
            for item in rows.items().filter(|item| rows.is_in_view(item)) {
                rows.snapshot_child(&item, snapshot);
            }
        }

        /// Tab goes to the List itself, then through the rows in view, and out. The rows
        /// around the view and a kept one are passed over. Backwards the same.
        fn focus(&self, direction: gtk4::DirectionType) -> bool {
            let rows = self.obj();
            let is_forward = match direction {
                gtk4::DirectionType::TabForward => true,
                gtk4::DirectionType::TabBackward => false,
                _ if rows.is_focus() => return false,
                _ => return self.parent_focus(direction),
            };
            let focused = rows.focus_child();
            if is_forward && focused.is_none() && !rows.is_focus() {
                return rows.grab_focus();
            }
            if !is_forward && rows.is_focus() {
                return false;
            }
            // The one with the focus first, which may move it inside itself.
            if let Some(item) = &focused
                && item.child_focus(direction)
            {
                return true;
            }
            let step = |item: &gtk4::Widget| match is_forward {
                true => item.next_sibling(),
                false => item.prev_sibling(),
            };
            let first = match &focused {
                Some(item) => step(item),
                None if is_forward => rows.first_child(),
                None => rows.last_child(),
            };
            let mut others = std::iter::successors(first, step);
            others.any(|item| {
                let item_in_view = item.downcast_ref::<super::Item>();
                item_in_view.is_some_and(|item| rows.is_in_view(item))
                    && item.child_focus(direction)
            }) || (!is_forward && rows.grab_focus())
        }
    }

    impl Rows {
        pub fn adjustment(&self) -> Option<gtk4::Adjustment> {
            let vertical = self.vertical.borrow();
            vertical.as_ref().map(|(adjustment, _)| adjustment.clone())
        }
    }

    #[derive(Default)]
    pub struct Item {
        pub place: Cell<usize>,
        /// The place and the number that assistive technology was told.
        pub said: Cell<Option<(usize, usize)>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Item {
        const NAME: &'static str = "NativaneListItem";
        type Type = super::Item;
        type ParentType = gtk4::Widget;

        fn class_init(class: &mut Self::Class) {
            // A list item says nothing of itself when the focus comes into it, and GTK
            // does not pass on its position. An article says its name then, which
            // has the place.
            class.set_accessible_role(gtk4::AccessibleRole::Article);
        }
    }

    impl ObjectImpl for Item {
        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for Item {
        fn measure(&self, _: gtk4::Orientation, _: i32) -> (i32, i32, i32, i32) {
            (0, 0, -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            if let Some(row) = self.obj().first_child().filter(WidgetExt::should_layout) {
                let (width, height) = fit(&row, width, height, true);
                row.size_allocate(&gtk4::Allocation::new(0, 0, width, height), -1);
            }
        }
    }
}

glib::wrapper! {
    /// What holds the rows of a List, and has the focus of the List.
    pub struct Rows(ObjectSubclass<imp::Rows>)
        @extends gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget, gtk4::Scrollable;
}

glib::wrapper! {
    /// What a row is in.
    pub struct Item(ObjectSubclass<imp::Item>)
        @extends gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

/// The control of a List.
pub(crate) fn create(shared: Weak<Shared>, node: NodeId) -> gtk4::ScrolledWindow {
    let rows: Rows = glib::Object::new();
    rows.imp().shared.replace(shared);
    rows.imp().node.set(Some(node));
    let view = gtk4::ScrolledWindow::new();
    view.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    // Its rows have the focus of the List.
    view.set_focusable(false);
    view.set_child(Some(&rows));
    let keys = gtk4::EventControllerKey::new();
    keys.connect_key_pressed(|keys, key, _, modifiers| {
        let rows = keys.widget().and_downcast::<Rows>();
        match rows.is_some_and(|rows| rows.scroll_by_key(key, modifiers)) {
            true => glib::Propagation::Stop,
            false => glib::Propagation::Proceed,
        }
    });
    rows.add_controller(keys);
    view
}

/// What holds the rows, if a widget is the control of a List.
pub(crate) fn rows_of(widget: &gtk4::Widget) -> Option<Rows> {
    let view = widget.downcast_ref::<gtk4::ScrolledWindow>()?;
    view.child().and_downcast()
}

/// Takes a widget out of the row of a List, and that row with it.
pub(crate) fn take_out(widget: &gtk4::Widget) {
    let item = widget.parent().and_downcast::<Item>();
    widget.unparent();
    if let Some(item) = item {
        item.unparent();
    }
}

impl Rows {
    /// Puts a row behind this one, or first.
    pub(crate) fn insert(&self, row: &gtk4::Widget, after: Option<&gtk4::Widget>) {
        let item: Item = glib::Object::new();
        item.set_overflow(gtk4::Overflow::Hidden);
        item.set_direction(gtk4::TextDirection::Ltr);
        row.set_parent(&item);
        let after = after.and_then(WidgetExt::parent);
        item.insert_after(self, after.as_ref());
    }

    /// The rows have changed. They are at the frames that come with it.
    pub(crate) fn show(&self, rows: &ListRows) {
        for (item, place) in self.items().zip(&rows.places) {
            item.imp().place.set(*place);
            let now = (*place, rows.count);
            if item.imp().said.replace(Some(now)) != Some(now) {
                let number = |n: usize| i32::try_from(n).unwrap_or(i32::MAX);
                let said = place_of(*place, rows.count);
                item.update_property(&[accessible::Property::Label(&said)]);
                item.update_relation(&[
                    accessible::Relation::PosInSet(number(place + 1)),
                    accessible::Relation::SetSize(number(rows.count)),
                ]);
            }
        }
        self.imp().shown.replace(rows.clone());
        self.configure();
        self.queue_allocate();
    }

    /// The view is this high.
    pub(crate) fn set_page(&self, page: f64) {
        if self.imp().page.replace(page) != page {
            self.configure();
        }
    }

    /// Tells GTK how far the List scrolls, and the core which rows are in view.
    fn configure(&self) {
        let Some(adjustment) = self.imp().adjustment() else {
            return;
        };
        let page = self.imp().page.get();
        let end = self.end().max(page);
        // The steps of a GtkViewport.
        let (step, leap) = (page * 0.1, page * 0.9);
        adjustment.configure(adjustment.value(), 0.0, end, step, leap, page);
        self.report();
    }

    /// The user or the application has scrolled.
    fn scrolled(&self) {
        self.queue_allocate();
        self.queue_draw();
        let shared = self.imp().shared.borrow().upgrade();
        if let (Some(shared), Some(node)) = (shared, self.imp().node.get()) {
            shared.outdate(node);
        }
        self.report();
    }

    fn report(&self) {
        let imp = self.imp();
        let (count, height) = {
            let shown = imp.shown.borrow();
            (shown.count, shown.height.unwrap_or_default())
        };
        let page = imp.page.get();
        let shared = imp.shared.borrow().upgrade();
        let (Some(shared), Some(node)) = (shared, imp.node.get()) else {
            return;
        };
        if height <= 0.0 || page <= 0.0 {
            return;
        }
        let first = (self.position() / height).floor() as usize;
        let end = ((self.position() + page) / height).ceil() as usize;
        let rows = first.min(count)..end.min(count);
        let is_new = imp.reported.borrow().as_ref() != Some(&rows);
        if is_new {
            imp.reported.replace(Some(rows.clone()));
            shared.sink.rows_in_view(node, rows);
        }
    }

    /// How far the List is scrolled.
    pub(crate) fn position(&self) -> f64 {
        let adjustment = self.imp().adjustment();
        adjustment.map_or(0.0, |adjustment| adjustment.value())
    }

    /// The same in whole pixels, as the rows were laid out last.
    pub(crate) fn first_pixel(&self) -> f64 {
        self.imp().first_pixel.get().into()
    }

    /// How high all rows are together.
    pub(crate) fn end(&self) -> f64 {
        let shown = self.imp().shown.borrow();
        shown.count as f64 * shown.height.unwrap_or_default()
    }

    /// Where the row at a place is, and how high it is.
    pub(crate) fn row(&self, place: usize) -> (f64, f64) {
        let height = self.imp().shown.borrow().height.unwrap_or_default();
        (place as f64 * height, height)
    }

    /// Scrolls no further than needed to show the row at a place whole.
    pub(crate) fn scroll_to(&self, place: usize) {
        let (top, height) = self.row(place);
        let around = Around {
            frame: Rect {
                height: self.imp().page.get(),
                ..Rect::default()
            },
            view: Some(View {
                axis: ScrollAxis::Vertical,
                position: self.position(),
                insets: Insets::default(),
            }),
        };
        let row = Rect {
            y: top,
            height,
            ..Rect::default()
        };
        let position = positions_to_show(row, [around]).pop();
        if let Some((adjustment, position)) = self.imp().adjustment().zip(position) {
            adjustment.set_value(position);
        }
    }

    /// By how much a row is shown elsewhere than it is, as it is far away.
    pub(crate) fn displacement(&self, row: &gtk4::Widget) -> f64 {
        let item = row.parent().and_downcast::<Item>();
        let place = item.as_ref().map(|item| item.imp().place.get());
        let shown = item.and_then(|item| item.compute_bounds(self));
        match (place, shown) {
            (Some(place), Some(shown)) => {
                let top = self.row(place).0 - self.first_pixel();
                let by = top - f64::from(shown.y());
                // What is nearer is at its place, or not laid out yet.
                if top.abs() >= f64::from(FAR) { by } else { 0.0 }
            }
            _ => 0.0,
        }
    }

    fn items(&self) -> impl Iterator<Item = Item> + use<> {
        let children = std::iter::successors(self.first_child(), WidgetExt::next_sibling);
        children.filter_map(|child| child.downcast().ok())
    }

    /// Whether the user sees at least half a pixel of a row.
    fn is_in_view(&self, item: &Item) -> bool {
        let (top, height) = self.row(item.imp().place.get());
        let top = top - self.position();
        // All of them, as long as nobody knows their height.
        height <= 0.0 || (top + height >= 0.5 && top <= self.imp().page.get() - 0.5)
    }

    /// What a key does while the List itself has the focus. Returns whether it is one.
    fn scroll_by_key(&self, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
        use gdk::Key;
        use gtk4::ScrollType;
        let modifiers = modifiers & gtk4::accelerator_get_default_mod_mask();
        if !self.is_focus() || !modifiers.is_empty() {
            return false;
        }
        let scroll = match key {
            Key::Up | Key::KP_Up => ScrollType::StepBackward,
            Key::Down | Key::KP_Down => ScrollType::StepForward,
            Key::Page_Up | Key::KP_Page_Up => ScrollType::PageBackward,
            Key::Page_Down | Key::KP_Page_Down => ScrollType::PageForward,
            Key::Home | Key::KP_Home => ScrollType::Start,
            Key::End | Key::KP_End => ScrollType::End,
            _ => return false,
        };
        let view = self.parent().and_downcast::<gtk4::ScrolledWindow>();
        let _ = view.is_some_and(|view| view.emit_scroll_child(scroll, false));
        // Also at the end, where the key is not to move the focus.
        true
    }
}
