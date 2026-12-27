//! A widget of the platform inside the interface: a field with dots that the
//! application draws itself. A click adds one, and so does the space bar while
//! the field has the focus.

use nativane::{Align, App, RunError, Ui};

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.Dots").run(build)
}

fn build(ui: Ui) {
    let dots = ui.state(3);
    let has_help = ui.state(false);

    let host = ui
        .native_host()
        .id("field")
        .accessible_label("Dots")
        .grow(1)
        .min_width(200)
        .min_height(120);
    let redraw = field::put_into(host, dots);
    let clear = move || {
        dots.set(0);
        redraw();
    };

    ui.window()
        .id("main")
        .title("Dots")
        .width(360)
        .height(300)
        .child(
            ui.column()
                .padding(16)
                .gap(12)
                .align(Align::Stretch)
                .child(
                    ui.checkbox()
                        .id("show-help")
                        .text("Show help")
                        .on_change(move |on| has_help.set(on)),
                )
                .child(
                    ui.label()
                        .id("help")
                        .text("Click into the field, or press the space bar in it.")
                        .visible(has_help),
                )
                .child(host)
                .child(
                    ui.row()
                        .gap(12)
                        .align(Align::Center)
                        .child(ui.button().id("clear").text("Clear").on_click(clear))
                        .child(
                            ui.label()
                                .id("count")
                                .text(dots.map(|dots| format!("Dots: {dots}"))),
                        ),
                ),
        );
}

/// With GTK: a drawing area.
#[cfg(all(target_os = "linux", feature = "gtk"))]
mod field {
    use nativane::gtk::HostContent;
    use nativane::gtk::gtk4::prelude::*;
    use nativane::gtk::gtk4::{DrawingArea, EventControllerKey, GestureClick, gdk, glib};
    use nativane::{NativeHost, State};

    /// Puts the field into the host. Call what it returns after a change of
    /// the number.
    pub fn put_into(host: NativeHost, dots: State<u32>) -> impl Fn() + 'static {
        let area = DrawingArea::new();
        area.set_focusable(true);
        area.set_draw_func(move |area, context, width, height| {
            let color = area.color();
            let [red, green, blue] = [color.red(), color.green(), color.blue()].map(f64::from);
            context.set_source_rgb(red, green, blue);
            context.rectangle(1.0, 1.0, f64::from(width - 2), f64::from(height - 2));
            context.set_line_width(if area.has_focus() { 2.0 } else { 0.5 });
            // Fails only if the surface is broken, and then nothing helps.
            let _ = context.stroke();
            let columns = (width / 20 - 1).max(1) as u32;
            for dot in 0..dots.get() {
                let (x, y) = (dot % columns, dot / columns);
                let (x, y) = (f64::from(20 * x + 20), f64::from(20 * y + 20));
                context.arc(x, y, 6.0, 0.0, std::f64::consts::TAU);
                let _ = context.fill();
            }
        });
        area.connect_has_focus_notify(|area| area.queue_draw());

        let click = GestureClick::new();
        click.connect_pressed(move |click, _, _, _| {
            dots.update(|dots| *dots += 1);
            if let Some(area) = click.widget() {
                area.grab_focus();
                area.queue_draw();
            }
        });
        area.add_controller(click);
        let keys = EventControllerKey::new();
        keys.connect_key_pressed(move |keys, key, _, _| {
            if key != gdk::Key::space {
                return glib::Propagation::Proceed;
            }
            dots.update(|dots| *dots += 1);
            if let Some(area) = keys.widget() {
                area.queue_draw();
            }
            glib::Propagation::Stop
        });
        area.add_controller(keys);

        host.content(&area);
        // The host has the only strong reference.
        let area = area.downgrade();
        move || {
            if let Some(area) = area.upgrade() {
                area.queue_draw();
            }
        }
    }
}

/// In a browser: a custom element.
#[cfg(all(target_arch = "wasm32", feature = "web"))]
mod field {
    use nativane::web::HostContent;
    use nativane::web::web_sys::Element;
    use nativane::{NativeHost, State};
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(module = "/examples/dots.js")]
    extern "C" {
        /// Makes the element. It calls `add` for each dot of the user.
        #[wasm_bindgen(js_name = makeField)]
        fn make_field(add: JsValue) -> Element;
    }

    /// Puts the field into the host. Call what it returns after a change of
    /// the number.
    pub fn put_into(host: NativeHost, dots: State<u32>) -> impl Fn() + 'static {
        // Freed with the element, by the garbage collector.
        let add = Closure::<dyn Fn() -> u32>::new(move || {
            dots.update(|dots| *dots += 1);
            dots.get()
        });
        let element = make_field(add.into_js_value());
        let redraw = {
            let element = element.clone();
            move || {
                // Fails only for a name that is none.
                let _ = element.set_attribute("dots", &dots.get().to_string());
            }
        };
        redraw();
        host.content(&element);
        redraw
    }
}

