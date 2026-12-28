//! The numbers of a Slider and of a ProgressBar: what their controls show for
//! the values of the tree, and where the keys lead. All backends ask here, so
//! that they agree to the last digit.

/// Up to this many steps, each can be a position of a control that knows only
/// whole numbers.
const MAX_COUNT: f64 = (1 << 20) as f64;

/// The numbers from here on are further apart than one whole step.
const EXACT: f64 = (1u64 << 53) as f64;

/// The values that a Slider allows, from its `minimum`, `maximum` and `step`.
///
/// With a step above 0, they are `minimum + k × step` up to `maximum`, and
/// `maximum` itself. Each is rounded to as many decimal places as `minimum` and
/// `step` have, so that the third step of 0.1 is 0.3 and not
/// 0.30000000000000004. With a step of 0, every number between the limits is
/// allowed. A `maximum` that is not above the `minimum` leaves the `minimum`
/// alone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale {
    minimum: f64,
    maximum: f64,
    step: f64,
}

/// What a key of a Slider asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SliderMove {
    /// One step towards the minimum.
    Back,
    /// One step towards the maximum.
    Forward,
    /// A tenth of the range towards the minimum, and at least one step.
    PageBack,
    /// A tenth of the range towards the maximum, and at least one step.
    PageForward,
    /// To the minimum.
    Start,
    /// To the maximum.
    End,
}

/// A number that a user could not choose.
#[derive(Clone, Copy, Debug, PartialEq, thiserror::Error)]
#[error("{value} is outside the limits, {minimum} to {maximum}")]
pub struct OutsideLimits {
    /// The number.
    pub value: f64,
    /// The smallest allowed one.
    pub minimum: f64,
    /// The largest allowed one.
    pub maximum: f64,
}

impl Scale {
    /// The scale of a Slider with these properties.
    pub fn new(minimum: f64, maximum: f64, step: f64) -> Self {
        Scale {
            minimum,
            maximum: maximum.max(minimum),
            step: step.max(0.0),
        }
    }

    /// The smallest and the largest allowed value.
    pub fn limits(self) -> (f64, f64) {
        (self.minimum, self.maximum)
    }

    /// How far an arrow key moves where there is no other step: the step, or a
    /// hundredth of the range.
    pub fn arrow(self) -> f64 {
        if self.step > 0.0 {
            self.step
        } else {
            self.maximum / 100.0 - self.minimum / 100.0
        }
    }

    /// What a control that takes the numbers themselves multiplies them with,
    /// so that the width of the range is a number: 1, but for limits that are
    /// further apart than the largest one.
    pub fn factor(self) -> f64 {
        if (self.maximum - self.minimum).is_finite() {
            1.0
        } else {
            0.5
        }
    }

    /// The allowed value nearest to `value`, the higher one of two that are
    /// equally near: what the control shows.
    pub fn shown(self, value: f64) -> f64 {
        let value = value.max(self.minimum).min(self.maximum);
        let Some(steps) = self.steps_to(value) else {
            return value;
        };
        let step = self.nth(steps.round());
        if self.maximum - value <= (value - step).abs() {
            self.maximum
        } else {
            step
        }
    }

    /// The value that a key leads to from what is shown for `value`.
    pub fn moved(self, value: f64, by: SliderMove) -> f64 {
        let from = self.shown(value);
        // A tenth and a hundredth of the range, which may be wider than any
        // number.
        let part = |of: f64| self.maximum / of - self.minimum / of;
        match by {
            SliderMove::Start => self.minimum,
            SliderMove::End => self.maximum,
            SliderMove::Back => self.neighbour(from, -part(100.0)),
            SliderMove::Forward => self.neighbour(from, part(100.0)),
            SliderMove::PageBack => {
                let page = self.shown(sum(from, -part(10.0)));
                page.min(self.neighbour(from, -part(10.0)))
            }
            SliderMove::PageForward => {
                let page = self.shown(sum(from, part(10.0)));
                page.max(self.neighbour(from, part(10.0)))
            }
        }
    }

