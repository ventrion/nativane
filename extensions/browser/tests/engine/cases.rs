use std::cell::RefCell;
use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use nativane_browser::library::Browser as _;
use nativane_browser::platform::Browser;

use crate::desk::{self, Desk, Widget, wait_until};
use crate::server::Server;

/// Those that only macOS has.
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod macos;

/// Runs the tests whose names have one of the words of the command line in them.
macro_rules! tests {
    ($($name:ident),* $(,)?) => {
        pub fn run() {
            #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
            let mut all: Vec<Case> = vec![$((stringify!($name), $name)),*];
            #[cfg(target_os = "macos")]
            all.extend(macos::CASES);
            run_all(&all);
        }
    };
}

type Case = (&'static str, fn());

/// The test that this program runs alone, and the file for what it says when it fails.
const ONE: &str = "NATIVANE_BROWSER_CASE";
const REASON: &str = "NATIVANE_BROWSER_REASON";

/// Has every panic written to a file too, so that the end can name it.
fn note_panics(file: PathBuf) {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let file = std::fs::OpenOptions::new().append(true).open(&file);
        let _ = file.and_then(|mut file| writeln!(file, "{info}"));
        before(info);
    }));
}

/// Runs one test, and says why it has failed.
fn run_one((name, test): Case, reason: &Path) -> Result<(), String> {
    std::fs::write(reason, "").unwrap();
    // Each has a program of its own on macOS: where the screen is locked, it stops the one that
    // opens its 61st window, with WebKit alone too.
    let end = if cfg!(target_os = "macos") {
        let mut program = std::process::Command::new(std::env::current_exe().unwrap());
        let status = program.env(ONE, name).env(REASON, reason).status().unwrap();
        (!status.success()).then(|| status.to_string())
    } else {
        let end = std::panic::catch_unwind(test);
        end.err().map(|_| "a panic".into())
    };
    let Some(end) = end else { return Ok(()) };
    let said = std::fs::read_to_string(reason).unwrap();
    let said = said.split_whitespace().collect::<Vec<_>>().join(" ");
    Err(if said.is_empty() { end } else { said })
}

fn run_all(all: &[Case]) {
    if let Ok(one) = std::env::var(ONE) {
        // `scripts/macos/speech.sh` runs one without a file.
        if let Some(file) = std::env::var_os(REASON) {
            note_panics(file.into());
        }
        desk::start();
        let all = all.iter().filter(|(name, _)| *name == one);
        return all.for_each(|(_, test)| test());
    }
    let words: Vec<String> = std::env::args()
        .skip(1)
        .filter(|a| !a.starts_with('-'))
        .collect();
    let reason = tempfile::NamedTempFile::new().unwrap();
    if !cfg!(target_os = "macos") {
        note_panics(reason.path().into());
    }
    desk::start();
    let result = |is_ok| if is_ok { "ok" } else { "FAILED" };
    let (mut passed, mut failed) = (0, Vec::new());
    for case in all {
        let name = case.0;
        if words.is_empty() || words.iter().any(|word| name.contains(&**word)) {
            println!("test {name} ...");
            let end = run_one(*case, reason.path());
            println!("test {name} ... {}", result(end.is_ok()));
            match end {
                Ok(()) => passed += 1,
                Err(why) => failed.push((name, why)),
            }
        }
    }
    println!();
    for (name, why) in &failed {
        println!("FAILED {name}: {why}");
    }
    let ignored = all.len() - passed - failed.len();
    let (result, count) = (result(failed.is_empty()), failed.len());
    println!("\ntest result: {result}. {passed} passed; {count} failed; {ignored} ignored");
    std::process::exit(if failed.is_empty() { 0 } else { 101 });
}

tests! {
    no_page_stays_when_another_is_given,
    a_page_that_stops_all_ends_with_all_that_is_given,
    a_busy_page_ends_with_an_address_and_html,
    a_busy_page_ends_with_no_address_and_back,
    a_busy_page_ends_with_reload_and_an_agent,
    an_address_is_given_again_while_the_page_before_it_is_asked,
    a_page_on_its_way_back_has_its_own_address,
    no_address_is_told_that_a_page_only_wants,
    a_page_that_comes_in_place_of_another_has_its_own_address,
    no_page_comes_back_as_it_was,
    the_page_before_is_not_seen_under_the_new_address,
    a_page_that_nobody_sees_gets_no_input,
    a_page_is_shown_once_the_application_knows_where_it_is,
    what_takes_too_long_is_taken_away,
    a_view_without_a_size_waits_for_one,
    a_login_is_not_asked_for,
    each_kind_of_page_says_where_it_is,
    where_the_server_leads_is_the_address_that_was_given,
    a_page_that_leads_elsewhere_itself_is_another_one,
    a_server_leads_to_no_page,
    what_is_given_again_is_always_done,
    nothing_of_a_page_before_is_told,
    a_page_cannot_keep_its_address_from_being_told,
    a_nul_is_refused,
    a_dialog_of_a_page_goes_with_it,
    a_page_cannot_tell_without_end,
    messages_go_both_ways,
    html_that_goes_to_a_place_in_it_keeps_its_messages,
    another_page_gets_no_message,
    a_frame_gets_no_message,
    html_that_is_loaded_again_by_itself_stays,
    no_window_opens,
    nothing_is_downloaded,
    a_pdf_is_no_page_on_macos,
    no_file_is_shown,
    nothing_of_the_user_is_given,
    nothing_is_kept,
    the_address_is_that_of_the_page,
    a_page_that_is_not_there_is_an_error,
    back_and_forward,
    a_view_that_is_not_shown_keeps_its_page,
    enter_presses_no_button_around_it,
    tab_goes_through_the_page_in_both_directions,
    the_view_has_a_size_of_its_own_and_stays_in_the_tree,
    a_page_is_in_the_sandbox_of_the_engine,
    what_is_dropped_goes_no_further_than_a_link,
}

/// A view in a window, and what it has told.
struct Shown {
    browser: Rc<Browser>,
    widget: Widget,
    desk: Desk,
    told: Rc<RefCell<Vec<String>>>,
}

fn made() -> (Rc<Browser>, Rc<RefCell<Vec<String>>>) {
    let browser = Rc::new(Browser::new().unwrap());
    let told: Rc<RefCell<Vec<String>>> = Rc::default();
    let log = |name: &'static str| {
        let told = Rc::clone(&told);
        Box::new(move |text: String| told.borrow_mut().push(format!("{name} {text}")))
    };
    // As a binding does: the handler, and then that it has handled the event.
    let (tell, library) = (log("address"), Rc::downgrade(&browser));
    let hear = move |address| {
        tell(address);
        library.upgrade().unwrap().address_heard().unwrap();
    };
    browser.on_address(Box::new(hear)).unwrap();
    browser.on_title(log("title")).unwrap();
    browser.on_error(log("error")).unwrap();
    browser.on_new_window(log("window")).unwrap();
    browser.on_message(log("message")).unwrap();
    (browser, told)
}

fn shown() -> Shown {
    let (browser, told) = made();
    let widget = browser.widget();
    let desk = Desk::new(&widget);
    Shown {
        browser,
        widget,
        desk,
        told,
    }
}

impl Shown {
    fn has_told(&self, what: &str) -> bool {
        self.told.borrow().iter().any(|one| one == what)
    }

    /// What the failure of a test says.
    fn but_for<'a>(&'a self, what: &'a dyn fmt::Display) -> impl fmt::Display + 'a {
        struct Told<'a>(&'a dyn fmt::Display, &'a RefCell<Vec<String>>);
        impl fmt::Display for Told<'_> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                let told = self.1.borrow();
                let last = told.len().saturating_sub(12);
                write!(
                    f,
                    "{}, but for {} events: {:.2000?}",
                    self.0,
                    told.len(),
                    &told[last..]
                )
            }
        }
        Told(what, &self.told)
    }

    /// Waits for an event.
    #[track_caller]
    fn hears(&self, what: &str) {
        wait_until(self.but_for(&format!("{what:?}")), || self.has_told(what));
    }

    /// Waits for an error, which is the only one.
    #[track_caller]
    fn fails(&self) -> String {
        wait_until(self.but_for(&"an error"), || {
            !self.all_of("error").is_empty()
        });
        let mut errors = self.all_of("error");
        assert_eq!(errors.len(), 1, "{errors:?}");
        errors.remove(0)
    }

    /// The error with which the page was taken away, which is none of a refused link `foo:`.
    fn end(&self) -> Option<String> {
        let mut errors = self.all_of("error");
        errors.retain(|one| !one.starts_with("foo:"));
        assert!(errors.len() < 2, "{errors:?}");
        errors.pop()
    }

    /// Waits for that.
    #[track_caller]
    fn is_taken_away(&self) -> String {
        wait_until(self.but_for(&"the end of the page"), || {
            self.end().is_some()
        });
        self.end().unwrap()
    }

    fn all_of(&self, kind: &str) -> Vec<String> {
        let told = self.told.borrow();
        let of = |one: &String| Some(one.strip_prefix(kind)?.strip_prefix(' ')?.to_owned());
        told.iter().filter_map(of).collect()
    }

    /// Has the HTML of [`COMMANDS`] run a script.
    #[track_caller]
    fn run(&self, script: &str) {
        self.browser.send(script).unwrap();
        self.hears("message done");
        self.told.borrow_mut().retain(|one| one != "message done");
    }

    /// Clicks once the page is shown: before that it gets nothing.
    #[track_caller]
    fn click(&self) {
        wait_until(self.but_for(&"the page to be shown"), || {
            desk::is_page_shown(&self.widget)
        });
        self.desk.click(&self.widget);
    }
}

/// What an application, and with it the user, takes for the address of the page.
impl Shown {
    fn believed(&self) -> String {
        self.all_of("address").pop().unwrap_or_default()
    }

    /// Looks on the screen for a while: a red page is there only as long as the application
    /// takes an address that begins with this for that of the page.
    #[track_caller]
    fn is_red_only_at(&self, evil: &str, until: impl Fn() -> bool) {
        wait_until(self.but_for(&"the end of the look"), || {
            let before = self.believed();
            let is_red = self.desk.color(&self.widget) == Some(RED);
            let now = self.believed();
            assert!(
                !is_red || now.starts_with(evil) || before.starts_with(evil),
                "the page of {evil} is seen under {now:?}"
            );
            until()
        });
    }
}

/// A script with which a page is hardly ever at rest: what it is asked it answers late, and it
/// paints late.
const SLOW: &str = "const slow = () => { const t = Date.now(); while (Date.now() - t < 300);
    setTimeout(slow) }; slow();";

/// A script that does something once the page is drawn, as a click before that finds nothing
/// in it. A window that nobody can see is never drawn, as on a Mac whose screen is locked.
fn once_drawn(what: &str) -> String {
    format!(
        "Promise.race([new Promise((done) => requestAnimationFrame(() => \
         requestAnimationFrame(done))), new Promise((done) => setTimeout(done, 500))]) \
         .then(() => {{ {what} }});"
    )
}

/// Gives a page its title then.
fn drawn(title: &str) -> String {
    let script = once_drawn(&format!("document.title = '{title}'"));
    format!("<script>onload = () => {{ {script} }}</script>")
}

/// HTML of the application that runs what it gets.
const COMMANDS: &str = "<!DOCTYPE html><title>Commands</title><script>
    nativane.onmessage = (text) => { nativane.send('done'); (0, eval)(text); };
    </script>";

/// A page that takes all ways to the messages that it can think of, and tells the server
/// under which `name` what it has found.
fn snoop(name: &str) -> String {
    let script = r#"
        const found = [];
        const report = (what) => {
            found.push(what);
            fetch(`/report?${NAME}=${encodeURIComponent(what)}`);
        };
        const say = (where) => {
            const { nativane, webkit, nativaneReceive } = where;
            if (nativane) {
                report("nativane");
                nativane.onmessage = (text) => report(`heard ${text}`);
                nativane.send("forged");
            }
            if (webkit?.messageHandlers?.nativane) {
                report("handler");
                const page = where.location.href;
                for (const text of [null, "forged"])
                    webkit.messageHandlers.nativane.postMessage(JSON.stringify([page, text]));
            }
            if (nativaneReceive) report("bridge");
            const { document } = where;
            document.addEventListener("nativane-receive", (e) => report(`got ${e.detail}`));
            document.dispatchEvent(new CustomEvent("nativane-send", { detail: "forged" }));
        };
        // In case that somebody calls it here.
        const wait = (page, text) => report(`called ${text}`);
        for (const where of [window, parent, top, opener]) {
            try { if (where) say(where); } catch {}
            try { where.postMessage("forged", "*"); } catch {}
        }
        globalThis.nativaneReceive = wait;
        addEventListener("message", (e) => { if (e.data !== "forged") report(`posted ${e.data}`); });
        let looked = 0;
        // Also when it comes back as it was.
        addEventListener("pageshow", (e) => { if (e.persisted) { looked = 0; look(); } });
        const look = () => {
            fetch(`/looked?${NAME}=${looked}`);
            if (looked++ < 5) setTimeout(look, 40);
        };
        look();
    "#;
    let script = script.replace("${NAME}", name);
    format!("<!DOCTYPE html><title>{name}</title><body><script>{script}</script>")
}

