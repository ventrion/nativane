//! The rules, which are the same with every engine: what a page may do, what the
//! application hears of it, and what `address` and `html` mean while the user goes from
//! page to page. Whoever changes something here changes a boundary of security: a page can
//! be written by anybody.
//!
//! **A page is shown only once its address is known and has been told. Otherwise it is taken
//! away, with an error.** Four sentences hold this, whatever a page does:
//!
//! 1. No other document comes without a permission, and [`Page::permit`] hides the view of the
//!    engine before it gives one. So nobody has to notice a new document in time.
//! 2. Each permission has a number, and only the answer to a question with the newest number
//!    leads on to [`Page::reveal`], which alone shows the view: the document says itself where
//!    it is, and the application handles the event for that.
//! 3. One clock runs while something is hidden. When it ends, the page is taken away.
//! 4. What the application takes for the address of the page is noted together with the answer
//!    to what it gives, in [`Page::takes`], and with each event. [`Page::go_on`] compares it
//!    with the page that is there, and tells where that is if the two differ.
//!
//! | [`Stage`] | Seen, takes input | Leads on | Ends at the latest |
//! |---|---|---|---|
//! | `Nothing` | no | something is given: `Coming` | rest: nothing is on its way |
//! | `Coming`, in a new view | no | permission: `Asked`; a refusal, a failure: `Nothing` and an error | [`Limits::answer`] |
//! | `Asked`: permission given, the old document may still be there | no | it has come and says where it is: `Telling`; it says something else or nothing: `Nothing` and an error; it does not come: the one before, if there is one, is asked | [`Limits::show`] |
//! | `Telling`: the application is told | no | it has handled that, or knew it: `Painting` | the same |
//! | `Painting`: the engine paints, where nobody sees it | no | it has painted: `Shown` | the same, but for the time in which the view is not drawn |
//! | `Shown` | yes | permission: `Asked` | rest |
//!
//! From each of them a document without a permission and the end of the process lead to
//! `Nothing` with an error, a permission to `Asked`, and what the application gives to
//! `Coming`. That always gets a new view of the engine ([`Page::turn`]), in which there is no
//! page yet that could hold it up. The one before is given up with its process, and what still
//! comes from it ends at [`FromView::now`].
//!
//! Another address in the same document, as with `history.pushState`, is of the same origin.
//! It is told a moment later.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};
use std::time::Duration;

use crate::library::{Error, Given};
use crate::view::View;

/// Addresses, and the scripts for HTML of the application.
mod address;
/// Where back and forward lead.
mod history;
/// What the application hears.
mod tell;

use address::{
    HTML, MESSAGE, checked, html_address, is_made_safe, is_same_origin, is_too_long, is_web,
    page_of, receive, scheme, scripts, short, whole,
};
pub use history::History;
use history::is_once_more_too_often;
use tell::{Tells, Told};

/// How much is kept of each event for a function that has not been given yet, and how many
/// addresses for `back`.
const KEPT: usize = 100;
/// How often the application can give the same address one after the other in [`AGAIN`]. If it
/// leads elsewhere by itself and nobody follows `on_address`, the two would else take turns
/// without end.
const TIMES: usize = 5;
const AGAIN: Duration = Duration::from_secs(10);
/// Why a page is taken away that does not say where it is, or not what its permission says.
const LOST: &str = "The engine does not say for certain which page this is, so it is not shown";

/// What a document is asked, in the world of `bridge.js`, which no script of a page reaches.
const WHERE: &str = "return location.href";
/// Ends once the page has painted twice: what it had painted before that is the picture of the
/// document before, or none.
const PAINT: &str = "await new Promise((done) => \
    requestAnimationFrame(() => requestAnimationFrame(done))); return ''";

/// How long something may be hidden, before it is taken away.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Until the server has answered for what was given.
    pub answer: Duration,
    /// From the first permission until a page is shown, whatever comes in between.
    pub show: Duration,
}

const LIMITS: Limits = Limits {
    answer: Duration::from_secs(60),
    show: Duration::from_secs(30),
};

/// Gets the answer of a document, or nothing if it cannot answer.
pub type Then = Box<dyn FnOnce(&Now, Option<String>)>;

/// How the engine goes to an address.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    /// It was told the address, or a link, a form or a script has it.
    New,
    /// Back or forward.
    History,
    /// The page that is there, once more.
    Again,
}

/// What goes to an address.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    Page,
    /// A frame inside the page.
    Frame,
    /// One of the two: WebKitGTK only says which once there is an answer.
    #[cfg_attr(not(all(feature = "widget", target_os = "linux")), allow(dead_code))]
    Unknown,
}

