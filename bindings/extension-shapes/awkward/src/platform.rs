//! Widgets that do nothing.

use std::ffi::c_void;

use crate::ThreeWordEnum;
use crate::library::{self, Error, Part};

pub struct Gauge2;

impl library::Gauge2 for Gauge2 {
    type Widget = ();

    fn new() -> Result<Gauge2, Error> {
        Ok(Gauge2)
    }

    fn widget(&self) {}

    fn address(&self) -> *mut c_void {
        std::ptr::null_mut()
    }

    fn set_very_long_name(&self, _: f64) -> Result<(), Error> {
        Ok(())
    }

    fn set_url(&self, _: &str) -> Result<(), Error> {
        Ok(())
    }

    fn set_is_very_bright(&self, _: bool) -> Result<(), Error> {
        Ok(())
    }

    fn set_which_of_three(&self, _: ThreeWordEnum) -> Result<(), Error> {
        Ok(())
    }

    fn on_very_big_change(&self, _: Box<dyn Fn(f64)>) -> Result<(), Error> {
        Ok(())
    }

    fn on_url_change(&self, _: Box<dyn Fn(String)>) -> Result<(), Error> {
        Ok(())
    }

    fn on_bright_light_change(&self, _: Box<dyn Fn(bool)>) -> Result<(), Error> {
        Ok(())
    }

    fn on_which_one_change(&self, _: Box<dyn Fn(ThreeWordEnum)>) -> Result<(), Error> {
        Ok(())
    }

    fn on_nothing_to_tell(&self, _: Box<dyn Fn()>) -> Result<(), Error> {
        Ok(())
    }

    fn do_nothing_at_all(&self) -> Result<(), Error> {
        Ok(())
    }

    fn take_all_of_them(&self, _: f64, _: &str, _: bool, _: ThreeWordEnum) -> Result<(), Error> {
        Ok(())
    }

    fn enter(&self, _: &str) -> Result<(), Error> {
        Ok(())
    }

    fn parts(&self) -> Vec<Part> {
        Vec::new()
    }

    fn click_part(&self, _: &str) -> Result<(), Error> {
        Ok(())
    }
}

pub struct SmallRoundThing;

impl library::SmallRoundThing for SmallRoundThing {
    type Widget = ();

    fn new() -> Result<SmallRoundThing, Error> {
        Ok(SmallRoundThing)
    }

    fn widget(&self) {}

    fn address(&self) -> *mut c_void {
        std::ptr::null_mut()
    }

    fn set_very_long_name(&self, _: f64) -> Result<(), Error> {
        Ok(())
    }
}
