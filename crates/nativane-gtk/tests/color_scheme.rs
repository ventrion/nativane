//! An application is dark where the desktop is, which it asks of the settings portal.
//! What is followed is set up once, when Nativane initializes GTK, so this program starts
//! itself once for each case: with a session bus of its own, and a stand-in for the portal
//! on it.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::process::Command;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use gtk4::prelude::*;
use gtk4::{gio, glib};

/// Names what a started program is to do.
const CASE: &str = "NATIVANE_TEST_SCHEME";
const PATIENCE: Duration = Duration::from_secs(10);

const NAME: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const INTERFACE: &str = "org.freedesktop.portal.Settings";

const DARK: u32 = 1;
const LIGHT: u32 = 2;
const NONE: u32 = 0;

#[derive(Clone, Copy, PartialEq)]
enum Portal {
    /// There is none.
    Missing,
    /// It answers `ReadOne` with this.
    Says(u32),
    /// One before version 2 of the interface, which has `Read` only.
    Old(u32),
    /// It takes the question and answers when it is told to.
    Holds,
}

const CASES: [(&str, fn()); 7] = [
    ("dark at the start", dark_at_the_start),
    ("changes", changes),
    ("settings of the user", settings_of_the_user),
    ("no portal", no_portal),
    ("an old portal", old_portal),
    ("late or never", late),
    ("a program with GTK", program_with_gtk),
];

fn main() {
    match std::env::var(CASE) {
        Ok(case) => {
            let case = CASES.iter().find(|(name, _)| *name == case).unwrap();
            case.1();
            println!("done");
        }
        Err(_) => CASES.iter().for_each(|(name, _)| check(name)),
    }
}

fn check(case: &str) {
    // The settings of the user are those of the case.
    let config = std::env::temp_dir().join(format!(
        "nativane-scheme-{}-{}",
        std::process::id(),
        case.replace(' ', "-")
    ));
    std::fs::create_dir_all(config.join("gtk-4.0")).unwrap();
    if case == "settings of the user" {
        let ini = "[Settings]\ngtk-application-prefer-dark-theme=true\n";
        std::fs::write(config.join("gtk-4.0/settings.ini"), ini).unwrap();
    }
    let program = std::env::current_exe().unwrap();
    let output = Command::new(program)
        .env(CASE, case)
        .env("XDG_CONFIG_HOME", &config)
        .env_remove("GTK_THEME")
        // What GTK or GLib complain about fails the case.
        .env("G_DEBUG", "fatal-criticals")
        .output()
        .unwrap();
    std::fs::remove_dir_all(&config).unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success() && !said.contains("panicked"),
        "{case}: {}\n{said}",
        output.status
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "done\n", "{case}");
    println!("{case}: ok");
}

/// What the test tells the stand-in to do.
enum Order {
    /// Tell of a change.
    Change(u32),
    /// Answer the questions that are held, and those that still come.
    Answer(u32),
}

/// A session bus of its own, with the stand-in on a thread of its own: the backend asks
/// and waits on the thread of GTK.
struct Desktop {
    bus: gio::TestDBus,
    orders: mpsc::Sender<Order>,
    context: glib::MainContext,
}

impl Desktop {
    fn new(portal: Portal) -> Desktop {
        let bus = gio::TestDBus::new(gio::TestDBusFlags::NONE);
        // `up` takes the display from the environment, with the rest of a session.
        let display = std::env::var_os("DISPLAY");
        bus.up();
        if let Some(display) = display {
            // Before this program has a second thread that reads the environment.
            // SAFETY: only this thread runs Rust code yet.
            #[allow(unsafe_code)]
            unsafe {
                std::env::set_var("DISPLAY", display);
            }
        }
        let address = bus.bus_address().unwrap().to_string();
        let (orders, ordered) = mpsc::channel();
        let (ready, is_ready) = mpsc::channel();
        let context = glib::MainContext::new();
        let own = context.clone();
        if portal != Portal::Missing {
            std::thread::spawn(move || {
                own.with_thread_default(|| serve(&address, portal, &own, &ordered, &ready))
                    .unwrap();
            });
            is_ready.recv_timeout(PATIENCE).unwrap();
        }
        Desktop {
            bus,
            orders,
            context,
        }
    }

    fn order(&self, order: Order) {
        self.orders.send(order).unwrap();
        self.context.wakeup();
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        // The connection of the process ends the process when its bus goes, and
        // `down`, which the last reference calls, waits for it to go. The daemon of
        // the bus ends with this process.
        std::mem::forget(self.bus.clone());
    }
}

