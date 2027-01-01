//! The way into GDK: what the compositor and the X server do when the user moves the pointer
//! or presses a key, done for this process alone. ADR 0039.
//!
//! GTK 4 has no function for it, so this goes in one step earlier, by public functions of the
//! libraries below GDK:
//!
//! - **Wayland:** GDK has given libwayland a list of functions for its pointer and one for its
//!   keyboard. They are called here as libwayland calls them. Their order and arguments are
//!   those of `wl_pointer` and `wl_keyboard` in the Wayland protocol, which only ever adds to
//!   them; what is from a later version than 1 is called only if the object has that version.
//! - **X11:** `XPutBackEvent` of Xlib puts an event of XInput 2 back into the queue of this
//!   connection, from which GDK takes its events. It copies what belongs to it (libX11 1.3).
//!
//! No request goes to the compositor or to the X server that moves or grabs anything.
//!
//! The functions are looked up in the libraries that GTK has loaded, as not every GTK has both.
//! One that is missing means that there is no input, and never a wrong call.
#![allow(unsafe_code)]

use std::ffi::{CStr, c_char, c_double, c_int, c_long, c_uchar, c_uint, c_ulong, c_ushort, c_void};
use std::ptr;

use glib::translate::ToGlibPtr as _;
use gtk4::prelude::*;
use gtk4::{gdk, glib};

type Pointer = *mut c_void;

/// A library that GTK has loaded into this process already.
struct Library(Pointer);

impl Library {
    fn loaded(name: &CStr) -> Option<Library> {
        // SAFETY: `name` ends with NUL. With `RTLD_NOLOAD` nothing is loaded and no code of a
        // library runs: it is found or not.
        let handle = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_NOLOAD | libc::RTLD_LAZY) };
        // Never closed, as its functions are kept for good.
        (!handle.is_null()).then_some(Library(handle))
    }

    /// A function of the library.
    ///
    /// # Safety
    ///
    /// `F` is the type of a pointer to this function as the header of the library declares it.
    unsafe fn function<F: Copy>(&self, name: &CStr) -> Option<F> {
        const { assert!(size_of::<F>() == size_of::<Pointer>()) };
        // SAFETY: the handle is one of `dlopen` that was not closed, and `name` ends with NUL.
        let found = unsafe { libc::dlsym(self.0, name.as_ptr()) };
        // SAFETY: it is no null pointer, and the caller answers for the type.
        (!found.is_null()).then(|| unsafe { std::mem::transmute_copy(&found) })
    }
}

const GTK: &CStr = c"libgtk-4.so.1";

/// A button, as Linux and X11 number them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Button {
    Left,
    Right,
}

/// The modifiers as the first eight of every keymap have them, in X11 and in XKB.
pub(super) mod modifier {
    pub const SHIFT: u32 = 1;
    pub const LOCK: u32 = 1 << 1;
    pub const CONTROL: u32 = 1 << 2;
    pub const ALT: u32 = 1 << 3;
    pub const NUM_LOCK: u32 = 1 << 4;
    /// For the third level of a key, AltGr.
    pub const LEVEL3: u32 = 1 << 7;
}

/// A key that goes down or up, with the modifiers that are held before and after it.
#[derive(Clone, Copy, Debug)]
pub(super) struct KeyMove {
    pub code: u32,
    pub is_down: bool,
    pub before: u32,
    pub after: u32,
}

/// How the events get to GDK here.
pub(super) enum Way {
    Wayland(Wayland),
    X11(X11),
}

impl Way {
    /// `None` if this GTK does not have the functions, or for another kind of display.
    pub fn find(display: &gdk::Display) -> Option<Way> {
        match display.type_().name() {
            "GdkWaylandDisplay" => Wayland::find().map(Way::Wayland),
            "GdkX11Display" => X11::find(display).map(Way::X11),
            _ => None,
        }
    }
}

fn pointer_of(display: &gdk::Display) -> Option<gdk::Device> {
    display.default_seat()?.pointer()
}

