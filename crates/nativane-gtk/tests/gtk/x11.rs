//! A user at the keyboard and the pointer: real X events through XTEST.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk4::glib::translate::IntoGlib as _;
use gtk4::prelude::*;
use gtk4::{gdk, glib};
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, CONFIGURE_NOTIFY_EVENT, ChangeWindowAttributesAux, ClientMessageEvent,
    ConfigureNotifyEvent, ConfigureWindowAux, ConnectionExt as _, CreateWindowAux, EventMask,
    InputFocus, MapState, PropMode, StackMode, Window, WindowClass,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use crate::support::{key_presses, wait_until};

pub const TAB: u32 = 0xff09;
pub const RETURN: u32 = 0xff0d;
pub const ESCAPE: u32 = 0xff1b;
pub const SPACE: u32 = 0x20;
pub const DOWN: u32 = 0xff54;
pub const RIGHT: u32 = 0xff53;
pub const ALT: u32 = 0xffe9;
pub const F7: u32 = 0xffc4;
pub const F10: u32 = 0xffc7;
pub const DELETE: u32 = 0xffff;
pub const BACKSPACE: u32 = 0xff08;
pub const LEFT: u32 = 0xff51;
pub const PAGE_DOWN: u32 = 0xff56;
pub const PAGE_UP: u32 = 0xff55;
pub const HOME: u32 = 0xff50;
pub const END: u32 = 0xff57;
pub const UP: u32 = 0xff52;
pub const DEAD_ACUTE: u32 = 0xfe51;
pub const SHIFT: u32 = 0xffe1;
pub const CONTROL: u32 = 0xffe3;

const KEY_PRESS: u8 = 2;
const KEY_RELEASE: u8 = 3;
const BUTTON_PRESS: u8 = 4;
const BUTTON_RELEASE: u8 = 5;
const MOTION: u8 = 6;

/// A window manager that refuses every new size, see [`User::refuse_sizes`].
pub struct Refusing {
    x: Rc<RustConnection>,
    root: Window,
    manager: Option<glib::SourceId>,
    refused: Rc<Cell<bool>>,
}

impl Refusing {
    /// Whether a window has asked for a size.
    pub fn has_refused(&self) -> bool {
        self.refused.get()
    }
}

impl Drop for Refusing {
    /// The server has ended the redirection when this returns. It would notice only
    /// some time later that the connection is gone, and hand a size that GTK asks for
    /// in between to a manager that no longer answers.
    fn drop(&mut self) {
        let nothing = ChangeWindowAttributesAux::new().event_mask(EventMask::NO_EVENT);
        let ended = self.x.change_window_attributes(self.root, &nothing);
        let ended = ended.map(|cookie| cookie.check());
        // A test that has failed already says why.
        if !std::thread::panicking() {
            ended.unwrap().unwrap();
        }
        if let Some(manager) = self.manager.take() {
            manager.remove();
        }
    }
}

pub struct User {
    x: RustConnection,
    root: Window,
    /// The codes of the keys given to [`User::hold`] and not to [`User::release`].
    held: RefCell<Vec<u8>>,
}

impl Drop for User {
    /// Lets go of what is still held, as after a test that has failed: the X server keeps
    /// a key down, and repeats it into the tests that follow, which then fail as well.
    ///
    /// Then waits until the server has read all that the user has done. It drops what it
    /// has not read yet from a client that hangs up, and a user is often gone right after
    /// a click or a key, which was then lost, more often on a busy machine.
    fn drop(&mut self) {
        // Nothing here may panic, as a test that does so already is what this is for.
        let _ = self.x.sync();
        let held = self.held.take();
        if held.is_empty() {
            return;
        }
        let keymap = self.x.query_keymap().ok().and_then(|c| c.reply().ok());
        let Some(keymap) = keymap else {
            return;
        };
        for code in held {
            // Another one may have let go of it.
            if keymap.keys[usize::from(code / 8)] & (1 << (code % 8)) != 0 {
                let release = self.x.xtest_fake_input(
                    KEY_RELEASE,
                    code,
                    x11rb::CURRENT_TIME,
                    self.root,
                    0,
                    0,
                    0,
                );
                let _ = release.map(|cookie| cookie.check());
            }
        }
    }
}

