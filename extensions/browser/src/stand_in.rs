//! A stand-in for the engine, without a screen: it remembers where it was told to go, and
//! goes there when a test says so. A test does what a user or a page would do.

use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::c_void;
use std::rc::{Rc, Weak};
use std::time::Duration;

use crate::library::Error;
use crate::page::{FromView, History, Now, Page, Place, Show, WHERE, Way};

/// It has no widget.
pub type Widget = ();

/// The engine of an instance.
pub struct View(Rc<Engine>);

type Later = Box<dyn FnOnce()>;

/// What a test sees of an instance.
#[derive(Default)]
pub struct Engine {
    page: OnceCell<Weak<Page>>,
    /// All that it was told to load: addresses, and texts of HTML.
    pub loaded: RefCell<Vec<String>>,
    /// The messages that have reached the HTML of the application.
    pub got: RefCell<Vec<String>>,
    /// All views so far. The last one is shown.
    views: RefCell<Vec<Rc<OneView>>>,
    later: RefCell<Vec<(Duration, Later)>>,
    time: Cell<Duration>,
}

/// A view of the engine. An engine tells of one also when it is no longer shown.
#[derive(Default)]
pub struct OneView {
    from: FromView,
    /// What it was given and is not there yet, with the text if it is HTML.
    coming: RefCell<Option<(String, Option<String>)>>,
    /// What is shown, and the HTML that has the way for messages. Empty as long as nothing of
    /// what was given last is there.
    now: RefCell<(String, String)>,
    history: RefCell<(Vec<String>, usize)>,
    /// The page was asked where it is.
    is_asked: Cell<bool>,
    /// Where it has said last that it is.
    said: RefCell<String>,
}

thread_local! {
    static MADE: RefCell<Vec<Rc<Engine>>> = RefCell::default();
}

/// All instances of this test so far.
pub fn made() -> Vec<Rc<Engine>> {
    MADE.with_borrow(Vec::clone)
}

/// The same, which are then forgotten here.
pub fn take_made() -> Vec<Rc<Engine>> {
    MADE.take()
}

