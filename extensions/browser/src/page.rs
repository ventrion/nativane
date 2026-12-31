//! The rules, which are the same with every engine: what a page may do, what the
//! application hears of it, and what `address` and `html` mean while the user goes from
//! page to page. The engine asks [`Page::allows`] before it goes anywhere, and tells what
//! has happened. Whoever changes something here changes a boundary of security: a page can
//! be written by anybody.
//!
//! **Whatever the application gives takes the page before away at once.** A page can hold up
//! where its own view goes: it stops the load, goes elsewhere without end, or is busy. So
//! none is ever asked to make room. All that the application does ends in [`Page::show`],
//! which gives up the view of the engine with its process and begins with a new one, in
//! which there is no page yet that could do anything. What is given is the first that this
//! view loads, and the only thing that it is told to load. Until it is there, or if it never
//! comes, nothing is shown.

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
/// How much is kept of each event for a function that has not been given yet, and how many
/// addresses for `back`.
const KEPT: usize = 100;
/// How many errors and how many new windows a page can cause until the user does something
/// in it, or the application gives something.
const LIMIT: usize = 10;
/// How long nothing is told of an address or a title after the last ones. Then comes the
/// newest.
const REST: Duration = Duration::from_millis(100);
/// How soon after an address was told the one that was given before undoes it. Later it is a
/// new wish of the application.
const UNDO: Duration = Duration::from_secs(1);
/// The characters of a title that are told.
const TITLE: usize = 1000;
/// The characters of a message in each direction, as JavaScript counts them.
const MESSAGE: usize = 10_000_000;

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

/// What the view shows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Stage {
    /// Nothing, as nothing was given, or it could not be loaded or has ended.
    #[default]
    Nothing,
    /// Nothing yet: what was given is on its way.
    Coming,
    /// A page.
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

