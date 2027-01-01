//! The canvas of a browser: an element `canvas` that is painted with Canvas 2D, and above it a
//! layer, which is what a screen reader knows: a group of radio buttons, or a picture where
//! there are no parts. Each part is a `button` with the role `radio` that shows nothing but
//! the ring of the focus. All of it is in a shadow root, as the controls of `nativane-web` are,
//! so that the style sheets of the page do not reach it.
//!
//! The pictures of a browser are made in steps: the callbacks of `requestAnimationFrame`, the
//! layout, those of `ResizeObserver`, and then the paint. The pen draws in the first for a
//! choice and a glide, and in the last one before the paint for a new size.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::{Rc, Weak};

use js_sys::Array;
use wasm_bindgen::prelude::*;
use web_sys::{
    CanvasRenderingContext2d, Document, DomRect, Element, Event, EventTarget, FocusOptions,
    HtmlCanvasElement, HtmlElement, KeyboardEvent, MediaQueryList, MutationObserver,
    MutationObserverInit, PointerEvent, ResizeObserver, ResizeObserverEntry, ShadowRoot,
    ShadowRootInit, ShadowRootMode, TransitionEvent, Window,
};

use crate::library::{CanvasShape, Error, Part, ShapeColor};
use crate::platform::Drawing;

/// The element that a NativeHost shows.
pub type Widget = Element;

pub struct View(Rc<Inner>);

struct Inner {
    window: Window,
    document: Document,
    root: HtmlElement,
    /// What is in the element, where the page does not style it.
    shadow: ShadowRoot,
    canvas: HtmlCanvasElement,
    context: CanvasRenderingContext2d,
    /// The group of the parts, or the picture.
    layer: HtmlElement,
    /// Asked for colours.
    probe: HtmlElement,
    /// Tells of another look or font, by the transition that it starts then.
    watched: HtmlElement,
    drawing: RefCell<Weak<Drawing>>,
    shapes: RefCell<Vec<CanvasShape>>,
    /// Those that can be chosen.
    parts: RefCell<Vec<Place>>,
    value: RefCell<String>,
    /// As the last `ResizeObserver` has told it, in CSS pixels.
    size: Cell<Option<[f64; 2]>>,
    /// The size of a drawing with an error before the first one was told.
    tried: Cell<Option<[f64; 2]>>,
    /// Whether a picture has shown a drawing since the canvas came up.
    is_seen: Cell<bool>,
    /// The name of the part that the button of the mouse went down on.
    pressed: RefCell<Option<String>>,
    /// The picture that was asked for, and whether the time of a glide asks for it.
    frame: Cell<Option<i32>>,
    is_timed: Cell<bool>,
    /// What waits for the loop.
    timeout: Cell<Option<i32>>,
    /// The element of the NativeHost, which has the name and says whether it is disabled.
    around: RefCell<Option<Element>>,
    hooks: RefCell<Option<Hooks>>,
}

/// A part that can be chosen.
#[derive(Clone)]
struct Place {
    element: HtmlElement,
    name: String,
    frame: [f64; 4],
}

/// What the browser calls, which ends with the view.
struct Hooks {
    tick: Closure<dyn FnMut()>,
    woken: Closure<dyn FnMut()>,
    sizes: ResizeObserver,
    attributes: MutationObserver,
    _listeners: Vec<Listener>,
    _resolution: Option<Listener>,
    _resized: Closure<dyn FnMut(Array)>,
    _changed: Closure<dyn FnMut(Array)>,
    _focus: Closure<dyn FnMut()>,
}

struct Listener {
    target: EventTarget,
    kind: &'static str,
    call: Closure<dyn FnMut(Event)>,
}

impl Listener {
    fn new(
        target: &EventTarget,
        kind: &'static str,
        inner: &Rc<Inner>,
        mut call: impl FnMut(&Rc<Inner>, Event) + 'static,
    ) -> Result<Listener, Error> {
        let weak = Rc::downgrade(inner);
        let call = Closure::new(move |event| {
            if let Some(inner) = weak.upgrade() {
                call(&inner, event);
            }
        });
        target
            .add_event_listener_with_callback(kind, call.as_ref().unchecked_ref())
            .map_err(failed)?;
        Ok(Listener {
            target: target.clone(),
            kind,
            call,
        })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let call = self.call.as_ref().unchecked_ref();
        // Fails for nothing that was added.
        let _ = self
            .target
            .remove_event_listener_with_callback(self.kind, call);
    }
}

/// Of the browser, which refuses nothing of what is asked here.
fn failed(error: JsValue) -> Error {
    Error::Platform(format!("the browser refuses it: {error:?}"))
}

fn element(document: &Document, name: &str, style: &str) -> Result<HtmlElement, Error> {
    let element = document.create_element(name).map_err(failed)?;
    let element: HtmlElement = element
        .dyn_into()
        .map_err(|_| Error::Platform(format!("no element {name}")))?;
    element.style().set_css_text(style);
    Ok(element)
}

/// What the style of each element inside the canvas starts with, against the style sheet of
/// the browser. That of the page does not reach into the shadow root.
const PLAIN: &str = "position: absolute; display: block; box-sizing: border-box; margin: 0; \
    padding: 0; border: 0; min-width: 0; min-height: 0; max-width: none; max-height: none; \
    pointer-events: none; ";