/// The two scripts for messages, for one load of HTML.
pub struct Scripts {
    /// For the world of the page.
    pub page: String,
    /// For a world of its own.
    pub bridge: String,
}

/// What a view shows. It is the first and the only thing that it is told to load.
pub enum Show<'a> {
    Nothing,
    Address(&'a str),
    /// HTML under an address, with what it needs for messages.
    Html(&'a str, &'a str, Scripts),
}

/// Where a page is on its way to the screen: see the table at the top.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Stage {
    #[default]
    Nothing,
    Coming,
    Asked,
    Telling,
    Painting,
    Shown,
}

/// A document of the engine, and the permission for it.
#[derive(Default)]
struct Document {
    /// That of the permission.
    number: u64,
    /// The address from which the server has answered, or that of HTML. The document has to be
    /// of the same origin.
    address: String,
    /// It is the first one of what the application has given.
    is_first: bool,
    /// The engine has it.
    has_come: bool,
    /// It has begun to go elsewhere, whether it got there or not.
    has_gone_on: bool,
}

/// The way for messages.
#[derive(Debug, Default)]
enum Messages {
    #[default]
    Closed,
    /// The HTML with this address was given, and is not shown yet.
    Coming(String),
    /// It is shown, and its script has not said that it is there.
    Shown(String),
    Open(String),
}

/// An address that the application has given.
///
/// The page with which the server itself has answered it counts as the one that was given,
/// whatever its address is, so that `http://a.example` can lead to `https://www.a.example`.
/// That is safe: whoever answers for the address decides where it leads, to load it again
/// would end at the same place, and what is told is still the address of the page. So it is
/// only the first page of this very load, if the engine says that the server has led there,
/// before any page or script had a say, and only until something happens to it. A page that
/// goes elsewhere itself, by a script, a `Refresh` or a link, has gone elsewhere.
#[derive(Default)]
struct Answer {
    address: String,
    /// How the engine writes it.
    written: Option<String>,
    /// The server has led on, which says something of the first page only.
    is_led: bool,
    /// The page that is there is the answer of the server, and nothing has happened to it.
    is_answered: bool,
}

#[derive(Default)]
struct State {
    /// The page that is shown, or else what is to be shown. Empty for HTML.
    address: String,
    /// The property as the application knows it: what it has given last, or was told.
    known: String,
    /// The application has given it, so no event has told it.
    is_given: bool,
    /// An older event was handled after the application has given this, so it may take that
    /// address for the one of the page, and is told once more.
    is_unsure: bool,
    /// How many events `on_address` there were, and how many the application has handled.
    events: u64,
    heard: u64,
    /// The number of the document of which the application has handled the address.
    told: u64,
    /// The address that the application has given for this view.
    given: Option<Answer>,
    /// When the application has given this address, one time after the other.
    times: (String, VecDeque<Duration>),
    /// When a page has gone back or forward by itself.
    steps: VecDeque<Duration>,
    /// The property. It stays while the user looks at other pages.
    html: String,
    /// The HTML was given for this view, and the user has not gone on from it.
    is_html: bool,
    /// Whether HTML was given later than an address.
    has_messages: bool,
    stage: Stage,
    /// The document that is there, or for which a permission was given last.
    document: Document,
    /// The one that was there before the last permission, until the next one has come.
    before: Option<Document>,
    /// The engine is on its way from the page that is there to another one.
    is_going: bool,
    /// The page was asked where it is, and has not answered.
    is_asked: bool,
    messages: Messages,
    /// What the application has sent before the script was there.
    waiting: Vec<String>,
    /// What the script has sent before the HTML has said where it is.
    early: Vec<Option<String>>,
    /// Where `back` and `forward` lead from what was given last.
    history: History,
    /// The title that was told last.
    title: String,
    /// That of the document that has not said yet where it is.
    next_title: Option<String>,
    /// How many errors and how many new windows were told since the user did something.
    errors: usize,
    windows: usize,
    /// The user has done something in this view.
    is_used: bool,
}

/// The page of one instance.
pub struct Page {
    view: View,
    me: Weak<Page>,
    /// The number of the view that is shown.
    number: Cell<u64>,
    /// How many permissions there were.
    permissions: Cell<u64>,
    limits: Cell<Limits>,
    /// The number of the clock that runs.
    clock: Cell<u64>,
    state: RefCell<State>,
    tells: Tells,
    told: RefCell<VecDeque<Told>>,
    /// The loop will come back for what was told.
    is_waking: Cell<bool>,
    /// An address or a title was told just now.
    is_resting: Cell<bool>,
}

