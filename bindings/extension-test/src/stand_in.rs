//! A stand-in for the library of the extension, without a widget: what it has got, and what
//! its user does. It keeps the contract as a real one does: it calls no function while one
//! of its own runs, and keeps an event until the function for it is given.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;

use crate::Tone;
use crate::library::{self, Error, Given, Part, StepperShape};

/// The number that the buttons go to.
pub const LIMIT: f64 = 100.0;

type Tell<T> = RefCell<Option<Box<dyn Fn(T)>>>;
type Answer = Rc<dyn Fn(&'static str) -> Result<(), Error>>;

/// What has happened before the function for it was given.
enum Told {
    Amount(f64),
    Wraps(bool),
    Unit(String),
    Tone(Tone),
    Limit,
}

/// The library.
pub struct Stepper(Rc<Widget>);

/// What a test sees of an instance.
#[derive(Default)]
pub struct Widget {
    pub amount: Cell<f64>,
    pub wraps: Cell<bool>,
    pub unit: RefCell<String>,
    pub tone: Cell<Tone>,
    /// The numbers that it was given, but not those that it had already.
    pub given: RefCell<Vec<f64>>,
    /// The number that [`Widget::lead`] has answered. It is kept out until there is another.
    led_from: Cell<Option<f64>>,
    /// How often it was given a number at all.
    pub calls: Cell<usize>,
    /// How often it was given a number and has kept its own.
    pub kept: Cell<usize>,
    /// How often it was given another value of the other properties.
    pub others_given: Cell<usize>,
    pub is_freed: Cell<bool>,
    /// How often it was given a function for an event.
    pub functions_given: Cell<usize>,
    /// The drawing that it shows.
    pub shapes: RefCell<Vec<StepperShape>>,
    /// The events that the application has handled, each with the number of that moment.
    pub heard: RefCell<Vec<(&'static str, f64)>>,
    /// What it does then.
    pub on_heard: RefCell<Option<Answer>>,
    waits: RefCell<Vec<Told>>,
    on_amount: Tell<f64>,
    on_wraps: Tell<bool>,
    on_unit: Tell<String>,
    on_tone: Tell<Tone>,
    on_limit: Tell<()>,
}

thread_local! {
    static MADE: RefCell<Vec<Rc<Widget>>> = RefCell::default();
    /// The library cannot be loaded.
    pub static IS_MISSING: Cell<bool> = const { Cell::new(false) };
    /// It has a fault, which `reset` finds.
    pub static IS_BROKEN: Cell<bool> = const { Cell::new(false) };
    /// It finds out something within `new`.
    pub static BEGINS_WITH: Cell<Option<f64>> = const { Cell::new(None) };
}

/// All instances of this test so far.
pub fn made() -> Vec<Rc<Widget>> {
    MADE.with_borrow(Vec::clone)
}

impl Widget {
    fn hear<T>(&self, tell: &Tell<T>, given: Box<dyn Fn(T)>) -> Result<(), Error> {
        tell.replace(Some(given));
        self.functions_given.set(self.functions_given.get() + 1);
        Ok(())
    }

    fn change(&self, amount: f64) {
        self.led_from.take();
        self.amount.set(amount);
        self.waits.borrow_mut().push(Told::Amount(amount));
    }

    /// What waits to be told of a property is not told once that was set.
    fn forget(&self, of: fn(&Told) -> bool) {
        self.waits.borrow_mut().retain(|told| !of(told));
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
                Told::Limit => give(&self.on_limit, ()).map(|()| Told::Limit),
            };
            self.waits.borrow_mut().extend(kept);
        }
    }

    fn handled(&self, event: &'static str) -> Result<(), Error> {
        self.heard.borrow_mut().push((event, self.amount.get()));
        let answer = self.on_heard.borrow().clone();
        answer.map_or(Ok(()), |answer| answer(event))
    }

    /// The widget goes from the number that it was given on to another one, as a server
    /// leads a browser on to another address.
    pub fn lead(&self, to: f64) {
        let from = self.amount.get();
        self.change(to);
        self.led_from.set(Some(from));
        self.idle();
    }

    /// What the user does with the buttons.
    pub fn step(&self, by: f64) {
        assert!(!self.is_freed.get());
        self.change(self.amount.get() + by);
        if self.amount.get() == LIMIT {
            self.waits.borrow_mut().push(Told::Limit);
        }
        self.idle();
    }
}

impl Drop for Stepper {
    fn drop(&mut self) {
        self.0.is_freed.set(true);
        self.0.on_amount.take();
        self.0.on_wraps.take();
        self.0.on_unit.take();
        self.0.on_tone.take();
        self.0.on_limit.take();
        self.0.on_heard.take();
    }
}

impl Stepper {
    /// Whether it is another unit, which is taken then.
    fn take_unit(&self, unit: &str) -> Result<bool, Error> {
        if unit.len() > 15 {
            return Err(Error::Value(format!("the unit {unit:?} is too long")));
        }
        Ok(self.0.unit.replace(unit.into()) != unit)
    }
}

impl library::Stepper for Stepper {
    type Widget = ();

    fn new() -> Result<Stepper, Error> {
        if IS_MISSING.get() {
            return Err(Error::Platform("the library was not found".into()));
        }
        let widget = Rc::<Widget>::default();
        if let Some(amount) = BEGINS_WITH.take() {
            widget.change(amount);
        }
        MADE.with_borrow_mut(|made| made.push(widget.clone()));
        Ok(Stepper(widget))
    }