fn keyboard_of(display: &gdk::Display) -> Option<gdk::Device> {
    display.default_seat()?.keyboard()
}

// --- Wayland

type Function = unsafe extern "C" fn();

pub(super) struct Wayland {
    listener: unsafe extern "C" fn(Pointer) -> *const Option<Function>,
    user_data: unsafe extern "C" fn(Pointer) -> Pointer,
    version: unsafe extern "C" fn(Pointer) -> u32,
    pointer: unsafe extern "C" fn(*mut gdk::ffi::GdkDevice) -> Pointer,
    keyboard: unsafe extern "C" fn(*mut gdk::ffi::GdkDevice) -> Pointer,
    surface: unsafe extern "C" fn(*mut gdk::ffi::GdkSurface) -> Pointer,
}

/// An object of Wayland with the functions that GDK has given it, and their first argument.
struct Listened {
    object: Pointer,
    functions: *const Option<Function>,
    data: Pointer,
    version: u32,
}

impl Listened {
    /// The function for the event with this number, if there is one.
    ///
    /// # Safety
    ///
    /// The protocol has an event of this number since `since`, and `F` is its type.
    unsafe fn event<F: Copy>(&self, number: usize, since: u32) -> Option<F> {
        const { assert!(size_of::<F>() == size_of::<Function>()) };
        if self.version < since {
            return None;
        }
        // SAFETY: a listener has a place for each event up to the version of its object, or
        // libwayland could not use it, and `Wayland::listened` has made sure that it is one.
        let function = unsafe { *self.functions.add(number) }?;
        // SAFETY: both are pointers to functions, and the caller answers for the type.
        Some(unsafe { std::mem::transmute_copy(&function) })
    }
}

/// `wl_fixed_t`: 24 bits and 8 for the fraction.
fn fixed(number: f64) -> i32 {
    (number * 256.0).round() as i32
}

/// The milliseconds of events, from any beginning.
fn now() -> u32 {
    (glib::monotonic_time() / 1000) as u32
}

#[repr(C)]
struct WlArray {
    size: usize,
    alloc: usize,
    data: Pointer,
}

/// The number of an input. The compositor gives these out, and 0 is none of them: what needs
/// one, it refuses.
const SERIAL: u32 = 0;

impl Wayland {
    fn find() -> Option<Wayland> {
        let wayland = Library::loaded(c"libwayland-client.so.0")?;
        let gtk = Library::loaded(GTK)?;
        // SAFETY: the types are those of wayland-client-core.h (1.0, `wl_proxy_get_version`
        // 1.10) and of gdk/wayland (4.0).
        unsafe {
            Some(Wayland {
                listener: wayland.function(c"wl_proxy_get_listener")?,
                user_data: wayland.function(c"wl_proxy_get_user_data")?,
                version: wayland.function(c"wl_proxy_get_version")?,
                pointer: gtk.function(c"gdk_wayland_device_get_wl_pointer")?,
                keyboard: gtk.function(c"gdk_wayland_device_get_wl_keyboard")?,
                surface: gtk.function(c"gdk_wayland_surface_get_wl_surface")?,
            })
        }
    }

    fn listened(&self, object: Pointer) -> Option<Listened> {
        if object.is_null() {
            return None;
        }
        // SAFETY: GDK has just given this object, which is alive, and GDK adds a listener to
        // each of its pointers and keyboards.
        unsafe {
            let functions = (self.listener)(object);
            (!functions.is_null()).then(|| Listened {
                object,
                functions,
                data: (self.user_data)(object),
                version: (self.version)(object),
            })
        }
    }

    fn pointer(&self, display: &gdk::Display) -> Option<Listened> {
        let device = pointer_of(display)?;
        // SAFETY: the device is one of a display of Wayland, by the type of the display.
        self.listened(unsafe { (self.pointer)(device.to_glib_none().0) })
    }

    fn keyboard(&self, display: &gdk::Display) -> Option<Listened> {
        let device = keyboard_of(display)?;
        // SAFETY: as with the pointer.
        self.listened(unsafe { (self.keyboard)(device.to_glib_none().0) })
    }