/// What a view of the engine holds of the page. All that it tells goes through
/// [`now`](FromView::now), as only [`Now`] has the functions for it.
#[derive(Default)]
pub struct FromView {
    page: Weak<Page>,
    number: Cell<u64>,
}

impl FromView {
    pub fn new(page: &Weak<Page>) -> FromView {
        let page = page.clone();
        let number = Cell::default();
        FromView { page, number }
    }

    /// The view shows what has this number.
    pub fn becomes(&self, number: u64) {
        self.number.set(number);
    }

    /// The page, as long as this view is the one that is shown. What comes from one that was
    /// taken away ends here, whatever it is.
    pub fn now(&self) -> Option<Now> {
        let page = self.page.upgrade()?;
        (page.number.get() == self.number.get()).then_some(Now(page))
    }
}

/// The page, for the view that is shown.
pub struct Now(Rc<Page>);

impl Page {
    pub fn new() -> Result<Rc<Page>, Error> {
        let view = View::new()?;
        let page = Rc::new_cyclic(|me| Page {
            view,
            me: me.clone(),
            number: Cell::default(),
            permissions: Cell::default(),
            limits: Cell::new(LIMITS),
            clock: Cell::default(),
            state: RefCell::default(),
            tells: Tells::default(),
            told: RefCell::default(),
            is_waking: Cell::default(),
            is_resting: Cell::default(),
        });
        page.view.connect(&page.me);
        Ok(page)
    }

    /// The engine of the platform.
    pub fn view(&self) -> &View {
        &self.view
    }

    // ------------------------------------------------- of the application -----

    /// Ends the view that is there, and begins with one for this address or this HTML: from
    /// here on nothing of the one before is heard, and nothing that it has told waits any
    /// more. `history` is what `back` and `forward` lead to then.
    fn turn(&self, stage: Stage, address: &str, messages: Messages, history: History) -> u64 {
        let number = self.number.get() + 1;
        self.number.set(number);
        self.told.borrow_mut().clear();
        let mut state = self.state.borrow_mut();
        state.address = address.into();
        state.given = None;
        state.is_html = matches!(messages, Messages::Coming(_));
        state.stage = stage;
        // No answer to an older question counts any more.
        state.document = Document {
            number: self.next(),
            ..Document::default()
        };
        state.before = None;
        state.next_title = None;
        (state.is_going, state.is_asked, state.is_used) = (false, false, false);
        state.messages = messages;
        state.waiting.clear();
        state.early.clear();
        state.history = history;
        (state.errors, state.windows) = (0, 0);
        drop(state);
        match stage {
            Stage::Coming => self.start_clock(self.limits.get().answer),
            _ => self.stop_clock(),
        }
        self.titled("");
        number
    }

    fn show_nothing(&self, history: History) {
        let number = self.turn(Stage::Nothing, "", Messages::Closed, history);
        self.view.show(number, Show::Nothing);
    }

    fn show_address(&self, address: &str, history: History) {
        let number = self.turn(Stage::Coming, address, Messages::Closed, history);
        self.view.show(number, Show::Address(address));
    }

    /// Shows the HTML of the application. Only this opens the way for messages.
    fn show_html(&self) {
        let address = html_address();
        let html = self.state.borrow().html.clone();
        let messages = Messages::Coming(address.clone());
        let number = self.turn(Stage::Coming, "", messages, self.history_after(""));
        let what = Show::Html(&html, &address, scripts(&address));
        self.view.show(number, what);
    }

    /// Takes the page away because of something that the engine has told, or that it has not,
    /// and says why. It is hidden at once. The engine may still be at it, so its view goes a
    /// moment later. Nothing of it is heard any more.
    fn take_away(&self, why: &str) {
        self.view.hide();
        let (address, is_html) = self.state.borrow().wanted();
        let history = match *address == self.state.borrow().address {
            true => self.history(),
            false => self.history_after(&address),
        };
        let number = self.turn(Stage::Nothing, &address, Messages::Closed, history);
        // For `reload`.
        self.state.borrow_mut().is_html = is_html;
        self.later(Duration::ZERO, move |page| {
            // Unless the application has given something meanwhile.
            if page.number.get() == number {
                page.view.show(number, Show::Nothing);
            }
        });
        self.tell(Told::Error(why.into()));
    }

    /// Takes what the application has given: this address, or none for HTML. This alone says
    /// what has become of it, and notes that the application takes that for the address of the
    /// page from now on. So the two are one thing, and [`go_on`](Page::go_on) compares it with
    /// the page that is there. If it `is_done` there is nothing to load, as the caller thinks.
    /// Where that is wrong, a load is missing, but no page is shown under another address.
    fn takes(&self, address: &str, is_done: bool, load: impl FnOnce()) -> Given {
        let given = self.state.borrow().given(address).filter(|_| is_done);
        let given = given.unwrap_or_else(|| {
            load();
            Given::Taken
        });
        if given == Given::Taken {
            self.state.borrow_mut().takes(address);
        }
        given
    }

