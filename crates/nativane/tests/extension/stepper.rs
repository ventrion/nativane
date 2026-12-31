//! The binding of the extension `nativane-sample` of the architecture document, section 11,
//! as the generator will write it.

use std::fmt;

use nativane::extension::{Extension, FromValue, Property};
use nativane::untyped::{InvalidValue, Value};
use nativane::{IntoProperty, IntoValue, Ui};

use super::control::Control;

/// How the number looks.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Tone {
    #[default]
    Plain,
    Strong,
}

// The enums of Nativane are a value of their own in the core, an enum of an extension is its
// name.
impl fmt::Display for Tone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Tone::Plain => "plain",
            Tone::Strong => "strong",
        })
    }
}

impl IntoValue<Tone> for Tone {
    fn into_value(self) -> Result<Value, InvalidValue> {
        Ok(Value::String(self.to_string()))
    }
}

impl IntoProperty<Tone> for Tone {
    fn into_property(self) -> Property {
        Property::from_value(self.into_value())
    }
}

impl FromValue for Tone {
    fn from_value(value: Value) -> Option<Tone> {
        match String::from_value(value)?.as_str() {
            "plain" => Some(Tone::Plain),
            "strong" => Some(Tone::Strong),
            _ => None,
        }
    }
}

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
        .edits("wraps", "on_wraps_change", Control::on_wraps_change)
        .edits("unit", "on_unit_change", Control::on_unit_change)
        .edits("tone", "on_tone_change", Control::on_tone_change)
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

    /// Whether it goes on from the other end.
    #[track_caller]
    pub fn wraps(&self, wraps: impl IntoProperty<bool>) -> Stepper {
        self.0.set("wraps", wraps, Control::set_wraps);
        *self
    }

    #[track_caller]
    pub fn on_wraps_change(&self, handler: impl FnMut(bool) + 'static) -> Stepper {
        self.0
            .on("on_wraps_change", handler, Control::on_wraps_change);
        *self
    }

    #[track_caller]
    pub fn wrap(&self, wraps: bool) -> Stepper {
        self.0.call("wrap", |control| control.wrap(wraps));
        *self
    }

    /// What stands behind the number.
    #[track_caller]
    pub fn unit(&self, unit: impl IntoProperty<String>) -> Stepper {
        self.0.set("unit", unit, Control::set_unit);
        *self
    }

    #[track_caller]
    pub fn on_unit_change(&self, handler: impl FnMut(String) + 'static) -> Stepper {
        self.0
            .on("on_unit_change", handler, Control::on_unit_change);
        *self
    }

    #[track_caller]
    pub fn rename(&self, unit: &str) -> Stepper {
        self.0.call("rename", |control| control.rename(unit));
        *self
    }

    #[track_caller]
    pub fn tone(&self, tone: impl IntoProperty<Tone>) -> Stepper {
        self.0.set("tone", tone, Control::set_tone);
        *self
    }

    #[track_caller]
    pub fn on_tone_change(&self, handler: impl FnMut(Tone) + 'static) -> Stepper {
        self.0
            .on("on_tone_change", handler, Control::on_tone_change);
        *self
    }

    #[track_caller]
    pub fn paint(&self, tone: Tone) -> Stepper {
        self.0.call("paint", |control| control.paint(tone));
        *self
    }

    /// Goes back to the number that it began with.
    #[track_caller]
    pub fn reset(&self) -> Stepper {
        self.0.call("reset", Control::reset);
        *self
    }
}
