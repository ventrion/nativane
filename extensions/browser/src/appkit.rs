//! The engine on macOS: WKWebView. Each thing that the application gives gets one of its own,
//! see `page.rs`. The one before leaves the window, and nobody holds it any more. All that is
//! `unsafe` in it calls methods of AppKit and WebKit, as in the backend for AppKit.
#![allow(unsafe_code)]

use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::c_void;
use std::ptr::null_mut;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, Message, class, define_class, msg_send,
};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSDragOperation, NSEvent, NSEventModifierFlags, NSMenu,
    NSModalResponseOK, NSOpenPanel, NSView, NSWindow, NSWindowOcclusionState,
};
use objc2_foundation::{
    NSArray, NSDictionary, NSError, NSHTTPURLResponse, NSKeyValueChangeKey,
    NSKeyValueObservingOptions, NSObject, NSObjectNSKeyValueObserverRegistration, NSObjectProtocol,
    NSPoint, NSRect, NSRunLoop, NSRunLoopCommonModes, NSSize, NSString, NSTimer, NSURL,
    NSURLErrorCancelled, NSURLErrorDomain, NSURLRequest, ns_string,
};
use objc2_web_kit::{
    WKBackForwardListItem, WKContentWorld, WKDownload, WKFrameInfo, WKMediaCaptureType,
    WKNavigation, WKNavigationAction, WKNavigationActionPolicy, WKNavigationDelegate,
    WKNavigationResponse, WKNavigationResponsePolicy, WKNavigationType, WKOpenPanelParameters,
    WKPermissionDecision, WKScriptMessage, WKScriptMessageHandler, WKSecurityOrigin, WKUIDelegate,
    WKUserContentController, WKUserScript, WKUserScriptInjectionTime, WKWebView,
    WKWebViewConfiguration, WKWebsiteDataStore, WKWindowFeatures,
};

use crate::library::Error;
use crate::page::{FromView, History, Now, Page, Place, Show, Then, Way};

pub type Widget = Retained<NSView>;

/// The one name that the headers of WebKit do not have.
mod not_in_headers {
    use objc2::{msg_send, sel};
    use objc2_foundation::{NSNumber, NSObjectProtocol, ns_string};
    use objc2_web_kit::WKPreferences;

    /// Takes `navigator.mediaDevices` out of every page and frame. Without this, a page on
    /// macOS 15 and 26 opened the dialog of macOS for the screen after one click, from the empty
    /// document of a frame, which `refuse.js` does not reach; and it got the picture if the user
    /// agreed. WebKit asks the application for the screen only by names that are not in its
    /// headers either.
    ///
    /// Without the setting, `refuse.js` remains.
    pub fn take_devices_away(preferences: &WKPreferences) {
        if preferences.respondsToSelector(sel!(_setMediaDevicesEnabled:)) {
            let (off, key) = (NSNumber::new_bool(false), ns_string!("mediaDevicesEnabled"));
            // SAFETY: the method of `NSObject` for a setting by its name, which is there as its
            // setter is, and is a truth value.
            let () = unsafe { msg_send![preferences, setValue: &*off, forKey: key] };
        }
    }
}

/// What a browser gives an `<iframe>`.
const SIZE: NSSize = NSSize::new(300.0, 150.0);
/// The number that WebKit gives a load that was refused or has become a download, and that
/// its headers do not name.
const INTERRUPTED: isize = 102;
/// What the user sees of a page.
#[derive(Clone, Copy, Default, PartialEq)]
enum Seen {
    #[default]
    Hidden,
    /// Nothing, but the page paints.
    Veiled,
    Shown,
}

