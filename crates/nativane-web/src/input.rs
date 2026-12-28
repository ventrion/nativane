//! From DOM events to input events.

use std::cell::{Cell, RefCell};
use std::mem;
use std::rc::Rc;

use nativane_core::{InputEvent, InputSink, NodeId, Scale, SliderMove, Value};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{Event, EventTarget, HtmlInputElement, HtmlSelectElement, KeyboardEvent};

use crate::schedule;

/// Where the listeners of one application report to.
pub(crate) struct Input {
    sink: InputSink,
    /// Set while the core calls a method that must not cause input.
    in_call: Cell<bool>,
    held: RefCell<Vec<Held>>,
}

/// Something the user did, before the value the control holds is read.
#[derive(Clone)]
enum Held {
    Click(NodeId),
    Submit(NodeId),
    Text(NodeId, HtmlInputElement),
    Checked(NodeId, HtmlInputElement),
    /// With the text: new options may have come before it is read.
    Chosen(NodeId, String),
    Number(NodeId, Rc<Cell<Range>>),
}

/// What a Slider can be set to and its number, which its listeners and the node
/// share.
#[derive(Clone, Copy)]
pub(crate) struct Range {
    pub scale: Scale,
    /// What the application has set or the user has chosen. The control may not
    /// be able to show it.
    pub number: f64,
}

impl Range {
    fn shown(&self) -> f64 {
        self.scale.shown(self.number)
    }

    /// Writes the scale and the value into the `input`, in the parts that the
    /// browser can hold: the whole range of the numbers it cannot.
    pub fn write(&self, control: &HtmlInputElement) {
        let factor = self.scale.factor();
        let (minimum, maximum) = self.scale.limits();
        // The limits before the value, which the browser keeps between them.
        control.set_min(&(minimum * factor).to_string());
        control.set_max(&(maximum * factor).to_string());
        control.set_value(&(self.shown() * factor).to_string());
    }

    /// The value the browser has put into the `input`, taken to one that is
    /// allowed.
    fn read(&self, control: &HtmlInputElement) -> f64 {
        let wanted = control.value().parse::<f64>();
        wanted.map_or(self.shown(), |wanted| {
            self.scale.shown(wanted / self.scale.factor())
        })
    }
}

impl Input {
    pub fn new(sink: InputSink) -> Rc<Input> {
        Rc::new(Input {
            sink,
            in_call: Cell::new(false),
            held: RefCell::default(),
        })
    }

    /// Runs `call`, a method of the backend during which the core refuses
    /// input. What the browser reports meanwhile, a `blur` that commits a
    /// composition for example, is pushed afterwards.
    pub fn holding<T>(&self, call: impl FnOnce() -> T) -> T {
        let outer = self.in_call.replace(true);
        let result = call();
        self.in_call.set(outer);
        result
    }

    fn report(self: &Rc<Self>, held: Held) {
        if !self.in_call.get() {
            self.push(held);
            return;
        }
        let mut waiting = self.held.borrow_mut();
        if waiting.is_empty() {
            let input = Rc::clone(self);
            schedule::microtask(move || input.release());
        }
        waiting.push(held);
    }

    fn release(&self) {
        let held = mem::take(&mut *self.held.borrow_mut());
        for held in held {
            self.push(held);
        }
    }

    /// An edit reports the content the control has now.
    fn push(&self, held: Held) {
        self.sink.push(match held {
            Held::Click(node) => InputEvent::Click { node },
            Held::Submit(node) => InputEvent::Submit { node },
            Held::Text(node, control) => InputEvent::Edit {
                node,
                value: Value::String(control.value()),
            },
            Held::Checked(node, control) => InputEvent::Edit {
                node,
                value: Value::Bool(control.checked()),
            },
            Held::Chosen(node, text) => InputEvent::Edit {
                node,
                value: Value::String(text),
            },
            Held::Number(node, range) => InputEvent::Edit {
                node,
                value: Value::F64(range.get().number),
            },
        });
    }

    /// For the close action: no element reports it.
    pub fn close_requested(&self, node: NodeId) {
        self.sink.push(InputEvent::CloseRequested { node });
    }

    pub fn button(self: &Rc<Self>, node: NodeId, button: &EventTarget) -> Vec<Listener> {
        let input = Rc::clone(self);
        let click = Listener::new(button, "click", move |_| input.report(Held::Click(node)));
        click.into_iter().collect()
    }

    pub fn checkbox(self: &Rc<Self>, node: NodeId, control: &HtmlInputElement) -> Vec<Listener> {
        let (input, checkbox) = (Rc::clone(self), control.clone());
        let change = Listener::new(control, "change", move |_| {
            input.report(Held::Checked(node, checkbox.clone()));
        });
        change.into_iter().collect()
    }