impl User {
    fn on(x: RustConnection, root: Window) -> User {
        let held = RefCell::default();
        User { x, root, held }
    }

    /// Sits down in front of a window: points at it and gives it the input
    /// focus, which no window manager does here.
    pub fn at(window: &gtk4::Window) -> User {
        let (x, screen) = x11rb::connect(None).unwrap();
        let root = x.setup().roots[screen].root;
        let user = User::on(x, root);
        let target = user.find(window);
        user.send(MOTION, 0, 1, 1);
        user.x
            .set_input_focus(InputFocus::PARENT, target, x11rb::CURRENT_TIME)
            .unwrap()
            .check()
            .unwrap();
        wait_until("the window to be active", || window.is_active());
        user
    }

    /// Takes a window off the screen and returns what puts it back, as a window
    /// manager does with one that is minimized. GTK draws nothing in between.
    pub fn minimize(window: &gtk4::Window) -> impl FnOnce() + use<> {
        let (x, screen) = x11rb::connect(None).unwrap();
        let root = x.setup().roots[screen].root;
        let user = User::on(x, root);
        let target = user.find(window);
        user.x.unmap_window(target).unwrap().check().unwrap();
        let toplevel = window.surface().and_downcast::<gdk::Toplevel>().unwrap();
        let is_minimized = move || toplevel.state().contains(gdk::ToplevelState::MINIMIZED);
        wait_until("the window to be minimized", &is_minimized);
        move || {
            user.x.map_window(target).unwrap().check().unwrap();
            wait_until("the window to be back", || !is_minimized());
        }
    }

    /// Maximizes a window as a window manager says that it has: the state is
    /// all that GTK learns of it.
    pub fn maximize(window: &gtk4::Window) {
        let (x, screen) = x11rb::connect(None).unwrap();
        let root = x.setup().roots[screen].root;
        let user = User::on(x, root);
        let target = user.find(window);
        let atom = |name: &[u8]| {
            user.x
                .intern_atom(false, name)
                .unwrap()
                .reply()
                .unwrap()
                .atom
        };
        let state = [
            atom(b"_NET_WM_STATE_MAXIMIZED_VERT"),
            atom(b"_NET_WM_STATE_MAXIMIZED_HORZ"),
        ];
        user.x
            .change_property32(
                PropMode::REPLACE,
                target,
                atom(b"_NET_WM_STATE"),
                AtomEnum::ATOM,
                &state,
            )
            .unwrap()
            .check()
            .unwrap();
        wait_until("the window to be maximized", || window.is_maximized());
    }

    /// Takes the place of a window manager that grants no window another size,
    /// and tells it so, until the value is dropped.
    pub fn refuse_sizes() -> Refusing {
        let (x, screen) = x11rb::connect(None).unwrap();
        let root = x.setup().roots[screen].root;
        let redirect =
            ChangeWindowAttributesAux::new().event_mask(EventMask::SUBSTRUCTURE_REDIRECT);
        x.change_window_attributes(root, &redirect)
            .unwrap()
            .check()
            .unwrap();
        let refused = Rc::new(Cell::new(false));
        let has_refused = Rc::clone(&refused);
        let x = Rc::new(x);
        let connection = Rc::clone(&x);
        let manage = move || {
            let x = &connection;
            while let Some(event) = x.poll_for_event().unwrap() {
                let Event::ConfigureRequest(request) = event else {
                    continue;
                };
                let geometry = x.get_geometry(request.window).unwrap().reply().unwrap();
                let answer = ConfigureNotifyEvent {
                    response_type: CONFIGURE_NOTIFY_EVENT,
                    sequence: 0,
                    event: request.window,
                    window: request.window,
                    above_sibling: x11rb::NONE,
                    x: geometry.x,
                    y: geometry.y,
                    width: geometry.width,
                    height: geometry.height,
                    border_width: 0,
                    override_redirect: false,
                };
                x.send_event(false, request.window, EventMask::STRUCTURE_NOTIFY, answer)
                    .unwrap();
                x.flush().unwrap();
                has_refused.set(true);
            }
            glib::ControlFlow::Continue
        };
        Refusing {
            x,
            root,
            manager: Some(glib::timeout_add_local(Duration::from_millis(2), manage)),
            refused,
        }
    }