    /// The property `address`. An address is loaded in a view of its own, always, but for two
    /// cases in which that is done already.
    pub fn set_address(&self, address: &str) -> Result<Given, Error> {
        if address.is_empty() {
            return Ok(self.set_no_address());
        }
        let address = checked(address)?;
        Ok(self.takes(address, self.is_done(address), || self.load(address)))
    }

    /// Loads an address that the application has given.
    fn load(&self, address: &str) {
        let is_too_often = self.is_too_often(address);
        let stage = match is_too_often {
            true => Stage::Nothing,
            false => Stage::Coming,
        };
        let history = self.history_after(address);
        let number = self.turn(stage, address, Messages::Closed, history);
        {
            let mut state = self.state.borrow_mut();
            state.given = Some(Answer {
                address: address.into(),
                ..Answer::default()
            });
            state.has_messages = false;
        }
        let what = match is_too_often {
            true => Show::Nothing,
            false => Show::Address(address),
        };
        self.view.show(number, what);
        if is_too_often {
            let (address, seconds) = (short(address), AGAIN.as_secs());
            self.tell(Told::Error(format!(
                "{address} was given {TIMES} times in {seconds} seconds and led elsewhere or \
                 failed. If it leads elsewhere by itself, take the address over in on_address"
            )));
        }
    }

    /// Whether this address is there now, or on its way as the application has given it. In
    /// the second case there is no page yet that could keep it from coming, or it has just come
    /// and has done nothing yet. What the application takes for the address of the page is the
    /// business of [`takes`](Page::takes).
    fn is_done(&self, address: &str) -> bool {
        let state = self.state.borrow();
        let given = state.given.as_ref().filter(|one| one.address == address);
        match state.stage {
            Stage::Nothing => false,
            Stage::Coming => given.is_some(),
            Stage::Asked => {
                let document = &state.document;
                given.is_some() && document.is_first && !document.has_gone_on
            }
            // The engine writes `https://a.example` as `https://a.example/`.
            Stage::Telling | Stage::Painting | Stage::Shown => {
                let is_given = |given: &Answer| {
                    given.is_answered || given.written.as_ref() == Some(&state.address)
                };
                let is_there = state.address == address || given.is_some_and(is_given);
                is_there && !state.is_going
            }
        }
    }

    /// Whether the application has given this address too often, or notes that it does.
    fn is_too_often(&self, address: &str) -> bool {
        let now = self.view.now();
        let (last, times) = &mut self.state.borrow_mut().times;
        if last != address {
            times.clear();
            *last = address.into();
        }
        is_once_more_too_often(times, now)
    }

    /// An empty address takes a page away, but no HTML.
    fn set_no_address(&self) -> Given {
        let (is_html, is_empty) = {
            let state = self.state.borrow();
            let is_empty = state.stage == Stage::Nothing && state.address.is_empty();
            (state.is_html, is_empty)
        };
        self.takes("", is_html || is_empty, || {
            self.show_nothing(self.history_after(""));
            self.state.borrow_mut().has_messages = false;
        })
    }

    /// The property `html`.
    pub fn set_html(&self, html: &str) -> Result<(), Error> {
        whole(html)?;
        let is_done = {
            let mut state = self.state.borrow_mut();
            // As with an address, but that this page is the application's own.
            let is_there = match state.stage {
                Stage::Nothing => false,
                Stage::Coming => true,
                Stage::Asked => state.document.is_first,
                Stage::Telling | Stage::Painting | Stage::Shown => !state.is_going,
            };
            let is_done = is_there && state.is_html && state.html == html;
            state.html = html.into();
            // The value that it begins with takes no page away, and says nothing of `address`.
            if html.is_empty() && !state.is_html {
                return Ok(());
            }
            is_done
        };
        self.takes("", is_done, || {
            {
                let mut state = self.state.borrow_mut();
                state.has_messages = true;
                state.times = Default::default();
            }
            self.show_html();
        });
        Ok(())
    }

    pub fn reload(&self) {
        let (is_html, address) = {
            let state = self.state.borrow();
            (state.is_html, state.address.clone())
        };
        if is_html {
            self.show_html();
        } else if !address.is_empty() {
            self.show_address(&address, self.history());
        }
    }