define_class!(
    /// The view around that of WebKit, which has no size of its own.
    // SAFETY: `NSView` has no requirements for what overrides these, and there is no `Drop`.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[name = "NativaneBrowser"]
    #[ivars = Cell<Seen>]
    struct Frame;

    impl Frame {
        #[unsafe(method(intrinsicContentSize))]
        fn intrinsic_content_size(&self) -> NSSize {
            SIZE
        }

        /// While the page is not shown, the keys come here, where nobody takes them.
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_keys(&self) -> bool {
            self.ivars().get() != Seen::Shown
        }

        /// The view of WebKit gets no click and no drag before it is shown.
        #[unsafe(method_id(hitTest:))]
        fn hit(&self, point: NSPoint) -> Option<Retained<NSView>> {
            // SAFETY: the method of `NSView` with this name and type.
            let hit: Option<Retained<NSView>> = unsafe { msg_send![super(self), hitTest: point] };
            match self.ivars().get() {
                Seen::Shown => hit,
                _ => hit.map(|_| Retained::into_super(self.retain())),
            }
        }

        /// Nor does a screen reader find it.
        #[unsafe(method_id(accessibilityChildren))]
        fn for_screen_readers(&self) -> Option<Retained<NSArray>> {
            match self.ivars().get() {
                // SAFETY: as above, of `NSAccessibility`.
                Seen::Shown => unsafe { msg_send![super(self), accessibilityChildren] },
                _ => Some(NSArray::new()),
            }
        }

        /// A key that the page has left.
        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let with = NSEventModifierFlags::Command
                | NSEventModifierFlags::Control
                | NSEventModifierFlags::Option;
            // It would press the default button of the window. 36 is Return, 76 Enter.
            let is_enter = matches!(event.keyCode(), 36 | 76);
            if !is_enter || event.modifierFlags().intersects(with) {
                // SAFETY: the method of `NSView` with this name and type.
                let () = unsafe { msg_send![super(self), keyDown: event] };
            }
        }
    }
);

/// What a view of WebKit keeps.
struct Engine {
    from: Rc<FromView>,
    /// WebKit does not hold it. Without one, it decides itself: it gives a link of a page that
    /// was given up, and is still busy, to the program that is installed for it. So this is
    /// there as long as the view is, and refuses everything then.
    delegate: OnceCell<Retained<Delegate>>,
}

define_class!(
    /// That of WebKit, which tells when the user does something.
    // SAFETY: `WKWebView` may have subclasses, all methods go on to it, and there is no `Drop`.
    #[unsafe(super = WKWebView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Engine]
    #[name = "NativaneBrowserPage"]
    struct Web;

    impl Web {
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            self.used();
            // SAFETY: the method of `NSResponder` with this name and type.
            let () = unsafe { msg_send![super(self), mouseDown: event] };
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            self.used();
            // SAFETY: as above.
            let () = unsafe { msg_send![super(self), keyDown: event] };
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_keys(&self) -> bool {
            self.is_shown()
        }

        #[unsafe(method(draggingEntered:))]
        fn drag_enters(&self, drag: &AnyObject) -> NSDragOperation {
            if !self.is_shown() {
                return NSDragOperation::None;
            }
            // SAFETY: as above, of `NSDraggingDestination`.
            unsafe { msg_send![super(self), draggingEntered: drag] }
        }

        #[unsafe(method(draggingUpdated:))]
        fn drag_moves(&self, drag: &AnyObject) -> NSDragOperation {
            if !self.is_shown() {
                return NSDragOperation::None;
            }
            // SAFETY: as above.
            unsafe { msg_send![super(self), draggingUpdated: drag] }
        }

        /// The user drops something into the page.
        #[unsafe(method(performDragOperation:))]
        fn perform_drag(&self, drag: &AnyObject) -> bool {
            self.used();
            // SAFETY: as above, of `NSDraggingDestination`.
            self.is_shown() && unsafe { msg_send![super(self), performDragOperation: drag] }
        }

        /// Takes out of the menu of the page what is refused anyway.
        #[unsafe(method(willOpenMenu:withEvent:))]
        fn will_open_menu(&self, menu: &NSMenu, event: &NSEvent) {
            // SAFETY: as above, of `NSView`.
            let () = unsafe { msg_send![super(self), willOpenMenu: menu, withEvent: event] };
            for item in menu.itemArray() {
                let name = objc2_app_kit::NSUserInterfaceItemIdentification::identifier(&*item);
                if name.is_some_and(|name| name.to_string().contains("Download")) {
                    menu.removeItem(&item);
                }
            }
        }
    }
);

impl Web {
    fn is_shown(&self) -> bool {
        let page = self.ivars().from.now();
        page.is_some_and(|page| page.is_shown())
    }

    fn used(&self) {
        if let Some(page) = self.ivars().from.now() {
            page.used();
        }
    }
}

/// Tells an answer to WebKit, which ends the program if it gets none.
type Answer<'a, T> = &'a DynBlock<dyn Fn(T)>;