impl View {
    pub fn new() -> Result<View, Error> {
        let window = web_sys::window().ok_or(Error::Platform("there is no window".into()))?;
        let document = window.document();
        let document = document.ok_or(Error::Platform("there is no document".into()))?;
        // The text runs from left to right, whatever the page does, as in every control.
        let root = element(
            &document,
            "div",
            "display: block; position: relative; box-sizing: border-box; margin: 0; padding: 0; \
             border: 0; overflow: visible; direction: ltr; font: inherit; color: inherit; \
             user-select: none; -webkit-user-select: none",
        )?;
        let canvas = element(&document, "canvas", &format!("{PLAIN} left: 0; top: 0"))?;
        canvas
            .set_attribute("aria-hidden", "true")
            .map_err(failed)?;
        let canvas: HtmlCanvasElement = canvas.unchecked_into();
        let context = canvas.get_context("2d").map_err(failed)?;
        let context = context.and_then(|context| context.dyn_into().ok());
        let context: CanvasRenderingContext2d =
            context.ok_or(Error::Platform("there is no Canvas 2D".into()))?;
        let layer = element(
            &document,
            "div",
            &format!("{PLAIN} left: 0; top: 0; width: 100%; height: 100%"),
        )?;
        layer.set_attribute("role", "img").map_err(failed)?;
        let unseen = "position: absolute; width: 0; height: 0; overflow: hidden; \
                      visibility: hidden; forced-color-adjust: none;";
        let probe = element(
            &document,
            "span",
            &format!("{unseen} transition: none !important"),
        )?;
        let watched = element(
            &document,
            "span",
            &format!(
                "{unseen} color: light-dark(#000, #fff); \
                 transition: color 1ms, font-size 1ms !important"
            ),
        )?;
        let open = ShadowRootInit::new(ShadowRootMode::Open);
        let shadow = root.attach_shadow(&open).map_err(failed)?;
        for child in [canvas.unchecked_ref(), &layer, &probe, &watched] {
            shadow.append_child(child).map_err(failed)?;
        }
        let inner = Rc::new(Inner {
            window,
            document,
            root,
            shadow,
            canvas,
            context,
            layer,
            probe,
            watched,
            drawing: RefCell::default(),
            shapes: RefCell::default(),
            parts: RefCell::default(),
            value: RefCell::default(),
            size: Cell::default(),
            tried: Cell::default(),
            is_seen: Cell::default(),
            pressed: RefCell::default(),
            frame: Cell::default(),
            is_timed: Cell::default(),
            timeout: Cell::default(),
            around: RefCell::default(),
            hooks: RefCell::default(),
        });
        let hooks = Inner::hooks(&inner)?;
        inner.hooks.replace(Some(hooks));
        Ok(View(inner))
    }

    pub(crate) fn connect(&self, drawing: Weak<Drawing>) {
        self.0.drawing.replace(drawing);
    }

    pub fn widget(&self) -> Widget {
        self.0.root.clone().into()
    }

    /// No other language runs in the browser.
    pub fn address(&self) -> *mut c_void {
        std::ptr::null_mut()
    }

    /// Shows another drawing.
    pub fn show(&self, shapes: Vec<CanvasShape>, parts: Vec<Part>, value: &str) {
        self.0.tried.take();
        self.0.shapes.replace(shapes);
        self.0.set_parts(parts, value);
        self.0.paint();
        // The next picture shows it, so what comes after may glide. A drawing before the
        // first layout is in none yet.
        if self.0.size.get().is_some() && self.0.is_laid_out() {
            self.0.is_seen.set(true);
        }
    }

    /// There was a drawing for this size with an error.
    pub fn tried(&self, size: [f64; 2]) {
        if self.0.size.get().is_none() {
            self.0.tried.set(Some(size));
        }
    }

    /// Shows which part is chosen, as far as the drawing does not.
    pub fn choose(&self, value: &str) {
        self.0.set_value(value);
        // Where the focus in the canvas is.
        if self.0.focused().is_some() && self.0.chosen().is_some() {
            self.0.take_focus();
        }
    }

    /// Has the pen draw before the next picture.
    pub fn draw_later(&self) -> bool {
        self.0.draw_later();
        true
    }

    /// Has the loop tell what waits to be told.
    pub fn wake_later(&self) {
        self.0.wake_later();
    }

    /// That of the last picture, or else that of the layout, which is nothing while the page
    /// does not show the element.
    pub fn size(&self) -> [f64; 2] {
        self.0.size_now()
    }

    pub fn time(&self) -> f64 {
        let clock = self.0.window.performance();
        clock.map_or(0.0, |clock| clock.now() / 1e3)
    }

    pub fn is_animated(&self) -> bool {
        // Before the first picture there is nothing that could move.
        self.0.is_seen.get() && !self.0.matches(REDUCED_MOTION) && self.0.is_in_view()
    }

    /// Tells the drawing when the next picture comes.
    pub fn animate(&self) {
        if !self.0.is_in_view() {
            // None shows it.
            if let Some(drawing) = self.0.drawing() {
                drawing.set_due();
                self.0.wake_later();
            }
            return;
        }
        self.0.is_timed.set(true);
        self.0.request_frame();
    }

    pub fn measure(&self, text: &str, size: f64) -> [f64; 2] {
        let font = self.0.font(size);
        self.0.context.set_font(&font.css);
        let lines = text.split('\n').map(|line| self.0.line(line, &font));
        let (mut width, mut height) = (0.0_f64, 0.0);
        for line in lines {
            width = width.max(line.width);
            height += line.height;
        }
        [width, height]
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        if let Some(frame) = self.frame.take() {
            // Fails for nothing that was asked for.
            let _ = self.window.cancel_animation_frame(frame);
        }
        if let Some(timeout) = self.timeout.take() {
            self.window.clear_timeout_with_handle(timeout);
        }
        if let Some(hooks) = self.hooks.take() {
            hooks.sizes.disconnect();
            hooks.attributes.disconnect();
        }
        // It may stay in the page a moment longer.
        let _ = js_sys::Reflect::delete_property(&self.root, &"focus".into());
    }
}

