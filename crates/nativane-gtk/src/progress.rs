//! The control of a ProgressBar: a GtkProgressBar, which moves for an unknown
//! progress only when it is told to. So a timer tells it, which there is only
//! while the bar is shown.

use std::time::Duration;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::subclass::prelude::*;
use nativane_core::{PropertyId, Value, progress_shown};

/// How often an unknown progress moves on, and how far of the way each time.
const PULSE: Duration = Duration::from_millis(100);
const PULSE_STEP: f64 = 0.05;

mod imp {
    use std::cell::{Cell, RefCell};

    use gtk4::glib;
    use gtk4::prelude::*;
    use gtk4::subclass::prelude::*;

    #[derive(glib::Properties)]
    #[properties(wrapper_type = super::Progress)]
    pub struct Progress {
        pub(super) bar: gtk4::ProgressBar,
        pub(super) value: Cell<f64>,
        pub(super) maximum: Cell<f64>,
        pub(super) is_unknown: Cell<bool>,
        /// The timer that moves the bar.
        pub(super) timer: RefCell<Option<glib::SourceId>>,
        /// Whether there is such a timer, for the tests to see.
        #[property(get, name = "pulsing")]
        pub(super) pulsing: Cell<bool>,
    }

    impl Default for Progress {
        fn default() -> Progress {
            Progress {
                bar: gtk4::ProgressBar::new(),
                value: Cell::new(0.0),
                maximum: Cell::new(100.0),
                is_unknown: Cell::new(false),
                timer: RefCell::new(None),
                pulsing: Cell::new(false),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Progress {
        const NAME: &'static str = "NativaneProgressBar";
        type Type = super::Progress;
        type ParentType = gtk4::Box;
    }

    #[glib::derived_properties]
    impl ObjectImpl for Progress {
        fn dispose(&self) {
            self.obj().stop();
        }
    }

    impl WidgetImpl for Progress {
        fn map(&self) {
            self.parent_map();
            self.obj().run_or_stop();
        }

        /// Also when the bar is hidden or taken out of its window.
        fn unmap(&self) {
            self.obj().stop();
            self.parent_unmap();
        }
    }

    impl BoxImpl for Progress {}
}

glib::wrapper! {
    pub struct Progress(ObjectSubclass<imp::Progress>)
        @extends gtk4::Box, gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget, gtk4::Orientable;
}

impl Progress {
    pub(crate) fn new() -> Progress {
        let progress: Progress = glib::Object::new();
        let bar = progress.bar();
        bar.set_pulse_step(PULSE_STEP);
        // In the middle of a higher frame, and as wide as the frame.
        bar.set_valign(gtk4::Align::Center);
        bar.set_hexpand(true);
        progress.append(bar);
        progress
    }

    /// The bar, which assistive technology is told of.
    pub(crate) fn bar(&self) -> &gtk4::ProgressBar {
        &self.imp().bar
    }

    /// Takes a property of the node.
    pub(crate) fn set_property_of_node(&self, property: PropertyId, value: &Value) {
        let imp = self.imp();
        match (property, value) {
            (PropertyId::Number, &Value::F64(number)) => imp.value.set(number),
            (PropertyId::Maximum, &Value::F64(number)) => imp.maximum.set(number),
            (PropertyId::Indeterminate, &Value::Bool(is_unknown)) => {
                imp.is_unknown.set(is_unknown);
            }
            _ => return,
        }
        self.run_or_stop();
        if !imp.is_unknown.get() {
            // Also ends the movement of a bar that was pulsing.
            let shown = progress_shown(imp.value.get(), imp.maximum.get());
            imp.bar.set_fraction(shown);
        }
    }

    /// Has a timer exactly while the bar is on screen with unknown progress.
    fn run_or_stop(&self) {
        let imp = self.imp();
        if !imp.is_unknown.get() || !self.is_mapped() {
            self.stop();
        } else if imp.timer.borrow().is_none() {
            let weak = self.downgrade();
            imp.bar.pulse();
            let timer = glib::timeout_add_local(PULSE, move || match weak.upgrade() {
                Some(progress) => {
                    progress.bar().pulse();
                    glib::ControlFlow::Continue
                }
                None => glib::ControlFlow::Break,
            });
            imp.timer.replace(Some(timer));
            imp.pulsing.set(true);
            self.notify_pulsing();
        }
    }

    fn stop(&self) {
        let imp = self.imp();
        if let Some(timer) = imp.timer.take() {
            timer.remove();
            imp.pulsing.set(false);
            self.notify_pulsing();
        }
    }
}