    pub fn send(&self, text: &str) -> Result<(), Error> {
        whole(text)?;
        if is_too_long(text) {
            let why = format!("a message has at most {MESSAGE} characters");
            return Err(Error::Value(why));
        }
        let script = {
            let mut state = self.state.borrow_mut();
            if !state.has_messages {
                let why = "messages are only for HTML of the application, which is not shown";
                return Err(Error::State(why.into()));
            }
            match &state.messages {
                // The user has gone on from it, which the application need not know yet.
                Messages::Closed => return Ok(()),
                Messages::Coming(_) | Messages::Shown(_) => {
                    state.waiting.push(text.into());
                    return Ok(());
                }
                Messages::Open(html) => receive(html, text),
            }
        };
        self.view.run(&script);
        Ok(())
    }

    /// What the user does to go to an address. The application hears of it once it is there.
    pub fn enter(&self, address: &str) -> Result<(), Error> {
        let address = checked(address)?;
        self.show_address(address, self.history_after(address));
        Ok(())
    }
}

/// What the engine asks and tells, of the view that is shown.
impl Now {
    /// The engine of the platform.
    #[cfg(all(feature = "widget", any(target_os = "linux", target_os = "macos")))]
    pub fn view(&self) -> &View {
        &self.0.view
    }

    /// Whether the user sees the page.
    #[cfg_attr(not(feature = "widget"), allow(dead_code))]
    pub fn is_shown(&self) -> bool {
        self.0.state.borrow().stage == Stage::Shown
    }

    /// Whether the engine may go to an address. An answer of the server for the page itself
    /// has to pass [`permits`](Now::permits) as well.
    pub fn allows(&self, address: &str, way: Way, place: Place) -> bool {
        let mut state = self.0.state.borrow_mut();
        // The first is what was given, before any answer or redirect.
        if (state.stage, way) == (Stage::Coming, Way::New)
            && let Some(given) = &mut state.given
        {
            given.written.get_or_insert_with(|| address.into());
        }
        if way == Way::History && place != Place::Frame {
            return false;
        }
        match scheme(address).as_str() {
            "http" | "https" => true,
            // For the page itself it would be a document that no server answers for.
            "about" => {
                let page = address.split(['#', '?']).next();
                place != Place::Page && matches!(page, Some("about:blank" | "about:srcdoc"))
            }
            // What a page has made itself, in a frame of its own.
            "data" | "blob" => place != Place::Page,
            // HTML of the application. If the page or the user asks for it once more,
            // nothing happens.
            _ if address.starts_with(HTML) => {
                way == Way::New && place != Place::Frame && state.has_html(address)
            }
            _ => false,
        }
    }

    /// The server has answered for the page itself, from this address. If the answer is true,
    /// the page that was there is hidden, and another one may come.
    pub fn permits(&self, address: &str) -> bool {
        let is_web = is_web(address);
        match is_web {
            true => self.0.permit(address),
            false => self.refused(address),
        }
        is_web
    }

    /// The engine was refused to go back or forward to another page, in its own list. The
    /// library does it, in a view of its own.
    pub fn steps(&self, address: &str) {
        if !is_web(address) {
            return;
        }
        let (number, address) = (self.0.number.get(), address.to_owned());
        self.0.later(Duration::ZERO, move |page| {
            if page.number.get() == number {
                page.step(&address);
            }
        });
    }

    /// The page wanted to go to an address to which it may not.
    pub fn refused(&self, address: &str) {
        // To load HTML of the application once more does nothing, but for a server.
        if !address.starts_with(HTML) || self.is_coming() {
            let address = short(address);
            self.refuses(&format!(
                "{address} is not shown here, only pages with http:// or https://"
            ));
        }
    }

    /// What was asked for is a file, or nothing that the engine can show.
    pub fn is_file(&self, address: &str) {
        let address = short(address);
        self.refuses(&format!(
            "{address} is a file to download, which is not done here"
        ));
    }

    /// Whether what was given is on its way, and there is no page yet.
    pub fn is_coming(&self) -> bool {
        self.0.state.borrow().stage == Stage::Coming
    }

    fn refuses(&self, why: &str) {
        match self.is_coming() {
            true => self.0.take_away(why),
            false => self.0.tell(Told::Error(why.into())),
        }
    }

    /// The answer has no page in it, which is only of interest if nothing is there now.
    pub fn is_nothing(&self) {
        self.never_comes("There is no page at");
    }

    /// Somebody has stopped it, which is the same.
    pub fn stopped(&self) {
        self.never_comes("Somebody has stopped the way to");
    }

    fn never_comes(&self, why: &str) {
        let address = short(&self.0.state.borrow().wanted().0);
        self.ends(&format!("{why} {address}"), false);
    }