const REDUCED_MOTION: &str = "(prefers-reduced-motion: reduce)";
const DARK: &str = "(prefers-color-scheme: dark)";
const FORCED: &str = "(forced-colors: active)";

impl Inner {
    fn hooks(inner: &Rc<Inner>) -> Result<Hooks, Error> {
        let weak = Rc::downgrade(inner);
        let call = move |act: fn(&Rc<Inner>)| {
            let weak = weak.clone();
            move || {
                if let Some(inner) = weak.upgrade() {
                    act(&inner);
                }
            }
        };
        let tick = Closure::new(call(Inner::ticked));
        let woken = Closure::new(call(Inner::woken));

        let weak = Rc::downgrade(inner);
        let resized = Closure::<dyn FnMut(Array)>::new(move |entries: Array| {
            let entry = entries.pop().dyn_into::<ResizeObserverEntry>();
            if let (Some(inner), Ok(entry)) = (weak.upgrade(), entry) {
                let room = entry.content_rect();
                inner.resized([room.width(), room.height()]);
            }
        });
        let sizes = ResizeObserver::new(resized.as_ref().unchecked_ref()).map_err(failed)?;
        sizes.observe(&inner.root);

        let weak = Rc::downgrade(inner);
        let changed = Closure::<dyn FnMut(Array)>::new(move |_: Array| {
            if let Some(inner) = weak.upgrade() {
                // What the pointer has begun ends with a canvas that is disabled.
                if inner.is_disabled() {
                    inner.pressed.take();
                }
                inner.paint();
            }
        });
        let attributes = MutationObserver::new(changed.as_ref().unchecked_ref()).map_err(failed)?;

        // A NativeHost gives the focus with this method, maybe before there was a picture,
        // and only a drawing says what takes it.
        let focus = Closure::new(call(|inner| {
            if let Some(drawing) = inner.drawing() {
                drawing.draw_first();
            }
            inner.take_focus();
        }));
        js_sys::Reflect::set(&inner.root, &"focus".into(), focus.as_ref()).map_err(failed)?;

        let root: &EventTarget = &inner.root;
        let layer: &EventTarget = &inner.layer;
        let mut listeners = vec![
            Listener::new(root, "pointerdown", inner, Inner::press)?,
            Listener::new(root, "pointerup", inner, Inner::release)?,
            Listener::new(root, "pointercancel", inner, |inner, _| {
                inner.pressed.take();
            })?,
            // The focus stays where it is, and nothing is selected.
            Listener::new(root, "mousedown", inner, |_, event| event.prevent_default())?,
            Listener::new(layer, "click", inner, Inner::click)?,
            Listener::new(layer, "keydown", inner, Inner::key)?,
            Listener::new(layer, "focusin", inner, |inner, _| {
                inner.set_tab_stop(inner.focused());
            })?,
            Listener::new(layer, "focusout", inner, |inner, _| {
                inner.set_tab_stop(None);
            })?,
            Listener::new(&inner.watched, "transitionrun", inner, |inner, event| {
                let event = event.dyn_into::<TransitionEvent>();
                // Another font is another size of the texts, so the pen has to see it.
                match event.is_ok_and(|event| event.property_name() == "font-size") {
                    true => inner.outdate(),
                    false => inner.paint(),
                }
            })?,
            Listener::new(&inner.document, "visibilitychange", inner, |inner, _| {
                inner.hide();
            })?,
            Listener::new(&inner.document.fonts(), "loadingdone", inner, |inner, _| {
                inner.outdate();
            })?,
        ];
        for query in [DARK, FORCED] {
            if let Some(query) = inner.query(query) {
                listeners.push(Listener::new(&query, "change", inner, |inner, _| {
                    inner.paint();
                })?);
            }
        }
        Ok(Hooks {
            tick,
            woken,
            sizes,
            attributes,
            _listeners: listeners,
            _resolution: Inner::resolution(inner)?,
            _resized: resized,
            _changed: changed,
            _focus: focus,
        })
    }

    /// Hears of the next change of the pixels of the screen, such as by a zoom, which leaves
    /// the size in CSS pixels as it is.
    fn resolution(inner: &Rc<Inner>) -> Result<Option<Listener>, Error> {
        let now = inner.window.device_pixel_ratio();
        let Some(query) = inner.query(&format!("(resolution: {now}dppx)")) else {
            return Ok(None);
        };
        let listener = Listener::new(&query, "change", inner, |inner, _| {
            let next = Inner::resolution(inner).ok().flatten();
            // The one that runs may end here: it is not used again.
            let before = inner
                .hooks
                .borrow_mut()
                .as_mut()
                .map(|hooks| std::mem::replace(&mut hooks._resolution, next));
            inner.paint();
            drop(before);
        })?;
        Ok(Some(listener))
    }

    fn query(&self, query: &str) -> Option<MediaQueryList> {
        self.window.match_media(query).ok().flatten()
    }

    fn matches(&self, query: &str) -> bool {
        self.query(query).is_some_and(|query| query.matches())
    }

    fn drawing(&self) -> Option<Rc<Drawing>> {
        self.drawing.borrow().upgrade()
    }

    /// Another drawing is needed, for the next picture.
    fn outdate(&self) {
        if let Some(drawing) = self.drawing() {
            drawing.set_outdated();
            self.draw_later();
        }
    }

    /// Whether the page lays it out.
    fn is_laid_out(&self) -> bool {
        self.root.get_client_rects().length() > 0
    }

    fn draw_later(&self) {
        match !self.document.hidden() && self.is_laid_out() {
            true => self.request_frame(),
            false => self.wake_later(),
        }
    }

