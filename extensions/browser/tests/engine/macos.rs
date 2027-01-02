//! What only macOS has: a process of the page that gives its pictures to the window server
//! itself, and what WebKit there asks the user for, or the application.
#![allow(unsafe_code)]

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use objc2::ffi::method_setImplementation;
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, Imp, Sel};
use objc2::{class, msg_send, sel};
use objc2_foundation::{NSBundle, NSInteger, ns_string};

use super::*;

pub const CASES: &[(&str, fn())] = &[
    (
        "no_page_can_ask_for_the_screen",
        no_page_can_ask_for_the_screen,
    ),
    ("a_page_cannot_hear_the_user", a_page_cannot_hear_the_user),
    (
        "a_busy_application_shows_no_page_too_early",
        a_busy_application_shows_no_page_too_early,
    ),
    (
        "a_page_that_stops_its_way_is_seen_under_its_address",
        a_page_that_stops_its_way_is_seen_under_its_address,
    ),
    (
        "nothing_is_dropped_into_a_page_that_nobody_sees",
        nothing_is_dropped_into_a_page_that_nobody_sees,
    ),
    ("a_flood_ends_with_its_page", a_flood_ends_with_its_page),
];

/// Whether this may ask macOS for what it protects. Should one of these tests fail elsewhere,
/// macOS would ask whoever is in front of the screen.
fn is_ci() -> bool {
    let is_ci = std::env::var_os("CI").is_some();
    if !is_ci {
        println!("  left out, as this is not CI");
    }
    is_ci
}

/// From a frame whose address was still loading, a page once got the picture of the screen: see
/// `not_in_headers` in `appkit.rs`.
fn no_page_can_ask_for_the_screen() {
    if !is_ci() {
        return;
    }
    let setter = sel!(_setMediaDevicesEnabled:);
    assert!(
        class!(WKPreferences).instance_method(setter).is_some(),
        "WebKit no longer has the setting mediaDevicesEnabled: pages can ask for the screen"
    );
    let server = Server::start();
    server.never("/never");
    server.html("/inside", "x");
    server.html("/found", "");
    let page = "<body style='height:100vh'><script>
        const all = { page: window };
        const frame = (name, set) => {
            const one = document.createElement('iframe');
            one.style.width = one.style.height = '9px';
            set(one);
            document.body.append(one);
            // At once it is the empty document, whatever comes then.
            all[`${name} at once`] = one.contentWindow;
            return new Promise((done) => {
                one.onload = done; setTimeout(done, 1000);
            }).then(() => { all[name] = one.contentWindow });
        };
        addEventListener('load', async () => {
            await Promise.all([
                frame('empty', () => {}),
                frame('written', (one) => { one.srcdoc = 'x' }),
                frame('loading', (one) => { one.src = '/never' }),
                frame('inside', (one) => { one.src = '/inside' }),
                frame('blob', (one) => {
                    one.src = URL.createObjectURL(new Blob(['x'], { type: 'text/html' })) }),
            ]);
            document.title = 'Ready';
        });
        onclick = () => {
            for (const [name, where] of Object.entries(all)) {
                let found = typeof where.navigator.mediaDevices;
                try {
                    where.navigator.mediaDevices.getDisplayMedia({ video: true });
                    found += ', asked';
                } catch (error) { found += `, ${error.name}` }
                fetch(`/found?${name}: ${found}`);
            }
        };</script>";
    server.html("/page", page);
    let all = shown();
    all.browser.set_address(&server.at("/page")).unwrap();
    all.hears("title Ready");
    all.click();
    let begin = Instant::now();
    wait_until("what the page finds", || {
        server.asked("/found").len() == 11 || begin.elapsed() > Duration::from_secs(5)
    });
    assert_eq!(
        server.asked("/found").len(),
        11,
        "{:?}",
        server.asked("/found")
    );
    for one in server.asked("/found") {
        let one = one.replace("%20", " ");
        assert!(one.ends_with(": undefined, TypeError"), "{one}");
    }
}

/// How often WebKit has asked for the microphone, which it does for speech too.
static ASKED: AtomicU32 = AtomicU32::new(0);
/// What the library does then.
static ANSWERS: Mutex<Option<Ask>> = Mutex::new(None);

