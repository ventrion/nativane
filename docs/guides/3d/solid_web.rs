//! The crystal in a browser: WebGL 2 in a canvas.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::{Rc, Weak};

use js_sys::Function;
use nativane::NativeHost;
use nativane::web::HostContent;
use nativane::web::web_sys;
use wasm_bindgen::prelude::*;
use web_sys::{Element, Event, HtmlCanvasElement, KeyboardEvent, PointerEvent};

use super::solid_gl::Painter;

/// What the rest of the application has of the crystal.
#[derive(Clone)]
pub struct Solid(Rc<Own>);

struct Own {
    canvas: HtmlCanvasElement,
    painter: RefCell<Option<Painter>>,
    /// In degrees.
    angle: Cell<f64>,
    color: Cell<[f32; 3]>,
    turns: Cell<bool>,
    /// Whether the browser has been asked for the next picture.
    is_asked: Cell<bool>,
    last_picture: Cell<Option<f64>>,
    draw: OnceCell<Closure<dyn Fn(f64)>>,
    resized: OnceCell<Function>,
    on_turn: Box<dyn Fn(f64)>,
}

impl Solid {
    /// `on_turn` is called when it has been turned, by the user or by itself.
    pub fn new(name: &str, on_turn: impl Fn(f64) + 'static) -> Solid {
        let canvas = document().create_element("canvas").unwrap_throw();
        for (attribute, value) in [
            ("role", "img"),
            ("aria-label", name),
            ("tabindex", "0"),
            // Its pixels follow its size, and not the other way round.
            ("style", "contain: size; touch-action: pan-y"),
        ] {
            canvas.set_attribute(attribute, value).unwrap_throw();
        }
        let own = Rc::new(Own {
            canvas: canvas.unchecked_into(),
            painter: RefCell::default(),
            angle: Cell::default(),
            color: Cell::default(),
            turns: Cell::default(),
            is_asked: Cell::default(),
            last_picture: Cell::default(),
            draw: OnceCell::new(),
            resized: OnceCell::new(),
            on_turn: Box::new(on_turn),
        });
        own.make_painter();
        own.draw_when_asked();
        own.take_input();
        Solid(own)
    }

    // snippet: device
    pub fn put_into(&self, host: NativeHost) {
        if self.0.painter.borrow().is_some() {
            host.content(&self.0.canvas);
        } else {
            // Not every browser has WebGL 2, or may use the graphics card.
            let text = document().create_element("p").unwrap_throw();
            text.set_text_content(Some("This browser shows no 3D."));
            host.content(&text);
        }
    }
    // end: device

    pub fn show(&self, angle: f64) {
        self.0.show(angle);
    }

    pub fn paint(&self, color: [f32; 3]) {
        self.0.color.set(color);
        self.0.ask();
    }

    pub fn turn(&self, on: bool) {
        self.0.turns.set(on);
        self.0.last_picture.set(None);
        self.0.ask();
    }
}

fn document() -> web_sys::Document {
    window().document().unwrap_throw()
}

fn window() -> web_sys::Window {
    web_sys::window().unwrap_throw()
}

/// Calls `then` with each event of this name, for as long as there is the crystal.
fn on<E: JsCast + 'static>(own: &Rc<Own>, name: &str, then: impl Fn(&Own, E) + 'static) {
    let weak = Rc::downgrade(own);
    let listener = Closure::<dyn Fn(Event)>::new(move |event: Event| {
        if let Some(own) = weak.upgrade() {
            then(&own, event.unchecked_into());
        }
    });
    // Freed with the canvas, by the garbage collector.
    let listener = listener.into_js_value();
    let added = own
        .canvas
        .add_event_listener_with_callback(name, listener.unchecked_ref());
    added.unwrap_throw();
}

impl Own {
    // snippet: device
    /// The browser has smooth edges by itself.
    fn make_painter(&self) {
        let context = self.canvas.get_context("webgl2").ok().flatten();
        let made = context.map(|context| {
            let gl = glow::Context::from_webgl2_context(context.unchecked_into());
            Painter::new(gl).expect_throw("the shaders")
        });
        self.painter.replace(made);
    }

