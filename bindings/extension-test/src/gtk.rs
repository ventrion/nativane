//! The library of the extension with a widget of GTK4.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;

use nativane::gtk::gtk4::glib::{WeakRef, clone::Downgrade};
use nativane::gtk::gtk4::prelude::*;
use nativane::gtk::gtk4::{SpinButton, Widget};

use crate::Tone;
use crate::library::{self, Error, Given, Part, StepperShape};

/// What the widget does not show: the value and the function that hears of another one.
#[derive(Default)]
struct Unshown<T> {
    value: RefCell<T>,
    tell: Tell<T>,
}

type Tell<T> = RefCell<Option<Box<dyn Fn(T)>>>;

impl<T: Clone + PartialEq> Unshown<T> {
    fn set(&self, value: T) -> Result<(), Error> {
        self.value.replace(value);
        Ok(())
    }

    /// As if the user had chosen it.
    fn choose(&self, value: T) -> Result<(), Error> {
        if self.value.replace(value.clone()) != value
            && let Some(tell) = &*self.tell.borrow()
        {
            tell(value);
        }
        Ok(())
    }

    fn on_change(&self, tell: Box<dyn Fn(T)>) -> Result<(), Error> {
        self.tell.replace(Some(tell));
        Ok(())
    }
}

/// The library.
pub struct Stepper {
    button: SpinButton,
    /// A function sets the number, not the user.
    is_setting: Rc<Cell<bool>>,
    wraps: Unshown<bool>,
    unit: Unshown<String>,
    tone: Unshown<Tone>,
}

thread_local! {
    /// What has been made last, for the test.
    pub static MADE: RefCell<WeakRef<SpinButton>> = RefCell::default();
}

impl library::Stepper for Stepper {
    type Widget = Widget;

    fn new() -> Result<Stepper, Error> {
        let button = SpinButton::with_range(0.0, 100.0, 1.0);
        MADE.set(Downgrade::downgrade(&button));
        Ok(Stepper {
            button,
            is_setting: Rc::default(),
            wraps: Unshown::default(),
            unit: Unshown::default(),
            tone: Unshown::default(),
        })
    }

    fn widget(&self) -> Widget {
        self.button.clone().upcast()
    }

    fn widget_address(&self) -> *mut c_void {
        self.button.as_ptr().cast()
    }

    fn set_amount(&self, amount: f64) -> Result<Given, Error> {
        self.is_setting.set(true);
        self.button.set_value(amount);
        self.is_setting.set(false);
        Ok(Given::Taken)
    }

    fn on_change(&self, tell: Box<dyn Fn(f64)>) -> Result<(), Error> {
        let is_setting = Rc::clone(&self.is_setting);
        self.button.connect_value_changed(move |button| {
            if !is_setting.get() {
                tell(button.value());
            }
        });
        Ok(())
    }

    fn change_heard(&self) -> Result<(), Error> {
        Ok(())
    }

    fn set_wraps(&self, wraps: bool) -> Result<(), Error> {
        self.wraps.set(wraps)
    }

    fn on_wraps_change(&self, tell: Box<dyn Fn(bool)>) -> Result<(), Error> {
        self.wraps.on_change(tell)
    }

    fn wrap(&self, wraps: bool) -> Result<(), Error> {
        self.wraps.choose(wraps)
    }

    fn set_unit(&self, unit: &str) -> Result<(), Error> {
        self.unit.set(unit.into())
    }

    fn on_unit_change(&self, tell: Box<dyn Fn(String)>) -> Result<(), Error> {
        self.unit.on_change(tell)
    }

    fn rename(&self, unit: &str) -> Result<(), Error> {
        self.unit.choose(unit.into())
    }

    fn set_tone(&self, tone: Tone) -> Result<(), Error> {
        self.tone.set(tone)
    }

    fn on_tone_change(&self, tell: Box<dyn Fn(Tone)>) -> Result<(), Error> {
        self.tone.on_change(tell)
    }

    fn paint(&self, tone: Tone) -> Result<(), Error> {
        self.tone.choose(tone)
    }

    fn reset(&self) -> Result<(), Error> {
        self.button.set_value(0.0);
        Ok(())
    }

    fn step(&self, by: f64, times: f64) -> Result<(), Error> {
        self.button.set_value(self.button.value() + by * times);
        Ok(())
    }

    fn find(&self, _: &str) -> Result<(f64, bool), Error> {
        Ok((-1.0, false))
    }

    fn count(&self) -> Result<f64, Error> {
        Ok(0.0)
    }

    fn draw(&self, _: Vec<StepperShape>) -> Result<(), Error> {
        Err(Error::Unsupported("a button shows no drawing".into()))
    }

    fn on_limit(&self, tell: Box<dyn Fn()>) -> Result<(), Error> {
        self.button.connect_value_changed(move |button| {
            if button.value() == 100.0 {
                tell();
            }
        });
        Ok(())
    }

    fn limit_heard(&self) -> Result<(), Error> {
        Ok(())
    }

    fn enter(&self, text: &str) -> Result<(), Error> {
        let amount = text
            .parse()
            .map_err(|_| Error::Value(format!("{text:?} is no number")))?;
        self.button.set_value(amount);
        Ok(())
    }

    fn parts(&self) -> Vec<Part> {
        vec![Part {
            name: "more".into(),
            text: String::new(),
            x: 0.0,
            y: 0.0,
            width: self.button.width().into(),
            height: self.button.height().into(),
        }]
    }

    fn click_part(&self, _: &str) -> Result<(), Error> {
        self.button.set_value(self.button.value() + 1.0);
        Ok(())
    }
}
