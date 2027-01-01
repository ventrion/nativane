//! The rules that hold with every engine, tried through the handle that an application has,
//! without an engine. That no order of them breaks the rule is tried in `shown.rs`, and what
//! a real page does in `engine`.
#![cfg(all(feature = "nativane", not(feature = "widget")))]
#![allow(clippy::unwrap_used)]

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use nativane::headless::Headless;
use nativane::untyped::{Application, PropertyId, Value};
use nativane::{App, Ui};
use nativane_browser::library::{Browser as _, Error, Given};
use nativane_browser::view::{Engine, OneView, Seen, made, take_made};
use nativane_browser::{Browser, browser, platform};

/// An application with a view, and what it has heard.
struct Running {
    app: Application,
    headless: Headless,
    engine: Rc<Engine>,
    heard: Rc<RefCell<Vec<String>>>,
    view: Browser,
}

fn start<T>(build: impl FnOnce(Ui, Browser) -> T) -> (Running, T) {
    let heard: Rc<RefCell<Vec<String>>> = Rc::default();
    let log = |name: &'static str| {
        let heard = Rc::clone(&heard);
        move |text: String| heard.borrow_mut().push(format!("{name} {text}"))
    };
    let failed = log("failed");
    let mut parts = None;
    let (app, headless) = App::new("dev.nativane.Test")
        .on_error(move |error| failed(error.to_string()))
        .start_headless(|ui| {
            let view = browser(ui);
            view.on_title(log("title")).on_error(log("error"));
            view.on_new_window(log("window")).on_message(log("message"));
            let more = build(ui, view);
            ui.window().child(ui.column().child(view));
            parts = Some((view, more));
        })
        .unwrap();
    headless.run().unwrap();
    let (view, more) = parts.unwrap();
    let engine = made().pop().unwrap();
    let running = Running {
        app,
        headless,
        engine,
        heard,
        view,
    };
    (running, more)
}

/// One that takes down the addresses that it hears.
fn listening() -> Running {
    let addresses: Rc<RefCell<Vec<String>>> = Rc::default();
    let log = Rc::clone(&addresses);
    let (running, ()) = start(move |_, view| {
        view.on_address(move |address| log.borrow_mut().push(format!("address {address}")));
    });
    // In the same list, in the order in which they come.
    let all = Rc::clone(&running.heard);
    running
        .view
        .on_address(move |address| all.borrow_mut().push(format!("address {address}")));
    running
}

impl Running {
    /// What it has heard since the last time, after a turn and the pause between addresses.
    fn heard(&self) -> Vec<String> {
        self.engine.idle();
        self.engine.pass(Duration::from_millis(100));
        // What an agent does comes with the turn, and causes something.
        self.headless.run().unwrap();
        self.engine.idle();
        self.headless.run().unwrap();
        self.heard.take()
    }

    fn loaded(&self) -> Vec<String> {
        self.headless.run().unwrap();
        self.engine.loaded.take()
    }

    /// The same without the empty views that come after an error.
    fn loaded_pages(&self) -> Vec<String> {
        let all = self.loaded().into_iter();
        all.filter(|one| !one.is_empty()).collect()
    }

    /// The value for an agent.
    fn value(&self) -> String {
        let id = self.view.node_id().unwrap();
        match self.app.property(id, PropertyId::HostedValue) {
            Ok(Value::String(text)) => text,
            other => format!("{other:?}"),
        }
    }
}

const NOTHING: [&str; 0] = [];

#[test]
fn only_html_of_the_application_has_messages() {
    let all = listening();
    all.view.html("<p>One</p>").send("before");
    assert_eq!(all.engine.texts(), NOTHING);
    all.engine.arrive();
    all.view.send("a\"\u{2028}</script>");
    assert_eq!(all.engine.texts(), ["before", "a\"\u{2028}</script>"]);
    all.engine.say("hello");
    assert_eq!(all.heard(), ["message hello"]);

    // The user goes on to another page, which the application did not ask for.
    assert!(all.engine.follow("https://example.org/"));
    all.view.send("a secret");
    all.engine.say("from where it was");
    assert_eq!(all.engine.texts(), NOTHING);
    assert_eq!(all.heard(), ["address https://example.org/"]);

    // An address of the application itself: then it should not send anything.
    all.view.address("https://example.org/map").send("lost");
    let heard = all.heard();
    assert_eq!(heard.len(), 1);
    assert!(
        heard[0].contains("send") && heard[0].contains("rules.rs"),
        "{heard:?}"
    );
    all.engine.arrive();
    all.engine.say("still from where it was");
    assert_eq!(all.heard(), NOTHING);
}

#[test]
fn html_that_goes_to_a_place_in_it_keeps_its_messages() {
    for is_early in [true, false] {
        let all = Alone::new();
        all.library.set_html("<p>One</p>").unwrap();
        all.library.send("before").unwrap();
        let view = all.engine.view();
        let html = view.coming().unwrap();
        let goes = || view.push(&format!("{html}#/start"));
        view.commit_html();
        // Its scripts run before it has said where it is.
        all.engine.begins(&html);
        all.engine.say_as(&html, "early");
        if is_early {
            goes();
        }
        all.engine.settle();
        if !is_early {
            goes();
            all.engine.settle();
        }
        assert_eq!(view.seen(), Seen::Shown);
        all.engine.say_as(&html, "later");
        all.library.send("after").unwrap();
        assert_eq!(all.engine.texts(), ["before", "after"], "{is_early}");
        assert_eq!(all.told(), ["message early", "message later"], "{is_early}");
        // Another page has nothing of it, whatever it says that it is.
        assert!(all.engine.go(EVIL));
        all.engine.say_as(&html, "forged");
        all.engine.say_as(&format!("{html}#/start"), "forged");
        all.library.send("secret").unwrap();
        assert_eq!(all.engine.texts(), NOTHING);
        assert_eq!(all.told(), [format!("address {EVIL}")]);
    }
}

