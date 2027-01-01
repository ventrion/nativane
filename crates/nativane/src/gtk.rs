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

use nativane_core::{Application, NodeId, UsageError};

use crate::{Child, NativeHost, Owner, Window};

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
        *self
    }

    fn remove_content(&self) {
        self.node().change("remove_content", |app, id, _| {
            nativane_gtk::detach(app, id).map(drop)
        });
    }
}

impl crate::extension::Widget for gtk4::Widget {
    fn attach(&self, app: &Application, host: NodeId) -> Result<(), UsageError> {
        nativane_gtk::attach(app, host, self)
    }
}

/// What a [`Window`] can do in a program that has windows of its own, see
/// [`App::start`](crate::App::start).
pub trait EmbeddedWindow {
    /// The widget that shows the content of the window, in place of a window that Nativane
    /// makes. The program puts it into one of its own. Every call returns the same one.
    ///
    /// It asks for the size of its content, or the `width` and `height` of the window, and
    /// has the background, the fonts and the scale of its place. When nobody holds it any
    /// more, as after the window around it was destroyed, this window closes, with
    /// [`on_closed`](Window::on_closed). When this window goes first, the widget stays,
    /// empty.
    ///
    /// It is an error to ask for it once the window is shown in one of its own; the widget
    /// that comes back then is empty.
    #[track_caller]
    fn widget(&self) -> gtk4::Widget;
}

impl EmbeddedWindow for Window {
    fn widget(&self) -> gtk4::Widget {
        let mut widget = None;
        self.window().change("widget", |app, id, _| {
            widget = Some(nativane_gtk::widget(app, id)?);
            Ok(())
        });
        widget.unwrap_or_else(|| gtk4::Box::new(gtk4::Orientation::Vertical, 0).upcast())
    }
}
