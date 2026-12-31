//! The engine with GTK4: WebKitGTK.

use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::c_void;
use std::rc::Weak;

use gtk4::prelude::*;
use gtk4::{gio, glib};
use webkit6::prelude::*;
use webkit6::{
    ContextMenu, ContextMenuAction, LoadEvent, NavigationPolicyDecision, NavigationType,
    NetworkError, NetworkSession, PermissionState, PolicyDecision, PolicyDecisionType, PolicyError,
    ResponsePolicyDecision, Settings, UserContentInjectedFrames, UserContentManager, UserScript,
    UserScriptInjectionTime, WebContext, WebView,
};

use crate::library::Error;
use crate::page::{History, Page, Place, Scripts, Way};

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
    web: WebView,
    contents: UserContentManager,
    session: NetworkSession,
    /// The widgets inside of the view.
    inside: gio::ListModel,
    page: OnceCell<Weak<Page>>,
    /// The address of the page that is there.
    address: RefCell<String>,
    /// How often a page has begun to go somewhere since the view was told to. The first is
    /// that, unless one was on its way already.
    begun: Cell<u32>,
    /// Where the page may not go, which it is not known yet whether to tell.
    refused: RefCell<Option<String>>,
}

impl View {
    pub fn new() -> Result<View, Error> {
        // The shared library has a `gtk4` of its own, which does not know that the
        // application has done this already.
        gtk4::init().map_err(|e| Error::Platform(e.to_string()))?;
        // Nothing is written, and no other view of the program knows anything of this one.
        let session = NetworkSession::new_ephemeral();
        session.set_persistent_credential_storage_enabled(false);
        let contents = UserContentManager::new();
        let settings = Settings::builder()
            // Else a page can take the whole screen.
            .enable_fullscreen(false)
            .enable_developer_extras(false)
            .build();
        let web = WebView::builder()
            // Not that of the program, which may have given it addresses of its own.
            .web_context(&WebContext::new())
            .network_session(&session)
            .user_content_manager(&contents)
            .settings(&settings)
            .build();
        let frame: Frame = glib::Object::new();
        web.set_parent(&frame);
        Ok(View {
            frame,
            inside: web.observe_children(),
            web,
            contents,
            session,
            page: OnceCell::new(),
            address: RefCell::default(),
            begun: Cell::default(),
            refused: RefCell::default(),
        })
    }

