//! The engine on macOS: WKWebView. All that is `unsafe` in it calls methods of AppKit and
//! WebKit, as in the backend for AppKit.
#![allow(unsafe_code)]

use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::c_void;
use std::ptr::null_mut;
use std::rc::{Rc, Weak};

use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSEvent, NSEventModifierFlags, NSMenu, NSModalResponseOK,
    NSOpenPanel, NSView,
};
use objc2_foundation::{
    NSArray, NSDictionary, NSError, NSHTTPURLResponse, NSKeyValueChangeKey,
    NSKeyValueObservingOptions, NSObject, NSObjectNSKeyValueObserverRegistration, NSObjectProtocol,
    NSPoint, NSRect, NSRunLoop, NSRunLoopCommonModes, NSSize, NSString, NSURL, NSURLErrorCancelled,
    NSURLErrorDomain, NSURLRequest, ns_string,
};
use objc2_web_kit::{
    WKContentWorld, WKDownload, WKFrameInfo, WKMediaCaptureType, WKNavigation, WKNavigationAction,
    WKNavigationActionPolicy, WKNavigationDelegate, WKNavigationResponse,
    WKNavigationResponsePolicy, WKNavigationType, WKOpenPanelParameters, WKPermissionDecision,
    WKScriptMessage, WKScriptMessageHandler, WKSecurityOrigin, WKUIDelegate,
    WKUserContentController, WKUserScript, WKUserScriptInjectionTime, WKWebView,
    WKWebViewConfiguration, WKWebsiteDataStore, WKWindowFeatures,
};

use crate::library::Error;
use crate::page::{History, Page, Place, Scripts, Way};

pub type Widget = Retained<NSView>;