    /// The X window of a GTK window, by its title.
    fn find(&self, window: &gtk4::Window) -> Window {
        let title = window.title().unwrap_or_default();
        assert!(!title.is_empty(), "the window needs a title");
        let mut found = None;
        wait_until("the X window", || {
            let tree = self.x.query_tree(self.root).unwrap().reply().unwrap();
            found = tree.children.into_iter().find(|&child| {
                let name =
                    self.x
                        .get_property(false, child, AtomEnum::WM_NAME, AtomEnum::ANY, 0, 1024);
                let name = name.unwrap().reply();
                let state = self.x.get_window_attributes(child).unwrap().reply();
                name.is_ok_and(|name| name.value == title.as_bytes())
                    && state.is_ok_and(|state| state.map_state == MapState::VIEWABLE)
            });
            found.is_some()
        });
        found.unwrap()
    }

    fn send(&self, kind: u8, detail: u8, x: i16, y: i16) {
        self.x
            .xtest_fake_input(kind, detail, x11rb::CURRENT_TIME, self.root, x, y, 0)
            .unwrap();
        self.x.flush().unwrap();
    }

    /// The key code of a symbol and whether it needs Shift. A symbol that no
    /// key has is put on an unused key.
    fn key(&self, symbol: u32) -> (u8, bool) {
        let setup = self.x.setup();
        let (first, last) = (setup.min_keycode, setup.max_keycode);
        let mapping = self.x.get_keyboard_mapping(first, last - first + 1);
        let mapping = mapping.unwrap().reply().unwrap();
        let per = usize::from(mapping.keysyms_per_keycode);
        let keys = || (first..=last).zip(mapping.keysyms.chunks(per));
        for (code, symbols) in keys() {
            if symbols[0] == symbol {
                return (code, false);
            }
            if symbols.get(1) == Some(&symbol) {
                return (code, true);
            }
        }
        let mut unused = keys().filter(|(_, symbols)| symbols.iter().all(|s| *s == 0));
        let (code, _) = unused.next_back().unwrap();
        self.x
            .change_keyboard_mapping(1, code, 1, &[symbol])
            .unwrap()
            .check()
            .unwrap();
        // Else GTK may look the key up in what it knew before.
        let display = gdk::Display::default().unwrap();
        wait_until("GTK to know the key", || {
            let keys = display.map_keycode(code.into()).unwrap_or_default();
            keys.iter().any(|(_, key)| key.into_glib() == symbol)
        });
        (code, false)
    }

    pub fn press(&self, symbol: u32) {
        let (code, shift) = self.key(symbol);
        let shift = shift.then(|| self.key(SHIFT).0);
        if let Some(shift) = shift {
            self.send(KEY_PRESS, shift, 0, 0);
        }
        self.send(KEY_PRESS, code, 0, 0);
        self.send(KEY_RELEASE, code, 0, 0);
        if let Some(shift) = shift {
            self.send(KEY_RELEASE, shift, 0, 0);
        }
    }

    /// Presses a key in a dialog for files until it has had its effect: GTK reads the
    /// folder after it has shown the dialog, and does nothing with the key before.
    ///
    /// Not again before the loop is through with all that the last one has caused. A turn
    /// comes after all input, so it would never run if there were another key each time
    /// that the loop looks, and no answer would arrive.
    #[track_caller]
    pub fn press_until(&self, dialog: &gtk4::Window, key: u32, mut is_done: impl FnMut() -> bool) {
        let seen = key_presses(dialog);
        let mut pressed = 0;
        wait_until("an answer", || {
            if is_done() {
                return true;
            }
            let is_through = || !glib::MainContext::default().pending();
            if dialog.is_mapped() && seen.get() >= pressed && is_through() {
                self.press(key);
                pressed += 1;
            }
            false
        });
    }

    /// Does something while a key is held.
    pub fn while_held<T>(&self, symbol: u32, during: impl FnOnce() -> T) -> T {
        self.hold(symbol);
        let result = during();
        self.release(symbol);
        result
    }