    fn request_frame(&self) {
        if self.frame.get().is_some() {
            return;
        }
        if let Some(hooks) = &*self.hooks.borrow() {
            let tick = hooks.tick.as_ref().unchecked_ref();
            self.frame
                .set(self.window.request_animation_frame(tick).ok());
        }
    }

    /// The next picture is about to be made.
    fn ticked(self: &Rc<Inner>) {
        self.frame.take();
        if let Some(drawing) = self.drawing() {
            if self.is_timed.take() {
                drawing.set_due();
            }
            drawing.tell_change();
            drawing.draw();
        }
    }

    fn wake_later(&self) {
        if self.timeout.get().is_some() {
            return;
        }
        if let Some(hooks) = &*self.hooks.borrow() {
            let woken = hooks.woken.as_ref().unchecked_ref();
            let timeout = self
                .window
                .set_timeout_with_callback_and_timeout_and_arguments_0(woken, 0);
            self.timeout.set(timeout.ok());
        }
    }

    fn woken(self: &Rc<Inner>) {
        self.timeout.take();
        if let Some(drawing) = self.drawing() {
            drawing.tell_change();
            match !self.document.hidden() && self.is_laid_out() {
                true if drawing.is_due() => self.request_frame(),
                true => {}
                false => drawing.draw(),
            }
        }
    }

    /// The page cannot be seen: no picture comes, so what waits for one gets its end now.
    fn hide(&self) {
        if !self.document.hidden() {
            return;
        }
        if let Some(frame) = self.frame.take() {
            let _ = self.window.cancel_animation_frame(frame);
            if let Some(drawing) = self.drawing() {
                if self.is_timed.take() {
                    drawing.set_due();
                }
                self.wake_later();
            }
        }
    }

    /// The browser has laid out the page, and paints it next.
    fn resized(self: &Rc<Inner>, size: [f64; 2]) {
        if !self.is_laid_out() {
            // It keeps its size for a drawing while the page does not show it.
            self.is_seen.set(false);
            return;
        }
        let before = self.size.replace(Some(size));
        // The layout of the browser counts in 64ths of a pixel.
        let is_near = |one: f64, other: f64| (one - other).abs() < 1.0;
        let is_tried = self
            .tried
            .take()
            .is_some_and(|[wide, high]| is_near(wide, size[0]) && is_near(high, size[1]));
        if let Some(drawing) = self.drawing() {
            if before != Some(size) && !is_tried {
                drawing.set_outdated();
            }
            drawing.tell_change();
            drawing.draw();
            self.paint();
            self.is_seen.set(drawing.is_drawn());
        }
    }

    fn size_now(&self) -> [f64; 2] {
        self.size.get().unwrap_or_else(|| {
            let size = [self.root.offset_width(), self.root.offset_height()];
            size.map(f64::from)
        })
    }

    /// Whether the user could see something of it.
    fn is_in_view(&self) -> bool {
        let computed = |element: &Element, property: &str| {
            let style = self.window.get_computed_style(element).ok().flatten();
            style.and_then(|style| style.get_property_value(property).ok())
        };
        if self.document.hidden()
            || !self.is_laid_out()
            || computed(&self.root, "visibility").as_deref() == Some("hidden")
        {
            return false;
        }
        let room = self.root.get_bounding_client_rect();
        let page = self.document.document_element();
        let (width, height) =
            page.map_or((0, 0), |page| (page.client_width(), page.client_height()));
        let mut seen = [
            room.left().max(0.0),
            room.top().max(0.0),
            room.right().min(f64::from(width)),
            room.bottom().min(f64::from(height)),
        ];
        let mut around = above(&self.root);
        while let Some(element) = around {
            around = above(&element);
            // That of the root and of the body is the one of the window.
            if around.is_none() || Some(&element) == self.document.body().as_deref() {
                continue;
            }
            // Such as the view of a ScrollView.
            let overflow = computed(&element, "overflow");
            if overflow.is_some_and(|overflow| overflow != "visible") {
                let frame = element.get_bounding_client_rect();
                seen = [
                    seen[0].max(frame.left()),
                    seen[1].max(frame.top()),
                    seen[2].min(frame.right()),
                    seen[3].min(frame.bottom()),
                ];
            }
        }
        seen[2] > seen[0] && seen[3] > seen[1]
    }

    /// Takes the name and the state of the NativeHost that the element is in.
    fn look_around(&self) {
        let around = self
            .root
            .assigned_slot()
            .and_then(|slot| slot.parent_element());
        if let Some(around) = &around
            && self.around.borrow().as_ref() != Some(around)
            && let Some(hooks) = &*self.hooks.borrow()
        {
            let init = MutationObserverInit::new();
            init.set_attributes(true);
            hooks.attributes.disconnect();
            // Fails only for options that say nothing.
            let _ = hooks.attributes.observe_with_options(around, &init);
            self.around.replace(Some(around.clone()));
        }
        let around = self.around.borrow();
        let label = around
            .as_ref()
            .and_then(|around| around.get_attribute("aria-label"));
        // Cannot fail for a valid name.
        let _ = match label {
            Some(label) => self.layer.set_attribute("aria-label", &label),
            None => self.layer.remove_attribute("aria-label"),
        };
    }

    fn is_disabled(&self) -> bool {
        let around = self.around.borrow();
        around
            .as_ref()
            .is_some_and(|around| around.has_attribute("inert"))
    }

    // The parts.

    fn places(&self) -> Vec<Place> {
        // A copy, as a change of the focus calls back at once.
        self.parts.borrow().clone()
    }