    /// Where the engine wanted to go is not reached. If that was given by the application,
    /// nothing is shown, and it can be given again. Else the page stays.
    pub fn failed(&self, why: &str) {
        self.ends(why, true);
    }

    /// What was on its way does not come.
    fn ends(&self, why: &str, is_told: bool) {
        let (is_wanted, before) = {
            let mut state = self.0.state.borrow_mut();
            let is_permitted = state.stage == Stage::Asked && !state.document.has_come;
            let before = state.before.take();
            (state.stage == Stage::Coming || is_permitted, before)
        };
        if is_wanted && before.is_none() {
            return self.0.take_away(why);
        }
        if is_told {
            self.0.tell(Told::Error(why.into()));
        }
        // The page before is still there. It says once more where it is, and is then shown.
        if let Some(before) = before {
            let number = self.0.next();
            self.0.state.borrow_mut().document = Document { number, ..before };
            self.0.ask();
        }
    }

    /// The engine is on its way to another page.
    pub fn goes(&self) {
        let mut state = self.0.state.borrow_mut();
        state.is_going = true;
        state.document.has_gone_on = true;
        state.has_gone_on();
    }

    /// The server leads what is on its way on to another address.
    pub fn redirected(&self) {
        if let Some(given) = &mut self.0.state.borrow_mut().given {
            given.is_led = true;
        }
    }

    /// It is no more, and the page that is there stays.
    pub fn stays(&self) {
        self.0.state.borrow_mut().is_going = false;
    }

    /// The engine has another document. Without a permission it is taken away; else it is
    /// asked where it is.
    pub fn arrived(&self) {
        let is_permitted = {
            let mut state = self.0.state.borrow_mut();
            let is_html = match &state.messages {
                // No server answers for it, but it is the only thing that this view loads.
                Messages::Coming(html) if state.stage == Stage::Coming => Some(html.clone()),
                _ => None,
            };
            if let Some(address) = is_html {
                state.stage = Stage::Asked;
                state.document = Document {
                    number: self.0.next(),
                    address,
                    is_first: true,
                    ..Document::default()
                };
                self.0.start_clock(self.0.limits.get().show);
            }
            let is_permitted = state.stage == Stage::Asked && !state.document.has_come;
            state.document.has_come = true;
            state.before = None;
            if !state.document.is_first {
                state.messages = Messages::Closed;
                state.waiting.clear();
                state.early.clear();
                state.is_html = false;
            }
            state.is_going = false;
            state.next_title = Some(String::new());
            is_permitted
        };
        if !is_permitted {
            return self.0.take_away(LOST);
        }
        // It is older than this page.
        self.0.drop_told(&Told::Address(String::new()));
        self.0.ask();
    }

    /// The document for which this permission was given says where it is, or nothing, as it
    /// was not possible to ask it.
    fn is_at(&self, number: u64, here: Option<String>) {
        let mut early = Vec::new();
        let (html, is_news) = {
            let mut state = self.0.state.borrow_mut();
            if state.document.number != number {
                return;
            }
            state.is_asked = false;
            let is_first_word = state.stage == Stage::Asked;
            let here = match here {
                Some(here) if is_same_origin(&here, &state.document.address) => here,
                // It has come and was asked already, and is now about to go.
                None if !is_first_word => return,
                _ => {
                    drop(state);
                    return self.0.take_away(LOST);
                }
            };
            let address = match here.starts_with(HTML) {
                true => "",
                false => &here,
            };
            if is_first_word {
                state.is_answer(&here);
                if let Messages::Coming(html) = &state.messages {
                    state.messages = Messages::Shown(html.clone());
                    early = std::mem::take(&mut state.early);
                }
                state.stage = Stage::Telling;
            } else {
                state.has_gone_on();
            }
            state.address = address.into();
            (state.document.address.clone(), state.has_news())
        };
        self.0.drop_told(&Told::Address(String::new()));
        if is_news {
            self.0.tell_address();
        }
        let title = self.0.state.borrow_mut().next_title.take();
        if let Some(title) = title {
            self.0.titled(&title);
        }
        // By the document, as it may have gone to another place in it meanwhile.
        for text in early {
            self.says(&html, text.as_deref());
        }
        self.0.go_on();
    }

    /// The engine has another address without another document. It may only want to go there,
    /// so the page is asked.
    pub fn changed(&self) {
        let is_asked = {
            let mut state = self.0.state.borrow_mut();
            if !state.is_known() {
                return;
            }
            state.has_gone_on();
            std::mem::replace(&mut state.is_asked, true)
        };
        if !is_asked {
            self.0.ask();
        }
    }

