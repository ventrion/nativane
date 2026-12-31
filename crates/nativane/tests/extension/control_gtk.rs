//! The library of the extension with a widget of GTK4.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use nativane::gtk::gtk4::glib::{WeakRef, clone::Downgrade};
use nativane::gtk::gtk4::prelude::*;
use nativane::gtk::gtk4::{SpinButton, Widget};
use nativane::{Part, Rect};

use super::stepper::Tone;

/// What the widget does not show: the value and the function that hears of another one.
#[derive(Default)]
struct Unshown<T> {
    value: RefCell<T>,
    tell: Tell<T>,
}

type Tell<T> = RefCell<Option<Box<dyn Fn(T)>>>;

impl<T: Clone + PartialEq> Unshown<T> {
    fn set(&self, value: T) -> Result<(), String> {
        self.value.replace(value);
        Ok(())
    }

    /// As if the user had chosen it.
    fn choose(&self, value: T) -> Result<(), String> {
        if self.value.replace(value.clone()) != value
            && let Some(tell) = &*self.tell.borrow()
        {
            tell(value);
        }
        Ok(())
    }

    fn on_change(&self, tell: Box<dyn Fn(T)>) -> Result<(), String> {
        self.tell.replace(Some(tell));
        Ok(())
    }
}

pub struct Control {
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

impl Control {
    pub fn new() -> Result<Control, String> {
        let button = SpinButton::with_range(0.0, 100.0, 1.0);
        MADE.set(Downgrade::downgrade(&button));
        Ok(Control {
            button,
            is_setting: Rc::default(),
            wraps: Unshown::default(),
            unit: Unshown::default(),
            tone: Unshown::default(),
        })
    }

    pub fn widget(&self) -> Widget {
        self.button.clone().upcast()
    }

    pub fn set_amount(&self, amount: f64) -> Result<(), String> {
        self.is_setting.set(true);
        self.button.set_value(amount);
        self.is_setting.set(false);
        Ok(())
    }

    pub fn on_change(&self, tell: Box<dyn Fn(f64)>) -> Result<(), String> {
        let is_setting = Rc::clone(&self.is_setting);
        self.button.connect_value_changed(move |button| {
            if !is_setting.get() {
                tell(button.value());
            }
        });
        Ok(())
    }

    pub fn set_wraps(&self, wraps: bool) -> Result<(), String> {
        self.wraps.set(wraps)
    }

    pub fn on_wraps_change(&self, tell: Box<dyn Fn(bool)>) -> Result<(), String> {
        self.wraps.on_change(tell)
    }

    pub fn wrap(&self, wraps: bool) -> Result<(), String> {
        self.wraps.choose(wraps)
    }

    pub fn set_unit(&self, unit: String) -> Result<(), String> {
        self.unit.set(unit)
    }

    pub fn on_unit_change(&self, tell: Box<dyn Fn(String)>) -> Result<(), String> {
        self.unit.on_change(tell)
    }

    pub fn rename(&self, unit: &str) -> Result<(), String> {
        self.unit.choose(unit.into())
    }

    pub fn set_tone(&self, tone: Tone) -> Result<(), String> {
        self.tone.set(tone)
    }

    pub fn on_tone_change(&self, tell: Box<dyn Fn(Tone)>) -> Result<(), String> {
        self.tone.on_change(tell)
    }

    pub fn paint(&self, tone: Tone) -> Result<(), String> {
        self.tone.choose(tone)
    }

    pub fn reset(&self) -> Result<(), String> {
        self.button.set_value(0.0);
        Ok(())
    }

    pub fn enter(&self, text: &str) -> Result<(), String> {
        let amount = text.parse().map_err(|_| format!("{text:?} is no number"))?;
        self.button.set_value(amount);
        Ok(())
    }

    pub fn parts(&self) -> Vec<Part> {
        let (width, height) = (self.button.width().into(), self.button.height().into());
        let frame = Rect {
            x: 0.0,
            y: 0.0,
            width,
            height,
        };
        vec![Part {
            name: "more".into(),
            text: String::new(),
            frame,
        }]
    }

    pub fn click_part(&self, _: &str) -> Result<(), String> {
        self.button.set_value(self.button.value() + 1.0);
        Ok(())
    }
}
