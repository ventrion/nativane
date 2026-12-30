//! A user with a mouse and a keyboard at a program that runs in a process of its own, for
//! what a NativeHost has in it, which the inspection does not operate. On macOS there is
//! none, as a process may do this to another one only with a permission of the user.

/// What the user does at the node.
#[derive(Clone, Copy, Debug)]
#[allow(dead_code)] // On a platform without a user.
pub enum Does {
    /// A click, so far from the left end of the node, in logical pixels, and in the middle
    /// of its height.
    Click(f64),
    /// A digit on the keyboard, for the widget with the focus.
    Digit(u8),
    /// The arrow to the right.
    Right,
    /// With the button of the mouse held, from the middle of the node so far to the right.
    Drag(f64),
}

/// A node, as the inspection tells of it.
#[derive(Clone, Copy, Debug)]
#[allow(dead_code)]
pub struct Place {
    /// The process of the program.
    pub process: u32,
    /// The frame of the node in the window: x, y, width and height.
    pub node: [f64; 4],
    /// The height of the content of the window.
    pub height: f64,
}

/// What a screen reader gets of a control.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heard {
    /// Whether its role is that of a slider.
    pub is_slider: bool,
    /// The value that it has as a number.
    pub value: f64,
    /// Whether it can be changed.
    pub is_enabled: bool,
}

#[cfg(all(target_os = "linux", feature = "gtk"))]
#[path = "gtk.rs"]
mod reader;
#[cfg(all(windows, feature = "win32"))]
#[path = "win32.rs"]
mod reader;
/// On macOS as well a process hears another one only with a permission of the user.
#[cfg(not(any(
    all(target_os = "linux", feature = "gtk"),
    all(windows, feature = "win32")
)))]
mod reader {
    pub const LISTENS: [(&str, &str); 0] = [];

    pub fn hears(_: u32, _: &str) -> Option<super::Heard> {
        None
    }

    pub fn says(_: u32, _: &str, _: f64) -> bool {
        false
    }
}
pub use reader::{LISTENS, hears, says};

/// Does it if there is a user here, and says whether there is. The program may lose what
/// was done to another window that comes up at that moment, so repeat it until it has an
/// effect.
#[cfg(not(any(
    all(target_os = "linux", feature = "gtk"),
    all(windows, feature = "win32")
)))]
pub fn acts(_: Place, _: Does) -> bool {
    false
}

