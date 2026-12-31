//! The library: each function of the description, as the trait has it.

use std::ffi::c_void;
use std::rc::Rc;

use crate::library::{self, Error};
use crate::page::Page;
use crate::view::Widget;

/// An instance. When it is dropped, the engine ends and nobody is called any more.
pub struct Browser(Rc<Page>);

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

    fn set_address(&self, address: &str) -> Result<(), Error> {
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