#[test]
fn the_way_is_closed_whatever_brings_another_page() {
    type Leave = fn(&Running);
    let ways: [(&str, Leave); 5] = [
        ("a link", |all| {
            assert!(all.engine.follow("https://b.example/"))
        }),
        ("a script", |all| {
            assert!(all.engine.go("https://b.example/"))
        }),
        ("going back", |all| {
            all.view.back();
            all.engine.arrive();
        }),
        ("an end of the process", |all| all.engine.crash()),
        ("an address of the application", |all| {
            all.view.address("https://b.example/");
        }),
    ];
    for (name, leave) in ways {
        let all = listening();
        all.view.address("https://a.example/");
        all.engine.arrive();
        all.view.html("<p>One</p>");
        all.engine.arrive();
        all.engine.say("open");
        assert_eq!(all.heard(), ["message open"], "{name}");
        leave(&all);
        all.view.send("a secret");
        all.engine.say("closed");
        assert_eq!(all.engine.texts(), NOTHING, "{name}");
        assert!(!all.heard().contains(&"message closed".into()), "{name}");
    }
}

#[test]
fn html_that_is_given_once_more_has_a_way_of_its_own() {
    let all = listening();
    all.view.html("<p>One</p>");
    all.engine.arrive();
    let first = all.engine.address();
    // What is there already is not loaded again.
    all.view.html("<p>One</p>");
    assert_eq!(all.loaded(), ["<p>One</p>"]);
    all.view.reload();
    all.engine.say("too late");
    all.engine.arrive();
    assert_ne!(all.engine.address(), first);
    all.engine.say_as(&first, "from the one before");
    all.engine.say("from this one");
    assert_eq!(all.heard(), ["message from this one"]);
    assert_eq!(all.loaded(), ["<p>One</p>"]);

    // The one before is gone as soon as another one is given, so nothing of it is heard.
    all.view.html("<p>Two</p>").send("for two");
    assert!(!all.engine.has_page());
    all.engine.say_as(&first, "from the first");
    assert_eq!(all.engine.texts(), NOTHING);
    all.engine.arrive();
    assert_eq!(all.engine.texts(), ["for two"]);
    assert_eq!(all.heard(), NOTHING);
}

#[test]
fn the_page_itself_cannot_load_html_of_the_application() {
    let all = listening();
    all.view.html("<p>One</p>");
    all.engine.arrive();
    let html = all.engine.address();
    // A place in it is no other page; to load it once more does nothing.
    assert!(!all.engine.again() && !all.engine.go(&html));
    assert!(!all.engine.frame(&html));
    all.engine.say("still there");
    assert_eq!(all.heard(), ["message still there"]);
    assert!(all.engine.follow("https://b.example/"));
    assert!(!all.engine.go(&html) && !all.engine.go(&format!("{html}#place")));
    assert_eq!(all.heard(), ["address https://b.example/"]);
    // Nor does it come back from the history of the engine.
    all.engine.steps(&html);
    all.engine.say_as(&html, "from the history");
    all.view.send("a secret");
    assert_eq!(all.engine.texts(), NOTHING);
    assert_eq!(all.heard(), NOTHING);
    assert_eq!(all.engine.address(), "https://b.example/");
    // At a place in it, to load it once more does nothing either.
    all.view.html("<p>Two</p>");
    all.engine.arrive();
    all.engine.push(&format!("{}#place", all.engine.address()));
    assert!(!all.engine.again_at("#place"));
    assert_eq!(all.heard(), NOTHING);
}

#[test]
fn only_the_web_is_shown() {
    let all = listening();
    all.view.address("https://a.example/");
    all.engine.arrive();
    for address in [
        "file:///etc/passwd",
        "FILE:///etc/passwd",
        "mailto:a@b.example",
        "javascript:alert(1)",
        "data:text/html,hello",
        "blob:https://a.example/1",
        "resource:///org/gtk",
        "webkit://gpu",
        "about:gpu",
        "nativane-html://1/",
        "ftp://a.example/",
        "",
    ] {
        assert!(!all.engine.follow(address), "{address}");
        // The page stays, and the application hears of it.
        let heard = all.heard();
        let is_told = !address.starts_with("nativane");
        assert_eq!(heard.len(), usize::from(is_told), "{address}: {heard:?}");
        all.engine.window(address);
        assert_eq!(all.heard(), NOTHING, "{address}");
        if address.is_empty() || address.starts_with("nativane") {
            continue;
        }
        // Nor does the application get there.
        all.view.address(address);
        let heard = all.heard();
        assert!(heard[0].contains("no address of a page"), "{heard:?}");
    }
    assert_eq!(all.loaded(), ["https://a.example/"]);
    assert_eq!(all.value(), "https://a.example/");
    for address in [
        "about:srcdoc",
        "about:blank",
        "data:text/html,a",
        "blob:null/1",
    ] {
        assert!(all.engine.frame(address), "{address}");
    }
    assert!(!all.engine.frame("file:///etc/passwd"));
    // What only a frame wants is not told.
    assert_eq!(all.heard(), NOTHING);
    all.engine.window("https://b.example/");
    assert_eq!(all.heard(), ["window https://b.example/"]);
}

#[test]
fn the_address_follows_the_user_and_the_state() {
    let (all, address) = start(|ui, view| {
        let address = ui.state(String::from("https://a.example"));
        view.address(address)
            .on_address(move |now| address.set(now));
        address
    });
    // The engine writes it in another way, or is led to another page.
    all.engine.arrive_at("https://a.example/");
    all.heard();
    assert_eq!(address.get(), "https://a.example/");
    assert!(all.engine.follow("https://b.example/"));
    all.heard();
    assert_eq!(
        (address.get(), all.value()),
        ("https://b.example/".into(), address.get())
    );
    assert_eq!(all.loaded(), ["https://a.example"]);

    address.set("https://a.example".into());
    assert_eq!(all.loaded(), ["https://a.example"]);
    // The user goes on, and the application wants a third one before it has heard of that.
    all.engine.arrive();
    assert!(all.engine.follow("https://c.example/"));
    address.set("https://d.example/".into());
    all.engine.idle();
    all.heard();
    assert_eq!(address.get(), "https://c.example/");
}

