//! The engine with GTK4: WebKitGTK. Each thing that the application gives gets a `WebView`
//! of its own, see `page.rs`. The one before leaves the window and its process is killed,
//! which is nothing that a page is asked about or can hear of.

use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::c_void;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use gtk4::prelude::*;
use gtk4::subclass::prelude::ObjectSubclassIsExt;
use gtk4::{gio, glib};
use webkit6::prelude::*;
use webkit6::{
    ContextMenu, ContextMenuAction, FileChooserRequest, LoadEvent, NavigationPolicyDecision,
    NavigationType, NetworkError, NetworkSession, PermissionState, PolicyDecision,
    PolicyDecisionType, PolicyError, ResponsePolicyDecision, Settings, UserContentInjectedFrames,
    UserContentManager, UserScript, UserScriptInjectionTime, WebContext, WebView,
};

use crate::library::Error;
use crate::page::{FromView, History, Now, Page, Place, Show, Then, Way};
use crate::sandbox;

pub use gtk4::Widget;

/// The world of `bridge.js` and of what a page is asked. What a page does is in another one.
const WORLD: &str = "nativane";

/// The widget around the view of WebKit, which asks for no room itself.
mod frame {
    use gtk4::subclass::prelude::*;
    use gtk4::{Orientation, Widget, glib, prelude::*};

