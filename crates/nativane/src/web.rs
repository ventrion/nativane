//! Elements of the page inside an interface, on `wasm32`.
//!
//! [`HostContent`] adds the methods to the handle of a native host. Use the
//! `web_sys` of this module, so that both sides have the same version. An
//! application that needs more of its features than are on depends on the
//! crate as well, and names them there.
//!
//! ```no_run
//! use nativane::App;
//! use nativane::web::HostContent;
//! use nativane::web::web_sys;
//!
//! App::new("org.example.Map").run(|ui| {
//!     let document = web_sys::window().and_then(|window| window.document());
//!     let document = document.ok_or("there is no document")?;
//!     let map = document.create_element("my-map").map_err(|_| "no element")?;
//!     ui.window().child(ui.native_host().grow(1).content(&map));
//!     Ok(())
//! })?;
//! # Ok::<(), nativane::RunError>(())
//! ```

pub use nativane_web::web_sys;

use nativane_core::{Application, NodeId, UsageError};

use crate::{Child, NativeHost};

/// What a [`NativeHost`] can do on this platform.
///
/// The module for each platform has a trait of this name with the same two
/// methods, for its own type of widget.
pub trait HostContent {
    /// Shows an element in the host, in place of the one it has. The element
    /// belongs to the application, as do its events, its focus and its looks;
    /// the host gives it the frame of the node. It is in the document of the
    /// page, so that the style sheets of the page apply to it.
    ///
    /// The host keeps the element until it gets another one, until
    /// [`remove_content`](Self::remove_content), or until the node is
    /// destroyed. Moving, hiding or disabling the node leaves it in there.
    ///
    /// It is an error to give it an element that has a parent, one of another
    /// document, or one that the host is in.
    #[track_caller]
    fn content(&self, element: &web_sys::Element) -> NativeHost;

    /// Takes the element out of the host, so that it can be used elsewhere.
    /// Without effect if there is none.
    #[track_caller]
    fn remove_content(&self);
}

impl HostContent for NativeHost {
    fn content(&self, element: &web_sys::Element) -> NativeHost {
        self.node().change("content", |app, id, _| {
            nativane_web::attach(app, id, element)
        });
        *self
    }

    fn remove_content(&self) {
        self.node().change("remove_content", |app, id, _| {
            nativane_web::detach(app, id).map(drop)
        });
    }
}

impl crate::extension::Widget for web_sys::Element {
    fn attach(&self, app: &Application, host: NodeId) -> Result<(), UsageError> {
        nativane_web::attach(app, host, self)
    }
}