#[test]
fn where_nobody_takes_over_the_address_the_user_comes_back() {
    let (all, _) = start(|ui, view| {
        let address = ui.state(String::from("https://a.example"));
        view.address(address);
        address
    });
    // The engine writes it in another way, which is no other page.
    all.engine.arrive();
    all.heard();
    assert_eq!(all.loaded(), ["https://a.example"]);
    // The user follows a link, which is undone as an edit is.
    assert!(all.engine.follow("https://b.example/"));
    all.heard();
    assert_eq!(all.loaded(), ["https://a.example"]);
    // Where a page leads by itself is no other case, as nobody can tell the two apart for
    // certain. It is not loaded again and again.
    for _ in 0..3 {
        all.engine.arrive();
        assert!(all.engine.go("https://sign-in.example/"));
        assert_eq!(all.heard(), NOTHING);
        assert_eq!(all.loaded(), ["https://a.example"]);
    }
    all.engine.arrive();
    assert!(all.engine.go("https://sign-in.example/"));
    let heard = all.heard();
    assert!(
        heard.len() == 1 && heard[0].contains("given 5 times in 10 seconds"),
        "{heard:?}"
    );
    // Nothing is shown then, and nothing goes on by itself.
    assert!(!all.engine.has_page());
    all.engine.pass(Duration::from_secs(60));
    assert_eq!(all.heard(), NOTHING);
    assert_eq!(all.loaded(), [""]);
}

#[test]
fn where_the_server_leads_is_the_address_that_was_given() {
    // A signal that nobody changes, and one that follows.
    for is_followed in [false, true] {
        let given = "http://a.example";
        let (all, address) = start(|ui, view| {
            let address = ui.state(String::from(given));
            view.address(address);
            if is_followed {
                view.on_address(move |now| address.set(now));
            }
            address
        });
        // In two steps, to another host.
        all.engine.view().redirect();
        all.engine.lead_to("https://www.a.example/start");
        for _ in 0..10 {
            assert_eq!(all.heard(), NOTHING);
        }
        assert_eq!(all.loaded(), [given]);
        assert_eq!(all.engine.address(), "https://www.a.example/start");
        if is_followed {
            assert_eq!(all.value(), "https://www.a.example/start");
        } else {
            assert_eq!(address.get(), given);
        }

        // The user follows a link, which is undone if nobody takes it over.
        assert!(all.engine.follow("https://b.example/"));
        assert_eq!(all.heard(), NOTHING);
        assert_eq!(all.loaded().len(), usize::from(!is_followed));
    }
}

#[test]
fn whatever_is_given_takes_the_page_before_away_at_once() {
    type Give = fn(&Running);
    let ways: [(&str, Give); 8] = [
        ("an address", |all| {
            _ = all.view.address("https://c.example/")
        }),
        ("no address", |all| _ = all.view.address("")),
        ("HTML", |all| _ = all.view.html("<p>One</p>")),
        ("back", |all| _ = all.view.back()),
        ("forward", |all| _ = all.view.forward()),
        ("reload", |all| _ = all.view.reload()),
        ("an agent", |all| {
            let action = nativane::untyped::Action::SetValue("https://c.example/".into());
            let id = all.view.node_id().unwrap();
            all.app.perform(id, &action).unwrap();
        }),
        ("an end of the process", |all| all.engine.crash()),
    ];
    for (name, give) in ways {
        let all = listening();
        for address in [
            "https://a.example/",
            "https://evil.example/",
            "https://b.example/",
        ] {
            all.view.address(address);
            all.engine.arrive();
        }
        all.view.back();
        all.engine.arrive();
        all.engine.title("Evil");
        all.heard();
        assert!(all.engine.has_page());
        give(&all);
        all.headless.run().unwrap();
        // It has not been asked, and nothing of what comes is there yet.
        assert!(!all.engine.has_page(), "{name}");
        let heard = all.heard();
        assert!(heard.contains(&"title ".into()), "{name}: {heard:?}");
        // What does not come leaves nothing, and can be given again. Of what the application
        // has not given it only hears once it is there.
        if ["no address", "HTML", "an end of the process"].contains(&name) {
            continue;
        }
        let known = all.value();
        let address = all.loaded().pop().unwrap();
        let is_given = ["an address", "reload"].contains(&name);
        assert_eq!(address == known, is_given, "{name}");
        for end in ["fails", "is stopped"] {
            match end {
                "fails" => all.engine.fail("Could not connect"),
                _ => all.engine.stop(),
            }
            let heard = all.heard();
            assert!(
                heard.len() == 1 && heard[0].starts_with("error "),
                "{name}: {heard:?}"
            );
            assert!(!all.engine.has_page(), "{name}");
            assert_eq!(all.value(), known, "{name}");
            // The binding only gives another value, so this is as a second application.
            all.view.reload();
            assert_eq!(all.loaded_pages(), [&*address], "{name} {end}");
        }
        all.engine.arrive();
        assert_eq!(all.engine.address(), address, "{name}");
        all.heard();
        assert_eq!(all.value(), address, "{name}");
    }
}

/// The library alone, as a binding uses it, and what it tells.
struct Alone {
    library: Rc<platform::Browser>,
    engine: Rc<Engine>,
    told: Rc<RefCell<Vec<String>>>,
}

const HOME: &str = "https://bank.example/";
const EVIL: &str = "https://evil.example/";

impl Alone {
    fn new() -> Alone {
        let library = Rc::new(platform::Browser::new().unwrap());
        let engine = take_made().pop().unwrap();
        let told: Rc<RefCell<Vec<String>>> = Rc::default();
        let log = |name: &'static str| {
            let told = Rc::clone(&told);
            Box::new(move |text: String| told.borrow_mut().push(format!("{name} {text}")))
        };
        // As a binding does: the handler, and then that it has handled the event.
        let (tell, of) = (log("address"), Rc::downgrade(&library));
        let hear = move |address| {
            tell(address);
            of.upgrade().unwrap().address_heard().unwrap();
        };
        library.on_address(Box::new(hear)).unwrap();
        library.on_title(log("title")).unwrap();
        library.on_error(log("error")).unwrap();
        library.on_new_window(log("window")).unwrap();
        library.on_message(log("message")).unwrap();
        Alone {
            library,
            engine,
            told,
        }
    }

    /// One that shows a page of this address.
    fn at(address: &str) -> Alone {
        let all = Alone::new();
        all.library.set_address(address).unwrap();
        all.engine.arrive();
        assert_eq!(all.told(), NOTHING);
        all.engine.loaded.take();
        all
    }

    /// What it has told, once it is at rest.
    fn told(&self) -> Vec<String> {
        for _ in 0..3 {
            self.engine.pass(Duration::from_millis(100));
        }
        self.told.take()
    }
}