define_class!(
    /// What WebKit asks and tells.
    // SAFETY: `NSObject` has no requirements, and there is no `Drop`.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Rc<FromView>]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl WKNavigationDelegate for Delegate {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide_action(
            &self,
            _: &WKWebView,
            action: &WKNavigationAction,
            answer: Answer<'_, WKNavigationActionPolicy>,
        ) {
            let of = self.current();
            let (may, then) = match &of {
                Some((page, _)) => goes(page, action),
                None => (false, After::Nothing),
            };
            answer.call((match may {
                true => WKNavigationActionPolicy::Allow,
                false => WKNavigationActionPolicy::Cancel,
            },));
            then.tell(of.as_ref().map(|(page, _)| page));
        }

        #[unsafe(method(webView:decidePolicyForNavigationResponse:decisionHandler:))]
        fn decide_response(
            &self,
            _: &WKWebView,
            response: &WKNavigationResponse,
            answer: Answer<'_, WKNavigationResponsePolicy>,
        ) {
            let of = self.current();
            let (may, then) = match &of {
                Some((page, shown)) => {
                    let (may, then) = takes(page, response);
                    // SAFETY: WebKit has just made it.
                    if may && unsafe { response.isForMainFrame() } {
                        shown.permit(response);
                    }
                    match then {
                        // The one that has the permission may still come.
                        After::Empty if shown.is_awaited() => (may, After::Nothing),
                        then => (may, then),
                    }
                }
                None => (false, After::Nothing),
            };
            answer.call((match may {
                true => WKNavigationResponsePolicy::Allow,
                false => WKNavigationResponsePolicy::Cancel,
            },));
            then.tell(of.as_ref().map(|(page, _)| page));
        }

        #[unsafe(method(webView:didStartProvisionalNavigation:))]
        fn started(&self, _: &WKWebView, which: Option<&WKNavigation>) {
            if let Some((page, shown)) = self.current() {
                shown.going.replace(which.map(Message::retain));
                page.goes();
            }
        }

        /// Only of the server, and only for the page itself.
        #[unsafe(method(webView:didReceiveServerRedirectForProvisionalNavigation:))]
        fn redirected(&self, _: &WKWebView, _: Option<&WKNavigation>) {
            if let Some(page) = self.ivars().now() {
                page.redirected();
            }
        }

        #[unsafe(method(webView:didCommitNavigation:))]
        fn committed(&self, _: &WKWebView, which: Option<&WKNavigation>) {
            if let Some((page, shown)) = self.current() {
                shown.going.take();
                shown.has_come(which);
                // Else one with a newer permission may still come, and this one stays hidden.
                if !shown.is_awaited() {
                    page.arrived();
                }
            }
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn not_reached(&self, _: &WKWebView, which: Option<&WKNavigation>, error: &NSError) {
            if let Some((page, shown)) = self.current() {
                // Not if the page has gone on to another one already.
                let is_last = shown.going.borrow().as_deref() == which;
                if is_last {
                    shown.going.take();
                    page.stays();
                }
                shown.does_not_come(which);
                // Only the failure of what has the permission says that it does not come.
                if !shown.is_awaited() {
                    failed(&page, error);
                }
            }
        }

        #[unsafe(method(webView:didFailNavigation:withError:))]
        fn cut_off(&self, _: &WKWebView, _: Option<&WKNavigation>, error: &NSError) {
            // This is a document that has come. It says nothing of the next one.
            if let Some((page, shown)) = self.current()
                && !shown.is_awaited()
            {
                failed(&page, error);
            }
        }

        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn terminated(&self, _: &WKWebView) {
            if let Some(page) = self.ivars().now() {
                page.crashed();
            }
        }

        // None is allowed, so this is for one that begins in a way unknown here.
        #[unsafe(method(webView:navigationAction:didBecomeDownload:))]
        fn action_loads(&self, _: &WKWebView, _: &WKNavigationAction, download: &WKDownload) {
            // SAFETY: WebKit has just made it.
            unsafe { download.cancel(None) };
        }

        #[unsafe(method(webView:navigationResponse:didBecomeDownload:))]
        fn response_loads(&self, _: &WKWebView, _: &WKNavigationResponse, download: &WKDownload) {
            // SAFETY: as above.
            unsafe { download.cancel(None) };
        }
    }

    unsafe impl WKUIDelegate for Delegate {
        #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn create(
            &self,
            _: &WKWebView,
            _: &WKWebViewConfiguration,
            action: &WKNavigationAction,
            _: &WKWindowFeatures,
        ) -> Option<Retained<WKWebView>> {
            if let Some(page) = self.ivars().now() {
                page.wants_window(&wanted(action));
            }
            None
        }

        /// The microphone for the recognition of speech, which pages have, and the camera and the
        /// microphone themselves, should a page find a way to ask for them.
        #[unsafe(method(webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:))]
        fn capture(
            &self,
            _: &WKWebView,
            _: &WKSecurityOrigin,
            _: &WKFrameInfo,
            _: WKMediaCaptureType,
            answer: Answer<'_, WKPermissionDecision>,
        ) {
            answer.call((WKPermissionDecision::Deny,));
        }

        /// Without this, a page never gets a file.
        #[unsafe(method(webView:runOpenPanelWithParameters:initiatedByFrame:completionHandler:))]
        fn choose_file(
            &self,
            web: &WKWebView,
            parameters: &WKOpenPanelParameters,
            _: &WKFrameInfo,
            answer: Answer<'_, *mut NSArray<NSURL>>,
        ) {
            let current = self.current().filter(|(page, _)| page.is_shown());
            let (Some((_, shown)), Some(window)) = (current, web.window()) else {
                return answer.call((null_mut(),));
            };
            let panel = NSOpenPanel::openPanel(self.mtm());
            // SAFETY: WebKit has just made them.
            let (several, folders) = unsafe {
                (parameters.allowsMultipleSelection(), parameters.allowsDirectories())
            };
            panel.setAllowsMultipleSelection(several);
            panel.setCanChooseDirectories(folders);
            let (chosen, answer) = (panel.clone(), answer.copy());
            let done = RcBlock::new(move |response| {
                let urls = (response == NSModalResponseOK).then(|| chosen.URLs());
                let urls = urls.as_deref().map_or(null_mut(), |urls| {
                    std::ptr::from_ref(urls).cast_mut()
                });
                answer.call((urls,));
            });
            panel.beginSheetModalForWindow_completionHandler(&window, &done);
            shown.panel.replace(Some(panel));
        }
    }

    unsafe impl WKScriptMessageHandler for Delegate {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn heard(&self, _: &WKUserContentController, message: &WKScriptMessage) {
            // SAFETY: WebKit has just made it.
            let (is_page, body) =
                unsafe { (message.frameInfo().isMainFrame(), message.body()) };
            if let Some(page) = self.ivars().now()
                && let Some(text) = body.downcast_ref::<NSString>()
                && is_page
            {
                page.heard(&text.to_string());
            }
        }
    }

    impl Delegate {
        /// The title or the address is another one.
        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn observed(
            &self,
            key: Option<&NSString>,
            _: Option<&AnyObject>,
            _: Option<&NSDictionary<NSKeyValueChangeKey, AnyObject>>,
            _: *mut c_void,
        ) {
            let Some((page, shown)) = self.current() else { return };
            if key == Some(ns_string!("title")) {
                // SAFETY: on the main thread, as all of WebKit.
                let title = unsafe { shown.web.title() }.map(|title| title.to_string());
                page.titled(&title.unwrap_or_default());
            } else {
                page.changed();
            }
        }
    }
);