/// On Windows: a `STATIC` that a procedure of the application draws. To call Windows
/// is `unsafe`.
#[cfg(all(windows, feature = "win32"))]
#[allow(unsafe_code)]
mod field {
    use nativane::win32::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use nativane::win32::windows::Win32::Graphics::Gdi::{
        BeginPaint, CreateSolidBrush, DeleteObject, Ellipse, EndPaint, FillRect, FrameRect,
        GetTextColor, HBRUSH, HDC, InvalidateRect, PAINTSTRUCT, SelectObject,
    };
    use nativane::win32::windows::Win32::System::SystemServices::SS_NOTIFY;
    use nativane::win32::windows::Win32::UI::HiDpi::GetDpiForWindow;
    use nativane::win32::windows::Win32::UI::Input::KeyboardAndMouse::{
        GetFocus, SetFocus, VK_SPACE,
    };
    use nativane::win32::windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use nativane::win32::windows::Win32::UI::WindowsAndMessaging::{
        GetClientRect, GetParent, SendMessageW, WINDOW_STYLE, WM_CTLCOLORSTATIC, WM_KEYDOWN,
        WM_KILLFOCUS, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_NCDESTROY, WM_PAINT, WM_PRINTCLIENT,
        WM_SETFOCUS, WS_TABSTOP,
    };
    use nativane::win32::{HostContent, control};
    use nativane::{NativeHost, State};

    /// Puts the field into the host. Call what it returns after a change of
    /// the number.
    pub fn put_into(host: NativeHost, dots: State<u32>) -> impl Fn() + 'static {
        // Without the last style the pointer goes through it.
        let style = WS_TABSTOP | WINDOW_STYLE(SS_NOTIFY.0);
        let field = control("Static", "", style, 200.0, 120.0).ok();
        if let Some(field) = field {
            let dots = Box::into_raw(Box::new(dots));
            // SAFETY: the procedure frees the number when the window goes, and
            // nobody else uses it.
            let _ = unsafe { SetWindowSubclass(field, Some(procedure), 1, dots as usize) };
            host.content(field);
        }
        move || field.into_iter().for_each(redraw)
    }

    fn redraw(field: HWND) {
        // SAFETY: takes a handle, valid or not.
        let _ = unsafe { InvalidateRect(Some(field), None, true) };
    }

    unsafe extern "system" fn procedure(
        field: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _: usize,
        dots: usize,
    ) -> LRESULT {
        let place = dots as *mut State<u32>;
        // SAFETY: `put_into` has made it, and it is freed with the last message.
        let dots = unsafe { *place };
        let add = || {
            dots.update(|dots| *dots += 1);
            redraw(field);
        };
        // SAFETY: the calls get what this function was called with, and the painting
        // is ended where it has begun.
        unsafe {
            match message {
                WM_PAINT => {
                    let mut paint = PAINTSTRUCT::default();
                    draw(field, BeginPaint(field, &mut paint), dots.get());
                    let _ = EndPaint(field, &paint);
                }
                // Somebody wants a picture.
                WM_PRINTCLIENT => draw(field, HDC(wparam.0 as *mut _), dots.get()),
                WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                    let _ = SetFocus(Some(field));
                    add();
                }
                WM_KEYDOWN if wparam.0 == usize::from(VK_SPACE.0) => add(),
                WM_SETFOCUS | WM_KILLFOCUS => redraw(field),
                WM_NCDESTROY => {
                    drop(Box::from_raw(place));
                    return DefSubclassProc(field, message, wparam, lparam);
                }
                _ => return DefSubclassProc(field, message, wparam, lparam),
            }
        }
        LRESULT(0)
    }

    fn draw(field: HWND, context: HDC, dots: u32) {
        // SAFETY: takes handles that are valid. The brush is deleted once, and the
        // context gets back the one that it had.
        unsafe {
            let scale = |length: i32| length * GetDpiForWindow(field) as i32 / 96;
            let mut area = RECT::default();
            let _ = GetClientRect(field, &mut area);
            // The colours of a text in the window around it, also if that is dark.
            let Ok(host) = GetParent(field) else { return };
            let (own, on) = (LPARAM(field.0 as isize), WPARAM(context.0 as usize));
            let background = SendMessageW(host, WM_CTLCOLORSTATIC, Some(on), Some(own));
            FillRect(context, &area, HBRUSH(background.0 as *mut _));
            let brush = CreateSolidBrush(GetTextColor(context));
            FrameRect(context, &area, brush);
            if GetFocus() == field {
                let (left, top, right, bottom) = (1, 1, area.right - 1, area.bottom - 1);
                let inner = RECT {
                    left,
                    top,
                    right,
                    bottom,
                };
                FrameRect(context, &inner, brush);
            }
            let before = SelectObject(context, brush.into());
            let columns = (area.right / scale(20) - 1).max(1) as u32;
            for dot in 0..dots {
                let (x, y) = ((dot % columns) as i32, (dot / columns) as i32);
                let (x, y) = (scale(20 * x + 20), scale(20 * y + 20));
                let radius = scale(6);
                let _ = Ellipse(context, x - radius, y - radius, x + radius, y + radius);
            }
            SelectObject(context, before);
            let _ = DeleteObject(brush.into());
        }
    }
}

