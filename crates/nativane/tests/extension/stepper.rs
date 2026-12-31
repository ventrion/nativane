//! The binding of the extension `nativane-sample` of the architecture document, section 11,
//! as the generator will write it.

use nativane::extension::Extension;
use nativane::{IntoProperty, Ui};

use super::control::Control;

nativane::extension! {
    /// A number that the user changes with two buttons.
    pub struct Stepper(Control);
}

/// Makes a [`Stepper`].
#[track_caller]
pub fn stepper(ui: Ui) -> Stepper {
    let new = Extension::new(ui, "Stepper", Control::new, Control::widget)
        .value("amount", Control::enter)
        .edits("amount", "on_change", Control::on_change)
        .parts(Control::parts, Control::click_part);
    Stepper(new)
}

impl Stepper {
    /// The number.
    #[track_caller]
    pub fn amount(&self, amount: impl IntoProperty<f64>) -> Stepper {
        self.0.set("amount", amount, Control::set_amount);
        *self
    }

    /// The user has changed the number.
    #[track_caller]
    pub fn on_change(&self, handler: impl FnMut(f64) + 'static) -> Stepper {
        self.0.on("on_change", handler, Control::on_change);
        *self
    }

    /// Goes back to the number that it began with.
    #[track_caller]
    pub fn reset(&self) -> Stepper {
        self.0.call("reset", Control::reset);
        *self
    }
}
