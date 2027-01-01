//! A stand-in for the engine, without a screen: it remembers where it was told to go, and
//! goes there when a test says so. A test does what a user or a page would do.

use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::c_void;
use std::rc::{Rc, Weak};
use std::time::Duration;

use crate::library::Error;
use crate::page::{FromView, History, Now, Page, Place, Show, Then, Way};

/// It has no widget.
pub type Widget = ();

/// The engine of an instance.
pub struct View(Rc<Engine>);

/// When it is due, and how many there were before it.
type Later = (Duration, u64, Box<dyn FnOnce()>);

/// What the user sees of a view.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Seen {
    /// Nothing, and the page does not paint.
    #[default]
    Hidden,
    /// Nothing, but the page paints.
    Veiled,
    /// The page.
    Shown,
}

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
    later: RefCell<Vec<Later>>,
    count: Cell<u64>,
    time: Cell<Duration>,
    /// The window is not drawn.
    is_covered: Cell<bool>,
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
    /// What the page was asked and has not answered: where it is, and to paint.
    asked: RefCell<Vec<(bool, Then)>>,
    seen: Cell<Seen>,
    /// For which the last permission was given, until something comes.
    permitted: RefCell<Option<String>>,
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
        self.0.got.borrow_mut().push(script.into());
    }

    /// The document that is there gets the question, however late it answers.
    pub(crate) fn ask(&self, script: &str, then: Then) {
        let is_paint = script.contains("requestAnimationFrame");
        self.0.view().asked.borrow_mut().push((is_paint, then));
    }

    pub(crate) fn hide(&self) {
        self.0.view().seen.set(Seen::Hidden);
    }

    pub(crate) fn veil(&self) {
        self.0.view().seen.set(Seen::Veiled);
    }

    pub(crate) fn reveal(&self) {
        self.0.view().seen.set(Seen::Shown);
    }

    pub(crate) fn is_drawn(&self) -> bool {
        !self.0.is_covered.get()
    }

    pub(crate) fn now(&self) -> Duration {
        self.0.time.get()
    }

    pub(crate) fn later(&self, after: Duration, run: impl FnOnce() + 'static) {
        let count = self.0.count.replace(self.0.count.get() + 1);
        let due = self.0.time.get() + after;
        self.0.later.borrow_mut().push((due, count, Box::new(run)));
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

    /// The server answers for the page itself. Whether the engine may show what comes.
    pub fn permit(&self, address: &str) -> bool {
        let may = self.from.now().is_some_and(|page| page.permits(address));
        self.permitted.replace(may.then(|| address.into()));
        may
    }

    /// What may come next.
    pub fn permitted(&self) -> Option<String> {
        self.permitted.borrow().clone()
    }

    /// The HTML is there that it was told to load.
    pub fn commit_html(&self) {
        if let Some(html) = self.coming() {
            self.commit_as(&html, true);
        }
    }

    /// Another document is there, whether that was permitted or not. It has answered nothing
    /// yet, and the one before never will.
    pub fn commit(&self, address: &str) {
        self.commit_as(address, false);
    }

    fn commit_as(&self, address: &str, is_html: bool) {
        self.coming.take();
        self.permitted.take();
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
        for (_, then) in self.asked.take() {
            self.tell(|page| then(page, None));
        }
        self.tell(Now::arrived);
    }

    /// The page answers the oldest question, to which it cannot say but where it is. The
    /// answer is whether there was one.
    pub fn answer(&self) -> bool {
        self.answer_with(Some(self.address()))
    }

    /// The same with another answer, as if it could lie.
    pub fn answer_with(&self, here: Option<String>) -> bool {
        let first = match self.asked.borrow_mut() {
            asked if asked.is_empty() => None,
            mut asked => Some(asked.remove(0)),
        };
        let is_asked = first.is_some();
        if let Some((_, then)) = first {
            self.tell(|page| then(page, here));
        }
        is_asked
    }

    /// The same, if the question is not to paint.
    pub fn says_where(&self) -> bool {
        let is_where = self
            .asked
            .borrow()
            .first()
            .is_some_and(|(is_paint, _)| !is_paint);
        is_where && self.answer()
    }

    /// Whether it has a question to answer.
    pub fn is_asked(&self) -> bool {
        !self.asked.borrow().is_empty()
    }

    /// What the user sees of it.
    pub fn seen(&self) -> Seen {
        self.seen.get()
    }

    /// The page gives itself another address, without another document.
    pub fn push(&self, address: &str) {
        self.now.borrow_mut().0 = address.into();
        self.tell(Now::changed);
    }

    /// The engine has another address for a moment, to which the page only wants.
    pub fn wants(&self) {
        self.tell(Now::changed);
    }

    /// Where the engine wanted to go is not reached.
    pub fn fail(&self, why: &str) {
        self.coming.take();
        self.permitted.take();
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
        self.permitted.take();
        self.tell(|page| {
            page.stays();
            page.stopped();
        });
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

    /// So much time passes, and all is done that is due in it.
    pub fn pass(&self, time: Duration) {
        let end = self.time.get() + time;
        let known = self.count.get();
        loop {
            let next = {
                let mut all = self.later.borrow_mut();
                // What only now waits for the end comes with the next turn.
                let due = |(due, count, _): &Later| *due < end || *due == end && *count < known;
                let first = all.iter().enumerate().filter(|(_, one)| due(one));
                let first = first.min_by_key(|(_, one)| (one.0, one.1));
                let first = first.map(|(place, _)| place);
                first.map(|place| all.remove(place))
            };
            let Some((due, _, run)) = next else {
                break;
            };
            self.time.set(due.max(self.time.get()));
            run();
        }
        self.time.set(end);
    }

    /// The window is not drawn from now on, or it is.
    pub fn cover(&self, is_covered: bool) {
        self.is_covered.set(is_covered);
    }

    /// The application has handled all that it was told, as long as it is there.
    pub fn handle(&self) {
        if let Some(page) = self.page.get().and_then(Weak::upgrade) {
            page.address_heard();
        }
    }

    /// An honest page and a quick application: all that is asked and told is done, but for what
    /// waits for the pause between two addresses.
    pub fn settle(&self) {
        for _ in 0..3 {
            self.idle();
            self.view().answer();
            self.idle();
            self.handle();
        }
    }

    /// What it was told to load is there. HTML of the application gets its script.
    pub fn arrive(&self) {
        let view = self.view();
        let coming = view.coming.borrow().clone();
        let Some((address, html)) = coming else {
            return;
        };
        match html {
            Some(html) => {
                view.commit_as(&address, true);
                if !html.is_empty() {
                    self.begins(&address);
                }
            }
            None => {
                let address = written(&address);
                assert!(view.permit(&address));
                view.commit(&address);
            }
        }
        self.settle();
    }

    /// Another address than the one that was asked for, and the server has led there.
    pub fn lead_to(&self, address: &str) {
        self.view().redirect();
        self.arrive_at(address);
    }

    /// Another address than the one that was asked for. The engine does not say why.
    pub fn arrive_at(&self, address: &str) {
        self.come(address);
        self.settle();
    }

    fn come(&self, address: &str) {
        let view = self.view();
        view.begin();
        assert!(view.permit(address));
        view.commit(address);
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
        self.settle();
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

    /// The user or the page goes back or forward to another page in the list of the engine,
    /// which that may not do itself.
    pub fn steps(&self, address: &str) {
        self.view().tell(|page| {
            assert!(!page.allows(address, Way::History, Place::Page));
            page.steps(address);
        });
        self.idle();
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

    /// The script of the library in the HTML with this address says that it is there.
    pub fn begins(&self, html: &str) {
        self.tell(html, None);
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