    /// Where what is shown for `value` lies between the limits, from 0 to 1.
    pub fn fraction(self, value: f64) -> f64 {
        // Halves, as the range may be wider than any number.
        let range = self.maximum / 2.0 - self.minimum / 2.0;
        if range <= 0.0 {
            return 0.0;
        }
        ((self.shown(value) / 2.0 - self.minimum / 2.0) / range).clamp(0.0, 1.0)
    }

    /// The allowed value nearest to the place `fraction` of the way from the
    /// minimum to the maximum.
    pub fn at(self, fraction: f64) -> f64 {
        let fraction = fraction.clamp(0.0, 1.0);
        self.shown(self.minimum * (1.0 - fraction) + self.maximum * fraction)
    }

    /// The number of steps from the minimum to the maximum, if all are equally
    /// wide and they are few enough to be positions of a control.
    pub fn count(self) -> Option<u32> {
        let steps = self.steps_to(self.maximum)?;
        let count = steps.round();
        let is_whole = (1.0..=MAX_COUNT).contains(&count) && self.nth(count) == self.maximum;
        // The cast is exact: a whole number within the range of the type.
        is_whole.then_some(count as u32)
    }

    /// `value`, as the control would take it from a user: to the nearest
    /// allowed one, but not from outside the limits.
    pub fn chosen(self, value: f64) -> Result<f64, OutsideLimits> {
        if (self.minimum..=self.maximum).contains(&value) {
            Ok(self.shown(value))
        } else {
            Err(OutsideLimits {
                value,
                minimum: self.minimum,
                maximum: self.maximum,
            })
        }
    }

    /// How many steps `value` is above the minimum, with a fraction. `None`
    /// without steps, and where they are finer than the numbers themselves.
    fn steps_to(self, value: f64) -> Option<f64> {
        if self.step <= 0.0 {
            return None;
        }
        let steps = (value - self.minimum) / self.step;
        (steps < EXACT).then_some(steps)
    }

    /// The value of the step `steps`, at most the maximum.
    fn nth(self, steps: f64) -> f64 {
        let value = self.minimum + steps * self.step;
        let places = places(self.minimum).max(places(self.step));
        rounded(value, places).max(self.minimum).min(self.maximum)
    }

    /// The next allowed value from `from`, which is one, in the direction of
    /// `unit`; without steps, `from` moved by `unit`.
    fn neighbour(self, from: f64, unit: f64) -> f64 {
        let Some(steps) = self.steps_to(from) else {
            return sum(from, unit).max(self.minimum).min(self.maximum);
        };
        // Dividing leaves a step a little beside its number.
        let whole = steps.round();
        #[allow(clippy::float_cmp)]
        let is_step = self.nth(whole) == from;
        let steps = if is_step { whole } else { steps };
        // Where the steps are finer than the numbers, several are one number,
        // and the next number is the next step.
        if unit > 0.0 {
            let next = self.nth(steps.floor() + 1.0);
            next.max(from.next_up()).min(self.maximum)
        } else if unit < 0.0 {
            let next = self.nth((steps.ceil() - 1.0).max(0.0));
            next.min(from.next_down()).max(self.minimum)
        } else {
            from
        }
    }
}

/// How much of a ProgressBar is filled, from 0 to 1. A maximum that is not
/// above 0 leaves it empty.
pub fn progress_shown(value: f64, maximum: f64) -> f64 {
    if maximum > 0.0 {
        (value / maximum).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// The number of decimal places of a number, as it is written shortest.
fn places(number: f64) -> usize {
    let written = number.to_string();
    written
        .split_once('.')
        .map_or(0, |(_, places)| places.len())
}

fn rounded(number: f64, places: usize) -> f64 {
    // Adding 0 makes a `-0` a `0`.
    format!("{number:.places$}").parse().unwrap_or(number) + 0.0
}

/// The sum, without what adding in binary puts behind the decimal places of
/// both.
fn sum(one: f64, other: f64) -> f64 {
    rounded(one + other, places(one).max(places(other)))
}