type Ask = unsafe extern "C-unwind" fn(
    *mut AnyObject,
    Sel,
    *mut AnyObject,
    *mut AnyObject,
    *mut AnyObject,
    NSInteger,
    *mut AnyObject,
);

/// Counts how often the library is asked, and asks it.
unsafe extern "C-unwind" fn count(
    library: *mut AnyObject,
    name: Sel,
    web: *mut AnyObject,
    origin: *mut AnyObject,
    frame: *mut AnyObject,
    kind: NSInteger,
    answer: *mut AnyObject,
) {
    ASKED.fetch_add(1, Ordering::SeqCst);
    let answers = ANSWERS.lock().unwrap().unwrap();
    // SAFETY: what WebKit has called it with.
    unsafe { answers(library, name, web, origin, frame, kind, answer) };
}

/// WebKit asks the library before it recognises speech, if the user has allowed that and the
/// microphone to the application. `scripts/macos/speech.sh` gives this program both.
fn a_page_cannot_hear_the_user() {
    let text = ns_string!("NSSpeechRecognitionUsageDescription");
    if !is_ci() {
        return;
    }
    if NSBundle::mainBundle()
        .objectForInfoDictionaryKey(text)
        .is_none()
    {
        // macOS itself refuses then.
        println!("  left out, as macOS has no permissions for this program");
        return;
    }
    let server = Server::start();
    server.html("/heard", "");
    server.never("/never");
    for from in ["window", "frames[0]", "frames[1]"] {
        let page = format!(
            "<body style='height:100vh'><script>
             const say = (what) => fetch(`/heard?{from}: ${{what}}`);
             addEventListener('load', () => {{
                for (const address of ['', '/never']) {{
                    const one = document.createElement('iframe');
                    one.style.width = one.style.height = '9px';
                    if (address) one.src = address;
                    document.body.append(one);
                }}
                document.title = 'Ready';
             }});
             onclick = () => {{
                const speech = new {from}.webkitSpeechRecognition();
                for (const kind of ['start', 'audiostart', 'soundstart', 'result'])
                    speech.addEventListener(kind, () => say(kind));
                speech.onerror = (e) => say(e.error);
                speech.start();
             }};</script>"
        );
        server.html("/page", &page);
        let all = shown();
        // SAFETY: the function has the type of the method, and calls the one before.
        unsafe {
            let web = all.widget.subviews().firstObject().unwrap();
            let library: Retained<AnyObject> = msg_send![&*web, UIDelegate];
            let name = sel!(webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:);
            let method = library.class().instance_method(name).unwrap();
            let mut answers = ANSWERS.lock().unwrap();
            if answers.is_none() {
                *answers = Some(std::mem::transmute::<Imp, Ask>(method.implementation()));
                let count = std::mem::transmute::<Ask, Imp>(count as Ask);
                method_setImplementation(std::ptr::from_ref(method).cast_mut(), count);
            }
        }
        all.browser.set_address(&server.at("/page")).unwrap();
        all.hears("title Ready");
        // The first time macOS 15 sometimes refuses without asking.
        let (before, heard) = (ASKED.load(Ordering::SeqCst), "/heard");
        for _ in 0..5 {
            let count = server.asked(heard).len();
            all.click();
            wait_until("an answer to the page", || {
                server.asked(heard).len() > count
            });
            if ASKED.load(Ordering::SeqCst) > before {
                break;
            }
        }
        // What would come after the beginning.
        pass(500);
        let heard = server.asked(heard);
        println!("  {heard:?}");
        assert!(
            ASKED.load(Ordering::SeqCst) > before,
            "{from}: nobody asked"
        );
        assert!(
            heard.iter().all(|one| one.ends_with("not-allowed")),
            "{heard:?}"
        );
    }
    // For the script, which does not learn how this program ends.
    println!("  refused each time");
}