    pub fn has_pointer(&self, display: &gdk::Display) -> bool {
        self.pointer(display).is_some()
    }

    pub fn has_keyboard(&self, display: &gdk::Display) -> bool {
        self.keyboard(display).is_some()
    }

    /// The `wl_surface`, or null for one that is destroyed.
    fn of(&self, surface: &gdk::Surface) -> Pointer {
        if surface.is_destroyed() {
            return ptr::null_mut();
        }
        // SAFETY: a surface of a display of Wayland that is not destroyed.
        unsafe { (self.surface)(surface.to_glib_none().0) }
    }

    /// Ends a group of events of the pointer, which GDK waits for.
    fn frame(pointer: &Listened) {
        type Frame = unsafe extern "C" fn(Pointer, Pointer);
        // SAFETY: `wl_pointer.frame` is event 5, since version 5. The arguments are those that
        // libwayland would give it, as in all the following calls.
        unsafe {
            if let Some(frame) = pointer.event::<Frame>(5, 5) {
                frame(pointer.data, pointer.object);
            }
        }
    }

    pub fn enter(&self, surface: &gdk::Surface, x: f64, y: f64) {
        type Enter = unsafe extern "C" fn(Pointer, Pointer, u32, Pointer, i32, i32);
        let target = self.of(surface);
        let Some(pointer) = self
            .pointer(&surface.display())
            .filter(|_| !target.is_null())
        else {
            return;
        };
        // SAFETY: `wl_pointer.enter` is event 0, and the surface is alive.
        unsafe {
            if let Some(enter) = pointer.event::<Enter>(0, 1) {
                enter(
                    pointer.data,
                    pointer.object,
                    SERIAL,
                    target,
                    fixed(x),
                    fixed(y),
                );
            }
        }
        Self::frame(&pointer);
    }

    /// The pointer leaves the surface that it is in. GDK knows which one that is, and does
    /// nothing if there is none.
    pub fn leave(&self, surface: &gdk::Surface) {
        type Leave = unsafe extern "C" fn(Pointer, Pointer, u32, Pointer);
        let Some(pointer) = self.pointer(&surface.display()) else {
            return;
        };
        // SAFETY: `wl_pointer.leave` is event 1. The surface may be null, which libwayland
        // gives for one that was destroyed.
        unsafe {
            if let Some(leave) = pointer.event::<Leave>(1, 1) {
                leave(pointer.data, pointer.object, SERIAL, self.of(surface));
            }
        }
        Self::frame(&pointer);
    }

    /// Returns the time of the event, as all of these do.
    pub fn motion(&self, display: &gdk::Display, x: f64, y: f64) -> Option<u32> {
        type Motion = unsafe extern "C" fn(Pointer, Pointer, u32, i32, i32);
        let pointer = self.pointer(display)?;
        let time = now();
        // SAFETY: `wl_pointer.motion` is event 2.
        unsafe {
            let motion = pointer.event::<Motion>(2, 1)?;
            motion(pointer.data, pointer.object, time, fixed(x), fixed(y));
        }
        Self::frame(&pointer);
        Some(time)
    }

    pub fn button(&self, display: &gdk::Display, button: Button, is_down: bool) -> Option<u32> {
        type Press = unsafe extern "C" fn(Pointer, Pointer, u32, u32, u32, u32);
        let pointer = self.pointer(display)?;
        let time = now();
        // BTN_LEFT and BTN_RIGHT of Linux.
        let code = match button {
            Button::Left => 0x110,
            Button::Right => 0x111,
        };
        // SAFETY: `wl_pointer.button` is event 3.
        unsafe {
            let press = pointer.event::<Press>(3, 1)?;
            press(
                pointer.data,
                pointer.object,
                SERIAL,
                time,
                code,
                is_down.into(),
            );
        }
        Self::frame(&pointer);
        Some(time)
    }

