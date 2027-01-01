//! The library: each function of the description, as the trait has it.

use std::ffi::c_void;
use std::rc::Rc;
use std::time::Duration;

use crate::library::{self, Error, Given};
use crate::page::{Limits, Page};
use crate::view::Widget;

/// An instance. When it is dropped, the engine ends and nobody is called any more.
pub struct Browser(Rc<Page>);

impl Browser {
    /// Other limits for how long something may be hidden, for tests.
    #[doc(hidden)]
    pub fn set_limits(&self, answer: Duration, show: Duration) {
        self.0.set_limits(Limits { answer, show });
    }

    /// The application has handled an event `on_address`.
    #[doc(hidden)]
    pub fn address_heard(&self) -> Result<(), Error> {
        self.0.address_heard();
        Ok(())
    }
}

impl library::Browser for Browser {
    type Widget = Widget;

    fn new() -> Result<Browser, Error> {
        Page::new().map(Browser)
    }

    fn widget(&self) -> Widget {
        self.0.view().widget()
    }

    fn widget_address(&self) -> *mut c_void {
        self.0.view().address()
    }

    fn set_address(&self, address: &str) -> Result<Given, Error> {
        self.0.set_address(address)
    }

    fn set_html(&self, html: &str) -> Result<(), Error> {
        self.0.set_html(html)
    }

    fn on_address(&self, tell: Box<dyn Fn(String)>) -> Result<(), Error> {
        self.0.hear(|all| &all.address, tell);
        Ok(())
    }

    fn on_title(&self, tell: Box<dyn Fn(String)>) -> Result<(), Error> {
        self.0.hear(|all| &all.title, tell);
        Ok(())
    }

    fn on_error(&self, tell: Box<dyn Fn(String)>) -> Result<(), Error> {
        self.0.hear(|all| &all.error, tell);
        Ok(())
    }

    fn on_new_window(&self, tell: Box<dyn Fn(String)>) -> Result<(), Error> {
        self.0.hear(|all| &all.new_window, tell);
        Ok(())
    }

    fn on_message(&self, tell: Box<dyn Fn(String)>) -> Result<(), Error> {
        self.0.hear(|all| &all.message, tell);
        Ok(())
    }

    fn back(&self) -> Result<(), Error> {
        self.0.back();
        Ok(())
    }

    fn forward(&self) -> Result<(), Error> {
        self.0.forward();
        Ok(())
    }

    fn reload(&self) -> Result<(), Error> {
        self.0.reload();
        Ok(())
    }

    fn send(&self, text: &str) -> Result<(), Error> {
        self.0.send(text)
    }

    fn enter(&self, text: &str) -> Result<(), Error> {
        self.0.enter(text.trim())
    }
}
