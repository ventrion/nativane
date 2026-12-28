//! From DOM events to input events.

use std::cell::{Cell, RefCell};
use std::mem;
use std::rc::Rc;

use nativane_core::{InputEvent, InputSink, NodeId, Value};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{
    Event, EventTarget, HtmlInputElement, HtmlOptionElement, HtmlSelectElement, KeyboardEvent,
};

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

    /// What the user chooses is put into `choice`, as soon as it is clear that
    /// it is a choice. A browser says `change` when an option is taken from the
    /// open list, and, where the keys choose in the closed control, for each of
    /// them. Chromium also takes the option that the arrow keys have reached
    /// when its list is left without a choice, with Escape or with a click
    /// elsewhere. Such a `change` comes without a key on the control, and
    /// unlike a choice without a `click` behind it: it is taken back.
    pub fn select(
        self: &Rc<Self>,
        node: NodeId,
        control: &HtmlSelectElement,
        choice: &Rc<RefCell<String>>,
    ) -> Vec<Listener> {
        let choosing = Rc::new(Choosing {
            input: Rc::clone(self),
            node,
            select: control.clone(),
            choice: Rc::clone(choice),
            pending: RefCell::default(),
            was_open: Cell::new(false),
            in_key: Cell::new(false),
        });
        let listen = |kind, heard: fn(&Rc<Choosing>, Event)| {
            let choosing = Rc::clone(&choosing);
            Listener::new(control, kind, move |event| heard(&choosing, event))
        };
        [
            listen("change", |choosing, event| choosing.changed(&event)),
            listen("keydown", |choosing, _| {
                choosing.settle(true);
                choosing.in_key.set(true);
                choosing.look_whether_open();
            }),
            listen("mousedown", |choosing, _| {
                choosing.settle(true);
                choosing.look_whether_open();
            }),
            listen("keyup", |choosing, event| {
                let key = event.dyn_ref::<KeyboardEvent>().map(KeyboardEvent::key);
                choosing.settle(key.as_deref() != Some("Escape"));
            }),
            listen("click", |choosing, _| choosing.settle(true)),
            listen("blur", |choosing, _| choosing.settle(false)),
        ]
        .into_iter()
        .flatten()
        .collect()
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

/// How long a `change` from an open list waits to be taken back, where nothing
/// else says that it stays: longer than a key is held down to leave a list.
const PATIENCE_MS: i32 = 500;

/// The listeners of one `select`.
struct Choosing {
    input: Rc<Input>,
    node: NodeId,
    select: HtmlSelectElement,
    choice: Rc<RefCell<String>>,
    /// The option of a `change` that may still be taken back.
    pending: RefCell<Option<String>>,
    /// Whether the list has been open since the last `change`.
    was_open: Cell<bool>,
    /// Set while a key that was pressed on the control has its effect.
    in_key: Cell<bool>,
}

impl Choosing {
    fn changed(self: &Rc<Self>, event: &Event) {
        // `value` is that of the chosen option, and `""` without one.
        let text = self.select.value();
        if text.is_empty() {
            return;
        }
        let may_be_left = event.is_trusted() && !self.in_key.get() && self.was_open.replace(false);
        self.pending.replace(Some(text));
        if !may_be_left {
            self.settle(true);
            return;
        }
        let choosing = Rc::downgrade(self);
        schedule::after(PATIENCE_MS, move || {
            if let Some(choosing) = choosing.upgrade() {
                choosing.settle(true);
            }
        });
    }

    /// Takes the option of the last `change`, or takes it back.
    fn settle(&self, is_taken: bool) {
        let Some(text) = self.pending.take() else {
            return;
        };
        if is_taken {
            self.choice.replace(text.clone());
        }
        // The control may show something else by now, also new options.
        show(&self.select, &self.choice.borrow());
        if is_taken {
            self.input.report(Held::Chosen(self.node, text));
        }
    }

    /// Once the event has had its effect.
    fn look_whether_open(self: &Rc<Self>) {
        let choosing = Rc::downgrade(self);
        schedule::later(move || {
            if let Some(choosing) = choosing.upgrade() {
                choosing.in_key.set(false);
                // Fails in a browser that does not know `:open`.
                if choosing.select.matches(":open").unwrap_or(false) {
                    choosing.was_open.set(true);
                }
            }
        });
    }
}

/// The position of an option, or -1, which is that of none.
pub(crate) fn index_of(select: &HtmlSelectElement, text: &str) -> i32 {
    let options = select.options();
    let found = (0..options.length()).find(|&index| {
        let option = options.item(index);
        let option = option.and_then(|option| option.dyn_into::<HtmlOptionElement>().ok());
        option.is_some_and(|option| option.value() == text)
    });
    found
        .and_then(|index| i32::try_from(index).ok())
        .unwrap_or(-1)
}

/// Chooses the option with this text, or none.
pub(crate) fn show(select: &HtmlSelectElement, text: &str) {
    select.set_selected_index(index_of(select, text));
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