    fn set_parts(self: &Rc<Inner>, parts: Vec<Part>, value: &str) {
        let before = self.places();
        let had_focus = self.focused().is_some();
        let is_same = before.len() == parts.len()
            && before
                .iter()
                .zip(&parts)
                .all(|(place, part)| place.name == part.name);
        let role = match parts.is_empty() {
            true => "img",
            false => "radiogroup",
        };
        // Cannot fail for a valid name.
        let _ = self.layer.set_attribute("role", role);
        let count = parts.len();
        let mut places = Vec::with_capacity(count);
        for (at, part) in parts.into_iter().enumerate() {
            let element = match before.get(at) {
                Some(place) => place.element.clone(),
                None => match self.new_part() {
                    Ok(element) => element,
                    Err(_) => break,
                },
            };
            let [x, y, width, height] = [part.x, part.y, part.width, part.height];
            let _ = element.set_attribute("aria-label", &part.text);
            let _ = element.set_attribute("aria-posinset", &(at + 1).to_string());
            let _ = element.set_attribute("aria-setsize", &count.to_string());
            places.push(Place {
                element,
                name: part.name,
                frame: [x, y, width, height],
            });
        }
        let superfluous = before.into_iter().skip(places.len());
        self.parts.replace(places);
        self.set_value(value);
        // It stays in the canvas: on the chosen part, or on the first one.
        if had_focus && !is_same {
            self.take_focus();
        }
        for place in superfluous {
            place.element.remove();
        }
    }

    /// Puts the box of each part in its place, cut to a canvas of this size: what sticks out
    /// would give the page something to scroll to. The ring of the focus is an outline, which
    /// takes no room.
    fn place_parts(&self, [wide, high]: [f64; 2]) {
        for place in self.places() {
            let [x, y, width, height] = place.frame;
            let [left, right] = [x, x + width].map(|one| one.clamp(0.0, wide));
            let [top, bottom] = [y, y + height].map(|one| one.clamp(0.0, high));
            let style = place.element.style();
            for (property, length) in [
                ("left", left),
                ("top", top),
                ("width", right - left),
                ("height", bottom - top),
            ] {
                // Cannot fail for a length.
                let _ = style.set_property(property, &format!("{length}px"));
            }
        }
    }

    fn new_part(&self) -> Result<HtmlElement, Error> {
        let part = element(
            &self.document,
            "button",
            &format!("{PLAIN} appearance: none; background: transparent; outline-offset: 2px"),
        )?;
        part.set_attribute("type", "button").map_err(failed)?;
        part.set_attribute("role", "radio").map_err(failed)?;
        self.layer.append_child(&part).map_err(failed)?;
        Ok(part)
    }

    fn set_value(&self, value: &str) {
        value.clone_into(&mut self.value.borrow_mut());
        for place in self.places() {
            let is_chosen = if place.name == value { "true" } else { "false" };
            let _ = place.element.set_attribute("aria-checked", is_chosen);
        }
        self.set_tab_stop(self.focused());
    }

    fn chosen(&self) -> Option<usize> {
        let value = self.value.borrow();
        self.parts
            .borrow()
            .iter()
            .position(|place| place.name == *value)
    }

    /// Where the keyboard focus is among the parts.
    fn focused(&self) -> Option<usize> {
        let active = self.shadow.active_element()?;
        self.parts
            .borrow()
            .iter()
            .position(|place| *place.element == active)
    }

    /// Makes one part the only Tab stop: the one with the focus, else the chosen one, else
    /// the first.
    fn set_tab_stop(&self, focused: Option<usize>) {
        let stop = focused.or_else(|| self.chosen()).unwrap_or(0);
        for (at, place) in self.places().into_iter().enumerate() {
            place.element.set_tab_index(if at == stop { 0 } else { -1 });
        }
    }

    /// Gives the focus to the part at this place, with its ring unless the pointer is why,
    /// as with a radio button. Else the browser decides.
    fn focus_at(&self, at: usize, may_ring: bool) {
        let part = self.parts.borrow().get(at).map(|p| p.element.clone());
        if let Some(part) = part {
            self.set_tab_stop(Some(at));
            let options = FocusOptions::new();
            if !may_ring {
                // Cannot fail for an object. `web_sys` has no setter for it.
                let _ = js_sys::Reflect::set(&options, &"focusVisible".into(), &false.into());
            }
            // Fails only if code of the page throws.
            let _ = part.focus_with_options(&options);
        }
    }

    /// Gives the focus to the part that Tab goes to: the chosen one, or else the first.
    fn take_focus(&self) {
        self.focus_at(self.chosen().unwrap_or(0), true);
    }

    /// The user chooses a part.
    fn choose(&self, name: &str) {
        if let Some(drawing) = self.drawing() {
            drawing.choose(name);
        }
    }

    /// How much larger than its layout has it CSS `zoom` or `transform` show the canvas,
    /// across and down, as the List of `nativane-web` asks for its own.
    fn scale(&self, shown: &DomRect) -> (f64, f64) {
        let style = self.window.get_computed_style(&self.root).ok().flatten();
        // With all decimals, as `offsetWidth` has none.
        let by = |property: &str, shown: f64| {
            let value = style
                .as_ref()
                .and_then(|style| style.get_property_value(property).ok());
            let laid_out = value.and_then(|value| value.strip_suffix("px")?.parse::<f64>().ok());
            match laid_out {
                Some(laid_out) if laid_out > 0.0 && shown > 0.0 => shown / laid_out,
                _ => 1.0,
            }
        };
        (by("width", shown.width()), by("height", shown.height()))
    }

