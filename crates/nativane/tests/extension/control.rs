//! A stand-in for the library of the extension, without a widget: what it has got, and what
//! its user does. It keeps the contract as a real one does: it calls no function while one
//! of its own runs, and keeps an event until the function for it is given.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use nativane::{Part, Rect};

use super::stepper::Tone;

type Tell<T> = RefCell<Option<Box<dyn Fn(T)>>>;

/// What has happened before the function for it was given.
enum Told {
    Amount(f64),
    Wraps(bool),
    Unit(String),
    Tone(Tone),
}

pub struct Control(Rc<Widget>);

/// What a test sees of an instance.
#[derive(Default)]
pub struct Widget {
    pub amount: Cell<f64>,
    pub wraps: Cell<bool>,
    pub unit: RefCell<String>,
    pub tone: Cell<Tone>,
    /// The numbers that it was given, but not those that it had already.
    pub given: RefCell<Vec<f64>>,
    /// How often it was given another value of the other properties.
    pub others_given: Cell<usize>,
    pub is_freed: Cell<bool>,
    waits: RefCell<Vec<Told>>,
    on_amount: Tell<f64>,
    on_wraps: Tell<bool>,
    on_unit: Tell<String>,
    on_tone: Tell<Tone>,
}

thread_local! {
    static MADE: RefCell<Vec<Rc<Widget>>> = RefCell::default();
    /// The library cannot be loaded.
    pub static IS_MISSING: Cell<bool> = const { Cell::new(false) };
    /// It finds out something within `new`.
    pub static BEGINS_WITH: Cell<Option<f64>> = const { Cell::new(None) };
}

/// All instances of this test so far.
pub fn made() -> Vec<Rc<Widget>> {
    MADE.with_borrow(Vec::clone)
}

impl Widget {
    fn change(&self, amount: f64) {
        self.amount.set(amount);
        self.waits.borrow_mut().push(Told::Amount(amount));
    }

    /// The loop comes back to the library.
    pub fn idle(&self) {
        fn give<T>(tell: &Tell<T>, value: T) -> Option<T> {
            match &*tell.borrow() {
                Some(tell) => {
                    tell(value);
                    None
                }
                None => Some(value),
            }
        }
        for told in self.waits.take() {
            let kept = match told {
                Told::Amount(v) => give(&self.on_amount, v).map(Told::Amount),
                Told::Wraps(v) => give(&self.on_wraps, v).map(Told::Wraps),
                Told::Unit(v) => give(&self.on_unit, v).map(Told::Unit),
                Told::Tone(v) => give(&self.on_tone, v).map(Told::Tone),
            };
            self.waits.borrow_mut().extend(kept);
        }
    }

    /// What the user does with the buttons.
    pub fn step(&self, by: f64) {
        assert!(!self.is_freed.get());
        self.change(self.amount.get() + by);
        self.idle();
    }
}

fn once<T>(tell: &Tell<T>, given: Box<dyn Fn(T)>) -> Result<(), String> {
    let before = tell.replace(Some(given));
    assert!(before.is_none(), "the function is given once");
    Ok(())
}

impl Drop for Control {
    fn drop(&mut self) {
        self.0.is_freed.set(true);
        self.0.on_amount.take();
        self.0.on_wraps.take();
        self.0.on_unit.take();
        self.0.on_tone.take();
    }
}

impl Control {
    pub fn new() -> Result<Control, String> {
        if IS_MISSING.get() {
            return Err("the library was not found".into());
        }
        let widget = Rc::<Widget>::default();
        if let Some(amount) = BEGINS_WITH.take() {
            widget.change(amount);
        }
        MADE.with_borrow_mut(|made| made.push(widget.clone()));
        Ok(Control(widget))
    }

    pub fn widget(&self) {}

    pub fn set_amount(&self, amount: f64) -> Result<(), String> {
        if amount < 0.0 {
            return Err(format!("the amount cannot be {amount}"));
        }
        if self.0.amount.replace(amount) != amount {
            self.0.given.borrow_mut().push(amount);
        }
        Ok(())
    }

    pub fn on_change(&self, tell: Box<dyn Fn(f64)>) -> Result<(), String> {
        once(&self.0.on_amount, tell)
    }

    pub fn set_wraps(&self, wraps: bool) -> Result<(), String> {
        if self.0.wraps.replace(wraps) != wraps {
            self.0.others_given.set(self.0.others_given.get() + 1);
        }
        Ok(())
    }

    pub fn on_wraps_change(&self, tell: Box<dyn Fn(bool)>) -> Result<(), String> {
        once(&self.0.on_wraps, tell)
    }

    pub fn wrap(&self, wraps: bool) -> Result<(), String> {
        if self.0.wraps.replace(wraps) != wraps {
            self.0.waits.borrow_mut().push(Told::Wraps(wraps));
            self.0.idle();
        }
        Ok(())
    }

    /// Whether it is another unit, which is taken then.
    fn take_unit(&self, unit: &str) -> Result<bool, String> {
        if unit.len() > 15 {
            return Err(format!("the unit {unit:?} is too long"));
        }
        Ok(self.0.unit.replace(unit.into()) != unit)
    }

    pub fn set_unit(&self, unit: String) -> Result<(), String> {
        if self.take_unit(&unit)? {
            self.0.others_given.set(self.0.others_given.get() + 1);
        }
        Ok(())
    }

    pub fn on_unit_change(&self, tell: Box<dyn Fn(String)>) -> Result<(), String> {
        once(&self.0.on_unit, tell)
    }

    pub fn rename(&self, unit: &str) -> Result<(), String> {
        if self.take_unit(unit)? {
            self.0.waits.borrow_mut().push(Told::Unit(unit.into()));
            self.0.idle();
        }
        Ok(())
    }

    pub fn set_tone(&self, tone: Tone) -> Result<(), String> {
        if self.0.tone.replace(tone) != tone {
            self.0.others_given.set(self.0.others_given.get() + 1);
        }
        Ok(())
    }

    pub fn on_tone_change(&self, tell: Box<dyn Fn(Tone)>) -> Result<(), String> {
        once(&self.0.on_tone, tell)
    }

    pub fn paint(&self, tone: Tone) -> Result<(), String> {
        if self.0.tone.replace(tone) != tone {
            self.0.waits.borrow_mut().push(Told::Tone(tone));
            self.0.idle();
        }
        Ok(())
    }

    pub fn reset(&self) -> Result<(), String> {
        // The event comes as if the user had done it.
        self.0.step(-self.0.amount.get());
        Ok(())
    }

    pub fn enter(&self, text: &str) -> Result<(), String> {
        let amount: f64 = text.parse().map_err(|_| format!("{text:?} is no number"))?;
        self.0.step(amount - self.0.amount.get());
        Ok(())
    }

    pub fn parts(&self) -> Vec<Part> {
        let part = |name: &str, x| Part {
            name: name.into(),
            text: String::new(),
            frame: Rect {
                x,
                y: 0.0,
                width: 20.0,
                height: 20.0,
            },
        };
        vec![part("less", 0.0), part("more", 20.0)]
    }

    pub fn click_part(&self, name: &str) -> Result<(), String> {
        match name {
            "less" => self.0.step(-1.0),
            "more" => self.0.step(1.0),
            _ => return Err(format!("there is no part {name:?}")),
        }
        Ok(())
    }
}
