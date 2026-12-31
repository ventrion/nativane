//! The rules, which are the same with every engine: what a page may do, what the
//! application hears of it, and what `address` and `html` mean while the user goes from
//! page to page. The engine asks [`Now::allows`] before it goes anywhere, and tells what
//! has happened. Whoever changes something here changes a boundary of security: a page can
//! be written by anybody.
//!
//! What `address` says is what is shown, or an error came after it. Three principles hold
//! this, whatever a page does, each in one place:
//!
//! 1. **A page itself says where it is** ([`Now::is_at`]). What the engine calls its address
//!    is at times the one to which it only wants, and a page can choose that time. So the
//!    engine only tells that a page has come ([`Now::arrived`]) or may have another address
//!    ([`Now::changed`]). Where that is, a script in the page says, before all scripts of the
//!    page and in a world that these cannot reach. Without its word nothing is told, and if
//!    it says something else than the engine, or nothing, the page is taken away.
//! 2. **Each event belongs to a view** ([`FromView::now`]). All that the application gives
//!    ends in [`Page::turn`], which raises the number of the view and forgets what waits for
//!    the application. What comes from a view with another number ends where it is received.
//! 3. **What the application gives is always done** ([`Page::set_address`]), or answered by
//!    an error. It gets a new view of the engine, in which there is no page yet that could
//!    hold up the load, go elsewhere or be busy. The one before is given up with its process,
//!    and is not asked. Until what is given is there, or if it never comes, nothing is shown.
//!    An address counts as there while the page is shown with which the server itself has
//!    answered it ([`Given`]).

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::hash::{BuildHasher, RandomState};
use std::rc::{Rc, Weak};
use std::time::Duration;

use crate::library::Error;
use crate::view::View;

/// HTML of the application has an address of its own, another one each time that it is
/// loaded. Nobody else can load such an address, so a page that has it is that HTML.
const HTML: &str = "nativane-html://";
const BLANK: &str = "about:blank";
/// How much is kept of each event for a function that has not been given yet, and how many
/// addresses for `back`.
const KEPT: usize = 100;
/// How many errors and how many new windows a page can cause until the user does something
/// in it, or the application gives something.
const LIMIT: usize = 10;
/// How long nothing is told of an address or a title after the last ones. Then comes the
/// newest.
const REST: Duration = Duration::from_millis(100);
/// How often the application can give the same address one after the other in [`AGAIN`]. If it
/// leads elsewhere by itself and nobody follows `on_address`, the two would else take turns
/// without end.
const TIMES: usize = 5;
const AGAIN: Duration = Duration::from_secs(10);
/// The characters of a title that are told.
const TITLE: usize = 1000;
/// The characters of a message in each direction, as JavaScript counts them.
const MESSAGE: usize = 10_000_000;

/// Why a page is taken away that does not say where it is, or not what the engine says.
const LOST: &str = "The engine does not say for certain which page this is, so it is not shown";

/// Runs first in every page, in the world of `bridge.js`, and says where the page is.
pub const WHERE: &str = include_str!("where.js");
/// Asks the page that is there the same once more.
const ASK: &str = r#"window.webkit.messageHandlers.nativane
    .postMessage(JSON.stringify(["moved", location.href]))"#;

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

/// The other addresses in the history of the engine, which begins with what the application
/// has given last. The nearest comes first.
#[derive(Default)]
pub struct History {
    pub back: Vec<String>,
    pub forward: Vec<String>,
}

/// What the view shows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Stage {
    /// Nothing, as nothing was given, or it could not be loaded or has ended.
    #[default]
    Nothing,
    /// Nothing yet: what was given is on its way.
    Coming,
    /// A page, which has not said yet where it is.
    Arrived,
    /// A page, at `State::here`.
    There,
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
struct Given {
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
    /// The address that the application has given for this view.
    given: Option<Given>,
    /// When the application has given this address, one time after the other.
    times: (String, VecDeque<Duration>),
    /// The property. It stays while the user looks at other pages.
    html: String,
    /// The HTML was given for this view, and the user has not gone on from it.
    is_html: bool,
    /// Whether HTML was given later than an address.
    has_messages: bool,
    stage: Stage,
    /// What the engine calls the address of a page that has arrived.
    claimed: String,
    /// What the page has said itself, also that of HTML.
    here: String,
    /// The engine is on its way from the page that is there to another one.
    is_going: bool,
    /// The page was asked where it is, and has not answered.
    is_asked: bool,
    messages: Messages,
    /// What the application has sent before the script was there.
    waiting: Vec<String>,
    /// Where `back` and `forward` lead from what was given last.
    history: History,
    /// The title that was told last.
    title: String,
    /// How many errors and how many new windows were told since the user did something.
    errors: usize,
    windows: usize,
}

