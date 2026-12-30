//! The crystal on Linux: OpenGL in a `GtkGLArea`.
#![allow(unsafe_code)]

use std::cell::{Cell, RefCell};
use std::ffi::{CString, c_char, c_void};
use std::rc::Rc;

use glow::HasContext as _;
use nativane::NativeHost;
use nativane::gtk::HostContent;
use nativane::gtk::gtk4;

use gtk4::prelude::*;
use gtk4::{accessible, gdk, glib};

use super::solid_gl::Painter;

/// What the rest of the application has of the crystal.
#[derive(Clone)]
pub struct Solid(Rc<Own>);

struct Own {
    area: gtk4::GLArea,
    /// What there is in the context, while there is one.
    painter: RefCell<Option<(Painter, Smooth)>>,
    /// In degrees.
    angle: Cell<f64>,
    color: Cell<[f32; 3]>,
    turns: Cell<bool>,
    is_ticking: Cell<bool>,
    on_turn: Box<dyn Fn(f64)>,
}

impl Solid {
    /// `on_turn` is called when it has been turned, by the user or by itself.
    pub fn new(name: &str, on_turn: impl Fn(f64) + 'static) -> Solid {
        let area = gtk4::GLArea::builder()
            .focusable(true)
            .accessible_role(gtk4::AccessibleRole::Img)
            .build();
        area.update_property(&[accessible::Property::Label(name)]);
        let own = Rc::new(Own {
            area,
            painter: RefCell::default(),
            angle: Cell::default(),
            color: Cell::default(),
            turns: Cell::default(),
            is_ticking: Cell::default(),
            on_turn: Box::new(on_turn),
        });
        show_the_focus(&own.area);
        own.take_input();
        own.draw_when_asked();
        Solid(own)
    }

    pub fn put_into(&self, host: NativeHost) {
        host.content(&self.0.area);
    }

    pub fn show(&self, angle: f64) {
        self.0.show(angle);
    }

    pub fn paint(&self, color: [f32; 3]) {
        self.0.color.set(color);
        self.0.area.queue_render();
    }

    pub fn turn(&self, on: bool) {
        self.0.turns.set(on);
        self.0.go_on();
    }
}

impl Own {
    fn show(&self, angle: f64) {
        self.angle.set(angle);
        self.area.queue_render();
    }

    // snippet: device
    /// GTK makes the context once the widget has a window, and takes it away when it leaves
    /// that. It may get another one, so everything is made in `realize`.
    fn draw_when_asked(self: &Rc<Self>) {
        let own = Rc::downgrade(self);
        self.area.connect_realize(move |area| {
            area.make_current();
            // Without a context GTK shows the reason in the place of the picture.
            if area.error().is_some() {
                return;
            }
            // SAFETY: the context is current, and this finds the functions of OpenGL.
            let gl = unsafe { glow::Context::from_loader_function(find) };
            let made = Painter::new(gl).and_then(|painter| {
                let smooth = Smooth::new(&painter.gl)?;
                Ok((painter, smooth))
            });
            let made = made.map_err(|reason| {
                let error = glib::Error::new(gdk::GLError::CompilationFailed, &reason);
                area.set_error(Some(&error));
            });
            if let Some(own) = own.upgrade() {
                own.painter.replace(made.ok());
            }
        });
        let own = Rc::downgrade(self);
        self.area.connect_unrealize(move |area| {
            area.make_current();
            let made = own.upgrade().and_then(|own| own.painter.take());
            if let Some((painter, smooth)) = made {
                smooth.release(&painter.gl);
            }
        });
        // end: device
        let own = Rc::downgrade(self);
        self.area.connect_render(move |_, _| {
            if let Some(own) = own.upgrade() {
                own.draw();
            }
            glib::Propagation::Stop
        });
        let own = Rc::downgrade(self);
        self.area.connect_map(move |_| {
            if let Some(own) = own.upgrade() {
                own.go_on();
            }
        });
    }

    // snippet: drawing
    /// GTK asks for a picture also when the size or the scale of the screen is another one.
    fn draw(&self) {
        let painter = self.painter.borrow();
        let Some((painter, smooth)) = &*painter else {
            return;
        };
        // The size of the widget is in logical pixels.
        let scale = self.area.scale_factor();
        let size = [self.area.width() * scale, self.area.height() * scale];
        smooth.around(&painter.gl, size, || {
            painter.draw(size, self.angle.get(), self.color.get());
        });
    }
    // end: drawing

