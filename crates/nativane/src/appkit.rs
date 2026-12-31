//! Views of AppKit inside an interface, on macOS.
//!
//! [`HostContent`] adds the methods to the handle of a native host. Use the crates
//! [`objc2`], [`objc2_app_kit`] and [`objc2_foundation`] of this module, so that
//! both sides have the same version:
//!
//! ```no_run
//! use nativane::App;
//! use nativane::appkit::HostContent;
//! use nativane::appkit::objc2::MainThreadMarker;
//! use nativane::appkit::objc2_app_kit::NSDatePicker;
//!
//! App::new("org.example.Calendar").run(|ui| {
//!     // The interface is built on the main thread, the only one with views.
//!     let main = MainThreadMarker::new().ok_or("not on the main thread")?;
//!     let date = NSDatePicker::new(main);
//!     ui.window().child(ui.native_host().content(&date));
//!     Ok(())
//! })?;
//! # Ok::<(), nativane::RunError>(())
//! ```

pub use nativane_appkit::{objc2, objc2_app_kit, objc2_foundation};
use objc2::rc::Retained;
use objc2_app_kit::NSView;

<<<<<<< HEAD
use nativane_core::{Application, NodeId, UsageError};

use crate::{Child, NativeHost};
=======
use crate::{Child, NativeHost, Owner, Window};
>>>>>>> extensions

/// What a [`NativeHost`] can do on this platform.
///
/// The module for each platform has a trait of this name with the same two
/// methods, for its own type of widget.
pub trait HostContent {
    /// Shows a view in the host, in place of the one it has: any `NSView` that is
    /// in no other view. Its events, its focus and its looks are the
    /// application's; the host gives it the frame of the node.
    ///
    /// Its natural size is what AppKit knows of it, from its constraints and its
    /// `intrinsicContentSize`, and otherwise the size that it has now. When it
    /// asks for another one, the layout follows. [`nativane_appkit::attach`] has
    /// the details.
    ///
    /// The host keeps the view until it gets another one, until
    /// [`remove_content`](Self::remove_content), or until the node is destroyed.
    /// Moving, hiding or disabling the node leaves it in there.
    ///
    /// It is an error to give it a view that is in another one already.
    #[track_caller]
    fn content(&self, view: &NSView) -> NativeHost;

    /// Takes the view out of the host, so that it can be used elsewhere. Without
    /// effect if there is none.
    #[track_caller]
    fn remove_content(&self);
}

impl HostContent for NativeHost {
    fn content(&self, view: &NSView) -> NativeHost {
        self.node().change("content", |app, id, _| {
            nativane_appkit::attach(app, id, view)
        });
        *self
    }

    fn remove_content(&self) {
        self.node().change("remove_content", |app, id, _| {
            nativane_appkit::detach(app, id).map(drop)
        });
    }
}

<<<<<<< HEAD
impl crate::extension::Widget for objc2::rc::Retained<NSView> {
    fn attach(&self, app: &Application, host: NodeId) -> Result<(), UsageError> {
        nativane_appkit::attach(app, host, self)
=======
/// What a [`Window`] can do in a program that has windows of its own, see
/// [`App::start`](crate::App::start).
pub trait EmbeddedWindow {
    /// The view that shows the content of this window, in place of a window that Nativane
    /// makes. The program puts it into one of its own, with a frame or with constraints. Every
    /// call returns the same one.
    ///
    /// With constraints it takes the size of its content where there is room, with the height
    /// for its width, and is not smaller than what that needs. Tab goes into it and out again,
    /// in the order of the window around it.
    ///
    /// This one closes, with [`on_closed`](Window::on_closed), when nobody holds the view any
    /// more, as after the end of the window around it, and when `NSApplication` ends the
    /// process. When this one goes first, the view stays, empty. [`nativane_appkit::widget`]
    /// has the details.
    ///
    /// It is an error to ask for it once the window is shown in one of its own, or on another
    /// thread than the main one, which alone has views; there is none then.
    #[track_caller]
    fn widget(&self) -> Option<Retained<NSView>>;
}

impl EmbeddedWindow for Window {
    fn widget(&self) -> Option<Retained<NSView>> {
        let mut widget = None;
        self.window().change("widget", |app, id, _| {
            widget = Some(nativane_appkit::widget(app, id)?);
            Ok(())
        });
        widget
>>>>>>> extensions
    }
}