#[derive(Default)]
struct State {
    /// The property: what the application has given last, or was told.
    address: String,
    /// The property. It stays while the user looks at other pages.
    html: String,
    given: Given,
    /// Whether HTML was given later than an address.
    is_html: bool,
    stage: Stage,
    /// The user has done something with the page that was given.
    is_used: bool,
    messages: Messages,
    /// What the application has sent before the script was there.
    waiting: Vec<String>,
    /// Where `back` and `forward` lead from what was given last.
    history: History,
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

/// The page of one view.
pub struct Page {
    pub view: View,
    me: Weak<Page>,
    state: RefCell<State>,
    tells: Tells,
    told: RefCell<VecDeque<Told>>,
    /// The loop will come back for what was told.
    is_waking: Cell<bool>,
    /// An address or a title was told just now.
    is_resting: Cell<bool>,
    /// How often an address was told, and the last one that can still be undone.
    addresses: Cell<u32>,
    undoable: Cell<Option<u32>>,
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
            state: RefCell::default(),
            tells: Tells::default(),
            told: RefCell::default(),
            is_waking: Cell::default(),
            is_resting: Cell::default(),
            addresses: Cell::default(),
            undoable: Cell::default(),
        });
        page.view.connect(&page.me);
        Ok(page)
    }

    // ------------------------------------------------- of the application -----

    /// Takes away whatever is there and shows this instead: the only way to do either. See
    /// the beginning of this file. `history` is what `back` and `forward` lead to then.
    fn show(&self, what: Show<'_>, given: Given, address: &str, history: History) {
        // Nobody was told yet where the user has gone, and this is newer.
        let mut told = self.told.borrow_mut();
        told.retain(|one| !matches!(one, Told::Address(_)));
        drop(told);
        {
            let mut state = self.state.borrow_mut();
            state.address = address.into();
            state.given = given;
            state.stage = match what {
                Show::Nothing => Stage::Nothing,
                _ => Stage::Coming,
            };
            state.is_used = false;
            state.messages = match &what {
                Show::Html(_, address, _) => Messages::Coming((*address).into()),
                _ => Messages::Closed,
            };
            state.waiting.clear();
            state.history = history;
            (state.errors, state.windows) = (0, 0);
        }
        self.view.show(what);
        self.titled("");
    }

    fn show_address(&self, address: &str, history: History) {
        let given = Given::Address(address.into());
        self.show(Show::Address(address), given, address, history);
    }

    /// Shows the HTML of the application. Only this opens the way for messages.
    fn show_html(&self) {
        let address = html_address();
        let html = self.state.borrow().html.clone();
        let what = Show::Html(&html, &address, scripts(&address));
        self.show(what, Given::Html, "", self.history_after(""));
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

    /// The property `address`.
    pub fn set_address(&self, address: &str) -> Result<(), Error> {
        let (is_there, is_undone) = {
            let state = self.state.borrow();
            let is_shown = state.stage != Stage::Nothing || address.is_empty();
            // Where a page has gone by itself is not undone, or the two would take turns
            // without end.
            let is_given = state.given == Given::Address(address.into());
            (
                is_shown && state.address == address,
                is_given && self.undoable.get().is_some(),
            )
        };
        if is_there || is_undone {
            return Ok(());
        }
        if address.is_empty() {
            let history = self.history_after("");
            self.show(Show::Nothing, Given::Nothing, "", history);
        } else {
            let address = checked(address)?;
            self.show_address(address, self.history_after(address));
        }
        self.state.borrow_mut().is_html = false;
        Ok(())
    }

    /// The property `html`.
    pub fn set_html(&self, html: &str) -> Result<(), Error> {
        {
            let mut state = self.state.borrow_mut();
            let is_given = state.given == Given::Html;
            if is_given && state.html == html && state.stage != Stage::Nothing {
                return Ok(());
            }
            state.html = html.into();
            // The value that it begins with takes no page away.
            if html.is_empty() && !is_given {
                return Ok(());
            }
            state.is_html = true;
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
    /// `behind`.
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
        // The application did not give it, so it hears of it.
        self.tell(Told::Address(address));
    }

    pub fn reload(&self) {
        let (is_html, address) = {
            let state = self.state.borrow();
            (state.given == Given::Html, state.address.clone())
        };
        if is_html {
            self.show_html();
        } else if !address.is_empty() {
            self.show_address(&address, self.history());
        }
    }

    pub fn send(&self, text: &str) -> Result<(), Error> {
        if is_too_long(text) {
            let why = format!("a message has at most {MESSAGE} characters");
            return Err(Error::Value(why));
        }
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
        self.show_address(address, self.history_after(address));
        self.tell(Told::Address(address.into()));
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
            _ if address.starts_with(HTML) => match way {
                Way::New => place != Place::Frame && self.is_html(address),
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

    /// Whether this is the HTML that is about to be shown, or a place in the one that is.
    fn is_html(&self, address: &str) -> bool {
        let state = self.state.borrow();
        match &state.messages {
            Messages::Coming(html) => address == html,
            Messages::Shown(html) | Messages::Open(html) => {
                let place = address.strip_prefix(html.as_str());
                place.is_some_and(|place| place.starts_with('#'))
            }
            Messages::Closed => false,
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
            let state = self.state.borrow();
            (state.stage == Stage::Coming).then(|| short(&state.address))
        };
        if let Some(address) = coming {
            self.failed(&format!("{why} {address}"));
        }
    }

    /// Another page is there, and none of its scripts has run yet.
    pub fn arrived(&self, address: &str) {
        {
            let mut state = self.state.borrow_mut();
            // The first is what was given, or where that leads.
            let is_first = std::mem::replace(&mut state.stage, Stage::There) == Stage::Coming;
            let is_used = std::mem::take(&mut state.is_used);
            state.messages = match std::mem::take(&mut state.messages) {
                Messages::Coming(html) if html == address => Messages::Shown(html),
                // Whatever has brought it, it is not the HTML that was given.
                _ => Messages::Closed,
            };
            if matches!(state.messages, Messages::Closed) {
                state.waiting.clear();
            }
            if !is_first && (is_used || state.given == Given::Html) {
                state.given = Given::Nothing;
            }
        }
        self.shows(address);
    }

    /// The page is the same, and has another address.
    pub fn moved(&self, address: &str) {
        // Else it is the one that is on its way.
        if self.state.borrow().stage == Stage::There {
            self.shows(address);
        }
    }

    fn shows(&self, address: &str) {
        let address = match address.starts_with(HTML) {
            true => "",
            false => address,
        };
        if self.state.borrow().address != address {
            self.state.borrow_mut().address = address.into();
            self.tell(Told::Address(address.into()));
        }
    }

    pub fn titled(&self, title: &str) {
        // GTK ends a text at the first NUL.
        let title = title.split('\0').next().unwrap_or_default();
        let title: String = title.chars().take(TITLE).collect();
        if self.state.borrow().title != title {
            self.state.borrow_mut().title.clone_from(&title);
            self.tell(Told::Title(title));
        }
    }

    /// Where the engine wanted to go is not reached. If that was given by the application,
    /// nothing is shown, and it can be given again. Else the page stays.
    pub fn failed(&self, why: &str) {
        {
            let mut state = self.state.borrow_mut();
            if state.stage == Stage::Coming {
                state.stage = Stage::Nothing;
                state.messages = Messages::Closed;
                state.waiting.clear();
            }
        }
        self.tell(Told::Error(why.into()));
    }

    /// The process of the page has ended, of which the engine may still show a picture.
    pub fn crashed(&self) {
        let (given, address) = {
            let state = self.state.borrow();
            let given = match state.given {
                Given::Html => Given::Html,
                _ => Given::Nothing,
            };
            (given, state.address.clone())
        };
        self.show(Show::Nothing, given, &address, self.history());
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
    /// address that was given.
    pub fn used(&self) {
        let mut state = self.state.borrow_mut();
        state.is_used = state.stage == Stage::There;
        (state.errors, state.windows) = (0, 0);
    }

    /// `bridge.js` tells something.
    pub fn heard(&self, message: &str) {
        let Ok((from, text)) = serde_json::from_str::<(String, Option<String>)>(message) else {
            return;
        };
        // `page.js` has said so to the HTML.
        if text.as_deref().is_some_and(is_too_long) {
            return;
        }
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
        {
            let mut all = self.told.borrow_mut();
            if told.is_replaced() {
                all.retain(|one| !same(one, &told));
            }
            all.push_back(told);
        }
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

    /// An address was told, which the application may undo.
    fn can_be_undone(&self) {
        let count = self.addresses.get().wrapping_add(1);
        self.addresses.set(count);
        self.undoable.set(Some(count));
        self.later(UNDO, move |page| {
            if page.undoable.get() == Some(count) {
                page.undoable.set(None);
            }
        });
    }

    fn give(&self) {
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
            if matches!(told, Told::Address(_)) {
                self.can_be_undone();
            }
            let (Told::Address(text)
            | Told::Title(text)
            | Told::Error(text)
            | Told::NewWindow(text)
            | Told::Message(text)) = told;
            tell(text);
        }
        let mut told = self.told.borrow_mut();
        // Of an address and a title only the newest is told, also if it came just now.
        kept.retain(|one: &Told| !one.is_replaced() || !told.iter().any(|new| same(one, new)));
        kept.append(&mut told);
        *told = kept;
    }
}
