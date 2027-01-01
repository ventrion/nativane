//! A window of GTK4 with a view in it, and its user: real events of X through XTEST.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk4::glib;
use gtk4::prelude::*;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, ImageFormat, InputFocus, MapState};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

pub use gtk4::Widget;

pub type Key = u32;
pub const RETURN: Key = 0xff0d;
pub const TAB: Key = 0xff09;
const SHIFT: u32 = 0xffe1;

const KEY_PRESS: u8 = 2;
const KEY_RELEASE: u8 = 3;
const BUTTON_PRESS: u8 = 4;
const BUTTON_RELEASE: u8 = 5;
const MOTION: u8 = 6;

pub fn start() {
    gtk4::init().unwrap();
}

/// Runs the loop until something is so.
#[track_caller]
pub fn wait_until(what: impl std::fmt::Display, mut is_so: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    let context = glib::MainContext::default();
    // So that the loop looks again when nothing happens, and only then, however long a look
    // takes.
    let (pause, low) = (Duration::from_millis(5), glib::Priority::LOW);
    let tick = glib::timeout_add_local_full(pause, low, || glib::ControlFlow::Continue);
    let is_done = loop {
        if is_so() {
            break true;
        }
        if Instant::now() > deadline {
            break false;
        }
        context.iteration(true);
    };
    tick.remove();
    assert!(is_done, "waited in vain for {what}");
}

pub fn is_shown(widget: &Widget) -> bool {
    widget.is_mapped()
}

/// Looks whether the processes of the pages see the files of the user. They have a view of
/// the file system of their own, made by `bwrap`, which not every container allows.
pub fn check_sandbox() {
    let test = [
        "--ro-bind",
        "/",
        "/",
        "--proc",
        "/proc",
        "--unshare-all",
        "true",
    ];
    let status = std::process::Command::new("bwrap").args(test).status();
    if !status.is_ok_and(|status| status.success()) {
        println!("  left out, as there is no sandbox in this container");
        return;
    }
    let read = |path: String| std::fs::read_to_string(path).unwrap_or_default();
    let parent = |id: u32| {
        let status = read(format!("/proc/{id}/status"));
        let line = status.lines().find_map(|line| line.strip_prefix("PPid:"));
        line.and_then(|id| id.trim().parse::<u32>().ok())
    };
    let is_ours = |id: &u32| {
        std::iter::successors(Some(*id), |id| parent(*id).filter(|id| *id > 0))
            .any(|id| id == std::process::id())
    };
    let all = std::fs::read_dir("/proc").unwrap().flatten();
    let all = all.filter_map(|one| one.file_name().to_str()?.parse::<u32>().ok());
    let pages: Vec<u32> = all
        .filter(|id| read(format!("/proc/{id}/comm")).starts_with("WebKitWebProc"))
        .filter(is_ours)
        .collect();
    assert!(!pages.is_empty(), "the process of the page");
    let place = |id: &str| std::fs::read_link(format!("/proc/{id}/ns/mnt")).ok();
    for page in pages {
        assert_ne!(place(&page.to_string()), place("self"), "it sees all files");
    }
}

/// How many windows the program has.
pub fn windows() -> usize {
    gtk4::Window::list_toplevels().len()
}

/// Has the engine pretend that there are a camera and a microphone.
pub fn give_camera(widget: &Widget) {
    let web = widget.first_child().and_downcast::<webkit6::WebView>();
    let settings = webkit6::prelude::WebViewExt::settings(&web.unwrap()).unwrap();
    settings.set_enable_mock_capture_devices(true);
    settings.set_enable_media_stream(true);
}

/// Whether a view that shows nothing is as it was made: no page was ever in it.
pub fn is_empty(widget: &Widget) -> bool {
    use webkit6::prelude::WebViewExt;
    let web = widget.first_child().and_downcast::<webkit6::WebView>();
    let web = web.unwrap();
    let list = web.back_forward_list().and_then(|list| list.current_item());
    web.title().is_none_or(|title| title.is_empty()) && list.is_none()
}

/// Whether the user sees the page, and can do something in it.
pub fn is_page_shown(widget: &Widget) -> bool {
    let web = widget.first_child().unwrap();
    web.is_visible() && web.can_target()
}

/// Whether neither the pointer, the keys nor a screen reader reach the page.
pub fn is_kept_from_input(widget: &Widget) -> bool {
    let web = widget.first_child().unwrap();
    let hidden = gtk4::AccessibleState::Hidden;
    let is_hidden = gtk4::test_accessible_has_state(&web, hidden);
    !web.is_mapped() || !web.can_target() && !web.can_focus() && is_hidden
}