    #[derive(Default)]
    pub struct Frame {
        /// What the view draws is thrown away.
        pub is_veiled: std::cell::Cell<bool>,
    }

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
            let child = self.obj().first_child();
            if let Some(child) = child.filter(|child| child.should_layout()) {
                child.allocate(width, height, baseline, None);
            }
        }

        /// A view that is veiled has to draw, or its page would not paint. Nobody sees it.
        fn snapshot(&self, snapshot: &gtk4::Snapshot) {
            let Some(child) = self.obj().first_child() else {
                return;
            };
            if self.is_veiled.get() {
                self.obj().snapshot_child(&child, &gtk4::Snapshot::new());
            } else {
                self.obj().snapshot_child(&child, snapshot);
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
    begun: Instant,
    /// The window has been drawn since somebody has asked for it last.
    is_drawn: Rc<Cell<bool>>,
}

/// A view of WebKit with a process of its own, for one thing that the application gives and
/// where that leads.
struct Shown {
    from: Rc<FromView>,
    web: WebView,
    contents: UserContentManager,
    /// The widgets inside of the view.
    inside: gio::ListModel,
    /// It was told to load something.
    is_begun: Cell<bool>,
    /// Where the page may not go, which it is not known yet whether to tell.
    refused: RefCell<Option<String>>,
    /// Closes the dialog in which the user chooses a file for the page.
    dialog: RefCell<Option<gio::Cancellable>>,
}

impl Shown {
    /// What the user chooses there is for the page that has asked, which goes.
    fn close_dialog(&self) {
        if let Some(dialog) = self.dialog.take() {
            dialog.cancel();
        }
    }

    /// Takes the page away for good. Nobody hears of it any more, as each signal asks
    /// [`current`] first.
    fn end(&self) {
        self.close_dialog();
        self.web.unparent();
        if self.is_begun.get() {
            self.web.stop_loading();
            // Whatever the page is doing: the process is killed. Without this it may be kept
            // for a while, for the next page of the same site.
            self.web.terminate_web_process();
        }
    }
}

/// The page and its view of WebKit, if what comes is from the one that is shown.
fn current(from: &FromView) -> Option<(Now, Rc<Shown>)> {
    let page = from.now()?;
    let shown = page.view().shown.borrow().clone()?;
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
            // No page that was kept comes back: back and forward are made by the library.
            .enable_page_cache(false)
            .build();
        Ok(View {
            frame: glib::Object::new(),
            // Not that of the program, which may have given it addresses of its own.
            context: WebContext::new(),
            session,
            settings,
            page: OnceCell::new(),
            shown: RefCell::default(),
            begun: Instant::now(),
            is_drawn: Rc::default(),
        })
    }

    pub fn connect(&self, page: &Weak<Page>) {
        let _ = self.page.set(page.clone());
        // Also what was not known to be one, such as a link with `download`.
        let of = page.clone();
        self.session.connect_download_started(move |_, download| {
            download.cancel();
            let address = download.request().and_then(|request| request.uri());
            if let Some(page) = of.upgrade()
                && let Some((page, shown)) = page.view().current()
                && download.web_view().as_ref() == Some(&shown.web)
                && let Some(address) = address
            {
                page.is_file(&address);
            }
        });

        let all = gtk4::EventControllerLegacy::new();
        all.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let of = page.clone();
        all.connect_event(move |all, event| {
            use gtk4::gdk::EventType::{ButtonPress, DropStart, KeyPress, TouchBegin};
            let kind = event.event_type();
            if matches!(kind, ButtonPress | DropStart | KeyPress | TouchBegin)
                && let Some(page) = of.upgrade()
                && let Some((page, _)) = page.view().current()
            {
                page.used();
                // The view gets it once it is shown.
                if kind == ButtonPress
                    && !page.is_shown()
                    && let Some(frame) = all.widget()
                {
                    frame.grab_focus();
                }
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
        if sandbox::is_allowed() {
            self.begin();
        }
    }

    fn current(&self) -> Option<(Now, Rc<Shown>)> {
        let shown = self.shown.borrow().clone()?;
        current(&shown.from)
    }

    /// Takes away what is there, whatever it is doing, and shows this in a new view, which
    /// has this number.
    pub fn show(&self, number: u64, what: Show<'_>) {
        // WebKit would end the program with its first view.
        if !sandbox::is_allowed() {
            return self.refuse(number, what);
        }
        let shown = self.shown.borrow().clone();
        // One that was told nothing yet has no page in it.
        let shown = match shown.filter(|shown| !shown.is_begun.get()) {
            Some(shown) => shown,
            None => self.begin(),
        };
        shown.from.becomes(number);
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

    /// Says that what has this number is not shown, as there is no view for it. The place
    /// stays empty.
    fn refuse(&self, number: u64, what: Show<'_>) {
        if matches!(what, Show::Nothing) {
            return;
        }
        let from = FromView::new(&self.page.get().cloned().unwrap_or_default());
        from.becomes(number);
        // The page is in the middle of giving this.
        self.later(Duration::ZERO, move || {
            if let Some(page) = from.now() {
                page.failed(sandbox::REFUSED);
            }
        });
    }

    /// A new view of WebKit in place of the one before.
    fn begin(&self) -> Rc<Shown> {
        self.hide();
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
        // Nobody sees it before `reveal`.
        web.set_visible(false);
        web.set_is_muted(true);
        web.set_parent(&self.frame);
        let page = self.page.get().cloned().unwrap_or_default();
        let shown = Rc::new(Shown {
            from: Rc::new(FromView::new(&page)),
            inside: web.observe_children(),
            web,
            contents,
            is_begun: Cell::default(),
            refused: RefCell::default(),
            dialog: RefCell::default(),
        });
        self.shown.replace(Some(Rc::clone(&shown)));
        shown.connect();
        shown
    }

    pub fn widget(&self) -> Widget {
        self.frame.clone().upcast()
    }

    pub fn address(&self) -> *mut c_void {
        self.frame.as_ptr().cast()
    }

    /// The other addresses of the view that is shown.
    pub fn history(&self) -> History {
        let shown = self.current();
        let list = shown.and_then(|(_, shown)| shown.web.back_forward_list());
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

    /// Asks the page something in the same world: a function of JavaScript, whose result only
    /// this gets.
    pub fn ask(&self, script: &str, then: Then) {
        if let Some(shown) = &*self.shown.borrow() {
            let from = Rc::clone(&shown.from);
            let nothing = None::<&gio::Cancellable>;
            let done = move |answer: Result<webkit6::javascriptcore::Value, glib::Error>| {
                let answer = answer.ok().filter(|answer| answer.is_string());
                if let Some(page) = from.now() {
                    then(&page, answer.map(|answer| answer.to_str().into()));
                }
            };
            let web = &shown.web;
            web.call_async_javascript_function(script, None, Some(WORLD), None, nothing, done);
        }
    }

    /// Hides the view of WebKit at once, and takes all input from it. All that it paints comes
    /// through this widget, so nothing of it is seen from here on.
    pub fn hide(&self) {
        // The focus stays here meanwhile, where nobody takes a key.
        let has_focus = self.frame.focus_child().is_some() || self.frame.has_focus();
        self.frame.set_focusable(true);
        if has_focus {
            self.frame.grab_focus();
        }
        if let Some(shown) = &*self.shown.borrow() {
            shown.close_dialog();
            shown.web.set_visible(false);
            shown.web.set_is_muted(true);
        }
        self.frame.imp().is_veiled.set(false);
    }

    /// Has the view paint, while nobody sees it, and keep away from all input.
    pub fn veil(&self) {
        if let Some(shown) = &*self.shown.borrow() {
            self.frame.imp().is_veiled.set(true);
            shown.takes_input(false);
            shown.web.set_visible(true);
            self.is_drawn();
        }
    }

    /// Shows the view. Only `Page::reveal` calls this.
    pub fn reveal(&self) {
        let Some(shown) = self.shown.borrow().clone() else {
            return;
        };
        let has_focus = self.frame.has_focus();
        self.frame.imp().is_veiled.set(false);
        shown.takes_input(true);
        shown.web.set_is_muted(false);
        self.frame.queue_draw();
        if has_focus {
            shown.web.grab_focus();
        }
        self.frame.set_focusable(false);
    }

    /// Whether the window was drawn since this was asked last, and this view in it: one without
    /// a width or a height is not.
    pub fn is_drawn(&self) -> bool {
        let is_drawn = Rc::clone(&self.is_drawn);
        self.frame.add_tick_callback(move |_, _| {
            is_drawn.set(true);
            glib::ControlFlow::Break
        });
        let has_size = self.frame.width() > 0 && self.frame.height() > 0;
        self.is_drawn.take() && self.frame.is_mapped() && has_size
    }

    /// A time that only goes on.
    pub fn now(&self) -> Duration {
        self.begun.elapsed()
    }

    pub fn later(&self, after: Duration, run: impl FnOnce() + 'static) {
        match after.is_zero() {
            // Before the messages of WebKit, so no page can hold it up.
            true => {
                let run = Cell::new(Some(run));
                glib::idle_add_local_full(glib::Priority::DEFAULT, move || {
                    if let Some(run) = run.take() {
                        run();
                    }
                    glib::ControlFlow::Break
                })
            }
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
    /// Whether the user, or a screen reader, reaches the view.
    fn takes_input(&self, may: bool) {
        self.web.set_can_target(may);
        self.web.set_can_focus(may);
        let hidden = gtk4::accessible::State::Hidden(!may);
        self.web.update_state(&[hidden]);
    }

    fn connect(&self) {
        self.connect_messages();
        self.connect_loading();
        self.connect_refusals();
        let from = Rc::clone(&self.from);
        self.web.connect_run_file_chooser(move |_, request| {
            match current(&from) {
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

    fn connect_messages(&self) {
        let from = Rc::clone(&self.from);
        self.contents
            .connect_script_message_received(Some(WORLD), move |_, message| {
                if let Some(page) = from.now()
                    && message.is_string()
                {
                    page.heard(&message.to_str());
                }
            });
        // The page has no such function, nor has any frame inside it.
        self.contents
            .register_script_message_handler(WORLD, Some(WORLD));
    }

    fn connect_loading(&self) {
        let from = Rc::clone(&self.from);
        self.web.connect_load_changed(move |_, event| {
            let Some((page, shown)) = current(&from) else {
                return;
            };
            match event {
                LoadEvent::Started => {
                    shown.refused.take();
                    page.goes();
                }
                // Only of the server, and only for the page itself.
                LoadEvent::Redirected => page.redirected(),
                LoadEvent::Committed => page.arrived(),
                _ => {}
            }
        });
        let from = Rc::clone(&self.from);
        self.web.connect_uri_notify(move |_| {
            if let Some(page) = from.now() {
                page.changed();
            }
        });
        let from = Rc::clone(&self.from);
        self.web.connect_title_notify(move |web| {
            if let Some(page) = from.now() {
                page.titled(&web.title().unwrap_or_default());
            }
        });
        let from = Rc::clone(&self.from);
        self.web.connect_load_failed(move |_, _, _, error| {
            if let Some((page, shown)) = current(&from) {
                page.stays();
                shown.failed(&page, error);
            }
            // Or WebKit shows a page of its own.
            true
        });
        let from = Rc::clone(&self.from);
        self.web.connect_web_process_terminated(move |_, _| {
            if let Some(page) = from.now() {
                page.crashed();
            }
        });
    }

    fn failed(&self, page: &Now, error: &glib::Error) {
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

    fn connect_refusals(&self) {
        let from = Rc::clone(&self.from);
        self.web.connect_decide_policy(move |_, decision, what| {
            let may = current(&from).is_some_and(|(page, shown)| match what {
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
        let from = Rc::clone(&self.from);
        self.web.connect_create(move |_, action| {
            let address = action.request().and_then(|request| request.uri());
            if let (Some(page), Some(address)) = (from.now(), address) {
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
        // Without a name and a password, so the page of the server for that comes, as on
        // macOS. The dialog of WebKit would lie over the page before.
        self.web.connect_authenticate(|_, request| {
            request.authenticate(None);
            true
        });
        // A page that nobody sees shows no dialog, which would hold up its answer.
        let from = Rc::clone(&self.from);
        self.web
            .connect_script_dialog(move |_, _| from.now().is_none_or(|page| !page.is_shown()));
        self.web.connect_print(|_, _| true);
        self.web.connect_context_menu(|_, menu, _| {
            leave_out(menu);
            false
        });
    }

    /// Whether the page, or a frame inside it, may go to an address.
    fn goes(&self, page: &Now, decision: &PolicyDecision) -> bool {
        let decision = decision.downcast_ref::<NavigationPolicyDecision>();
        let Some(action) = decision.and_then(|decision| decision.navigation_action()) else {
            return false;
        };
        let address = action.request().and_then(|request| request.uri());
        let address = address.unwrap_or_default();
        let kind = action.navigation_type();
        let place = match kind == NavigationType::BackForward && self.is_of_frame(&address) {
            true => Place::Frame,
            false => Place::Unknown,
        };
        let way = match kind {
            NavigationType::BackForward => Way::History,
            NavigationType::Reload => Way::Again,
            _ => Way::New,
        };
        let may = page.allows(&address, way, place);
        if !may {
            if way == Way::History {
                page.steps(&address);
            } else if page.is_coming()
                || action.is_user_gesture()
                || kind == NavigationType::LinkClicked
            {
                page.refused(&address);
            } else {
                // If it is the page and no frame, it fails now.
                self.refused.replace(Some(address.into()));
            }
        }
        may
    }

    /// Whether a frame goes back or forward, which WebKit does not say. If it is the page,
    /// this is already the address of the entry at which the list is.
    fn is_of_frame(&self, address: &str) -> bool {
        let list = self.web.back_forward_list();
        let now = list.and_then(|list| list.current_item());
        now.and_then(|now| now.uri())
            .is_some_and(|now| now != address)
    }

    /// Whether an answer is shown. For the page itself this is where it gets its permission.
    fn takes(&self, page: &Now, decision: &PolicyDecision) -> bool {
        let Some(decision) = decision.downcast_ref::<ResponsePolicyDecision>() else {
            return false;
        };
        let Some(response) = decision.response() else {
            return false;
        };
        let address = response.uri().unwrap_or_default();
        let is_page = decision.is_main_frame_main_resource();
        if !is_page && !page.allows(&address, Way::New, Place::Frame) {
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
        !is_file && (!is_page || page.permits(&address))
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