impl View {
    pub(crate) fn new() -> Result<View, Error> {
        assert!(WHERE.contains(r#"["here", location.href]"#));
        let engine = Rc::<Engine>::default();
        MADE.with_borrow_mut(|made| made.push(engine.clone()));
        Ok(View(engine))
    }

    pub(crate) fn connect(&self, page: &Weak<Page>) {
        let _ = self.0.page.set(page.clone());
        self.show(0, Show::Nothing);
        self.0.loaded.take();
    }

    pub(crate) fn widget(&self) -> Widget {}

    pub(crate) fn address(&self) -> *mut c_void {
        std::ptr::null_mut()
    }

    pub(crate) fn show(&self, number: u64, what: Show<'_>) {
        // As an engine does: the page before is gone, with its history.
        let (loaded, coming) = match what {
            Show::Nothing => (String::new(), None),
            Show::Address(address) => (address.into(), Some((address.into(), None))),
            Show::Html(html, address, scripts) => {
                let known = scripts.page.contains(address) && scripts.bridge.contains(address);
                assert!(known, "the scripts are for this HTML");
                (html.into(), Some((address.into(), Some(html.into()))))
            }
        };
        let from = FromView::new(self.0.page.get().unwrap_or(&Weak::new()));
        from.becomes(number);
        let coming = RefCell::new(coming);
        let view = OneView {
            from,
            coming,
            ..OneView::default()
        };
        // It asks whether it may go there.
        let goes = view.coming.borrow().as_ref().map(|one| one.0.clone());
        self.0.loaded.borrow_mut().push(loaded);
        self.0.views.borrow_mut().push(Rc::new(view));
        let view = self.0.view();
        if let (Some(page), Some(goes)) = (view.from.now(), goes) {
            // It writes an address in its own way.
            assert!(page.allows(&written(&goes), Way::New, Place::Page));
        }
    }

    pub(crate) fn history(&self) -> History {
        let view = self.0.view();
        if view.from.now().is_none() {
            return History::default();
        }
        let (all, at) = &*view.history.borrow();
        let (back, forward) = all.split_at((*at).min(all.len()));
        History {
            back: back.iter().rev().cloned().collect(),
            forward: forward.iter().skip(1).cloned().collect(),
        }
    }

    pub(crate) fn run(&self, script: &str) {
        if script.contains("location.href") {
            self.0.view().is_asked.set(true);
        } else {
            self.0.got.borrow_mut().push(script.into());
        }
    }

    pub(crate) fn now(&self) -> Duration {
        self.0.time.get()
    }

    pub(crate) fn later(&self, after: Duration, run: impl FnOnce() + 'static) {
        self.0.later.borrow_mut().push((after, Box::new(run)));
    }
}

/// An address as engines write it: `https://a.example` has a `/` at its end.
fn written(address: &str) -> String {
    match address.split_once("://") {
        Some((_, rest)) if !rest.contains('/') => format!("{address}/"),
        _ => address.into(),
    }
}

impl OneView {
    fn tell(&self, tell: impl FnOnce(&Now)) {
        if let Some(page) = self.from.now() {
            tell(&page);
        }
    }

    /// The engine begins to go to another page.
    pub fn begin(&self) {
        self.tell(Now::goes);
    }

    /// The server leads what is on its way on to another address.
    pub fn redirect(&self) {
        self.tell(Now::redirected);
    }

    /// A page is there. The engine `claims` where, which is wrong if another load has begun.
    pub fn commit(&self, address: &str, claims: &str) {
        self.commit_as(address, claims, false);
    }

    fn commit_as(&self, address: &str, claims: &str, is_html: bool) {
        self.coming.take();
        {
            let (all, at) = &mut *self.history.borrow_mut();
            if !is_html && all.get(*at).is_none_or(|now| now != address) {
                all.truncate(*at + 1);
                all.push(address.into());
                *at = all.len() - 1;
            }
        }
        let html = if is_html { address } else { "" };
        self.now.replace((address.into(), html.into()));
        self.is_asked.set(false);
        self.tell(|page| page.arrived(claims));
    }

    /// The page says where it is, before all else that it does.
    pub fn first_word(&self) {
        self.say(&["here", &self.address()]);
    }

    /// The page gives itself another address, without another page.
    pub fn push(&self, address: &str) {
        self.now.borrow_mut().0 = address.into();
        self.tell(Now::changed);
    }

    /// The engine has another address for a moment, to which the page only wants.
    pub fn wants(&self) {
        self.tell(Now::changed);
    }

    /// The page answers, if it was asked where it is.
    pub fn answer(&self) {
        if self.is_asked.take() && !self.address().is_empty() {
            self.say(&["moved", &self.address()]);
        }
    }

    /// A message of a script of the library.
    pub fn say(&self, parts: &[&str]) {
        if let ["here" | "moved", here] = parts {
            self.said.replace((*here).into());
        }
        self.tell(|page| page.heard(&serde_json::json!(parts).to_string()));
    }

    /// Where the engine wanted to go is not reached.
    pub fn fail(&self, why: &str) {
        self.coming.take();
        self.tell(|page| {
            page.stays();
            page.failed(why);
        });
    }

    /// The page wants to go where it may not.
    pub fn refuse(&self, address: &str) {
        self.tell(|page| page.refused(address));
    }

    /// Somebody stops what is on its way.
    pub fn stop(&self) {
        self.coming.take();
        self.tell(|page| {
            page.stays();
            page.stopped();
        });
    }

    /// All of the page is there.
    pub fn finish(&self) {
        self.tell(Now::finished);
    }

    /// The process of the page ends.
    pub fn crash(&self) {
        self.tell(Now::crashed);
    }

    /// The page has another title.
    pub fn title(&self, title: &str) {
        self.tell(|page| page.titled(title));
    }

    /// The user wants an address in a new window.
    pub fn window(&self, address: &str) {
        self.tell(|page| page.wants_window(address));
    }

    /// The address of the page that is shown, also that of HTML.
    pub fn address(&self) -> String {
        self.now.borrow().0.clone()
    }

    /// Where the page has said last that it is.
    pub fn said(&self) -> String {
        self.said.borrow().clone()
    }

    /// Whether there is a page, which can do something.
    pub fn has_page(&self) -> bool {
        !self.now.borrow().0.is_empty()
    }

    /// What it was told to load and is on its way.
    pub fn coming(&self) -> Option<String> {
        self.coming.borrow().as_ref().map(|one| one.0.clone())
    }
}

impl Engine {
    /// The view that is shown.
    pub fn view(&self) -> Rc<OneView> {
        self.views.borrow().last().cloned().unwrap_or_default()
    }

    /// All views so far.
    pub fn views(&self) -> Vec<Rc<OneView>> {
        self.views.borrow().clone()
    }

    /// How much time has passed.
    pub fn time(&self) -> Duration {
        self.time.get()
    }

    fn page(&self) -> Now {
        // Only a test comes here.
        #[allow(clippy::expect_used)]
        self.view().from.now().expect("the instance is there")
    }

    /// Whether the instance has ended.
    pub fn is_freed(&self) -> bool {
        self.page.get().is_none_or(|page| page.strong_count() == 0)
    }

    /// The loop comes back to the library, and no time has passed.
    pub fn idle(&self) {
        self.pass(Duration::ZERO);
    }

    /// So much time passes, and all is done that waits for less.
    pub fn pass(&self, time: Duration) {
        self.time.set(self.time.get() + time);
        let (due, rest) = self.later.take().into_iter().partition(|one| one.0 <= time);
        self.later.replace(rest);
        let due: Vec<(Duration, Later)> = due;
        for (_, run) in due {
            run();
        }
    }

    /// What it was told to load is there. HTML of the application gets its script.
    pub fn arrive(&self) {
        let view = self.view();
        let Some((address, html)) = view.coming.take() else {
            return;
        };
        let address = if html.is_some() {
            address
        } else {
            written(&address)
        };
        view.commit_as(&address, &address, html.is_some());
        view.first_word();
        if html.is_some_and(|html| !html.is_empty()) {
            self.tell(&address, None);
        }
        view.finish();
        self.idle();
    }

    /// Another address than the one that was asked for, and the server has led there.
    pub fn lead_to(&self, address: &str) {
        self.view().redirect();
        self.arrive_at(address);
    }

    /// Another address than the one that was asked for. The engine does not say why.
    pub fn arrive_at(&self, address: &str) {
        self.come(address);
        self.idle();
    }

    fn come(&self, address: &str) {
        let view = self.view();
        view.begin();
        view.commit(address, address);
        view.first_word();
        view.finish();
    }

    /// The page goes to an address by itself. The answer is whether it may.
    pub fn go(&self, address: &str) -> bool {
        assert!(self.has_page(), "a page that is not there does nothing");
        let may = self.page().allows(address, Way::New, Place::Page);
        if may {
            self.come(address);
        } else {
            self.view().refuse(address);
        }
        self.idle();
        may
    }

    /// Whether there is a page, which can do something.
    pub fn has_page(&self) -> bool {
        self.view().has_page()
    }

    /// The page gives itself another address, without another page.
    pub fn push(&self, address: &str) {
        let view = self.view();
        view.push(address);
        view.answer();
        self.idle();
    }

    /// The user follows a link to an address.
    pub fn follow(&self, address: &str) -> bool {
        self.page().used();
        self.go(address)
    }

    /// A frame inside the page goes to an address.
    pub fn frame(&self, address: &str) -> bool {
        self.page().allows(address, Way::New, Place::Frame)
    }

    /// The page goes back in the history of the engine.
    pub fn go_back_to(&self, address: &str) -> bool {
        let may = self.page().allows(address, Way::History, Place::Page);
        if may {
            self.come(address);
            self.idle();
        }
        may
    }

    /// The page asks for itself once more.
    pub fn again(&self) -> bool {
        self.again_at("")
    }

    /// The same at a place in it.
    pub fn again_at(&self, place: &str) -> bool {
        let address = self.address() + place;
        self.page().allows(&address, Way::Again, Place::Page)
    }

    /// What was asked for cannot be loaded.
    pub fn fail(&self, why: &str) {
        self.view().fail(why);
        self.idle();
    }

    /// What was asked for is a file.
    pub fn is_file(&self, address: &str) {
        self.view().coming.take();
        self.page().is_file(address);
        self.idle();
    }

    /// The answer has no page in it.
    pub fn is_nothing(&self) {
        self.view().coming.take();
        self.page().is_nothing();
        self.idle();
    }

    /// Somebody stops what is on its way.
    pub fn stop(&self) {
        self.view().stop();
        self.idle();
    }

    /// The process of the page ends.
    pub fn crash(&self) {
        self.view().crash();
        self.idle();
    }

    /// The page has another title.
    pub fn title(&self, title: &str) {
        self.view().title(title);
        self.idle();
    }

    /// The user wants an address in a new window.
    pub fn window(&self, address: &str) {
        self.view().window(address);
        self.idle();
    }

    /// The HTML that was shown last sends a message, also if it is shown no more.
    pub fn say(&self, text: &str) {
        let html = self.view().now.borrow().1.clone();
        self.say_as(&html, text);
    }

    /// The same, as if the page had this address for HTML.
    pub fn say_as(&self, html: &str, text: &str) {
        self.tell(html, Some(text));
        self.idle();
    }

    /// The address of the page that is shown, also that of HTML.
    pub fn address(&self) -> String {
        self.view().address()
    }

    fn tell(&self, html: &str, text: Option<&str>) {
        let message = serde_json::json!(["html", html, text]).to_string();
        self.view().tell(|page| page.heard(&message));
    }

    /// The texts that the HTML has got since the last time.
    pub fn texts(&self) -> Vec<String> {
        let scripts = self.got.take();
        let text = |script: String| {
            let text = script.split_once("\", ").map(|(_, text)| text.to_owned());
            let text = text.and_then(|text| Some(text.strip_suffix(')')?.to_owned()));
            text.and_then(|text| serde_json::from_str(&text).ok())
        };
        scripts.into_iter().filter_map(text).collect()
    }
}