#[test]
fn a_page_is_shown_once_its_address_was_handled() {
    let all = Alone::at(HOME);
    let told = Rc::clone(&all.told);
    let hear = move |address| told.borrow_mut().push(address);
    all.library.on_address(Box::new(hear)).unwrap();
    let view = all.engine.view();
    view.begin();
    assert_eq!(view.seen(), Seen::Shown);
    // It is hidden before the engine has the permission.
    assert!(view.permit(EVIL));
    assert_eq!(view.seen(), Seen::Hidden);
    view.commit(EVIL);
    assert!(view.says_where());
    // The handler has run, but not all that it has caused, which the binding says.
    assert_eq!(all.told(), [EVIL]);
    assert!(view.seen() == Seen::Hidden && !view.is_asked());
    all.library.address_heard().unwrap();
    // The engine still has the picture of the page before.
    assert_eq!(view.seen(), Seen::Veiled);
    assert!(view.answer());
    assert_eq!(view.seen(), Seen::Shown);

    // What was permitted does not come. The page that is there says so, and is shown again.
    view.begin();
    assert!(view.permit(HOME));
    view.fail("Could not connect");
    assert_eq!(view.seen(), Seen::Hidden);
    assert!(view.answer() && view.answer());
    assert_eq!(view.seen(), Seen::Shown);
    assert_eq!(all.told(), ["error Could not connect"]);

    // The same with one that goes on, and elsewhere, before it was ever seen.
    let all = Alone::new();
    all.library.set_address(HOME).unwrap();
    let view = all.engine.view();
    assert!(view.permit(HOME));
    view.commit(HOME);
    view.begin();
    assert!(view.permit(EVIL));
    view.stop();
    all.engine.settle();
    assert_eq!((view.address(), view.seen()), (HOME.into(), Seen::Shown));
    assert_eq!(all.told(), NOTHING);
}

#[test]
fn an_address_is_given_again_while_the_page_before_it_is_asked() {
    const GO: &str = "https://bank.example/go";
    type End = fn(&OneView);
    let ends: [(&str, End); 2] = [
        ("stopped", |view| view.stop()),
        ("failed", |view| view.fail("Could not connect")),
    ];
    for (name, end) in ends {
        // The server of the application leads to another page.
        let all = Alone::new();
        all.library.set_address(GO).unwrap();
        all.engine.lead_to(EVIL);
        assert_eq!(all.told(), [format!("address {EVIL}")]);
        // That goes on and ends this after the permission, so it is asked where it is.
        let view = all.engine.view();
        view.begin();
        assert!(view.permit("https://other.example/"));
        end(&view);
        assert!(view.seen() == Seen::Hidden && view.is_asked());
        all.engine.loaded.take();
        // It is no longer on its way, so its answer counts for nothing.
        let given = all.library.set_address(GO).unwrap();
        assert_eq!(given, Given::Taken, "{name}");
        assert_eq!(all.engine.loaded.take(), [GO], "{name}");
        assert!(!all.engine.has_page());
        all.engine.lead_to(EVIL);
        assert!(all.told().contains(&format!("address {EVIL}")), "{name}");
        assert_eq!(all.engine.view().seen(), Seen::Shown);
    }
}

#[test]
fn an_older_event_that_is_handled_late_is_followed_by_the_address_of_the_page() {
    let all = Alone::at(HOME);
    let told = Rc::clone(&all.told);
    let hear = move |address| told.borrow_mut().push(address);
    all.library.on_address(Box::new(hear)).unwrap();
    // The page goes elsewhere. Before the application has handled that, it gives its own.
    let view = all.engine.view();
    view.begin();
    assert!(view.permit(EVIL));
    view.commit(EVIL);
    assert!(view.says_where());
    all.engine.idle();
    assert_eq!(all.told.take(), [EVIL]);
    all.library.set_address(HOME).unwrap();
    let view = all.engine.view();
    assert!(view.permit(HOME));
    view.commit(HOME);
    assert!(view.says_where());
    // In the pause between two addresses the page has another one for a moment.
    for address in ["https://bank.example/#place", HOME] {
        view.push(address);
        assert!(view.says_where());
    }
    // It handles the older event now, and takes that address for the one of the page.
    all.library.address_heard().unwrap();
    assert!(!view.is_asked() && view.seen() == Seen::Hidden);
    assert_eq!(all.told(), [HOME]);
    all.library.address_heard().unwrap();
    assert!(view.answer());
    assert_eq!(view.seen(), Seen::Shown);
}

#[test]
fn a_function_that_runs_the_loop_hears_of_no_older_address_afterwards() {
    let all = Alone::at(HOME);
    let view = all.engine.view();
    let (told, engine) = (Rc::clone(&all.told), Rc::clone(&all.engine));
    // As with a dialog that it waits for: the page goes elsewhere meanwhile, and is shown.
    let hear = move |title: String| {
        if title == "Home" {
            assert!(engine.go(EVIL));
            engine.pass(Duration::from_millis(200));
            engine.settle();
            assert_eq!(engine.view().seen(), Seen::Shown);
        }
        told.borrow_mut().push(format!("title {title}"));
    };
    all.library.on_title(Box::new(hear)).unwrap();
    view.title("Home");
    view.push("https://bank.example/#place");
    assert!(view.says_where());
    all.engine.idle();
    assert_eq!(view.address(), EVIL);
    let told = all.told();
    let last = told.iter().rfind(|one| one.starts_with("address "));
    assert_eq!(last, Some(&format!("address {EVIL}")), "{told:?}");
}