/// With the extension XTEST of the X server, which knows no difference to a real user.
#[cfg(all(target_os = "linux", feature = "gtk"))]
pub fn acts(place: Place, does: Does) -> bool {
    use x11rb::connection::Connection as _;
    use x11rb::protocol::xproto::{
        AtomEnum, BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, ConfigureWindowAux, ConnectionExt as _,
        InputFocus, KEY_PRESS_EVENT, KEY_RELEASE_EVENT, MOTION_NOTIFY_EVENT, StackMode,
    };
    use x11rb::protocol::xtest::ConnectionExt as _;

    let (x, screen) = x11rb::connect(None).unwrap();
    let root = x.setup().roots[screen].root;
    let property = |window, name: &str| -> Vec<u32> {
        let atom = x.intern_atom(false, name.as_bytes()).unwrap();
        let atom = atom.reply().unwrap().atom;
        let asked = x.get_property(false, window, atom, AtomEnum::CARDINAL, 0, 4);
        // The window may be gone.
        let answer = asked.unwrap().reply().ok();
        let values = answer.and_then(|answer| Some(answer.value32()?.collect()));
        values.unwrap_or_default()
    };
    // Without a window manager, windows are children of the root.
    let windows = x.query_tree(root).unwrap().reply().unwrap().children;
    let own = windows.into_iter().filter_map(|window| {
        let area = x.get_geometry(window).unwrap().reply().ok()?;
        (property(window, "_NET_WM_PID") == [place.process]).then_some((window, area))
    });
    // The others are of no size and are not seen.
    let window = own.max_by_key(|(_, area)| u32::from(area.width) * u32::from(area.height));
    let Some((window, area)) = window else {
        panic!("the program has no window");
    };
    // Around a window is its shadow, if the screen can show one.
    let shadow = property(window, "_GTK_FRAME_EXTENTS");
    let [left, bottom] = [0, 3].map(|side| shadow.get(side).copied().unwrap_or(0));

    // Nobody else comes between.
    x.grab_server().unwrap();
    let above = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
    x.configure_window(window, &above).unwrap();
    x.set_input_focus(InputFocus::PARENT, window, x11rb::CURRENT_TIME)
        .unwrap();
    let send = |kind, detail, at: [i16; 2]| {
        x.xtest_fake_input(kind, detail, 0, root, at[0], at[1], 0)
            .unwrap();
    };
    let press = |symbol: u32| {
        let setup = x.setup();
        let count = setup.max_keycode - setup.min_keycode + 1;
        let keys = x.get_keyboard_mapping(setup.min_keycode, count).unwrap();
        let keys = keys.reply().unwrap();
        let mut each = keys.keysyms.chunks(keys.keysyms_per_keycode.into());
        let key = each.position(|symbols| symbols[0] == symbol).unwrap() as u8;
        send(KEY_PRESS_EVENT, setup.min_keycode + key, [0, 0]);
        send(KEY_RELEASE_EVENT, setup.min_keycode + key, [0, 0]);
    };
    match does {
        Does::Click(from_left) => {
            let [node_x, node_y, _, node_height] = place.node;
            // Above the content is the title bar.
            let top = f64::from(area.height) - f64::from(bottom) - place.height;
            let at = [
                f64::from(area.x) + f64::from(left) + node_x + from_left,
                f64::from(area.y) + top + node_y + node_height / 2.0,
            ];
            send(MOTION_NOTIFY_EVENT, 0, at.map(|at| at as i16));
            send(BUTTON_PRESS_EVENT, 1, [0, 0]);
            send(BUTTON_RELEASE_EVENT, 1, [0, 0]);
        }
        Does::Drag(to_right) => {
            let [node_x, node_y, node_width, node_height] = place.node;
            let top = f64::from(area.height) - f64::from(bottom) - place.height;
            let at = |moved: f64| {
                let x = f64::from(area.x) + f64::from(left) + node_x + node_width / 2.0 + moved;
                let y = f64::from(area.y) + top + node_y + node_height / 2.0;
                [x as i16, y as i16]
            };
            send(MOTION_NOTIFY_EVENT, 0, at(0.0));
            send(BUTTON_PRESS_EVENT, 1, [0, 0]);
            for step in 1..=4 {
                send(MOTION_NOTIFY_EVENT, 0, at(to_right * f64::from(step) / 4.0));
            }
            send(BUTTON_RELEASE_EVENT, 1, [0, 0]);
        }
        Does::Digit(digit) => press(u32::from(b'0' + digit)),
        Does::Right => press(0xff53),
    }
    x.ungrab_server().unwrap();
    // The server has done it once this is answered.
    x.get_input_focus().unwrap().reply().unwrap();
    true
}

/// The control of the program: a trackbar, or the crystal of the guide on 3D.
#[cfg(all(windows, feature = "win32"))]
#[allow(unsafe_code)]
fn control(process: u32) -> nativane::win32::windows::Win32::Foundation::HWND {
    use nativane::win32::windows::Win32::Foundation::{HWND, LPARAM};
    use nativane::win32::windows::Win32::UI::WindowsAndMessaging::{
        EnumChildWindows, GetClassNameW, GetWindowThreadProcessId,
    };
    use nativane::win32::windows::core::BOOL;

    unsafe extern "system" fn look(window: HWND, found: LPARAM) -> BOOL {
        // SAFETY: `control` gives the place, which lives until the search has ended.
        let found = unsafe { &mut *(found.0 as *mut (u32, HWND, &str)) };
        let (mut process, mut name) = (0, [0; 64]);
        // SAFETY: takes a window and places that live until each call returns.
        let length = unsafe {
            GetWindowThreadProcessId(window, Some(&mut process));
            GetClassNameW(window, &mut name)
        };
        let is_own = String::from_utf16_lossy(&name[..length as usize]) == found.2;
        if process == found.0 && is_own {
            found.1 = window;
        } else if process == found.0 {
            // At first it is told of the windows of the desktop only.
            let place = LPARAM(&raw mut *found as isize);
            // SAFETY: the same place, which nobody else uses meanwhile.
            let _ = unsafe { EnumChildWindows(Some(window), Some(look), place) };
        }
        BOOL::from(found.1.is_invalid())
    }

    // A Slider is a trackbar as well, so the crystal comes first.
    for class in ["OwnSolid", "msctls_trackbar32"] {
        let mut found = (process, HWND::default(), class);
        // SAFETY: the place lives until the search has ended.
        let _ = unsafe { EnumChildWindows(None, Some(look), LPARAM(&raw mut found as isize)) };
        if !found.1.is_invalid() {
            return found.1;
        }
    }
    panic!("the program has no such control");
}

