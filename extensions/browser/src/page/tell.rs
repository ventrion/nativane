//! What the application hears of a page, and how much of it.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;

use super::{KEPT, Page};

/// How many errors and how many new windows a page can cause until the user does something
/// in it, or the application gives something.
const LIMIT: usize = 10;
/// How long nothing is told of an address or a title after the last ones. Then comes the
/// newest.
const REST: Duration = Duration::from_millis(100);
/// The characters of a title that are told.
const TITLE: usize = 1000;

/// What the application hears.
#[derive(Debug, PartialEq)]
pub enum Told {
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

/// What goes to the application.
impl Page {
    /// Gives the function for an event, which also gets what was kept for it.
    pub fn hear(&self, tell: impl Fn(&Tells) -> &Tell, function: Box<dyn Fn(String)>) {
        tell(&self.tells).replace(Some(function.into()));
        self.wake();
    }

    pub(super) fn titled(&self, title: &str) {
        // GTK ends a text at the first NUL.
        let title = title.split('\0').next().unwrap_or_default();
        let title: String = title.chars().take(TITLE).collect();
        self.drop_told(&Told::Title(String::new()));
        if self.state.borrow().title != title {
            self.tell(Told::Title(title));
        }
    }

    /// Whether an address waits to be told.
    pub(super) fn tells_address(&self) -> bool {
        let told = self.told.borrow();
        told.iter().any(|one| matches!(one, Told::Address(_)))
    }

    /// Tells where the page is.
    pub(super) fn tell_address(&self) {
        let address = self.state.borrow().address.clone();
        self.tell(Told::Address(address));
    }

    /// Forgets what waits of the same kind, as there is something newer.
    pub(super) fn drop_told(&self, kind: &Told) {
        self.told.borrow_mut().retain(|one| !same(one, kind));
    }

    pub(super) fn tell(&self, told: Told) {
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

    pub(super) fn later(&self, after: Duration, run: impl FnOnce(&Page) + 'static) {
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
            // A function that was called just now has run the loop, and the page has gone on.
            if let Told::Address(address) = &told
                && *address != self.state.borrow().address
            {
                continue;
            }
            if told.is_replaced() {
                self.rest();
            }
            match &told {
                Told::Address(address) => {
                    let mut state = self.state.borrow_mut();
                    state.events += 1;
                    state.is_given = false;
                    state.known.clone_from(address);
                }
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