    /// One notch of the wheel.
    pub fn wheel(&self, display: &gdk::Display, is_down: bool) -> Option<u32> {
        type Source = unsafe extern "C" fn(Pointer, Pointer, u32);
        type Notches = unsafe extern "C" fn(Pointer, Pointer, u32, i32);
        type Axis = unsafe extern "C" fn(Pointer, Pointer, u32, u32, i32);
        const VERTICAL: u32 = 0;
        const WHEEL: u32 = 0;
        let pointer = self.pointer(display)?;
        let time = now();
        let sign = if is_down { 1 } else { -1 };
        // SAFETY: `axis` is event 4, `axis_source` 6 since version 5, `axis_discrete` 8 from 5
        // to 7 and `axis_value120` 9 since 8.
        unsafe {
            if let Some(source) = pointer.event::<Source>(6, 5) {
                source(pointer.data, pointer.object, WHEEL);
            }
            if let Some(notches) = pointer.event::<Notches>(9, 8) {
                notches(pointer.data, pointer.object, VERTICAL, 120 * sign);
            } else if let Some(notches) = pointer.event::<Notches>(8, 5) {
                notches(pointer.data, pointer.object, VERTICAL, sign);
            }
            let axis = pointer.event::<Axis>(4, 1)?;
            // What Weston and others send for a notch.
            axis(
                pointer.data,
                pointer.object,
                time,
                VERTICAL,
                fixed(10.0) * sign,
            );
        }
        Self::frame(&pointer);
        Some(time)
    }

    /// The keyboard goes to this surface, in the eyes of this program.
    pub fn focus_in(&self, surface: &gdk::Surface) {
        type Enter = unsafe extern "C" fn(Pointer, Pointer, u32, Pointer, *mut WlArray);
        let target = self.of(surface);
        let Some(keyboard) = self
            .keyboard(&surface.display())
            .filter(|_| !target.is_null())
        else {
            return;
        };
        let mut pressed = WlArray {
            size: 0,
            alloc: 0,
            data: ptr::null_mut(),
        };
        // SAFETY: `wl_keyboard.enter` is event 1. The array, a `wl_array`, is empty and lives
        // longer than the call.
        unsafe {
            if let Some(enter) = keyboard.event::<Enter>(1, 1) {
                enter(
                    keyboard.data,
                    keyboard.object,
                    SERIAL,
                    target,
                    &raw mut pressed,
                );
            }
        }
    }

    /// The keyboard leaves the surface that GDK knows, if there is one.
    pub fn focus_out(&self, surface: &gdk::Surface) {
        type Leave = unsafe extern "C" fn(Pointer, Pointer, u32, Pointer);
        let Some(keyboard) = self.keyboard(&surface.display()) else {
            return;
        };
        // SAFETY: `wl_keyboard.leave` is event 2, whose surface may be null.
        unsafe {
            if let Some(leave) = keyboard.event::<Leave>(2, 1) {
                leave(keyboard.data, keyboard.object, SERIAL, self.of(surface));
            }
        }
    }

    /// Which modifiers are held, which are locked, and the layout.
    pub fn modifiers(&self, display: &gdk::Display, held: u32, locked: u32, layout: u32) {
        type Modifiers = unsafe extern "C" fn(Pointer, Pointer, u32, u32, u32, u32, u32);
        let Some(keyboard) = self.keyboard(display) else {
            return;
        };
        // SAFETY: `wl_keyboard.modifiers` is event 4.
        unsafe {
            if let Some(modifiers) = keyboard.event::<Modifiers>(4, 1) {
                modifiers(
                    keyboard.data,
                    keyboard.object,
                    SERIAL,
                    held,
                    0,
                    locked,
                    layout,
                );
            }
        }
    }

