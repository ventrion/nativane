//! The rules, which are the same with every engine: what a page may do, what the
//! application hears of it, and what `address` and `html` mean while the user goes from
//! page to page. The engine asks [`Page::allows`] before it goes anywhere, and tells what
//! has happened. Whoever changes something here changes a boundary of security: a page can
//! be written by anybody.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::hash::{BuildHasher, RandomState};
use std::rc::{Rc, Weak};

use crate::library::Error;
use crate::view::View;

/// HTML of the application has an address of its own, another one each time that it is
/// loaded. Nobody else can load such an address, so a page that has it is that HTML.
const HTML: &str = "nativane-html://";
/// How much is kept of each event for a function that has not been given yet.
const KEPT: usize = 100;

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

/// The addresses in the history of the engine, in which HTML of the application may be
/// missing. The nearest comes first.
#[derive(Default)]
pub struct History {
    pub back: Vec<String>,
    pub now: Option<String>,
    pub forward: Vec<String>,
}

/// What was given last by the application, for as long as it holds.
#[derive(Clone, Debug, Default, PartialEq)]
enum Given {
    /// Nothing, or the user has gone on from it.
    #[default]
    Nothing,
    /// An address, with all that it leads to by itself.
    Address(String),
    Html,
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

#[derive(Default)]
struct State {
    /// The property: what the application has given last, or was told.
    address: String,
    /// The property. It stays while the user looks at other pages.
    html: String,
    given: Given,
    /// Whether HTML was given later than an address.
    is_html: bool,
    /// The address that was given is on its way.
    is_loading: bool,
    /// The page with the address is not there, as it could not be loaded or has ended.
    has_failed: bool,
    /// The user has done something with the page that was given.
    is_used: bool,
    /// What is shown is not in the history: HTML, or nothing.
    is_aside: bool,
    messages: Messages,
    /// What the application has sent before the script was there.
    waiting: Vec<String>,
    /// The address of an empty page that is on its way.
    empty: Option<String>,
    title: String,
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

/// The page of one view.
pub struct Page {
    pub view: View,
    me: Weak<Page>,
    state: RefCell<State>,
    tells: Tells,
    told: RefCell<VecDeque<Told>>,
    /// The loop will come back for what was told.
    is_waking: Cell<bool>,
}

fn scheme(address: &str) -> String {
    let scheme = address.split_once(':').map_or("", |(scheme, _)| scheme);
    scheme.to_ascii_lowercase()
}

/// Whether it is an address of the web.
fn is_web(address: &str) -> bool {
    matches!(scheme(address).as_str(), "http" | "https")
}

/// An address as a text for people, who do not want to see thousands of characters.
fn short(address: &str) -> String {
    match address.char_indices().nth(120) {
        Some((end, _)) => format!("{}…", &address[..end]),
        None => address.to_owned(),
    }
}

/// An address that the application or an agent has given.
fn checked(address: &str) -> Result<&str, Error> {
    match is_web(address) {
        true => Ok(address),
        false => Err(Error::Value(format!(
            "{:?} is no address of a page: it has to begin with http:// or https://",
            short(address)
        ))),
    }
}

/// An address for HTML that nobody has or can guess.
fn html_address() -> String {
    // Its keys are from the system for each thread, and others each time.
    let random = || RandomState::new().hash_one(HTML);
    format!("{HTML}{:016x}{:016x}/", random(), random())
}

/// The scripts for the HTML with this address, in which nothing has to be escaped for a
/// string of JavaScript.
fn scripts(html: &str) -> Scripts {
    let fill = |script: &str| script.replace("PAGE", &format!("\"{html}\""));
    Scripts {
        page: fill(include_str!("page.js")),
        bridge: fill(include_str!("bridge.js")),
    }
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
            state: RefCell::default(),
            tells: Tells::default(),
            told: RefCell::default(),
            is_waking: Cell::default(),
        });
        page.view.connect(&page.me);
        Ok(page)
    }

    // ------------------------------------------------- of the application -----

    /// The property `address`.
    pub fn set_address(&self, address: &str) -> Result<(), Error> {
        let is_there = {
            let state = self.state.borrow();
            let is_there = state.address == address && !state.has_failed;
            // Or the page to which it has led.
            is_there || state.given == Given::Address(address.into())
        };
        if is_there {
            return Ok(());
        }
        if address.is_empty() {
            self.state.borrow_mut().is_html = false;
            self.clear();
        } else {
            self.load(checked(address)?);
        }
        Ok(())
    }

    fn load(&self, address: &str) {
        self.forget_address();
        {
            let mut state = self.state.borrow_mut();
            state.address = address.into();
            state.given = Given::Address(address.into());
            state.is_html = false;
            state.is_loading = true;
            state.has_failed = false;
            state.is_used = false;
            state.messages = Messages::Closed;
            state.waiting.clear();
            state.empty = None;
        }
        self.view.load(address);
    }

    /// Nobody was told yet where the user has gone, and the application gives something
    /// newer.
    fn forget_address(&self) {
        let mut told = self.told.borrow_mut();
        told.retain(|one| !matches!(one, Told::Address(_)));
    }

    /// Shows nothing.
    fn clear(&self) {
        self.forget_address();
        let html = html_address();
        {
            let mut state = self.state.borrow_mut();
            state.address.clear();
            state.given = Given::Nothing;
            state.is_loading = false;
            state.has_failed = false;
            state.messages = Messages::Closed;
            state.waiting.clear();
            state.empty = Some(html.clone());
        }
        self.view.load_html("", &html, None);
    }

    /// The property `html`.
    pub fn set_html(&self, html: &str) -> Result<(), Error> {
        {
            let mut state = self.state.borrow_mut();
            let is_given = state.given == Given::Html;
            if is_given && state.html == html && !state.has_failed {
                return Ok(());
            }
            // The value that it begins with takes no page away.
            if html.is_empty() && !is_given {
                state.html.clear();
                return Ok(());
            }
            state.html = html.into();
        }
        self.show_html();
        Ok(())
    }

    /// Shows the HTML of the application. Only this opens the way for messages.
    fn show_html(&self) {
        self.forget_address();
        let address = html_address();
        let html = {
            let mut state = self.state.borrow_mut();
            state.address.clear();
            state.given = Given::Html;
            state.is_html = true;
            state.is_loading = false;
            state.has_failed = false;
            state.messages = Messages::Coming(address.clone());
            state.waiting.clear();
            state.empty = None;
            state.html.clone()
        };
        let scripts = scripts(&address);
        self.view.load_html(&html, &address, Some(scripts));
    }

    /// Goes to the nearest page before the one that is shown. HTML of the application is
    /// left out: it would come back without the application, and so without messages.
    pub fn back(&self) {
        let History { back, now, .. } = self.view.history();
        let is_aside = self.state.borrow().is_aside;
        // What is in the history now is the page before HTML, which is not in it.
        let now = now.filter(|_| is_aside).map(|now| (0, now));
        let back = back.into_iter().enumerate();
        let back = back.map(|(place, address)| (-(place as i32) - 1, address));
        self.go(now.into_iter().chain(back));
    }

    pub fn forward(&self) {
        let forward = self.view.history().forward.into_iter().enumerate();
        self.go(forward.map(|(place, address)| (place as i32 + 1, address)));
    }

    fn go(&self, mut places: impl Iterator<Item = (i32, String)>) {
        if let Some((place, _)) = places.find(|(_, address)| !address.starts_with(HTML)) {
            self.used();
            self.view.go(place);
        }
    }

    pub fn reload(&self) {
        let (is_html, failed) = {
            let state = self.state.borrow();
            let has_failed = state.has_failed && !state.address.is_empty();
            let failed = has_failed.then(|| state.address.clone());
            (state.given == Given::Html, failed)
        };
        match failed {
            // Given once more, as the engine does not have it.
            _ if is_html => self.show_html(),
            Some(address) => self.load(&address),
            None => self.view.reload(),
        }
    }

    pub fn send(&self, text: &str) -> Result<(), Error> {
        let script = {
            let mut state = self.state.borrow_mut();
            if !state.is_html {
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

    /// What the user does to go to an address.
    pub fn enter(&self, address: &str) -> Result<(), Error> {
        let address = checked(address)?;
        self.used();
        self.view.load(address);
        Ok(())
    }

    // ------------------------------------------------------ of the engine -----

    /// Whether the engine may go to an address.
    pub fn allows(&self, address: &str, way: Way, place: Place) -> bool {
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
            _ if address.starts_with(HTML) => {
                place != Place::Frame && (way == Way::History || self.is_html(address))
            }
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

    /// Whether this is the HTML that is about to be shown, or a place in the one that is.
    fn is_html(&self, address: &str) -> bool {
        let state = self.state.borrow();
        match &state.messages {
            Messages::Coming(html) => address == html,
            Messages::Shown(html) | Messages::Open(html) => {
                let place = address.strip_prefix(html.as_str());
                place.is_some_and(|place| place.starts_with('#'))
            }
            Messages::Closed => state.empty.as_deref() == Some(address),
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
    pub fn is_nothing(&self, address: &str) {
        if self.state.borrow().is_loading {
            self.failed(&format!("There is no page at {}", short(address)));
        }
    }

    /// Another page is there, and none of its scripts has run yet. `is_asked` is whether the
    /// engine was told to go there, or was led there from that. A page can go elsewhere
    /// while what the application has given is on its way, which then never comes.
    pub fn arrived(&self, address: &str, is_asked: bool) {
        {
            let mut state = self.state.borrow_mut();
            state.is_aside = address.starts_with(HTML);
            if state.empty.as_deref() == Some(address) {
                state.empty = None;
                return;
            }
            // An empty page or HTML of before, in place of which something else was given
            // while it was on its way.
            if state.is_aside && state.is_loading {
                return;
            }
            match std::mem::take(&mut state.messages) {
                Messages::Coming(html) if html == address => {
                    state.messages = Messages::Shown(html);
                }
                // This one was on its way before the HTML was given.
                Messages::Coming(html) => state.messages = Messages::Coming(html),
                // Whatever has brought it, it is not the HTML that was given.
                Messages::Closed | Messages::Shown(_) | Messages::Open(_) => {
                    state.waiting.clear();
                    let holds = match std::mem::take(&mut state.is_loading) {
                        true => is_asked,
                        false => !state.is_used && state.given != Given::Html,
                    };
                    if !holds {
                        state.given = Given::Nothing;
                    }
                    state.is_used = false;
                    state.has_failed = false;
                }
            }
        }
        self.shows(address);
    }

    /// The page is the same, and has another address.
    pub fn moved(&self, address: &str) {
        let is_going = {
            let state = self.state.borrow();
            state.is_loading || matches!(state.messages, Messages::Coming(_))
        };
        // Else that of a page which is about to go would be told.
        if !is_going {
            self.shows(address);
        }
    }

    fn shows(&self, address: &str) {
        let address = match address.starts_with(HTML) {
            true => "",
            false => address,
        };
        let is_new = {
            let mut state = self.state.borrow_mut();
            // Without a page the address is still the one that was asked for.
            let is_new = state.address != address && !state.has_failed;
            if is_new {
                state.address = address.into();
            }
            is_new
        };
        if is_new {
            self.tell(Told::Address(address.into()));
        }
    }

    pub fn titled(&self, title: &str) {
        let is_new = self.state.borrow().title != title;
        if is_new {
            self.state.borrow_mut().title = title.into();
            self.tell(Told::Title(title.into()));
        }
    }

    /// Where the engine wanted to go is not reached. If the application has given that, an
    /// empty page is shown, and not the one before under the address of another.
    pub fn failed(&self, why: &str) {
        self.tell(Told::Error(why.into()));
        let given = {
            let state = self.state.borrow();
            state.is_loading.then(|| state.address.clone())
        };
        if let Some(address) = given {
            self.clear();
            let mut state = self.state.borrow_mut();
            state.address = address;
            state.has_failed = true;
        }
    }

    /// The process of the page has ended.
    pub fn crashed(&self) {
        {
            let mut state = self.state.borrow_mut();
            state.messages = Messages::Closed;
            state.waiting.clear();
            state.is_loading = false;
            state.has_failed = true;
            if state.given != Given::Html {
                state.given = Given::Nothing;
            }
        }
        self.tell(Told::Error("The page has ended unexpectedly".into()));
    }

    /// The user wants a page in a window of its own.
    pub fn wants_window(&self, address: &str) {
        // The application may hand it to another program, which would open anything.
        if is_web(address) {
            self.tell(Told::NewWindow(address.into()));
        }
    }

    /// The user has clicked in the page, or typed. From here on, where it goes is what the
    /// user wants. Before that, a page that leads to another one by itself belongs to the
    /// address that was given, or the two would take turns without end.
    pub fn used(&self) {
        self.state.borrow_mut().is_used = true;
    }

    /// `bridge.js` tells something.
    pub fn heard(&self, message: &str) {
        let Ok((from, text)) = serde_json::from_str::<(String, Option<String>)>(message) else {
            return;
        };
        let mut waiting = Vec::new();
        {
            let mut state = self.state.borrow_mut();
            match &state.messages {
                Messages::Shown(html) if *html == from && text.is_none() => {
                    state.messages = Messages::Open(from.clone());
                    waiting = std::mem::take(&mut state.waiting);
                }
                Messages::Open(html) if *html == from => {}
                _ => return,
            }
        }
        for text in waiting {
            self.view.run(&receive(&from, &text));
        }
        if let Some(text) = text {
            self.tell(Told::Message(text));
        }
    }

    // ------------------------------------------------ to the application -----

    /// Gives the function for an event, which also gets what was kept for it.
    pub fn hear(&self, tell: impl Fn(&Tells) -> &Tell, function: Box<dyn Fn(String)>) {
        tell(&self.tells).replace(Some(function.into()));
        self.wake();
    }

    fn tell(&self, told: Told) {
        {
            let mut all = self.told.borrow_mut();
            // Of these only the last is of use, and a page can change them without end.
            if matches!(told, Told::Address(_) | Told::Title(_)) {
                let kind = std::mem::discriminant(&told);
                all.retain(|one| std::mem::discriminant(one) != kind);
            }
            all.push_back(told);
        }
        self.wake();
    }

    /// Has the loop come back here, as nobody is called while the application calls.
    fn wake(&self) {
        if self.told.borrow().is_empty() || self.is_waking.replace(true) {
            return;
        }
        let page = self.me.clone();
        self.view.later(move || {
            if let Some(page) = page.upgrade() {
                page.is_waking.set(false);
                page.give();
            }
        });
    }

    fn give(&self) {
        let mut kept = VecDeque::new();
        // What is told meanwhile comes with the next turn of the loop.
        for told in self.told.take() {
            let tell = match &told {
                Told::Address(_) => &self.tells.address,
                Told::Title(_) => &self.tells.title,
                Told::Error(_) => &self.tells.error,
                Told::NewWindow(_) => &self.tells.new_window,
                Told::Message(_) => &self.tells.message,
            };
            let Some(tell) = tell.borrow().clone() else {
                let kind = std::mem::discriminant(&told);
                let is_same = |one: &Told| std::mem::discriminant(one) == kind;
                if kept.iter().filter(|one| is_same(one)).count() == KEPT {
                    let oldest = kept.iter().position(is_same);
                    oldest.and_then(|oldest| kept.remove(oldest));
                }
                kept.push_back(told);
                continue;
            };
            let (Told::Address(text)
            | Told::Title(text)
            | Told::Error(text)
            | Told::NewWindow(text)
            | Told::Message(text)) = told;
            tell(text);
        }
        let mut told = self.told.borrow_mut();
        kept.append(&mut told);
        *told = kept;
    }
}