/// Where the focus of a window is, seen from the view in it.
pub fn focus(window: &gtk4::Window) -> &'static str {
    let focus = gtk4::prelude::GtkWindowExt::focus(window);
    let (Some(focus), Some(view)) = (focus, view_in(window)) else {
        return "nowhere";
    };
    let top = |widget: &Widget| widget.compute_bounds(window).map(|bounds| bounds.y());
    match top(&focus) < top(&view) {
        _ if focus.is_ancestor(&view) => "in it",
        true => "before it",
        false => "behind it",
    }
}

/// The only window of an application.
pub fn window_of_the_application() -> gtk4::Window {
    let mut all = gtk4::Window::list_toplevels().into_iter();
    let window = all.find_map(|one| {
        one.downcast::<gtk4::Window>()
            .ok()
            .filter(|w| w.is_mapped())
    });
    window.unwrap()
}

/// The widget of the view, wherever in the window it is.
pub fn view_in(widget: &impl IsA<Widget>) -> Option<Widget> {
    let mut child = widget.first_child();
    while let Some(one) = child {
        if one.type_().name() == "NativaneBrowser" {
            return Some(one);
        }
        if let Some(found) = view_in(&one) {
            return Some(found);
        }
        child = one.next_sibling();
    }
    None
}

pub fn size(widget: &Widget) -> (i32, i32) {
    (widget.width(), widget.height())
}

pub struct Desk {
    pub window: gtk4::Window,
    pub all: gtk4::Box,
}

impl Desk {
    /// A window that shows a view.
    pub fn new(view: &Widget) -> Desk {
        let all = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        view.set_vexpand(true);
        all.append(view);
        let window = gtk4::Window::builder()
            .title("Browser")
            .default_width(400)
            .default_height(300)
            .child(&all)
            .build();
        window.present();
        wait_until("the window", || view.is_mapped() && view.width() > 0);
        Desk { window, all }
    }

    /// The window of an application that has a view in it.
    pub fn at(window: gtk4::Window) -> Desk {
        let all = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        Desk { window, all }
    }

    /// Puts a default button below the view, and counts how often it is pressed.
    pub fn add_default_button(&self) -> Rc<Cell<u32>> {
        let button = gtk4::Button::with_label("Default");
        self.all.append(&button);
        self.window.set_default_widget(Some(&button));
        let presses = Rc::<Cell<u32>>::default();
        let pressed = Rc::clone(&presses);
        button.connect_clicked(move |_| pressed.set(pressed.get() + 1));
        presses
    }