/// On macOS: a class of the application for a view. To define one is `unsafe`.
#[cfg(all(target_os = "macos", feature = "appkit"))]
#[allow(unsafe_code)]
mod field {
    use nativane::appkit::HostContent;
    use nativane::appkit::objc2::rc::{Retained, Weak};
    use nativane::appkit::objc2::{
        DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    };
    use nativane::appkit::objc2_app_kit::{NSBezierPath, NSColor, NSEvent, NSView};
    use nativane::appkit::objc2_foundation::{
        NSInsetRect, NSObjectProtocol, NSPoint, NSRect, NSSize,
    };
    use nativane::{NativeHost, State};

    define_class!(
        // SAFETY: `NSView` has no requirements for these methods, and there is no
        // `Drop`.
        #[unsafe(super = NSView)]
        #[thread_kind = MainThreadOnly]
        #[name = "NativaneDots"]
        #[ivars = State<u32>]
        struct Field;

        impl Field {
            /// It counts from the top.
            #[unsafe(method(isFlipped))]
            fn is_flipped(&self) -> bool {
                true
            }

            #[unsafe(method(acceptsFirstResponder))]
            fn accepts_first_responder(&self) -> bool {
                true
            }

            #[unsafe(method(becomeFirstResponder))]
            fn become_first_responder(&self) -> bool {
                self.setNeedsDisplay(true);
                true
            }

            #[unsafe(method(resignFirstResponder))]
            fn resign_first_responder(&self) -> bool {
                self.setNeedsDisplay(true);
                true
            }

            #[unsafe(method(mouseDown:))]
            fn mouse_down(&self, _: &NSEvent) {
                if let Some(window) = self.window() {
                    window.makeFirstResponder(Some(self));
                }
                self.add();
            }

            #[unsafe(method(keyDown:))]
            fn key_down(&self, event: &NSEvent) {
                let is_space = event.characters().is_some_and(|keys| keys.to_string() == " ");
                if is_space {
                    self.add();
                } else {
                    // SAFETY: with what this method was called with.
                    let () = unsafe { msg_send![super(self), keyDown: event] };
                }
            }

            #[unsafe(method(drawRect:))]
            fn draw_rect(&self, _: NSRect) {
                // The colour of a text, also if the window is dark.
                NSColor::labelColor().set();
                let area = NSInsetRect(self.bounds(), 1.0, 1.0);
                let border = NSBezierPath::bezierPathWithRect(area);
                let has_focus = self.window().and_then(|window| window.firstResponder());
                let has_focus = has_focus.is_some_and(|focus| focus.isEqual(Some(self)));
                border.setLineWidth(if has_focus { 2.0 } else { 0.5 });
                border.stroke();
                let columns = (area.size.width / 20.0 - 1.0).max(1.0) as u32;
                for dot in 0..self.ivars().get() {
                    let (x, y) = (f64::from(dot % columns), f64::from(dot / columns));
                    let corner = NSPoint::new(20.0 * x + 14.0, 20.0 * y + 14.0);
                    let place = NSRect::new(corner, NSSize::new(12.0, 12.0));
                    NSBezierPath::bezierPathWithOvalInRect(place).fill();
                }
            }
        }
    );

    impl Field {
        fn new(main: MainThreadMarker, dots: State<u32>) -> Retained<Field> {
            let this = Field::alloc(main).set_ivars(dots);
            // SAFETY: the initializer of `NSView`.
            unsafe { msg_send![super(this), init] }
        }

        fn add(&self) {
            self.ivars().update(|dots| *dots += 1);
            self.setNeedsDisplay(true);
        }
    }

    /// Puts the field into the host. Call what it returns after a change of
    /// the number.
    pub fn put_into(host: NativeHost, dots: State<u32>) -> impl Fn() + 'static {
        // The interface is on the main thread, the only one with views.
        let field = MainThreadMarker::new().map(|main| Field::new(main, dots));
        if let Some(field) = &field {
            host.content(field);
        }
        // The host has the only strong reference.
        let field = field.as_deref().map(Weak::new);
        move || {
            if let Some(field) = field.as_ref().and_then(Weak::load) {
                field.setNeedsDisplay(true);
            }
        }
    }
}

/// Without a screen there is nothing to draw on.
#[cfg(not(any(
    all(target_os = "linux", feature = "gtk"),
    all(target_arch = "wasm32", feature = "web"),
    all(windows, feature = "win32"),
    all(target_os = "macos", feature = "appkit")
)))]
mod field {
    use nativane::{NativeHost, State};

    pub fn put_into(_: NativeHost, _: State<u32>) -> impl Fn() + 'static {
        || {}
    }
}