    /// The uppermost part under the pointer, which may be beyond the canvas while its button
    /// is held. There is none then.
    fn part_at(&self, event: &PointerEvent) -> Option<(usize, String)> {
        // The pointer is in the pixels of the screen, and the frames of the parts are in
        // those of the layout.
        let room = self.root.get_bounding_client_rect();
        let (across, down) = self.scale(&room);
        let x = (f64::from(event.client_x()) - room.left()) / across;
        let y = (f64::from(event.client_y()) - room.top()) / down;
        let is_within = |place: f64, length: f64| (0.0..length).contains(&place);
        if !is_within(x, room.width() / across) || !is_within(y, room.height() / down) {
            return None;
        }
        let parts = self.parts.borrow();
        let is_there = |(_, place): &(usize, &Place)| {
            let [left, top, width, height] = place.frame;
            (left..left + width).contains(&x) && (top..top + height).contains(&y)
        };
        let part = parts.iter().enumerate().rev().find(is_there);
        part.map(|(at, place)| (at, place.name.clone()))
    }

    fn press(self: &Rc<Inner>, event: Event) {
        let Ok(event) = event.dyn_into::<PointerEvent>() else {
            return;
        };
        if event.button() != 0 {
            return;
        }
        // Fails for a pointer that is gone already.
        let _ = self.root.set_pointer_capture(event.pointer_id());
        self.pressed
            .replace(self.part_at(&event).map(|(_, name)| name));
    }

    fn release(self: &Rc<Inner>, event: Event) {
        let Ok(event) = event.dyn_into::<PointerEvent>() else {
            return;
        };
        if event.button() != 0 {
            return;
        }
        // As a button: with the pointer still on it. The parts may have moved meanwhile, and
        // the name that was pressed is what counts.
        let pressed = self.pressed.take();
        if let Some((at, name)) = self.part_at(&event)
            && pressed.as_ref() == Some(&name)
        {
            self.focus_at(at, false);
            self.choose(&name);
        }
    }

    /// Space, or a screen reader: the pointer never gets to a part.
    fn click(self: &Rc<Inner>, event: Event) {
        let target = event.target().and_then(|t| t.dyn_into::<Element>().ok());
        let places = self.places();
        let at = places
            .iter()
            .position(|place| Some(&*place.element) == target.as_ref());
        if let Some(at) = at {
            self.focus_at(at, true);
            self.choose(&places[at].name);
        }
    }

    /// The arrow keys, as in a RadioGroup of a browser: they go around, also with Shift.
    /// With another modifier they are the page's or the browser's.
    fn key(self: &Rc<Inner>, event: Event) {
        let Ok(key) = event.dyn_into::<KeyboardEvent>() else {
            return;
        };
        if key.key() == "Enter" {
            // No click of a button, and the NativeHost keeps it from the primary one.
            key.prevent_default();
            return;
        }
        let step = match key.key().as_str() {
            "ArrowLeft" | "ArrowUp" => -1,
            "ArrowRight" | "ArrowDown" => 1,
            _ => return,
        };
        let places = self.places();
        let is_other = key.alt_key() || key.ctrl_key() || key.meta_key();
        let Some(at) = self.focused().filter(|_| !is_other) else {
            return;
        };
        key.prevent_default();
        let next = (at as isize + step).rem_euclid(places.len() as isize) as usize;
        self.focus_at(next, true);
        self.choose(&places[next].name);
    }

    // The picture.

    /// Paints the drawing as large as the element is now, with as many pixels as the screen
    /// has.
    fn paint(&self) {
        self.look_around();
        let [width, height] = self.size_now();
        self.place_parts([width, height]);
        let palette = self.palette();
        let shapes = self.shapes.borrow();
        let texts: Vec<_> = shapes
            .iter()
            .map(|shape| match shape {
                CanvasShape::Text { at, size, text, .. } => Some(self.text(*at, *size, text)),
                _ => None,
            })
            .collect();
        let whole = [0.0, 0.0, width, height];
        let seen: Vec<_> = texts
            .iter()
            .map(|text| text.as_ref().and_then(|text| text.around(width, height)))
            .collect();
        // What the element needs beyond the canvas for the letters of its texts.
        let mut edges = whole;
        for wider in seen.iter().flatten() {
            edges = [
                edges[0].min(wider[0]),
                edges[1].min(wider[1]),
                edges[2].max(wider[2]),
                edges[3].max(wider[3]),
            ];
        }
        let scale = self.window.device_pixel_ratio();
        // Whole pixels of the screen, so that the drawing starts on one as the element does.
        let left = (-edges[0] * scale).ceil();
        let top = (-edges[1] * scale).ceil();
        let pixels = [
            (left + edges[2] * scale).round().max(0.0) as u32,
            (top + edges[3] * scale).round().max(0.0) as u32,
        ];
        if [self.canvas.width(), self.canvas.height()] != pixels {
            self.canvas.set_width(pixels[0]);
            self.canvas.set_height(pixels[1]);
        }
        let style = self.canvas.style();
        for (property, length) in [
            ("left", -left),
            ("top", -top),
            ("width", f64::from(pixels[0])),
            ("height", f64::from(pixels[1])),
        ] {
            let _ = style.set_property(property, &format!("{}px", length / scale));
        }
        // As much as the text of a Label fades. With forced colours it is grey instead.
        let fades = self.is_disabled() && !palette.is_forced;
        let _ = style.set_property("opacity", if fades { "0.5" } else { "1" });
        let context = &self.context;
        // Cannot fail for numbers that are finite.
        let _ = context.set_transform(1.0, 0.0, 0.0, 1.0, 0.0, 0.0);
        context.clear_rect(0.0, 0.0, f64::from(pixels[0]), f64::from(pixels[1]));
        let _ = context.set_transform(scale, 0.0, 0.0, scale, left, top);
        for ((shape, text), wider) in shapes.iter().zip(&texts).zip(&seen) {
            context.save();
            let [x, y, right, bottom] = wider.unwrap_or(whole);
            context.begin_path();
            context.rect(x, y, (right - x).max(0.0), (bottom - y).max(0.0));
            context.clip();
            self.shape(shape, text.as_ref(), &palette);
            context.restore();
        }
    }