    /// All of them at once, so that no key is down when this returns. `held` and `locked` are
    /// set again at the end.
    pub fn keys(
        &self,
        display: &gdk::Display,
        keys: &[KeyMove],
        (held, locked, layout): (u32, u32, u32),
    ) -> Option<u32> {
        type Key = unsafe extern "C" fn(Pointer, Pointer, u32, u32, u32, u32);
        let keyboard = self.keyboard(display)?;
        let time = now();
        // SAFETY: `wl_keyboard.key` is event 3.
        let press = unsafe { keyboard.event::<Key>(3, 1) }?;
        let first = keys.first().map_or(0, |key| key.before);
        self.modifiers(display, first, 0, layout);
        for key in keys {
            // The codes of GDK are those of X11, which begin at 8.
            let code = key.code.checked_sub(8)?;
            // SAFETY: as above.
            unsafe {
                press(
                    keyboard.data,
                    keyboard.object,
                    SERIAL,
                    time,
                    code,
                    key.is_down.into(),
                );
            }
            if key.after != key.before {
                self.modifiers(display, key.after, 0, layout);
            }
        }
        self.modifiers(display, held, locked, layout);
        Some(time)
    }
}

// --- X11

/// `GenericEvent` of X.h.
const GENERIC_EVENT: c_int = 35;
/// Those of XI2.h.
const XI_KEY_PRESS: c_int = 2;
const XI_KEY_RELEASE: c_int = 3;
const XI_BUTTON_PRESS: c_int = 4;
const XI_BUTTON_RELEASE: c_int = 5;
const XI_MOTION: c_int = 6;
const XI_ENTER: c_int = 7;
const XI_LEAVE: c_int = 8;

#[repr(C)]
#[derive(Clone, Copy)]
struct ButtonState {
    mask_len: c_int,
    mask: *mut c_uchar,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct ValuatorState {
    mask_len: c_int,
    mask: *mut c_uchar,
    values: *mut c_double,
}

/// `XIModifierState`, and `XIGroupState` too.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct HeldState {
    base: c_int,
    latched: c_int,
    locked: c_int,
    effective: c_int,
}

/// What the events of XInput 2 have in common.
#[repr(C)]
#[derive(Clone, Copy)]
struct Beginning {
    kind: c_int,
    serial: c_ulong,
    send_event: c_int,
    display: Pointer,
    extension: c_int,
    evtype: c_int,
    time: c_ulong,
    device: c_int,
    source: c_int,
    detail: c_int,
    root: c_ulong,
    event: c_ulong,
    child: c_ulong,
    root_x: c_double,
    root_y: c_double,
    event_x: c_double,
    event_y: c_double,
}

/// `XIDeviceEvent` of XInput2.h.
#[repr(C)]
struct DeviceEvent {
    beginning: Beginning,
    flags: c_int,
    buttons: ButtonState,
    valuators: ValuatorState,
    modifiers: HeldState,
    group: HeldState,
}

/// `XIEnterEvent` of XInput2.h.
#[repr(C)]
struct EnterEvent {
    beginning: Beginning,
    mode: c_int,
    focus: c_int,
    same_screen: c_int,
    buttons: ButtonState,
    modifiers: HeldState,
    group: HeldState,
}

/// `XGenericEventCookie` of Xlib.h.
#[repr(C)]
#[derive(Clone, Copy)]
struct Cookie {
    kind: c_int,
    serial: c_ulong,
    send_event: c_int,
    display: Pointer,
    extension: c_int,
    evtype: c_int,
    cookie: c_uint,
    data: Pointer,
}

/// `XEvent` of Xlib.h.
#[repr(C)]
union Event {
    cookie: Cookie,
    pad: [c_long; 24],
}

/// `XkbStateRec` of XKBstr.h.
#[repr(C)]
#[derive(Default)]
struct KeyboardState {
    group: c_uchar,
    locked_group: c_uchar,
    base_group: c_ushort,
    latched_group: c_ushort,
    modifiers: [c_uchar; 9],
    pointer_buttons: c_ushort,
}

type QueryPointer = unsafe extern "C" fn(
    Pointer,
    c_ulong,
    *mut c_ulong,
    *mut c_ulong,
    *mut c_int,
    *mut c_int,
    *mut c_int,
    *mut c_int,
    *mut c_uint,
) -> c_int;