/// What the application hears.
#[derive(Debug, PartialEq)]
enum Told {
    Address(String),
    Title(String),
    Error(String),
    NewWindow(String),
    Message(String),
}

impl Told {
    /// Whether only the last of its kind is of use.
    fn is_replaced(&self) -> bool {
        matches!(self, Told::Address(_) | Told::Title(_))
    }
}

/// Whether they are of the same kind.
fn same(one: &Told, other: &Told) -> bool {
    std::mem::discriminant(one) == std::mem::discriminant(other)
}

type Tell = RefCell<Option<Rc<dyn Fn(String)>>>;

/// The functions for the events.
#[derive(Default)]
pub struct Tells {
    pub address: Tell,
    pub title: Tell,
    pub error: Tell,
    pub new_window: Tell,
    pub message: Tell,
}

/// The page of one instance.
pub struct Page {
    view: View,
    me: Weak<Page>,
    /// The number of the view that is shown.
    number: Cell<u64>,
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

fn scheme(address: &str) -> String {
    let scheme = address.split_once(':').map_or("", |(scheme, _)| scheme);
    scheme.to_ascii_lowercase()
}

/// Whether it is an address of the web.
fn is_web(address: &str) -> bool {
    matches!(scheme(address).as_str(), "http" | "https")
}

/// Whether the engine has only taken `https` for `http`, without asking the server, as it does
/// for a host that wants that.
fn is_made_safe(http: &str, https: &str) -> bool {
    let rest = http.strip_prefix("http://");
    rest.is_some() && rest == https.strip_prefix("https://")
}

/// An address without the place in the page.
fn page_of(address: &str) -> &str {
    address.split_once('#').map_or(address, |(page, _)| page)
}

/// An address as a text for people, who do not want to see thousands of characters.
fn short(address: &str) -> String {
    match address.char_indices().nth(120) {
        Some((end, _)) => format!("{}…", &address[..end]),
        None => address.to_owned(),
    }
}

/// The host of an address with its port, or all of one that has none, without a place in it.
fn host(address: &str) -> &str {
    let end = |text: &str, ends: &[char]| text.find(ends).unwrap_or(text.len());
    let Some((_, rest)) = address.split_once("://") else {
        return &address[..end(address, &['?', '#'])];
    };
    let host = &rest[..end(rest, &['/', '?', '#'])];
    host.rsplit_once('@').map_or(host, |(_, host)| host)
}

/// Whether a page can go from one address to the other without another one being loaded.
fn is_same_origin(one: &str, other: &str) -> bool {
    scheme(one) == scheme(other) && host(one) == host(other)
}

/// A text of the application. The engine with GTK4 ends one at the first NUL.
fn whole(text: &str) -> Result<&str, Error> {
    match text.contains('\0') {
        false => Ok(text),
        true => Err(Error::Value("there is a NUL in the text".into())),
    }
}

/// An address that the application or an agent has given.
fn checked(address: &str) -> Result<&str, Error> {
    match is_web(whole(address)?) {
        true => Ok(address),
        false => Err(Error::Value(format!(
            "{:?} is no address of a page: it has to begin with http:// or https://",
            short(address)
        ))),
    }
}

/// An address for HTML that nobody can guess. The HTML itself can read it, and a frame in it
/// too (`location.ancestorOrigins`), so to know it gives no right to anything.
fn html_address() -> String {
    // Its keys are from the system for each thread, and others each time.
    let random = || RandomState::new().hash_one(HTML);
    format!("{HTML}{:016x}{:016x}/", random(), random())
}

/// The scripts for the HTML with this address, in which nothing has to be escaped for a
/// string of JavaScript.
fn scripts(html: &str) -> Scripts {
    let fill = |script: &str| {
        let script = script.replace("PAGE", &format!("\"{html}\""));
        script.replace("LONGEST", &MESSAGE.to_string())
    };
    Scripts {
        page: fill(include_str!("page.js")),
        bridge: fill(include_str!("bridge.js")),
    }
}

fn is_too_long(message: &str) -> bool {
    message.len() > MESSAGE && message.encode_utf16().count() > MESSAGE
}

/// The script that gives a text to the HTML with this address. In any other page the
/// function is not there, or has another address, so nobody gets it.
fn receive(html: &str, text: &str) -> String {
    let text = serde_json::Value::from(text);
    format!("globalThis.nativaneReceive?.(\"{html}\", {text})")
}

impl Page {
    pub fn new() -> Result<Rc<Page>, Error> {
        let view = View::new()?;
        let page = Rc::new_cyclic(|me| Page {
            view,
            me: me.clone(),
            number: Cell::default(),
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
        state.claimed.clear();
        state.here.clear();
        (state.is_going, state.is_asked) = (false, false);
        state.messages = messages;
        state.waiting.clear();
        state.history = history;
        (state.errors, state.windows) = (0, 0);
        drop(state);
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

    /// Takes the page away because of something that the engine has told, and says why. The
    /// engine is still at it, so its view goes a moment later. Nothing of it is heard any more.
    fn take_away(&self, why: &str) {
        let (address, is_html) = {
            let state = self.state.borrow();
            (state.address.clone(), state.is_html)
        };
        let history = self.history();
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

    /// Where `back` and `forward` lead from here. HTML of the application is left out: it
    /// would come back without the application, and so without messages.
    fn history(&self) -> History {
        let History { back, forward } = self.view.history();
        let before = &self.state.borrow().history;
        // Whoever goes on from what was given leaves what came after that.
        let after = match back.is_empty() && forward.is_empty() {
            true => before.forward.clone(),
            false => forward,
        };
        let all = back.into_iter().chain(before.back.iter().cloned());
        let is_page = |address: &String| !address.starts_with(HTML);
        History {
            back: all.filter(is_page).take(KEPT).collect(),
            forward: after.into_iter().filter(is_page).take(KEPT).collect(),
        }
    }

    /// The same once something else is there.
    fn history_after(&self, next: &str) -> History {
        let mut back = self.history().back;
        let here = self.state.borrow().address.clone();
        if !here.is_empty() && here != next {
            back.insert(0, here);
        }
        let forward = Vec::new();
        History { back, forward }
    }

    /// The property `address`. An address is loaded in a view of its own, always, but for two
    /// cases in which that is done already.
    pub fn set_address(&self, address: &str) -> Result<(), Error> {
        if address.is_empty() {
            return self.set_no_address();
        }
        let address = checked(address)?;
        if self.is_done(address) {
            return Ok(());
        }
        let is_too_often = self.is_too_often(address);
        let stage = match is_too_often {
            true => Stage::Nothing,
            false => Stage::Coming,
        };
        let history = self.history_after(address);
        let number = self.turn(stage, address, Messages::Closed, history);
        {
            let mut state = self.state.borrow_mut();
            state.known = address.into();
            state.given = Some(Given {
                address: address.into(),
                ..Given::default()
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
        Ok(())
    }

    /// Whether this address is there now, or on its way as the application has given it. In
    /// the second case there is no page yet that could keep it from coming.
    fn is_done(&self, address: &str) -> bool {
        let state = self.state.borrow();
        let given = state.given.as_ref().filter(|one| one.address == address);
        match state.stage {
            Stage::Coming => given.is_some(),
            // The engine writes `https://a.example` as `https://a.example/`.
            Stage::There => {
                let is_given = |given: &Given| {
                    given.is_answered || given.written.as_ref() == Some(&state.address)
                };
                let is_there = state.address == address || given.is_some_and(is_given);
                let is_known = state.known == address || state.known == state.address;
                is_there && is_known && !state.is_going
            }
            Stage::Arrived | Stage::Nothing => false,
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
        times.retain(|time| now.saturating_sub(*time) < AGAIN);
        let is_too_often = times.len() >= TIMES;
        if !is_too_often {
            times.push_back(now);
        }
        is_too_often
    }

    /// An empty address takes a page away, but no HTML.
    fn set_no_address(&self) -> Result<(), Error> {
        let (is_html, is_empty) = {
            let state = self.state.borrow();
            let is_empty = state.stage == Stage::Nothing && state.address.is_empty();
            (state.is_html, is_empty)
        };
        if !is_html && !is_empty {
            self.show_nothing(self.history_after(""));
            self.state.borrow_mut().has_messages = false;
        }
        self.state.borrow_mut().known.clear();
        Ok(())
    }

    /// The property `html`.
    pub fn set_html(&self, html: &str) -> Result<(), Error> {
        whole(html)?;
        {
            let mut state = self.state.borrow_mut();
            // As with an address.
            let is_done = match state.stage {
                Stage::Coming => true,
                Stage::There => !state.is_going,
                Stage::Arrived | Stage::Nothing => false,
            };
            if is_done && state.is_html && state.html == html {
                return Ok(());
            }
            state.html = html.into();
            // The value that it begins with takes no page away.
            if html.is_empty() && !state.is_html {
                return Ok(());
            }
            state.has_messages = true;
            state.known.clear();
            state.times = Default::default();
        }
        self.show_html();
        Ok(())
    }

    /// Goes to the page before the one that is shown, if there is one.
    pub fn back(&self) {
        let History { back, forward } = self.history();
        self.go(back, forward, |back, forward| History { back, forward });
    }

    pub fn forward(&self) {
        let History { back, forward } = self.history();
        self.go(forward, back, |forward, back| History { back, forward });
    }

    /// Goes to the first of the addresses `ahead`, after which this one is the first of those
    /// `behind`. The application did not give it, so it hears of it once it is there.
    fn go(
        &self,
        mut ahead: Vec<String>,
        mut behind: Vec<String>,
        history: fn(Vec<String>, Vec<String>) -> History,
    ) {
        if ahead.is_empty() {
            return;
        }
        let address = ahead.remove(0);
        let here = self.state.borrow().address.clone();
        if !here.is_empty() {
            behind.insert(0, here);
        }
        self.show_address(&address, history(ahead, behind));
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

    /// Whether the engine may go to an address.
    pub fn allows(&self, address: &str, way: Way, place: Place) -> bool {
        let mut state = self.0.state.borrow_mut();
        // The first is what was given, before any answer or redirect.
        if (state.stage, way) == (Stage::Coming, Way::New)
            && let Some(given) = &mut state.given
        {
            given.written.get_or_insert_with(|| address.into());
        }
        match scheme(address).as_str() {
            "http" | "https" => true,
            "about" => {
                let page = address.split(['#', '?']).next();
                matches!(page, Some("about:blank" | "about:srcdoc"))
            }
            // What a page has made itself, in a frame of its own.
            "data" | "blob" => place != Place::Page,
            // HTML of the application. If the page or the user asks for it once more,
            // nothing happens. From the history it only comes if the engine has kept it.
            _ if address.starts_with(HTML) => match way {
                Way::New => place != Place::Frame && state.has_html(address),
                Way::History => place != Place::Frame,
                Way::Again => false,
            },
            _ => false,
        }
    }

    /// The page wanted to go to an address to which it may not.
    pub fn refused(&self, address: &str) {
        if !address.starts_with(HTML) {
            let address = short(address);
            self.failed(&format!(
                "{address} is not shown here, only pages with http:// or https://"
            ));
        }
    }

    /// What was asked for is a file, or nothing that the engine can show.
    pub fn is_file(&self, address: &str) {
        let address = short(address);
        self.failed(&format!(
            "{address} is a file to download, which is not done here"
        ));
    }

    /// The answer has no page in it, which is only of interest to who has asked for one.
    pub fn is_nothing(&self) {
        self.never_comes("There is no page at");
    }

    /// Somebody has stopped it, which is only of interest if nothing is there now.
    pub fn stopped(&self) {
        self.never_comes("Somebody has stopped the way to");
    }

    fn never_comes(&self, why: &str) {
        let coming = {
            let state = self.0.state.borrow();
            (state.stage == Stage::Coming).then(|| short(&state.address))
        };
        if let Some(address) = coming {
            self.failed(&format!("{why} {address}"));
        }
    }

    /// Where the engine wanted to go is not reached. If that was given by the application,
    /// nothing is shown, and it can be given again. Else the page stays.
    pub fn failed(&self, why: &str) {
        let stage = self.0.state.borrow().stage;
        match stage {
            Stage::Coming => {
                let mut state = self.0.state.borrow_mut();
                state.stage = Stage::Nothing;
                state.messages = Messages::Closed;
                state.waiting.clear();
            }
            // Its beginning has come and has not even said where it is.
            Stage::Arrived => return self.0.take_away(why),
            Stage::There | Stage::Nothing => {}
        }
        self.0.tell(Told::Error(why.into()));
    }

    /// The engine is on its way to another page.
    pub fn goes(&self) {
        let mut state = self.0.state.borrow_mut();
        state.is_going = true;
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

    /// Another page is there, and none of its scripts has run yet. The engine says that this
    /// is its address, which is only believed if the page says so too.
    pub fn arrived(&self, claimed: &str) {
        let is_wanted = {
            let mut state = self.0.state.borrow_mut();
            // The first is what was given, or where that leads. Whatever has brought another
            // one, it is not the HTML that was given.
            if state.stage != Stage::Coming {
                state.messages = Messages::Closed;
                state.waiting.clear();
                state.is_html = false;
            }
            let is_first = state.stage == Stage::Coming;
            if let Some(given) = &mut state.given {
                let written = given.written.as_deref().unwrap_or_default();
                let is_led = given.is_led || is_made_safe(page_of(written), page_of(claimed));
                given.is_answered = is_first && is_led;
            }
            state.claimed = claimed.into();
            (state.is_going, state.is_asked) = (false, false);
            // After an error nothing is on its way any more.
            std::mem::replace(&mut state.stage, Stage::Arrived) != Stage::Nothing
        };
        // It is older than this page.
        self.0.drop_told(&Told::Address(String::new()));
        if !is_wanted {
            self.0.take_away("A page has come after an error");
        }
    }

    /// All of the page is there, or of the one that stays.
    pub fn finished(&self) {
        // Its script would have run by now.
        if self.0.state.borrow().stage == Stage::Arrived {
            self.0.take_away(LOST);
        }
    }

    /// A page says where it is, which no script of a page can do. The engine may be at another
    /// one by now, so it counts only if it is the answer to what the engine has told.
    fn is_at(&self, here: &str, is_first_word: bool) {
        let messages = {
            let mut state = self.0.state.borrow_mut();
            if !is_first_word {
                state.is_asked = false;
            }
            match state.stage {
                Stage::Arrived if is_first_word => {
                    let is_shown = is_web(here) || here.starts_with(HTML) || host(here) == BLANK;
                    if !is_shown || host(here) != host(&state.claimed) {
                        drop(state);
                        return self.0.take_away(LOST);
                    }
                    // For the answer to an address that was given, it has to be certain.
                    if !is_web(here) || page_of(here) != page_of(&state.claimed) {
                        state.has_gone_on();
                    }
                    match std::mem::take(&mut state.messages) {
                        Messages::Coming(html) if html == here => Messages::Shown(html),
                        _ => Messages::Closed,
                    }
                }
                // It has another address, or has written another page over itself.
                Stage::There if is_same_origin(here, &state.here) => {
                    state.has_gone_on();
                    std::mem::take(&mut state.messages)
                }
                _ => return,
            }
        };
        let address = match here.starts_with(HTML) {
            true => "",
            false => here,
        };
        let is_news = {
            let mut state = self.0.state.borrow_mut();
            if matches!(messages, Messages::Closed) {
                state.waiting.clear();
            }
            state.messages = messages;
            state.stage = Stage::There;
            state.here = here.into();
            state.address = address.into();
            state.known != address
        };
        self.0.drop_told(&Told::Address(String::new()));
        if is_news {
            self.0.tell(Told::Address(address.into()));
        }
    }

    /// The engine has another address without another page. It may only want to go there, so
    /// the page is asked.
    pub fn changed(&self) {
        let is_asked = {
            let mut state = self.0.state.borrow_mut();
            state.has_gone_on();
            std::mem::replace(&mut state.is_asked, true)
        };
        if !is_asked {
            self.0.view.run(ASK);
        }
    }

    pub fn titled(&self, title: &str) {
        self.0.titled(title);
    }

    /// The process of the page has ended, of which the engine may still show a picture.
    pub fn crashed(&self) {
        self.0.take_away("The page has ended unexpectedly");
    }

    /// The user wants a page in a window of its own.
    pub fn wants_window(&self, address: &str) {
        // The application may hand it to another program, which would open anything.
        if is_web(address) {
            self.0.tell(Told::NewWindow(address.into()));
        }
    }

    /// The user has clicked in the page, typed, or dropped something into it.
    pub fn used(&self) {
        let mut state = self.0.state.borrow_mut();
        (state.errors, state.windows) = (0, 0);
    }

    /// A script of the library in the page tells something.
    pub fn heard(&self, message: &str) {
        let Ok(parts) = serde_json::from_str::<Vec<Option<String>>>(message) else {
            return;
        };
        match parts.as_slice() {
            [Some(what), Some(here)] if what == "here" => self.is_at(here, true),
            [Some(what), Some(here)] if what == "moved" => self.is_at(here, false),
            [Some(what), Some(html), text] if what == "html" => {
                self.says(html, text.as_deref());
            }
            _ => {}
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

/// What goes to the application.
impl Page {
    /// Gives the function for an event, which also gets what was kept for it.
    pub fn hear(&self, tell: impl Fn(&Tells) -> &Tell, function: Box<dyn Fn(String)>) {
        tell(&self.tells).replace(Some(function.into()));
        self.wake();
    }

    fn titled(&self, title: &str) {
        // GTK ends a text at the first NUL.
        let title = title.split('\0').next().unwrap_or_default();
        let title: String = title.chars().take(TITLE).collect();
        self.drop_told(&Told::Title(String::new()));
        if self.state.borrow().title != title {
            self.tell(Told::Title(title));
        }
    }

    /// Forgets what waits of the same kind, as there is something newer.
    fn drop_told(&self, kind: &Told) {
        self.told.borrow_mut().retain(|one| !same(one, kind));
    }

    fn tell(&self, told: Told) {
        {
            let mut state = self.state.borrow_mut();
            let count = match told {
                Told::Error(_) => Some(&mut state.errors),
                Told::NewWindow(_) => Some(&mut state.windows),
                _ => None,
            };
            if let Some(count) = count {
                if *count == LIMIT {
                    return;
                }
                *count += 1;
            }
        }
        self.told.borrow_mut().push_back(told);
        self.wake();
    }

    /// Has the loop come back here, as nobody is called while the application calls.
    fn wake(&self) {
        let is_due = {
            let told = self.told.borrow();
            let mut told = told.iter();
            told.any(|one| !one.is_replaced() || !self.is_resting.get())
        };
        if is_due && !self.is_waking.replace(true) {
            self.later(Duration::ZERO, |page| {
                page.is_waking.set(false);
                page.give();
            });
        }
    }

    fn later(&self, after: Duration, run: impl FnOnce(&Page) + 'static) {
        let page = self.me.clone();
        self.view.later(after, move || {
            if let Some(page) = page.upgrade() {
                run(&page);
            }
        });
    }

    /// An address or a title was told.
    fn rest(&self) {
        if !self.is_resting.replace(true) {
            self.later(REST, |page| {
                page.is_resting.set(false);
                page.wake();
            });
        }
    }

    fn give(&self) {
        let number = self.number.get();
        let mut kept = VecDeque::new();
        let is_resting = self.is_resting.get();
        // What is told meanwhile comes with the next turn of the loop.
        for told in self.told.take() {
            if is_resting && told.is_replaced() {
                kept.push_back(told);
                continue;
            }
            let tell = match &told {
                Told::Address(_) => &self.tells.address,
                Told::Title(_) => &self.tells.title,
                Told::Error(_) => &self.tells.error,
                Told::NewWindow(_) => &self.tells.new_window,
                Told::Message(_) => &self.tells.message,
            };
            let Some(tell) = tell.borrow().clone() else {
                let is_same = |one: &Told| same(one, &told);
                if kept.iter().filter(|one| is_same(one)).count() == KEPT {
                    let oldest = kept.iter().position(is_same);
                    oldest.and_then(|oldest| kept.remove(oldest));
                }
                kept.push_back(told);
                continue;
            };
            if told.is_replaced() {
                self.rest();
            }
            match &told {
                Told::Address(address) => self.state.borrow_mut().known.clone_from(address),
                Told::Title(title) => self.state.borrow_mut().title.clone_from(title),
                _ => {}
            }
            let (Told::Address(text)
            | Told::Title(text)
            | Told::Error(text)
            | Told::NewWindow(text)
            | Told::Message(text)) = told;
            tell(text);
            // The application has given something, so all of this is of a view before.
            if self.number.get() != number {
                return;
            }
        }
        let mut told = self.told.borrow_mut();
        // Of an address and a title only the newest is told, also if it came just now.
        kept.retain(|one: &Told| !one.is_replaced() || !told.iter().any(|new| same(one, new)));
        kept.append(&mut told);
        *told = kept;
    }
}
