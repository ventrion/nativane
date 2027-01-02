//! The web backend of Nativane. Every node is a semantic HTML element, and the
//! browser does the layout with flexbox (section 5 of the architecture
//! document). There is no canvas and no absolute positioning, but for a Table and a
//! List: HTML has no such controls, so the rows of a Table are ours, after the grid of the
//! ARIA guide, and those of a List lie at their places in a box as high as all of them.
//!
//! ```no_run
//! use nativane_core::{PropertyId, WidgetKind};
//!
//! let mounted = nativane_web::mount(None, |app| {
//!     let window = app.create(WidgetKind::Window)?;
//!     let label = app.create(WidgetKind::Label)?;
//!     app.set(label, PropertyId::Text, "Hello")?;
//!     app.append(window, label)?;
//!     Ok(())
//! })?;
//! mounted.on_error(|error| { /* The console has it already. */ });
//! # Ok::<(), nativane_web::MountError>(())
//! ```
//!
//! # The page
//!
//! An application lives in a `<nativane-app>` element that [`mount`] appends to
//! the element it is given, or to the body. Its Window is a region that fills
//! it. An application in the body owns the page: the Window fills the viewport,
//! the margin of the body goes, `title` sets the title of the document, and a
//! page that has no `color-scheme` follows the user's. All of that is undone
//! when the last application in the body is unmounted. An application in another element touches nothing
//! outside its own element, and `title` only names the region. Because the
//! element decides the size, `width` and `height` of a Window are ignored. In
//! an element with no height of its own the Window is as high as its content.
//!
//! A page switches an application off with `inert` on a container of it: the
//! user cannot operate it then, and `perform` refuses too. A disabled
//! `<fieldset>` around it does nothing.
//!
//! # Styles and the shadow root
//!
//! The controls are in an open shadow root of `<nativane-app>`. That is the only
//! way to keep the style sheets of a page out, whatever their selectors: a rule
//! such as `button { margin: 8px }` cannot reach into it, and the inherited
//! properties are reset on the host. In the other direction nothing of Nativane
//! reaches the page. The price is small: `aria-describedby` works because the
//! descriptions are in the same shadow root, the focused element is
//! `shadowRoot.activeElement`, and Playwright's selectors see through an open
//! root. Events of the controls still reach listeners of the page, which see
//! `<nativane-app>` as their target.
//!
//! # Elements of the page
//!
//! [`attach`] puts an element of the application into a NativeHost: a custom
//! element, a canvas, or whatever a library has made. It becomes a child of
//! `<nativane-app>` and is shown through a `<slot>`, with the `slot` attribute
//! set for that, so it stays in the document of the page:
//!
//! - Its rules in the style sheets of the page apply, and `document` finds it.
//!   What it only inherits, such as the font and the colour, comes from the
//!   application, but the writing direction from the page around it. That is
//!   read once, in the turn that creates the NativeHost: a page that changes its
//!   direction later sets that of the element itself.
//! - It gets the frame of the node, also if a style sheet gives it a height or
//!   its content is larger; only a `min-height` keeps it higher. An absolute
//!   position is one in the frame. A width from a style sheet counts as its
//!   natural width, and then stays; use the properties of the NativeHost
//!   instead. A percentage of an unknown size counts as none.
//! - The browser lays it out, and does so again whenever its size changes.
//! - A NativeHost that is not enabled makes it `inert`: the user cannot reach
//!   it with the pointer or the keyboard. It looks the same as before, because
//!   only the element knows how it looks when it is disabled.
//! - Connecting and removing it calls `connectedCallback` and
//!   `disconnectedCallback` of a custom element, also those of the elements in
//!   it. Moving the node, hiding or disabling it does not.
//!
//! Fonts are 14 px `system-ui` in lines of 20 px. Controls keep the browser's
//! look, and colours follow the `color-scheme` of the element.
//!
//! # Dialogs
//!
//! A Message is one as well, with `role="alertdialog"` and three buttons of our own, of
//! which the last one confirms.
//!
//! A Dialog is a `<dialog>` element in the shadow root, shown with
//! `showModal()`: it is in the middle of the page, over everything, with its
//! title as a heading and as its name. While one is open the whole page is
//! inert, also what is around an application that is only a part of it, until
//! the Dialog closes, the application is unmounted, or the page shows the
//! application nowhere, with `display: none` or by removing it. It is no wider
//! and no higher than the page, and scrolls what does not fit. The browser does
//! not close it: Escape and the back button of a phone ask the application.
//!
//! # Scheduling
//!
//! A turn runs in a microtask, so its result is on screen with the next paint.
//! A turn that a turn itself requests, by posting a callback for example, runs
//! in a task of its own, so that the page stays responsive.
//!
//! # The clipboard
//!
//! It is that of `navigator.clipboard`. The browser has one only for a page from `https`
//! or `localhost`, gives it only for a moment after the user has done something in the
//! page, and may ask before a text is read, or show a button "Paste" for it. A page in an
//! `<iframe>` needs the permission in its attribute `allow`. A refusal goes to the console
//! with what the browser says, and an application that has asked for a text gets an empty one.
//!
//! # What is missing
//!
//! The capabilities `multiple_windows`, `screenshot`, `menus` and `file_dialogs`:
//! there is one Window, and Dialogs over it; Menus are not shown, and a dialog
//! for files is cancelled at once, as a page learns no path. A root that is no
//! Window has no element to be embedded in yet, and is not shown.