#[test]
fn a_page_that_is_not_what_was_permitted_is_taken_away() {
    type Come = fn(&OneView);
    let ways: [(&str, Come); 8] = [
        ("another scheme", |view| come(view, "http://evil.example/")),
        ("another host", |view| come(view, HOME)),
        ("another port", |view| {
            come(view, "https://evil.example:444/")
        }),
        ("an empty page", |view| come(view, "about:blank")),
        ("no answer", |view| {
            assert!(view.permit(EVIL));
            view.commit(EVIL);
            view.answer_with(None);
        }),
        ("no permission", |view| view.commit(EVIL)),
        ("a second one for one permission", |view| {
            come(view, EVIL);
            view.commit(EVIL);
        }),
        ("the end of the process", |view| {
            assert!(view.permit(EVIL));
            view.crash();
        }),
    ];
    fn come(view: &OneView, address: &str) {
        assert!(view.permit(EVIL));
        view.commit(address);
        view.answer();
    }
    for (name, come) in ways {
        let all = Alone::at(HOME);
        let view = all.engine.view();
        come(&view);
        assert_eq!(view.seen(), Seen::Hidden, "{name}");
        let told = all.told();
        assert!(
            told.len() == 1 && told[0].starts_with("error "),
            "{name}: {told:?}"
        );
        assert!(!all.engine.has_page(), "{name}");
        all.library.set_address(HOME).unwrap();
        all.engine.arrive();
        assert_eq!(all.engine.view().seen(), Seen::Shown, "{name}");
    }

    // The server leads from what was given to what is not shown here.
    for refused in ["nativane-html://x/", "file:///etc/passwd", "about:blank"] {
        let all = Alone::new();
        all.library.set_address(HOME).unwrap();
        let view = all.engine.view();
        view.redirect();
        assert!(!view.permit(refused));
        let told = all.told();
        let is_right = told.len() == 1 && told[0].contains("is not shown here");
        assert!(is_right, "{told:?}");
        all.library.set_address(HOME).unwrap();
        assert!(all.engine.view().coming().is_some());
    }
}

#[test]
fn nothing_stays_hidden_without_an_end() {
    let (answer, show) = (Duration::from_secs(60), Duration::from_secs(30));
    let is_taken_away = |all: &Alone| {
        let told = all.told();
        let is_late = told.last().is_some_and(|one| one.contains("too long"));
        assert_eq!(is_late, !all.engine.has_page() && told.len() == 1);
        is_late
    };
    // The server does not answer.
    let all = Alone::new();
    all.library.set_address(HOME).unwrap();
    all.engine.pass(answer - Duration::from_secs(1));
    assert!(all.engine.view().coming().is_some() && all.told().is_empty());
    all.engine.pass(Duration::from_secs(1));
    assert!(is_taken_away(&all));

    // A page goes on before it is ever seen, and gains no time with it.
    let all = Alone::at(HOME);
    let view = all.engine.view();
    for _ in 0..9 {
        assert!(view.permit(EVIL));
        view.commit(EVIL);
        all.engine.pass(Duration::from_secs(3));
    }
    assert!(all.engine.has_page() && view.seen() == Seen::Hidden);
    all.engine.pass(Duration::from_secs(3));
    assert!(is_taken_away(&all));

    // It does not paint, which only counts while the window is drawn.
    let all = Alone::at(HOME);
    let view = all.engine.view();
    assert!(view.permit(EVIL));
    view.commit(EVIL);
    view.answer();
    assert_eq!(all.told(), [format!("address {EVIL}")]);
    assert_eq!(view.seen(), Seen::Veiled);
    all.engine.cover(true);
    all.engine.pass(show * 10);
    assert!(all.told().is_empty() && all.engine.has_page());
    all.engine.cover(false);
    all.engine.pass(show);
    assert!(is_taken_away(&all));
}

#[test]
fn only_what_has_another_address_is_told() {
    let all = Alone::at(EVIL);
    let view = all.engine.view();
    // The engine has the address to which the page wants, before the load has begun.
    view.wants();
    view.answer();
    view.begin();
    view.stop();
    assert_eq!(all.told(), NOTHING);
    // It has given itself another one, and a load that never ends does not hide that.
    let mine = "https://evil.example/mine";
    view.begin();
    view.push(mine);
    view.answer();
    assert_eq!(all.told(), [format!("address {mine}")]);
}

#[test]
fn back_by_the_user_or_the_page_is_made_by_the_library() {
    let all = Alone::at(HOME);
    assert!(all.engine.go(EVIL));
    assert!(all.engine.go("https://c.example/"));
    all.told();
    let back = || all.engine.steps(EVIL);
    all.engine.loaded.take();
    back();
    assert_eq!(all.engine.loaded.take(), [EVIL]);
    all.engine.arrive();
    assert_eq!(all.told(), [format!("address {EVIL}")]);
    all.library.back().unwrap();
    all.engine.arrive();
    all.library.forward().unwrap();
    all.engine.arrive();
    all.library.forward().unwrap();
    let loaded = all.engine.loaded.take();
    assert_eq!(loaded, [HOME, EVIL, "https://c.example/"]);
    // A page that does nothing but that comes to an end.
    for _ in 0..4 {
        all.engine.arrive();
        all.told();
        back();
    }
    all.engine.arrive();
    all.told();
    back();
    let told = all.told();
    assert!(
        told.len() == 1 && told[0].contains("gone back or forward by itself 5 times"),
        "{told:?}"
    );
}