    /// A browser takes the context away when the driver has failed, or when it has too many.
    fn survive_a_loss(self: &Rc<Self>) {
        on(self, "webglcontextlost", |own, event: Event| {
            // Without this it does not come back.
            event.prevent_default();
            own.painter.take();
        });
        on(self, "webglcontextrestored", |own, _: Event| {
            own.make_painter();
            own.ask();
        });
    }
    // end: device

    // snippet: drawing
    fn draw_when_asked(self: &Rc<Self>) {
        self.survive_a_loss();
        let own = Rc::downgrade(self);
        let draw = Closure::new(move |time| {
            if let Some(own) = Weak::upgrade(&own) {
                own.draw(time);
            }
        });
        let _ = self.draw.set(draw);
        // Tells of the first size, too, and of none when the canvas gets hidden.
        let own = Rc::downgrade(self);
        let changed = Closure::<dyn Fn()>::new(move || {
            if let Some(own) = own.upgrade() {
                own.ask();
            }
        });
        let changed: Function = changed.into_js_value().unchecked_into();
        let observer = web_sys::ResizeObserver::new(&changed).unwrap_throw();
        observer.observe(self.canvas.unchecked_ref::<Element>());
        // The scale is another one when the user zooms, or on another screen.
        window()
            .add_event_listener_with_callback("resize", &changed)
            .unwrap_throw();
        let _ = self.resized.set(changed);
    }

    /// The size in pixels of the screen, none while the canvas is hidden.
    fn size(&self) -> [i32; 2] {
        let scale = window().device_pixel_ratio();
        [self.canvas.client_width(), self.canvas.client_height()]
            .map(|side| (f64::from(side) * scale).round() as i32)
    }
    // end: drawing

    // snippet: frames
    /// Has the browser call `draw` with its next picture. It does not while the page is
    /// hidden.
    fn ask(&self) {
        if let Some(draw) = self.draw.get()
            && !self.is_asked.replace(true)
        {
            let draw = draw.as_ref().unchecked_ref();
            window().request_animation_frame(draw).unwrap_throw();
        }
    }

    /// `time` is in milliseconds.
    fn draw(&self, time: f64) {
        self.is_asked.set(false);
        let [width, height] = self.size();
        let last = self.last_picture.take();
        // A canvas with a size asks again.
        if width == 0 || height == 0 {
            return;
        }
        if self.turns.get() {
            self.last_picture.set(Some(time));
            self.ask();
            self.turn_by(30.0 * (time - last.unwrap_or(time)) / 1000.0);
        }
        // To set the size takes a while and empties the canvas, also if it is the same.
        if [self.canvas.width(), self.canvas.height()] != [width as u32, height as u32] {
            self.canvas.set_width(width as u32);
            self.canvas.set_height(height as u32);
        }
        if let Some(painter) = &*self.painter.borrow() {
            painter.draw([width, height], self.angle.get(), self.color.get());
        }
    }
    // end: frames

    fn show(&self, angle: f64) {
        self.angle.set(angle);
        self.ask();
    }

    /// Shows it, and then tells the application, whose state follows.
    fn turn_by(&self, degrees: f64) {
        let angle = (self.angle.get() + degrees).rem_euclid(360.0);
        self.show(angle);
        (self.on_turn)(angle);
    }

    fn take_input(self: &Rc<Self>) {
        on(self, "pointerdown", |own, event: PointerEvent| {
            // The pointer may leave the canvas while it is held.
            let _ = own.canvas.set_pointer_capture(event.pointer_id());
        });
        on(self, "pointermove", |own, event: PointerEvent| {
            if event.buttons() & 1 != 0 {
                own.turn_by(f64::from(event.movement_x()) / 2.0);
            }
        });
        on(self, "keydown", |own, event: KeyboardEvent| {
            let degrees = match event.key().as_str() {
                _ if event.ctrl_key() || event.alt_key() || event.meta_key() => return,
                "ArrowLeft" => -5.0,
                "ArrowRight" => 5.0,
                _ => return,
            };
            event.prevent_default();
            own.turn_by(degrees);
        });
    }
}

// snippet: device
/// The canvas goes with its node, and its context with it. The page itself stays.
impl Drop for Own {
    fn drop(&mut self) {
        if let Some(resized) = self.resized.get() {
            let _ = window().remove_event_listener_with_callback("resize", resized);
        }
    }
}
// end: device