    pub fn shift_press(&self, symbol: u32) {
        self.while_held(SHIFT, || self.press(symbol));
    }

    /// Presses a key while others are held, such as Ctrl and Shift: the key that types
    /// `symbol` without them, whatever it types with them.
    pub fn chord(&self, held: &[u32], symbol: u32) {
        held.iter().for_each(|key| self.hold(*key));
        self.hold(symbol);
        self.release(symbol);
        held.iter().rev().for_each(|key| self.release(*key));
    }

    /// Types ASCII text.
    pub fn type_text(&self, text: &str) {
        for character in text.chars() {
            self.press(u32::from(character));
        }
    }

    /// Moves the pointer to the middle of a widget.
    pub fn point(&self, window: &gtk4::Window, widget: &impl IsA<gtk4::Widget>) {
        let bounds = widget.compute_bounds(window).unwrap();
        let middle = (bounds.width() / 2.0, bounds.height() / 2.0);
        self.point_at(window, widget, middle);
    }

    /// Moves the pointer to a place in a widget, from its top left corner.
    pub fn point_at(
        &self,
        window: &gtk4::Window,
        widget: &impl IsA<gtk4::Widget>,
        (x, y): (f32, f32),
    ) {
        let bounds = widget.compute_bounds(window).unwrap();
        let (dx, dy) = window.surface_transform();
        let [left, top] = self.origin(window);
        let x = f64::from(bounds.x() + x) + dx;
        let y = f64::from(bounds.y() + y) + dy;
        self.send(MOTION, 0, x as i16 + left, y as i16 + top);
    }

    /// Moves the pointer by a pixel and back, so that what has come under it
    /// hears of it.
    pub fn nudge(&self) {
        // With the detail 1, a motion is relative.
        self.send(MOTION, 1, 1, 0);
        self.send(MOTION, 1, -1, 0);
    }

    /// Clicks where the pointer is, as the second click of a double click.
    pub fn click_again(&self) {
        self.send(BUTTON_PRESS, 1, 0, 0);
        self.send(BUTTON_RELEASE, 1, 0, 0);
    }

    /// Clicks in the middle of a widget.
    pub fn click(&self, window: &gtk4::Window, widget: &impl IsA<gtk4::Widget>) {
        self.point(window, widget);
        self.click_again();
    }

    /// Clicks with the right button in the middle of a widget.
    pub fn right_click(&self, window: &gtk4::Window, widget: &impl IsA<gtk4::Widget>) {
        self.point(window, widget);
        self.right_click_here();
    }

    /// The same at a place in the widget, from its top left corner.
    pub fn right_click_at(
        &self,
        window: &gtk4::Window,
        widget: &impl IsA<gtk4::Widget>,
        place: (f32, f32),
    ) {
        self.point_at(window, widget, place);
        self.right_click_here();
    }

    fn right_click_here(&self) {
        self.send(BUTTON_PRESS, 3, 0, 0);
        self.send(BUTTON_RELEASE, 3, 0, 0);
    }

    /// Where on the screen a window is.
    fn origin(&self, window: &gtk4::Window) -> [i16; 2] {
        let target = self.find(window);
        let geometry = self.x.get_geometry(target).unwrap().reply().unwrap();
        [geometry.x, geometry.y]
    }

    /// Moves a window beside the others, which no window manager does here.
    pub fn move_to(&self, window: &gtk4::Window, x: i32, y: i32) {
        let target = self.find(window);
        let place = ConfigureWindowAux::new().x(x).y(y);
        let moved = self.x.configure_window(target, &place).unwrap();
        moved.check().unwrap();
    }

    /// Puts a window above all others, which gets the pointer then.
    pub fn raise(&self, window: &gtk4::Window) {
        let above = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
        let raised = self.x.configure_window(self.find(window), &above).unwrap();
        raised.check().unwrap();
    }