impl Delegate {
    /// The page and its view of WebKit, if what comes is from the one that is shown.
    fn current(&self) -> Option<(Now, Rc<Shown>)> {
        current(self.ivars())
    }
}

fn current(from: &FromView) -> Option<(Now, Rc<Shown>)> {
    let page = from.now()?;
    let shown = page.view().shown.borrow().clone()?;
    Some((page, shown))
}

/// What is told once WebKit has its answer, as it may cause another load.
enum After {
    Nothing,
    Refused(String),
    Steps(String),
    File(String),
    Empty,
}

impl After {
    fn tell(self, page: Option<&Now>) {
        match (self, page) {
            (After::Refused(address), Some(page)) => page.refused(&address),
            (After::Steps(address), Some(page)) => page.steps(&address),
            (After::File(address), Some(page)) => page.is_file(&address),
            (After::Empty, Some(page)) => page.is_nothing(),
            _ => {}
        }
    }
}

fn text_of(url: &NSURL) -> String {
    url.absoluteString()
        .map(|text| text.to_string())
        .unwrap_or_default()
}

/// Where an action goes.
fn wanted(action: &WKNavigationAction) -> String {
    // SAFETY: WebKit has just made it.
    let url = unsafe { action.request() }.URL();
    url.map(|url| text_of(&url)).unwrap_or_default()
}