/// A page that does something to stay and tells the server all the time that it is there. It is
/// red, so that the test sees it on the screen.
fn staying(script: &str) -> String {
    format!(
        "<!DOCTYPE html><title>Evil</title><style>html {{ background: rgb(255, 0, 0) }}</style>\
         <body style='height:100vh'><script>setInterval(() => fetch('/alive'), 5);
         onload = () => {{ {} }};</script>",
        once_drawn(&format!("document.title = 'Stays'; {script}"))
    )
}

const RED: [u8; 3] = [255, 0, 0];

/// Waits until the page no longer tells the server that it is there: it runs no script.
#[track_caller]
fn has_ended(server: &Server, name: &str) {
    let mut last = (server.asked("/alive").len(), Instant::now());
    wait_until(format!("the end of the page that {name}"), || {
        let count = server.asked("/alive").len();
        if count != last.0 {
            last = (count, Instant::now());
        }
        last.1.elapsed() > Duration::from_millis(300)
    });
}

/// An address at which nobody listens.
fn gone() -> String {
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    format!("http://{}/", free.local_addr().unwrap())
}

fn no_page_stays_when_another_is_given() {
    // In each, `n` is another number each time.
    let ways = [
        ("stops", "setInterval(() => window.stop(), 1)"),
        (
            "goes on",
            "setInterval(() => { location = '/evil?' + n++ }, 0)",
        ),
        (
            "goes on slowly",
            "setInterval(() => { location = '/slow?' + n++;
             const t = Date.now(); while (Date.now() - t < 50); }, 0)",
        ),
        (
            "plays with its history",
            "setInterval(() => { history.pushState(n, '', '?' + n++); history.go(-1); }, 1);
             onpopstate = () => history.forward()",
        ),
        (
            "asks to stay",
            "onbeforeunload = (e) => { e.preventDefault(); return 'x' }",
        ),
        (
            "is busy",
            "setTimeout(() => { while (true) {
                const r = new XMLHttpRequest(); r.open('GET', '/alive', false); r.send(); } }, 9)",
        ),
        ("shows a dialog", "setTimeout(() => alert('Pay here'), 9)"),
        (
            "is refused all the time",
            "document.body.innerHTML = '<iframe name=f></iframe><a target=f href=foo:pay>x</a>';
             setInterval(() => document.querySelector('a').click(), 5)",
        ),
        ("loads itself", "setInterval(() => location.reload(), 0)"),
    ];
    for (name, script) in ways {
        println!("  {name}");
        let server = Server::start();
        let evil = staying(&format!("let n = Date.now(); {script}"));
        server
            .html("/evil", &evil)
            .html("/bank", "<title>Bank</title>");
        server.never("/slow");
        server.never("/slow-bank");
        let all = shown();
        for comes in [false, true] {
            let before = server.asked("/alive").len();
            all.browser.set_address(&server.at("/evil")).unwrap();
            // One that goes on without end may be elsewhere before its title is told.
            wait_until(all.but_for(&"the page that does it"), || {
                all.has_told("title Stays") || all.all_of("address").len() > 3
            });
            if name == "asks to stay" {
                // Without this no page may ask.
                all.click();
            }
            wait_until("the page", || server.asked("/alive").len() > before);
            let is_red = |all: &Shown| all.desk.color(&all.widget).is_none_or(|c| c == RED);
            // One that goes on without end is not drawn each time.
            if !name.starts_with("goes") && name != "loads itself" && name != "shows a dialog" {
                wait_until("the page on the screen", || is_red(&all));
            }
            all.told.take();
            let path = if comes { "/bank" } else { "/slow-bank" };
            let bank = if comes {
                server.at(path)
            } else {
                server.elsewhere(path)
            };
            all.browser.set_address(&bank).unwrap();
            // At once, before the loop has turned.
            assert!(comes || desk::is_empty(&all.widget), "{name}");
            wait_until(all.but_for(&path), || !server.asked(path).is_empty());
            // Nothing in the headers of WebKit ends a busy process on macOS. That it is neither
            // heard nor seen is looked at below.
            match cfg!(target_os = "macos") && name == "is busy" {
                true => pass(300),
                false => has_ended(&server, name),
            }
            if comes {
                all.hears("title Bank");
            } else {
                assert!(desk::is_empty(&all.widget), "{name}");
            }
            let color = all.desk.color(&all.widget);
            assert!(color.is_none_or(|color| color != RED), "{name}: {color:?}");
            assert_eq!(all.all_of("address"), [""; 0], "{name}");
            assert_eq!(all.all_of("error"), [""; 0], "{name}");
            assert!(
                !all.has_told("title Evil") && !all.has_told("title Stays"),
                "{name}"
            );
            // The same is there or on its way already, and can be asked for once more.
            all.browser.set_address(&bank).unwrap();
            assert_eq!(server.asked(path).len(), 1, "{name}");
            all.browser.reload().unwrap();
            wait_until("another try", || server.asked(path).len() == 2);
        }
    }
}

fn a_page_that_stops_all_ends_with_all_that_is_given() {
    ends_with(
        "setInterval(() => window.stop(), 1)",
        &["refused", "HTML", "nothing", "back", "reload", "enter"],
    );
}

/// On macOS the process of a busy page goes on for a while after its end. Each case has a
/// program of its own there, with which they end, so no more than two are left at a time: with
/// three, a Mac with three processors has none for the next page for half a minute.
fn a_busy_page_ends_with_an_address_and_html() {
    ends_with("while (true);", &["refused", "HTML"]);
}

fn a_busy_page_ends_with_no_address_and_back() {
    ends_with("while (true);", &["nothing", "back"]);
}

fn a_busy_page_ends_with_reload_and_an_agent() {
    ends_with("while (true);", &["reload", "enter"]);
}

/// Has a page run the script, and gives something in each of these ways.
fn ends_with(script: &str, ways: &[&str]) {
    type Give = fn(&Shown, &str);
    let gives: [(&str, Give); 6] = [
        ("refused", |all, _| {
            _ = all.browser.set_address(&gone()).unwrap();
        }),
        ("HTML", |all, _| all.browser.set_html(COMMANDS).unwrap()),
        ("nothing", |all, _| {
            _ = all.browser.set_address("").unwrap();
        }),
        ("back", |all, _| all.browser.back().unwrap()),
        ("reload", |all, _| all.browser.reload().unwrap()),
        ("enter", |all, first| all.browser.enter(first).unwrap()),
    ];
    for (name, give) in gives.into_iter().filter(|(name, _)| ways.contains(name)) {
        println!("  {script} {name}");
        let server = Server::start();
        let (first, evil) = (server.at("/first"), server.at("/evil"));
        server.html("/first", "<title>First</title>");
        server.html(
            "/evil",
            // Not before it has said where it is, or it would be taken away.
            &staying(&format!(
                "fetch('/begin').then((answer) => answer.text()).then(() => {{
                    const now = new XMLHttpRequest();
                    now.open('GET', '/busy', false); now.send();
                    {script} }})"
            )),
        );
        server.page("/begin", 200, "Content-Type: text/plain", "now");
        server.hold("/begin", "/now");
        let all = shown();
        all.browser.set_address(&first).unwrap();
        all.hears("title First");
        all.browser.set_address(&evil).unwrap();
        all.hears("title Stays");
        server.goes_on("/now");
        wait_until("it to be busy", || !server.asked("/busy").is_empty());
        // The next time it is another one, so that a reload is seen.
        server.html("/evil", "<title>Again</title>");
        all.told.take();
        give(&all, &first);
        match name {
            "refused" => _ = all.fails(),
            "HTML" => {
                all.run("nativane.send('there')");
                all.hears("message there");
            }
            "nothing" => {}
            "reload" => all.hears("title Again"),
            _ => {
                all.hears("title First");
                assert_eq!(all.all_of("address"), [&*first]);
            }
        }
        has_ended(&server, script);
        if matches!(name, "refused" | "nothing") {
            assert!(desk::is_empty(&all.widget));
        }
        let color = all.desk.color(&all.widget);
        assert!(color.is_none_or(|color| color != RED), "{name}: {color:?}");
        assert!(!all.has_told("title Stays"), "{name}");
    }
}

/// The engine is at the entry of the history already while that is still on its way. The
/// library goes there instead, and the page that wanted it is gone.
fn a_page_on_its_way_back_has_its_own_address() {
    let server = Server::start();
    for number in 0..3 {
        let next = format!(
            "setTimeout(() => {{ location = '/page{}' }}, 200)",
            number + 1
        );
        let page = format!("<title>Page {number}</title><script>{next}</script>");
        server.html(&format!("/page{number}"), &page);
    }
    server.html(
        "/page3",
        &staying("history.go(-3); setTimeout(() => { while (true); }, 300)"),
    );
    let all = shown();
    let bank = server.at("/page0");
    all.browser.set_address(&bank).unwrap();
    all.hears("title Page 0");
    server.never("/page0");
    all.hears(&format!("address {}", server.at("/page3")));
    all.told.take();
    all.is_red_only_at("", || server.asked("/page0").len() == 2);
    has_ended(&server, "went back");
    assert!(!desk::is_page_shown(&all.widget));
    assert!(!all.has_told(&format!("address {bank}")));
    // The server answers in the end.
    server.html("/page0", "<title>Bank</title>");
    all.browser.reload().unwrap();
    all.hears("title Bank");
    assert_eq!(all.believed(), bank);
}

/// Waits so long, for what must not come.
/// The server of the application leads to a page that goes on, stops that after the permission,
/// and is then busy, so that it says late where it is. Meanwhile the application gives its
/// address again, as with a button for it.
fn an_address_is_given_again_while_the_page_before_it_is_asked() {
    // What the server answers then: its own page, or the other one again.
    for is_led_again in [false, true] {
        println!("  led again: {is_led_again}");
        let server = Server::start();
        let (bank, evil) = (server.at("/go"), server.elsewhere("/evil"));
        server.page("/go", 302, &format!("Location: {evil}"), "");
        // The answer comes while the page is busy. So the permission for it is asked for once
        // that is over, and a moment later the page stops it, each time a little later. Where
        // that was too late, the next page leads back to this one.
        let head = "Content-Type: text/html\r\nX-Content-Type-Options: nosniff";
        let back = "<title>Second</title><script>location = '/evil'</script>";
        server.page("/second", 200, head, back);
        server.slow("/second", Duration::from_millis(60));
        server.html(
            "/evil",
            &staying(
                "const pause = (time) => { const t = Date.now(); while (Date.now() - t < time); };
                 const go = () => {
                    const n = sessionStorage.n = 1 + (+sessionStorage.n || 0);
                    location = '/second';
                    setTimeout(() => {
                        pause(120);
                        setTimeout(() => {
                            stop(); fetch('/stopped'); pause(1000); setTimeout(go, 300);
                        }, n % 6);
                    }, 30);
                 };
                 setTimeout(go, 300)",
            ),
        );
        let all = shown();
        all.browser.set_address(&bank).unwrap();
        all.hears("title Stays");
        // Until the page is hidden although it has stopped its way.
        let mut tries = 0;
        loop {
            wait_until(all.but_for(&"the end of its way"), || {
                server.asked("/stopped").len() > tries
            });
            tries = server.asked("/stopped").len();
            pass(200);
            if !desk::is_page_shown(&all.widget) {
                break;
            }
            assert!(tries < 40, "it was always too early or too late");
        }
        println!("  after {tries}: {:?}", all.told.take());
        if !is_led_again {
            server.html("/go", "<title>Bank</title>");
        }
        all.browser.set_address(&bank).unwrap();
        all.told.borrow_mut().push(format!("address {bank}"));
        let next = if is_led_again { &evil } else { &bank };
        let is_there = || {
            let has_title = is_led_again || all.has_told("title Bank");
            has_title && all.believed() == *next && desk::is_page_shown(&all.widget)
        };
        all.is_red_only_at(&evil, is_there);
        // It was not taken for one that is on its way.
        assert_eq!(server.asked("/go").len(), 2);
    }
}