    fn widget(&self) {}

    fn widget_address(&self) -> *mut c_void {
        std::ptr::null_mut()
    }

    fn set_amount(&self, amount: f64) -> Result<Given, Error> {
        self.0.calls.set(self.0.calls.get() + 1);
        if amount < 0.0 {
            return Err(Error::Value(format!("the amount cannot be {amount}")));
        }
        if self.0.led_from.get() == Some(amount) {
            self.0.kept.set(self.0.kept.get() + 1);
            return Ok(Given::Kept);
        }
        self.0.led_from.take();
        self.0.forget(|told| matches!(told, Told::Amount(_)));
        if self.0.amount.replace(amount) != amount {
            self.0.given.borrow_mut().push(amount);
        }
        Ok(Given::Taken)
    }

    fn on_change(&self, tell: Box<dyn Fn(f64)>) -> Result<(), Error> {
        self.0.hear(&self.0.on_amount, tell)
    }

    fn change_heard(&self) -> Result<(), Error> {
        self.0.handled("change")
    }

    fn set_wraps(&self, wraps: bool) -> Result<(), Error> {
        self.0.forget(|told| matches!(told, Told::Wraps(_)));
        if self.0.wraps.replace(wraps) != wraps {
            self.0.others_given.set(self.0.others_given.get() + 1);
        }
        Ok(())
    }

    fn on_wraps_change(&self, tell: Box<dyn Fn(bool)>) -> Result<(), Error> {
        self.0.hear(&self.0.on_wraps, tell)
    }

    fn wrap(&self, wraps: bool) -> Result<(), Error> {
        if self.0.wraps.replace(wraps) != wraps {
            self.0.waits.borrow_mut().push(Told::Wraps(wraps));
            self.0.idle();
        }
        Ok(())
    }

    fn set_unit(&self, unit: &str) -> Result<(), Error> {
        if self.take_unit(unit)? {
            self.0.others_given.set(self.0.others_given.get() + 1);
        }
        self.0.forget(|told| matches!(told, Told::Unit(_)));
        Ok(())
    }

    fn on_unit_change(&self, tell: Box<dyn Fn(String)>) -> Result<(), Error> {
        self.0.hear(&self.0.on_unit, tell)
    }

    fn rename(&self, unit: &str) -> Result<(), Error> {
        if self.take_unit(unit)? {
            self.0.waits.borrow_mut().push(Told::Unit(unit.into()));
            self.0.idle();
        }
        Ok(())
    }

    fn set_tone(&self, tone: Tone) -> Result<(), Error> {
        self.0.forget(|told| matches!(told, Told::Tone(_)));
        if self.0.tone.replace(tone) != tone {
            self.0.others_given.set(self.0.others_given.get() + 1);
        }
        Ok(())
    }

    fn on_tone_change(&self, tell: Box<dyn Fn(Tone)>) -> Result<(), Error> {
        self.0.hear(&self.0.on_tone, tell)
    }

    fn paint(&self, tone: Tone) -> Result<(), Error> {
        if self.0.tone.replace(tone) != tone {
            self.0.waits.borrow_mut().push(Told::Tone(tone));
            self.0.idle();
        }
        Ok(())
    }

    fn reset(&self) -> Result<(), Error> {
        assert!(!IS_BROKEN.get(), "a fault of the library");
        // The event comes as if the user had done it.
        self.0.step(-self.0.amount.get());
        Ok(())
    }

    fn step(&self, by: f64, times: f64) -> Result<(), Error> {
        for _ in 0..times as u32 {
            self.0.step(by);
        }
        Ok(())
    }

    fn find(&self, text: &str) -> Result<(f64, bool), Error> {
        if text.is_empty() {
            return Err(Error::Value("nothing is everywhere".into()));
        }
        let mut all = String::new();
        for shape in &*self.0.shapes.borrow() {
            if let StepperShape::Sign { name, text, .. } = shape {
                all += name;
                all += text;
            }
        }
        Ok(match all.find(text) {
            Some(at) => (at as f64, at + text.len() == all.len()),
            None => (-1.0, false),
        })
    }

    fn count(&self) -> Result<f64, Error> {
        Ok(self.0.shapes.borrow().len() as f64)
    }

    fn draw(&self, shapes: Vec<StepperShape>) -> Result<(), Error> {
        self.0.shapes.replace(shapes);
        Ok(())
    }

    fn on_limit(&self, tell: Box<dyn Fn()>) -> Result<(), Error> {
        self.0.hear(&self.0.on_limit, Box::new(move |()| tell()))
    }

    fn limit_heard(&self) -> Result<(), Error> {
        self.0.handled("limit")
    }

    fn enter(&self, text: &str) -> Result<(), Error> {
        let amount: f64 = text
            .parse()
            .map_err(|_| Error::Value(format!("{text:?} is no number")))?;
        self.0.step(amount - self.0.amount.get());
        Ok(())
    }

    fn parts(&self) -> Vec<Part> {
        let part = |name: &str, x| Part {
            name: name.into(),
            text: String::new(),
            x,
            y: 0.0,
            width: 20.0,
            height: 20.0,
        };
        vec![part("less", 0.0), part("more", 20.0)]
    }

    fn click_part(&self, name: &str) -> Result<(), Error> {
        match name {
            "less" => self.0.step(-1.0),
            "more" => self.0.step(1.0),
            _ => return Err(Error::Value(format!("there is no part {name:?}"))),
        }
        Ok(())
    }
}