pub(super) struct X11 {
    /// The `Display`, which lives as long as that of GDK.
    connection: Pointer,
    /// The number of XInput.
    extension: c_int,
    root: c_ulong,
    put_back: unsafe extern "C" fn(Pointer, *mut Event) -> c_int,
    query_pointer: QueryPointer,
    keyboard_state: unsafe extern "C" fn(Pointer, c_uint, *mut KeyboardState) -> c_int,
    processed: unsafe extern "C" fn(Pointer) -> c_ulong,
    window: unsafe extern "C" fn(*mut gdk::ffi::GdkSurface) -> c_ulong,
    time: unsafe extern "C" fn(*mut gdk::ffi::GdkSurface) -> u32,
    device: unsafe extern "C" fn(*mut gdk::ffi::GdkDevice) -> c_int,
}

/// What is held while something happens on X11.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Holding {
    pub button: Option<Button>,
    pub modifiers: u32,
}

impl X11 {
    fn find(display: &gdk::Display) -> Option<X11> {
        type QueryExtension = unsafe extern "C" fn(
            Pointer,
            *const c_char,
            *mut c_int,
            *mut c_int,
            *mut c_int,
        ) -> c_int;
        let x11 = Library::loaded(c"libX11.so.6")?;
        // It teaches Xlib to copy the events of XInput 2, which GDK cannot be without.
        Library::loaded(c"libXi.so.6")?;
        let gtk = Library::loaded(GTK)?;
        // SAFETY: the types are those of Xlib.h and XKBlib.h (libX11 1.3) and of gdk/x11 (4.0).
        unsafe {
            let connection: unsafe extern "C" fn(*mut gdk::ffi::GdkDisplay) -> Pointer =
                gtk.function(c"gdk_x11_display_get_xdisplay")?;
            let default_root: unsafe extern "C" fn(Pointer) -> c_ulong =
                x11.function(c"XDefaultRootWindow")?;
            let query_extension: QueryExtension = x11.function(c"XQueryExtension")?;
            // The display is one of X11, by its type.
            let connection = connection(display.to_glib_none().0);
            let (mut extension, mut event, mut error) = (0, 0, 0);
            let name = c"XInputExtension".as_ptr();
            let is_there = !connection.is_null()
                && query_extension(
                    connection,
                    name,
                    &raw mut extension,
                    &raw mut event,
                    &raw mut error,
                ) != 0;
            if !is_there {
                return None;
            }
            Some(X11 {
                connection,
                extension,
                root: default_root(connection),
                put_back: x11.function(c"XPutBackEvent")?,
                query_pointer: x11.function(c"XQueryPointer")?,
                keyboard_state: x11.function(c"XkbGetState")?,
                processed: x11.function(c"XLastKnownRequestProcessed")?,
                window: gtk.function(c"gdk_x11_surface_get_xid")?,
                time: gtk.function(c"gdk_x11_get_server_time")?,
                device: gtk.function(c"gdk_x11_device_get_id")?,
            })
        }
    }

    /// Whether the person holds a button of the real pointer, wherever it is.
    pub fn is_button_held(&self) -> bool {
        let (mut root, mut child) = (0, 0);
        let (mut x, mut y, mut in_x, mut in_y) = (0, 0, 0, 0);
        let mut mask = 0;
        // SAFETY: the connection is open, and each place lives longer than the call, which
        // only asks.
        unsafe {
            (self.query_pointer)(
                self.connection,
                self.root,
                &raw mut root,
                &raw mut child,
                &raw mut x,
                &raw mut y,
                &raw mut in_x,
                &raw mut in_y,
                &raw mut mask,
            );
        }
        // `Button1Mask` to `Button5Mask`.
        mask & 0x1f00 != 0
    }

    /// The layout of the keyboard that is on.
    pub fn layout(&self) -> u32 {
        /// `XkbUseCoreKbd`.
        const CORE: c_uint = 0x100;
        let mut state = KeyboardState::default();
        // SAFETY: as above.
        unsafe { (self.keyboard_state)(self.connection, CORE, &raw mut state) };
        state.group.into()
    }

