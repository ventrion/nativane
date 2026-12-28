//! The control of a RadioGroup: a vertical GtkBox of GtkCheckButtons in one
//! group, one for each option.
//!
//! The group has one more member, which is nowhere on the screen. It is the one
//! that is active while the value names no option, and with it a single option
//! is drawn and told of as a radio button too. The value is what the control has
//! been given or what the user has chosen, whichever came last.
//!
//! GTK makes a Tab stop of each check button and lets the arrow keys move the
//! focus without choosing, so the box moves the focus itself: Tab has one place
//! in it, and the arrows choose. At the ends the arrows do what GTK does where
//! there is nowhere to go.

use gtk4::prelude::*;
use gtk4::subclass::prelude::*;
use gtk4::{accessible, glib};
use nativane_core::Strings;

use crate::controls::{
    keep_left_to_right, left_to_right, name_by_text, take_focus_from, without_nul,
};

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};

    use gtk4::glib;
    use gtk4::subclass::prelude::*;
    use nativane_core::Strings;

    pub struct RadioGroup {
        /// The one that stands for no option.
        pub none: gtk4::CheckButton,
        /// One for each option, the children of the box.
        pub buttons: RefCell<Vec<gtk4::CheckButton>>,
        pub options: RefCell<Strings>,
        pub value: RefCell<String>,
        /// Set while the control is written, so that nothing is heard of it.
        pub is_writing: Cell<bool>,
        pub report: OnceCell<Box<dyn Fn()>>,
    }

    impl Default for RadioGroup {
        fn default() -> RadioGroup {
            RadioGroup {
                none: glib::Object::new(),
                buttons: RefCell::default(),
                options: RefCell::default(),
                value: RefCell::default(),
                is_writing: Cell::new(false),
                report: OnceCell::new(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for RadioGroup {
        const NAME: &'static str = "NativaneRadioGroup";
        type Type = super::RadioGroup;
        type ParentType = gtk4::Box;

        fn class_init(class: &mut Self::Class) {
            class.set_accessible_role(gtk4::AccessibleRole::RadioGroup);
        }
    }

    impl ObjectImpl for RadioGroup {}
    impl WidgetImpl for RadioGroup {
        fn focus(&self, direction: gtk4::DirectionType) -> bool {
            self.obj().move_focus(direction)
        }
    }
    impl BoxImpl for RadioGroup {}
}

glib::wrapper! {
    pub struct RadioGroup(ObjectSubclass<imp::RadioGroup>)
        @extends gtk4::Box, gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget, gtk4::Orientable;
}

impl RadioGroup {
    /// `report` is called when the user has chosen an option.
    pub(crate) fn new(report: impl Fn() + 'static) -> RadioGroup {
        let group: RadioGroup = glib::Object::new();
        group.set_orientation(gtk4::Orientation::Vertical);
        // Cannot fail, the group is new.
        let _ = group.imp().report.set(Box::new(report));
        group
    }

    /// The chosen option, or what was chosen last or set and is none of them.
    pub(crate) fn value(&self) -> String {
        self.imp().value.borrow().clone()
    }

    pub(crate) fn set_value(&self, value: &str) {
        value.clone_into(&mut self.imp().value.borrow_mut());
        self.show_value();
        // The focus in the group is on the chosen option.
        if self.focused().is_some() && self.chosen().is_some() {
            self.take_focus();
        }
    }

    pub(crate) fn set_options(&self, options: &Strings) {
        let imp = self.imp();
        if *imp.options.borrow() == *options {
            return;
        }
        let had_focus = self.focused().is_some();
        imp.is_writing.set(true);
        imp.options.replace(options.clone());
        // Those that stay keep the focus and what GTK knows of them.
        while imp.buttons.borrow().len() > options.len() {
            let button = imp.buttons.borrow_mut().pop();
            if let Some(button) = button {
                take_focus_from(button.upcast_ref());
                button.set_group(None::<&gtk4::CheckButton>);
                self.remove(&button);
            }
        }
        while imp.buttons.borrow().len() < options.len() {
            let button = self.button();
            imp.buttons.borrow_mut().push(button);
        }
        let buttons = imp.buttons.borrow().clone();
        let count = i32::try_from(options.len()).unwrap_or(i32::MAX);
        for (place, (button, option)) in (1..).zip(buttons.iter().zip(options.iter())) {
            let plain = without_nul(option);
            button.set_label(Some(&left_to_right(plain.clone())));
            keep_left_to_right(button.upcast_ref());
            name_by_text(button.upcast_ref(), &plain);
            button.update_relation(&[
                accessible::Relation::PosInSet(place),
                accessible::Relation::SetSize(count),
            ]);
        }
        imp.is_writing.set(false);
        self.show_value();
        // On the chosen one, if there are options still.
        if had_focus {
            self.take_focus();
        }
    }

    /// A button for one more option, at the end of the box.
    fn button(&self) -> gtk4::CheckButton {
        // Before it is in a group it would be told of as a check box.
        let button: gtk4::CheckButton = glib::Object::builder()
            .property("accessible-role", gtk4::AccessibleRole::Radio)
            .build();
        button.set_group(Some(&self.imp().none));
        let group = self.downgrade();
        button.connect_toggled(move |button| {
            if let Some(group) = group.upgrade() {
                group.toggled(button);
            }
        });
        self.append(&button);
        button
    }

    fn toggled(&self, button: &gtk4::CheckButton) {
        let imp = self.imp();
        if imp.is_writing.get() || !button.is_active() {
            return;
        }
        let place = imp.buttons.borrow().iter().position(|b| b == button);
        let option = place.and_then(|place| imp.options.borrow().get(place).cloned());
        if let Some(option) = option {
            imp.value.replace(option);
            if let Some(report) = imp.report.get() {
                report();
            }
        }
    }

    /// The place of the value among the options.
    fn chosen(&self) -> Option<usize> {
        let value = self.imp().value.borrow();
        let options = self.imp().options.borrow();
        options.iter().position(|option| *option == *value)
    }

    fn show_value(&self) {
        let imp = self.imp();
        let chosen = self.chosen();
        let button = chosen.and_then(|place| imp.buttons.borrow().get(place).cloned());
        imp.is_writing.set(true);
        button.as_ref().unwrap_or(&imp.none).set_active(true);
        imp.is_writing.set(false);
    }

    /// Where Tab goes to: the chosen option, or else the first one.
    fn target(&self) -> Option<gtk4::CheckButton> {
        let place = self.chosen().unwrap_or(0);
        self.imp().buttons.borrow().get(place).cloned()
    }

    /// The place of the option with the keyboard focus.
    fn focused(&self) -> Option<usize> {
        let window = self.root()?.downcast::<gtk4::Window>().ok()?;
        let focus = gtk4::prelude::GtkWindowExt::focus(&window)?;
        let buttons = self.imp().buttons.borrow();
        buttons.iter().position(|button| *button == focus)
    }

    /// Whether there is an option that takes the focus.
    pub(crate) fn has_options(&self) -> bool {
        !self.imp().options.borrow().is_empty()
    }

    /// Where the focus belongs that `old` in this group had before the group
    /// moved, and maybe got other options: the chosen one, else `old` if that is
    /// still an option, else the first one.
    pub(crate) fn focus_after_move(&self, old: gtk4::Widget) -> gtk4::Widget {
        let is_kept = self.chosen().is_none() && old.parent().is_some_and(|parent| parent == *self);
        match self.target() {
            Some(target) if !is_kept => target.upcast(),
            _ => old,
        }
    }

    /// Gives the focus to the option that Tab goes to.
    pub(crate) fn take_focus(&self) -> bool {
        self.target().is_some_and(|button| button.grab_focus())
    }

    /// Chooses an option as a click on it does.
    pub(crate) fn choose(&self, value: &str) {
        let place = self.imp().options.borrow().iter().position(|o| o == value);
        let button = place.and_then(|place| self.imp().buttons.borrow().get(place).cloned());
        if let Some(button) = button {
            button.activate();
        }
    }

    /// Tab and the arrow keys, whether the focus is in the group or comes to it.
    fn move_focus(&self, direction: gtk4::DirectionType) -> bool {
        use gtk4::DirectionType::{Down, Left, Right, TabBackward, TabForward, Up};
        let Some(place) = self.focused() else {
            return self.take_focus();
        };
        let next = match direction {
            TabForward | TabBackward => return false,
            Up | Left => place.checked_sub(1),
            Down | Right => place.checked_add(1),
            _ => None,
        };
        let button = next.and_then(|next| self.imp().buttons.borrow().get(next).cloned());
        match button {
            Some(button) => {
                button.grab_focus();
                button.set_active(true);
                true
            }
            None => self.keynav_failed(direction),
        }
    }
}