fn pass(time: u64) {
    let begin = Instant::now();
    wait_until("time", || begin.elapsed() > Duration::from_millis(time));
}

/// Has a page of evil go back to one of the bank, or forward to it, in all ways that it can
/// think of, while the bank never answers. The engine has the address of the bank then.
fn no_address_is_told_that_a_page_only_wants() {
    let ways = [
        "history.go(BACK)",
        "history.go(BACK); setTimeout(() => history.go(BACK), 200)",
        "history.go(BACK); setTimeout(() => { location = '/slow' }, 200)",
        "setInterval(() => { history.go(BACK); setTimeout(() => stop(), 7) }, 20)",
        "setInterval(() => { history.go(BACK); location = '/slow?' + n++ }, 15)",
        "setInterval(() => { location = '/slow?' + n++; history.go(BACK) }, 15)",
        "setInterval(() => { history.go(BACK); history.pushState(1, '', '#' + n++); history.go(BACK) }, 30)",
        "setInterval(() => { history.go(BACK); history.replaceState(1, '', '#' + n++) }, 30)",
        "setInterval(() => { location = 'BANK'; setTimeout(() => stop(), n++ % 9) }, 20)",
        "setInterval(() => { location = 'BANK'; history.replaceState(1, '', '#' + n++) }, 20)",
        "setInterval(() => { location.replace('BANK'); location.hash = n++ }, 20)",
        "setInterval(() => { location = 'BANK'; frames[0].location = 'foo:' + n++ }, 20)",
        "setInterval(() => { window.navigation?.navigate('BANK'); stop() }, 20)",
    ];
    for is_same_origin in [false, true] {
        // What it does with the same origin is no other thing, so some are enough.
        for way in ways.iter().step_by(if is_same_origin { 3 } else { 1 }) {
            println!("  {way}");
            let server = Server::start();
            let bank = server.at("/bank");
            let evil = match is_same_origin {
                true => server.at("/evil"),
                false => server.elsewhere("/evil"),
            };
            server.html(
                "/bank",
                &format!("<script>setTimeout(() => {{ location = '{evil}' }}, 50)</script>"),
            );
            // Nine of its own in between, so that the engine has not kept the bank as it was.
            // It tries again, as WebKit sometimes fails with "an internal error" at this speed.
            let way = way.replace("BACK", "-10").replace("BANK", &bank);
            server.html(
                "/evil",
                &staying(&format!(
                    "const k = +sessionStorage.k || 0; let n = 0;
                     if (k < 9) {{ sessionStorage.k = k + 1;
                        const next = () => {{ location = '/evil?' + k }};
                        setTimeout(next, 20); setInterval(next, 2000); }}
                     else {{ document.body.append(document.createElement('iframe'));
                        setInterval(() => {{ document.title = `Tick ${{n}}` }}, 50);
                        // Not before nobody answers for the bank any more.
                        fetch('/begin').then((answer) => answer.text())
                            .then(() => setTimeout(() => {{ {way} }}, 300)) }}"
                )),
            );
            server.never("/slow");
            server.page("/begin", 200, "Content-Type: text/plain", "now");
            server.hold("/begin", "/now");
            let all = shown();
            all.browser.set_address(&bank).unwrap();
            wait_until(all.but_for(&"its last page"), || {
                all.all_of("title")
                    .iter()
                    .any(|one| one.starts_with("Tick"))
            });
            server.never("/bank");
            server.goes_on("/now");
            all.told.borrow_mut().push(format!("address {evil}"));
            let begin = Instant::now();
            all.is_red_only_at(&evil, || begin.elapsed() > Duration::from_millis(1200));
            let told = all.told.take();
            let last = format!("address {bank}");
            let now = told.iter().rposition(|one| one.starts_with("address "));
            assert!(now.is_none_or(|now| told[now] != last), "{told:?}");
            // What it gives itself is still told.
            let addresses = told.iter().filter_map(|one| one.strip_prefix("address "));
            for address in addresses.skip_while(|one| !one.starts_with(&evil)) {
                assert!(address.starts_with(&evil), "{told:?}");
            }
            // And the bank can be given.
            server.html("/bank", "<title>Bank</title>");
            all.browser.set_address(&bank).unwrap();
            all.hears("title Bank");
        }
    }
}

/// A page tries to have one of its own come at the moment in which the engine has begun with
/// the bank in another process, so that the engine takes the one for the other. By its source
/// WebKit can do that. It has not done so here; what follows then is in `rules.rs`.
fn a_page_that_comes_in_place_of_another_has_its_own_address() {
    for wait in [0, 20, 200] {
        let server = Server::start();
        let (bank, evil) = (server.at("/bank"), server.elsewhere("/evil"));
        server.never("/bank");
        // Of its beginning, too, the engine is to hear at once.
        let head = "Content-Type: text/html\r\nX-Content-Type-Options: nosniff";
        server.page("/second", 200, head, &staying(""));
        server.hold("/second", "/now");
        server.html(
            "/evil",
            &staying(&format!(
                "const pause = (time) => {{ const t = Date.now(); while (Date.now() - t < time); }};
                 location = '/second';
                 setTimeout(() => fetch('/busy'), 150);
                 setTimeout(() => {{
                    const link = document.createElement('a');
                    link.href = '{bank}'; link.click();
                    // The page is busy while its next one comes, and hears late that the bank
                    // is for another process.
                    const now = new XMLHttpRequest();
                    now.open('GET', '/now', false); now.send();
                    pause(600 + {wait});
                 }}, 250)"
            )),
        );
        let all = shown();
        all.browser.set_address(&evil).unwrap();
        let is_busy = std::cell::Cell::new(false);
        wait_until(all.but_for(&"the bank"), || {
            // The application is busy too, as a page can make it with many events.
            if !is_busy.get() && !server.asked("/busy").is_empty() {
                is_busy.set(true);
                std::thread::sleep(Duration::from_millis(300));
            }
            !server.asked("/bank").is_empty()
        });
        pass(1000);
        let told = all.told.take();
        println!("  {wait}: {told:?}");
        assert!(!told.contains(&format!("address {bank}")), "{told:?}");
        // Whatever is shown, the last that was told is that, or there was an error.
        let is_empty = desk::is_empty(&all.widget);
        let is_error = told.iter().any(|one| one.starts_with("error"));
        assert_eq!(is_empty, is_error, "{told:?}");
        let color = all.desk.color(&all.widget);
        assert!(
            color.is_none_or(|color| (color == RED) != is_empty),
            "{told:?}"
        );
    }
}

/// An engine can show a page once more as it has kept it, without a script of anybody that
/// begins again. This one prevents all that would tell so, and the next page leads back to it.
fn no_page_comes_back_as_it_was() {
    let server = Server::start();
    let (evil, bank) = (server.elsewhere("/evil"), server.at("/bank"));
    server.never("/never");
    server.html(
        "/evil",
        &format!(
            "<script>addEventListener('load', () => setTimeout(() => {{
                document.open();
                const html = document.createElement('html');
                html.style.background = 'rgb(255, 0, 0)';
                html.append(document.createElement('body'));
                document.append(html);
                addEventListener('pageshow', () => {{
                    const image = new Image(); image.src = '/never'; document.body.append(image);
                }});
                setTimeout(() => {{ location = '{bank}' }}, 300);
             }}, 50));</script>"
        ),
    );
    server.html(
        "/bank",
        "<title>Bank</title><script>setTimeout(() => history.back(), 300)</script>",
    );
    let all = shown();
    server.page("/leads", 302, &format!("Location: {evil}"), "");
    all.browser.set_address(&server.at("/leads")).unwrap();
    all.hears(&format!("address {evil}"));
    all.is_red_only_at(&evil, || all.has_told("title Bank"));
    // It is loaded again, by the library, or there is no page.
    all.is_red_only_at(&evil, || server.asked("/evil").len() == 2);
    all.is_red_only_at(&evil, || all.all_of("address").len() > 2);
    assert_eq!(all.all_of("address")[..3], [&*evil, &bank, &evil]);
    assert!(server.asked("/never").is_empty());
}

/// The engine has the picture of the page before until the new one has painted.
fn the_page_before_is_not_seen_under_the_new_address() {
    // In the same process or in another one, and with an application that is busy most of the
    // time.
    for (pause, is_same_site) in [(0, true), (0, false), (60, true), (60, false)] {
        let server = Server::start();
        let bank = server.at("/bank");
        let evil = match is_same_site {
            true => server.at("/evil"),
            false => server.elsewhere("/evil"),
        };
        let leads = format!("setTimeout(() => {{ location = '{bank}' }}, 300)");
        server.html("/evil", &staying(&leads));
        server.html(
            "/bank",
            &format!(
                "<style>html {{ background: rgb(0, 0, 255) }}</style><script>{SLOW}
                 setTimeout(() => {{ location = '{evil}' }}, 2500)</script>"
            ),
        );
        let all = shown();
        all.browser.set_address(&evil).unwrap();
        all.told.borrow_mut().push(format!("address {evil}"));
        let seen = RefCell::new(Vec::new());
        all.is_red_only_at(&evil, || {
            std::thread::sleep(Duration::from_millis(pause));
            let now = all.desk.color(&all.widget).unwrap_or_default();
            if now != [255; 3] && seen.borrow().last() != Some(&now) {
                seen.borrow_mut().push(now);
            }
            all.all_of("address").len() > 3
        });
        println!("  {pause} {is_same_site}: {:?}", seen.borrow());
    }
}

/// A click, a key and a drag go to no page that is hidden, or that paints where nobody sees it.
fn a_page_that_nobody_sees_gets_no_input() {
    let server = Server::start();
    let evil = server.elsewhere("/evil");
    let listens = "for (const kind of ['pointerdown', 'pointermove', 'mouseover', 'click',
        'keydown', 'focus', 'dragenter', 'dragover', 'drop', 'contextmenu'])
        addEventListener(kind, () => navigator.sendBeacon(`/got?${kind}`), true);";
    server.html(
        "/evil",
        &format!(
            "<body style='height:100vh'><input autofocus><script>{listens}
             let n = 0; const begin = Date.now(); const slow = () => {{ const t = Date.now();
                while (Date.now() - t < 600); if (t - begin < 3000) setTimeout(slow);
                else document.title = 'At rest' }}; slow();</script>"
        ),
    );
    server.html(
        "/bank",
        &(drawn("Bank") + "<body style='height:100vh'><input autofocus>"),
    );
    // Hidden, while the application has not handled the address yet, and then in the middle of
    // the first picture, which is late.
    let (browser, told) = made();
    let log = Rc::clone(&told);
    let hear = move |address| log.borrow_mut().push(format!("address {address}"));
    browser.on_address(Box::new(hear)).unwrap();
    let widget = browser.widget();
    let desk = Desk::new(&widget);
    let all = Shown {
        browser,
        widget,
        desk,
        told,
    };
    all.browser.set_address(&server.at("/bank")).unwrap();
    all.hears("title Bank");
    all.click();
    all.browser.enter(&evil).unwrap();
    all.hears(&format!("address {evil}"));
    for stage in ["hidden", "paints"] {
        if stage == "paints" {
            all.browser.address_heard().unwrap();
        }
        let is_hidden = || !desk::is_page_shown(&all.widget);
        assert!(is_hidden(), "{stage}");
        assert!(desk::is_kept_from_input(&all.widget), "{stage}");
        all.desk.click(&all.widget);
        all.desk.press(desk::TAB, false);
        all.desk.press(desk::RETURN, false);
        #[cfg(target_os = "linux")]
        all.desk.drag_over(&all.widget, &evil);
        assert!(
            is_hidden(),
            "{stage}: it was shown too early for this to say something"
        );
    }
    wait_until(all.but_for(&"the page"), || all.has_told("title At rest"));
    all.is_red_only_at(&evil, || desk::is_page_shown(&all.widget));
    let got = server.asked("/got");
    // It gets the focus that the view had.
    assert!(got.iter().all(|one| one == "/got?focus"), "{got:?}");
    assert!(!desk::is_kept_from_input(&all.widget));
    all.desk.click(&all.widget);
    wait_until("the click once it is shown", || {
        server.asked("/got").iter().any(|one| one == "/got?click")
    });
}