    fn beginning(
        &self,
        surface: &gdk::Surface,
        evtype: c_int,
        detail: c_int,
        device: c_int,
        (x, y): (f64, f64),
    ) -> Option<Beginning> {
        if surface.is_destroyed() {
            return None;
        }
        let raw = surface.to_glib_none().0;
        // SAFETY: a surface of a display of X11 that is not destroyed, and an open connection.
        let (event, time, serial) = unsafe {
            (
                (self.window)(raw),
                (self.time)(raw),
                (self.processed)(self.connection),
            )
        };
        let scale = f64::from(surface.scale_factor());
        Some(Beginning {
            kind: GENERIC_EVENT,
            serial,
            send_event: 0,
            display: self.connection,
            extension: self.extension,
            evtype,
            time: time.into(),
            device,
            source: device,
            detail,
            root: self.root,
            event,
            child: 0,
            // GDK does not look at these.
            root_x: x * scale,
            root_y: y * scale,
            event_x: x * scale,
            event_y: y * scale,
        })
    }

    /// Puts an event in front of all that wait.
    ///
    /// # Safety
    ///
    /// `data` is the event of XInput 2 that `beginning` is the beginning of, and lives longer
    /// than the call, as does what it points to.
    unsafe fn put(&self, beginning: &Beginning, data: Pointer) {
        let mut event = Event { pad: [0; 24] };
        event.cookie = Cookie {
            kind: GENERIC_EVENT,
            serial: beginning.serial,
            send_event: 0,
            display: self.connection,
            extension: beginning.extension,
            evtype: beginning.evtype,
            // Of none that Xlib has, so that it copies `data`.
            cookie: 0,
            data,
        };
        // SAFETY: the event is whole, and Xlib takes a copy of it and of `data`, for which
        // libXi has given it a function.
        unsafe { (self.put_back)(self.connection, &raw mut event) };
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "they are the members of the event"
    )]
    fn device_event(
        &self,
        surface: &gdk::Surface,
        evtype: c_int,
        detail: c_int,
        device: &gdk::Device,
        place: (f64, f64),
        holding: Holding,
        time: Option<u32>,
    ) -> Option<u32> {
        // SAFETY: a device of a display of X11.
        let device = unsafe { (self.device)(device.to_glib_none().0) };
        let mut beginning = self.beginning(surface, evtype, detail, device, place)?;
        if let Some(time) = time {
            beginning.time = time.into();
        }
        let mut buttons: [c_uchar; 4] = [0; 4];
        if let Some(button) = holding.button {
            buttons[0] |= 1 << number(button);
        }
        let mut none: [c_uchar; 4] = [0; 4];
        let mut values = [0.0];
        let held = HeldState {
            base: holding.modifiers as c_int,
            effective: holding.modifiers as c_int,
            ..HeldState::default()
        };
        let layout = self.layout() as c_int;
        let mut event = DeviceEvent {
            beginning,
            flags: 0,
            buttons: ButtonState {
                mask_len: 4,
                mask: buttons.as_mut_ptr(),
            },
            valuators: ValuatorState {
                mask_len: 4,
                mask: none.as_mut_ptr(),
                values: values.as_mut_ptr(),
            },
            modifiers: held,
            group: HeldState {
                locked: layout,
                effective: layout,
                ..HeldState::default()
            },
        };
        // SAFETY: the event begins with `beginning`, and all it points to is above.
        unsafe { self.put(&beginning, (&raw mut event).cast()) };
        Some(beginning.time as u32)
    }

    /// The pointer comes into the window, or leaves it.
    pub fn cross(&self, surface: &gdk::Surface, place: (f64, f64), is_in: bool) {
        /// `XINotifyNonlinear`.
        const NONLINEAR: c_int = 3;
        let evtype = if is_in { XI_ENTER } else { XI_LEAVE };
        let Some(device) = pointer_of(&surface.display()) else {
            return;
        };
        // SAFETY: as above.
        let device = unsafe { (self.device)(device.to_glib_none().0) };
        let Some(beginning) = self.beginning(surface, evtype, NONLINEAR, device, place) else {
            return;
        };
        let mut none: [c_uchar; 4] = [0; 4];
        let mut event = EnterEvent {
            beginning,
            mode: 0,
            focus: 0,
            same_screen: 1,
            buttons: ButtonState {
                mask_len: 4,
                mask: none.as_mut_ptr(),
            },
            modifiers: HeldState::default(),
            group: HeldState::default(),
        };
        // SAFETY: the event begins with `beginning`, and all it points to is above.
        unsafe { self.put(&beginning, (&raw mut event).cast()) };
    }

    pub fn motion(
        &self,
        surface: &gdk::Surface,
        place: (f64, f64),
        holding: Holding,
    ) -> Option<u32> {
        let device = pointer_of(&surface.display())?;
        self.device_event(surface, XI_MOTION, 0, &device, place, holding, None)
    }

    /// `holding` is what was held before.
    pub fn button(
        &self,
        surface: &gdk::Surface,
        place: (f64, f64),
        button: Button,
        is_down: bool,
        holding: Holding,
    ) -> Option<u32> {
        let device = pointer_of(&surface.display())?;
        let evtype = if is_down {
            XI_BUTTON_PRESS
        } else {
            XI_BUTTON_RELEASE
        };
        self.device_event(
            surface,
            evtype,
            number(button),
            &device,
            place,
            holding,
            None,
        )
    }

    /// One notch of the wheel, which is a button on X11.
    pub fn wheel(&self, surface: &gdk::Surface, place: (f64, f64), is_down: bool) -> Option<u32> {
        let device = pointer_of(&surface.display())?;
        let button = if is_down { 5 } else { 4 };
        let none = Holding::default();
        self.device_event(surface, XI_BUTTON_PRESS, button, &device, place, none, None)
    }

    /// All of them at once, so that no key is down when GDK has read its queue.
    pub fn keys(&self, surface: &gdk::Surface, keys: &[KeyMove]) -> Option<u32> {
        let device = keyboard_of(&surface.display())?;
        let mut time = None;
        // Each goes in front of the others, and all have the time of the first call.
        for key in keys.iter().rev() {
            let evtype = if key.is_down {
                XI_KEY_PRESS
            } else {
                XI_KEY_RELEASE
            };
            let holding = Holding {
                button: None,
                modifiers: key.before,
            };
            let code = key.code as c_int;
            let place = (0.0, 0.0);
            let sent = self.device_event(surface, evtype, code, &device, place, holding, time);
            time = Some(sent?);
        }
        time
    }
}