    pub fn connect(&self, page: &Weak<Page>) {
        let _ = self.page.set(page.clone());
        self.connect_messages(page);
        self.connect_loading(page);
        self.connect_refusals(page);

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

        let all = gtk4::EventControllerLegacy::new();
        all.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let of = page.clone();
        all.connect_event(move |_, event| {
            use gtk4::gdk::EventType::{ButtonPress, KeyPress, TouchBegin};
            if matches!(event.event_type(), ButtonPress | KeyPress | TouchBegin)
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
    }

    fn connect_messages(&self, page: &Weak<Page>) {
        let of = page.clone();
        self.contents
            .connect_script_message_received(Some(WORLD), move |_, message| {
                if let Some(page) = of.upgrade()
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
            let Some(page) = of.upgrade() else { return };
            let view = &page.view;
            match event {
                LoadEvent::Started => {
                    view.refused.take();
                }
                LoadEvent::Committed => {
                    // That of the view is already the next one if the application has just
                    // given that.
                    let shown = web.main_resource().and_then(|page| page.uri());
                    let address = shown.or_else(|| web.uri()).unwrap_or_default();
                    view.address.replace(address.to_string());
                    page.arrived(&address, view.begun.get() <= 1);
                }
                LoadEvent::Finished => {
                    view.look_at_address(&page);
                }
                _ => {}
            }
        });
        let of = page.clone();
        self.web.connect_uri_notify(move |_| {
            if let Some(page) = of.upgrade() {
                page.view.look_at_address(&page);
            }
        });
        let of = page.clone();
        self.web.connect_title_notify(move |web| {
            if let Some(page) = of.upgrade() {
                page.titled(&web.title().unwrap_or_default());
            }
        });
        let of = page.clone();
        self.web.connect_load_failed(move |_, _, address, error| {
            if let Some(page) = of.upgrade() {
                page.view.failed(&page, address, error);
            }
            // Or WebKit shows a page of its own.
            true
        });
        let of = page.clone();
        self.web.connect_web_process_terminated(move |_, _| {
            if let Some(page) = of.upgrade() {
                page.crashed();
            }
        });
    }

    /// Tells an address that the page has got without another one being loaded.
    ///
    /// While the view is on its way, it has the address to which it wants. A page could so have
    /// that of another one shown, which never comes.
    fn look_at_address(&self, page: &Page) {
        let entry = self.web.back_forward_list();
        let entry = entry.and_then(|list| list.current_item());
        let now = self.web.uri();
        let is_there = !self.web.is_loading() || entry.is_some_and(|entry| entry.uri() == now);
        let now = now.unwrap_or_default();
        if is_there && *self.address.borrow() != now {
            self.address.replace(now.to_string());
            page.moved(&now);
        }
    }

    fn failed(&self, page: &Page, address: &str, error: &glib::Error) {
        if let Some(refused) = self.refused.take() {
            page.refused(&refused);
        } else if error.matches(PolicyError::FrameLoadInterruptedByPolicyChange) {
            page.is_nothing(address);
        } else if !error.matches(NetworkError::Cancelled) {
            page.failed(error.message());
        }
    }

    fn connect_refusals(&self, page: &Weak<Page>) {
        let of = page.clone();
        self.web.connect_decide_policy(move |_, decision, what| {
            let may = of.upgrade().is_some_and(|page| match what {
                PolicyDecisionType::Response => page.view.takes(&page, decision),
                PolicyDecisionType::NavigationAction => page.view.goes(&page, decision),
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
        self.web.connect_create(move |_, action| {
            let address = action.request().and_then(|request| request.uri());
            if let (Some(page), Some(address)) = (of.upgrade(), address) {
                page.wants_window(&address);
            }
            None
        });
        // Also what was not known to be one, such as a link with `download`.
        let of = page.clone();
        self.session.connect_download_started(move |_, download| {
            download.cancel();
            let address = download.request().and_then(|request| request.uri());
            if let (Some(page), Some(address)) = (of.upgrade(), address) {
                page.is_file(&address);
            }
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
        if way == Way::New && !action.is_redirect() {
            self.begun.set(self.begun.get() + 1);
        }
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

    // --------------------------------------------- what the page asks for -----

    pub fn widget(&self) -> Widget {
        self.frame.clone().upcast()
    }

    pub fn address(&self) -> *mut c_void {
        self.frame.as_ptr().cast()
    }

    pub fn load(&self, address: &str) {
        self.begun.set(0);
        self.web.load_uri(address);
    }

    /// Loads HTML under an address, with what it needs for messages.
    pub fn load_html(&self, html: &str, address: &str, scripts: Option<Scripts>) {
        self.contents.remove_all_scripts();
        if let Some(Scripts { page, bridge }) = scripts {
            let (frames, start) = (
                UserContentInjectedFrames::TopFrame,
                UserScriptInjectionTime::Start,
            );
            let bridge = UserScript::for_world(&bridge, frames, start, WORLD, &[], &[]);
            self.contents.add_script(&bridge);
            let page = UserScript::new(&page, frames, start, &[], &[]);
            self.contents.add_script(&page);
        }
        self.web.load_html(html, Some(address));
    }

    pub fn history(&self) -> History {
        let Some(list) = self.web.back_forward_list() else {
            return History::default();
        };
        let address = |item: webkit6::BackForwardListItem| item.uri().unwrap_or_default().into();
        History {
            back: list.back_list().into_iter().map(address).collect(),
            now: list.current_item().map(address),
            forward: list.forward_list().into_iter().map(address).collect(),
        }
    }

    /// Goes to a page in the history, by its place from the one that is there now.
    pub fn go(&self, by: i32) {
        let list = self.web.back_forward_list();
        if let Some(item) = list.and_then(|list| list.nth_item(by)) {
            self.web.go_to_back_forward_list_item(&item);
        }
    }

    pub fn reload(&self) {
        self.web.reload();
    }

    /// Runs a script next to `bridge.js` in the page, not in a frame.
    pub fn run(&self, script: &str) {
        let nothing = None::<&gio::Cancellable>;
        self.web
            .evaluate_javascript(script, Some(WORLD), None, nothing, |_| {});
    }

    pub fn later(&self, run: impl FnOnce() + 'static) {
        glib::idle_add_local_once(run);
    }
}

impl Drop for View {
    fn drop(&mut self) {
        self.web.stop_loading();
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
