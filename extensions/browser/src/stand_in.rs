//! A stand-in for the engine, without a screen: it remembers where it was told to go, and
//! goes there when a test says so. A test does what a user or a page would do.

use std::cell::{OnceCell, RefCell};
use std::ffi::c_void;
use std::rc::{Rc, Weak};
use std::time::Duration;

use crate::library::Error;
use crate::page::{History, Page, Place, Show, Way};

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
    /// What it was given and is not there yet, with the text if it is HTML.
    coming: RefCell<Option<(String, Option<String>)>>,
    /// What is shown, and the HTML that has the way for messages. Empty as long as nothing of
    /// what was given last is there.
    now: RefCell<(String, String)>,
    history: RefCell<(Vec<String>, usize)>,
    later: RefCell<Vec<(Duration, Later)>>,
}

thread_local! {
    static MADE: RefCell<Vec<Rc<Engine>>> = RefCell::default();
}

/// All instances of this test so far.
pub fn made() -> Vec<Rc<Engine>> {
    MADE.with_borrow(Vec::clone)
}

impl View {
    pub(crate) fn new() -> Result<View, Error> {
        let engine = Rc::<Engine>::default();
        MADE.with_borrow_mut(|made| made.push(engine.clone()));
        Ok(View(engine))
    }

    pub(crate) fn connect(&self, page: &Weak<Page>) {
        let _ = self.0.page.set(page.clone());
    }

    pub(crate) fn widget(&self) -> Widget {}

    pub(crate) fn address(&self) -> *mut c_void {
        std::ptr::null_mut()
    }

    pub(crate) fn show(&self, what: Show<'_>) {
        // As an engine does: the page before is gone, with its history.
        self.0.now.take();
        self.0.history.take();
        let (loaded, coming) = match what {
            Show::Nothing => (String::new(), None),
            Show::Address(address) => (address.into(), Some((address.into(), None))),
            Show::Html(html, address, scripts) => {
                let known = scripts.page.contains(address) && scripts.bridge.contains(address);
                assert!(known, "the scripts are for this HTML");
                (html.into(), Some((address.into(), Some(html.into()))))
            }
        };
        self.0.loaded.borrow_mut().push(loaded);
        self.0.coming.replace(coming);
    }

    pub(crate) fn history(&self) -> History {
        let (all, at) = &*self.0.history.borrow();
        let (back, forward) = all.split_at((*at).min(all.len()));
        History {
            back: back.iter().rev().cloned().collect(),
            forward: forward.iter().skip(1).cloned().collect(),
        }
    }

    pub(crate) fn run(&self, script: &str) {
        self.0.got.borrow_mut().push(script.into());
    }

    pub(crate) fn later(&self, after: Duration, run: impl FnOnce() + 'static) {
        self.0.later.borrow_mut().push((after, Box::new(run)));
    }
}

impl Engine {
    fn page(&self) -> Rc<Page> {
        let page = self.page.get().and_then(Weak::upgrade);
        // Only a test comes here.
        #[allow(clippy::expect_used)]
        page.expect("the instance is there")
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
        let (due, rest) = self.later.take().into_iter().partition(|one| one.0 <= time);
        self.later.replace(rest);
        let due: Vec<(Duration, Later)> = due;
        for (_, run) in due {
            run();
        }
    }

    /// What it was told to load is there. HTML of the application gets its script.
    pub fn arrive(&self) {
        let Some((address, html)) = self.coming.take() else {
            return;
        };
        self.come(&address, html.is_some());
        if html.is_some_and(|html| !html.is_empty()) {
            self.tell(&address, None);
        }
        self.idle();
    }

    /// Another address than the one that was asked for, as that leads there.
    pub fn arrive_at(&self, address: &str) {
        self.coming.take();
        self.come(address, false);
        self.idle();
    }

    fn come(&self, address: &str, is_html: bool) {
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
        self.page().arrived(address);
    }

    /// The page goes to an address by itself. The answer is whether it may.
    pub fn go(&self, address: &str) -> bool {
        assert!(self.has_page(), "a page that is not there does nothing");
        let may = self.page().allows(address, Way::New, Place::Page);
        if may {
            self.come(address, false);
        } else {
            self.page().refused(address);
        }
        self.idle();
        may
    }

    /// Whether there is a page, which can do something.
    pub fn has_page(&self) -> bool {
        !self.now.borrow().0.is_empty()
    }

    /// The page gives itself another address, without another page.
    pub fn push(&self, address: &str) {
        self.page().moved(address);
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
            self.come(address, false);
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
        self.coming.take();
        self.page().failed(why);
        self.idle();
    }

    /// What was asked for is a file.
    pub fn is_file(&self, address: &str) {
        self.coming.take();
        self.page().is_file(address);
        self.idle();
    }

    /// The answer has no page in it.
    pub fn is_nothing(&self) {
        self.coming.take();
        self.page().is_nothing();
        self.idle();
    }

    /// Somebody stops what is on its way.
    pub fn stop(&self) {
        self.coming.take();
        self.page().stopped();
        self.idle();
    }

    /// The process of the page ends.
    pub fn crash(&self) {
        self.page().crashed();
        self.idle();
    }

    /// The page has another title.
    pub fn title(&self, title: &str) {
        self.page().titled(title);
        self.idle();
    }

    /// The user wants an address in a new window.
    pub fn window(&self, address: &str) {
        self.page().wants_window(address);
        self.idle();
    }

    /// The HTML that was shown last sends a message, also if it is shown no more.
    pub fn say(&self, text: &str) {
        let html = self.now.borrow().1.clone();
        self.say_as(&html, text);
    }

    /// The same, as if the page had this address for HTML.
    pub fn say_as(&self, html: &str, text: &str) {
        self.tell(html, Some(text));
        self.idle();
    }

    /// The address of the page that is shown, also that of HTML.
    pub fn address(&self) -> String {
        self.now.borrow().0.clone()
    }

    fn tell(&self, html: &str, text: Option<&str>) {
        self.page()
            .heard(&serde_json::json!([html, text]).to_string());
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
