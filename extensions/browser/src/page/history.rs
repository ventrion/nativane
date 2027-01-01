//! Where `back` and `forward` lead, which the library does itself: each time the address is
//! loaded again, in a view of its own. So no page comes back that an engine has kept.

use std::collections::VecDeque;
use std::time::Duration;

use super::address::{HTML, short};
use super::{AGAIN, KEPT, Page, TIMES};

/// The other addresses in the history of the engine, which begins with what the application
/// has given last. The nearest comes first.
#[derive(Default)]
pub struct History {
    pub back: Vec<String>,
    pub forward: Vec<String>,
}

/// Whether this was so often in [`AGAIN`], or notes that it is once more.
pub fn is_once_more_too_often(times: &mut VecDeque<Duration>, now: Duration) -> bool {
    times.retain(|time| now.saturating_sub(*time) < AGAIN);
    let is_too_often = times.len() >= TIMES;
    if !is_too_often {
        times.push_back(now);
    }
    is_too_often
}

impl Page {
    /// Where `back` and `forward` lead from here. HTML of the application is left out: it
    /// would come back without the application, and so without messages.
    pub(super) fn history(&self) -> History {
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
    pub(super) fn history_after(&self, next: &str) -> History {
        let mut back = self.history().back;
        let here = self.state.borrow().address.clone();
        if !here.is_empty() && here != next && back.first() != Some(&here) {
            back.insert(0, here);
        }
        let forward = Vec::new();
        History { back, forward }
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

    /// The user has gone back or forward in the list of the engine, or the page has. Where
    /// that leads is the nearest entry with this address.
    pub(super) fn step(&self, address: &str) {
        let is_used = self.state.borrow().is_used;
        let now = self.view.now();
        if !is_used && is_once_more_too_often(&mut self.state.borrow_mut().steps, now) {
            let (address, seconds) = (short(address), AGAIN.as_secs());
            return self.take_away(&format!(
                "A page has gone back or forward by itself {TIMES} times in {seconds} seconds, \
                 now to {address}"
            ));
        }
        let History { back, forward } = self.history();
        let place = |all: &[String]| all.iter().position(|one| one == address);
        let (behind, ahead) = (place(&back), place(&forward));
        // What lies between is then on the other side.
        let far = |mut all: Vec<String>, mut other: Vec<String>, place: usize| {
            let rest = all.split_off(place);
            let here = self.state.borrow().address.clone();
            other.splice(
                0..0,
                all.into_iter()
                    .rev()
                    .chain((!here.is_empty()).then_some(here)),
            );
            (rest.into_iter().skip(1).collect(), other)
        };
        let history = match (behind, ahead) {
            (Some(place), ahead) if ahead.is_none_or(|ahead| place <= ahead) => {
                let (back, forward) = far(back, forward, place);
                History { back, forward }
            }
            (_, Some(place)) => {
                let (forward, back) = far(forward, back, place);
                History { back, forward }
            }
            _ => History { back, forward },
        };
        self.show_address(address, history);
    }
}
