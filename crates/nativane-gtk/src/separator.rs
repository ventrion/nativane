//! The control of a Separator: a GtkSeparator in a widget that has the frame of
//! the node. A GtkSeparator draws all that it is given, so one that fills a
//! frame thicker than a line would be a block. Here the line keeps its
//! thickness and is in the middle.

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::subclass::prelude::*;

/// The thickness of a Separator, in both directions. GTK gives a line none
/// along itself, and the line of a Separator of its own has this across.
const THICKNESS: i32 = 1;

mod imp {
    use gtk4::glib;
    use gtk4::subclass::prelude::*;

    #[derive(Default)]
    pub struct Separator {
        pub line: gtk4::Separator,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Separator {
        const NAME: &'static str = "NativaneSeparator";
        type Type = super::Separator;
        type ParentType = gtk4::Box;
    }

    impl ObjectImpl for Separator {}
    impl WidgetImpl for Separator {}
    impl BoxImpl for Separator {}
}

glib::wrapper! {
    pub struct Separator(ObjectSubclass<imp::Separator>)
        @extends gtk4::Box, gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget, gtk4::Orientable;
}

impl Separator {
    /// One that lies flat, until [`lie_across`](Self::lie_across) says
    /// otherwise.
    pub(crate) fn new() -> Separator {
        let separator: Separator = glib::Object::new();
        separator.line().set_size_request(THICKNESS, THICKNESS);
        separator.append(separator.line());
        separator.lie_across(false);
        separator
    }

    /// Turns the line: upright or flat.
    pub(crate) fn lie_across(&self, is_upright: bool) {
        let line = self.line();
        // Along the box the line is given all the room and takes its own width
        // in the middle of it, across the box it is as large as the box.
        let (of_box, of_line, across, along) = match is_upright {
            true => (
                gtk4::Orientation::Horizontal,
                gtk4::Orientation::Vertical,
                gtk4::Align::Center,
                gtk4::Align::Fill,
            ),
            false => (
                gtk4::Orientation::Vertical,
                gtk4::Orientation::Horizontal,
                gtk4::Align::Fill,
                gtk4::Align::Center,
            ),
        };
        self.set_orientation(of_box);
        line.set_orientation(of_line);
        line.set_halign(across);
        line.set_valign(along);
        line.set_hexpand(is_upright);
        line.set_vexpand(!is_upright);
    }

    pub(crate) fn line(&self) -> &gtk4::Separator {
        &self.imp().line
    }
}
