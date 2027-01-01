//! The rule, in random orders of all that can happen: a page is shown only once its address is
//! known and has been told, and nothing stays hidden without an end. It is looked at after
//! every single step. Pages may be silent, be busy, never finish, come without a permission or
//! in place of another, and the application may be slow. How a real engine keeps its part is
//! tried in `engine`.
//!
//! **What the rule does not rest on:** whether `is_done` in `page.rs` is right, which says that
//! an address that is given needs no load. It was wrong once: a page that had gone on and was
//! stopped counted as the address that had led there, which was not noted, so the page was seen
//! under that address. These orders find that, and with the repairs taken out in turn:
//!
//! | `is_done` | the address is noted with the answer | the rule |
//! |---|---|---|
//! | as it was | no | broken |
//! | repaired | no | broken, in fewer orders |
//! | as it was | yes | holds in all orders |
//! | always true once there is a view for something | yes | holds in all orders |
//! | repaired | yes | holds in all orders |
//!
//! So a mistake there costs a load, and shows no page under another address. Whoever changes
//! `takes`, `given` or `has_news` there tries this again.
#![cfg(all(feature = "nativane", not(feature = "widget")))]
#![allow(clippy::unwrap_used)]

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;
use std::time::Duration;

use nativane_browser::library::{Browser as _, Given};
use nativane_browser::platform::Browser;
use nativane_browser::view::{Seen, take_made};

const PAGES: [&str; 5] = [
    "https://bank.example/",
    "https://bank.example/pay",
    "https://evil.example/",
    "http://bank.example/",
    "https://bank.example:444/",
];

/// Always the same numbers (SplitMix64).
struct Random(u64);