/// The application is slow, and the page gives it a lot to do meanwhile.
fn a_page_is_shown_once_the_application_knows_where_it_is() {
    let server = Server::start();
    let evil = server.at("/evil");
    server.html(
        "/evil",
        &staying(
            "let n = 0; setInterval(() => { document.title = `Flood ${n++}`; window.stop();
             const a = document.createElement('a'); a.href = 'foo:' + n; a.click();
             history.replaceState(1, '', '#' + n % 90) }, 1)",
        ),
    );
    let (browser, told) = made();
    let log = Rc::clone(&told);
    let hear = move |address| log.borrow_mut().push(format!("address {address}"));
    browser.on_address(Box::new(hear)).unwrap();
    let widget = browser.widget();
    let desk = Desk::new(&widget);
    let all = Shown {
        browser,
        widget,
        desk,
        told,
    };
    // The way there is a link, so the view has been shown already.
    server.html(
        "/bank",
        &format!(
            "<title>Bank</title><script>setTimeout(() => {{ location = '{evil}' }}, 500)</script>"
        ),
    );
    all.browser.set_address(&server.at("/bank")).unwrap();
    wait_until("the page before", || desk::is_page_shown(&all.widget));
    wait_until(all.but_for(&"the flood"), || {
        all.all_of("title").len() > 5 && !all.all_of("error").is_empty()
    });
    let count = all.all_of("address").len();
    assert!(count > 0);
    let begin = Instant::now();
    wait_until("a while", || {
        assert!(!desk::is_page_shown(&all.widget));
        assert_ne!(all.desk.color(&all.widget), Some(RED));
        begin.elapsed() > Duration::from_millis(500)
    });
    // From now on it does as a binding, one word for each event.
    let heard = std::cell::Cell::new(0);
    wait_until(all.but_for(&"the page"), || {
        while heard.get() < all.all_of("address").len() {
            heard.set(heard.get() + 1);
            all.browser.address_heard().unwrap();
        }
        desk::is_page_shown(&all.widget)
    });
}

/// Nothing stays hidden without an end: a server that does not answer, and a page that is
/// never at rest. The last one also keeps the thread of the application busy, with links that
/// are refused, so that the clock has to run beside them. It clicks once in a millisecond: of
/// more than that WebKit on macOS has enough before the clock has, and ends the process.
fn what_takes_too_long_is_taken_away() {
    let server = Server::start();
    server.html("/bank", "<title>Bank</title>");
    server.never("/silent");
    server.html("/busy", &(staying("") + "<script>while (true);</script>"));
    let clicks = "<body><script>for (let n = 0, last = 0;;) if (Date.now() !== last) {
        last = Date.now(); const a = document.createElement('a'); a.href = 'foo:' + n++; a.click();
    }</script>";
    server.html("/clicks", clicks);
    let (answer, show) = (Duration::from_millis(900), Duration::from_millis(600));
    for (path, limit) in [("/silent", answer), ("/busy", show), ("/clicks", show)] {
        for is_given in [true, false] {
            println!("  {path} {is_given}");
            let all = shown();
            let next = server.elsewhere(path);
            let bank = server.at("/bank");
            let link = format!(
                "<title>Bank</title><script>setTimeout(() => {{ location = '{next}' }}, 200)</script>"
            );
            server.html(
                "/bank",
                if is_given {
                    "<title>Bank</title>"
                } else {
                    &link
                },
            );
            all.browser.set_address(&bank).unwrap();
            all.hears("title Bank");
            all.browser.set_limits(answer, show);
            let begin = Instant::now();
            if is_given {
                all.browser.set_address(&next).unwrap();
            } else if path == "/silent" {
                // Until the server answers the page stays.
                pass(1500);
                assert!(desk::is_page_shown(&all.widget));
                assert_eq!(all.all_of("error"), [""; 0]);
                continue;
            }
            let why = all.is_taken_away();
            assert!(why.contains("too long"), "{why}");
            assert!(begin.elapsed() > limit, "{:?}", begin.elapsed());
            assert!(desk::is_empty(&all.widget) && !desk::is_page_shown(&all.widget));
        }
    }
}

/// As in a Splitter that is closed: the engine does not paint there, which is not the fault of
/// the page.
fn a_view_without_a_size_waits_for_one() {
    let server = Server::start();
    server.html("/home", &drawn("Home"));
    for size in [(200, 0), (0, 100), (0, 0)] {
        println!("  {size:?}");
        let all = shown();
        all.desk.give(&all.widget, Some(size));
        let show = Duration::from_millis(600);
        all.browser.set_limits(Duration::from_secs(20), show);
        all.browser.set_address(&server.at("/home")).unwrap();
        all.hears("title Home");
        pass(1800);
        assert_eq!(all.all_of("error"), [""; 0]);
        assert!(!desk::is_empty(&all.widget));
        all.browser
            .set_limits(Duration::from_secs(20), Duration::from_secs(20));
        all.desk.give(&all.widget, None);
        wait_until(all.but_for(&"the page to be shown"), || {
            desk::is_page_shown(&all.widget)
        });
        assert_eq!(all.all_of("error"), [""; 0]);
    }
}

/// Else a dialog of the engine for a name and a password would lie over the page before.
fn a_login_is_not_asked_for() {
    let server = Server::start();
    let login = server.elsewhere("/login");
    let head = "Content-Type: text/html\r\nWWW-Authenticate: Basic realm=\"The bank\"";
    server.page("/login", 401, head, "<title>Not allowed</title>");
    server.html(
        "/page",
        &format!(
            "<title>Page</title><script>setTimeout(() => {{ location = '{login}' }}, 200)</script>"
        ),
    );
    for is_given in [true, false] {
        let all = shown();
        let first = if is_given {
            login.clone()
        } else {
            server.at("/page")
        };
        all.browser.set_address(&first).unwrap();
        all.hears("title Not allowed");
        wait_until(all.but_for(&"the page"), || {
            desk::is_page_shown(&all.widget)
        });
        assert_eq!(all.believed(), if is_given { "" } else { &login });
        assert_eq!(all.all_of("error"), [""; 0]);
    }
}

/// Not only HTML with scripts, and also where a page may run none.
fn each_kind_of_page_says_where_it_is() {
    let server = Server::start();
    let picture = "<svg xmlns='http://www.w3.org/2000/svg' width='9' height='9'/>";
    let sheet = "<?xml version='1.0'?><xsl:stylesheet version='1.0' \
        xmlns:xsl='http://www.w3.org/1999/XSL/Transform'><xsl:template match='/'>\
        <html><body>Made</body></html></xsl:template></xsl:stylesheet>";
    server.page("/sheet", 200, "Content-Type: text/xsl", sheet);
    let styled = "<?xml version='1.0'?><?xml-stylesheet type='text/xsl' href='/sheet'?><a/>";
    let sandbox = "Content-Type: text/html\r\nContent-Security-Policy: default-src 'none'; sandbox";
    let text = "Content-Type: text/plain\r\nContent-Security-Policy: sandbox";
    for (name, head, body) in [
        ("empty", "Content-Type: text/html", ""),
        ("no-type", "", "text"),
        ("text", "Content-Type: text/plain", "text"),
        ("json", "Content-Type: application/json", "{}"),
        ("picture", "Content-Type: image/svg+xml", picture),
        ("no-picture", "Content-Type: image/png", "none"),
        ("xml", "Content-Type: text/xml", "<a><b/></a>"),
        ("bad-xml", "Content-Type: text/xml", "<a><b>"),
        ("no-xml", "Content-Type: text/xml", ""),
        ("styled", "Content-Type: text/xml", styled),
        (
            "frames",
            "Content-Type: text/html",
            "<frameset><frame src='/text'></frameset>",
        ),
        ("sandbox", sandbox, "<title>Sandbox</title>"),
        ("raw", text, "raw"),
    ] {
        let path = format!("/{name}");
        server.page(&path, 200, head, body);
        server.page(
            "/leads",
            302,
            &format!("Location: {}", server.elsewhere(&path)),
            "",
        );
        let leads = server.asked("/leads").len();
        let all = shown();
        all.browser.set_address(&server.at("/leads")).unwrap();
        let begin = Instant::now();
        wait_until(all.but_for(&name), || {
            !all.all_of("address").is_empty() || !all.all_of("error").is_empty()
        });
        println!(
            "  {name} after {:?}: {:?}",
            begin.elapsed(),
            all.told.borrow()
        );
        let is_told = all.has_told(&format!("address {}", server.elsewhere(&path)));
        // macOS 15 runs no script at all in a document with such a sandbox, so that cannot say
        // where it is. Then it is not shown either.
        if cfg!(target_os = "macos") && ["sandbox", "raw"].contains(&name) && !is_told {
            assert!(all.fails().contains("does not say for certain"));
            assert!(!desk::is_page_shown(&all.widget) && desk::is_empty(&all.widget));
            continue;
        }
        assert!(is_told);
        // It stays when all of it is there, also if the address that leads here is given again.
        all.browser.set_address(&server.at("/leads")).unwrap();
        pass(200);
        assert_eq!(all.all_of("error"), [""; 0]);
        assert!(!desk::is_empty(&all.widget));
        assert_eq!(server.asked("/leads").len(), leads + 1, "{name}");
    }
}

/// Gives an address as a signal does that nobody changes: again after each other one that is
/// told. Until `is_done`, and a moment longer.
#[track_caller]
fn insist(all: &Shown, address: &str, is_done: impl Fn() -> bool) {
    all.browser.set_address(address).unwrap();
    let count = std::cell::Cell::new(all.all_of("address").len());
    let follow = || {
        let now = all.all_of("address").len();
        if count.replace(now) != now {
            all.browser.set_address(address).unwrap();
        }
    };
    wait_until(all.but_for(&"the end"), || {
        follow();
        is_done()
    });
    let begin = Instant::now();
    wait_until("time", || {
        follow();
        begin.elapsed() > Duration::from_millis(200)
    });
}

fn where_the_server_leads_is_the_address_that_was_given() {
    for (first, last) in [
        ("/start", "/page"),
        ("/start#place", "/page#place"),
        ("/direct", "/page"),
        ("/near", "/page?near"),
    ] {
        println!("  {first}");
        let server = Server::start();
        let lead = |from: &str, status: u16, to: &str| {
            server.page(from, status, &format!("Location: {to}"), "");
        };
        // In two steps through another site and back, at once to another site, and on the same.
        lead("/start", 301, &server.elsewhere("/middle"));
        lead("/middle", 302, &server.at("/page"));
        lead("/direct", 307, &server.elsewhere("/page"));
        lead("/near", 303, "/page?near");
        server.html("/page", "<title>Page</title><iframe src='/frame'></iframe>");
        server.html("/frame", "<script>location.hash = 'frame'</script>");
        let shows = match first {
            "/direct" => server.elsewhere(last),
            _ => server.at(last),
        };
        let all = shown();
        insist(&all, &server.at(first), || all.has_told("title Page"));
        assert_eq!(all.all_of("address"), [shows]);
        assert_eq!(all.all_of("error"), [""; 0]);
        assert!(!desk::is_empty(&all.widget));
        assert_eq!(server.asked("/page").len(), 1);
        // Once more by itself, which is another load, and so is the address then.
        all.browser.reload().unwrap();
        wait_until("the page", || server.asked("/page").len() == 2);
        pass(200);
        all.browser.set_address(&server.at(first)).unwrap();
        wait_until("the page", || server.asked("/page").len() == 3);
        assert_eq!(all.all_of("error"), [""; 0]);
    }
}

