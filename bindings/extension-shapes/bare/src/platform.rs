//! Widgets that do nothing.

use std::ffi::c_void;

use crate::library::{self, Error};

pub struct Dial;

impl library::Dial for Dial {
    type Widget = ();

    fn new() -> Result<Dial, Error> {
        Ok(Dial)
    }

    fn widget(&self) {}

    fn widget_address(&self) -> *mut c_void {
        std::ptr::null_mut()
    }

    fn set_level(&self, _: f64) -> Result<(), Error> {
        Ok(())
    }
}