    /// Each `change` is a choice, as the browser decides what is one. It is put
    /// into `choice` at once, so that new options that arrive before the
    /// application has heard of it are looked up with it.
    pub fn select(
        self: &Rc<Self>,
        node: NodeId,
        control: &HtmlSelectElement,
        choice: &Rc<RefCell<String>>,
    ) -> Vec<Listener> {
        let (input, select, choice) = (Rc::clone(self), control.clone(), Rc::clone(choice));
        let change = Listener::new(control, "change", move |_| {
            // `value` is that of the chosen option, and `""` without one.
            let text = select.value();
            if !text.is_empty() {
                choice.replace(text.clone());
                input.report(Held::Chosen(node, text));
            }
        });
        change.into_iter().collect()
    }

    /// Shows `value`, one that is allowed, and reports it if the Slider
    /// showed another.
    pub fn set_number(
        self: &Rc<Self>,
        node: NodeId,
        control: &HtmlInputElement,
        range: &Rc<Cell<Range>>,
        value: f64,
    ) {
        let mut state = range.get();
        #[allow(clippy::float_cmp)]
        let is_new = state.shown() != value;
        // Else the number stays, which may be outside the limits.
        if is_new {
            state.number = value;
            range.set(state);
        }
        // Also where nothing changes: the browser's value may be between two
        // that are allowed.
        state.write(control);
        if is_new {
            self.report(Held::Number(node, Rc::clone(range)));
        }
    }

    pub fn slider(
        self: &Rc<Self>,
        node: NodeId,
        control: &HtmlInputElement,
        range: &Rc<Cell<Range>>,
    ) -> Vec<Listener> {
        let (input, slider, shared) = (Rc::clone(self), control.clone(), Rc::clone(range));
        let drag = Listener::new(control, "input", move |_| {
            let value = shared.get().read(&slider);
            input.set_number(node, &slider, &shared, value);
        });
        // The keys are not the browser's, which differ from the other
        // platforms and cannot go to a maximum that is between two steps.
        let (input, slider, shared) = (Rc::clone(self), control.clone(), Rc::clone(range));
        let keys = Listener::new(control, "keydown", move |event| {
            let Some(key) = event.dyn_ref::<KeyboardEvent>() else {
                return;
            };
            if key.ctrl_key() || key.alt_key() || key.meta_key() {
                return;
            }
            let way = match key.key().as_str() {
                "ArrowLeft" | "ArrowDown" => SliderMove::Back,
                "ArrowRight" | "ArrowUp" => SliderMove::Forward,
                "PageDown" => SliderMove::PageBack,
                "PageUp" => SliderMove::PageForward,
                "Home" => SliderMove::Start,
                "End" => SliderMove::End,
                _ => return,
            };
            event.prevent_default();
            let state = shared.get();
            let value = state.scale.moved(state.number, way);
            input.set_number(node, &slider, &shared, value);
        });
        [drag, keys].into_iter().flatten().collect()
    }

    /// `composing` is set while an input method composes in the control.
    pub fn text(
        self: &Rc<Self>,
        node: NodeId,
        control: &HtmlInputElement,
        composing: &Rc<Cell<bool>>,
    ) -> Vec<Listener> {
        let (input, text) = (Rc::clone(self), control.clone());
        let edit = Listener::new(control, "input", move |_| {
            input.report(Held::Text(node, text.clone()));
        });
        let (input, flag) = (Rc::clone(self), Rc::clone(composing));
        let enter = Listener::new(control, "keydown", move |event| {
            let Some(key) = event.dyn_ref::<KeyboardEvent>() else {
                return;
            };
            // 229 is what a key that an input method takes reports, also in
            // a browser that ends the composition before the key arrives.
            if key.key() != "Enter" || flag.get() || key.is_composing() || key.key_code() == 229 {
                return;
            }
            // A page around the application must not take it as well.
            event.prevent_default();
            input.report(Held::Submit(node));
        });
        let flag = Rc::clone(composing);
        let start = Listener::new(control, "compositionstart", move |_| flag.set(true));
        let flag = Rc::clone(composing);
        let end = Listener::new(control, "compositionend", move |_| flag.set(false));
        // What the page does, such as moving the application, can end a
        // composition without `compositionend`; it takes the focus too.
        let flag = Rc::clone(composing);
        let blur = Listener::new(control, "blur", move |_| flag.set(false));
        [edit, enter, start, end, blur]
            .into_iter()
            .flatten()
            .collect()
    }
}

/// An event listener that is removed when this is dropped.
pub(crate) struct Listener {
    target: EventTarget,
    kind: &'static str,
    /// `Fn`, because a listener can be entered again from itself.
    callback: Closure<dyn Fn(Event)>,
}

impl Listener {
    fn new(
        target: &EventTarget,
        kind: &'static str,
        callback: impl Fn(Event) + 'static,
    ) -> Option<Listener> {
        let callback = Closure::<dyn Fn(Event)>::new(callback);
        // Cannot fail for a callback that is a function.
        target
            .add_event_listener_with_callback(kind, callback.as_ref().unchecked_ref())
            .ok()?;
        Some(Listener {
            target: target.clone(),
            kind,
            callback,
        })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let callback = self.callback.as_ref().unchecked_ref();
        let _ = self
            .target
            .remove_event_listener_with_callback(self.kind, callback);
    }
}