    fn shape(&self, shape: &CanvasShape, text: Option<&Text>, palette: &Palette) {
        let context = &self.context;
        let paint = |color: [ShapeColor; 2], opacity: f64| {
            let (color, alpha) = palette.color(color);
            context.set_fill_style_str(&color);
            context.set_stroke_style_str(&color);
            context.set_global_alpha(alpha * opacity.clamp(0.0, 1.0));
        };
        match *shape {
            CanvasShape::Rect {
                color,
                opacity,
                width,
                frame,
            } => {
                paint(color, opacity);
                self.rounded(width, frame, 0.0);
            }
            CanvasShape::RoundRect {
                color,
                opacity,
                width,
                frame,
                radius,
            } => {
                paint(color, opacity);
                self.rounded(width, frame, radius);
            }
            CanvasShape::Circle {
                color,
                opacity,
                width,
                center: [x, y],
                radius,
            } => {
                paint(color, opacity);
                let frame = [x - radius, y - radius, 2.0 * radius, 2.0 * radius];
                self.rounded(width, frame, radius);
            }
            CanvasShape::Polyline {
                color,
                opacity,
                width,
                ref points,
            } => {
                paint(color, opacity);
                self.lines(width, points, false);
            }
            CanvasShape::Polygon {
                color,
                opacity,
                width,
                ref points,
            } => {
                paint(color, opacity);
                self.lines(width, points, true);
            }
            CanvasShape::Text {
                color,
                opacity,
                width,
                ..
            } => {
                let Some(text) = text else { return };
                // What is behind has the one grey too, so the text gets a ground of its own,
                // as the browser gives the texts of a page with forced colours.
                if width != 0.0 && opacity > 0.0 && palette.hides(color) {
                    let [left, top, right, bottom] = text.room;
                    context.set_fill_style_str(&palette.roles[3].0);
                    context.fill_rect(left, top, right - left, bottom - top);
                }
                paint(color, opacity);
                context.set_font(&text.font);
                context.set_line_join("round");
                context.set_line_width(width);
                for (line, x, baseline) in &text.lines {
                    // Cannot fail for numbers that are finite.
                    if width < 0.0 {
                        let _ = context.fill_text(line, *x, *baseline);
                    } else if width > 0.0 {
                        let _ = context.stroke_text(line, *x, *baseline);
                    }
                }
            }
            CanvasShape::Part { .. } => {}
        }
    }

    /// A rectangle, whose corners may be so round that it is a circle.
    fn rounded(&self, line: f64, [x, y, width, height]: [f64; 4], radius: f64) {
        if width < 0.0 || height < 0.0 || radius < 0.0 {
            return;
        }
        let context = &self.context;
        let radius = radius.min(width.min(height) / 2.0);
        context.begin_path();
        if radius > 0.0 {
            // Cannot fail for a radius that is not below 0.
            let _ = context.round_rect_with_f64(x, y, width, height, radius);
        } else {
            context.rect(x, y, width, height);
        }
        self.fill_or_stroke(line);
    }

    fn lines(&self, line: f64, points: &[[f64; 2]], is_closed: bool) {
        let context = &self.context;
        context.begin_path();
        for (at, [x, y]) in points.iter().enumerate() {
            match at {
                0 => context.move_to(*x, *y),
                _ => context.line_to(*x, *y),
            }
        }
        if is_closed && !points.is_empty() {
            context.close_path();
        }
        context.set_line_join("round");
        self.fill_or_stroke(line);
    }

    fn fill_or_stroke(&self, line: f64) {
        if line < 0.0 {
            self.context.fill();
        } else if line > 0.0 {
            // A width of 0 would leave the one before.
            self.context.set_line_width(line);
            self.context.stroke();
        }
    }

    // Texts.

