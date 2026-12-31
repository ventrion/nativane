//! The library of the extension with a widget of GTK4.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use nativane::gtk::gtk4::glib::object::ObjectExt;
use nativane::gtk::gtk4::glib::{WeakRef, clone::Downgrade};
use nativane::gtk::gtk4::prelude::*;
use nativane::gtk::gtk4::{SpinButton, Widget};
use nativane::{Part, Rect};

pub struct Control {
    button: SpinButton,
    /// A function sets the number, not the user.
    is_setting: Rc<Cell<bool>>,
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
