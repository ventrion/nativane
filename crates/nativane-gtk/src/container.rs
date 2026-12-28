//! The widget that holds the children of a Column, a Row, a ScrollView or the
//! content area of a Window, and its layout manager, which puts them at the core's frames.

use std::cell::OnceCell;
use std::rc::Weak;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::subclass::prelude::*;
use nativane_core::NodeId;

use crate::backend::Shared;

/// Which node a container stands for.
#[derive(Clone)]
pub(crate) struct Role {
    pub shared: Weak<Shared>,
    pub node: NodeId,
    /// Whether it is the content area of the Window `node`.
    pub is_content: bool,
    /// Whether it is what the ScrollView `node` scrolls.
    pub is_scrolled: bool,
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Container {
        pub(super) role: OnceCell<Role>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Container {
        const NAME: &'static str = "NativaneContainer";
        type Type = super::Container;
        type ParentType = gtk4::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_layout_manager_type::<super::Layout>();
            class.set_accessible_role(gtk4::AccessibleRole::Group);
        }
    }

    impl ObjectImpl for Container {
        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for Container {
        /// GTK would move the focus by the positions of the widgets. Tab
        /// follows the tree, which is the order of the children.
        fn focus(&self, direction: gtk4::DirectionType) -> bool {
            let forward = match direction {
                gtk4::DirectionType::TabForward => true,
                gtk4::DirectionType::TabBackward => false,
                _ => return self.parent_focus(direction),
            };
            let widget = self.obj();
            let step = |child: &gtk4::Widget| {
                if forward {
                    child.next_sibling()
                } else {
                    child.prev_sibling()
                }
            };
            // The child with the focus first, which may move it inside itself.
            let mut next = widget.focus_child().or_else(|| {
                if forward {
                    widget.first_child()
                } else {
                    widget.last_child()
                }
            });
            while let Some(child) = next {
                if child.child_focus(direction) {
                    return true;
                }
                next = step(&child);
            }
            false
        }
    }

    #[derive(Default)]
    pub struct Layout;

    #[glib::object_subclass]
    impl ObjectSubclass for Layout {
        const NAME: &'static str = "NativaneLayout";
        type Type = super::Layout;
        type ParentType = gtk4::LayoutManager;
    }

    impl ObjectImpl for Layout {}

    impl LayoutManagerImpl for Layout {
        /// The minimum height of a window's content depends on the width that
        /// GTK asks for.
        fn request_mode(&self, widget: &gtk4::Widget) -> gtk4::SizeRequestMode {
            let role = widget
                .downcast_ref::<super::Container>()
                .and_then(super::Container::role);
            if role.is_some_and(|role| role.is_content) {
                gtk4::SizeRequestMode::HeightForWidth
            } else {
                gtk4::SizeRequestMode::ConstantSize
            }
        }

        /// The core computes all layout. GTK is told the frame the container
        /// has, and for the content of a window the minimum size, which
        /// limits how small the user can make the window.
        fn measure(
            &self,
            widget: &gtk4::Widget,
            orientation: gtk4::Orientation,
            for_size: i32,
        ) -> (i32, i32, i32, i32) {
            let role = widget
                .downcast_ref::<super::Container>()
                .and_then(super::Container::role);
            let (min, natural) = role
                .and_then(|role| {
                    let shared = role.shared.upgrade()?;
                    Some(shared.request(&role, orientation, for_size))
                })
                .unwrap_or_default();
            (min, natural, -1, -1)
        }

        fn allocate(&self, widget: &gtk4::Widget, width: i32, height: i32, _: i32) {
            let role = widget
                .downcast_ref::<super::Container>()
                .and_then(super::Container::role);
            if let Some(role) = role
                && let Some(shared) = role.shared.upgrade()
            {
                shared.allocate(&role, width, height);
            }
        }
    }
}

glib::wrapper! {
    pub struct Container(ObjectSubclass<imp::Container>)
        @extends gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

glib::wrapper! {
    pub struct Layout(ObjectSubclass<imp::Layout>) @extends gtk4::LayoutManager;
}

impl Container {
    pub(crate) fn new(role: Role) -> Container {
        let container: Container = glib::Object::new();
        // Cannot fail, the container is new.
        let _ = container.imp().role.set(role);
        container
    }

    fn role(&self) -> Option<Role> {
        self.imp().role.get().cloned()
    }
}