    /// The font of a Label, or another size of it.
    fn font(&self, size: f64) -> Font {
        let style = self.window.get_computed_style(&self.root).ok().flatten();
        let get = |property: &str, otherwise: &str| {
            let value = style
                .as_ref()
                .and_then(|style| style.get_property_value(property).ok());
            value
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| otherwise.to_owned())
        };
        let pixels = |text: String| text.strip_suffix("px").and_then(|n| n.parse::<f64>().ok());
        let (size, line) = match size > 0.0 {
            true => (size, None),
            false => (
                pixels(get("font-size", "14px")).unwrap_or(14.0),
                pixels(get("line-height", "20px")),
            ),
        };
        let [slant, weight] = [get("font-style", "normal"), get("font-weight", "400")];
        let family = get("font-family", "system-ui, sans-serif");
        Font {
            css: format!("{slant} {weight} {size}px {family}"),
            line,
        }
    }

    /// One line in the font that the context has.
    fn line(&self, line: &str, font: &Font) -> Line {
        let Ok(metrics) = self.context.measure_text(line) else {
            return Line::default();
        };
        let (ascent, descent) = (
            metrics.font_bounding_box_ascent(),
            metrics.font_bounding_box_descent(),
        );
        let height = font.line.unwrap_or(ascent + descent);
        Line {
            width: metrics.width(),
            height,
            // In the middle of its line, as CSS has it.
            baseline: (height - ascent - descent) / 2.0 + ascent,
            ink: [
                -metrics.actual_bounding_box_left(),
                -metrics.actual_bounding_box_ascent(),
                metrics.actual_bounding_box_right(),
                metrics.actual_bounding_box_descent(),
            ],
        }
    }

    /// A text whose upper left corner is there.
    fn text(&self, [x, y]: [f64; 2], size: f64, text: &str) -> Text {
        let font = self.font(size);
        self.context.set_font(&font.css);
        let mut all = Text {
            font: font.css.clone(),
            lines: Vec::new(),
            room: [x, y, x, y],
            ink: [x, y, x, y],
        };
        for words in text.split('\n') {
            let line = self.line(words, &font);
            let top = all.room[3];
            let baseline = top + line.baseline;
            all.room[2] = all.room[2].max(x + line.width);
            all.room[3] = top + line.height;
            all.ink = [
                all.ink[0].min(x + line.ink[0]),
                all.ink[1].min(baseline + line.ink[1]),
                all.ink[2].max(x + line.ink[2]),
                all.ink[3].max(baseline + line.ink[3]),
            ];
            all.lines.push((words.to_owned(), x, baseline));
        }
        all
    }

    // Colours.

    /// What the browser makes of a colour.
    fn computed(&self, color: &str) -> String {
        let _ = self.probe.style().set_property("color", color);
        let style = self.window.get_computed_style(&self.probe).ok().flatten();
        let color = style.and_then(|style| style.get_property_value("color").ok());
        color.unwrap_or_default()
    }

    /// The colours of the present look.
    fn palette(&self) -> Palette {
        let is_forced = self.matches(FORCED);
        let text = self.computed("CanvasText");
        let is_dark = is_light(&text);
        let background = self.computed("Canvas");
        // Those of the controls of `nativane-web`.
        let mut roles = [
            (if is_dark { "#99c8ff" } else { "#0067d8" }.to_owned(), 1.0),
            (text.clone(), 1.0),
            // As the class `dim-label` of GTK.
            (text.clone(), 0.55),
            (background, 1.0),
            (if is_dark { "#fff3" } else { "#0003" }.to_owned(), 1.0),
        ];
        if is_forced {
            let highlight = self.computed("Highlight");
            let grey = self.computed("GrayText");
            roles = [
                (highlight, 1.0),
                roles[1].clone(),
                (grey, 1.0),
                roles[3].clone(),
                (text, 1.0),
            ];
        }
        let grey = (is_forced && self.is_disabled()).then(|| self.computed("GrayText"));
        Palette {
            is_dark,
            is_forced,
            roles,
            grey,
        }
    }
}

/// What an element is shown in.
fn above(element: &Element) -> Option<Element> {
    if let Some(slot) = element.assigned_slot() {
        return Some(slot.into());
    }
    element.parent_element().or_else(|| {
        let root = element.parent_node()?.dyn_into::<ShadowRoot>().ok()?;
        Some(root.host())
    })
}

struct Font {
    css: String,
    /// The height of a line, if it is not that of the font.
    line: Option<f64>,
}

#[derive(Default)]
struct Line {
    width: f64,
    height: f64,
    baseline: f64,
    /// Where the letters are, from the start of the baseline.
    ink: [f64; 4],
}

/// A text in its place.
struct Text {
    font: String,
    /// The words of each line and the start of its baseline.
    lines: Vec<(String, f64, f64)>,
    /// The left, upper, right and lower edge of its room and of its letters.
    room: [f64; 4],
    ink: [f64; 4],
}

impl Text {
    /// What is seen of it in a canvas of this size, if that is more than the canvas. A letter
    /// may be larger than the room that it has in its line: a J begins before it. A Label
    /// shows that, and so does the canvas, on each side where the text itself is inside.
    fn around(&self, width: f64, height: f64) -> Option<[f64; 4]> {
        let (ink, room) = (self.ink, self.room);
        let is_inside = |far: f64, end: f64| far <= end + 1.0 / 64.0;
        // One more pixel for the smooth edge.
        let before = |at: usize| match room[at] >= 0.0 && ink[at] < 0.0 {
            true => ink[at].floor() - 1.0,
            false => 0.0,
        };
        let after = |at: usize, end: f64| match is_inside(room[at], end) && ink[at] > end {
            true => ink[at].ceil() + 1.0,
            false => end,
        };
        let edges = [before(0), before(1), after(2, width), after(3, height)];
        (edges != [0.0, 0.0, width, height]).then_some(edges)
    }
}

/// The number of the role `background`.
const BACKGROUND: u32 = 4;

/// The colours of one picture.
struct Palette {
    is_dark: bool,
    is_forced: bool,
    /// Accent, text, muted, background and separator, each with its opacity.
    roles: [(String, f64); 5],
    /// What everything but the background has, if it has one colour only.
    grey: Option<String>,
}

impl Palette {
    /// Whether this colour is the grey that everything has.
    fn hides(&self, color: [ShapeColor; 2]) -> bool {
        self.grey.is_some() && !matches!(self.one(color), ShapeColor::Role(BACKGROUND))
    }

    /// That of the look.
    fn one(&self, [light, dark]: [ShapeColor; 2]) -> ShapeColor {
        if self.is_dark { dark } else { light }
    }

    fn color(&self, color: [ShapeColor; 2]) -> (String, f64) {
        if let Some(grey) = self.grey.as_ref().filter(|_| self.hides(color)) {
            return (grey.clone(), 1.0);
        }
        match self.one(color) {
            // The drawing was refused if there is no such role.
            ShapeColor::Role(role) => {
                let role = self.roles.get(role.saturating_sub(1) as usize);
                role.cloned().unwrap_or_default()
            }
            ShapeColor::Rgba(code) => (format!("#{code:08x}"), 1.0),
        }
    }
}

/// Whether a colour as the browser writes it, `rgb(r, g, b)`, is a light one.
fn is_light(color: &str) -> bool {
    let mut parts = color
        .split(|c: char| !c.is_ascii_digit() && c != '.')
        .filter_map(|part| part.parse::<f64>().ok());
    let mut next = || parts.next().unwrap_or(0.0);
    0.299 * next() + 0.587 * next() + 0.114 * next() > 127.0
}
