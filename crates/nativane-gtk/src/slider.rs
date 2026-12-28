//! The control of a Slider: a GtkScale that keeps the numbers of its node. It
//! shows the nearest allowed number and moves only as [`Scale`] says, with the
//! keys as with the pointer.

use gtk4::prelude::*;
use gtk4::subclass::prelude::*;
use gtk4::{gdk, glib};
use nativane_core::{PropertyId, Scale, SliderMove, Value};

mod imp {
    use std::cell::{Cell, OnceCell};

    use gtk4::glib;
    use gtk4::subclass::prelude::*;

    use super::Numbers;

    #[derive(Default)]
    pub struct Slider {
        pub(super) numbers: Cell<Numbers>,
        /// Tells the backend that the user has moved the handle.
        pub(super) moved: OnceCell<Box<dyn Fn()>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Slider {
        const NAME: &'static str = "NativaneSlider";
        type Type = super::Slider;
        type ParentType = gtk4::Scale;
    }

    impl ObjectImpl for Slider {}
    impl WidgetImpl for Slider {}
    impl RangeImpl for Slider {}
    impl ScaleImpl for Slider {}
}

glib::wrapper! {
    pub struct Slider(ObjectSubclass<imp::Slider>)
        @extends gtk4::Scale, gtk4::Range, gtk4::Widget,
        @implements gtk4::Accessible, gtk4::AccessibleRange, gtk4::Buildable,
            gtk4::ConstraintTarget, gtk4::Orientable;
}

/// The properties of the node that the control shows.
#[derive(Clone, Copy)]
struct Numbers {
    /// What the application has set or the user has chosen.
    value: f64,
    minimum: f64,
    maximum: f64,
    step: f64,
}

impl Default for Numbers {
    fn default() -> Numbers {
        let of = |property: PropertyId| match property.default_value() {
            Value::F64(number) => number,
            _ => 0.0,
        };
        Numbers {
            value: of(PropertyId::Number),
            minimum: of(PropertyId::Minimum),
            maximum: of(PropertyId::Maximum),
            step: of(PropertyId::Step),
        }
    }
}

impl Numbers {
    fn scale(self) -> Scale {
        Scale::new(self.minimum, self.maximum, self.step)
    }
}

impl Slider {
    pub(crate) fn new(moved: impl Fn() + 'static) -> Slider {
        let slider: Slider = glib::Object::new();
        slider.set_orientation(gtk4::Orientation::Horizontal);
        slider.set_draw_value(false);
        // Cannot fail, the slider is new.
        let _ = slider.imp().moved.set(Box::new(moved));
        // The wheel is for the view around, which GtkRange would take it from.
        let controllers = slider.observe_controllers();
        for index in 0..controllers.n_items() {
            let controller = controllers.item(index);
            if let Some(wheel) = controller.and_downcast::<gtk4::EventControllerScroll>() {
                wheel.set_propagation_phase(gtk4::PropagationPhase::None);
            }
        }
        // What the pointer asks for. Never GTK's own number: it
        // need not be one that is allowed.
        slider.connect_change_value(|range, _, wanted| {
            if let Some(slider) = range.downcast_ref::<Slider>() {
                let numbers = slider.numbers();
                slider.move_to(numbers.scale().shown(wanted / numbers.scale().factor()));
            }
            glib::Propagation::Stop
        });
        // The keys before GtkRange sees them: its arrows and pages differ.
        let keys = gtk4::EventControllerKey::new();
        keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
        keys.connect_key_pressed(|keys, key, _, modifiers| {
            let slider = keys.widget().and_downcast::<Slider>();
            let is_plain = !modifiers.intersects(
                gdk::ModifierType::CONTROL_MASK
                    | gdk::ModifierType::ALT_MASK
                    | gdk::ModifierType::SUPER_MASK,
            );
            match (slider, step_of(key).filter(|_| is_plain)) {
                (Some(slider), Some(by)) => {
                    let numbers = slider.numbers();
                    slider.move_to(numbers.scale().moved(numbers.value, by));
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        });
        slider.add_controller(keys);
        slider.show_numbers();
        slider
    }

    fn numbers(&self) -> Numbers {
        self.imp().numbers.get()
    }

    /// What the application has set or the user has chosen, which the control
    /// may not be able to show.
    pub(crate) fn value(&self) -> f64 {
        self.numbers().value
    }

    /// Takes a property of the node.
    pub(crate) fn set_number(&self, property: PropertyId, number: f64) {
        let mut numbers = self.numbers();
        match property {
            PropertyId::Number => numbers.value = number,
            PropertyId::Minimum => numbers.minimum = number,
            PropertyId::Maximum => numbers.maximum = number,
            PropertyId::Step => numbers.step = number,
            _ => return,
        }
        self.imp().numbers.set(numbers);
        self.show_numbers();
    }

    /// Moves the handle as the inspection asks for it.
    pub(crate) fn choose(&self, wanted: f64) -> Result<(), String> {
        let chosen = self.numbers().scale().chosen(wanted);
        self.move_to(chosen.map_err(|error| error.to_string())?);
        Ok(())
    }

    /// The user has moved the handle to an allowed number. It is told only if
    /// that is another one than the one shown.
    fn move_to(&self, chosen: f64) {
        let mut numbers = self.numbers();
        if chosen == numbers.scale().shown(numbers.value) {
            return;
        }
        numbers.value = chosen;
        self.imp().numbers.set(numbers);
        self.show_numbers();
        if let Some(moved) = self.imp().moved.get() {
            moved();
        }
    }

    /// Gives the GtkScale the limits and the number that it shows.
    fn show_numbers(&self) {
        let numbers = self.numbers();
        let scale = numbers.scale();
        let factor = scale.factor();
        let (minimum, maximum) = scale.limits();
        let step = factor * scale.arrow();
        let page = (factor * (maximum / 10.0 - minimum / 10.0)).max(step);
        self.adjustment().configure(
            factor * scale.shown(numbers.value),
            factor * minimum,
            factor * maximum,
            step,
            page,
            0.0,
        );
    }
}

fn step_of(key: gdk::Key) -> Option<SliderMove> {
    Some(match key {
        gdk::Key::Left | gdk::Key::KP_Left | gdk::Key::Down | gdk::Key::KP_Down => SliderMove::Back,
        gdk::Key::Right | gdk::Key::KP_Right | gdk::Key::Up | gdk::Key::KP_Up => {
            SliderMove::Forward
        }
        gdk::Key::Page_Down | gdk::Key::KP_Page_Down => SliderMove::PageBack,
        gdk::Key::Page_Up | gdk::Key::KP_Page_Up => SliderMove::PageForward,
        gdk::Key::Home | gdk::Key::KP_Home => SliderMove::Start,
        gdk::Key::End | gdk::Key::KP_End => SliderMove::End,
        _ => return None,
    })
}
