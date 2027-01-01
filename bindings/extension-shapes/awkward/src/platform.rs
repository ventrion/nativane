//! Widgets that do nothing.

use std::ffi::c_void;

use crate::library::{self, Error, Given, Part};
use crate::{Platform, ThreeWordEnum};

pub struct Gauge2;

impl library::Gauge2 for Gauge2 {
    type Widget = ();

    fn new() -> Result<Gauge2, Error> {
        Ok(Gauge2)
    }

    fn widget(&self) {}

    fn widget_address(&self) -> *mut c_void {
        std::ptr::null_mut()
    }

    fn set_very_long_name(&self, _: f64) -> Result<(), Error> {
        Ok(())
    }

    fn set_url(&self, _: &str) -> Result<Given, Error> {
        Ok(Given::Kept)
    }

    fn set_address(&self, _: &str) -> Result<(), Error> {
        Ok(())
    }

    fn set_control(&self, _: bool) -> Result<(), Error> {
        Ok(())
    }

    fn set_library(&self, _: &str) -> Result<(), Error> {
        Ok(())
    }

    fn set_is_very_bright(&self, _: bool) -> Result<(), Error> {
        Ok(())
    }

    fn set_which_of_three(&self, _: ThreeWordEnum) -> Result<Given, Error> {
        Ok(Given::Taken)
    }

    fn on_very_big_change(&self, _: Box<dyn Fn(f64)>) -> Result<(), Error> {
        Ok(())
    }

    fn very_big_change_heard(&self) -> Result<(), Error> {
        Ok(())
    }

    fn on_url_change(&self, _: Box<dyn Fn(String)>) -> Result<(), Error> {
        Ok(())
    }

    fn url_change_heard(&self) -> Result<(), Error> {
        Ok(())
    }

    fn on_bright_light_change(&self, _: Box<dyn Fn(bool)>) -> Result<(), Error> {
        Ok(())
    }

    fn on_which_one_change(&self, _: Box<dyn Fn(ThreeWordEnum)>) -> Result<(), Error> {
        Ok(())
    }

    fn which_one_change_heard(&self) -> Result<(), Error> {
        Ok(())
    }

    fn on_address(&self, _: Box<dyn Fn(String)>) -> Result<(), Error> {
        Ok(())
    }

    fn address_heard(&self) -> Result<(), Error> {
        Ok(())
    }

    fn on_nothing_to_tell(&self, _: Box<dyn Fn()>) -> Result<(), Error> {
        Ok(())
    }

    fn nothing_to_tell_heard(&self) -> Result<(), Error> {
        Ok(())
    }

    fn do_nothing_at_all(&self) -> Result<(), Error> {
        Ok(())
    }

    fn start(&self, _: bool, _: &str, _: bool, _: f64, _: Platform) -> Result<(), Error> {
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

    fn widget_address(&self) -> *mut c_void {
        std::ptr::null_mut()
    }

    fn set_very_long_name(&self, _: f64) -> Result<(), Error> {
        Ok(())
    }
}

pub struct Library;

impl library::Library for Library {
    type Widget = ();

    fn new() -> Result<Library, Error> {
        Ok(Library)
    }

    fn widget(&self) {}

    fn widget_address(&self) -> *mut c_void {
        std::ptr::null_mut()
    }
}

pub struct InnerPicture;

impl library::InnerPicture for InnerPicture {
    type Widget = ();

    fn new() -> Result<InnerPicture, Error> {
        Ok(InnerPicture)
    }

    fn widget(&self) {}

    fn widget_address(&self) -> *mut c_void {
        std::ptr::null_mut()
    }

    fn set_url(&self, _: &str) -> Result<Given, Error> {
        Ok(Given::Kept)
    }

    fn on_url_change(&self, _: Box<dyn Fn(String)>) -> Result<(), Error> {
        Ok(())
    }

    fn on_drawing_wanted(&self, _: Box<dyn Fn()>) -> Result<(), Error> {
        Ok(())
    }

    fn ask_for_more(&self) -> Result<(), Error> {
        Ok(())
    }

    fn do_nothing_at_all(&self) -> Result<(), Error> {
        Ok(())
    }

    fn size_of_text(&self, _: &str) -> Result<(f64, bool), Error> {
        Ok((0.0, false))
    }

    fn draw(&self, _: Vec<library::InnerPictureShape>) -> Result<(), Error> {
        Ok(())
    }
}

pub struct HalfSeen;

impl library::HalfSeen for HalfSeen {
    type Widget = ();

    fn new() -> Result<HalfSeen, Error> {
        Ok(HalfSeen)
    }

    fn widget(&self) {}

    fn widget_address(&self) -> *mut c_void {
        std::ptr::null_mut()
    }

    fn size_of_text(&self, _: &str) -> Result<(f64, bool), Error> {
        Ok((0.0, false))
    }

    fn draw(&self, _: Vec<library::HalfSeenShape>) -> Result<(), Error> {
        Ok(())
    }
}