/// The library hides the page before it allows the next one, and tells the window server so at
/// once. Else the next page is seen while the application is busy, before anybody has asked it
/// where it is, or the one before stays.
fn a_busy_application_shows_no_page_too_early() {
    if !is_ci() {
        return;
    }
    const BLUE: [u8; 3] = [0, 0, 255];
    for is_same_site in [true, false] {
        let server = Server::start();
        let next = match is_same_site {
            true => server.at("/next"),
            false => server.elsewhere("/next"),
        };
        server.html(
            "/next",
            "<style>html { background: rgb(0, 0, 255) }</style><body>next",
        );
        server.html("/first", &staying(""));
        let all = shown();
        all.browser.set_address(&server.at("/first")).unwrap();
        let screen = all.desk.screen(&all.widget).unwrap();
        wait_until("the first page", || screen.color() == Some(RED));
        // Once more under this path, it goes on.
        let go = format!("setTimeout(() => {{ location = '{next}' }}, 300)");
        server.html("/first", &staying(&go));
        all.browser.reload().unwrap();
        wait_until("the page again", || !desk::is_page_shown(&all.widget));
        wait_until("the page again", || desk::is_page_shown(&all.widget));
        // The moment in which the library has given the permission.
        wait_until("the permission", || !desk::is_page_shown(&all.widget));
        let is_over = Arc::<AtomicBool>::default();
        let is_over_there = Arc::clone(&is_over);
        let look = std::thread::spawn(move || {
            let mut seen = Vec::new();
            while !is_over_there.load(Ordering::SeqCst) {
                if let Some(color) = screen.color()
                    && seen.last() != Some(&color)
                {
                    seen.push(color);
                }
            }
            seen
        });
        // Busy for so long, and the loop does not turn.
        std::thread::sleep(Duration::from_millis(1500));
        is_over.store(true, Ordering::SeqCst);
        let seen = look.join().unwrap();
        println!("  same site {is_same_site}: {seen:?}");
        assert!(!seen.is_empty());
        assert!(!seen.contains(&BLUE), "the next page is seen: {seen:?}");
        assert!(!seen.contains(&RED), "the page before is seen: {seen:?}");
        wait_until("the next page", || screen.color() == Some(BLUE));
        assert!(all.has_told(&format!("address {next}")));
    }
}

/// A page gets the permission for the next one, and then has it fail, or another one. The next
/// may have painted already, as its process does that before WebKit tells of it. This has never
/// seen that, also not while the library took any failure for that of the next page.
fn a_page_that_stops_its_way_is_seen_under_its_address() {
    if !is_ci() {
        return;
    }
    const BLUE: [u8; 3] = [0, 0, 255];
    let ways = [
        "location = BANK; setTimeout(() => stop(), n * 7 % 60)",
        "location = BANK; setTimeout(() => { location = EMPTY }, n * 7 % 60)",
        "fetch('/long'); location = BANK; setTimeout(() => { location = 'foo:x'; stop() }, n * 7 % 60)",
    ];
    for way in ways {
        for (pause, is_same_site) in [(0, true), (0, false), (40, true), (40, false)] {
            let server = Server::start();
            let bank = server.at("/bank");
            let evil = match is_same_site {
                true => server.at("/evil"),
                false => server.elsewhere("/evil"),
            };
            server.page("/empty", 204, "", "");
            // It is still loading when it goes on, so that its own end is a failure too.
            server.never("/long");
            let way = way
                .replace("BANK", &format!("'{bank}?' + n"))
                .replace("EMPTY", &format!("'{}'", server.at("/empty")));
            server.html(
                "/evil",
                &format!(
                    "<style>html {{ background: rgb(255, 0, 0) }}</style><body><img src='/long'>
                     <script>let n = Date.now() % 97;
                     setInterval(() => {{ n++; {way} }}, 80)</script>"
                ),
            );
            server.html(
                "/bank",
                &format!(
                    "<style>html {{ background: rgb(0, 0, 255) }}</style><body>
                     <script>setTimeout(() => {{ location = '{evil}' }}, 60)</script>"
                ),
            );
            let all = shown();
            let (believed, library) =
                (Arc::<Mutex<String>>::default(), Rc::downgrade(&all.browser));
            let now = Arc::clone(&believed);
            let count = Rc::new(std::cell::Cell::new(0));
            let counts = Rc::clone(&count);
            let hear = move |address| {
                *now.lock().unwrap() = address;
                counts.set(counts.get() + 1);
                library.upgrade().unwrap().address_heard().unwrap();
            };
            all.browser.on_address(Box::new(hear)).unwrap();
            let screen = all.desk.screen(&all.widget).unwrap();
            let is_over = Arc::<AtomicBool>::default();
            let is_over_there = Arc::clone(&is_over);
            *believed.lock().unwrap() = evil.clone();
            let (first, second) = (evil.clone(), bank.clone());
            let look = std::thread::spawn(move || {
                let (mut reds, mut blues, mut wrong) = (0, 0, Vec::new());
                while !is_over_there.load(Ordering::SeqCst) {
                    let before = believed.lock().unwrap().clone();
                    let color = screen.color();
                    let after = believed.lock().unwrap().clone();
                    let owner = match color {
                        Some(RED) => (&mut reds, &first),
                        Some(BLUE) => (&mut blues, &second),
                        _ => continue,
                    };
                    *owner.0 += 1;
                    if !before.starts_with(owner.1) && !after.starts_with(owner.1) {
                        wrong.push((color, after));
                    }
                }
                (reds, blues, wrong)
            });
            all.browser.set_address(&evil).unwrap();
            let (begin, errors) = (Instant::now(), std::cell::Cell::new(0));
            wait_until("a while", || {
                // Where nothing was left, the user goes there again.
                if errors.replace(all.all_of("error").len()) < all.all_of("error").len()
                    && desk::is_empty(&all.widget)
                {
                    all.browser.enter(&evil).unwrap();
                }
                // The application is busy most of the time.
                std::thread::sleep(Duration::from_millis(pause));
                begin.elapsed() > Duration::from_millis(1500)
            });
            is_over.store(true, Ordering::SeqCst);
            let (reds, blues, wrong) = look.join().unwrap();
            println!(
                "  {pause} {is_same_site}: {} events, {reds} times red, {blues} times blue, \
                 {} times wrong; errors {:?}",
                count.get(),
                wrong.len(),
                all.all_of("error").last()
            );
            assert!(
                wrong.is_empty(),
                "{way}: {:?}",
                &wrong[..wrong.len().min(3)]
            );
        }
    }
}