    /// Whether the first window lies above the second on the screen.
    pub fn is_above(&self, upper: &gtk4::Window, lower: &gtk4::Window) -> bool {
        let (upper, lower) = (self.find(upper), self.find(lower));
        let tree = self.x.query_tree(self.root).unwrap().reply().unwrap();
        // From the bottom to the top.
        let place = |window| tree.children.iter().position(|child| *child == window);
        place(upper) > place(lower)
    }

    /// Takes the keyboard to another program, as one does that a key starts.
    /// [`User::at`] brings it back.
    pub fn go_elsewhere(&self) {
        self.open_another([0, 0, 10, 10]);
    }

    /// Covers a window with one of another program, which has the keyboard then.
    /// [`User::heard_elsewhere`] tells what it gets.
    pub fn cover(&self, window: &gtk4::Window) {
        let geometry = self.x.get_geometry(self.find(window)).unwrap();
        let geometry = geometry.reply().unwrap();
        let [width, height] = [geometry.width, geometry.height].map(|size| size as i16);
        self.open_another([geometry.x, geometry.y, width, height]);
        wait_until("the other program to be active", || !window.is_active());
        self.heard_elsewhere();
    }

    /// How many events of the pointer and the keyboard the windows of the other program have
    /// got since this was asked last.
    pub fn heard_elsewhere(&self) -> usize {
        // The server has sent them all when it answers.
        self.x.sync().unwrap();
        let mut heard = 0;
        while let Some(event) = self.x.poll_for_event().unwrap() {
            heard += usize::from(matches!(
                event,
                Event::KeyPress(_)
                    | Event::KeyRelease(_)
                    | Event::ButtonPress(_)
                    | Event::ButtonRelease(_)
                    | Event::MotionNotify(_)
                    | Event::EnterNotify(_)
                    | Event::LeaveNotify(_)
                    | Event::FocusOut(_)
            ));
        }
        heard
    }

    /// A window of another program above all others, at this place and of this size.
    fn open_another(&self, [x, y, width, height]: [i16; 4]) {
        let other = self.x.generate_id().unwrap();
        let hears = EventMask::KEY_PRESS
            | EventMask::KEY_RELEASE
            | EventMask::BUTTON_PRESS
            | EventMask::BUTTON_RELEASE
            | EventMask::POINTER_MOTION
            | EventMask::ENTER_WINDOW
            | EventMask::LEAVE_WINDOW
            | EventMask::FOCUS_CHANGE;
        let attributes = CreateWindowAux::new()
            .override_redirect(1)
            .event_mask(hears);
        self.x
            .create_window(
                x11rb::COPY_DEPTH_FROM_PARENT,
                other,
                self.root,
                x,
                y,
                width as u16,
                height as u16,
                0,
                WindowClass::INPUT_OUTPUT,
                x11rb::COPY_FROM_PARENT,
                &attributes,
            )
            .unwrap();
        self.x.map_window(other).unwrap();
        self.x
            .set_input_focus(InputFocus::PARENT, other, x11rb::CURRENT_TIME)
            .unwrap()
            .check()
            .unwrap();
    }

    /// Gives a key that has nothing on it these symbols, two for each layout, and takes them
    /// away again when `during` is over.
    pub fn with_key(&self, symbols: [u32; 4], during: impl FnOnce()) {
        let setup = self.x.setup();
        let (first, last) = (setup.min_keycode, setup.max_keycode);
        let mapping = self.x.get_keyboard_mapping(first, last - first + 1);
        let mapping = mapping.unwrap().reply().unwrap();
        let per = usize::from(mapping.keysyms_per_keycode);
        let mut keys = (first..=last).zip(mapping.keysyms.chunks(per));
        let unused = keys.rfind(|(_, symbols)| symbols.iter().all(|s| *s == 0));
        let code = unused.unwrap().0;
        let set = |symbols: [u32; 4]| {
            let changed = self.x.change_keyboard_mapping(1, code, 4, &symbols);
            changed.unwrap().check().unwrap();
            let display = gdk::Display::default().unwrap();
            wait_until("GTK to know the key", || {
                let keys = display.map_keycode(code.into()).unwrap_or_default();
                let has = |symbol| keys.iter().any(|(_, key)| key.into_glib() == symbol);
                match symbols[0] {
                    0 => keys.iter().all(|(_, key)| key.into_glib() == 0),
                    _ => has(symbols[0]) && has(symbols[2]),
                }
            });
        };
        set(symbols);
        during();
        set([0; 4]);
    }

