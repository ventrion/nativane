//! The web backend of Nativane. Every node is a semantic HTML element, and the
//! browser does the layout with flexbox (section 5 of the architecture
//! document). There is no canvas and no absolute positioning.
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
//! `<nativane-app>` as their target. A NativeHost will take its element from the
//! page through a `<slot>`, so that it keeps the page's styles.
//!
//! Fonts are 14 px `system-ui` in lines of 20 px. Controls keep the browser's
//! look, and colours follow the `color-scheme` of the element.
//!
//! # Scheduling
//!
//! A turn runs in a microtask, so its result is on screen with the next paint.
//! A turn that a turn itself requests, by posting a callback for example, runs
//! in a task of its own, so that the page stays responsive.
//!
//! # What is missing
//!
//! The capabilities `multiple_windows`, `screenshot` and `native_host`: there is
//! one Window, and a NativeHost is an empty element. A root that is no Window
//! has no element to be embedded in yet, and is not shown.

mod backend;
mod input;
mod schedule;
mod style;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::error::Error;
use std::rc::Rc;

use nativane_core::{Application, BackendError, TurnError};
use wasm_bindgen::JsValue;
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
    });
    INSTANCES.with_borrow_mut(|instances| instances.insert(id, instance));
    let mounted = Mounted { id };
    if let Err(error) = build(&app) {
        mounted.unmount();
        return Err(MountError::Build(error));
    }
    Ok(mounted)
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

    /// Takes the application off the page, removes every listener and destroys
    /// its roots. Does nothing the second time. It may be called from a handler.
    pub fn unmount(&self) {
        unmount(self.id);
    }
}

type ErrorCallback = Box<dyn FnMut(&TurnError)>;

struct Instance {
    app: Application,
    sink: nativane_core::InputSink,
    page: Rc<Page>,
    on_error: RefCell<Option<ErrorCallback>>,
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
}
