//! The rules that hold with every engine, tried through the handle that an application has,
//! without an engine. What a real page tries is in `engine.rs`.
#![cfg(all(feature = "nativane", not(feature = "widget")))]
#![allow(clippy::unwrap_used)]

use std::cell::RefCell;
use std::rc::Rc;

use nativane::headless::Headless;
use nativane::untyped::{Application, PropertyId, Value};
use nativane::{App, Ui};
use nativane_browser::library::Browser as _;
use nativane_browser::view::{Engine, made};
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
    /// What it has heard since the last time, after a turn.
    fn heard(&self) -> Vec<String> {
        self.engine.idle();
        self.headless.run().unwrap();
        self.heard.take()
    }

    fn loaded(&self) -> Vec<String> {
        self.headless.run().unwrap();
        self.engine.loaded.take()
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
    all.view.send("a\0\"\u{2028}</script>");
    assert_eq!(all.engine.texts(), ["before", "a\0\"\u{2028}</script>"]);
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
fn the_way_is_closed_whatever_brings_another_page() {
    type Leave = fn(&Running);
    let ways: [(&str, Leave); 6] = [
        ("a link", |all| {
            assert!(all.engine.follow("https://b.example/"))
        }),
        ("a script", |all| {
            assert!(all.engine.go("https://b.example/"))
        }),
        ("an empty page", |all| assert!(all.engine.go("about:blank"))),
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

    // Another page that comes in between gets nothing, and does not take the way.
    all.view.html("<p>Two</p>").send("for two");
    all.engine.say_as(&first, "from the first");
    let page = "https://slow.example/";
    let two = all.engine.address();
    assert!(all.engine.go(page));
    all.engine.say_as(&two, "from the second");
    all.engine.say_as(page, "from the page");
    assert_eq!(all.engine.texts(), NOTHING);
    assert_eq!(all.heard(), [format!("address {page}")]);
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
        assert!(!all.engine.go(address), "{address}");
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
    // The user goes on while that is on its way, and the application wants a third one.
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
    // A page that leads to another one by itself is not loaded again and again.
    all.engine.arrive_at("https://a.example/start");
    all.heard();
    assert!(all.engine.go("https://sign-in.example/"));
    all.heard();
    assert_eq!(all.loaded(), ["https://a.example"]);
    // The user follows a link, which is undone as an edit is.
    assert!(all.engine.follow("https://b.example/"));
    all.heard();
    assert_eq!(all.loaded(), ["https://a.example"]);
    all.engine.arrive_at("https://a.example/start");
    assert!(all.engine.go("https://sign-in.example/"));
    all.heard();
    assert_eq!(all.loaded(), NOTHING);
}

#[test]
fn a_page_that_goes_elsewhere_does_not_keep_the_user() {
    let all = listening();
    all.view.address("https://a.example/");
    all.engine.arrive();
    all.engine.push("https://a.example/#place");
    assert_eq!(all.heard(), ["address https://a.example/#place"]);
    all.view.address("https://b.example/");
    all.engine.push("https://a.example/#other");
    assert_eq!(all.heard(), NOTHING);
    // Before that is there.
    assert!(all.engine.go("https://a.example/trap"));
    assert_eq!(all.heard(), ["address https://a.example/trap"]);
    all.loaded();
    all.view.address("https://b.example/");
    assert_eq!(all.loaded(), ["https://b.example/"]);
}

#[test]
fn a_page_that_cannot_be_loaded_leaves_an_empty_one() {
    let all = listening();
    all.view.address("https://a.example/");
    all.engine.arrive();
    all.view.address("https://gone.example/");
    all.engine.fail("Could not connect");
    // Not the page before, under this address.
    all.engine.arrive();
    assert_eq!(all.heard(), ["error Could not connect"]);
    assert_eq!(all.value(), "https://gone.example/");
    assert_eq!(
        all.loaded(),
        ["https://a.example/", "https://gone.example/", ""]
    );
    // Once more, in two ways.
    all.view.address("https://gone.example/");
    all.engine.fail("Could not connect");
    all.engine.arrive();
    all.view.reload();
    all.engine.arrive();
    assert_eq!(
        all.loaded(),
        ["https://gone.example/", "", "https://gone.example/"]
    );
    all.view.reload();
    assert_eq!(all.loaded(), ["again"]);

    // From a link that leads nowhere the user is still where he was.
    all.heard();
    all.engine.fail("Could not connect");
    assert_eq!(all.loaded(), NOTHING);
    assert_eq!(all.value(), "https://gone.example/");
    assert_eq!(all.heard(), ["error Could not connect"]);

    // The empty page may come when the application has gone on already.
    all.view.address("https://gone.example/2");
    all.engine.fail("Could not connect");
    let view = all.view;
    all.engine
        .arrive_late(|| _ = view.address("https://a.example/"));
    all.engine.arrive_at("https://a.example/start");
    let heard = ["error Could not connect", "address https://a.example/start"];
    assert_eq!(all.heard(), heard);
    view.address("https://a.example/");
    all.loaded();
    view.address("https://a.example/");
    assert_eq!(all.loaded(), NOTHING);

    // A file is no page either.
    all.view.address("https://a.example/a.zip");
    all.engine.is_file("https://a.example/a.zip");
    let heard = all.heard();
    assert!(
        heard[0].starts_with("error https://a.example/a.zip is a file"),
        "{heard:?}"
    );
    assert_eq!(all.loaded(), ["https://a.example/a.zip", ""]);
    all.engine.is_nothing("https://a.example/nothing");
    assert_eq!(all.heard(), NOTHING);
    all.view.address("https://a.example/nothing");
    all.engine.is_nothing("https://a.example/nothing");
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
    all.view.forward();
    assert_eq!(
        all.loaded(),
        ["<p>One</p>", "history 0", "history -1", "history 1"]
    );
    assert_eq!(all.heard(), ["address https://a.example/"]);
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
    all.heard();
    assert_eq!(all.value(), "https://a.example/");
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
        (101, "Two", "https://a.example/100")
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
