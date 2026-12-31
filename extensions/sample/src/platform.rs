//! What is the same on every platform: the number, and who hears of it. The controls are
//! in the module `view`.

use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;

use crate::library::{self, Error, Part};
use crate::view::{View, Widget};

/// An instance. When it is dropped, the controls lose what they call, so nobody is
/// called any more.
pub struct Stepper(pub(crate) Rc<Number>);

type Tell = Box<dyn Fn(f64)>;

pub(crate) struct Number {
    view: View,
    now: Cell<f64>,
    /// The first that it was given.
    began: OnceCell<f64>,
    tell: RefCell<Option<Tell>>,
    /// The user has changed it, and nobody was told yet.
    is_new: Cell<bool>,
}

impl Number {
    fn show(&self, amount: f64) {
        self.now.set(amount);
        self.view.show(&amount.to_string());
    }

    /// What the user does. By 0 it only tells what has waited.
    pub(crate) fn step(&self, by: f64) {
        self.change(self.now.get() + by);
    }

    fn change(&self, amount: f64) {
        if amount != self.now.get() {
            self.show(amount);
            self.is_new.set(true);
        }
        if let Some(tell) = &*self.tell.borrow()
            && self.is_new.take()
        {
            tell(amount);
        }
    }
}

fn finite(amount: f64) -> Result<f64, Error> {
    match amount.is_finite() {
        true => Ok(amount),
        false => Err(Error::Value(format!("{amount} is no number to count from"))),
    }
}

impl library::Stepper for Stepper {
    type Widget = Widget;

    fn new() -> Result<Stepper, Error> {
        let number = Rc::new(Number {
            view: View::new()?,
            now: Cell::default(),
            began: OnceCell::new(),
            tell: RefCell::default(),
            is_new: Cell::default(),
        });
        number.show(0.0);
        let of = Rc::downgrade(&number);
        number.view.connect(move |by| {
            if let Some(number) = of.upgrade() {
                number.step(by);
            }
        });
        Ok(Stepper(number))
    }

    fn widget(&self) -> Widget {
        self.0.view.widget()
    }

    fn widget_address(&self) -> *mut c_void {
        self.0.view.address()
    }

    fn set_amount(&self, amount: f64) -> Result<(), Error> {
        let amount = finite(amount)?;
        self.0.began.get_or_init(|| amount);
        self.0.show(amount);
        // Nobody hears later of what was there before.
        self.0.is_new.set(false);
        Ok(())
    }

    fn on_change(&self, tell: Box<dyn Fn(f64)>) -> Result<(), Error> {
        self.0.tell.replace(Some(tell));
        if self.0.is_new.get() {
            // Not here, but once the loop comes back to the library.
            self.0.view.later();
        }
        Ok(())
    }

    fn reset(&self) -> Result<(), Error> {
        self.0.change(*self.0.began.get_or_init(|| 0.0));
        Ok(())
    }

    fn enter(&self, text: &str) -> Result<(), Error> {
        let amount = text.trim().parse();
        let amount = amount.map_err(|_| Error::Value(format!("{text:?} is no number")))?;
        self.0.change(finite(amount)?);
        Ok(())
    }

    fn parts(&self) -> Vec<Part> {
        let frames = ["less", "more"].into_iter().zip(self.0.view.frames());
        frames
            .map(|(name, [x, y, width, height])| Part {
                name: name.into(),
                text: String::new(),
                x,
                y,
                width,
                height,
            })
            .collect()
    }

    fn click_part(&self, name: &str) -> Result<(), Error> {
        match name {
            "less" => self.0.view.click(0),
            "more" => self.0.view.click(1),
            _ => return Err(Error::Value(format!("there is no part {name:?}"))),
        }
        Ok(())
    }
}