/// AppKit asks the views below the pointer for a drag, without a look at `hitTest`.
fn nothing_is_dropped_into_a_page_that_nobody_sees() {
    let server = Server::start();
    server.html(
        "/page",
        "<body style='height:100vh' ondragover='event.preventDefault()'
          ondrop=\"event.preventDefault(); document.title = 'Dropped'\"><script>
         const begin = Date.now(); const slow = () => { const t = Date.now();
            while (Date.now() - t < 600); if (t - begin < 2000) setTimeout(slow);
            else document.title = 'At rest' }; slow();</script>",
    );
    let page = server.at("/page");
    server.page("/leads", 302, &format!("Location: {page}"), "");
    let (browser, told) = made();
    let log = Rc::clone(&told);
    // It is slow to handle where the page is.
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
    all.browser.set_address(&server.at("/leads")).unwrap();
    all.hears(&format!("address {page}"));
    for stage in ["hidden", "paints"] {
        if stage == "paints" {
            all.browser.address_heard().unwrap();
        }
        assert!(!desk::is_page_shown(&all.widget), "{stage}");
        let Some(is_dropped) = all.desk.is_dropped(&all.widget, &page) else {
            return;
        };
        assert!(!is_dropped, "{stage}");
        assert!(!desk::is_page_shown(&all.widget), "{stage}: too early");
    }
    all.hears("title At rest");
    wait_until("the page", || desk::is_page_shown(&all.widget));
    assert!(!all.has_told("title Dropped"));
    // It takes it once it is shown, or this would say nothing.
    assert!(all.desk.drop_into(&all.widget, &page));
    all.hears("title Dropped");
}

/// What the application gives next takes the view of a page away, and nobody holds it any more.
/// WebKit ends the process then, so the page floods no thread and nothing that comes after it.
fn a_flood_ends_with_its_page() {
    for flood in ["document.title = n++", LINKS] {
        let server = Server::start();
        server.html("/evil", &flooding(flood));
        server.html("/home", "<title>Home</title>");
        let all = shown();
        all.browser.set_address(&server.at("/evil")).unwrap();
        wait_until("the flood", || server.asked("/alive").len() > 3);
        let view = Weak::from_retained(&all.widget.subviews().firstObject().unwrap());
        all.browser.set_address(&server.at("/home")).unwrap();
        wait_until("the end of its view", || view.load().is_none());
        has_ended(&server, flood);
        all.hears("title Home");
    }
}
