//! A stand-in for the library of the extension, without a widget: what it has got, and what
//! its user does. It keeps the contract as a real one does: it calls no function while one
//! of its own runs, and keeps an event until the function for it is given.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use nativane::{Part, Rect};

type Tell = Box<dyn Fn(f64)>;

pub struct Control(Rc<Widget>);

/// What a test sees of an instance.
#[derive(Default)]
pub struct Widget {
    pub amount: Cell<f64>,
    /// The numbers that it was given, but not those that it had already.
    pub given: RefCell<Vec<f64>>,
    pub is_freed: Cell<bool>,
    waits: RefCell<Vec<f64>>,
    tell: RefCell<Option<Tell>>,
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
        self.waits.borrow_mut().push(amount);
    }

    /// The loop comes back to the library.
    pub fn idle(&self) {
        if let Some(tell) = &*self.tell.borrow() {
            self.waits.take().into_iter().for_each(tell);
        }
    }

    /// What the user does with the buttons.
    pub fn step(&self, by: f64) {
        assert!(!self.is_freed.get());
        self.change(self.amount.get() + by);
        self.idle();
    }
}

impl Drop for Control {
    fn drop(&mut self) {
        self.0.is_freed.set(true);
        self.0.tell.take();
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
        let before = self.0.tell.replace(Some(tell));
        assert!(before.is_none(), "the function is given once");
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