    pub fn titled(&self, title: &str) {
        let mut state = self.0.state.borrow_mut();
        if state.is_known() {
            drop(state);
            self.0.titled(title);
        } else if state.document.has_come {
            state.next_title = Some(title.into());
        }
    }

    /// The process of the page has ended, of which the engine may still show a picture.
    pub fn crashed(&self) {
        self.0.take_away("The page has ended unexpectedly");
    }

    /// The user wants a page in a window of its own.
    pub fn wants_window(&self, address: &str) {
        // The application may hand it to another program, which would open anything.
        if is_web(address) && self.0.state.borrow().is_known() {
            self.0.tell(Told::NewWindow(address.into()));
        }
    }

    /// The user has clicked in the page, typed, or dropped something into it.
    pub fn used(&self) {
        let mut state = self.0.state.borrow_mut();
        if state.stage == Stage::Shown {
            (state.errors, state.windows, state.is_used) = (0, 0, true);
        }
    }

    /// A script of the library in the HTML of the application tells something.
    pub fn heard(&self, message: &str) {
        let parts = serde_json::from_str::<Vec<Option<String>>>(message);
        if let Ok([Some(what), Some(html), text]) = parts.as_deref()
            && what == "html"
        {
            self.says(html, text.as_deref());
        }
    }

    /// The HTML with this address sends a text, or says that it is there.
    fn says(&self, from: &str, text: Option<&str>) {
        // `page.js` has said so to the HTML.
        if text.is_some_and(|text| is_too_long(text) || whole(text).is_err()) {
            return;
        }
        let mut waiting = Vec::new();
        {
            let mut state = self.0.state.borrow_mut();
            match &state.messages {
                // It has not been asked yet where it is.
                Messages::Coming(html) if *html == from => {
                    state.early.push(text.map(str::to_owned));
                    return;
                }
                Messages::Shown(html) if *html == from && text.is_none() => {
                    state.messages = Messages::Open(from.into());
                    waiting = std::mem::take(&mut state.waiting);
                }
                Messages::Open(html) if *html == from => {}
                _ => return,
            }
        }
        for text in waiting {
            self.0.view.run(&receive(from, &text));
        }
        if let Some(text) = text {
            self.0.tell(Told::Message(text.into()));
        }
    }
}

impl State {
    /// Whether the document that is there has said where it is.
    fn is_known(&self) -> bool {
        matches!(self.stage, Stage::Telling | Stage::Painting | Stage::Shown)
    }

    /// What has become of an address, or of HTML, if nothing is loaded for it, or nothing if
    /// it has to be loaded.
    fn given(&self, address: &str) -> Option<Given> {
        // The document that comes, or is asked, is compared with it once it says where it is.
        if !self.is_known() || self.known == address {
            return Some(Given::Taken);
        }
        // The application has to know where the page is, and by the last event.
        (self.known == self.address && !self.is_given).then_some(Given::Kept)
    }

    /// The application has given this address, or HTML. If the last event has told the same,
    /// that holds, as the application handles it after all others.
    fn takes(&mut self, address: &str) {
        if self.is_given || self.known != address {
            (self.known, self.is_given, self.is_unsure) = (address.into(), true, false);
        }
    }

    /// Whether the application has to be told where the document is that is there: it takes
    /// another address for it, or may do so as it handles an older event after it has given
    /// this one.
    fn has_news(&self) -> bool {
        let is_unsure = self.is_unsure || self.heard < self.events;
        self.known != self.address || self.is_given && is_unsure
    }

    /// What is on its way or shown, and whether that is HTML of the application.
    fn wanted(&self) -> (String, bool) {
        match self.stage == Stage::Asked && !self.document.is_first {
            true => (self.document.address.clone(), false),
            false => (self.address.clone(), self.is_html),
        }
    }

    /// The document has said that it is here. Notes whether it is the answer of the server to
    /// the address that was given, for which that has to be certain.
    fn is_answer(&mut self, here: &str) {
        let (is_first, address) = (self.document.is_first, &self.document.address);
        if let Some(given) = &mut self.given {
            let written = given.written.as_deref().unwrap_or_default();
            let is_led = given.is_led || is_made_safe(page_of(written), page_of(address));
            let is_same = page_of(here) == page_of(address);
            given.is_answered = is_first && is_led && is_same && !self.document.has_gone_on;
        }
    }

    /// Something has happened to the page, so it no longer counts as the answer of the server
    /// to the address that was given.
    fn has_gone_on(&mut self) {
        if let Some(given) = &mut self.given {
            given.is_answered = false;
        }
    }