    /// Presses a key and does not let go. Again, it repeats.
    pub fn hold(&self, symbol: u32) {
        let code = self.key(symbol).0;
        self.held.borrow_mut().push(code);
        self.send(KEY_PRESS, code, 0, 0);
    }

    pub fn release(&self, symbol: u32) {
        let code = self.key(symbol).0;
        let is_down = || {
            let keys = self.x.query_keymap().unwrap().reply().unwrap().keys;
            keys[usize::from(code / 8)] & (1 << (code % 8)) != 0
        };
        self.send(KEY_RELEASE, code, 0, 0);
        // One that was pressed again while it was down may stay so, also for the tests of
        // the next program, for which it then never goes down.
        let deadline = Instant::now() + Duration::from_secs(10);
        while is_down() {
            assert!(Instant::now() < deadline, "the key stays down");
            self.send(KEY_RELEASE, code, 0, 0);
        }
        self.held.borrow_mut().retain(|held| *held != code);
    }

    /// Presses the left button, or lets go of it, where the pointer is.
    pub fn button(&self, is_down: bool) {
        let event = if is_down {
            BUTTON_PRESS
        } else {
            BUTTON_RELEASE
        };
        self.send(event, 1, 0, 0);
    }

    /// Where the pointer is on the screen, and which buttons and modifiers are down.
    pub fn pointer(&self) -> (i16, i16, u16) {
        let pointer = self.x.query_pointer(self.root).unwrap().reply().unwrap();
        (pointer.root_x, pointer.root_y, pointer.mask.into())
    }

    /// Turns the wheel down by one step, where the pointer is.
    pub fn turn_wheel(&self) {
        self.send(BUTTON_PRESS, 5, 0, 0);
        self.send(BUTTON_RELEASE, 5, 0, 0);
    }

    /// Presses the button at one place of a widget, moves through the others
    /// and lets go. A place is how far across the widget it is, from 0 to 1,
    /// in the middle of its height.
    pub fn drag(
        &self,
        window: &gtk4::Window,
        widget: &impl IsA<gtk4::Widget>,
        places: &[f32],
        // GTK keeps only the last of the moves that wait.
        mut wait: impl FnMut(usize),
    ) {
        let bounds = widget.compute_bounds(window).unwrap();
        let (dx, dy) = window.surface_transform();
        let y = (f64::from(bounds.y() + bounds.height() / 2.0) + dy) as i16;
        for (index, place) in places.iter().enumerate() {
            let x = (f64::from(bounds.x() + bounds.width() * place) + dx) as i16;
            self.send(MOTION, 0, x, y);
            if index == 0 {
                self.send(BUTTON_PRESS, 1, 0, 0);
            }
            wait(index);
        }
        self.send(BUTTON_RELEASE, 1, 0, 0);
    }

    /// What a window manager sends for the close button of a window.
    pub fn close(&self, window: &gtk4::Window) {
        let target = self.find(window);
        let atom = |name: &[u8]| {
            self.x
                .intern_atom(false, name)
                .unwrap()
                .reply()
                .unwrap()
                .atom
        };
        let message = ClientMessageEvent::new(
            32,
            target,
            atom(b"WM_PROTOCOLS"),
            [atom(b"WM_DELETE_WINDOW"), x11rb::CURRENT_TIME, 0, 0, 0],
        );
        self.x
            .send_event(false, target, EventMask::NO_EVENT, message)
            .unwrap();
        self.x.flush().unwrap();
    }
}

/// The tests often have a user do one thing, who is gone right after it.
#[test]
fn what_a_user_does_arrives_also_when_they_are_gone_at_once() {
    crate::support::gtk_test(|| {
        let window = gtk4::Window::builder().title("keys").build();
        window.present();
        wait_until("the window", || window.is_mapped());
        let seen = key_presses(&window);
        for pressed in 1..=200 {
            User::at(&window).press(SPACE);
            wait_until("the key", || seen.get() == pressed);
        }
        window.destroy();
    });
}