fn number(button: Button) -> c_int {
    match button {
        Button::Left => 1,
        Button::Right => 3,
    }
}

// --- The keyboard layout, which gtk4-rs has no functions for.

/// A key that types something: its code, its group and its level.
#[derive(Clone, Copy, Debug)]
pub(super) struct Typing {
    pub code: u32,
    pub group: u32,
    pub level: u32,
}

/// The keys that type this, in the order of GDK.
pub(super) fn keys_for(display: &gdk::Display, value: gdk::Key) -> Vec<Typing> {
    let mut keys = ptr::null_mut();
    let mut count = 0;
    // SAFETY: `gdk_display_map_keyval` of GTK 4.0 gives an array of `count` keys, which is
    // ours to free.
    unsafe {
        let value = glib::translate::IntoGlib::into_glib(value);
        let display = display.to_glib_none().0;
        let found = gdk::ffi::gdk_display_map_keyval(display, value, &raw mut keys, &raw mut count);
        if found == 0 || keys.is_null() {
            return Vec::new();
        }
        let all = std::slice::from_raw_parts(keys, usize::try_from(count).unwrap_or(0));
        let typing = all.iter().map(|key| Typing {
            code: key.keycode,
            group: u32::try_from(key.group).unwrap_or(0),
            level: u32::try_from(key.level).unwrap_or(0),
        });
        let typing = typing.collect();
        glib::ffi::g_free(keys.cast());
        typing
    }
}

/// The key with this value of GDK.
pub(super) fn key(value: u32) -> gdk::Key {
    // SAFETY: a `gdk::Key` is any number.
    unsafe { glib::translate::from_glib(value) }
}
