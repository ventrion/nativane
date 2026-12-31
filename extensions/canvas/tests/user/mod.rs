//! A user with a mouse and a keyboard at a program that runs in a process of its own, with
//! the extension XTEST of the X server, which knows no difference to a real one.
// Each test takes what it needs.
#![allow(dead_code)]

use nativane::gtk::gtk4::glib::variant::ToVariant as _;
use x11rb::connection::Connection as _;
use x11rb::protocol::xproto::{
    AtomEnum, BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, ConfigureWindowAux, ConnectionExt as _,
    ImageFormat, InputFocus, KEY_PRESS_EVENT, KEY_RELEASE_EVENT, MOTION_NOTIFY_EVENT, StackMode,
    Window,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

pub mod reader;

/// What a screen reader gets of a part.
#[derive(Clone, Debug, PartialEq)]
pub struct Heard {
    pub name: String,
    pub role: String,
    pub is_chosen: bool,
    pub is_enabled: bool,
    pub size: [i32; 2],
}

#[derive(Clone, Copy, PartialEq)]
pub enum Key {
    Left,
    Up,
    Right,
    Down,
    Home,
    End,
    Space,
    Enter,
    Tab,
    ShiftTab,
}

pub struct User {
    x: RustConnection,
    root: Window,
    window: Window,
}

impl User {
    /// At the window of this process, which gets the keys from now on.
    pub fn at(process: u32) -> User {
        let (x, screen) = x11rb::connect(None).unwrap();
        let root = x.setup().roots[screen].root;
        let mut user = User {
            x,
            root,
            window: root,
        };
        // Without a window manager, windows are children of the root.
        let windows = user.x.query_tree(root).unwrap().reply().unwrap().children;
        let own = windows
            .into_iter()
            .filter(|window| user.property(*window, "_NET_WM_PID") == [process]);
        // The others are of no size and are not seen.
        let size = |window: &Window| {
            let area = user.x.get_geometry(*window).unwrap().reply();
            area.map_or(0, |area| u32::from(area.width) * u32::from(area.height))
        };
        user.window = own.max_by_key(size).unwrap();
        user
    }

    fn property(&self, window: Window, name: &str) -> Vec<u32> {
        let atom = self.x.intern_atom(false, name.as_bytes()).unwrap();
        let atom = atom.reply().unwrap().atom;
        let asked = self
            .x
            .get_property(false, window, atom, AtomEnum::CARDINAL, 0, 4);
        // The window may be gone.
        let answer = asked.unwrap().reply().ok();
        let values = answer.and_then(|answer| Some(answer.value32()?.collect()));
        values.unwrap_or_default()
    }

    /// Does something at the window, between which nobody else comes with another one.
    fn act(&self, act: impl FnOnce(&dyn Fn(u8, u8, [i16; 2]))) {
        let x = &self.x;
        x.grab_server().unwrap();
        let above = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
        x.configure_window(self.window, &above).unwrap();
        x.set_input_focus(InputFocus::PARENT, self.window, x11rb::CURRENT_TIME)
            .unwrap();
        act(&|kind, detail, at| {
            x.xtest_fake_input(kind, detail, 0, self.root, at[0], at[1], 0)
                .unwrap();
        });
        x.ungrab_server().unwrap();
        // The server has done it once this is answered.
        x.get_input_focus().unwrap().reply().unwrap();
    }

    /// At a place in the content of the window, which is so high.
    pub fn click(&self, at: [f64; 2], height: f64) {
        let at = self.on_screen(at, height);
        self.act(|send| {
            send(MOTION_NOTIFY_EVENT, 0, at);
            send(BUTTON_PRESS_EVENT, 1, [0, 0]);
            send(BUTTON_RELEASE_EVENT, 1, [0, 0]);
        });
    }

    /// Presses the button of the mouse there, and holds it.
    pub fn hold(&self, at: [f64; 2], height: f64) {
        let at = self.on_screen(at, height);
        self.act(|send| {
            send(MOTION_NOTIFY_EVENT, 0, at);
            send(BUTTON_PRESS_EVENT, 1, [0, 0]);
        });
    }

    /// Lets the button go there.
    pub fn let_go(&self, at: [f64; 2], height: f64) {
        let at = self.on_screen(at, height);
        self.act(|send| {
            send(MOTION_NOTIFY_EVENT, 0, at);
            send(BUTTON_RELEASE_EVENT, 1, [0, 0]);
        });
    }

    /// Where on the screen a place in the content of the window is, which is so high.
    fn on_screen(&self, [x, y]: [f64; 2], height: f64) -> [i16; 2] {
        let area = self.x.get_geometry(self.window).unwrap().reply().unwrap();
        // Around a window is its shadow, if the screen can show one, and above the content
        // is the title bar.
        let shadow = self.property(self.window, "_GTK_FRAME_EXTENTS");
        let [left, bottom] = [0, 3].map(|side| shadow.get(side).copied().unwrap_or(0));
        let top = f64::from(area.height) - f64::from(bottom) - height;
        [
            f64::from(area.x) + f64::from(left) + x,
            f64::from(area.y) + top + y,
        ]
        .map(|at| at as i16)
    }

    /// What the screen shows of the window: its width, and each pixel as blue, green, red
    /// and one more.
    pub fn sees(&self) -> (usize, Vec<u8>) {
        let area = self.x.get_geometry(self.window).unwrap().reply().unwrap();
        let (width, height) = (area.width, area.height);
        let image = self
            .x
            .get_image(ImageFormat::Z_PIXMAP, self.window, 0, 0, width, height, !0);
        (width.into(), image.unwrap().reply().unwrap().data)
    }

    pub fn press(&self, key: Key) {
        let symbol = match key {
            Key::Left => 0xff51,
            Key::Up => 0xff52,
            Key::Right => 0xff53,
            Key::Down => 0xff54,
            Key::Home => 0xff50,
            Key::End => 0xff57,
            Key::Space => 0x20,
            Key::Enter => 0xff0d,
            Key::Tab | Key::ShiftTab => 0xff09,
        };
        let setup = self.x.setup();
        let count = setup.max_keycode - setup.min_keycode + 1;
        let keys = self.x.get_keyboard_mapping(setup.min_keycode, count);
        let keys = keys.unwrap().reply().unwrap();
        let code = |symbol: u32| {
            let mut each = keys.keysyms.chunks(keys.keysyms_per_keycode.into());
            setup.min_keycode + each.position(|symbols| symbols[0] == symbol).unwrap() as u8
        };
        let shift = (key == Key::ShiftTab).then(|| code(0xffe1));
        self.act(|send| {
            shift
                .iter()
                .for_each(|&shift| send(KEY_PRESS_EVENT, shift, [0, 0]));
            send(KEY_PRESS_EVENT, code(symbol), [0, 0]);
            send(KEY_RELEASE_EVENT, code(symbol), [0, 0]);
            shift
                .iter()
                .for_each(|&shift| send(KEY_RELEASE_EVENT, shift, [0, 0]));
        });
    }
}

/// Two names for one thing on the bus.
fn pair(interface: &str, name: &str) -> nativane::gtk::gtk4::glib::Variant {
    (interface, name).to_variant()
}
