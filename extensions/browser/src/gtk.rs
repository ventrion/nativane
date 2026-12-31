//! The engine with GTK4: WebKitGTK. Each thing that the application gives gets a `WebView`
//! of its own, see `page.rs`. The one before leaves the window and its process is killed,
//! which is nothing that a page is asked about or can hear of.

use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::c_void;
use std::rc::{Rc, Weak};
use std::time::Duration;

use gtk4::prelude::*;
use gtk4::{gio, glib};
use webkit6::prelude::*;
use webkit6::{
    ContextMenu, ContextMenuAction, FileChooserRequest, LoadEvent, NavigationPolicyDecision,
    NavigationType, NetworkError, NetworkSession, PermissionState, PolicyDecision,
    PolicyDecisionType, PolicyError, ResponsePolicyDecision, Settings, UserContentInjectedFrames,
    UserContentManager, UserScript, UserScriptInjectionTime, WebContext, WebView,
};

use crate::library::Error;
use crate::page::{History, Page, Place, Show, Way};

pub use gtk4::Widget;

/// The world of `bridge.js`. What a page does is in another one.
const WORLD: &str = "nativane";

/// The widget around the view of WebKit, which asks for no room itself.
mod frame {
    use gtk4::subclass::prelude::*;
    use gtk4::{Orientation, Widget, glib, prelude::*};

    #[derive(Default)]
    pub struct Frame;

    #[glib::object_subclass]
    impl ObjectSubclass for Frame {
        const NAME: &'static str = "NativaneBrowser";
        type Type = super::Frame;
        type ParentType = Widget;
    }

