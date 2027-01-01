//! What there is without a screen, and on a platform that is left out: no control, but all
//! else is as it is with one.

use std::cell::OnceCell;
use std::ffi::c_void;

use crate::library::Error;

/// Nothing is shown.
pub type Widget = ();

pub struct View {
    step: OnceCell<Box<dyn Fn(f64)>>,
}

impl View {
    pub fn new() -> Result<View, Error> {
        Ok(View {
            step: OnceCell::new(),
        })
    }

    pub fn connect(&self, step: impl Fn(f64) + 'static) {
        self.step.get_or_init(|| Box::new(step));
    }

    /// There is no loop, so what has waited is told with the next click.
    pub fn later(&self) {}

    pub fn widget(&self) -> Widget {}

    pub fn address(&self) -> *mut c_void {
        std::ptr::null_mut()
    }

    pub fn show(&self, _: &str) {}

    pub fn frames(&self) -> [[f64; 4]; 2] {
        [[0.0, 0.0, 60.0, 30.0], [100.0, 0.0, 60.0, 30.0]]
    }

    pub fn click(&self, button: usize) {
        if let Some(step) = self.step.get() {
            step([-1.0, 1.0][button]);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::cell::RefCell;
    use std::rc::Rc;

    use crate::library::Stepper as _;
    use crate::platform::Stepper;

    /// What `on_change` has told of an instance.
    fn heard(stepper: &Stepper) -> Rc<RefCell<Vec<f64>>> {
        let heard: Rc<RefCell<Vec<f64>>> = Rc::default();
        let log = Rc::clone(&heard);
        stepper
            .on_change(Box::new(move |amount| log.borrow_mut().push(amount)))
            .unwrap();
        heard
    }

    #[test]
    fn only_what_the_user_or_a_call_does_is_told() {
        let stepper = Stepper::new().unwrap();
        let heard = heard(&stepper);
        stepper.set_amount(3.0).unwrap();
        stepper.set_amount(5.0).unwrap();
        assert_eq!(heard.take(), [0.0; 0]);
        stepper.click_part("more").unwrap();
        stepper.enter("2.5").unwrap();
        stepper.enter("2.5").unwrap();
        stepper.reset().unwrap();
        assert_eq!(heard.take(), [6.0, 2.5, 3.0]);
    }

    #[test]
    fn what_is_refused_changes_nothing() {
        let stepper = Stepper::new().unwrap();
        let heard = heard(&stepper);
        assert!(stepper.set_amount(f64::NAN).is_err());
        assert!(stepper.enter("many").is_err());
        assert!(stepper.enter("inf").is_err());
        assert!(stepper.click_part("most").is_err());
        assert_eq!(heard.take(), [0.0; 0]);
        stepper.click_part("less").unwrap();
        assert_eq!(heard.take(), [-1.0]);
    }

    #[test]
    fn a_change_waits_until_somebody_listens() {
        let stepper = Stepper::new().unwrap();
        stepper.click_part("more").unwrap();
        stepper.click_part("more").unwrap();
        let heard = heard(&stepper);
        assert_eq!(heard.take(), [0.0; 0], "not within `on_change`");
        // As the loop does it with a screen.
        stepper.0.step(0.0);
        assert_eq!(heard.take(), [2.0]);
    }

    #[test]
    fn what_the_application_sets_is_not_told_of_what_was_there_before() {
        let stepper = Stepper::new().unwrap();
        stepper.click_part("more").unwrap();
        stepper.set_amount(5.0).unwrap();
        let heard = heard(&stepper);
        stepper.0.step(0.0);
        assert_eq!(heard.take(), [0.0; 0]);
    }
}