#[test]
fn only_the_untouched_answer_of_the_server_is_the_address_that_was_given() {
    const GIVEN: &str = "http://bank.example/";
    let start = || {
        let all = Alone::new();
        all.library.set_address(GIVEN).unwrap();
        assert_eq!(all.engine.loaded.take(), [GIVEN]);
        all
    };
    // Else it says that the other one stays, which a binding has to know.
    let is_loaded = |all: &Alone| {
        let given = all.library.set_address(GIVEN).unwrap();
        let is_loaded = all.engine.loaded.take() == [GIVEN];
        assert_eq!(is_loaded, given == Given::Taken);
        is_loaded
    };
    let all = start();
    all.engine.lead_to(EVIL);
    assert!(!is_loaded(&all));
    assert_eq!(all.told(), [format!("address {EVIL}")]);
    // A frame is nothing that happens to the page.
    assert!(all.engine.frame(HOME) && !is_loaded(&all));
    assert_eq!(all.told(), NOTHING);

    type Happen = fn(&Alone, &OneView);
    let ways: [(&str, Happen); 9] = [
        ("it goes on, which does not come", |_, view| {
            view.begin();
            view.stop();
        }),
        ("the server answers, but not with a page", |all, view| {
            view.begin();
            assert!(view.permit(HOME));
            view.stop();
            all.engine.settle();
            assert_eq!(view.seen(), Seen::Shown);
        }),
        ("it wants to go elsewhere", |_, view| view.wants()),
        ("it has had another address for a moment", |_, view| {
            view.push("https://evil.example/other");
            view.push(EVIL);
            view.answer();
        }),
        ("it loads itself again behind a redirect", |all, view| {
            view.begin();
            view.redirect();
            assert!(all.engine.go(EVIL));
        }),
        ("the user has gone back to it", |all, _| {
            assert!(all.engine.go(HOME));
            all.engine.steps(EVIL);
            all.engine.arrive();
        }),
        ("the application loads it again", |all, _| {
            all.library.reload().unwrap();
            all.engine.arrive();
        }),
        ("an agent goes there", |all, _| {
            all.library.enter(EVIL).unwrap();
            all.engine.arrive();
        }),
        ("its process ends", |_, view| view.crash()),
    ];
    for (name, happen) in ways {
        let all = start();
        all.engine.lead_to(EVIL);
        assert!(!is_loaded(&all), "{name}");
        happen(&all, &all.engine.view());
        all.engine.loaded.take();
        assert!(is_loaded(&all), "{name}");
    }

    // What is not certain does not count.
    type Come = fn(&OneView);
    let ways: [(&str, Come); 3] = [
        ("the engine does not say that the server has led", |view| {
            assert!(view.permit(EVIL));
            view.commit(EVIL);
        }),
        ("it goes on before it has said where it is", |view| {
            view.redirect();
            assert!(view.permit(EVIL));
            view.commit(EVIL);
            view.begin();
        }),
        ("the server has answered for another page of it", |view| {
            view.redirect();
            assert!(view.permit("https://evil.example/other"));
            view.commit(EVIL);
        }),
    ];
    for (name, come) in ways {
        let all = start();
        come(&all.engine.view());
        all.engine.settle();
        assert_eq!(all.engine.view().seen(), Seen::Shown, "{name}");
        assert!(is_loaded(&all), "{name}");
    }

    // The engine takes https by itself, for this very address.
    for (address, counts) in [
        ("https://bank.example/", true),
        ("https://bank.example/#place", true),
        ("https://bank.example/other", false),
        ("https://www.bank.example/", false),
    ] {
        let all = start();
        all.engine.arrive_at(address);
        assert_eq!(is_loaded(&all), !counts, "{address}");
    }
}

#[test]
fn nothing_of_a_view_before_is_told() {
    // What waits when the application gives something.
    let all = Alone::at(EVIL);
    let view = all.engine.view();
    let all_of_it = |view: &OneView| {
        view.refuse("https-bank-says://call-0900");
        view.window("https://evil.example/window");
        view.title("Evil");
        view.push(&format!("{}x", view.address()));
        view.answer();
        view.fail("Call 0900");
        view.stop();
    };
    all_of_it(&view);
    all.library.set_address(HOME).unwrap();
    // And what comes from the one before later, whatever that is.
    all_of_it(&view);
    assert!(!view.permit(EVIL));
    view.commit(EVIL);
    view.answer();
    view.crash();
    assert_eq!(all.told(), NOTHING);
    all.engine.arrive();
    all_of_it(&view);
    view.crash();
    assert_eq!(all.told(), NOTHING);
    assert_eq!(all.engine.address(), HOME);

    // A handler gives something, while more of the page before is in the same turn.
    let all = Alone::at("https://forum.example/");
    let (library, told) = (Rc::downgrade(&all.library), Rc::clone(&all.told));
    let give = move |address: String| {
        told.borrow_mut().push(format!("gives {address}"));
        library.upgrade().unwrap().set_address(&address).unwrap();
    };
    all.library.on_new_window(Box::new(give)).unwrap();
    let view = all.engine.view();
    view.window(HOME);
    all_of_it(&view);
    assert_eq!(all.told(), [format!("gives {HOME}")]);
    all.engine.arrive();
    assert_eq!(all.told(), NOTHING);

    // The title that the application has is not that of the page before.
    let all = Alone::at(EVIL);
    all.engine.title("Evil");
    assert_eq!(all.told(), ["title Evil"]);
    all.engine.view().title("");
    all.library.set_address(HOME).unwrap();
    assert_eq!(all.told(), ["title "]);
}