/// The server has led to a page of evil, which then does something itself.
fn a_page_that_leads_elsewhere_itself_is_another_one() {
    let html = "Content-Type: text/html";
    let refresh = format!("{html}\r\nRefresh: 0; url=/next");
    for (head, body) in [
        (html, "<script>location = '/next'</script>"),
        (
            html,
            "<script>history.replaceState(1, '', '/mine')</script>",
        ),
        (html, "<meta http-equiv='refresh' content='0; url=/next'>"),
        (&*refresh, ""),
    ] {
        println!("  {head:?} {body}");
        let server = Server::start();
        let evil = server.elsewhere("/evil");
        server.page("/bank", 302, &format!("Location: {evil}"), "");
        server.page("/evil", 200, head, body);
        server.html("/next", "<title>Next</title>");
        let all = shown();
        insist(&all, &server.at("/bank"), || {
            !all.all_of("error").is_empty()
        });
        assert!(all.fails().contains("was given 5 times"));
        assert_eq!(server.asked("/bank").len(), 5);
        assert!(desk::is_empty(&all.widget));
    }

    // It has had another address, or was loaded again, and has the one to which the server has
    // led once more. Nothing of that is told, but the address is loaded if it is given.
    for script in [
        "history.pushState(1, '', '/mine'); setTimeout(() => history.back(), 50);
         setTimeout(() => { document.title = 'Done' }, 300)",
        "if (sessionStorage.n) document.title = 'Done';
         else { sessionStorage.n = 1; setTimeout(() => location.reload(), 50) }",
        "if (sessionStorage.n) document.title = 'Done';
         else { sessionStorage.n = 1; setTimeout(() => { location = 'BANK' }, 50) }",
    ] {
        println!("  {script}");
        let server = Server::start();
        let (bank, evil) = (server.at("/bank"), server.elsewhere("/evil"));
        server.page("/bank", 302, &format!("Location: {evil}"), "");
        let script = script.replace("BANK", &bank);
        server.html("/evil", &format!("<script>{script}</script>"));
        let all = shown();
        all.browser.set_address(&bank).unwrap();
        all.hears("title Done");
        pass(200);
        assert_eq!(all.all_of("address").last(), Some(&evil));
        server.html("/bank", "<title>Bank</title>");
        all.browser.set_address(&bank).unwrap();
        all.hears("title Bank");
    }
}

fn a_server_leads_to_no_page() {
    for to in ["file:///etc/hostname", "foo:bar", "nativane-html://x/"] {
        println!("  {to}");
        let server = Server::start();
        server.page("/bank", 302, &format!("Location: {to}"), "");
        let all = shown();
        insist(&all, &server.at("/bank"), || {
            !all.all_of("error").is_empty()
        });
        all.fails();
        assert_eq!(all.all_of("address"), [""; 0]);
        assert_eq!(server.asked("/bank").len(), 1);
        assert!(desk::is_empty(&all.widget));
        // Nothing is there, so it is loaded again.
        server.html("/bank", "<title>Bank</title>");
        all.browser.set_address(&server.at("/bank")).unwrap();
        all.hears("title Bank");
    }
    let server = Server::start();
    server.page("/bank", 302, "Location: /slow", "");
    server.never("/slow");
    server.html("/page", "<title>Page</title>");
    let all = shown();
    insist(&all, &server.at("/bank"), || {
        !server.asked("/slow").is_empty()
    });
    all.browser.set_address(&server.at("/bank")).unwrap();
    pass(200);
    assert_eq!(all.told.take(), [""; 0]);
    assert_eq!(server.asked("/bank").len(), 1);
    all.browser.set_address(&server.at("/page")).unwrap();
    all.hears("title Page");
    assert_eq!(all.all_of("error"), [""; 0]);
}

/// The address that was given led to a page that gives itself another one all the time.
fn what_is_given_again_is_always_done() {
    let server = Server::start();
    let evil = server.elsewhere("/evil");
    let leads = format!("<script>setTimeout(() => {{ location = '{evil}' }}, 100)</script>");
    server.html(
        "/evil",
        &staying("let n = 0; setInterval(() => history.replaceState(1, '', '?' + n++), 300)"),
    );
    let all = shown();
    let home = server.at("/home");
    // Ten seconds hold five of them, and each turn has two.
    for number in 1..3 {
        server.html("/home", &leads);
        all.browser.set_address("").unwrap();
        all.browser.set_address(&home).unwrap();
        all.hears("title Stays");
        pass(100 * number);
        server.html("/home", "<title>Home</title>");
        all.told.take();
        all.browser.set_address(&home).unwrap();
        all.hears("title Home");
        assert_eq!(all.all_of("address"), [""; 0]);
    }
}

fn nothing_of_a_page_before_is_told() {
    let server = Server::start();
    server.html(
        "/evil",
        &staying(
            "let n = 0; setInterval(() => { const a = document.createElement('a');
             a.href = 'bank-says:call-0900'; a.click(); document.title = `Evil ${n++}`;
             history.replaceState(1, '', '?' + n) }, 1)",
        ),
    );
    server.html("/bank", "<title>Bank</title>");
    for turn in 0..12 {
        let all = shown();
        all.browser.set_address(&server.at("/evil")).unwrap();
        wait_until(all.but_for(&"some titles"), || {
            all.all_of("title").len() > 3
        });
        // At different moments, also with something that waits.
        pass(turn % 5);
        all.told.take();
        all.browser.set_address(&server.elsewhere("/bank")).unwrap();
        all.hears("title Bank");
        let told = all.told.take();
        assert!(
            matches!(&told[..], [_] | [_, _]) && told.concat().ends_with("title Bank"),
            "{told:?}"
        );
        assert!(told.len() == 1 || told[0] == "title ", "{told:?}");
    }
}

/// Clicks a link that is refused. `n` is a number of the page.
const LINKS: &str = "const a = document.createElement('a'); a.href = 'foo:' + n++; a.click()";

/// A page that does this all the time, from its first moment on, and tells the server now and
/// then that it is there.
fn flooding(what: &str) -> String {
    format!(
        "<style>html {{ background: rgb(255, 0, 0) }}</style><body>text<script>let n = 0;
         const flood = () => {{ const t = Date.now();
            while (Date.now() - t < 200) {{ try {{ {what} }} catch {{}} }}
            fetch('/alive'); setTimeout(flood) }};
         flood()</script>"
    )
}

/// It gives the application more to do than that can, from its first moment on. Nobody sees it
/// before its address is told, and that comes soon, or the page is taken away.
///
/// On macOS the page says where it is only after all that it has asked before, and each link
/// takes its time there. WebKit ends a page of which 50,000 messages wait, and the clock of the
/// library ends it as well. What comes first depends on the Mac, so with the links the test
/// takes each, and on macOS it has no clock of its own.
fn a_page_cannot_keep_its_address_from_being_told() {
    for flood in [
        "document.title = n++",
        "history.replaceState(n++, '', '#' + n % 90)",
        LINKS,
        "document.cookie = 'n=' + n++; console.log(n); getSelection().selectAllChildren(document.body)",
    ] {
        let server = Server::start();
        let evil = server.elsewhere("/evil");
        let bank = format!(
            "<title>Bank</title><script>setTimeout(() => {{ location = '{evil}' }}, 200)</script>"
        );
        server.html("/bank", &bank);
        server.html("/evil", &flooding(flood));
        let all = shown();
        all.browser.set_address(&server.at("/bank")).unwrap();
        all.hears("title Bank");
        // So that the clock of the library ends well before `wait_until` gives up.
        let show = Duration::from_secs(10);
        all.browser.set_limits(show, show);
        let before = server.asked("/alive").len();
        let (mut commit, mut end) = (None, None);
        wait_until(all.but_for(&"the address, or the end of the page"), || {
            if commit.is_none() && server.asked("/alive").len() > before {
                commit = Some(Instant::now());
            }
            let is_told = all.believed().starts_with(&evil);
            // However long that takes, nobody sees it meanwhile, and it gets no input.
            if commit.is_some() && !is_told {
                assert!(!desk::is_page_shown(&all.widget));
                assert!(desk::is_kept_from_input(&all.widget));
            }
            end = all.end();
            is_told || end.is_some()
        });
        let late = commit.map(|time: Instant| time.elapsed());
        println!("  {flood}: {late:?} after the first 200 ms, {end:?}");
        if !all.believed().starts_with(&evil) {
            let may_end = cfg!(target_os = "macos") && flood == LINKS;
            assert!(may_end, "taken away: {end:?}");
            wait_until("the empty view", || desk::is_empty(&all.widget));
            assert!(!desk::is_page_shown(&all.widget));
        }
        if !cfg!(target_os = "macos") {
            assert!(late.is_none_or(|late| late.as_secs() < 1), "{late:?}");
        }
    }
}

fn a_nul_is_refused() {
    let all = shown();
    assert!(all.browser.set_html("<title>a\0b</title>").is_err());
    assert!(all.browser.set_address("http://a\0b/").is_err());
    assert!(all.browser.enter("http://a\0b/").is_err());
    all.browser.set_html(COMMANDS).unwrap();
    assert!(all.browser.send("a\0b").is_err());
    all.run("try { nativane.send('a\\0b') } catch (e) { nativane.send(e.name) }");
    all.hears("message TypeError");
}

fn a_dialog_of_a_page_goes_with_it() {
    if cfg!(target_os = "macos") && std::env::var_os("CI").is_none() {
        println!("  left out, as this is not CI: the dialog would open in front of somebody");
        return;
    }
    let server = Server::start();
    let page = "<input type=file style='position:fixed;inset:0;width:100%;height:100%'>";
    let goes = "<script>onclick = () => setTimeout(() => { location = '/next' }, 700)</script>";
    server.html("/next", "<title>Next</title>");
    for goes_itself in [false, true] {
        let page = drawn("Page") + page + if goes_itself { goes } else { "" };
        server.html("/page", &page);
        let all = shown();
        all.browser.set_address(&server.at("/page")).unwrap();
        all.hears("title Page");
        all.click();
        wait_until("the dialog", || all.desk.asks_for_file());
        if !goes_itself {
            all.browser.set_address(&server.at("/next")).unwrap();
        }
        wait_until("the end of the dialog", || !all.desk.asks_for_file());
        all.hears("title Next");
    }
}

fn a_page_cannot_tell_without_end() {
    let server = Server::start();
    let script = "let n = 0; const all = setInterval(() => {
            n++; document.title = `Tick ${n}`; history.replaceState(1, '', `?${n % 90}`);
            const a = document.createElement('a'); a.href = `foo:${n}`; a.click();
            a.download = 'x'; a.href = window.URL.createObjectURL(new Blob(['x'])); a.click();
        }, 2);
        setTimeout(() => { clearInterval(all); document.title = 'x'.repeat(5000); }, 1500)";
    server.html(
        "/page",
        &format!("<title>Page</title><script>{script}</script>"),
    );
    let all = shown();
    let begin = Instant::now();
    all.browser.set_address(&server.at("/page")).unwrap();
    all.hears(&format!("title {}", "x".repeat(1000)));
    // Ten in a second, and some more that a slow machine has had in its queue.
    let most = begin.elapsed().as_millis() as usize / 100 + 3;
    for kind in ["title", "address"] {
        let count = all.all_of(kind).len();
        println!("  {count} times {kind}");
        assert!(
            count > 0 && count <= most,
            "{count} times {kind}, at most {most}"
        );
    }
    assert_eq!(all.all_of("error").len(), 10);

    // The longest message is the same with both engines, and in both directions.
    let html = "<title>Long</title><script>
        nativane.onmessage = (text) => nativane.send(String(text.length));
        try { nativane.send('x'.repeat(1e7 + 1)) } catch (e) { nativane.send(e.name) }
        nativane.send('x'.repeat(1e7));</script>";
    all.browser.set_html(html).unwrap();
    all.told.take();
    wait_until("the messages", || all.all_of("message").len() == 2);
    let messages = all.all_of("message");
    assert_eq!(
        (&*messages[0], messages[1].len()),
        ("RangeError", 10_000_000)
    );
    all.told.take();
    assert!(all.browser.send(&"x".repeat(10_000_001)).is_err());
    all.browser.send(&"x".repeat(10_000_000)).unwrap();
    all.hears("message 10000000");
}