impl Random {
    fn below(&mut self, end: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut next = self.0;
        next = (next ^ (next >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        next = (next ^ (next >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((next ^ (next >> 31)) >> 33) as usize % end
    }
}

/// Scheme, host and port, or nothing for HTML of the application.
fn origin(address: &str) -> String {
    match address.starts_with("nativane") || address.is_empty() {
        true => String::new(),
        false => address.split('/').take(3).collect::<Vec<_>>().join("/"),
    }
}

/// Gives an address. What the application takes for that of the page then is what the contract
/// of the answer says: this one, or the one that the last event has told.
fn gives(library: &Browser, address: &str, last: &RefCell<String>) -> String {
    match library.set_address(address).unwrap() {
        Given::Taken => address.into(),
        Given::Kept => last.borrow().clone(),
    }
}

#[test]
fn a_page_is_shown_only_once_its_address_was_told() {
    let mut random = Random(20_270_101);
    let mut kinds = BTreeMap::<&str, usize>::new();
    for sequence in 0..60_000 {
        let library = Browser::new().unwrap();
        let engine = take_made().pop().unwrap();
        // What waits for the application, what it was told last, and the errors.
        let events: Rc<RefCell<VecDeque<String>>> = Rc::default();
        let last: Rc<RefCell<String>> = Rc::default();
        let errors: Rc<RefCell<usize>> = Rc::default();
        let (tell, fail) = (Rc::clone(&events), Rc::clone(&errors));
        let tells = Rc::clone(&last);
        let tell = move |address: String| {
            tells.borrow_mut().clone_from(&address);
            tell.borrow_mut().push_back(address);
        };
        library.on_address(Box::new(tell)).unwrap();
        library
            .on_error(Box::new(move |_| *fail.borrow_mut() += 1))
            .unwrap();
        // What the application takes for the address of the page, and the address that it gives
        // again and again, as with a button for it.
        let mut believes = String::new();
        let mut own = PAGES[random.below(PAGES.len())];
        let (undoes, mut is_mute) = (random.below(4) == 0, false);
        let is_slow = random.below(4) == 0;
        let (mut steps, mut hidden_for, mut was_covered) = (Vec::new(), Duration::ZERO, false);
        // It begins with an address, as most applications do.
        if random.below(8) > 0 {
            believes = gives(&library, own, &last);
        }
        for _ in 0..8 + random.below(24) {
            let page = PAGES[random.below(PAGES.len())];
            let all = engine.views();
            let is_old = random.below(6) == 0;
            let view = match is_old {
                true => Rc::clone(&all[random.below(all.len())]),
                false => engine.view(),
            };
            let (views, before) = (all.len(), engine.view().seen());
            let mut time = Duration::ZERO;
            // Mostly what an honest page and application do next, or nearly nothing is shown.
            let what = match random.below(4) {
                0 => random.below(26),
                _ if !events.borrow().is_empty() && !(is_slow && random.below(4) > 0) => 25,
                // Some ways end after the permission.
                _ if view.permitted().is_some() && random.below(3) == 0 => 19,
                _ if view.permitted().is_some() => 9,
                _ if view.coming().is_some() => 5,
                _ if view.is_asked() => 13,
                1 => 25,
                _ => random.below(26),
            };
            let step = match what {
                0..=2 => {
                    // Mostly the one that it has given before, whatever has become of that.
                    let is_again = random.below(3) > 0;
                    if !is_again {
                        own = page;
                    }
                    believes = gives(&library, own, &last);
                    if is_again { "gives again" } else { "gives" }
                }
                3 => {
                    library.set_html("<p>One</p>").unwrap();
                    believes.clear();
                    "gives HTML"
                }
                4 => {
                    match random.below(4) {
                        0 => library.back().unwrap(),
                        1 => library.forward().unwrap(),
                        2 => library.reload().unwrap(),
                        _ => library.enter(page).unwrap(),
                    }
                    "goes"
                }
                5..=8 => match view.coming() {
                    Some(html) if html.starts_with("nativane") => {
                        view.commit_html();
                        "HTML comes"
                    }
                    Some(given) if random.below(4) > 0 => {
                        view.permit(&given);
                        "permission for what was given"
                    }
                    _ if view.coming().is_some() || view.has_page() => {
                        // By a link or a script, or the server leads there, also to others.
                        if view.has_page() && random.below(8) > 0 {
                            view.begin();
                        }
                        if random.below(2) == 0 {
                            view.redirect();
                        }
                        view.permit(page);
                        "permission"
                    }
                    _ => "nothing",
                },
                // Mostly the one that was permitted.
                9..=12 => match view.permitted() {
                    Some(address) if random.below(8) > 0 => {
                        view.commit(&address);
                        "comes"
                    }
                    _ if view.coming().is_some() || view.has_page() => {
                        view.commit(page);
                        "comes without a permission"
                    }
                    _ => "nothing",
                },
                13..=16 => match view.answer() {
                    true => "answers",
                    false => "nothing",
                },
                17 => {
                    // Of a page that is there already the last address is then kept.
                    is_mute |= view.answer_with(None);
                    "cannot answer"
                }
                18 => {
                    if view.has_page() && !view.address().starts_with("nativane") {
                        // Also back to the one that it had.
                        let place = ["", "#place"][random.below(2)];
                        view.push(&format!("{}/{place}", origin(&view.address())));
                    }
                    "has another address"
                }
                19 => {
                    match random.below(3) {
                        0 => view.fail("It has failed"),
                        1 => view.stop(),
                        _ => view.refuse("nativane-html://x/"),
                    }
                    "fails"
                }
                20 if random.below(3) == 0 => {
                    view.crash();
                    "crashes"
                }
                21 if view.has_page() && !is_old => {
                    engine.steps(page);
                    "steps"
                }
                22 => {
                    time = Duration::from_secs(1 + random.below(40) as u64);
                    engine.pass(time);
                    "time passes"
                }
                23 if random.below(4) == 0 => {
                    was_covered = true;
                    engine.cover(random.below(2) == 0);
                    "window"
                }
                _ => {
                    let event = events.borrow_mut().pop_front();
                    if let Some(address) = event {
                        believes = address;
                        // A signal that nobody changes, which is compared after the last.
                        if undoes && events.borrow().is_empty() && believes != own {
                            believes = gives(&library, own, &last);
                        }
                        library.address_heard().unwrap();
                        "handles"
                    } else {
                        time = Duration::from_millis(100);
                        engine.pass(time);
                        "turn"
                    }
                }
            };
            *kinds.entry(step).or_default() += 1;
            let old = if is_old { "(old) " } else { "" };
            let (now, told) = (engine.view().address(), events.borrow().len());
            steps.push(format!("{step} {old}{own}: has {now:?}, {told} wait"));

            let view = engine.view();
            let here = view.address();
            if view.seen() == Seen::Shown {
                *kinds.entry("is shown").or_default() += 1;
                hidden_for = Duration::ZERO;
                let is_right = view.has_page() && origin(&here) == origin(&believes);
                assert!(
                    is_right
                        && events
                            .borrow()
                            .iter()
                            .all(|one| origin(one) == origin(&here)),
                    "{sequence}: shown {here:?}, believed {believes:?}: {steps:#?}"
                );
            } else if before == Seen::Shown || engine.views().len() != views {
                hidden_for = Duration::ZERO;
            } else {
                hidden_for += time;
            }
            // An end for everything: one limit after the other, and the step of the clock.
            let is_under_way = view.coming().is_some() || view.has_page();
            assert!(
                !is_under_way || was_covered || hidden_for < Duration::from_secs(91 + 40),
                "{sequence}: hidden for {hidden_for:?}: {steps:#?}"
            );
        }
        engine.cover(false);
        // What is due is done now, and the page that it takes away is gone with the next turn.
        engine.idle();
        engine.idle();
        // All answer and handle what they have. What the application takes for the address is
        // then that of the page to the letter.
        if random.below(2) == 0 {
            for _ in 0..6 {
                engine.pass(Duration::from_millis(100));
                engine.view().answer();
                for address in events.take() {
                    believes = address;
                    library.address_heard().unwrap();
                }
            }
            let view = engine.view();
            if view.seen() == Seen::Shown && !is_mute {
                let here = Some(view.address()).filter(|one| !one.starts_with("nativane"));
                let here = here.unwrap_or_default();
                assert_eq!(believes, here, "{sequence}: {steps:#?}");
                *kinds.entry("is known to the letter").or_default() += 1;
            }
        }
        // In the end nothing is under way and hidden, and who was not shown has an error.
        let is_hidden = engine.view().seen() != Seen::Shown;
        let is_under_way = engine.view().coming().is_some() || engine.view().has_page();
        errors.take();
        for _ in 0..4 {
            engine.pass(Duration::from_secs(31));
        }
        let view = engine.view();
        if is_hidden && is_under_way {
            assert!(
                view.seen() == Seen::Hidden && !view.has_page(),
                "{steps:#?}"
            );
            assert!(*errors.borrow() > 0, "{sequence}: no error: {steps:#?}");
            *kinds.entry("is taken away").or_default() += 1;
        }
    }
    for kind in [
        "is shown",
        "is taken away",
        "is known to the letter",
        "steps",
        "handles",
        "gives again",
        "fails",
    ] {
        assert!(kinds[kind] > 5_000, "{kinds:?}");
    }
    println!("{kinds:?}");
}
