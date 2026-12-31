//! The engine on macOS: WKWebView. Each thing that the application gives gets one of its own,
//! see `page.rs`. The one before leaves the window, its process is killed, and nobody holds it
//! any more. All that is `unsafe` in it calls methods of AppKit and
//! WebKit, as in the backend for AppKit.
#![allow(unsafe_code)]

use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::c_void;
use std::ptr::null_mut;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSEvent, NSEventModifierFlags, NSMenu, NSModalResponseOK,
    NSOpenPanel, NSView,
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
use crate::page::{FromView, History, Now, Page, Place, Show, WHERE, Way};

pub type Widget = Retained<NSView>;

/// What a browser gives an `<iframe>`.
const SIZE: NSSize = NSSize::new(300.0, 150.0);
/// The number that WebKit gives a load that was refused or has become a download, and that
/// its headers do not name.
const INTERRUPTED: isize = 102;
/// All that is not in the headers of WebKit, and nothing else of this file is.
mod not_in_headers {
    use objc2::{msg_send, sel};
    use objc2_foundation::{NSNumber, NSObjectProtocol, NSString};
    use objc2_web_kit::{WKNavigationActionPolicy, WKPreferences, WKWebView};

    /// Lets the view go to an address, and only the view: with `Allow`, WebKit gives a link
    /// that the user follows to an installed program if one has claimed the address. It is
    /// `_WKNavigationActionPolicyAllowWithoutTryingAppLink` in the source of WebKit, there
    /// since 2015 and used by other browsers for it. Without it, this is `Allow`.
    pub const ALLOW_HERE: WKNavigationActionPolicy =
        WKNavigationActionPolicy(WKNavigationActionPolicy::Allow.0 + 2);

    /// Takes out of every page and every frame what would ask the user before the application:
    /// the camera, the microphone and the screen, and the recognition of speech. A script like
    /// `refuse.js` does not reach the empty document that a frame begins with.
    ///
    /// Each setting is asked for first. Without them `refuse.js` remains.
    pub fn take_devices_away(preferences: &WKPreferences) {
        for (setter, key) in [
            (sel!(_setMediaDevicesEnabled:), "mediaDevicesEnabled"),
            (
                sel!(_setSpeechRecognitionEnabled:),
                "speechRecognitionEnabled",
            ),
        ] {
            if preferences.respondsToSelector(setter) {
                let (off, key) = (NSNumber::new_bool(false), NSString::from_str(key));
                // SAFETY: the method of `NSObject` for a setting by its name, which is there
                // as its setter is, and is a truth value.
                let () = unsafe { msg_send![preferences, setValue: &*off, forKey: &*key] };
            }
        }
    }

    /// Kills the process of a page, whatever it is doing. WebKit closes a page that nobody
    /// holds, but a script that never lets go of its process, with requests that wait for
    /// their answer, goes on unseen for more than half a minute.
    pub fn kill(web: &WKWebView) {
        if web.respondsToSelector(sel!(_killWebContentProcessAndResetState)) {
            // SAFETY: the method is there. It takes and returns nothing.
            let () = unsafe { msg_send![web, _killWebContentProcessAndResetState] };
        }
    }
}