#[test]
fn what_is_given_is_always_done() {
    // A page to which the given address has led by itself gives itself another address all the
    // time. The application gives its own once more, and it is loaded.
    let all = Alone::at(HOME);
    assert!(all.engine.go(EVIL));
    for number in 0..100 {
        all.engine.pass(Duration::from_millis(2500));
        all.engine.push(&format!("{EVIL}{number}"));
        all.library.set_address(HOME).unwrap();
        assert_eq!(all.engine.loaded.take(), [HOME], "{number}");
        all.engine.arrive();
        assert!(all.engine.go(EVIL));
    }
    all.told();

    // The page is there, and on its way to another one.
    let all = Alone::at(EVIL);
    all.library.set_address(EVIL).unwrap();
    assert_eq!(all.engine.loaded.take(), NOTHING);
    all.engine.view().begin();
    all.library.set_address(EVIL).unwrap();
    assert_eq!(all.engine.loaded.take(), [EVIL]);
    // What the application has given itself comes, and nothing can keep it from that.
    all.library.set_address(EVIL).unwrap();
    assert_eq!(all.engine.loaded.take(), NOTHING);
    // An agent wants to go there, of which the application does not know.
    all.library.enter(HOME).unwrap();
    all.library.set_address(EVIL).unwrap();
    assert_eq!(all.engine.loaded.take(), [HOME, EVIL]);
    all.engine.arrive();
    // One that has failed, at once.
    all.library.set_address(HOME).unwrap();
    for _ in 0..4 {
        all.engine.fail("Could not connect");
        all.library.set_address(HOME).unwrap();
    }
    let all_of_it = all.engine.loaded.take();
    let pages: Vec<&String> = all_of_it.iter().filter(|one| !one.is_empty()).collect();
    assert_eq!(pages, [HOME; 5]);
    assert_eq!(all.told(), ["error Could not connect"; 4]);

    // The same with HTML.
    let html = "<p>One</p>";
    all.library.set_html(html).unwrap();
    all.engine.arrive();
    all.library.set_html(html).unwrap();
    assert_eq!(all.engine.loaded.take(), [html]);
    all.engine.view().begin();
    all.library.set_html(html).unwrap();
    assert_eq!(all.engine.loaded.take(), [html]);
    all.engine.arrive();
    assert!(all.engine.go(EVIL));
    all.library.set_html(html).unwrap();
    assert_eq!(all.engine.loaded.take(), [html]);
}

#[test]
fn the_same_address_is_given_five_times_in_ten_seconds() {
    let all = Alone::at(HOME);
    let give = || {
        all.library.set_address(HOME).unwrap();
        let is_loaded = all.engine.loaded.take() == [HOME];
        all.engine.arrive();
        assert_eq!(all.engine.has_page(), is_loaded);
        if is_loaded {
            assert!(all.engine.go(EVIL));
        }
        is_loaded
    };
    assert!(all.engine.go(EVIL));
    let start = all.engine.time();
    // The first was that of the beginning.
    assert_eq!(
        [(); 6].map(|()| give()),
        [true, true, true, true, false, false]
    );
    let told = all.told();
    assert!(
        told.last()
            .unwrap()
            .starts_with("error https://bank.example/ was given 5 times")
    );
    // It can be loaded again otherwise, and something else can be given.
    all.library.reload().unwrap();
    assert_eq!(all.engine.loaded.take(), [HOME]);
    all.library.set_address(EVIL).unwrap();
    all.engine.loaded.take();
    assert!(give());
    // Or later.
    assert_eq!([(); 5].map(|()| give()), [true, true, true, true, false]);
    all.engine
        .pass(Duration::from_secs(10) + start - all.engine.time());
    all.engine.pass(Duration::from_secs(10));
    assert!(give());
}

#[test]
fn a_nul_is_refused_as_a_value() {
    let all = Alone::at(HOME);
    let refused = [
        all.library.set_address("https://evil.example/\0").map(drop),
        all.library.enter("https://evil.example/\0"),
        all.library.set_html("<p>\0</p>"),
    ];
    for one in refused {
        assert!(matches!(one, Err(Error::Value(_))), "{one:?}");
    }
    // Nothing has changed.
    assert_eq!(all.engine.loaded.take(), NOTHING);
    all.library.set_html("<p>One</p>").unwrap();
    let one = all.library.send("a\0b");
    assert!(matches!(one, Err(Error::Value(_))), "{one:?}");
    all.engine.arrive();
    all.engine.say("a\0b");
    all.engine.say("ab");
    assert_eq!(all.engine.texts(), NOTHING);
    assert_eq!(all.told(), ["message ab"]);
}

#[test]
fn a_page_cannot_tell_without_end() {
    let all = listening();
    all.view.address("https://a.example/");
    all.engine.arrive();
    all.heard();
    let flood = || {
        for number in 0..50 {
            all.engine.go(&format!("foo:{number}"));
            all.engine.window(&format!("https://b.example/{number}"));
        }
        let heard = all.heard();
        let of = |kind: &str| heard.iter().filter(|one| one.starts_with(kind)).count();
        (of("error"), of("window"))
    };
    assert_eq!(flood(), (10, 10));
    assert_eq!(flood(), (0, 0));
    // Until the user does something, or the application gives something.
    all.engine.follow("https://a.example/next");
    all.heard();
    assert_eq!(flood(), (10, 10));
    all.view.reload();
    all.engine.arrive();
    all.heard();
    assert_eq!(flood(), (10, 10));

    // Of an address and a title only the newest comes, and not more often than this.
    all.engine.pass(Duration::from_secs(2));
    all.heard();
    let push = |number: u32| {
        all.engine.push(&format!("https://a.example/#{number}"));
        all.engine.title(&format!("{number}"));
        all.engine.idle();
    };
    (0..50).for_each(push);
    all.headless.run().unwrap();
    assert_eq!(all.heard.take(), ["address https://a.example/#0"]);
    assert_eq!(all.heard(), ["address https://a.example/#49", "title 49"]);

    // Lengths.
    all.engine.title(&"é".repeat(2000));
    assert_eq!(all.heard(), [format!("title {}", "é".repeat(1000))]);
    all.view.html("<p>One</p>");
    all.engine.arrive();
    all.heard();
    // As JavaScript counts: this one is two.
    all.view.send(&"🙂".repeat(5_000_001));
    all.engine.say(&"a".repeat(10_000_001));
    assert_eq!(all.engine.texts(), NOTHING);
    let heard = all.heard();
    assert!(
        heard.len() == 1 && heard[0].contains("at most 10000000 characters"),
        "{}",
        heard.len()
    );
}

