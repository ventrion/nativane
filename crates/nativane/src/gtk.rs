//! Widgets of GTK4 inside an interface, on Linux.
//!
//! [`HostContent`] adds the methods to the handle of a native host. Use the
//! GTK of this module, [`gtk4`], so that both sides have the same version:
//!
//! ```no_run
//! use nativane::App;
//! use nativane::gtk::HostContent;
//! use nativane::gtk::gtk4::DrawingArea;
//!
//! App::new("org.example.Chart").run(|ui| {
//!     let chart = DrawingArea::new();
//!     ui.window().child(ui.native_host().grow(1).content(&chart));
//! })?;
//! # Ok::<(), nativane::RunError>(())
//! ```

pub use nativane_gtk::gtk4;
use nativane_gtk::gtk4::prelude::{Cast, IsA};

use crate::{Child, NativeHost};

/// What a [`NativeHost`] can do on this platform.
///
/// The module for each platform has a trait of this name with the same two
/// methods, for its own type of widget.
pub trait HostContent {
    /// Shows a widget in the host, in place of the one it has. The widget
    /// belongs to the application, as do its events, its focus and its looks;
    /// the host gives it the frame of the node.
    ///
    /// The host keeps the widget until it gets another one, until
    /// [`remove_content`](Self::remove_content), or until the node is
    /// destroyed. Moving, hiding or disabling the node leaves it in there.
    ///
    /// It is an error to give it a widget that has a parent, a window, a
    /// popover, or a widget that the host is in.
    #[track_caller]
    fn content(&self, widget: &impl IsA<gtk4::Widget>) -> NativeHost;

    /// Takes the widget out of the host, so that it can be used elsewhere.
    /// Without effect if there is none.
    ///
    /// It is no longer the content at once, and loses its parent with the next
    /// iteration of the main loop. Another host can have it before that. An
    /// application that needs it without a parent at once calls `unparent`
    /// itself, at a moment of its own choice: GTK does not bear that inside some
    /// of its signals.
    #[track_caller]
    fn remove_content(&self);
}

impl HostContent for NativeHost {
    fn content(&self, widget: &impl IsA<gtk4::Widget>) -> NativeHost {
        self.node().change("content", |app, id, _| {
            nativane_gtk::attach(app, id, widget.upcast_ref::<gtk4::Widget>())
        });
        self.clone()
    }

    fn remove_content(&self) {
        self.node().change("remove_content", |app, id, _| {
            nativane_gtk::detach(app, id).map(drop)
        });
    }
}