    /// Whether this is the HTML that is about to be shown, or a place in the one that is.
    fn has_html(&self, address: &str) -> bool {
        match &self.messages {
            Messages::Coming(html) => address == html,
            Messages::Shown(html) | Messages::Open(html) => {
                let place = address.strip_prefix(html.as_str());
                place.is_some_and(|place| place.starts_with('#'))
            }
            Messages::Closed => false,
        }
    }
}

/// From the permission to the page on the screen.
impl Page {
    fn next(&self) -> u64 {
        self.permissions.set(self.permissions.get() + 1);
        self.permissions.get()
    }

    /// Gives the permission for another document: the only function that does. It hides first.
    fn permit(&self, address: &str) {
        self.view.hide();
        let begins = {
            let mut state = self.state.borrow_mut();
            let new = Document {
                number: self.next(),
                address: address.into(),
                is_first: state.stage == Stage::Coming
                    || state.stage == Stage::Asked
                        && state.document.is_first
                        && !state.document.has_come,
                ..Document::default()
            };
            let old = std::mem::replace(&mut state.document, new);
            let stage = std::mem::replace(&mut state.stage, Stage::Asked);
            state.is_asked = false;
            // If that one has not come, the one before it may still be there. It has gone on,
            // also if the engine has not said so.
            if old.has_come {
                state.before = Some(Document {
                    has_gone_on: true,
                    ..old
                });
            }
            matches!(stage, Stage::Coming | Stage::Shown)
        };
        if begins {
            self.start_clock(self.limits.get().show);
        }
    }

    /// Asks the document that is there where it is. The engine gives the answer to this very
    /// question, so no page can make one up, and a later document has another number.
    fn ask(&self) {
        let number = self.state.borrow().document.number;
        let then = move |now: &Now, here| now.is_at(number, here);
        self.view.ask(WHERE, Box::new(then));
    }

    /// Has the page paint where nobody sees it, once the application has handled what it was
    /// told, and takes the address of the page for it. If it takes another one, it is told.
    /// Until then the engine has the picture of the document before.
    fn go_on(&self) {
        let (stage, has_news) = {
            let state = self.state.borrow();
            (state.stage, state.has_news())
        };
        if stage != Stage::Telling || self.tells_address() {
            return;
        }
        if has_news {
            return self.tell_address();
        }
        let number = {
            let mut state = self.state.borrow_mut();
            // While an event waits, a binding may still give something.
            if state.heard < state.events {
                return;
            }
            state.stage = Stage::Painting;
            state.told = state.document.number;
            state.told
        };
        self.view.veil();
        let then = move |now: &Now, painted: Option<String>| {
            if painted.is_some() {
                now.0.reveal(number);
            }
        };
        self.view.ask(PAINT, Box::new(then));
    }

    /// Shows the page: the only function that does. The document is the one for which the last
    /// permission was given, it has said that it is there, the application has handled that,
    /// and it has painted.
    fn reveal(&self, number: u64) {
        {
            let mut state = self.state.borrow_mut();
            let is_last = state.document.number == number && state.document.has_come;
            if state.stage != Stage::Painting || !is_last || state.told != number {
                return;
            }
            state.stage = Stage::Shown;
        }
        self.stop_clock();
        self.view.reveal();
    }

    /// The application has handled the oldest event `on_address` that it has not yet handled.
    pub fn address_heard(&self) {
        {
            let mut state = self.state.borrow_mut();
            if state.heard == state.events {
                return;
            }
            state.heard += 1;
            state.is_unsure = state.is_given;
        }
        self.go_on();
    }

    /// Other limits, for tests.
    pub fn set_limits(&self, limits: Limits) {
        self.limits.set(limits);
    }

    fn stop_clock(&self) {
        self.clock.set(self.clock.get() + 1);
    }

    /// Takes the page away after so much time, if it is not shown by then. Nothing that a page
    /// does stops this or begins it anew.
    fn start_clock(&self, limit: Duration) {
        self.stop_clock();
        self.tick(self.clock.get(), limit, limit / 10);
    }

    fn tick(&self, clock: u64, left: Duration, step: Duration) {
        self.later(step, move |page| {
            if page.clock.get() != clock {
                return;
            }
            // No page paints in a window that is not drawn, and none in a view without a size,
            // as in a Splitter that is closed, which the platform says.
            let is_painting = page.state.borrow().stage == Stage::Painting;
            let left = match is_painting && !page.view.is_drawn() {
                true => left,
                false => left.saturating_sub(step),
            };
            if left > step / 2 {
                page.tick(clock, left, step);
            } else {
                page.take_away("The page has taken too long, so it is not shown");
            }
        });
    }
}