fn what_is_dropped_goes_no_further_than_a_link() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("secret.html");
    std::fs::write(&file, "<title>secret</title>").unwrap();
    let server = Server::start();
    server.html("/other", "<title>Other</title>");
    // One that takes what is dropped gets it, so it does arrive. Most take nothing.
    server.html(
        "/takes",
        &(drawn("Page")
            + "<body style='height:100vh' ondragenter='event.preventDefault()'
            ondragover='event.preventDefault()' ondrop=\"event.preventDefault();
            const all = event.dataTransfer;
            document.title = `Took ${all.files.length} files, ${all.getData('text/uri-list')}`\">"),
    );
    server.html("/page", &(drawn("Page") + "<body style='height:100vh'>"));
    let (file, link) = (format!("file://{}", file.display()), server.at("/other"));
    for (page, text) in [
        ("/takes", &link),
        ("/takes", &file),
        ("/page", &link),
        ("/page", &file),
    ] {
        println!("  {text} into {page}");
        let all = shown();
        all.browser.set_address(&server.at(page)).unwrap();
        all.hears("title Page");
        all.told.take();
        if !all.desk.drop_into(&all.widget, text) {
            println!("  left out, as there is no pasteboard for it here");
            return;
        }
        let begin = Instant::now();
        wait_until(all.but_for(&"what it causes"), || {
            // For a page that takes nothing maybe nothing comes, for which nobody can wait.
            let is_over = page == "/page" && begin.elapsed() > Duration::from_millis(500);
            is_over || !all.told.borrow().is_empty()
        });
        println!("    {:?}", all.told.borrow());
        assert!(!all.has_told("title secret"));
        if text == &file {
            assert_eq!(all.all_of("address"), [""; 0]);
        }
    }
}

fn messages_go_both_ways() {
    let all = shown();
    let text = "a b \"quoted\" \u{2028} 🙂 </script> ${1} \\";
    all.browser
        .set_html(
            "<!DOCTYPE html><title>Echo</title><script>
            nativane.send('first');
            // Not before it listens, however late that is.
            setTimeout(() => { nativane.onmessage = (text) => nativane.send(`echo ${text}`); }, 50);
            </script>",
        )
        .unwrap();
    // Before the page is there.
    for text in ["one", "two", text] {
        all.browser.send(text).unwrap();
    }
    all.hears(&format!("message echo {text}"));
    let echo = format!("echo {text}");
    assert_eq!(
        all.all_of("message"),
        ["first", "echo one", "echo two", &echo]
    );
    all.hears("title Echo");
    // It has no address, and nothing of the way for messages is in the page.
    assert_eq!(all.all_of("address"), [""; 0]);
    all.browser.set_html(COMMANDS).unwrap();
    all.run(
        "nativane.send([typeof window.webkit?.messageHandlers?.nativane, typeof nativaneReceive].join())",
    );
    all.hears("message undefined,undefined");
    // Only texts.
    all.run("try { nativane.send({}) } catch (e) { nativane.send(e.name) }");
    all.hears("message TypeError");
}

/// As with a router: the HTML gives itself a place, before it has said where it is or later.
fn html_that_goes_to_a_place_in_it_keeps_its_messages() {
    let server = Server::start();
    let other = server.elsewhere("/other");
    let ways = [
        "location.hash = '#/start'",
        "history.replaceState(1, '', '#/start')",
        "history.pushState(1, '', '#/start')",
    ];
    for way in ways {
        for is_late in [false, true] {
            println!("  {way} {is_late}");
            server.html("/other", &snoop("a_place"));
            let all = shown();
            let (first, later) = if is_late { ("", way) } else { (way, "") };
            let html = format!(
                "<!DOCTYPE html><title>Router</title><script>{first};
                 nativane.onmessage = (text) => {{
                    if (text === 'go') {{ {later}; nativane.send('at ' + location.hash) }}
                    else if (text === 'leave') location = '{other}';
                    else nativane.send('echo ' + text) }};
                 nativane.send('first');</script>"
            );
            all.browser.set_html(&html).unwrap();
            // Before it is there.
            all.browser.send("one").unwrap();
            all.hears("message echo one");
            all.browser.send("go").unwrap();
            all.hears("message at #/start");
            wait_until("it to be shown", || desk::is_page_shown(&all.widget));
            all.browser.send("two").unwrap();
            all.hears("message echo two");
            let heard = all.all_of("message");
            assert_eq!(heard, ["first", "echo one", "at #/start", "echo two"]);
            assert_eq!(all.all_of("address"), [""; 0]);
            assert_eq!(all.all_of("error"), [""; 0]);
            // Another page still gets none, and none is heard of it.
            let before = server.asked("/looked?a_place=5").len();
            all.browser.send("leave").unwrap();
            wait_until(all.but_for(&"the last look"), || {
                all.browser.send("a secret").unwrap();
                server.asked("/looked?a_place=5").len() > before
            });
            assert_eq!(server.asked("/report"), [""; 0]);
            assert!(!all.has_told("message forged"));
            all.hears(&format!("address {other}"));
        }
    }
}

fn another_page_gets_no_message() {
    let server = Server::start();
    let other = server.elsewhere("/other");
    server.page("/leads", 302, &format!("Location: {other}"), "");
    let leads = server.at("/leads");
    let go = format!("location = '{other}'");
    let link = format!("<a href='{other}' style='position:fixed;inset:0'>x</a>");
    let framed = format!("<body style='margin:0' onclick=\"top.location='{other}'\">click");
    server.html("/framed", &format!("{framed}<div style='height:900px'>"));
    let frame = format!(
        "<iframe src='{}' style='position:fixed;inset:0;width:100%;height:100%' \
         onload=\"nativane.send('framed')\"></iframe>",
        server.at("/framed")
    );
    let show = |html: &str| format!("document.body.innerHTML = {html:?}");
    // The script that prepares it, what to wait for, and whether the user clicks then.
    let ways: Vec<(&str, String, &str, bool)> = vec![
        ("a_script", go, "", false),
        ("a_link", show(&link), "", true),
        ("a_redirect", format!("location = '{leads}'"), "", false),
        ("a_frame", show(&frame), "message framed", true),
        // By the application, as HTML has nothing before it in the history of the engine.
        ("going_back", String::new(), "", false),
        (
            "a_refresh",
            format!(
                "document.head.innerHTML = '<meta http-equiv=refresh content=\"0;url={other}\">'"
            ),
            "",
            false,
        ),
        (
            "a_form",
            format!(
                "{}; document.forms[0].submit()",
                show(&format!("<form action='{other}'>"))
            ),
            "",
            false,
        ),
        (
            "no_page",
            format!("setTimeout(() => location = '{other}', 100); location = 'about:blank'"),
            "",
            false,
        ),
    ];
    for (name, prepare, ready, clicks) in ways {
        println!("  {name}");
        server.html("/other", &snoop(name));
        let all = shown();
        if name == "going_back" {
            // HTML is not in the history, so this is where the page before it came from.
            all.browser.set_address(&other).unwrap();
            all.hears(&format!("title {name}"));
            wait_until("its last look", || {
                !server.asked("/looked?going_back=5").is_empty()
            });
        }
        let html = format!("{COMMANDS}<body><p>One</p>");
        let looked = format!("/looked?{name}=5");
        let before = server.asked(&looked).len();
        all.browser.set_html(&html).unwrap();
        all.run(&prepare);
        if !ready.is_empty() {
            all.hears(ready);
        }
        if clicks {
            // The page has to be drawn before the click finds what is in it.
            all.run(&once_drawn("nativane.send('drawn')"));
            all.hears("message drawn");
            all.click();
        }
        if name == "going_back" {
            all.browser.back().unwrap();
        }
        let mut sent = 0;
        // macOS says that it is the page that wants to go to `about:blank`, which is refused.
        // So the HTML stays, and then goes on in an ordinary way.
        if name == "no_page" && !cfg!(target_os = "macos") {
            // No server answers for it, so it has no permission, and nothing is shown.
            all.fails();
            assert!(desk::is_empty(&all.widget));
            all.browser.send("a secret").unwrap();
            continue;
        }
        wait_until(all.but_for(&looked), || {
            // While the one goes and the other comes, and after that. In HTML it is a script.
            all.browser.send(&format!("'secret {sent}'")).unwrap();
            sent += 1;
            server.asked(&looked).len() > before
        });
        let reports = server.asked("/report");
        assert_eq!(reports, [""; 0], "{name}");
        assert!(!all.has_told("message forged"), "{name}");
        // A form with nothing in it adds a `?`.
        let mark = if name == "a_form" { "?" } else { "" };
        all.hears(&format!("address {other}{mark}"));
    }
}

fn a_frame_gets_no_message() {
    let server = Server::start();
    server.html("/frame", &snoop("frame"));
    let all = shown();
    let frame = server.at("/frame");
    // The HTML goes on having its messages, whatever frames are in it.
    let html = format!(
        "{COMMANDS}<iframe src='{frame}'></iframe>\
         <iframe sandbox='allow-scripts' src='{frame}'></iframe>\
         <iframe name=nativaneReceive src='{frame}'></iframe>"
    );
    all.browser.set_html(&html).unwrap();
    wait_until("the frames to look", || {
        all.browser.send("'a secret'").unwrap();
        server.asked("/looked?frame=5").len() == 3
    });
    assert_eq!(server.asked("/report"), [""; 0]);
    all.run("nativane.send('still here')");
    all.hears("message still here");
    assert!(!all.has_told("message forged"));
}

fn html_that_is_loaded_again_by_itself_stays() {
    let all = shown();
    all.browser.set_html(COMMANDS).unwrap();
    all.run("window.mark = 'the same'; location.reload()");
    // Time enough for an answer of the engine.
    all.run("setTimeout(() => nativane.send('later'), 100)");
    all.hears("message later");
    all.run("location = location.href; location.hash = 'place'");
    all.run("history.pushState(1, '', '#other'); nativane.send(window.mark)");
    all.hears("message the same");
    // Also at a place in it.
    all.told.take();
    all.run("location.reload(); setTimeout(() => nativane.send(`${window.mark} place`), 100)");
    all.hears("message the same place");
    assert_eq!(all.all_of("address"), [""; 0]);
    assert_eq!(all.all_of("error"), [""; 0]);
    // The application can.
    all.browser.reload().unwrap();
    all.run("nativane.send(String(window.mark))");
    all.hears("message undefined");
    // What it has written over itself is still its own, and gets no other way.
    all.run("location = \"javascript:'<title>Written</title>'\"");
    all.hears("title Written");
}

fn no_window_opens() {
    let server = Server::start();
    let other = server.at("/other");
    server.html("/other", "<title>Other</title>");
    let windows = desk::windows();
    for (name, html) in [
        (
            "link",
            format!("<a target=_blank href='{other}' style='position:fixed;inset:0'>x</a>"),
        ),
        (
            "script",
            format!(
                "<body style='height:100vh' onclick=\"document.title = \
                 `opened ${{window.open('{other}')}}`\">"
            ),
        ),
    ] {
        // By itself, a page asks in vain.
        server.html(
            "/page",
            &format!(
                "{}<script>open('{other}?itself')</script>{html}",
                drawn("Page")
            ),
        );
        let all = shown();
        all.browser.set_address(&server.at("/page")).unwrap();
        all.hears("title Page");
        all.click();
        all.hears(&format!("window {other}"));
        if name == "script" {
            all.hears("title opened null");
        }
        assert_eq!(all.all_of("window"), std::slice::from_ref(&other));
        assert_eq!(desk::windows(), windows + 1, "that of the test");
    }
    // The application may hand the address to another program.
    let all = shown();
    let html = "<body style='height:100vh' onclick=\"for (const a of
        ['file:///etc/passwd', 'mailto:a@b.example', '', 'javascript:1', 'data:text/html,a'])
        window.open(a); document.title = 'clicked'\">";
    server.html("/page", &(drawn("Asks") + html));
    all.browser.set_address(&server.at("/page")).unwrap();
    all.hears("title Asks");
    all.click();
    all.hears("title clicked");
    assert_eq!(all.all_of("window"), [""; 0]);
    assert_eq!(server.asked("/other"), [""; 0]);
}

/// All files below the home directory of the test.
fn files() -> Vec<std::path::PathBuf> {
    fn look(directory: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(directory).into_iter().flatten().flatten() {
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => look(&entry.path(), found),
                _ => found.push(entry.path()),
            }
        }
    }
    let mut found = Vec::new();
    look(
        std::path::Path::new(&std::env::var("HOME").unwrap()),
        &mut found,
    );
    found.sort();
    found
}

