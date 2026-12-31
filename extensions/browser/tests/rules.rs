//! The rules that hold with every engine, tried through the handle that an application has,
//! without an engine. What a real page tries is in `engine.rs`.
#![cfg(all(feature = "nativane", not(feature = "widget")))]
#![allow(clippy::unwrap_used)]

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use nativane::headless::Headless;
use nativane::untyped::{Application, PropertyId, Value};
use nativane::{App, Ui};
use nativane_browser::library::Browser as _;
use nativane_browser::library::Error;
use nativane_browser::view::{Engine, OneView, made, take_made};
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
    // An engine that has kept it in its history shows it, but not with its messages.
    assert!(all.engine.go_back_to(&html));
    all.engine.say_as(&html, "from the history");
    all.view.send("a secret");
    assert_eq!(all.engine.texts(), NOTHING);
    assert_eq!(all.heard(), ["address "]);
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
fn a_page_that_goes_on_from_where_the_server_led_is_another_one() {
    type Go = fn(&Engine);
    let ways: [(&str, Go); 4] = [
        ("by a script", |engine| {
            assert!(engine.go("https://sign-in.example/"));
        }),
        ("back to where it was", |engine| {
            assert!(engine.go("https://sign-in.example/"));
            engine.idle();
            assert!(engine.go("https://www.a.example/"));
        }),
        ("with replaceState", |engine| {
            engine.push("https://www.a.example/other");
        }),
        ("to a place in it", |engine| {
            engine.push("https://www.a.example/#place");
        }),
    ];
    for (name, go) in ways {
        let (all, ()) = start(|ui, view| {
            view.address(ui.state(String::from("http://a.example/")));
        });
        for _ in 0..5 {
            assert_eq!(all.loaded(), ["http://a.example/"], "{name}");
            all.engine.lead_to("https://www.a.example/");
            go(&all.engine);
            all.headless.run().unwrap();
            all.engine.pass(Duration::from_millis(100));
            all.headless.run().unwrap();
        }
        let heard = all.heard();
        assert!(
            heard.len() == 1 && heard[0].contains("given 5 times in 10 seconds"),
            "{name}: {heard:?}"
        );
        assert!(!all.engine.has_page(), "{name}");
        assert_eq!(all.loaded(), [""], "{name}");
    }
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
    let is_loaded = |all: &Alone| {
        all.library.set_address(GIVEN).unwrap();
        match &*all.engine.loaded.take() {
            [] => false,
            [address] if address == GIVEN => true,
            other => panic!("{other:?}"),
        }
    };
    let all = start();
    all.engine.lead_to(EVIL);
    // Before and after the application has heard of it.
    assert!(!is_loaded(&all));
    assert_eq!(all.told(), [format!("address {EVIL}")]);
    assert!(!is_loaded(&all));
    // A frame and its address are nothing that happens to the page.
    assert!(all.engine.frame(HOME) && !is_loaded(&all));
    assert_eq!(all.told(), NOTHING);

    // Whatever happens to it, also if its address is the same after that.
    type Happen = fn(&Alone, &OneView);
    let ways: [(&str, Happen); 11] = [
        ("it goes on, which does not come", |_, view| {
            view.begin();
            view.stop();
        }),
        ("it wants to go elsewhere", |_, view| view.wants()),
        ("it has had another address for a moment", |_, view| {
            view.push("https://evil.example/other");
            view.push(EVIL);
            view.answer();
        }),
        ("it writes another page over itself", |_, view| {
            view.first_word()
        }),
        ("it loads itself again", |all, _| {
            assert!(all.engine.go(EVIL))
        }),
        ("it loads itself again behind a redirect", |all, view| {
            view.begin();
            view.redirect();
            assert!(all.engine.go(EVIL));
        }),
        ("it goes to the address that was given", |all, view| {
            view.begin();
            view.redirect();
            view.commit(EVIL, EVIL);
            view.first_word();
            assert!(all.engine.has_page());
        }),
        ("the engine has kept it as it was", |all, _| {
            assert!(all.engine.go(HOME) && all.engine.go_back_to(EVIL));
        }),
        ("the application loads it again", |all, _| {
            all.library.reload().unwrap();
            assert_eq!(all.engine.loaded.take(), [EVIL]);
            all.engine.arrive();
        }),
        ("an agent goes there", |all, _| {
            all.library.enter(EVIL).unwrap();
            assert_eq!(all.engine.loaded.take(), [EVIL]);
            all.engine.arrive();
        }),
        ("its process ends", |_, view| view.crash()),
    ];
    for (name, happen) in ways {
        let all = start();
        all.engine.lead_to(EVIL);
        assert!(!is_loaded(&all), "{name}");
        happen(&all, &all.engine.view());
        assert!(is_loaded(&all), "{name}");
    }

    // What is not certain does not count.
    type Come = fn(&OneView);
    let ways: [(&str, Come); 5] = [
        ("the engine does not say that the server has led", |view| {
            view.commit(EVIL, EVIL);
            view.first_word();
        }),
        ("the engine says so only afterwards", |view| {
            view.commit(EVIL, EVIL);
            view.redirect();
            view.first_word();
        }),
        ("it goes on before it has said where it is", |view| {
            view.redirect();
            view.commit(EVIL, EVIL);
            view.begin();
            view.first_word();
        }),
        ("the engine names another page of the host", |view| {
            view.redirect();
            view.commit("https://evil.example/other", EVIL);
            view.first_word();
        }),
        ("it is no page of the web", |view| {
            view.redirect();
            view.commit("about:blank", "about:blank");
            view.first_word();
        }),
    ];
    for (name, come) in ways {
        let all = start();
        come(&all.engine.view());
        assert!(all.engine.has_page(), "{name}");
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

    // To an address that is refused, and to a page that never comes.
    let all = start();
    all.engine.view().redirect();
    all.engine.view().refuse("file:///etc/passwd");
    let told = all.told();
    assert!(
        told.len() == 1 && told[0].starts_with("error file:///etc/passwd is not shown"),
        "{told:?}"
    );
    assert!(is_loaded(&all));
    all.engine.view().redirect();
    assert!(!is_loaded(&all));
    assert_eq!(all.told(), NOTHING);
    all.library.set_address(HOME).unwrap();
    all.engine.arrive();
    assert_eq!(all.engine.address(), HOME);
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
            assert_eq!(all.loaded(), [&*address], "{name} {end}");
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
        library.on_address(log("address")).unwrap();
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
fn an_address_is_told_when_the_page_says_so_itself() {
    // The engine has the address to which the page wants, before the load has begun and while
    // it goes on.
    let all = Alone::at(EVIL);
    let view = all.engine.view();
    let mine = "https://evil.example/mine";
    for step in ["wants", "has begun", "has failed", "wants again"] {
        match step {
            "has begun" => view.begin(),
            "has failed" => view.stop(),
            _ => view.wants(),
        }
        view.answer();
        assert_eq!(all.told(), NOTHING, "{step}");
    }
    // It has given itself another address, and a load that never ends does not hide that.
    view.begin();
    view.push(mine);
    view.answer();
    assert_eq!(all.told(), [format!("address {mine}")]);
    // Between the engine and the word of the page nothing is told, not even where the page
    // before was, or says that it is.
    view.push("https://evil.example/more");
    view.answer();
    view.commit(HOME, HOME);
    view.say(&["moved", mine]);
    assert_eq!(all.told(), NOTHING);
    view.first_word();
    assert_eq!(all.told(), [format!("address {HOME}")]);
    // The answer of the page before comes late.
    view.say(&["moved", mine]);
    view.say(&["here", mine]);
    assert_eq!(all.told(), NOTHING);

    // One page comes, while the engine has begun with another one and takes it for that.
    // Or a page does not say where it is.
    for name in [
        "says something else",
        "says nothing",
        "comes after an error",
    ] {
        let all = Alone::at(EVIL);
        all.library.set_address("https://evil.example/2").unwrap();
        let view = all.engine.view();
        if name == "comes after an error" {
            view.fail("Could not connect");
            assert_eq!(all.told(), ["error Could not connect"]);
        } else {
            view.commit("https://evil.example/2", "https://evil.example/2");
            view.first_word();
        }
        match name {
            "says something else" => view.commit(mine, HOME),
            _ => view.commit(mine, mine),
        }
        match name {
            "says nothing" => view.finish(),
            _ => view.first_word(),
        }
        let told = all.told();
        assert!(told.len() == 1 && told[0].starts_with("error "), "{told:?}");
        assert!(!all.engine.has_page(), "{name}");
        all.library.set_address(HOME).unwrap();
        all.engine.arrive();
        assert_eq!(all.engine.address(), HOME);
        assert_eq!(all.told(), NOTHING);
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
        view.push("https://evil.example/x");
        view.answer();
        view.fail("Call 0900");
        view.stop();
    };
    all_of_it(&view);
    all.library.set_address(HOME).unwrap();
    // And what comes from the one before later, whatever that is.
    all_of_it(&view);
    view.finish();
    view.commit(EVIL, EVIL);
    view.first_word();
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

    // Another page is no other way of writing the address, if the engine does not say that the
    // server has led there.
    let all = Alone::new();
    all.library.set_address(HOME).unwrap();
    all.engine.arrive_at(EVIL);
    assert_eq!(all.told(), [format!("address {EVIL}")]);
    all.library.set_address(HOME).unwrap();
    assert_eq!(all.engine.loaded.take(), [HOME; 2]);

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
    assert_eq!(all.engine.loaded.take(), [HOME; 5]);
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
        all.library.set_address("https://evil.example/\0"),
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

/// What the application knows in the test with random orders, and what the server has done.
struct Model {
    engine: Rc<Engine>,
    /// The address, and whether there was an error since.
    known: RefCell<(String, bool)>,
    /// The number of views when the application has given an address for the last one.
    given: Cell<usize>,
    last: Cell<Option<&'static str>>,
    /// The number of views when the server has led on from it, before a page was there.
    led: Cell<usize>,
    /// Where the server has led, as long as nothing has happened to that page: the number of
    /// views and the address.
    answer: RefCell<(usize, String)>,
    /// How often an address was not loaded because of that.
    spared: Cell<usize>,
}

impl Model {
    fn give(&self, library: &platform::Browser, page: &'static str) {
        self.last.set(Some(page));
        let before = self.engine.views().len();
        library.set_address(page).unwrap();
        if self.engine.views().len() != before {
            self.given.set(before + 1);
        } else if self.engine.has_page() && self.engine.view().said() != page {
            // It does not even load it, which has only this one reason.
            let (view, answer) = &*self.answer.borrow();
            assert_eq!(
                (*view, answer),
                (before, &self.engine.view().said()),
                "{page}"
            );
            self.spared.set(self.spared.get() + 1);
            // What was told last still is what is there.
            return;
        }
        *self.known.borrow_mut() = (page.into(), false);
    }

    /// Something happens to the page that is shown.
    fn happens(&self) {
        self.answer.take();
    }

    /// The server leads on. That only counts for what the application has given.
    fn leads(&self) {
        let views = self.engine.views().len();
        if self.given.get() == views && !self.engine.has_page() {
            self.led.set(views);
        }
    }

    /// A page comes in the view that is shown, where another one may have been.
    fn comes(&self, address: &str, had_page: bool) {
        self.happens();
        let views = self.engine.views().len();
        if self.led.get() == views && !had_page {
            self.answer.replace((views, address.into()));
        }
    }
}

/// Whether what was told last is what is shown, for random orders of all that can happen:
/// engines and pages in the view that is shown and in those before, and an application that
/// also gives something while it is told something.
#[test]
fn what_is_told_last_is_what_is_shown() {
    // Always the same numbers (SplitMix64).
    fn random(state: &mut u64) -> usize {
        *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut next = *state;
        next = (next ^ (next >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        next = (next ^ (next >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((next ^ (next >> 31)) >> 33) as usize
    }
    const PAGES: [&str; 5] = [
        HOME,
        "https://bank.example/pay",
        EVIL,
        "https://evil.example/2",
        "http://other.example/",
    ];
    // What was told, and the view in which that was.
    let mut kinds = std::collections::BTreeMap::<&str, usize>::new();
    let mut state = 20_261_231;
    for sequence in 0..200_000 {
        let all = Alone::new();
        let engine = &all.engine;
        let model = Rc::new(Model {
            engine: Rc::clone(engine),
            known: RefCell::default(),
            given: Cell::default(),
            last: Cell::default(),
            led: Cell::default(),
            answer: RefCell::default(),
            spared: Cell::default(),
        });
        let give = |library: &platform::Browser, what: usize, page: usize| {
            let page_is_new = (page / PAGES.len()).is_multiple_of(2);
            let page = PAGES[page % PAGES.len()];
            match what {
                0..=2 => {
                    // Often the same once more, as a signal does that nobody changes.
                    let last = model.last.get().filter(|_| !page_is_new);
                    model.give(library, last.unwrap_or(page));
                }
                3 => {
                    *model.known.borrow_mut() = (String::new(), false);
                    library.set_html(page).unwrap();
                }
                4 => library.enter(page).unwrap(),
                8 => {
                    *model.known.borrow_mut() = (String::new(), false);
                    library.set_address("").unwrap();
                }
                5 => library.back().unwrap(),
                6 => library.forward().unwrap(),
                _ => library.reload().unwrap(),
            }
        };
        // Each address that is told is one that the page in the view that is shown has or had.
        let gives_back = random(&mut state).is_multiple_of(4);
        let (knows, of, library) = (
            Rc::clone(&model),
            Rc::clone(engine),
            Rc::downgrade(&all.library),
        );
        let gives = random(&mut state);
        let had: Rc<RefCell<Vec<String>>> = Rc::default();
        let has_had = Rc::clone(&had);
        let hear = move |address: String| {
            let page = of.address();
            let page = if page.starts_with("nativane") {
                ""
            } else {
                &page
            };
            assert!(
                address == page || has_had.borrow().contains(&address),
                "{sequence}: told {address:?}, shown {page:?}"
            );
            *knows.known.borrow_mut() = (address, false);
            if gives_back {
                let page = PAGES[gives % PAGES.len()];
                knows.give(&library.upgrade().unwrap(), page);
            }
        };
        all.library.on_address(Box::new(hear)).unwrap();
        let (knows, told) = (Rc::clone(&model), Rc::clone(&all.told));
        let hear = move |why: String| {
            knows.known.borrow_mut().1 = true;
            told.borrow_mut().push(why);
        };
        all.library.on_error(Box::new(hear)).unwrap();

        let mut steps = Vec::new();
        let mut views = engine.views().len();
        for _ in 0..4 + random(&mut state) % 10 {
            let (mut what, page) = (random(&mut state) % 23, random(&mut state));
            let address = PAGES[page % PAGES.len()];
            let all_views = engine.views();
            // Mostly the one that is shown.
            let is_old = random(&mut state).is_multiple_of(4);
            let view = match is_old {
                true => &all_views[random(&mut state) % all_views.len()],
                false => all_views.last().unwrap(),
            };
            let is_shown = Rc::ptr_eq(view, all_views.last().unwrap());
            // An engine tells of a page only what can be.
            let (here, comes) = (view.address(), view.coming());
            // Often what was given comes, or else nearly nothing would ever be shown.
            if comes.is_some() && random(&mut state).is_multiple_of(2) {
                what = 6;
            }
            let origin = |address: &str| address.split('/').take(3).collect::<Vec<_>>().join("/");
            let step = match what {
                0..=2 => {
                    give(&all.library, random(&mut state) % 9, page);
                    "gives"
                }
                5 => {
                    view.begin();
                    if is_shown {
                        model.happens();
                    }
                    "goes"
                }
                21 => {
                    view.redirect();
                    if is_shown {
                        model.leads();
                    }
                    "is led on"
                }
                6..=9 if comes.is_some() || !here.is_empty() => {
                    let had_page = view.has_page();
                    let mut to = comes.unwrap_or_else(|| address.into());
                    // No server is asked for HTML.
                    if !to.starts_with("nativane") && random(&mut state).is_multiple_of(3) {
                        to = address.into();
                        view.redirect();
                        if is_shown {
                            model.leads();
                        }
                    }
                    view.commit(&to, &to);
                    if is_shown {
                        model.comes(&to, had_page);
                    }
                    if !random(&mut state).is_multiple_of(5) {
                        view.first_word();
                    }
                    "arrives"
                }
                // The engine takes it for another one, to which it has begun to go.
                10 if !here.is_empty() => {
                    if is_shown {
                        model.happens();
                    }
                    view.commit(address, PAGES[random(&mut state) % PAGES.len()]);
                    view.first_word();
                    "arrives as another one"
                }
                11 if !here.is_empty() && !here.starts_with("nativane") => {
                    if is_shown {
                        model.happens();
                    }
                    view.push(&format!("{}/#{}", origin(&here), page % 3));
                    "has another address"
                }
                12 if !here.is_empty() => {
                    if is_shown {
                        model.happens();
                    }
                    view.wants();
                    "wants to go"
                }
                13 => {
                    view.answer();
                    "answers"
                }
                14 => {
                    view.fail("It has failed");
                    "fails"
                }
                15 => {
                    view.refuse("foo:");
                    "is refused"
                }
                16 => {
                    view.stop();
                    "is stopped"
                }
                17 => {
                    view.finish();
                    "is finished"
                }
                18 if random(&mut state).is_multiple_of(3) => {
                    view.crash();
                    "crashes"
                }
                19 => {
                    view.title(address);
                    "has a title"
                }
                20 => {
                    engine.idle();
                    "idle"
                }
                _ => {
                    engine.pass(Duration::from_millis(100));
                    "rest"
                }
            };
            *kinds.entry(step).or_default() += 1;
            steps.push(format!("{step} {address} {is_shown}"));
            if engine.views().len() != views {
                views = engine.views().len();
                had.borrow_mut().clear();
            }
            let here = engine.address();
            if !here.is_empty() {
                let here = if here.starts_with("nativane") {
                    String::new()
                } else {
                    here
                };
                had.borrow_mut().push(here);
            }
        }
        // Everything that is under way ends: pages say where they are, and answer.
        for _ in 0..4 {
            let view = engine.view();
            if view.has_page() {
                view.first_word();
                view.wants();
                view.answer();
                had.borrow_mut().push(match view.address() {
                    html if html.starts_with("nativane") => String::new(),
                    address => address,
                });
            }
            all.told();
        }
        let (known, is_error) = &*model.known.borrow();
        let shown = engine.address();
        let shown = if shown.starts_with("nativane") {
            ""
        } else {
            &shown
        };
        // Where nothing is shown it is on its way, there was an error, or nothing was given.
        let (is_right, end) = match engine.has_page() {
            true => (known == shown, "at the end a page"),
            false if engine.view().coming().is_some() => (true, "at the end on its way"),
            false => (*is_error || known.is_empty(), "at the end nothing"),
        };
        assert!(
            is_right,
            "{sequence}: told {known:?}, error {is_error}, shown {shown:?}, after {steps:#?}"
        );
        *kinds.entry(end).or_default() += 1;
        *kinds.entry("is spared a load").or_default() += model.spared.get();
    }
    assert!(kinds["is spared a load"] > 500, "{kinds:?}");
    println!("{kinds:?}");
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
        all.loaded(),
        ["https://a.example/", "https://gone.example/"]
    );
    // Once more, in two ways.
    all.view.address("https://gone.example/");
    all.engine.fail("Could not connect");
    all.view.reload();
    all.engine.arrive();
    assert_eq!(all.loaded(), ["https://gone.example/"; 2]);
    all.view.reload();
    all.engine.arrive();
    assert_eq!(all.loaded(), ["https://gone.example/"]);

    // From a link that leads nowhere the user is still where he was.
    all.heard();
    all.engine.fail("Could not connect");
    assert!(all.engine.has_page());
    assert_eq!(all.loaded(), NOTHING);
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
    assert_eq!(all.loaded(), ["https://a.example/a.zip"]);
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
