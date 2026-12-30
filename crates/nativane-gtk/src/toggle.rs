//! The control of a Toggle: a GtkSwitch, which has no text, and a GtkLabel
//! beside it, as one widget. The text is at the left and the switch at the
//! right end. The switch is what takes the focus and what assistive technology
//! is told of; the label names it.

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::subclass::prelude::*;

/// Between the text and the switch, at least.
const SPACING: i32 = 12;

mod imp {
    use gtk4::glib;
    use gtk4::subclass::prelude::*;

    #[derive(Default)]
    pub struct Toggle {
        pub label: gtk4::Label,
        pub switch: gtk4::Switch,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Toggle {
        const NAME: &'static str = "NativaneToggle";
        type Type = super::Toggle;
        type ParentType = gtk4::Box;
    }

    impl ObjectImpl for Toggle {}
    impl WidgetImpl for Toggle {}
    impl BoxImpl for Toggle {}
}

glib::wrapper! {
    pub struct Toggle(ObjectSubclass<imp::Toggle>)
        @extends gtk4::Box, gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget, gtk4::Orientable;
}

impl Toggle {
    pub(crate) fn new() -> Toggle {
        let toggle: Toggle = glib::Object::new();
        let (label, switch) = (toggle.label(), toggle.switch());
        toggle.set_spacing(SPACING);
        label.set_xalign(0.0);
        // In a frame that is too narrow, so that the switch keeps its place.
        label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        label.set_halign(gtk4::Align::Start);
        label.set_hexpand(true);
        // Not there without a text, so that no room is left beside the switch.
        label.set_visible(false);
        // Neither is stretched to the height of the frame.
        label.set_valign(gtk4::Align::Center);
        switch.set_valign(gtk4::Align::Center);
        switch.set_halign(gtk4::Align::End);
        toggle.append(label);
        toggle.append(switch);
        switch.update_relation(&[gtk4::accessible::Relation::LabelledBy(
            &[label.upcast_ref()],
        )]);
        // A click on the text switches too, as it does on a check button.
        let click = gtk4::GestureClick::new();
        let target = switch.downgrade();
        click.connect_released(move |gesture, _, x, y| {
            let is_inside = gesture.widget().is_some_and(|label| label.contains(x, y));
            if let Some(switch) = target.upgrade()
                && is_inside
            {
                switch.grab_focus();
                switch.set_active(!switch.is_active());
            }
        });
        label.add_controller(click);
        toggle
    }

    pub(crate) fn label(&self) -> &gtk4::Label {
        &self.imp().label
    }

    pub(crate) fn switch(&self) -> &gtk4::Switch {
        &self.imp().switch
    }
}
