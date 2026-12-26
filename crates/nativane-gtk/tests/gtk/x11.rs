//! A user at the keyboard and the pointer: real X events through XTEST.

use gtk4::gdk;
use gtk4::prelude::*;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, InputFocus, MapState, Window,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

use crate::support::wait_until;

pub const TAB: u32 = 0xff09;
pub const RETURN: u32 = 0xff0d;
pub const BACKSPACE: u32 = 0xff08;
pub const LEFT: u32 = 0xff51;
pub const DEAD_ACUTE: u32 = 0xfe51;
const SHIFT: u32 = 0xffe1;

const KEY_PRESS: u8 = 2;
const KEY_RELEASE: u8 = 3;
const BUTTON_PRESS: u8 = 4;
const BUTTON_RELEASE: u8 = 5;
const MOTION: u8 = 6;

pub struct User {
    x: RustConnection,
    root: Window,
}

impl User {
    /// Sits down in front of a window: points at it and gives it the input
    /// focus, which no window manager does here.
    pub fn at(window: &gtk4::Window) -> User {
        let (x, screen) = x11rb::connect(None).unwrap();
        let root = x.setup().roots[screen].root;
        let user = User { x, root };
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
        let user = User { x, root };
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

    pub fn shift_press(&self, symbol: u32) {
        let shift = self.key(SHIFT).0;
        self.send(KEY_PRESS, shift, 0, 0);
        self.press(symbol);
        self.send(KEY_RELEASE, shift, 0, 0);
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
        let (dx, dy) = window.surface_transform();
        let x = f64::from(bounds.x() + bounds.width() / 2.0) + dx;
        let y = f64::from(bounds.y() + bounds.height() / 2.0) + dy;
        self.send(MOTION, 0, x as i16, y as i16);
    }

    /// Clicks in the middle of a widget.
    pub fn click(&self, window: &gtk4::Window, widget: &impl IsA<gtk4::Widget>) {
        self.point(window, widget);
        self.send(BUTTON_PRESS, 1, 0, 0);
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
