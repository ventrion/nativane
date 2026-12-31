use std::cell::RefCell;
use std::rc::Rc;

use nativane_browser::library::Browser as _;
use nativane_browser::platform::Browser;

use crate::desk::{self, Desk, Widget, wait_until};
use crate::server::Server;

/// Runs the tests whose names have one of the words of the command line in them.
macro_rules! tests {
    ($($name:ident),* $(,)?) => {
        pub fn run() {
            let words: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with('-')).collect();
            desk::start();
            let all: &[(&str, fn())] = &[$((stringify!($name), $name)),*];
            let (mut passed, mut failed) = (0, Vec::new());
            for (name, test) in all {
                if words.is_empty() || words.iter().any(|word| name.contains(&**word)) {
                    println!("test {name} ...");
                    match std::panic::catch_unwind(test) {
                        Ok(()) => passed += 1,
                        Err(_) => failed.push(name),
                    }
                    let result = if failed.last() == Some(&name) { "FAILED" } else { "ok" };
                    println!("test {name} ... {result}");
                }
            }
            let ignored = all.len() - passed - failed.len();
            let result = if failed.is_empty() { "ok" } else { "FAILED" };
            println!("\nfailed: {failed:?}\n");
            println!("test result: {result}. {passed} passed; {} failed; {ignored} ignored", failed.len());
            std::process::exit(if failed.is_empty() { 0 } else { 101 });
        }
    };
}

tests! {
    messages_go_both_ways,
    another_page_gets_no_message,
    a_frame_gets_no_message,
    html_that_is_loaded_again_by_itself_stays,
    no_window_opens,
    nothing_is_downloaded,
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
}

/// A view in a window, and what it has told.
struct Shown {
    browser: Browser,
    widget: Widget,
    desk: Desk,
    told: Rc<RefCell<Vec<String>>>,
}

fn made() -> (Browser, Rc<RefCell<Vec<String>>>) {
    let browser = Browser::new().unwrap();
    let told: Rc<RefCell<Vec<String>>> = Rc::default();
    let log = |name: &'static str| {
        let told = Rc::clone(&told);
        Box::new(move |text: String| told.borrow_mut().push(format!("{name} {text}")))
    };
    browser.on_address(log("address")).unwrap();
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

    /// Waits for an event.
    #[track_caller]
    fn hears(&self, what: &str) {
        let caller = std::panic::Location::caller();
        let mut waited = 0;
        wait_until(&format!("{what:?} at {caller}"), || {
            waited += 1;
            if waited == 3000 {
                eprintln!("  so far {:?}", self.told.borrow());
            }
            self.has_told(what)
        });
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

    fn click(&self) {
        self.desk.click(&self.widget);
    }
}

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

