//! The control of a NativeHost: a container for one widget of the application.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Weak;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::subclass::prelude::*;
use nativane_core::NodeId;

use crate::backend::{MAX_SIZE, Shared};
use crate::controls;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Host {
        pub(super) node: OnceCell<(Weak<Shared>, NodeId)>,
        /// The widget of the application. What goes is a child for as long as
        /// GTK takes it out, but no longer the content.
        pub(super) content: glib::WeakRef<gtk4::Widget>,
        /// Whether GTK is taking the host out of a window.
        pub(super) is_unrooting: Cell<bool>,
        /// Content that came meanwhile. As a child it would keep the window.
        pub(super) waiting: RefCell<Option<gtk4::Widget>>,
        /// Whether the core has been told a size since the content last asked
        /// for another one.
        pub(super) is_measured: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Host {
        const NAME: &'static str = "NativaneHost";
        type Type = super::Host;
        type ParentType = gtk4::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_layout_manager_type::<super::HostLayout>();
            class.set_accessible_role(gtk4::AccessibleRole::Group);
        }
    }

    impl ObjectImpl for Host {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().connect_root_notify(|host| {
                let imp = host.imp();
                imp.is_unrooting.set(false);
                let waiting = imp.waiting.take();
                if let Some(content) = waiting.filter(|content| content.parent().is_none()) {
                    content.set_parent(host);
                }
            });
        }

        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for Host {
        fn unroot(&self) {
            self.is_unrooting.set(true);
            self.parent_unroot();
        }

        /// Not what is about to be taken out, which has no place any more.
        fn snapshot(&self, snapshot: &gtk4::Snapshot) {
            if let Some(content) = self.obj().content() {
                self.obj().snapshot_child(&content, snapshot);
            }
        }

        /// The content decides where the focus goes inside it, and says when
        /// it leaves.
        fn focus(&self, direction: gtk4::DirectionType) -> bool {
            let content = self.obj().content();
            content.is_some_and(|content| content.child_focus(direction))
        }
    }

    #[derive(Default)]
    pub struct HostLayout;

    #[glib::object_subclass]
    impl ObjectSubclass for HostLayout {
        const NAME: &'static str = "NativaneHostLayout";
        type Type = super::HostLayout;
        type ParentType = gtk4::LayoutManager;
    }

    impl ObjectImpl for HostLayout {}

    impl LayoutManagerImpl for HostLayout {
        fn request_mode(&self, _: &gtk4::Widget) -> gtk4::SizeRequestMode {
            gtk4::SizeRequestMode::HeightForWidth
        }

        fn measure(
            &self,
            widget: &gtk4::Widget,
            orientation: gtk4::Orientation,
            for_size: i32,
        ) -> (i32, i32, i32, i32) {
            let Some(host) = widget.downcast_ref::<super::Host>() else {
                return (0, 0, -1, -1);
            };
            let is_width = orientation == gtk4::Orientation::Horizontal;
            // GTK keeps this answer until something in the host asks for
            // another size, so the question says that something has.
            if is_width && for_size < 0 {
                host.size_may_have_changed();
            }
            let content = host.content().filter(WidgetExt::should_layout);
            let (min, natural) = content.map_or((0, 0), |content| {
                let (min, natural, ..) = if is_width {
                    content.measure(orientation, -1)
                } else {
                    content.measure(orientation, at_least_minimum(&content, for_size))
                };
                (min, natural)
            });
            // The host is limited like any control, what is in it is not.
            (min.min(MAX_SIZE), natural.min(MAX_SIZE), -1, -1)
        }

        fn allocate(&self, widget: &gtk4::Widget, width: i32, height: i32, _: i32) {
            let content = widget
                .downcast_ref::<super::Host>()
                .and_then(super::Host::content)
                .filter(WidgetExt::should_layout);
            if let Some(content) = content {
                let width = at_least_minimum(&content, width);
                let (min_height, ..) = content.measure(gtk4::Orientation::Vertical, width);
                let place = gtk4::Allocation::new(0, 0, width, height.max(min_height));
                content.size_allocate(&place, -1);
            }
        }
    }

    /// GTK takes no width below the minimum, neither for a question nor for an
    /// allocation.
    fn at_least_minimum(content: &gtk4::Widget, width: i32) -> i32 {
        let (min, ..) = content.measure(gtk4::Orientation::Horizontal, -1);
        if width < 0 { width } else { width.max(min) }
    }
}

glib::wrapper! {
    pub struct Host(ObjectSubclass<imp::Host>)
        @extends gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

glib::wrapper! {
    pub struct HostLayout(ObjectSubclass<imp::HostLayout>) @extends gtk4::LayoutManager;
}

impl Host {
    pub(crate) fn new(shared: Weak<Shared>, node: NodeId) -> Host {
        let host: Host = glib::Object::new();
        // Cannot fail, the host is new.
        let _ = host.imp().node.set((shared, node));
        host.add_css_class("nativane");
        // The content keeps its own direction, which does not follow this one.
        host.set_direction(gtk4::TextDirection::Ltr);
        host
    }

    /// The widget of the application. GTK is asked every time whether it is
    /// still here, because the application can take it away itself with
    /// `unparent`. Being its parent is the one reference that the backend holds.
    pub(crate) fn content(&self) -> Option<gtk4::Widget> {
        let imp = self.imp();
        let content = imp.content.upgrade();
        let content = content.filter(|content| self.is_parent_of(content));
        content.or_else(|| imp.waiting.borrow().clone())
    }

    fn is_parent_of(&self, widget: &gtk4::Widget) -> bool {
        widget.parent().as_ref() == Some(self.upcast_ref())
    }

    /// Takes a widget without a parent in, in place of no other. Signals of the
    /// widget run code of the application, so nothing may be borrowed. GTK does
    /// not bear it if that code takes the widget out at once.
    pub(crate) fn take_in(&self, widget: &gtk4::Widget) {
        let imp = self.imp();
        imp.content.set(Some(widget));
        if imp.is_unrooting.get() {
            imp.waiting.replace(Some(widget.clone()));
        } else {
            widget.set_parent(self);
        }
    }

    /// Gives the content up, which is then only to be taken out.
    pub(crate) fn give_up(&self) -> Option<gtk4::Widget> {
        let content = self.content();
        self.imp().content.set(None);
        self.imp().waiting.replace(None);
        content
    }

    /// Takes a widget out that was given up. Its signals run code of the
    /// application too, which may take in another one.
    pub(crate) fn take_out(&self, widget: &gtk4::Widget) {
        // Unless the application has taken it out itself, or in again.
        let is_here = || self.is_parent_of(widget) && self.content().as_ref() != Some(widget);
        if is_here() {
            // GTK would give the focus to another control with the next drawing,
            // and hold the widget until then.
            controls::take_focus_from(widget);
        }
        if is_here() {
            widget.unparent();
        }
    }

    /// Gives the content up and takes it out.
    pub(crate) fn release(&self) -> Option<gtk4::Widget> {
        let content = self.give_up()?;
        self.take_out(&content);
        Some(content)
    }

    /// The core has got an answer about the size.
    pub(crate) fn set_measured(&self) {
        self.imp().is_measured.set(true);
    }

    fn size_may_have_changed(&self) {
        if self.imp().is_measured.replace(false)
            && let Some((shared, node)) = self.imp().node.get()
            && let Some(shared) = shared.upgrade()
        {
            shared.content_resized(*node);
        }
    }
}