mod backend;
mod clipboard;
mod dialog;
mod focus;
mod host;
mod image;
mod input;
mod list;
mod message;
mod radio;
mod schedule;
mod scroll;
mod style;
mod table;
mod tabs;
mod text;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::error::Error;
use std::rc::Rc;

use nativane_core::{Application, BackendError, Capability, NodeId, TurnError, UsageError};
use wasm_bindgen::JsValue;
/// The `web_sys` of this backend, for the elements given to [`attach`].
pub use web_sys;
use web_sys::Element;

use crate::backend::{Page, WebBackend};

/// Why [`mount`] failed. The page is as it was before.
#[derive(Debug, thiserror::Error)]
pub enum MountError {
    /// The page could not be used.
    #[error(transparent)]
    Backend(#[from] BackendError),
    /// The function that builds the UI returned an error.
    #[error("the application could not be built: {0}")]
    Build(#[source] Box<dyn Error + Send + Sync>),
}

/// Mounts an application into `element`, or into the body of the document, and
/// lets `build` fill it. It returns at once: the browser owns the loop, and the
/// application stays until it is unmounted or its Window is closed, whether the
/// handle is kept or not.
pub fn mount(
    element: Option<&Element>,
    build: impl FnOnce(&Application) -> Result<(), Box<dyn Error + Send + Sync>>,
) -> Result<Mounted, MountError> {
    let id = NEXT_ID.with(|next| next.replace(next.get() + 1));
    let mut parts = None;
    let app = Application::new(|sink| {
        let page = Page::new(element, sink.clone())?;
        parts = Some((Rc::clone(&page), sink));
        Ok(WebBackend::new(page, id))
    })?;
    // `Application::new` has called the closure if it succeeded.
    let (page, sink) = parts.ok_or_else(|| BackendError::new("no backend was built"))?;
    let instance = Rc::new(Instance {
        app: app.clone(),
        sink,
        page,
        on_error: RefCell::default(),
        on_unmount: RefCell::default(),
    });
    INSTANCES.with_borrow_mut(|instances| instances.insert(id, instance));
    let mounted = Mounted { id };
    if let Err(error) = build(&app) {
        mounted.unmount();
        return Err(MountError::Build(error));
    }
    Ok(mounted)
}

/// Puts an element of the page into a NativeHost, in place of the one it has.
/// It is on the page at once, and visible with the turn that creates the node.
///
/// The host keeps the element until another one is attached, until [`detach`],
/// or until the node is destroyed or the application unmounted; then the element
/// has no parent any more. An application that removes the element itself, with
/// `remove()` for example, has detached it.
///
/// # Errors
///
/// Nothing changes if the node is no NativeHost, if the element has a parent, is
/// of another document or has the application inside it, or if the application
/// is not mounted by this backend.
///
/// ```no_run
/// # fn example(app: &nativane_core::Application, element: web_sys::Element)
/// # -> Result<(), Box<dyn std::error::Error>> {
/// use nativane_core::WidgetKind;
///
/// let host = app.create(WidgetKind::NativeHost)?;
/// nativane_web::attach(app, host, &element)?;
/// # Ok(())
/// # }
/// ```
pub fn attach(app: &Application, host: NodeId, element: &Element) -> Result<(), UsageError> {
    instance_of(app)?.page.hosts.attach(host, element)
}

/// Takes the element out of a NativeHost and returns it, `None` if there is
/// none.
///
/// # Errors
///
/// As for [`attach`].
pub fn detach(app: &Application, host: NodeId) -> Result<Option<Element>, UsageError> {
    instance_of(app)?.page.hosts.detach(host)
}

/// A mounted application. Clones refer to the same one.
#[derive(Clone, Debug)]
pub struct Mounted {
    id: u32,
}

impl Mounted {
    /// The application, or `None` once it is unmounted. Changes made through
    /// it appear on the page after the turn they request.
    pub fn application(&self) -> Option<Application> {
        instance(self.id).map(|instance| instance.app.clone())
    }

    /// Calls `callback` for every error of a turn, after it has gone to the
    /// console. It replaces the one set before. Errors of the turns that
    /// [`mount`] requested arrive too, as no turn has run by then.
    pub fn on_error(&self, callback: impl FnMut(&TurnError) + 'static) {
        if let Some(instance) = instance(self.id) {
            let old = instance.on_error.replace(Some(Box::new(callback)));
            drop(old);
        }
    }

    /// Calls `callback` once the application is unmounted, by
    /// [`unmount`](Self::unmount) or because its Window was closed. It replaces
    /// the one set before. An application that is unmounted already never calls
    /// it.
    pub fn on_unmount(&self, callback: impl FnOnce() + 'static) {
        if let Some(instance) = instance(self.id) {
            let old = instance.on_unmount.replace(Some(Box::new(callback)));
            drop(old);
        }
    }

    /// Takes the application off the page, removes every listener and destroys
    /// its roots. Does nothing the second time. It may be called from a handler.
    pub fn unmount(&self) {
        unmount(self.id);
    }
}

type ErrorCallback = Box<dyn FnMut(&TurnError)>;
type UnmountCallback = Box<dyn FnOnce()>;

struct Instance {
    app: Application,
    sink: nativane_core::InputSink,
    page: Rc<Page>,
    on_error: RefCell<Option<ErrorCallback>>,
    on_unmount: RefCell<Option<UnmountCallback>>,
}

thread_local! {
    /// The mounted applications. This is what keeps them alive, and how the
    /// function of `turn_requester` finds the one it belongs to.
    static INSTANCES: RefCell<HashMap<u32, Rc<Instance>>> = RefCell::default();
    static NEXT_ID: Cell<u32> = const { Cell::new(0) };
    /// The application whose turn is running.
    static RUNNING: Cell<Option<u32>> = const { Cell::new(None) };
}

fn instance(id: u32) -> Option<Rc<Instance>> {
    INSTANCES.with_borrow(|instances| instances.get(&id).cloned())
}

/// The instance of an application, if it is one of this backend.
fn instance_of(app: &Application) -> Result<Rc<Instance>, UsageError> {
    let instance = INSTANCES.with_borrow(|instances| {
        let mut all = instances.values();
        all.find(|instance| instance.sink.belongs_to(app)).cloned()
    });
    instance.ok_or_else(|| {
        if app.backend_info().name == backend::NAME {
            UsageError::ApplicationGone
        } else {
            UsageError::MissingCapability(Capability::NativeHost)
        }
    })
}

/// Answers a request for a turn of the application `id`.
pub(crate) fn request_turn(id: u32) {
    let turn = move || run_turn(id);
    // What a turn asks for itself must not starve the browser.
    if RUNNING.get() == Some(id) {
        schedule::later(turn);
    } else {
        schedule::microtask(turn);
    }
}

fn run_turn(id: u32) {
    let Some(instance) = instance(id) else {
        return;
    };
    let outer = RUNNING.replace(Some(id));
    let result = instance.sink.run_turn();
    RUNNING.set(outer);
    instance.page.hosts.release_unused();
    if let Err(error) = result {
        report(&instance, &error);
    }
    if instance.sink.is_finished() {
        unmount(id);
    }
}

fn report(instance: &Instance, error: &TurnError) {
    let mut message = format!("nativane: {error}");
    let mut source = error.source();
    while let Some(cause) = source {
        message = format!("{message}: {cause}");
        source = cause.source();
    }
    web_sys::console::error_1(&JsValue::from_str(&message));
    // Taken out while it runs, as it may set another or unmount.
    let callback = instance.on_error.take();
    if let Some(mut callback) = callback {
        callback(error);
        let mut slot = instance.on_error.borrow_mut();
        if slot.is_none() {
            *slot = Some(callback);
        }
    }
}

fn unmount(id: u32) {
    let Some(instance) = INSTANCES.with_borrow_mut(|instances| instances.remove(&id)) else {
        return;
    };
    Page::tear_down(&instance.page);
    // Drops the handlers, which may hold the application.
    for root in instance.app.roots() {
        // A root that a destruction before has taken with it is no error.
        let _ = instance.app.destroy(root);
    }
    let callback = instance.on_unmount.take();
    if let Some(callback) = callback {
        callback();
    }
}

#[cfg(test)]
mod tests {
    use nativane_core::WidgetKind;
    use wasm_bindgen::JsCast;

    use super::*;

    #[test]
    fn an_application_of_another_backend_is_refused() -> Result<(), Box<dyn Error>> {
        let (app, _) = nativane_headless::application()?;
        let host = app.create(WidgetKind::NativeHost)?;
        // There is no page here. The element is not looked at.
        let element: Element = JsValue::NULL.unchecked_into();
        let refused = UsageError::MissingCapability(Capability::NativeHost);
        assert_eq!(attach(&app, host, &element), Err(refused.clone()));
        assert_eq!(detach(&app, host), Err(refused));
        Ok(())
    }
}