fn messages_go_both_ways() {
    let all = shown();
    let text = "a\0b \"quoted\" \u{2028} 🙂 </script> ${1} \\";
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
        ("going_back", "history.back()".into(), "", false),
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
            server.html("/after", "<title>After</title>");
            all.browser.set_address(&server.at("/after")).unwrap();
            all.hears("title After");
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
        let mut sent = 0;
        if name == "no_page" {
            // The script has ended with its page.
            all.hears("address about:blank");
            all.browser.send("a secret").unwrap();
            continue;
        }
        wait_until(&format!("{looked}, but for {:?}", all.told), || {
            // While the one goes and the other comes, and after that. In HTML it is a script.
            all.browser.send(&format!("'secret {sent}'")).unwrap();
            sent += 1;
            server.asked(&looked).len() > before
        });
        let reports = server.asked("/report");
        assert_eq!(reports, [""; 0], "{name}");
        assert!(!all.has_told("message forged"), "{name}");
        assert!(all.has_told(&format!("address {other}")) || name == "a_form");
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
        wait_until(&format!("an error, but for {:?}", all.told), || {
            !all.all_of("error").is_empty()
        });
        let error = all.all_of("error").remove(0);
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
        wait_until("an error", || !all.all_of("error").is_empty());
        assert_eq!(all.all_of("address"), [""; 0]);
    }
    let error = all.all_of("error").remove(0);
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
    // The loopback address is one that these functions work with.
    let ask = "        <body style='height:100vh' onclick='ask()'><script>
        const refused = (e) => e?.name ?? e?.code ?? String(e);
        const place = () => new Promise((_, no) => navigator.geolocation.getCurrentPosition(
            () => no('a place'), (e) => no(`refused ${e.code}`)));
        const media = (what) => navigator.mediaDevices.getUserMedia(what)
            .then(() => { throw 'a stream' });
        const state = (name) => navigator.permissions.query({ name })
            .then((s) => { throw s.state }, () => { throw 'unknown' });
        const ask = async () => {
            const all = {
                screen: () => navigator.mediaDevices.getDisplayMedia({ video: true })
                    .then(() => { throw 'a stream' }),
                secure: () => Promise.reject(String(isSecureContext)),
                fullscreen: () => Promise.reject(String(document.fullscreenEnabled ?? false)),
                place, camera: () => media({ video: true }), microphone: () => media({ audio: true }),
                notes: () => Notification.requestPermission().then((s) => { throw s }),
                state: () => state('geolocation'),
            };
            const answers = [];
            for (const [name, one] of Object.entries(all)) {
                try { await one(); } catch (e) { answers.push(`${name} ${refused(e)}`); }
            }
            document.title = answers.join(', ');
        };
        </script>";
    server.html("/page", &format!("<!DOCTYPE html>{}{ask}", drawn("Page")));
    let all = shown();
    // Else the pages are refused because there is no camera.
    desk::give_camera(&all.widget);
    all.browser.set_address(&server.at("/page")).unwrap();
    all.hears("title Page");
    all.click();
    let answers = "screen NotAllowedError, secure true, fullscreen false, place refused 1, camera NotAllowedError, \
        microphone NotAllowedError, notes denied, state denied";
    all.hears(&format!("title {answers}"));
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
    first.browser.reload().unwrap();
    first.hears("title had mark=MARKER/MARKER/MARKER");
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
    // A page that goes elsewhere while the next one is on its way is told as what it is, and
    // the user can still get away from it.
    server.html(
        "/trap",
        "<title>Trap</title><script>setTimeout(() => { location = '/caught'; }, 300)</script>",
    );
    server.html("/caught", "<title>Caught</title>");
    all.browser.set_address(&server.at("/trap")).unwrap();
    all.hears("title Trap");
    all.browser.set_address(&slow).unwrap();
    all.hears("title Caught");
    assert_eq!(all.all_of("address"), [server.at("/caught")]);
    let asked = server.asked("/bank").len();
    all.browser.set_address(&slow).unwrap();
    wait_until("another try", || server.asked("/bank").len() > asked);
    all.told.take();
    // Nor where an agent wants to go.
    server.html(
        "/ticks",
        "<script>let n = 0; setInterval(() => { document.title = `Tick ${n++}`; }, 50)</script>",
    );
    all.browser.set_address(&server.at("/ticks")).unwrap();
    let ticks = || {
        let titles = all.all_of("title");
        titles
            .iter()
            .filter(|text| text.starts_with("Tick"))
            .count()
    };
    wait_until("the page", || ticks() > 0);
    all.browser.enter(&slow).unwrap();
    let before = ticks();
    wait_until("the page to go on", || ticks() > before + 5);
    assert_eq!(all.all_of("address"), [""; 0]);
}

fn a_page_that_is_not_there_is_an_error() {
    let server = Server::start();
    server.html("/page", "<title>Page</title>");
    server.page("/nothing", 204, "", "");
    let all = shown();
    all.browser.set_address(&server.at("/page")).unwrap();
    all.hears("title Page");
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let gone = format!("http://{}/", free.local_addr().unwrap());
    drop(free);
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
        all.browser.set_address(&server.at("/One")).unwrap()
    });
    all.browser.back().unwrap();
    go("Two", &|| {
        all.browser.set_address(&server.at("/Two")).unwrap()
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
    all.click();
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