    /// The color in the middle of a view, on the screen, once the window has drawn what is so
    /// now. With that comes all else in the window, as the address in a field.
    /// WebKit hands on what a page does before GTK draws, so on a busy machine a page can
    /// hold that up. Then the whole window stays as it was, and there is nothing to look at.
    pub fn color(&self, view: &Widget) -> Option<[u8; 3]> {
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            return None;
        }
        let clock = self.window.frame_clock().unwrap();
        let drawn = Rc::<Cell<u32>>::default();
        let one_more = Rc::clone(&drawn);
        let hear = clock.connect_after_paint(move |_| one_more.set(one_more.get() + 1));
        self.window.queue_draw();
        let begin = Instant::now();
        wait_until("the window to be drawn", || {
            clock.request_phase(gtk4::gdk::FrameClockPhase::PAINT);
            drawn.get() > 1 || begin.elapsed() > Duration::from_secs(2)
        });
        clock.disconnect(hear);
        if drawn.get() < 2 {
            println!("  the page holds up the drawing of the window");
            return None;
        }
        let (x, root, _) = self.user();
        let (left, top) = self.middle(&x, view);
        let image = x.get_image(ImageFormat::Z_PIXMAP, root, left, top, 1, 1, !0);
        let data = image.unwrap().reply().unwrap().data;
        Some([data[2], data[1], data[0]])
    }

    /// Drags an address from elsewhere into the middle of a view. The answer is whether that
    /// can be done here.
    pub fn drop_into(&self, view: &Widget, address: &str) -> bool {
        self.drag(view, address, true);
        true
    }

    /// The same where nothing takes it.
    pub fn drag_over(&self, view: &Widget, address: &str) {
        self.drag(view, address, false);
    }

    fn drag(&self, view: &Widget, address: &str, is_taken: bool) {
        let source = gtk4::Label::new(Some("Drag me"));
        self.all.prepend(&source);
        let bytes = glib::Bytes::from_owned(format!("{address}\r\n"));
        let content = gtk4::gdk::ContentProvider::for_bytes("text/uri-list", &bytes);
        let drag = gtk4::DragSource::new();
        let state = Rc::new(Cell::new("not even pressed"));
        let (asked, begun, ended) = (Rc::clone(&state), Rc::clone(&state), Rc::clone(&state));
        drag.connect_prepare(move |_, _, _| {
            asked.set("asked for what it drags");
            Some(content.clone())
        });
        let pressed = Rc::clone(&state);
        drag.connect_begin(move |_, _| pressed.set("pressed"));
        drag.connect_drag_begin(move |_, _| begun.set("begun"));
        drag.connect_drag_end(move |_, _, _| ended.set("ended"));
        source.add_controller(drag);
        let over = gtk4::DropControllerMotion::new();
        view.add_controller(over.clone());
        wait_until("the source", || source.is_mapped() && source.width() > 0);

        let (x, root, _) = self.user();
        let send = |kind, detail, (left, top)| {
            let now = x11rb::CURRENT_TIME;
            x.xtest_fake_input(kind, detail, now, root, left, top, 0)
                .unwrap();
            x.get_input_focus().unwrap().reply().unwrap();
        };
        let (left, top) = self.middle(&x, source.upcast_ref());
        send(MOTION, 0, (left, top));
        send(BUTTON_PRESS, 1, (left, top));
        // GTK keeps only the last of the moves that wait, so they come one by one.
        let mut turn = 0;
        struct State(Rc<Cell<&'static str>>);
        impl std::fmt::Display for State {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "the drag to begin, which was {}", self.0.get())
            }
        }
        wait_until(State(Rc::clone(&state)), || {
            turn += 1;
            if turn % 20 == 0 {
                send(MOTION, 0, (left + turn / 20 % 5 * 12, top));
            }
            state.get() == "begun"
        });
        let (left, top) = self.middle(&x, view);
        let mut turn = 0;
        // The page answers whether it takes it, which has to be there before the end.
        wait_until("the view to be reached", || {
            turn += 1;
            if turn % 20 == 0 {
                send(MOTION, 0, (left + turn / 20 % 3, top));
            }
            let drop = over.drop();
            drop.is_some_and(|drop| !is_taken || !drop.actions().is_empty()) && turn > 100
        });
        send(BUTTON_RELEASE, 1, (left, top));
        wait_until("the drag to end", || state.get() == "ended");
        view.remove_controller(&over);
        self.all.remove(&source);
    }

    /// Whether the user is asked for a file.
    pub fn asks_for_file(&self) -> bool {
        let all = gtk4::Window::list_toplevels().into_iter();
        all.filter(|one| one.is_mapped()).count() > 1
    }

    /// Gives the view this size, as a container does that has no more room, or all of it again.
    pub fn give(&self, view: &Widget, size: Option<(i32, i32)>) {
        // What is in it can be smaller than it is by nature.
        let room = view.ancestor(gtk4::ScrolledWindow::static_type());
        let room = room.and_downcast::<gtk4::ScrolledWindow>();
        let room = room.unwrap_or_else(|| {
            let room = gtk4::ScrolledWindow::new();
            room.set_policy(gtk4::PolicyType::External, gtk4::PolicyType::External);
            self.all.remove(view);
            room.set_child(Some(view));
            self.all.append(&room);
            room
        });
        let (width, height) = size.unwrap_or((-1, -1));
        room.set_size_request(width, height);
        room.set_vexpand(size.is_none());
        room.set_halign(match size {
            Some(_) => gtk4::Align::Start,
            None => gtk4::Align::Fill,
        });
        wait_until("the other size", || match size {
            Some(size) => (view.width(), view.height()) == size,
            None => view.width() > 100 && view.height() > 100,
        });
    }

    /// Takes the focus away from the view.
    pub fn leave(&self) {
        gtk4::prelude::GtkWindowExt::set_focus(&self.window, None::<&Widget>);
    }

    fn window_of_x(&self, x: &RustConnection) -> u32 {
        let root = x.setup().roots[0].root;
        let title = self.window.title().unwrap();
        let mut found = 0;
        wait_until("the window of X", || {
            let children = x.query_tree(root).unwrap().reply().unwrap().children;
            let is_ours = |&child: &u32| {
                let name = AtomEnum::WM_NAME;
                let name = x.get_property(false, child, name, AtomEnum::ANY, 0, 1024);
                let state = x.get_window_attributes(child).unwrap().reply();
                name.unwrap()
                    .reply()
                    .is_ok_and(|n| n.value == title.as_bytes())
                    && state.is_ok_and(|state| state.map_state == MapState::VIEWABLE)
            };
            found = children.into_iter().find(is_ours).unwrap_or_default();
            found != 0
        });
        found
    }

    fn user(&self) -> (RustConnection, u32, u32) {
        let (x, screen) = x11rb::connect(None).unwrap();
        let root = x.setup().roots[screen].root;
        let found = self.window_of_x(&x);
        let parent = InputFocus::PARENT;
        let focus = x.set_input_focus(parent, found, x11rb::CURRENT_TIME);
        focus.unwrap().check().unwrap();
        wait_until("the window to be active", || self.window.is_active());
        (x, root, found)
    }

    pub fn hide_and_show(&self, widget: &Widget) {
        widget.set_visible(false);
        wait_until("it to be hidden", || !widget.is_mapped());
        widget.set_visible(true);
        wait_until("it to be shown", || widget.is_mapped());
    }

    /// Takes a widget into another window, and back.
    pub fn move_to_another(&self, widget: &Widget) {
        self.all.remove(widget);
        let other = Desk::new(widget);
        other.all.remove(widget);
        self.all.append(widget);
        wait_until("it to be back", || widget.is_mapped());
    }

    /// Clicks in the middle of a widget.
    pub fn click(&self, widget: &impl IsA<Widget>) {
        self.click_with(widget, 1);
    }

    /// What the menu has that the right button opens in the middle of a view.
    pub fn menu_of(&self, view: &Widget) -> Option<Vec<String>> {
        let web = view.first_child().and_downcast::<webkit6::WebView>();
        let found = Rc::<Cell<Option<Vec<String>>>>::default();
        let seen = Rc::clone(&found);
        // It runs after the function of the library, and keeps the menu from the screen.
        let web = web.unwrap();
        webkit6::prelude::WebViewExt::connect_context_menu(&web, move |_, menu, _| {
            let items = menu.items().into_iter();
            let items = items.map(|item| format!("{:?}", item.stock_action()));
            seen.set(Some(items.collect()));
            true
        });
        self.click_with(view, 3);
        let mut menu = None;
        wait_until("the menu", || {
            menu = found.take();
            menu.is_some()
        });
        menu
    }

    /// The middle of a widget on the screen.
    fn middle(&self, x: &RustConnection, widget: &Widget) -> (i16, i16) {
        let window = self.window_of_x(x);
        let bounds = widget.compute_bounds(&self.window).unwrap();
        let (dx, dy) = self.window.surface_transform();
        let origin = x.get_geometry(window).unwrap().reply().unwrap();
        let left = f64::from(bounds.x() + bounds.width() / 2.0) + dx;
        let top = f64::from(bounds.y() + bounds.height() / 2.0) + dy;
        (left as i16 + origin.x, top as i16 + origin.y)
    }

    pub fn click_with(&self, widget: &impl IsA<Widget>, button: u8) {
        let (x, root, _) = self.user();
        let (left, top) = self.middle(&x, widget.upcast_ref());
        for (kind, detail) in [
            (MOTION, 0),
            (BUTTON_PRESS, button),
            (BUTTON_RELEASE, button),
        ] {
            let now = x11rb::CURRENT_TIME;
            x.xtest_fake_input(kind, detail, now, root, left, top, 0)
                .unwrap();
        }
        x.get_input_focus().unwrap().reply().unwrap();
    }

    /// Presses a key that every keyboard has.
    pub fn press(&self, symbol: Key, with_shift: bool) {
        let (x, root, _) = self.user();
        let (first, last) = (x.setup().min_keycode, x.setup().max_keycode);
        let mapping = x.get_keyboard_mapping(first, last - first + 1);
        let mapping = mapping.unwrap().reply().unwrap();
        let of = |symbol: u32| {
            let mut keys = mapping.keysyms.chunks(mapping.keysyms_per_keycode.into());
            first + keys.position(|key| key[0] == symbol).unwrap() as u8
        };
        let send = |kind, symbol| {
            x.xtest_fake_input(kind, of(symbol), x11rb::CURRENT_TIME, root, 0, 0, 0)
                .unwrap();
        };
        if with_shift {
            send(KEY_PRESS, SHIFT);
        }
        send(KEY_PRESS, symbol);
        send(KEY_RELEASE, symbol);
        if with_shift {
            send(KEY_RELEASE, SHIFT);
        }
        x.get_input_focus().unwrap().reply().unwrap();
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        self.window.destroy();
    }
}