define_class!(
    /// The view around that of WebKit, which has no size of its own.
    // SAFETY: `NSView` has no requirements for what overrides these, and there is no `Drop`.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[name = "NativaneBrowser"]
    struct Frame;

    impl Frame {
        #[unsafe(method(intrinsicContentSize))]
        fn intrinsic_content_size(&self) -> NSSize {
            SIZE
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

define_class!(
    /// That of WebKit, which tells when the user does something.
    // SAFETY: `WKWebView` may have subclasses, all methods go on to it, and there is no `Drop`.
    #[unsafe(super = WKWebView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Rc<FromView>]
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

        /// The user drops something into the page.
        #[unsafe(method(performDragOperation:))]
        fn perform_drag(&self, drag: &AnyObject) -> bool {
            self.used();
            // SAFETY: as above, of `NSDraggingDestination`.
            unsafe { msg_send![super(self), performDragOperation: drag] }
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
    fn used(&self) {
        if let Some(page) = self.ivars().now() {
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
                None => (false, Then::Nothing),
            };
            answer.call((match may {
                true => not_in_headers::ALLOW_HERE,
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
                Some((page, shown)) => takes(page, shown, response),
                None => (false, Then::Nothing),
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
                shown.answered.take();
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
        fn committed(&self, web: &WKWebView, _: Option<&WKNavigation>) {
            if let Some((page, shown)) = self.current() {
                shown.going.take();
                // The address of the view may be the next one to which the page wants.
                let answered = shown.answered.take();
                page.arrived(&answered.unwrap_or_else(|| address_of(web)));
            }
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn finished(&self, _: &WKWebView, _: Option<&WKNavigation>) {
            if let Some(page) = self.ivars().now() {
                page.finished();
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
                failed(&page, error);
            }
        }

        #[unsafe(method(webView:didFailNavigation:withError:))]
        fn cut_off(&self, _: &WKWebView, _: Option<&WKNavigation>, error: &NSError) {
            if let Some(page) = self.ivars().now() {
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

        /// The camera and the microphone. Else macOS would ask the user.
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
            let (Some((_, shown)), Some(window)) = (self.current(), web.window()) else {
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
enum Then {
    Nothing,
    Refused(String),
    File(String),
    Empty,
}

impl Then {
    fn tell(self, page: Option<&Now>) {
        match (self, page) {
            (Then::Refused(address), Some(page)) => page.refused(&address),
            (Then::File(address), Some(page)) => page.is_file(&address),
            (Then::Empty, Some(page)) => page.is_nothing(),
            _ => {}
        }
    }
}

fn text_of(url: &NSURL) -> String {
    url.absoluteString()
        .map(|text| text.to_string())
        .unwrap_or_default()
}

fn address_of(web: &WKWebView) -> String {
    // SAFETY: on the main thread, as all of WebKit.
    unsafe { web.URL() }
        .map(|url| text_of(&url))
        .unwrap_or_default()
}

/// Where an action goes.
fn wanted(action: &WKNavigationAction) -> String {
    // SAFETY: WebKit has just made it.
    let url = unsafe { action.request() }.URL();
    url.map(|url| text_of(&url)).unwrap_or_default()
}

/// Whether an answer is shown, and what is told then.
fn takes(page: &Now, shown: &Shown, asked: &WKNavigationResponse) -> (bool, Then) {
    // SAFETY: WebKit has just made it.
    let (is_page, response, is_known) = unsafe {
        (
            asked.isForMainFrame(),
            asked.response(),
            asked.canShowMIMEType(),
        )
    };
    let address = response.URL().map(|url| text_of(&url)).unwrap_or_default();
    let place = if is_page { Place::Page } else { Place::Frame };
    if !page.allows(&address, Way::History, place) {
        let then = if is_page {
            Then::Refused(address)
        } else {
            Then::Nothing
        };
        return (false, then);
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
        true if is_empty => (false, Then::Empty),
        true if is_attached || !is_known => (false, Then::File(address)),
        true => {
            shown.answered.replace(Some(address));
            (true, Then::Nothing)
        }
        _ => (!is_attached && is_known, Then::Nothing),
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
fn goes(page: &Now, action: &WKNavigationAction) -> (bool, Then) {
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
        return (false, Then::File(address));
    }
    let place = match target {
        // To `create`, which opens none.
        None => return (true, Then::Nothing),
        Some(true) => Place::Page,
        Some(false) => Place::Frame,
    };
    let way = match kind {
        WKNavigationType::BackForward => Way::History,
        WKNavigationType::Reload => Way::Again,
        _ => Way::New,
    };
    let may = page.allows(&address, way, place);
    let then = match may || place == Place::Frame {
        true => Then::Nothing,
        false => Then::Refused(address),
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
    /// The address of the answer that is about to be shown.
    answered: RefCell<Option<String>>,
    /// Another page that is on its way.
    going: RefCell<Option<Retained<WKNavigation>>>,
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
            let frame = Frame::alloc(main).set_ivars(());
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
        let before = self.shown.take();
        let window = self.frame.window();
        let focus = window.as_ref().and_then(|window| window.firstResponder());
        let focus = focus.and_then(|focus| focus.downcast::<NSView>().ok());
        let has_focus = focus.is_some_and(|focus| focus.isDescendantOf(&self.frame));
        if let Some(before) = before {
            before.end();
        }
        let page = self.page.get().cloned().unwrap_or_default();
        let shown = Rc::new(Shown::new(self, &page));
        self.frame.addSubview(&shown.web);
        self.shown.replace(Some(Rc::clone(&shown)));
        if let Some(window) = window
            && has_focus
        {
            window.makeFirstResponder(Some(&shown.web));
        }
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
        // The view holds neither of its delegates, but this one is there as long as it is, and
        // `end` takes all of it back.
        unsafe {
            let configuration = WKWebViewConfiguration::new(main);
            configuration.setWebsiteDataStore(&view.store);
            let preferences = configuration.preferences();
            // By itself, without the user, a page asks for no window.
            preferences.setJavaScriptCanOpenWindowsAutomatically(false);
            preferences.setElementFullscreenEnabled(false);
            not_in_headers::take_devices_away(&preferences);
            let web = Web::alloc(main).set_ivars(Rc::clone(&from));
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
                answered: RefCell::default(),
                going: RefCell::default(),
                panel: RefCell::default(),
            };
            let of_page = WKContentWorld::pageWorld(main);
            shown.add_script(main, include_str!("refuse.js"), &of_page, false);
            shown.add_script(main, WHERE, &shown.world, true);
            shown
        }
    }

    /// Takes the page away for good. From here on nobody hears of it, and nothing of it is
    /// asked.
    fn end(&self) {
        if let Some(panel) = self.panel.take() {
            // SAFETY: on the main thread. WebKit gets its answer from this.
            unsafe { panel.cancel(None) };
        }
        self.web.removeFromSuperview();
        // SAFETY: on the main thread, and what `new` has given.
        unsafe {
            for key in [ns_string!("title"), ns_string!("URL")] {
                self.web.removeObserver_forKeyPath(&self.delegate, key);
            }
            self.web.setNavigationDelegate(None);
            self.web.setUIDelegate(None);
            self.web.stopLoading();
            self.contents.removeAllUserScripts();
            self.contents
                .removeAllScriptMessageHandlersFromContentWorld(&self.world);
        }
        if self.is_begun.get() {
            not_in_headers::kill(&self.web);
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