/// Whether an answer is shown, and what is told then. For the page itself this is where it
/// gets its permission.
fn takes(page: &Now, asked: &WKNavigationResponse) -> (bool, After) {
    // SAFETY: WebKit has just made it.
    let (is_page, response, is_known) = unsafe {
        (
            asked.isForMainFrame(),
            asked.response(),
            asked.canShowMIMEType(),
        )
    };
    let address = response.URL().map(|url| text_of(&url)).unwrap_or_default();
    if !is_page && !page.allows(&address, Way::New, Place::Frame) {
        return (false, After::Nothing);
    }
    let http = response.downcast_ref::<NSHTTPURLResponse>();
    let header = ns_string!("Content-Disposition");
    let disposition = http.and_then(|http| http.valueForHTTPHeaderField(header));
    let disposition = disposition.map(|text| text.to_string());
    let kind = disposition
        .as_deref()
        .and_then(|text| text.split(';').next());
    let is_attached = kind.is_some_and(|kind| !kind.trim().eq_ignore_ascii_case("inline"));
    // Its view has a button that opens the file in Preview.
    let is_pdf = response.MIMEType().is_some_and(|kind| {
        let kind = kind.to_string().to_ascii_lowercase();
        matches!(&*kind, "application/pdf" | "text/pdf" | "application/x-pdf")
    });
    let is_known = is_known && !is_pdf;
    let is_empty = http.is_some_and(|http| matches!(http.statusCode(), 204 | 205));
    match is_page {
        true if is_empty => (false, After::Empty),
        true if is_attached || !is_known => (false, After::File(address)),
        true => (page.permits(&address), After::Nothing),
        _ => (!is_attached && is_known, After::Nothing),
    }
}

fn failed(page: &Now, error: &NSError) {
    let is_of = |domain: &NSString| *error.domain() == *domain;
    // SAFETY: a constant of Foundation.
    if is_of(unsafe { NSURLErrorDomain }) && error.code() == NSURLErrorCancelled {
        return page.stopped();
    }
    if is_of(ns_string!("WebKitErrorDomain")) && error.code() == INTERRUPTED {
        // What was refused was told already.
        return page.is_nothing();
    }
    page.failed(&error.localizedDescription().to_string());
}

/// Whether the page, or a frame inside it, may go to an address, and what is told then.
fn goes(page: &Now, action: &WKNavigationAction) -> (bool, After) {
    let address = wanted(action);
    // SAFETY: WebKit has just made it.
    let (target, kind, is_download) = unsafe {
        let target = action.targetFrame().map(|frame| frame.isMainFrame());
        (
            target,
            action.navigationType(),
            action.shouldPerformDownload(),
        )
    };
    if is_download {
        return (false, After::File(address));
    }
    let place = match target {
        // To `create`, which opens none.
        None => return (true, After::Nothing),
        Some(true) => Place::Page,
        Some(false) => Place::Frame,
    };
    let way = match kind {
        WKNavigationType::BackForward => Way::History,
        WKNavigationType::Reload => Way::Again,
        _ => Way::New,
    };
    let may = page.allows(&address, way, place);
    let then = match way {
        _ if may || place == Place::Frame => After::Nothing,
        Way::History => After::Steps(address),
        _ => After::Refused(address),
    };
    (may, then)
}

/// Has the loop run something, once so much time has passed.
fn later(after: Duration, run: impl FnOnce() + 'static) {
    let run = Cell::new(Some(run));
    let run = move || {
        if let Some(run) = run.take() {
            run();
        }
    };
    // SAFETY: a constant of Foundation; the blocks are run on this thread, once.
    unsafe {
        let main = NSRunLoop::mainRunLoop();
        if after.is_zero() {
            let modes = NSArray::from_slice(&[NSRunLoopCommonModes]);
            main.performInModes_block(&modes, &RcBlock::new(run));
        } else {
            let run = RcBlock::new(move |_| run());
            let seconds = after.as_secs_f64();
            let timer = NSTimer::timerWithTimeInterval_repeats_block(seconds, false, &run);
            main.addTimer_forMode(&timer, NSRunLoopCommonModes);
        }
    }
}

/// The engine of an instance.
pub struct View {
    main: MainThreadMarker,
    frame: Retained<Frame>,
    /// What the pages keep, in the memory, for as long as this is there.
    store: Retained<WKWebsiteDataStore>,
    page: OnceCell<Weak<Page>>,
    shown: RefCell<Option<Rc<Shown>>>,
    begun: Instant,
}

/// A view of WebKit with a process of its own, for one thing that the application gives and
/// where that leads.
struct Shown {
    from: Rc<FromView>,
    web: Retained<Web>,
    contents: Retained<WKUserContentController>,
    world: Retained<WKContentWorld>,
    delegate: Retained<Delegate>,
    /// It was told to load something.
    is_begun: Cell<bool>,
    /// Another page that is on its way.
    going: RefCell<Option<Retained<WKNavigation>>>,
    /// Those that have a permission and have neither come nor failed, the newest at the end.
    /// `None` is one of which WebKit does not say for certain which it is, so that it may
    /// always still come. While there is one, the view stays hidden, until the clock ends that.
    permitted: RefCell<Vec<Option<Retained<WKNavigation>>>>,
    /// In which the user chooses a file for the page.
    panel: RefCell<Option<Retained<NSOpenPanel>>>,
}