    impl ObjectImpl for Frame {
        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for Frame {
        /// What a browser gives an `<iframe>`. Any size will do.
        fn measure(&self, orientation: Orientation, _: i32) -> (i32, i32, i32, i32) {
            match orientation {
                Orientation::Horizontal => (0, 300, -1, -1),
                _ => (0, 150, -1, -1),
            }
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            if let Some(child) = self.obj().first_child() {
                child.allocate(width, height, baseline, None);
            }
        }
    }
}

glib::wrapper! {
    pub struct Frame(ObjectSubclass<frame::Frame>)
        @extends Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

/// The engine of an instance.
pub struct View {
    frame: Frame,
    context: WebContext,
    session: NetworkSession,
    settings: Settings,
    page: OnceCell<Weak<Page>>,
    shown: RefCell<Option<Rc<Shown>>>,
}

/// A view of WebKit with a process of its own, for one thing that the application gives and
/// where that leads.
struct Shown {
    web: WebView,
    contents: UserContentManager,
    /// The widgets inside of the view.
    inside: gio::ListModel,
    /// It was told to load something.
    is_begun: Cell<bool>,
    /// The address of the page that is there.
    address: RefCell<String>,
    /// Another page is on its way.
    is_going: Cell<bool>,
    /// Where the page may not go, which it is not known yet whether to tell.
    refused: RefCell<Option<String>>,
    /// Closes the dialog in which the user chooses a file for the page.
    dialog: RefCell<Option<gio::Cancellable>>,
}

impl Shown {
    /// Takes the page away for good. From here on nobody hears of it, as each signal asks
    /// [`page_of`] first.
    fn end(&self) {
        if let Some(dialog) = self.dialog.take() {
            dialog.cancel();
        }
        self.web.unparent();
        if self.is_begun.get() {
            self.web.stop_loading();
            // Whatever the page is doing: the process is killed. Without this it may be kept
            // for a while, for the next page of the same site.
            self.web.terminate_web_process();
        }
    }
}

/// The page, if this view of WebKit is the one that is shown. What comes from one that was
/// taken away ends here.
fn page_of(page: &Weak<Page>, web: &WebView) -> Option<(Rc<Page>, Rc<Shown>)> {
    let page = page.upgrade()?;
    let shown = page.view.shown.borrow().clone();
    let shown = shown.filter(|shown| shown.web == *web)?;
    Some((page, shown))
}

impl View {
    pub fn new() -> Result<View, Error> {
        // The shared library has a `gtk4` of its own, which does not know that the
        // application has done this already.
        gtk4::init().map_err(|e| Error::Platform(e.to_string()))?;
        // Nothing is written, and no other view of the program knows anything of this one.
        let session = NetworkSession::new_ephemeral();
        session.set_persistent_credential_storage_enabled(false);
        let settings = Settings::builder()
            // Else a page can take the whole screen.
            .enable_fullscreen(false)
            .enable_developer_extras(false)
            .build();
        Ok(View {
            frame: glib::Object::new(),
            // Not that of the program, which may have given it addresses of its own.
            context: WebContext::new(),
            session,
            settings,
            page: OnceCell::new(),
            shown: RefCell::default(),
        })
    }

    pub fn connect(&self, page: &Weak<Page>) {
        let _ = self.page.set(page.clone());
        // Also what was not known to be one, such as a link with `download`.
        let of = page.clone();
        self.session.connect_download_started(move |_, download| {
            download.cancel();
            let address = download.request().and_then(|request| request.uri());
            let page = download.web_view().and_then(|web| page_of(&of, &web));
            if let (Some((page, _)), Some(address)) = (page, address) {
                page.is_file(&address);
            }
        });

        let all = gtk4::EventControllerLegacy::new();
        all.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let of = page.clone();
        all.connect_event(move |_, event| {
            use gtk4::gdk::EventType::{ButtonPress, DropStart, KeyPress, TouchBegin};
            let kind = event.event_type();
            if matches!(kind, ButtonPress | DropStart | KeyPress | TouchBegin)
                && let Some(page) = of.upgrade()
            {
                page.used();
            }
            glib::Propagation::Proceed
        });
        self.frame.add_controller(all);

        // WebKit gives a key back to the window that no page takes, as where there is none.
        let rest = gtk4::EventControllerKey::new();
        rest.connect_key_pressed(|_, key, _, held| {
            use gtk4::gdk::{Key, ModifierType};
            let with =
                ModifierType::CONTROL_MASK | ModifierType::ALT_MASK | ModifierType::SUPER_MASK;
            // It would press the default button of the window.
            let is_enter = matches!(key, Key::Return | Key::KP_Enter | Key::ISO_Enter);
            match is_enter && !held.intersects(with) {
                true => glib::Propagation::Stop,
                false => glib::Propagation::Proceed,
            }
        });
        self.frame.add_controller(rest);
        self.begin();
    }

    /// Takes away what is there, whatever it is doing, and shows this in a new view.
    pub fn show(&self, what: Show<'_>) {
        let shown = self.shown.borrow().clone();
        // One that was told nothing yet has no page in it.
        let shown = match shown.filter(|shown| !shown.is_begun.get()) {
            Some(shown) => shown,
            None => self.begin(),
        };
        shown.is_begun.set(!matches!(what, Show::Nothing));
        match what {
            Show::Nothing => {}
            Show::Address(address) => shown.web.load_uri(address),
            Show::Html(html, address, scripts) => {
                let (frames, start) = (
                    UserContentInjectedFrames::TopFrame,
                    UserScriptInjectionTime::Start,
                );
                let bridge = &scripts.bridge;
                let bridge = UserScript::for_world(bridge, frames, start, WORLD, &[], &[]);
                shown.contents.add_script(&bridge);
                let page = UserScript::new(&scripts.page, frames, start, &[], &[]);
                shown.contents.add_script(&page);
                shown.web.load_html(html, Some(address));
            }
        }
    }

    /// A new view of WebKit in place of the one before.
    fn begin(&self) -> Rc<Shown> {
        let has_focus = self.frame.focus_child().is_some();
        if let Some(before) = self.shown.take() {
            before.end();
        }
        let contents = UserContentManager::new();
        let web = WebView::builder()
            .web_context(&self.context)
            .network_session(&self.session)
            .user_content_manager(&contents)
            .settings(&self.settings)
            .build();
        web.set_parent(&self.frame);
        let shown = Rc::new(Shown {
            inside: web.observe_children(),
            web,
            contents,
            is_begun: Cell::default(),
            address: RefCell::default(),
            is_going: Cell::default(),
            refused: RefCell::default(),
            dialog: RefCell::default(),
        });
        self.shown.replace(Some(Rc::clone(&shown)));
        if let Some(page) = self.page.get() {
            shown.connect(page);
        }
        if has_focus {
            shown.web.grab_focus();
        }
        shown
    }

    pub fn widget(&self) -> Widget {
        self.frame.clone().upcast()
    }

    pub fn address(&self) -> *mut c_void {
        self.frame.as_ptr().cast()
    }

    pub fn history(&self) -> History {
        let shown = self.shown.borrow();
        let list = shown.as_ref().and_then(|s| s.web.back_forward_list());
        let Some(list) = list else {
            return History::default();
        };
        let address = |item: webkit6::BackForwardListItem| item.uri().unwrap_or_default().into();
        History {
            back: list.back_list().into_iter().map(address).collect(),
            forward: list.forward_list().into_iter().map(address).collect(),
        }
    }

    /// Runs a script next to `bridge.js` in the page, not in a frame.
    pub fn run(&self, script: &str) {
        if let Some(shown) = &*self.shown.borrow() {
            let nothing = None::<&gio::Cancellable>;
            let web = &shown.web;
            web.evaluate_javascript(script, Some(WORLD), None, nothing, |_| {});
        }
    }

    pub fn later(&self, after: Duration, run: impl FnOnce() + 'static) {
        match after.is_zero() {
            true => glib::idle_add_local_once(run),
            false => glib::timeout_add_local_once(after, run),
        };
    }
}

impl Drop for View {
    fn drop(&mut self) {
        if let Some(shown) = self.shown.take() {
            shown.end();
        }
    }
}

impl Shown {
    fn connect(&self, page: &Weak<Page>) {
        self.connect_messages(page);
        self.connect_loading(page);
        self.connect_refusals(page);
        let of = page.clone();
        self.web.connect_run_file_chooser(move |web, request| {
            match page_of(&of, web) {
                Some((_, shown)) => shown.choose_file(request),
                None => request.cancel(),
            }
            true
        });

        // WebKit asks a text view, which nobody sees, what the keys for editing are. Tab
        // would go there from the end of the page and never come out again.
        let keep_out = |inside: &gio::ListModel| {
            for widget in inside.iter::<glib::Object>().flatten() {
                if let Ok(text) = widget.downcast::<gtk4::TextView>() {
                    text.set_can_focus(false);
                }
            }
        };
        keep_out(&self.inside);
        self.inside
            .connect_items_changed(move |inside, _, _, _| keep_out(inside));
    }

    fn connect_messages(&self, page: &Weak<Page>) {
        let (of, web) = (page.clone(), self.web.downgrade());
        self.contents
            .connect_script_message_received(Some(WORLD), move |_, message| {
                if let Some(web) = web.upgrade()
                    && let Some((page, _)) = page_of(&of, &web)
                    && message.is_string()
                {
                    page.heard(&message.to_str());
                }
            });
        // The page has no such function, nor has any frame inside it.
        self.contents
            .register_script_message_handler(WORLD, Some(WORLD));
    }

    fn connect_loading(&self, page: &Weak<Page>) {
        let of = page.clone();
        self.web.connect_load_changed(move |web, event| {
            let Some((page, shown)) = page_of(&of, web) else {
                return;
            };
            match event {
                LoadEvent::Started => {
                    shown.is_going.set(true);
                    shown.refused.take();
                }
                LoadEvent::Committed => {
                    shown.is_going.set(false);
                    let now = web.main_resource().and_then(|page| page.uri());
                    let address = now.or_else(|| web.uri()).unwrap_or_default();
                    shown.address.replace(address.to_string());
                    page.arrived(&address);
                }
                LoadEvent::Finished => {
                    shown.look_at_address(&page);
                }
                _ => {}
            }
        });
        let of = page.clone();
        self.web.connect_uri_notify(move |web| {
            // The view has another address a moment before it says that it is on its way.
            let (of, web) = (of.clone(), web.clone());
            glib::idle_add_local_once(move || {
                if let Some((page, shown)) = page_of(&of, &web) {
                    shown.look_at_address(&page);
                }
            });
        });
        let of = page.clone();
        self.web.connect_title_notify(move |web| {
            if let Some((page, _)) = page_of(&of, web) {
                page.titled(&web.title().unwrap_or_default());
            }
        });
        let of = page.clone();
        self.web.connect_load_failed(move |web, _, _, error| {
            if let Some((page, shown)) = page_of(&of, web) {
                shown.is_going.set(false);
                shown.failed(&page, error);
            }
            // Or WebKit shows a page of its own.
            true
        });
        let of = page.clone();
        self.web.connect_web_process_terminated(move |web, _| {
            // Not while WebKit is at it, as this view is given up then.
            let (of, web) = (of.clone(), web.clone());
            glib::idle_add_local_once(move || {
                if let Some((page, _)) = page_of(&of, &web) {
                    page.crashed();
                }
            });
        });
    }

    /// Tells an address that the page has got without another one being loaded.
    ///
    /// While the view is on its way, it has the address to which it wants. A page could so have
    /// that of another one shown, which never comes. The entry in the history says no more: on
    /// the way back it is the one that is wanted from the beginning.
    fn look_at_address(&self, page: &Page) {
        let entry = self.web.back_forward_list();
        let entry = entry.and_then(|list| list.current_item());
        let now = self.web.uri();
        let is_there = !self.web.is_loading() || entry.is_some_and(|entry| entry.uri() == now);
        let now = now.unwrap_or_default();
        if is_there && !self.is_going.get() && *self.address.borrow() != now {
            self.address.replace(now.to_string());
            page.moved(&now);
        }
    }

    fn failed(&self, page: &Page, error: &glib::Error) {
        if let Some(refused) = self.refused.take() {
            page.refused(&refused);
        } else if error.matches(PolicyError::FrameLoadInterruptedByPolicyChange) {
            page.is_nothing();
        } else if error.matches(NetworkError::Cancelled) {
            page.stopped();
        } else {
            page.failed(error.message());
        }
    }

    fn connect_refusals(&self, page: &Weak<Page>) {
        let of = page.clone();
        self.web.connect_decide_policy(move |web, decision, what| {
            let may = page_of(&of, web).is_some_and(|(page, shown)| match what {
                PolicyDecisionType::Response => shown.takes(&page, decision),
                PolicyDecisionType::NavigationAction => shown.goes(&page, decision),
                // To `create`, which opens none.
                _ => true,
            });
            match may {
                true => decision.use_(),
                false => decision.ignore(),
            }
            true
        });
        let of = page.clone();
        self.web.connect_create(move |web, action| {
            let address = action.request().and_then(|request| request.uri());
            if let (Some((page, _)), Some(address)) = (page_of(&of, web), address) {
                page.wants_window(&address);
            }
            None
        });
        // Of every kind: the camera, the microphone, the screen, the place, the clipboard,
        // notifications, the pointer, and what else there will be.
        self.web.connect_permission_request(|_, request| {
            request.deny();
            true
        });
        self.web.connect_query_permission_state(|_, query| {
            query.finish(PermissionState::Denied);
            true
        });
        self.web.connect_enter_fullscreen(|_| true);
        self.web.connect_print(|_, _| true);
        self.web.connect_context_menu(|_, menu, _| {
            leave_out(menu);
            false
        });
    }

    /// Whether the page, or a frame inside it, may go to an address.
    fn goes(&self, page: &Page, decision: &PolicyDecision) -> bool {
        let decision = decision.downcast_ref::<NavigationPolicyDecision>();
        let Some(action) = decision.and_then(|decision| decision.navigation_action()) else {
            return false;
        };
        let address = action.request().and_then(|request| request.uri());
        let address = address.unwrap_or_default();
        let kind = action.navigation_type();
        let way = match kind {
            NavigationType::BackForward => Way::History,
            NavigationType::Reload => Way::Again,
            _ => Way::New,
        };
        let may = page.allows(&address, way, Place::Unknown);
        if !may {
            if action.is_user_gesture() || kind == NavigationType::LinkClicked {
                page.refused(&address);
            } else {
                // If it is the page and no frame, it fails now.
                self.refused.replace(Some(address.into()));
            }
        }
        may
    }

    /// Whether an answer is shown.
    fn takes(&self, page: &Page, decision: &PolicyDecision) -> bool {
        let Some(decision) = decision.downcast_ref::<ResponsePolicyDecision>() else {
            return false;
        };
        let Some(response) = decision.response() else {
            return false;
        };
        let address = response.uri().unwrap_or_default();
        let is_page = decision.is_main_frame_main_resource();
        let place = if is_page { Place::Page } else { Place::Frame };
        if !page.allows(&address, Way::History, place) {
            if is_page {
                page.refused(&address);
            }
            return false;
        }
        let headers = response.http_headers();
        let disposition = headers.and_then(|headers| headers.one("Content-Disposition"));
        let kind = disposition
            .as_deref()
            .and_then(|text| text.split(';').next());
        let is_attached = kind.is_some_and(|kind| !kind.trim().eq_ignore_ascii_case("inline"));
        let is_file = is_attached || !decision.is_mime_type_supported();
        if is_file && is_page {
            page.is_file(&address);
        }
        !is_file
    }

    /// Has the user choose a file. The dialog of WebKit would stay when the page has gone.
    fn choose_file(&self, request: &FileChooserRequest) {
        let dialog = gtk4::FileDialog::new();
        dialog.set_default_filter(request.mime_types_filter().as_ref());
        let window = self.web.root().and_downcast::<gtk4::Window>();
        let window = window.as_ref();
        let end = gio::Cancellable::new();
        self.dialog.replace(Some(end.clone()));
        let several = request.selects_multiple();
        let request = request.clone();
        let answer = move |files: Vec<gio::File>| {
            let paths = files.iter().filter_map(|file| file.path());
            let paths: Vec<String> = paths
                .filter_map(|path| path.into_os_string().into_string().ok())
                .collect();
            let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
            match paths.is_empty() {
                true => request.cancel(),
                false => request.select_files(&paths),
            }
        };
        if several {
            dialog.open_multiple(window, Some(&end), move |chosen| {
                let chosen = chosen.map(|all| all.iter::<gio::File>().flatten().collect());
                answer(chosen.unwrap_or_default());
            });
        } else {
            dialog.open(window, Some(&end), move |chosen| {
                answer(chosen.into_iter().collect());
            });
        }
    }
}

/// Takes out of the menu of the page what is refused anyway.
fn leave_out(menu: &ContextMenu) {
    use ContextMenuAction::{
        DownloadAudioToDisk, DownloadImageToDisk, DownloadLinkToDisk, DownloadVideoToDisk,
    };
    for item in menu.items() {
        if matches!(
            item.stock_action(),
            DownloadLinkToDisk | DownloadImageToDisk | DownloadVideoToDisk | DownloadAudioToDisk
        ) {
            menu.remove(&item);
        }
    }
}
