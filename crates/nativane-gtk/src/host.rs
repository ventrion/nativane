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
        /// The widget that the application wants here, if it is the child. A
        /// child that is not the content is still to be taken out.
        pub(super) content: glib::WeakRef<gtk4::Widget>,
        /// The widget that the application wants here, if it is still to be
        /// taken in.
        pub(super) arriving: RefCell<Option<gtk4::Widget>>,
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
        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for Host {
        /// Not what is still to be taken out, which has no place any more.
        fn snapshot(&self, snapshot: &gtk4::Snapshot) {
            if let Some(content) = self.obj().shown() {
                self.obj().snapshot_child(&content, snapshot);
            }
        }

        /// The content decides where the focus goes inside it, and says when
        /// it leaves.
        fn focus(&self, direction: gtk4::DirectionType) -> bool {
            let content = self.obj().shown();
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
            let content = host.shown().filter(WidgetExt::should_layout);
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
                .and_then(super::Host::shown)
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

    /// The node that this is the control of.
    pub(crate) fn node(&self) -> Option<NodeId> {
        self.imp().node.get().map(|(_, node)| *node)
    }

    /// The widget that the application wants here. GTK is asked every time where
    /// it is, because the application can take it away itself. Being its parent
    /// is the one reference that the backend holds, once it has been taken in.
    pub(crate) fn content(&self) -> Option<gtk4::Widget> {
        let arriving = self.imp().arriving.borrow().clone();
        match arriving {
            // Another host may still have to let it go.
            Some(widget) => {
                let is_free = widget.parent().is_none_or(|parent| parent.is::<Host>());
                is_free.then_some(widget)
            }
            None => self.shown(),
        }
    }

    /// The content, if GTK has it in here already.
    pub(crate) fn shown(&self) -> Option<gtk4::Widget> {
        let content = self.imp().content.upgrade();
        content.filter(|content| self.is_parent_of(content))
    }

    fn is_parent_of(&self, widget: &gtk4::Widget) -> bool {
        widget.parent().as_ref() == Some(self.upcast_ref())
    }

    /// Says what the content is. The widgets of GTK follow with
    /// [`settle`](Self::settle).
    pub(crate) fn set_content(&self, widget: Option<&gtk4::Widget>) {
        let (child, arriving) = match widget {
            Some(widget) if self.is_parent_of(widget) => (Some(widget), None),
            other => (None, other.cloned()),
        };
        self.imp().content.set(child);
        self.imp().arriving.replace(arriving);
    }

    /// Takes out what is not the content, and the content in. Signals of both
    /// run code of the application, which may say something else. So nothing may
    /// be borrowed, and GTK must not be busy with either.
    pub(crate) fn settle(&self) {
        self.take_out();
        let arriving = self.imp().arriving.borrow().clone();
        let Some(widget) = arriving else {
            return;
        };
        if let Some(last) = widget.parent().and_downcast::<Host>() {
            last.take_out();
        }
        if self.imp().arriving.borrow().as_ref() == Some(&widget) {
            self.imp().arriving.replace(None);
            // Unless the application has put it somewhere else itself.
            if widget.parent().is_none() {
                self.imp().content.set(Some(&widget));
                widget.set_parent(self);
            }
        }
    }

    /// Takes out what is not the content.
    pub(crate) fn take_out(&self) {
        let leaving = || {
            self.first_child()
                .filter(|child| self.shown().as_ref() != Some(child))
        };
        if let Some(child) = leaving() {
            // GTK would give the focus to another control with the next drawing,
            // and hold the widget until then.
            if controls::take_focus_from(&child)
                && let Some((shared, node)) = self.imp().node.get()
                && let Some(shared) = shared.upgrade()
            {
                shared.sink.focus_lost(*node);
            }
        }
        // Unless it has come back, or the application has taken it out itself.
        if let Some(child) = leaving() {
            child.unparent();
            // Code that ran meanwhile may have attached it again, and then it
            // still had this parent.
            if self.imp().content.upgrade().as_ref() == Some(&child) {
                self.set_content(Some(&child));
            }
        }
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