fn serve(
    address: &str,
    portal: Portal,
    context: &glib::MainContext,
    orders: &mpsc::Receiver<Order>,
    ready: &mpsc::Sender<()>,
) {
    let flags = gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
        | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION;
    let bus = gio::DBusConnection::for_address_sync(address, flags, None, gio::Cancellable::NONE);
    let bus = bus.unwrap();
    let methods = match portal {
        Portal::Old(_) => &["Read"][..],
        _ => &["Read", "ReadOne"][..],
    };
    let methods: String = methods
        .iter()
        .map(|method| {
            format!(
                "<method name='{method}'><arg type='s' direction='in'/>\
                 <arg type='s' direction='in'/><arg type='v' direction='out'/></method>"
            )
        })
        .collect();
    let xml = format!("<node><interface name='{INTERFACE}'>{methods}</interface></node>");
    let node = gio::DBusNodeInfo::for_xml(&xml).unwrap();
    let held = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let holds = held.clone();
    let answer = std::rc::Rc::new(std::cell::Cell::new(None));
    let answers = answer.clone();
    bus.register_object(PATH, &node.lookup_interface(INTERFACE).unwrap())
        .method_call(move |_, _, _, _, method, _, invocation| {
            let value = |scheme: u32| (scheme.to_variant(),).to_variant();
            match portal {
                Portal::Says(scheme) => invocation.return_value(Some(&value(scheme))),
                // `Read` wraps the variant once more.
                Portal::Old(scheme) => {
                    assert_eq!(method, "Read");
                    let scheme = glib::Variant::from_variant(&scheme.to_variant());
                    invocation.return_value(Some(&(scheme,).to_variant()));
                }
                Portal::Holds | Portal::Missing => match answers.get() {
                    Some(scheme) => invocation.return_value(Some(&value(scheme))),
                    None => holds.borrow_mut().push(invocation),
                },
            }
        })
        .build()
        .unwrap();
    bus.call_sync(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "RequestName",
        Some(&(NAME, 0u32).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        -1,
        gio::Cancellable::NONE,
    )
    .unwrap();
    ready.send(()).unwrap();
    loop {
        context.iteration(true);
        while let Ok(order) = orders.try_recv() {
            match order {
                Order::Change(scheme) => {
                    let namespace = "org.freedesktop.appearance";
                    let change = (namespace, "color-scheme", scheme.to_variant()).to_variant();
                    bus.emit_signal(None, PATH, INTERFACE, "SettingChanged", Some(&change))
                        .unwrap();
                }
                Order::Answer(scheme) => {
                    // The backend's second question may still be on its way.
                    answer.set(Some(scheme));
                    for invocation in held.take() {
                        invocation.return_value(Some(&(scheme.to_variant(),).to_variant()));
                    }
                }
            }
        }
    }
}

fn is_dark() -> bool {
    let settings = gtk4::Settings::default().unwrap();
    settings.is_gtk_application_prefer_dark_theme()
}

/// Runs the main loop until the application is dark, or is not.
#[track_caller]
fn wait_until_dark(dark: bool) {
    let context = glib::MainContext::default();
    let start = Instant::now();
    let tick = glib::timeout_add_local(Duration::from_millis(5), || glib::ControlFlow::Continue);
    while is_dark() != dark {
        assert!(start.elapsed() < PATIENCE, "waiting for dark to be {dark}");
        context.iteration(true);
    }
    tick.remove();
}

/// Makes an application, which is when Nativane initializes GTK.
fn start() -> (nativane_core::Application, nativane_gtk::Gtk) {
    nativane_gtk::application().unwrap()
}

fn dark_at_the_start() {
    let _desktop = Desktop::new(Portal::Says(DARK));
    let _application = start();
    // Without a loop in between, so for the first picture.
    assert!(is_dark());
}

fn changes() {
    let desktop = Desktop::new(Portal::Says(LIGHT));
    let _application = start();
    assert!(!is_dark());
    for (scheme, dark) in [(DARK, true), (LIGHT, false), (DARK, true), (NONE, false)] {
        desktop.order(Order::Change(scheme));
        wait_until_dark(dark);
    }
}

fn settings_of_the_user() {
    let desktop = Desktop::new(Portal::Says(NONE));
    let _application = start();
    assert!(is_dark(), "no preference changes nothing");
    desktop.order(Order::Change(LIGHT));
    wait_until_dark(false);
    desktop.order(Order::Change(NONE));
    wait_until_dark(true);
}

fn no_portal() {
    let _desktop = Desktop::new(Portal::Missing);
    let _application = start();
    assert!(!is_dark());
}

fn old_portal() {
    let _desktop = Desktop::new(Portal::Old(DARK));
    let _application = start();
    assert!(is_dark());
}

fn late() {
    let desktop = Desktop::new(Portal::Holds);
    let before = Instant::now();
    let _application = start();
    // Far more than the limit, and far less than D-Bus waits for an answer.
    assert!(
        before.elapsed() < Duration::from_secs(5),
        "the start waited for the portal"
    );
    assert!(!is_dark());
    desktop.order(Order::Answer(DARK));
    wait_until_dark(true);
}

fn program_with_gtk() {
    let _desktop = Desktop::new(Portal::Says(DARK));
    gtk4::init().unwrap();
    let _application = start();
    assert!(!is_dark());
}