    // snippet: frames
    /// Asks GTK for its clock while the crystal turns and is seen.
    fn go_on(self: &Rc<Self>) {
        if !self.turns.get() || !self.area.is_mapped() || self.is_ticking.replace(true) {
            return;
        }
        let own = Rc::downgrade(self);
        let last = Cell::new(None);
        self.area.add_tick_callback(move |area, clock| {
            let Some(own) = own.upgrade() else {
                return glib::ControlFlow::Break;
            };
            // `map` starts it again.
            if !own.turns.get() || !area.is_mapped() {
                own.is_ticking.set(false);
                return glib::ControlFlow::Break;
            }
            let now = clock.frame_time();
            let seconds = (now - last.replace(Some(now)).unwrap_or(now)) as f64 / 1e6;
            own.turn_by(30.0 * seconds);
            glib::ControlFlow::Continue
        });
    }

    /// Shows it, and then tells the application, whose state follows.
    fn turn_by(&self, degrees: f64) {
        let angle = (self.angle.get() + degrees).rem_euclid(360.0);
        self.show(angle);
        (self.on_turn)(angle);
    }
    // end: frames

    fn take_input(self: &Rc<Self>) {
        let drag = gtk4::GestureDrag::new();
        let own = Rc::downgrade(self);
        let last = Rc::new(Cell::new(0.0));
        let start = last.clone();
        drag.connect_drag_begin(move |drag, _, _| {
            start.set(0.0);
            if let Some(widget) = drag.widget() {
                widget.grab_focus();
            }
        });
        drag.connect_drag_update(move |_, x, _| {
            if let Some(own) = own.upgrade() {
                own.turn_by((x - last.replace(x)) / 2.0);
            }
        });
        self.area.add_controller(drag);

        let keys = gtk4::EventControllerKey::new();
        let own = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, held| {
            let others = gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK;
            let degrees = match key {
                _ if held.intersects(others) => return glib::Propagation::Proceed,
                gdk::Key::Left => -5.0,
                gdk::Key::Right => 5.0,
                _ => return glib::Propagation::Proceed,
            };
            if let Some(own) = own.upgrade() {
                own.turn_by(degrees);
            }
            glib::Propagation::Stop
        });
        self.area.add_controller(keys);
    }
}

// snippet: drawing
/// A picture with four samples for each pixel, for smooth edges. That of GTK has one.
struct Smooth {
    frame: glow::Framebuffer,
    samples: glow::Renderbuffer,
    size: Cell<[i32; 2]>,
}

impl Smooth {
    fn new(gl: &glow::Context) -> Result<Smooth, String> {
        // SAFETY: the context is current, here and below.
        unsafe {
            Ok(Smooth {
                frame: gl.create_framebuffer()?,
                samples: gl.create_renderbuffer()?,
                size: Cell::default(),
            })
        }
    }

    /// `draw` draws into this one, and then it goes into that of GTK.
    fn around(&self, gl: &glow::Context, size: [i32; 2], draw: impl FnOnce()) {
        let [width, height] = size;
        // SAFETY: as above.
        unsafe {
            let target = gl.get_parameter_framebuffer(glow::DRAW_FRAMEBUFFER_BINDING);
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.frame));
            if self.size.replace(size) != size {
                let (kind, samples) = (glow::RENDERBUFFER, Some(self.samples));
                gl.bind_renderbuffer(kind, samples);
                gl.renderbuffer_storage_multisample(kind, 4, glow::RGBA8, width, height);
                let color = glow::COLOR_ATTACHMENT0;
                gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, color, kind, samples);
            }
            draw();
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, target);
            let (what, how) = (glow::COLOR_BUFFER_BIT, glow::NEAREST);
            gl.blit_framebuffer(0, 0, width, height, 0, 0, width, height, what, how);
            gl.bind_framebuffer(glow::FRAMEBUFFER, target);
        }
    }

    fn release(&self, gl: &glow::Context) {
        // SAFETY: as above.
        unsafe {
            gl.delete_framebuffer(self.frame);
            gl.delete_renderbuffer(self.samples);
        }
    }
}
// end: drawing

/// GTK draws the line around it, as the guide on controls of one's own explains.
fn show_the_focus(area: &gtk4::GLArea) {
    thread_local!(static STYLE: gtk4::CssProvider = {
        let style = gtk4::CssProvider::new();
        style.load_from_string(
            ".crystal:focus-visible { outline: 2px solid alpha(currentColor, 0.5);
                 outline-offset: 3px; }",
        );
        style
    });
    area.add_css_class("crystal");
    let priority = gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION;
    STYLE.with(|style| {
        gtk4::style_context_add_provider_for_display(&area.display(), style, priority);
    });
}

/// The functions of OpenGL have no fixed place. The library EGL knows it, also for a context
/// that GTK has made with GLX.
fn find(name: &str) -> *const c_void {
    #[link(name = "EGL")]
    unsafe extern "C" {
        fn eglGetProcAddress(name: *const c_char) -> *const c_void;
    }
    match CString::new(name) {
        // SAFETY: takes a name that ends with a zero.
        Ok(name) => unsafe { eglGetProcAddress(name.as_ptr()) },
        Err(_) => std::ptr::null(),
    }
}