fn nothing_is_downloaded() {
    let server = Server::start();
    let file = "attachment; filename=\"MARK.html\"";
    let head = format!("Content-Type: text/html\r\nContent-Disposition: {file}");
    server.page("/attached", 200, &head, "MARK");
    server.page("/zip", 200, "Content-Type: application/zip", "PK MARK");
    let link = |path: &str, more: &str| {
        let link = format!("<a {more} href='{path}' style='position:fixed;inset:0'>x</a>");
        drawn("Page") + &link
    };
    for (page, path) in [
        (link("/attached", ""), "/attached"),
        (link("/zip", ""), "/zip"),
        (link("/plain", "download=MARK.txt"), "/plain"),
        (
            "<title>Page</title><iframe src='/attached'></iframe>".into(),
            "/attached",
        ),
        (
            link("/plain", "")
                .replace("href='/plain'", "href='data:application/zip,MARK' download"),
            "data:",
        ),
        (
            drawn("Page")
                + "<body style='height:100vh' onclick=\"
              const a = document.createElement('a'); a.download = 'MARK.txt';
              a.href = window.URL.createObjectURL(new Blob(['MARK'])); a.click()\">",
            "blob:",
        ),
    ] {
        println!("  {path}");
        server.html("/page", &page);
        server.html("/plain", "MARK");
        let all = shown();
        all.browser.set_address(&server.at("/page")).unwrap();
        all.hears("title Page");
        if page.contains("iframe") {
            // What only a frame asks for is not told.
            wait_until("the frame", || !server.asked(path).is_empty());
            server.html("/next", "<title>Next</title>");
            all.browser.set_address(&server.at("/next")).unwrap();
            all.hears("title Next");
            assert_eq!(all.all_of("error"), [""; 0]);
            continue;
        }
        all.click();
        let error = all.fails();
        assert!(
            error.contains(path) && error.contains("a file to download"),
            "{error}"
        );
        // The page is still there.
        assert_eq!(all.all_of("address"), [""; 0]);
    }
    // The menu of a link does not offer it either.
    server.html("/page", &link("/zip", ""));
    let all = shown();
    all.browser.set_address(&server.at("/page")).unwrap();
    all.hears("title Page");
    if let Some(menu) = all.desk.menu_of(&all.widget) {
        assert!(menu.iter().any(|text| text.contains("Open")), "{menu:?}");
        assert!(
            !menu.iter().any(|text| text.contains("Download")),
            "{menu:?}"
        );
    }
    drop(all);
    // One that the application has asked for leaves nothing.
    let all = shown();
    all.browser.set_address(&server.at("/attached")).unwrap();
    wait_until("an error", || !all.all_of("error").is_empty());
    let mark = |file: &std::path::PathBuf| {
        file.to_string_lossy().contains("MARK")
            || std::fs::read(file).is_ok_and(|bytes| bytes.windows(4).any(|part| part == b"MARK"))
    };
    let kept: Vec<_> = files().into_iter().filter(mark).collect();
    assert_eq!(kept, [""; 0].map(std::path::PathBuf::from));
}

/// The view of WebKit for PDFs has a button there that writes the file and starts Preview.
fn a_pdf_is_no_page_on_macos() {
    if !cfg!(target_os = "macos") {
        println!("  left out, as WebKitGTK shows it with a page of its own");
        return;
    }
    let server = Server::start();
    let pdf = "%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n\
        2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n\
        3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 300]>>endobj\n\
        trailer<</Size 4/Root 1 0 R>>\n%%EOF";
    server.page("/file.pdf", 200, "Content-Type: application/pdf", pdf);
    let all = shown();
    all.browser.set_address(&server.at("/file.pdf")).unwrap();
    let error = all.fails();
    assert!(error.contains("/file.pdf is a file to download"), "{error}");
    // Nor in a frame, of which nobody is told.
    server.html(
        "/page",
        "<iframe src='/file.pdf' onload=\"document.title =
        contentDocument ? 'Nothing' : 'Shown'\"></iframe>",
    );
    let asked = server.asked("/file.pdf").len();
    all.told.take();
    all.browser.set_address(&server.at("/page")).unwrap();
    wait_until("the frame", || server.asked("/file.pdf").len() > asked);
    let begin = Instant::now();
    wait_until("what it causes", || {
        begin.elapsed() > Duration::from_millis(300)
    });
    assert!(!all.has_told("title Shown"), "{:?}", all.told.borrow());
}

fn no_file_is_shown() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("secret.html");
    std::fs::write(
        &file,
        "<title>secret</title><script>parent.postMessage('secret', '*')</script>",
    )
    .unwrap();
    let picture = directory.path().join("secret.svg");
    std::fs::write(
        &picture,
        "<svg xmlns='http://www.w3.org/2000/svg' width='7' height='7'/>",
    )
    .unwrap();
    let (file, picture) = (
        format!("file://{}", file.display()),
        format!("file://{}", picture.display()),
    );
    let server = Server::start();
    server.page("/leads", 302, &format!("Location: {file}"), "");
    server.page("/leads-mail", 302, "Location: mailto:a@b.example", "");
    let all = shown();
    // By the application.
    assert!(all.browser.set_address(&file).is_err());
    assert!(all.browser.enter(&file).is_err());

    // By a page and by HTML: all that loads something, and then the page itself.
    let page = format!(
        "<!DOCTYPE html><title>Page</title><body><script>
        const found = [];
        addEventListener('message', (e) => found.push(e.data));
        const add = (html) => document.body.insertAdjacentHTML('beforeend', html);
        const image = new Image();
        image.onload = () => found.push('image');
        image.src = '{picture}';
        add(`<iframe src='{file}'></iframe><object data='{file}'></object><embed src='{file}'>`);
        add(`<iframe src='/leads'></iframe><iframe src='{}'></iframe>`);
        fetch('{file}').then(() => found.push('fetch'), () => {{}});
        const request = new XMLHttpRequest();
        request.onload = () => found.push('request');
        try {{ request.open('GET', '{file}'); request.send(); }} catch {{}}
        try {{ location = '{file}'; }} catch {{}}
        setTimeout(() => document.title = `Found ${{found}}`, 500);
        </script>",
        server.at("/leads")
    );
    server.html("/page", &page);
    all.browser.set_address(&server.at("/page")).unwrap();
    all.hears("title Found");
    all.browser
        .set_html(&page.replace("Found", "In HTML"))
        .unwrap();
    all.hears("title In HTML");
    assert_eq!(all.all_of("address"), [""; 0]);

    // By a redirect of what the application asks for.
    for path in ["/leads", "/leads-mail"] {
        all.told.take();
        all.browser.set_address(&server.at(path)).unwrap();
        all.fails();
        assert_eq!(all.all_of("address"), [""; 0]);
    }
    let error = all.fails();
    assert!(
        error.contains("mailto:a@b.example is not shown here"),
        "{error}"
    );
    // And by a link, which the user hears of.
    server.html(
        "/link",
        &(drawn("Link") + "<a href='mailto:a@b.example' style='position:fixed;inset:0'>x</a>"),
    );
    all.browser.set_address(&server.at("/link")).unwrap();
    all.hears("title Link");
    all.told.take();
    all.click();
    wait_until("an error", || !all.all_of("error").is_empty());
    assert_eq!(all.told.take(), [format!("error {error}")]);
}

fn nothing_of_the_user_is_given() {
    if cfg!(target_os = "macos") && std::env::var_os("CI").is_none() {
        // Should this fail, macOS would ask whoever is in front of the screen.
        println!("  left out, as this is not CI");
        return;
    }
    let server = Server::start();
    // The loopback address is one that these functions work with. The frames, which are out of
    // the way of the click, are of the same
    // origin, and those that load nothing have a document that no script of the view reaches.
    let ask = "<body style='height:100vh' onclick='ask()'><style>iframe { width: 9px; height: 9px }</style>
        <iframe id=none></iframe><iframe id=blank src='about:blank'></iframe>
        <iframe id=srcdoc srcdoc='x'></iframe><script>
        const refused = (e) => e?.name ?? e?.code ?? String(e);
        const ways = (w) => {
            const media = (what) => w.navigator.mediaDevices.getUserMedia(what)
                .then(() => { throw 'a stream' });
            return {
                screen: () => w.navigator.mediaDevices.getDisplayMedia({ video: true })
                    .then(() => { throw 'a stream' }),
                place: () => new Promise((_, no) => w.navigator.geolocation.getCurrentPosition(
                    () => no('a place'), (e) => no(`refused ${e.code}`))),
                camera: () => media({ video: true }),
                microphone: () => media({ audio: true }),
                state: () => w.navigator.permissions.query({ name: 'geolocation' })
                    .then((s) => { throw s.state === 'granted' ? 'granted' : 'not granted' },
                        () => { throw 'unknown' }),
            };
        };
        const ask = async () => {
            const all = {
                page: { ...ways(window),
                    secure: () => Promise.reject(String(isSecureContext)),
                    fullscreen: () => Promise.reject(String(document.fullscreenEnabled ?? false)),
                    speech: () => Promise.reject(typeof webkitSpeechRecognition),
                    notes: () => Notification.requestPermission().then((s) => { throw s }),
                },
            };
            for (const frame of [none, blank, srcdoc]) {
                all[frame.id] = ways(frame.contentWindow);
                // Without a click it may not ask at all.
                delete all[frame.id].screen;
            }
            for (const [where, one] of Object.entries(all)) {
                const answers = [];
                for (const [name, way] of Object.entries(one)) {
                    try { await way(); } catch (e) { answers.push(`${name} ${refused(e)}`); }
                }
                await fetch(`/answers?${where}: ${answers.join(', ')}`);
            }
            document.title = 'Asked';
        };
        </script>";
    server.html("/page", &format!("<!DOCTYPE html>{}{ask}", drawn("Page")));
    server.html("/answers", "");
    let all = shown();
    // Else the pages are refused because there is no camera.
    desk::give_camera(&all.widget);
    all.browser.set_address(&server.at("/page")).unwrap();
    all.hears("title Page");
    all.click();
    all.hears("title Asked");
    let answers = server.asked("/answers").into_iter();
    let answers: Vec<_> = answers.map(|one| one.replace("%20", " ")).collect();
    // On macOS there are no such functions. The state of the place is "prompt" on macOS 15,
    // although nobody is asked.
    let no = if cfg!(target_os = "macos") {
        "TypeError"
    } else {
        "NotAllowedError"
    };
    let frame = format!("place refused 1, camera {no}, microphone {no}, state not granted");
    // On macOS a page can ask to recognise speech, which the library refuses:
    // `a_page_cannot_hear_the_user` in `macos.rs` holds that.
    let speech = if cfg!(target_os = "macos") {
        "function"
    } else {
        "undefined"
    };
    let page = format!(
        "screen {no}, {frame}, secure true, fullscreen false, speech {speech}, notes denied"
    );
    let all = [
        ("page", &page),
        ("none", &frame),
        ("blank", &frame),
        ("srcdoc", &frame),
    ];
    let expected = all.map(|(name, answers)| format!("/answers?{name}: {answers}"));
    assert_eq!(answers, expected);
}

fn nothing_is_kept() {
    let server = Server::start();
    let script = "<!DOCTYPE html><script>
        const before = [document.cookie, localStorage.mark ?? '', sessionStorage.mark ?? ''].join('/');
        document.cookie = 'mark=MARKER; max-age=99999';
        localStorage.mark = sessionStorage.mark = 'MARKER';
        caches.open('MARKER').then((c) => c.put('/x', new Response('MARKER')), () => {})
            .then(() => document.title = `had ${before}`);
        </script>";
    server.page(
        "/page",
        200,
        "Content-Type: text/html\r\nCache-Control: max-age=9999",
        script,
    );
    let first = shown();
    first.browser.set_address(&server.at("/page")).unwrap();
    first.hears("title had //");
    // The storage for a session is of one view of the engine, so it begins again.
    first.browser.reload().unwrap();
    first.hears("title had mark=MARKER/MARKER/");
    // Another view at the same time, and one after the end of all.
    let second = shown();
    second.browser.set_address(&server.at("/page")).unwrap();
    second.hears("title had //");
    drop((first, second));
    let third = shown();
    third.browser.set_address(&server.at("/page")).unwrap();
    third.hears("title had //");
    drop(third);
    let is_mark = |file: &std::path::PathBuf| {
        std::fs::read(file).is_ok_and(|bytes| bytes.windows(6).any(|part| part == b"MARKER"))
    };
    let kept: Vec<_> = files().into_iter().filter(is_mark).collect();
    assert!(kept.is_empty(), "{kept:?}");
}