/// What a browser gives an `<iframe>`.
const SIZE: NSSize = NSSize::new(300.0, 150.0);
/// The world of `bridge.js`, and what it calls there. A page has neither.
const WORLD: &str = "nativane";
/// The number that WebKit gives a load that was refused or has become a download, and that
/// its headers do not name.
const INTERRUPTED: isize = 102;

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
    #[ivars = OnceCell<Weak<Page>>]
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
    fn page(&self) -> Option<Rc<Page>> {
        self.ivars().get().and_then(Weak::upgrade)
    }

    fn used(&self) {
        if let Some(page) = self.page() {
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
    #[ivars = Weak<Page>]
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
            let page = self.ivars().upgrade();
            let (may, then) = match &page {
                Some(page) => page.view.goes(page, action),
                None => (false, Then::Nothing),
            };
            answer.call((match may {
                true => WKNavigationActionPolicy::Allow,
                false => WKNavigationActionPolicy::Cancel,
            },));
            then.tell(page.as_deref());
        }

        #[unsafe(method(webView:decidePolicyForNavigationResponse:decisionHandler:))]
        fn decide_response(
            &self,
            _: &WKWebView,
            response: &WKNavigationResponse,
            answer: Answer<'_, WKNavigationResponsePolicy>,
        ) {
            let page = self.ivars().upgrade();
            let (may, then) = match &page {
                Some(page) => takes(page, response),
                None => (false, Then::Nothing),
            };
            answer.call((match may {
                true => WKNavigationResponsePolicy::Allow,
                false => WKNavigationResponsePolicy::Cancel,
            },));
            then.tell(page.as_deref());
        }

        #[unsafe(method(webView:didCommitNavigation:))]
        fn committed(&self, web: &WKWebView, which: Option<&WKNavigation>) {
            if let Some(page) = self.ivars().upgrade() {
                let address = address_of(web);
                page.view.address.replace(address.clone());
                let is_asked = page.view.asked.borrow().as_deref() == which;
                page.arrived(&address, is_asked);
            }
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn finished(&self, _: &WKWebView, _: Option<&WKNavigation>) {
            if let Some(page) = self.ivars().upgrade() {
                page.view.look_at_address(&page);
            }
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn not_reached(&self, _: &WKWebView, _: Option<&WKNavigation>, error: &NSError) {
            if let Some(page) = self.ivars().upgrade() {
                page.view.failed(&page, error);
            }
        }

        #[unsafe(method(webView:didFailNavigation:withError:))]
        fn cut_off(&self, _: &WKWebView, _: Option<&WKNavigation>, error: &NSError) {
            if let Some(page) = self.ivars().upgrade() {
                page.view.failed(&page, error);
            }
        }

        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn terminated(&self, _: &WKWebView) {
            if let Some(page) = self.ivars().upgrade() {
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
            if let Some(page) = self.ivars().upgrade() {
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
            let Some(window) = web.window() else {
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
        }
    }

    unsafe impl WKScriptMessageHandler for Delegate {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn heard(&self, _: &WKUserContentController, message: &WKScriptMessage) {
            // SAFETY: WebKit has just made it.
            let (is_page, body) =
                unsafe { (message.frameInfo().isMainFrame(), message.body()) };
            if let Some(page) = self.ivars().upgrade()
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
            let Some(page) = self.ivars().upgrade() else { return };
            if key == Some(ns_string!("title")) {
                // SAFETY: on the main thread, as all of WebKit.
                let title = unsafe { page.view.web.title() }.map(|title| title.to_string());
                page.titled(&title.unwrap_or_default());
            } else {
                page.view.look_at_address(&page);
            }
        }
    }
);

/// What is told once WebKit has its answer, as it may cause another load.
enum Then {
    Nothing,
    Refused(String),
    File(String),
    Empty(String),
}

impl Then {
    fn tell(self, page: Option<&Page>) {
        match (self, page) {
            (Then::Refused(address), Some(page)) => page.refused(&address),
            (Then::File(address), Some(page)) => page.is_file(&address),
            (Then::Empty(address), Some(page)) => page.is_nothing(&address),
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
fn takes(page: &Page, asked: &WKNavigationResponse) -> (bool, Then) {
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
    let is_empty = http.is_some_and(|http| matches!(http.statusCode(), 204 | 205));
    match is_page {
        true if is_empty => (false, Then::Empty(address)),
        true if is_attached || !is_known => (false, Then::File(address)),
        _ => (!is_attached && is_known, Then::Nothing),
    }
}

/// The engine of an instance.
pub struct View {
    main: MainThreadMarker,
    frame: Retained<Frame>,
    web: Retained<Web>,
    contents: Retained<WKUserContentController>,
    world: Retained<WKContentWorld>,
    delegate: OnceCell<Retained<Delegate>>,
    /// The address of the page that is there.
    address: RefCell<String>,
    /// What the view was told to load last.
    asked: RefCell<Option<Retained<WKNavigation>>>,
}

impl View {
    pub fn new() -> Result<View, Error> {
        let Some(main) = MainThreadMarker::new() else {
            return Err(Error::State(
                "macOS shows views on the main thread only".into(),
            ));
        };
        let bounds = NSRect::new(NSPoint::ZERO, SIZE);
        // SAFETY: all of it is on the main thread, with values of the types that WebKit wants.
        let (web, contents, world) = unsafe {
            let configuration = WKWebViewConfiguration::new(main);
            // Nothing is written, and no other view of the program knows anything of this one.
            configuration.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(main));
            let preferences = configuration.preferences();
            // By itself, without the user, a page asks for no window.
            preferences.setJavaScriptCanOpenWindowsAutomatically(false);
            preferences.setElementFullscreenEnabled(false);
            let web = Web::alloc(main).set_ivars(OnceCell::new());
            let web: Retained<Web> =
                msg_send![super(web), initWithFrame: bounds, configuration: &*configuration];
            let world = WKContentWorld::worldWithName(ns_string!("nativane"), main);
            (web, configuration.userContentController(), world)
        };
        debug_assert_eq!(WORLD, "nativane");
        // SAFETY: the initializer of `NSView`.
        let frame: Retained<Frame> =
            unsafe { msg_send![super(Frame::alloc(main).set_ivars(())), initWithFrame: bounds] };
        web.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        frame.addSubview(&web);
        Ok(View {
            main,
            frame,
            web,
            contents,
            world,
            delegate: OnceCell::new(),
            address: RefCell::default(),
            asked: RefCell::default(),
        })
    }

    pub fn connect(&self, page: &Weak<Page>) {
        let _ = self.web.ivars().set(page.clone());
        // SAFETY: the initializer of `NSObject`.
        let delegate: Retained<Delegate> = unsafe {
            msg_send![
                super(Delegate::alloc(self.main).set_ivars(page.clone())),
                init
            ]
        };
        // SAFETY: the view holds neither of its delegates, but this one is there as long as
        // it is, and `drop` takes all of it back.
        unsafe {
            self.web
                .setNavigationDelegate(Some(ProtocolObject::from_ref(&*delegate)));
            self.web
                .setUIDelegate(Some(ProtocolObject::from_ref(&*delegate)));
            // The page has no such function, nor has any frame inside it.
            self.contents.addScriptMessageHandler_contentWorld_name(
                ProtocolObject::from_ref(&*delegate),
                &self.world,
                ns_string!("nativane"),
            );
            for key in [ns_string!("title"), ns_string!("URL")] {
                self.web.addObserver_forKeyPath_options_context(
                    &delegate,
                    key,
                    NSKeyValueObservingOptions::empty(),
                    null_mut(),
                );
            }
        }
        // SAFETY: on the main thread, as all of WebKit.
        let of_page = unsafe { WKContentWorld::pageWorld(self.main) };
        self.add_script(include_str!("refuse.js"), &of_page, false);
        let _ = self.delegate.set(delegate);
    }

    /// Tells an address that the page has got without another one being loaded.
    ///
    /// While the view is on its way, it has the address to which it wants. A page could so have
    /// that of another one shown, which never comes.
    fn look_at_address(&self, page: &Page) {
        // SAFETY: on the main thread, as all of WebKit.
        let (is_loading, entry) = unsafe {
            let entry = self.web.backForwardList().currentItem();
            (self.web.isLoading(), entry.map(|item| text_of(&item.URL())))
        };
        let now = address_of(&self.web);
        let is_there = !is_loading || entry.as_ref() == Some(&now);
        if is_there && *self.address.borrow() != now {
            self.address.replace(now.clone());
            page.moved(&now);
        }
    }

    fn failed(&self, page: &Page, error: &NSError) {
        let is_of = |domain: &NSString| *error.domain() == *domain;
        // SAFETY: a constant of Foundation.
        if is_of(unsafe { NSURLErrorDomain }) && error.code() == NSURLErrorCancelled {
            return;
        }
        if is_of(ns_string!("WebKitErrorDomain")) && error.code() == INTERRUPTED {
            // What was refused was told already.
            return page.is_nothing(&self.address.borrow());
        }
        page.failed(&error.localizedDescription().to_string());
    }

    /// Whether the page, or a frame inside it, may go to an address, and what is told then.
    fn goes(&self, page: &Page, action: &WKNavigationAction) -> (bool, Then) {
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

    // --------------------------------------------- what the page asks for -----

    pub fn widget(&self) -> Widget {
        Retained::into_super(self.frame.clone())
    }

    pub fn address(&self) -> *mut c_void {
        Retained::as_ptr(&self.frame).cast_mut().cast()
    }

    pub fn load(&self, address: &str) {
        let Some(url) = NSURL::URLWithString(&NSString::from_str(address)) else {
            // It does not even begin, so the page hears of it here.
            if let Some(page) = self.web.page() {
                self.later(move || page.failed("This is no address of a page"));
            }
            return;
        };
        // SAFETY: on the main thread, as all of WebKit.
        let asked = unsafe { self.web.loadRequest(&NSURLRequest::requestWithURL(&url)) };
        self.asked.replace(asked);
    }

    /// Loads HTML under an address, with what it needs for messages.
    pub fn load_html(&self, html: &str, address: &str, scripts: Option<Scripts>) {
        // SAFETY: on the main thread, with values of the types that WebKit wants.
        unsafe {
            self.contents.removeAllUserScripts();
            let of_page = WKContentWorld::pageWorld(self.main);
            self.add_script(include_str!("refuse.js"), &of_page, false);
            if let Some(Scripts { page, bridge }) = scripts {
                self.add_script(&bridge, &self.world, true);
                self.add_script(&page, &of_page, true);
            }
            let url = NSURL::URLWithString(&NSString::from_str(address));
            let html = NSString::from_str(html);
            self.web.loadHTMLString_baseURL(&html, url.as_deref());
        }
    }

    /// Has a script run at the beginning of every page, and of every frame unless it is only
    /// for the page itself.
    fn add_script(&self, source: &str, world: &WKContentWorld, is_for_page: bool) {
        // SAFETY: on the main thread, with values of the types that WebKit wants.
        unsafe {
            let script = WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
                WKUserScript::alloc(self.main),
                &NSString::from_str(source),
                WKUserScriptInjectionTime::AtDocumentStart,
                is_for_page,
                world,
            );
            self.contents.addUserScript(&script);
        }
    }

    pub fn history(&self) -> History {
        // SAFETY: on the main thread, as all of WebKit.
        unsafe {
            let list = self.web.backForwardList();
            let mut back: Vec<_> = list.backList().iter().map(|i| text_of(&i.URL())).collect();
            back.reverse();
            History {
                back,
                now: list.currentItem().map(|item| text_of(&item.URL())),
                forward: list
                    .forwardList()
                    .iter()
                    .map(|i| text_of(&i.URL()))
                    .collect(),
            }
        }
    }

    /// Goes to a page in the history, by its place from the one that is there now.
    pub fn go(&self, by: i32) {
        // SAFETY: on the main thread, as all of WebKit.
        unsafe {
            if let Some(item) = self.web.backForwardList().itemAtIndex(by as isize) {
                self.web.goToBackForwardListItem(&item);
            }
        }
    }

    pub fn reload(&self) {
        // SAFETY: on the main thread, as all of WebKit.
        unsafe { self.web.reload() };
    }

    /// Runs a script next to `bridge.js` in the page, not in a frame.
    pub fn run(&self, script: &str) {
        let script = NSString::from_str(script);
        // SAFETY: on the main thread, and nobody waits for a result.
        unsafe {
            self.web
                .evaluateJavaScript_inFrame_inContentWorld_completionHandler(
                    &script,
                    None,
                    &self.world,
                    None,
                );
        }
    }

    pub fn later(&self, run: impl FnOnce() + 'static) {
        let run = Cell::new(Some(run));
        let block = RcBlock::new(move || {
            if let Some(run) = run.take() {
                run();
            }
        });
        // SAFETY: a constant of Foundation; the block is run on this thread, once.
        unsafe {
            let modes = NSArray::from_slice(&[NSRunLoopCommonModes]);
            NSRunLoop::mainRunLoop().performInModes_block(&modes, &block);
        }
    }
}

impl Drop for View {
    fn drop(&mut self) {
        // SAFETY: on the main thread, as `View` cannot leave it, and what `connect` has given.
        unsafe {
            self.web.stopLoading();
            if let Some(delegate) = self.delegate.get() {
                for key in [ns_string!("title"), ns_string!("URL")] {
                    self.web.removeObserver_forKeyPath(delegate, key);
                }
            }
            self.web.setNavigationDelegate(None);
            self.web.setUIDelegate(None);
            self.contents.removeAllUserScripts();
            self.contents
                .removeAllScriptMessageHandlersFromContentWorld(&self.world);
        }
        self.web.removeFromSuperview();
    }
}