#[test]
fn a_page_that_cannot_be_loaded_leaves_nothing() {
    let all = listening();
    all.view.address("https://a.example/");
    all.engine.arrive();
    all.view.address("https://gone.example/");
    all.engine.fail("Could not connect");
    // Not the page before, under this address.
    assert!(!all.engine.has_page());
    assert_eq!(all.heard(), ["error Could not connect"]);
    assert_eq!(all.value(), "https://gone.example/");
    assert_eq!(
        all.loaded_pages(),
        ["https://a.example/", "https://gone.example/"]
    );
    // Once more, in two ways.
    all.view.address("https://gone.example/");
    all.engine.fail("Could not connect");
    all.view.reload();
    all.engine.arrive();
    assert_eq!(all.loaded_pages(), ["https://gone.example/"; 2]);
    all.view.reload();
    all.engine.arrive();
    assert_eq!(all.loaded_pages(), ["https://gone.example/"]);

    // From a link that leads nowhere the user is still where he was.
    all.heard();
    all.engine.fail("Could not connect");
    assert!(all.engine.has_page());
    assert_eq!(all.loaded_pages(), NOTHING);
    assert_eq!(all.value(), "https://gone.example/");
    assert_eq!(all.heard(), ["error Could not connect"]);
    all.engine.stop();
    assert_eq!(all.heard(), NOTHING);

    // A file is no page either.
    all.view.address("https://a.example/a.zip");
    all.engine.is_file("https://a.example/a.zip");
    let heard = all.heard();
    assert!(
        heard[0].starts_with("error https://a.example/a.zip is a file"),
        "{heard:?}"
    );
    assert_eq!(all.loaded_pages(), ["https://a.example/a.zip"]);
    all.engine.is_nothing();
    assert_eq!(all.heard(), NOTHING);
    all.view.address("https://a.example/nothing");
    all.engine.is_nothing();
    assert_eq!(
        all.heard(),
        ["error There is no page at https://a.example/nothing"]
    );
}

#[test]
fn back_leaves_out_html_and_does_nothing_at_the_beginning() {
    let all = listening();
    all.view.back().forward();
    assert_eq!(all.loaded(), NOTHING);
    all.view.address("https://a.example/");
    all.engine.arrive();
    all.view.back().forward();
    assert_eq!(all.loaded(), ["https://a.example/"]);
    assert!(all.engine.follow("https://b.example/"));
    all.view.html("<p>One</p>");
    all.engine.arrive();
    all.heard();
    all.view.back();
    all.engine.arrive();
    assert_eq!(all.heard(), ["address https://b.example/"]);
    all.view.back();
    all.engine.arrive();
    all.heard();
    all.view.forward();
    let (a, b) = ("https://a.example/", "https://b.example/");
    assert_eq!(all.loaded(), ["<p>One</p>", b, a, b]);
    // Where it leads is told once that is there.
    assert_eq!(all.heard(), NOTHING);
    all.engine.arrive();
    assert_eq!(all.heard(), [format!("address {b}")]);
    // What the page itself has added to the history comes before that, and takes away what
    // came after.
    all.view.back();
    all.engine.arrive();
    assert!(all.engine.follow("https://c.example/"));
    assert!(all.engine.follow("https://d.example/"));
    all.view.forward();
    all.view.back();
    all.engine.arrive();
    all.view.back();
    all.view.back();
    all.view.forward().forward();
    let (c, d) = ("https://c.example/", "https://d.example/");
    assert_eq!(all.loaded(), [a, c, a, c, d]);
}

#[test]
fn an_empty_value_takes_no_other_page_away() {
    let (all, (address, html)) = start(|ui, view| {
        let address = ui.state(String::from("https://a.example/"));
        let html = ui.state(String::new());
        view.address(address).html(html);
        (address, html)
    });
    all.engine.arrive();
    assert_eq!(all.loaded(), ["https://a.example/"]);
    html.set("<p>One</p>".into());
    assert_eq!(all.loaded(), ["<p>One</p>"]);
    all.engine.arrive();
    assert_eq!(all.heard(), NOTHING);
    address.set(String::new());
    assert_eq!(all.loaded(), NOTHING);
    address.set("https://a.example/".into());
    assert_eq!(all.loaded(), ["https://a.example/"]);
    address.set(String::new());
    assert_eq!(all.loaded(), [""]);
    all.engine.arrive();
    assert_eq!(all.heard(), NOTHING);
}

#[test]
fn an_agent_goes_where_the_user_could() {
    let all = listening();
    all.view.address("https://a.example/");
    all.engine.arrive();
    let id = all.view.node_id().unwrap();
    let enter = |address: &str| {
        let action = nativane::untyped::Action::SetValue(address.into());
        all.app.perform(id, &action)
    };
    enter("https://b.example/").unwrap();
    assert_eq!(all.heard(), NOTHING);
    all.engine.arrive();
    assert_eq!(all.heard(), ["address https://b.example/"]);
    assert_eq!(all.value(), "https://b.example/");
    let _ = enter("file:///etc/passwd");
    let heard = all.heard();
    assert!(heard[0].contains("enter"), "{heard:?}");
}

#[test]
fn what_happens_before_there_is_a_handler_is_kept_and_all_ends_with_the_node() {
    let (running, view) = start(|_, view| view);
    let engine = Rc::clone(&running.engine);
    // The library alone, as every binding uses it.
    let library = platform::Browser::new().unwrap();
    let alone = made().pop().unwrap();
    library.set_address("https://a.example/").unwrap();
    alone.arrive();
    for title in ["One", "Two", "Two"] {
        alone.title(title);
    }
    for number in 0..200 {
        alone.window(&format!("https://a.example/{number}"));
    }
    let told: Rc<RefCell<Vec<String>>> = Rc::default();
    let (titles, windows) = (Rc::clone(&told), Rc::clone(&told));
    let tell = Box::new(move |text| titles.borrow_mut().push(text));
    library.on_title(tell).unwrap();
    let tell = Box::new(move |text| windows.borrow_mut().push(text));
    library.on_new_window(tell).unwrap();
    assert_eq!(told.take(), NOTHING, "not within the call");
    alone.idle();
    let told = told.take();
    assert_eq!(
        (told.len(), &*told[0], &*told[1]),
        (11, "Two", "https://a.example/0")
    );
    drop(library);
    assert!(alone.is_freed());

    let addresses: Rc<RefCell<Vec<String>>> = Rc::default();
    let log = Rc::clone(&addresses);
    view.address("https://a.example/");
    engine.arrive_at("https://a.example/start");
    running.heard();
    view.on_address(move |address| log.borrow_mut().push(address));
    view.destroy();
    running.heard();
    assert!(engine.is_freed());
    engine.idle();
}