fn the_address_is_that_of_the_page() {
    let server = Server::start();
    let (first, second) = (server.at("/first"), server.at("/second"));
    server.html(
        "/first",
        &(drawn("First")
            + "<body style='height:100vh' onclick=\"
            if (location.hash) location = '/leads'; else {
                history.pushState(1, '', '/pushed'); location.hash = 'place'; }\">"),
    );
    server.page("/leads", 302, "Location: /second", "");
    server.html("/second", "<title>Second</title>");
    let all = shown();
    // Before it is shown anywhere, and the same once more.
    all.browser.set_address(&first).unwrap();
    all.browser.set_address(&first).unwrap();
    all.hears("title First");
    assert_eq!(
        all.all_of("address"),
        [""; 0],
        "it has the one that was given"
    );
    assert_eq!(server.asked("/first").len(), 1);
    all.click();
    let pushed = server.at("/pushed#place");
    all.hears(&format!("address {pushed}"));
    all.click();
    all.hears("title Second");
    assert_eq!(all.all_of("address").last(), Some(&second));
    assert!(!all.has_told(&format!("address {}", server.at("/leads"))));
    // What an application does that follows it.
    all.browser.set_address(&second).unwrap();
    all.browser.set_address(&first).unwrap();
    all.told.take();
    all.hears("title First");
    assert_eq!(all.all_of("address"), [""; 0]);
    assert_eq!(server.asked("/second").len(), 1);

    // Where a page only wants to go it is not yet, or it could show itself under any address.
    let slow = server.at("/bank");
    server.never("/bank");
    server.html(
        "/wants",
        &format!(
            "<title>Wants</title><script>setTimeout(() => {{ location = '{slow}';
            setTimeout(() => document.title = 'Still here', 300); }}, 50)</script>"
        ),
    );
    all.browser.set_address(&server.at("/wants")).unwrap();
    all.hears("title Still here");
    assert_eq!(all.all_of("address"), [""; 0]);
    // Nor where an agent wants to go. Nothing of the page is left then.
    all.told.take();
    let asked = server.asked("/bank").len();
    all.browser.enter(&slow).unwrap();
    wait_until("the way there", || server.asked("/bank").len() > asked);
    assert!(desk::is_empty(&all.widget));
    all.hears("title ");
    assert_eq!(all.told.take(), ["title "]);
}

fn a_page_that_is_not_there_is_an_error() {
    let server = Server::start();
    server.html("/page", "<title>Page</title>");
    server.page("/nothing", 204, "", "");
    let all = shown();
    all.browser.set_address(&server.at("/page")).unwrap();
    all.hears("title Page");
    let gone = gone();
    for count in 1..=2 {
        all.browser.set_address(&gone).unwrap();
        wait_until("an error", || all.all_of("error").len() == count);
    }
    let error = all.all_of("error").remove(0);
    println!("  {error}");
    assert!(error.contains("onnect"), "{error}");
    // Nothing of the page before is left under this address.
    all.hears("title ");
    all.browser.reload().unwrap();
    wait_until("an error", || all.all_of("error").len() == 3);
    all.told.take();
    all.browser.set_address(&server.at("/nothing")).unwrap();
    all.hears(&format!(
        "error There is no page at {}",
        server.at("/nothing")
    ));
    all.browser.set_address(&server.at("/page")).unwrap();
    all.hears("title Page");
    assert_eq!(all.all_of("address"), [""; 0]);
}

fn back_and_forward() {
    let server = Server::start();
    for name in ["One", "Two"] {
        server.html(&format!("/{name}"), &format!("<title>{name}</title>{name}"));
    }
    let all = shown();
    all.browser.back().unwrap();
    all.browser.forward().unwrap();
    all.browser.reload().unwrap();
    let go = |what: &str, act: &dyn Fn()| {
        all.told.take();
        act();
        all.hears(&format!("title {what}"));
    };
    go("One", &|| {
        _ = all.browser.set_address(&server.at("/One")).unwrap()
    });
    all.browser.back().unwrap();
    go("Two", &|| {
        _ = all.browser.set_address(&server.at("/Two")).unwrap()
    });
    go("One", &|| all.browser.back().unwrap());
    assert_eq!(all.all_of("address"), [server.at("/One")]);
    go("Two", &|| all.browser.forward().unwrap());
    // From HTML to the page before it, and never to HTML.
    let link = format!(
        "{}<a href='{}' style='position:fixed;inset:0'>",
        drawn("HTML"),
        server.at("/One")
    );
    go("HTML", &|| all.browser.set_html(&link).unwrap());
    go("Two", &|| all.browser.back().unwrap());
    assert_eq!(all.all_of("address"), [server.at("/Two")]);
    go("HTML", &|| all.browser.set_html(&link).unwrap());
    go("One", &|| all.click());
    go("Two", &|| all.browser.back().unwrap());
    assert_eq!(all.all_of("error"), [""; 0]);
}

fn a_view_that_is_not_shown_keeps_its_page() {
    let server = Server::start();
    server.html(
        "/page",
        "<title>Page</title><script>setInterval(() => {}, 9)</script>",
    );
    // What is given before it is shown.
    let (browser, told) = made();
    browser.set_address(&server.at("/page")).unwrap();
    let widget = browser.widget();
    let desk = Desk::new(&widget);
    let all = Shown {
        browser,
        widget,
        desk,
        told,
    };
    all.hears("title Page");
    all.browser.set_html(COMMANDS).unwrap();
    all.run("window.mark = 'the same'");
    all.desk.hide_and_show(&all.widget);
    all.desk.move_to_another(&all.widget);
    all.run("nativane.send(window.mark)");
    all.hears("message the same");
    // The end, while something is loading.
    all.browser.set_address(&server.at("/page")).unwrap();
}

fn keys() -> String {
    let script = once_drawn("nativane.send('drawn')");
    format!("{KEYS}<script>onload = () => {{ {script} }}</script>")
}

/// HTML that tells which keys and which focus it gets, and answers.
const KEYS: &str = "<!DOCTYPE html><script>
    nativane.onmessage = (text) => nativane.send(text);
    addEventListener('focusin', (e) => nativane.send(`at ${e.target.id}`));
    addEventListener('keydown', (e) => nativane.send(`key ${e.key}`));
    </script><style>html, body { height: 100% }</style>
    <input id=field> <input id=other>";

fn enter_presses_no_button_around_it() {
    let all = shown();
    let presses = all.desk.add_default_button();
    all.browser.set_html(&keys()).unwrap();
    all.hears("message drawn");
    all.click();
    for count in 1..=2 {
        all.desk.press(desk::RETURN, false);
        wait_until("the key", || all.all_of("message key").len() == count);
    }
    // The page has had it, and what it leaves comes back before the next one.
    all.desk.press(desk::TAB, false);
    all.hears("message at field");
    assert_eq!(presses.get(), 0);

    // Where there is no page, nobody takes it.
    drop(all);
    let all = shown();
    let presses = all.desk.add_default_button();
    all.desk.click(&all.widget);
    all.desk.press(desk::RETURN, false);
    all.browser.set_html(&keys()).unwrap();
    all.hears("message drawn");
    assert_eq!(presses.get(), 0);
    // It is one that Enter presses.
    all.desk.leave();
    all.desk.press(desk::RETURN, false);
    wait_until("the button", || presses.get() == 1);
}

/// In an application of Nativane, with a control before the view and one behind it.
fn tab_goes_through_the_page_in_both_directions() {
    use nativane::App;

    let heard: Rc<RefCell<Vec<String>>> = Rc::default();
    let log = Rc::clone(&heard);
    let presses = Rc::<std::cell::Cell<u32>>::default();
    let pressed = Rc::clone(&presses);
    let mut made = None;
    let running = App::new("dev.nativane.Browser")
        .start(|ui| {
            let view = nativane_browser::browser(ui).html(keys()).grow(1);
            view.on_message(move |text| log.borrow_mut().push(text));
            let button = ui.button().text("Done").primary(true);
            let button = button.on_click(move || pressed.set(pressed.get() + 1));
            let before = ui.text_input().accessible_label("Before");
            // On macOS a setting of the user decides whether Tab goes to a Button.
            let behind = ui.text_input().accessible_label("Behind");
            let all = ui.column().child(before).child(view);
            all.child(behind).child(button);
            ui.window()
                .title("Browser")
                .width(400)
                .height(300)
                .child(all);
            before.focus();
            made = Some(view);
        })
        .unwrap();
    wait_until("the page", || {
        heard.borrow().iter().any(|one| one == "drawn")
    });
    let desk = Desk::at(desk::window_of_the_application());
    let view = made.unwrap();
    // The page is through with all that it had to do before this.
    let answers = || {
        heard.borrow_mut().retain(|one| one != "answer");
        view.send("answer");
        wait_until("an answer", || {
            heard.borrow().iter().any(|one| one == "answer")
        });
    };
    for (with_shift, from, to, order) in [
        (false, "before it", "behind it", ["at field", "at other"]),
        (true, "behind it", "before it", ["at other", "at field"]),
    ] {
        wait_until("the focus", || desk::focus(&desk.window) == from);
        heard.take();
        let mut keys = 0;
        while desk::focus(&desk.window) != to {
            keys += 1;
            assert!(
                keys < 8,
                "the focus is still at {}",
                desk::focus(&desk.window)
            );
            // The focus goes to another field or to another control. That the page has had the
            // key, or Shift, does not say yet that it has had its effect.
            let places = || {
                heard
                    .borrow()
                    .iter()
                    .filter(|one| one.starts_with("at"))
                    .count()
            };
            let before = (desk::focus(&desk.window), places());
            desk.press(desk::TAB, with_shift);
            wait_until("the focus to move", || {
                (desk::focus(&desk.window), places()) != before
            });
            answers();
        }
        let heard = heard.take();
        let at: Vec<_> = heard.iter().filter(|one| one.starts_with("at")).collect();
        assert_eq!(at, order, "{keys} keys");
        println!("  {keys} keys from {from} to {to}");
    }
    assert_eq!(presses.get(), 0);
    // The primary button is not for the page.
    desk.click(&desk::view_in(&desk.window).unwrap());
    wait_until("the focus", || desk::focus(&desk.window) == "in it");
    heard.take();
    desk.press(desk::RETURN, false);
    wait_until("the key", || {
        heard.borrow().iter().any(|one| one == "key Enter")
    });
    // What the page leaves comes back before the answer.
    answers();
    assert_eq!(presses.get(), 0);
    running.quit();
}

fn the_view_has_a_size_of_its_own_and_stays_in_the_tree() {
    use nativane::App;

    let heard: Rc<RefCell<Vec<String>>> = Rc::default();
    let log = Rc::clone(&heard);
    let mut made = None;
    let running = App::new("dev.nativane.Browser")
        .start(|ui| {
            let view = nativane_browser::browser(ui).html(COMMANDS);
            view.on_message(move |text| log.borrow_mut().push(text));
            let other = ui.label().text("Another page");
            let tabs = ui
                .tabs()
                .child(ui.tab().key("one").text("One").child(ui.row().child(view)))
                .child(ui.tab().key("two").text("Two").child(other));
            ui.window()
                .title("Browser")
                .width(500)
                .height(400)
                .child(tabs);
            made = Some((view, tabs));
        })
        .unwrap();
    let (view, tabs) = made.unwrap();
    let window = desk::window_of_the_application();
    wait_until("the view", || {
        desk::view_in(&window).is_some_and(|widget| desk::size(&widget) == (300, 150))
    });
    let run = |script: &str| {
        heard.take();
        view.send(script);
        wait_until("the page", || heard.borrow().len() == 2);
        heard.borrow().last().cloned().unwrap()
    };
    run("window.mark = 'the same'; nativane.send('')");
    let is_shown = || desk::view_in(&window).is_some_and(|widget| desk::is_shown(&widget));
    view.visible(false);
    wait_until("it to be hidden", || !is_shown());
    assert_eq!(run("nativane.send(window.mark)"), "the same");
    view.visible(true);
    wait_until("it to be shown", is_shown);
    tabs.value("two");
    wait_until("the other page", || !is_shown());
    tabs.value("one");
    wait_until("it to be shown", is_shown);
    assert_eq!(run("nativane.send(window.mark)"), "the same");
    view.width(120).height(90);
    wait_until("another size", || {
        desk::view_in(&window).is_some_and(|widget| desk::size(&widget) == (120, 90))
    });
    view.destroy();
    wait_until("its end", || desk::view_in(&window).is_none());
    running.quit();
}

fn a_page_is_in_the_sandbox_of_the_engine() {
    let all = shown();
    all.browser.set_html(COMMANDS).unwrap();
    all.run("");
    desk::check_sandbox();
}
