//! Windows and controls of Win32 inside an interface, on Windows.
//!
//! [`HostContent`] adds the methods to the handle of a native host. [`control`]
//! makes a control of Windows for it, with the current look. Use the crate
//! [`windows`] of this module, so that both sides have the same version:
//!
//! ```no_run
//! use nativane::App;
//! use nativane::win32::windows::Win32::UI::WindowsAndMessaging::WS_TABSTOP;
//! use nativane::win32::{HostContent, control};
//!
//! App::new("org.example.Calendar").run(|ui| {
//!     let calendar = control("SysMonthCal32", "", WS_TABSTOP, 230.0, 165.0)
//!         .map_err(|error| error.to_string())?;
//!     ui.window().child(ui.native_host().content(calendar));
//!     Ok(())
//! })?;
//! # Ok::<(), nativane::RunError>(())
//! ```

pub use nativane_win32::{SIZE_CHANGED, Sizes, control, sizes, windows};
use windows::Win32::Foundation::HWND;

use nativane_core::{Application, NodeId, UsageError};

use crate::{Child, NativeHost, Owner, Window};

/// What a [`NativeHost`] can do on this platform.
///
/// The module for each platform has a trait of this name with the same two
/// methods, for its own type of widget.
pub trait HostContent {
    /// Shows a window in the host, in place of the one it has: a child window of
    /// the UI thread whose parent is `HWND_MESSAGE`, as [`control`] makes one. It
    /// belongs to the application, as do its events, its focus and its looks; the
    /// host gives it the frame of the node.
    ///
    /// Its natural size is the one that it has now, and what the application asks
    /// for later with `SetWindowPos`. Tab stops at what has the style `WS_TABSTOP`.
    /// The messages that a control sends to its parent, such as `WM_NOTIFY`, come
    /// back to it with `OCM__BASE` added to their number, for a procedure that
    /// `SetWindowSubclass` has put there. [`nativane_win32::attach`] has the
    /// details.
    ///
    /// The host keeps the window until it gets another one, until
    /// [`remove_content`](Self::remove_content), or until the node is destroyed.
    /// Then it is a child of `HWND_MESSAGE` again, and the application destroys it
    /// or uses it elsewhere. Moving, hiding or disabling the node leaves it in
    /// there.
    ///
    /// It is an error to give it a window that has another parent, belongs to
    /// another thread, or is no child window.
    #[track_caller]
    fn content(&self, window: HWND) -> NativeHost;

    /// Takes the window out of the host, so that it can be used elsewhere.
    /// Without effect if there is none.
    #[track_caller]
    fn remove_content(&self);
}

impl HostContent for NativeHost {
    fn content(&self, window: HWND) -> NativeHost {
        self.node().change("content", |app, id, _| {
            nativane_win32::attach(app, id, window)
        });
        *self
    }

    fn remove_content(&self) {
        self.node().change("remove_content", |app, id, _| {
            nativane_win32::detach(app, id).map(drop)
        });
    }
}

impl crate::extension::Widget for HWND {
    fn attach(&self, app: &Application, host: NodeId) -> Result<(), UsageError> {
        nativane_win32::attach(app, host, *self)
    }
}

/// What a [`Window`] can do in a program that has windows of its own, see
/// [`App::start`](crate::App::start).
pub trait EmbeddedWindow {
    /// The window that shows the content of this one, in place of a window that Nativane
    /// makes. The program puts it into one of its own with `SetParent`, and gives it its
    /// place in `WM_SIZE`. Every call returns the same one.
    ///
    /// [`sizes`] says what size the content needs, and a `WM_NOTIFY` with the code
    /// [`SIZE_CHANGED`] that this has changed. Tab goes into it and out again if the loop
    /// of the program calls `IsDialogMessage` for the window around it.
    ///
    /// When the window around it is destroyed, this one closes, with
    /// [`on_closed`](Window::on_closed). When this one goes first, that of the program stays,
    /// empty, until it is destroyed. [`nativane_win32::widget`] has the details.
    ///
    /// It is an error to ask for it once the window is shown in one of its own; what comes
    /// back then is no window.
    #[track_caller]
    fn widget(&self) -> HWND;
}

impl EmbeddedWindow for Window {
    fn widget(&self) -> HWND {
        let mut widget = None;
        self.window().change("widget", |app, id, _| {
            widget = Some(nativane_win32::widget(app, id)?);
            Ok(())
        });
        widget.unwrap_or_default()
    }
}