/// With the messages that Windows sends to the control for a key or a click.
#[cfg(all(windows, feature = "win32"))]
#[allow(unsafe_code)]
pub fn acts(place: Place, does: Does) -> bool {
    use nativane::win32::windows::Win32::Foundation::{LPARAM, WPARAM};
    use nativane::win32::windows::Win32::UI::HiDpi::GetDpiForWindow;
    use nativane::win32::windows::Win32::UI::WindowsAndMessaging::{
        SendMessageW, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    };

    let control = control(place.process);
    // SAFETY: the messages have numbers.
    unsafe {
        let send = |message, wparam, lparam| {
            SendMessageW(control, message, Some(WPARAM(wparam)), Some(LPARAM(lparam)));
        };
        let scale = f64::from(GetDpiForWindow(control)) / 96.0;
        let at = |place: f64| (place * scale) as isize;
        match does {
            Does::Click(from_left) => {
                let place = at(from_left) | at(place.node[3] / 2.0) << 16;
                send(WM_LBUTTONDOWN, 1, place);
            }
            Does::Digit(digit) => send(WM_KEYDOWN, usize::from(b'0' + digit), 0),
            Does::Right => send(WM_KEYDOWN, 0x27, 0),
            Does::Drag(to_right) => {
                let [_, _, width, height] = place.node;
                let place = |moved: f64| at(width / 2.0 + moved) | at(height / 2.0) << 16;
                send(WM_LBUTTONDOWN, 1, place(0.0));
                send(WM_MOUSEMOVE, 1, place(to_right));
                send(WM_LBUTTONUP, 0, place(to_right));
            }
        }
    }
    true
}

/// How long the processors have worked for a program since it has started.
#[cfg(target_os = "linux")]
pub fn processor_time(process: u32) -> std::time::Duration {
    let counts = std::fs::read_to_string(format!("/proc/{process}/stat")).unwrap();
    // The second field is the name, which may have spaces.
    let (_, counts) = counts.rsplit_once(") ").unwrap();
    let counts: Vec<&str> = counts.split(' ').collect();
    // For the program and for the system, in hundredths of a second.
    let [own, system] = [11, 12].map(|at| counts[at].parse::<u64>().unwrap());
    std::time::Duration::from_millis(10 * (own + system))
}

#[cfg(windows)]
#[allow(unsafe_code)]
pub fn processor_time(process: u32) -> std::time::Duration {
    use nativane::win32::windows::Win32::Foundation::{CloseHandle, FILETIME};
    use nativane::win32::windows::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    let [mut start, mut end, mut system, mut own] = [FILETIME::default(); 4];
    // SAFETY: the places live until the call returns, and the handle until it is closed.
    unsafe {
        let program = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).unwrap();
        GetProcessTimes(program, &mut start, &mut end, &mut system, &mut own).unwrap();
        CloseHandle(program).unwrap();
    }
    let parts = [system, own]
        .map(|time| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime));
    std::time::Duration::from_nanos(100 * (parts[0] + parts[1]))
}

#[cfg(not(any(target_os = "linux", windows)))]
pub fn processor_time(process: u32) -> std::time::Duration {
    let mut command = std::process::Command::new("ps");
    let answer = command.args(["-o", "cputime=", "-p", &process.to_string()]);
    // Such as 0:01.23.
    let answer = String::from_utf8(answer.output().unwrap().stdout).unwrap();
    let parts = answer
        .trim()
        .split(':')
        .map(|part| part.parse::<f64>().unwrap());
    std::time::Duration::from_secs_f64(parts.fold(0.0, |sum, part| 60.0 * sum + part))
}
