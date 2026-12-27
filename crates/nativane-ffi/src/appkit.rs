//! Views of the program in a NativeHost: the functions of `nativane_appkit.h`.

use std::ffi::c_void;

use nativane_appkit::objc2::rc::autoreleasepool;
use nativane_appkit::objc2::runtime::AnyObject;
use nativane_appkit::objc2_app_kit::NSView;
use nativane_core::{NodeId, WidgetKind};

use crate::application::App;
use crate::error::{Failure, Outcome};
use crate::generated::status;
use crate::node::with_kind;

/// A view from the caller, not looked at so far.
#[derive(Clone, Copy)]
pub(crate) struct View(*mut AnyObject);

impl View {
    /// # Safety
    ///
    /// Until the exported function returns, `view` is NULL or points to an object of
    /// Objective-C, which the caller or somebody else retains.
    pub unsafe fn new(view: *mut c_void) -> View {
        View(view.cast())
    }

    fn get(&self) -> Outcome<&NSView> {
        let refuse = |message: &str| Failure::new(status::VALUE, message);
        // SAFETY: the caller of `new` has promised an object, which is there for longer
        // than this value.
        let object = unsafe { self.0.as_ref() }.ok_or_else(|| refuse("the view is NULL"))?;
        let view = object.downcast_ref();
        view.ok_or_else(|| refuse("the object is not an NSView"))
    }
}

/// The pool is there because a program need not have one outside of the loop, and what
/// AppKit puts into none would keep the view.
fn with_host(node: u64, call: impl FnOnce(&App, NodeId) -> Outcome<()>) -> Outcome<()> {
    autoreleasepool(|_| with_kind(WidgetKind::NativeHost, node, call))
}

pub(crate) fn native_host_set_content(node: u64, view: View) -> Outcome<()> {
    // The thread was looked at when the node was found, so the view is on that of AppKit.
    with_host(node, |app, node| {
        Ok(nativane_appkit::attach(&app.core, node, view.get()?)?)
    })
}

pub(crate) fn native_host_remove_content(node: u64) -> Outcome<()> {
    with_host(node, |app, node| {
        nativane_appkit::detach(&app.core, node)?;
        Ok(())
    })
}
