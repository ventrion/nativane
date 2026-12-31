//! The controls of GTK4: a button, a label and another button in a box.

// snippet: controls

use std::cell::OnceCell;
use std::ffi::c_void;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{Button, Label, Orientation, glib};

use crate::library::Error;

pub use gtk4::Widget;

pub struct View {
    all: gtk4::Box,
    buttons: [Button; 2],
    number: Label,
    step: OnceCell<Rc<dyn Fn(f64)>>,
}

impl View {
    pub fn new() -> Result<View, Error> {
        // The shared library has a `gtk4` of its own, which does not know that the
        // application has done this already.
        gtk4::init().map_err(|e| Error::Platform(e.to_string()))?;
        let buttons = [Button::with_label("Less"), Button::with_label("More")];
        // As wide as four digits, so that it does not change its size with each number.
        let number = Label::builder().width_chars(4).build();
        let all = gtk4::Box::new(Orientation::Horizontal, 6);
        all.append(&buttons[0]);
        all.append(&number);
        all.append(&buttons[1]);
        Ok(View {
            all,
            buttons,
            number,
            step: OnceCell::new(),
        })
    }

    /// What a click on a button calls.
    pub fn connect(&self, step: impl Fn(f64) + 'static) {
        let step = self.step.get_or_init(|| Rc::new(step));
        for (button, by) in self.buttons.iter().zip([-1.0, 1.0]) {
            let step = Rc::clone(step);
            button.connect_clicked(move |_| step(by));
        }
    }

    /// Calls that with 0 from the loop.
    pub fn later(&self) {
        if let Some(step) = self.step.get().cloned() {
            glib::idle_add_local_once(move || step(0.0));
        }
    }

    pub fn widget(&self) -> Widget {
        self.all.clone().upcast()
    }

    pub fn address(&self) -> *mut c_void {
        self.all.as_ptr().cast()
    }

    pub fn show(&self, number: &str) {
        self.number.set_text(number);
    }

    /// Where the buttons are: x, y, width and height.
    pub fn frames(&self) -> [[f64; 4]; 2] {
        self.buttons.each_ref().map(|button| {
            let frame = button.compute_bounds(&self.all).unwrap_or_default();
            [frame.x(), frame.y(), frame.width(), frame.height()].map(f64::from)
        })
    }

    pub fn click(&self, button: usize) {
        self.buttons[button].emit_clicked();
    }
}
// end: controls

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::library::Stepper as _;
    use crate::platform::Stepper;

    type Heard = Rc<RefCell<Vec<f64>>>;

    /// One whose user has clicked before anybody listens, and what the one hears who does
    /// then.
    fn waiting() -> Result<(Stepper, Heard), Error> {
        let stepper = Stepper::new()?;
        stepper.click_part("more")?;
        let heard = Heard::default();
        let log = Rc::clone(&heard);
        stepper.on_change(Box::new(move |amount| log.borrow_mut().push(amount)))?;
        Ok((stepper, heard))
    }

    fn run_loop() {
        let context = glib::MainContext::default();
        while context.iteration(false) {}
    }

    // One test, as GTK is for one thread.
    #[test]
    fn a_change_that_waits_is_told_from_the_loop_while_the_instance_lives() -> Result<(), Error> {
        let (_stepper, heard) = waiting()?;
        assert_eq!(heard.take(), [0.0; 0], "not within `on_change`");
        run_loop();
        assert_eq!(heard.take(), [1.0]);

        let (stepper, heard) = waiting()?;
        drop(stepper);
        run_loop();
        assert_eq!(heard.take(), [0.0; 0]);
        Ok(())
    }
}