impl View {
    pub fn new() -> Result<View, Error> {
        let Some(main) = MainThreadMarker::new() else {
            return Err(Error::State(
                "macOS shows views on the main thread only".into(),
            ));
        };
        let bounds = NSRect::new(NSPoint::ZERO, SIZE);
        // SAFETY: the initializer of `NSView`, and all of it is on the main thread.
        let (frame, store) = unsafe {
            let frame = Frame::alloc(main).set_ivars(Cell::default());
            let frame: Retained<Frame> = msg_send![super(frame), initWithFrame: bounds];
            // Nothing is written, and no other view of the program knows anything of this one.
            (frame, WKWebsiteDataStore::nonPersistentDataStore(main))
        };
        Ok(View {
            main,
            frame,
            store,
            page: OnceCell::new(),
            shown: RefCell::default(),
            begun: Instant::now(),
        })
    }

    pub fn connect(&self, page: &Weak<Page>) {
        let _ = self.page.set(page.clone());
        self.begin();
    }

    /// Takes away what is there, whatever it is doing, and shows this in a new view, which
    /// has this number.
    pub fn show(&self, number: u64, what: Show<'_>) {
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
            Show::Address(address) => shown.load(address),
            // SAFETY: on the main thread, with values of the types that WebKit wants.
            Show::Html(html, address, scripts) => unsafe {
                let of_page = WKContentWorld::pageWorld(self.main);
                shown.add_script(self.main, &scripts.bridge, &shown.world, true);
                shown.add_script(self.main, &scripts.page, &of_page, true);
                let url = NSURL::URLWithString(&NSString::from_str(address));
                let html = NSString::from_str(html);
                shown.web.loadHTMLString_baseURL(&html, url.as_deref());
            },
        }
    }

    /// A new view of WebKit in place of the one before.
    fn begin(&self) -> Rc<Shown> {
        self.hide();
        let before = self.shown.take();
        if let Some(before) = before {
            before.end();
        }
        let page = self.page.get().cloned().unwrap_or_default();
        let shown = Rc::new(Shown::new(self, &page));
        // Nobody sees it before `reveal`.
        shown.web.setHidden(true);
        self.frame.addSubview(&shown.web);
        self.shown.replace(Some(Rc::clone(&shown)));
        shown
    }

    pub fn widget(&self) -> Widget {
        Retained::into_super(self.frame.clone())
    }

    pub fn address(&self) -> *mut c_void {
        Retained::as_ptr(&self.frame).cast_mut().cast()
    }

    /// The other addresses of the view that is shown.
    pub fn history(&self) -> History {
        let shown = self.shown.borrow().clone();
        let Some((_, shown)) = shown.and_then(|shown| current(&shown.from)) else {
            return History::default();
        };
        // SAFETY: on the main thread, as all of WebKit.
        unsafe {
            let list = shown.web.backForwardList();
            let address = |item: Retained<_>| text_of(&WKBackForwardListItem::URL(&item));
            let mut back: Vec<_> = list.backList().iter().map(address).collect();
            back.reverse();
            let forward = list.forwardList().iter().map(address).collect();
            History { back, forward }
        }
    }

    /// Runs a script next to `bridge.js` in the page, not in a frame.
    pub fn run(&self, script: &str) {
        let Some(shown) = self.shown.borrow().clone() else {
            return;
        };
        let (web, world) = (&shown.web, &shown.world);
        let script = NSString::from_str(script);
        // SAFETY: on the main thread, and nobody waits for a result.
        unsafe {
            web.evaluateJavaScript_inFrame_inContentWorld_completionHandler(
                &script, None, world, None,
            );
        }
    }

    /// Asks the page something in the same world: a function of JavaScript, whose result only
    /// this gets.
    pub fn ask(&self, script: &str, then: Then) {
        let Some(shown) = self.shown.borrow().clone() else {
            return;
        };
        let (from, then) = (Rc::clone(&shown.from), Cell::new(Some(then)));
        let done = RcBlock::new(move |answer: *mut AnyObject, _: *mut NSError| {
            // SAFETY: an object that is there as long as the block runs, or null.
            let answer = unsafe { answer.as_ref() };
            let answer = answer.and_then(|answer| answer.downcast_ref::<NSString>());
            if let (Some(page), Some(then)) = (from.now(), then.take()) {
                then(&page, answer.map(|answer| answer.to_string()));
            }
        });
        let (web, world) = (&shown.web, &shown.world);
        // SAFETY: on the main thread, and the block has the type that WebKit wants.
        unsafe {
            web.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
                &NSString::from_str(script),
                None,
                None,
                world,
                Some(&done),
            );
        }
    }

    /// Whether the focus of the window is at this view or in it.
    fn has_focus(&self) -> bool {
        let holder = self
            .frame
            .window()
            .and_then(|window| window.firstResponder());
        let holder = holder.and_then(|holder| holder.downcast::<NSView>().ok());
        holder.is_some_and(|holder| holder.isDescendantOf(&self.frame))
    }

    /// Hides the view of WebKit at once, and takes all input from it. The process of the page
    /// gives its pictures to the window server itself, so that has to know before the next page
    /// is allowed to come, and not when this thread is through with its work.
    pub fn hide(&self) {
        let has_focus = self.has_focus();
        self.frame.ivars().set(Seen::Hidden);
        let shown = self.shown.borrow().clone();
        if let Some(shown) = shown {
            shown.close_panel();
            shown.web.setHidden(true);
            // SAFETY: the method of `CATransaction` with this name and type.
            let () = unsafe { msg_send![class!(CATransaction), flush] };
        }
        self.frame.setAlphaValue(1.0);
        // The focus stays here meanwhile.
        if let (true, Some(window)) = (has_focus, self.frame.window()) {
            window.makeFirstResponder(Some(&self.frame));
        }
    }

    /// Has the view paint, while nobody sees it, and keep away from all input.
    pub fn veil(&self) {
        if let Some(shown) = &*self.shown.borrow() {
            self.frame.ivars().set(Seen::Veiled);
            self.frame.setAlphaValue(0.0);
            shown.web.setHidden(false);
        }
    }

    /// Shows the view. Only `Page::reveal` calls this.
    pub fn reveal(&self) {
        let Some(shown) = self.shown.borrow().clone() else {
            return;
        };
        let has_focus = self.has_focus();
        self.frame.ivars().set(Seen::Shown);
        self.frame.setAlphaValue(1.0);
        if let (true, Some(window)) = (has_focus, self.frame.window()) {
            window.makeFirstResponder(Some(&shown.web));
        }
    }

    /// Whether the window is drawn, and this view in it: one without a width or a height is not.
    pub fn is_drawn(&self) -> bool {
        let window = self.frame.window();
        let is_seen = |window: Retained<NSWindow>| {
            let state = window.occlusionState();
            state.contains(NSWindowOcclusionState::Visible)
        };
        let size = self.frame.frame().size;
        let has_size = size.width > 0.0 && size.height > 0.0;
        window.is_some_and(is_seen) && !self.frame.isHiddenOrHasHiddenAncestor() && has_size
    }

    /// A time that only goes on.
    pub fn now(&self) -> Duration {
        self.begun.elapsed()
    }

    pub fn later(&self, after: Duration, run: impl FnOnce() + 'static) {
        later(after, run);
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
    fn new(view: &View, page: &Weak<Page>) -> Shown {
        let main = view.main;
        let from = Rc::new(FromView::new(page));
        // SAFETY: all of it is on the main thread, with values of the types that WebKit wants.
        // The delegate is there as long as the view.
        unsafe {
            let configuration = WKWebViewConfiguration::new(main);
            configuration.setWebsiteDataStore(&view.store);
            let preferences = configuration.preferences();
            // By itself, without the user, a page asks for no window.
            preferences.setJavaScriptCanOpenWindowsAutomatically(false);
            preferences.setElementFullscreenEnabled(false);
            not_in_headers::take_devices_away(&preferences);
            let web = Web::alloc(main).set_ivars(Engine {
                from: Rc::clone(&from),
                delegate: OnceCell::new(),
            });
            let bounds = view.frame.bounds();
            let web: Retained<Web> =
                msg_send![super(web), initWithFrame: bounds, configuration: &*configuration];
            web.setAutoresizingMask(
                NSAutoresizingMaskOptions::ViewWidthSizable
                    | NSAutoresizingMaskOptions::ViewHeightSizable,
            );
            let delegate = Delegate::alloc(main).set_ivars(Rc::clone(&from));
            let delegate: Retained<Delegate> = msg_send![super(delegate), init];
            web.setNavigationDelegate(Some(ProtocolObject::from_ref(&*delegate)));
            web.setUIDelegate(Some(ProtocolObject::from_ref(&*delegate)));
            let _ = web.ivars().delegate.set(delegate.clone());
            for key in [ns_string!("title"), ns_string!("URL")] {
                let nothing = NSKeyValueObservingOptions::empty();
                web.addObserver_forKeyPath_options_context(&delegate, key, nothing, null_mut());
            }
            let contents = configuration.userContentController();
            // The page has no such function, nor has any frame inside it.
            let world = WKContentWorld::worldWithName(ns_string!("nativane"), main);
            contents.addScriptMessageHandler_contentWorld_name(
                ProtocolObject::from_ref(&*delegate),
                &world,
                ns_string!("nativane"),
            );
            let shown = Shown {
                from,
                web,
                contents,
                world,
                delegate,
                is_begun: Cell::default(),
                going: RefCell::default(),
                permitted: RefCell::default(),
                panel: RefCell::default(),
            };
            let of_page = WKContentWorld::pageWorld(main);
            shown.add_script(main, include_str!("refuse.js"), &of_page, false);
            shown
        }
    }

    /// Notes which navigation has got the permission. WebKit does not say that with the
    /// answer of the server; it is the last that has begun, if it has the same address.
    fn permit(&self, response: &WKNavigationResponse) {
        // SAFETY: on the main thread, and WebKit has just made the answer.
        let (answers, goes) = unsafe { (response.response().URL(), self.web.URL()) };
        let page = |url: Option<Retained<NSURL>>| {
            let text = url.map(|url| text_of(&url)).unwrap_or_default();
            text.split('#').next().unwrap_or_default().to_owned()
        };
        let which = self.going.borrow().clone();
        let which = which.filter(|_| page(answers) == page(goes));
        let mut permitted = self.permitted.borrow_mut();
        permitted.retain(|one| one.is_none() || *one != which);
        permitted.push(which);
    }

    /// One has come, and those before it do not come any more.
    fn has_come(&self, which: Option<&WKNavigation>) {
        let mut permitted = self.permitted.borrow_mut();
        let is_it = |one: &Option<Retained<WKNavigation>>| one.as_deref() == which;
        let last = permitted.iter().rposition(is_it);
        let last = last.or_else(|| permitted.iter().rposition(Option::is_none));
        if let Some(last) = last {
            permitted.drain(..=last);
        }
    }

    fn does_not_come(&self, which: Option<&WKNavigation>) {
        let mut permitted = self.permitted.borrow_mut();
        permitted.retain(|one| one.is_none() || one.as_deref() != which);
    }

    /// Whether a document that has a permission may still come.
    fn is_awaited(&self) -> bool {
        !self.permitted.borrow().is_empty()
    }

    /// What the user chooses there is for the page that has asked, which goes.
    fn close_panel(&self) {
        if let Some(panel) = self.panel.take() {
            // SAFETY: on the main thread. WebKit gets its answer from this.
            unsafe { panel.cancel(None) };
        }
    }

    /// Takes the page away for good. From here on nobody hears of it. WebKit still asks for
    /// it, until its process has ended, and everything is refused.
    fn end(&self) {
        self.close_panel();
        self.web.removeFromSuperview();
        // SAFETY: on the main thread, and what `new` has given.
        unsafe {
            for key in [ns_string!("title"), ns_string!("URL")] {
                self.web.removeObserver_forKeyPath(&self.delegate, key);
            }
            self.web.stopLoading();
            self.contents.removeAllUserScripts();
            self.contents
                .removeAllScriptMessageHandlersFromContentWorld(&self.world);
        }
    }

    fn load(&self, address: &str) {
        let Some(url) = NSURL::URLWithString(&NSString::from_str(address)) else {
            // It does not even begin, so the page hears of it here.
            let from = Rc::clone(&self.from);
            return later(Duration::ZERO, move || {
                if let Some(page) = from.now() {
                    page.failed("This is no address of a page");
                }
            });
        };
        // SAFETY: on the main thread, as all of WebKit.
        unsafe { self.web.loadRequest(&NSURLRequest::requestWithURL(&url)) };
    }

    /// Has a script run at the beginning of every page, and of every frame unless it is only
    /// for the page itself.
    fn add_script(
        &self,
        main: MainThreadMarker,
        source: &str,
        world: &WKContentWorld,
        is_for_page: bool,
    ) {
        // SAFETY: on the main thread, with values of the types that WebKit wants.
        unsafe {
            let script = WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
                WKUserScript::alloc(main),
                &NSString::from_str(source),
                WKUserScriptInjectionTime::AtDocumentStart,
                is_for_page,
                world,
            );
            self.contents.addUserScript(&script);
        }
    }
}
