//! From DOM events to input events.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::{mem, ops};

use nativane_core::{Answer, InputEvent, InputSink, NodeId, Scale, SliderMove, Value};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    Element, Event, EventTarget, FocusEvent, HtmlButtonElement, HtmlElement, HtmlInputElement,
    HtmlSelectElement, HtmlSlotElement, HtmlTextAreaElement, KeyboardEvent, ShadowRoot, UiEvent,
};

use crate::text::{self, TextField};
use crate::{radio, schedule};

/// Where the listeners of one application report to.
pub(crate) struct Input {
    sink: InputSink,
    /// Set while the core calls a method that must not cause input.
    in_call: Cell<bool>,
    held: RefCell<Vec<Held>>,
    /// Where the first click of the last series of clicks fell: the element of
    /// its Window, Dialog or Message, or `None` outside all of them.
    first_click: RefCell<Option<Option<Element>>>,
}

/// Something the user did, before the value the control holds is read.
#[derive(Clone)]
enum Held {
    Click(NodeId),
    Answer(NodeId, Answer),
    Submit(NodeId),
    /// Enter in a window, with no control that takes the key, or in a Table.
    Enter(NodeId),
    Close(NodeId),
    Text(NodeId, TextField),
    Checked(NodeId, HtmlInputElement),
    /// With the text: new options may have come before it is read.
    Chosen(NodeId, String),
    Number(NodeId, Rc<Cell<Range>>),
    /// Of Tabs, with the Tab.
    Page(NodeId, NodeId),
    /// The selected rows of a Table.
    Rows(NodeId, Arc<[ops::Range<usize>]>),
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
            first_click: RefCell::default(),
        })
    }

    pub fn sink(&self) -> &InputSink {
        &self.sink
    }

    /// Hears where the clicks begin, anywhere in the page.
    pub fn watch_clicks(self: &Rc<Self>, document: &EventTarget) -> Option<Listener> {
        let input = Rc::clone(self);
        Listener::capturing(document, "mousedown", move |event| {
            if clicks(&event) == 1 {
                let path = event.composed_path();
                let root = path.iter().find(is_root);
                let root = root.and_then(|root| root.dyn_into::<Element>().ok());
                input.first_click.replace(Some(root));
            }
        })
    }

    /// Whether a click is the second or a later one of a series that began in
    /// another Window, Dialog or Message than that of the button, or outside:
    /// the button may not have been there when the user began.
    fn is_astray(&self, click: &Event, button: &Element) -> bool {
        if clicks(click) < 2 {
            return false;
        }
        let root = button.closest(".nv-window, .nv-dialog").ok().flatten();
        let first = self.first_click.borrow();
        first.as_ref().is_some_and(|first| *first != root)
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
            Held::Answer(node, answer) => InputEvent::Answer { node, answer },
            Held::Submit(node) => InputEvent::Submit { node },
            Held::Enter(node) => InputEvent::Enter { node },
            Held::Close(node) => InputEvent::CloseRequested { node },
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
            Held::Page(node, page) => InputEvent::ShowPage { node, page },
            Held::Rows(node, rows) => InputEvent::SelectRows { node, rows },
        });
    }

    /// For the close action: no element reports it.
    pub fn close_requested(&self, node: NodeId) {
        self.sink.push(InputEvent::CloseRequested { node });
    }

    /// The header of a TableColumn was clicked.
    pub fn click(self: &Rc<Self>, column: NodeId) {
        self.report(Held::Click(column));
    }

    /// The user has selected these rows of a Table.
    pub fn select_rows(self: &Rc<Self>, table: NodeId, rows: Arc<[ops::Range<usize>]>) {
        self.report(Held::Rows(table, rows));
    }

    /// The user has chosen this page of Tabs.
    pub fn show_page(self: &Rc<Self>, tabs: NodeId, page: NodeId) {
        self.report(Held::Page(tabs, page));
    }

    /// Enter in a Table.
    pub fn enter(self: &Rc<Self>, table: NodeId) {
        self.report(Held::Enter(table));
    }

    /// A double click in a Table.
    pub fn submit(self: &Rc<Self>, table: NodeId) {
        self.report(Held::Submit(table));
    }

    /// See [`InputSink::rows_in_view`]. It is no input, so it does not wait.
    pub fn rows_in_view(&self, table: NodeId, rows: ops::Range<usize>) {
        self.sink.rows_in_view(table, rows);
    }

    /// See [`InputSink::drawn`].
    pub fn drawn(&self) {
        self.sink.drawn();
    }

    /// See [`InputSink::initial_focus`].
    pub fn initial_focus(&self, first: NodeId) -> NodeId {
        self.sink.initial_focus(first)
    }

    /// Enter and Escape in the Window or Dialog that `element` stands for.
    pub fn keys(
        self: &Rc<Self>,
        root: NodeId,
        is_dialog: bool,
        element: &EventTarget,
    ) -> Vec<Listener> {
        let input = Rc::clone(self);
        let keys = Listener::new(element, "keydown", move |event| {
            input.key(root, is_dialog, &event);
        });
        keys.into_iter().collect()
    }

    /// A key that has come up to a Window or Dialog, or to the page while
    /// nothing has the focus.
    pub fn key(self: &Rc<Self>, root: NodeId, is_dialog: bool, event: &Event) {
        let Some(key) = event.dyn_ref::<KeyboardEvent>() else {
            return;
        };
        let is_escape = is_dialog && key.key() == "Escape";
        // Whoever has taken the key says so.
        if !(is_escape || key.key() == "Enter") || event.default_prevented() {
            return;
        }
        let is_composing = key.is_composing() || key.key_code() == 229;
        let has_modifier = key.ctrl_key() || key.alt_key() || key.meta_key() || key.shift_key();
        if is_escape {
            // Else the browser closes the dialog, on the second Escape also
            // one that the application keeps open.
            event.prevent_default();
            if !is_composing && !has_modifier && !key.repeat() {
                self.report(Held::Close(root));
            }
        } else if !is_composing && !has_modifier && !keeps_enter(event) {
            event.prevent_default();
            if !key.repeat() {
                self.report(Held::Enter(root));
            }
        }
    }

    pub fn button(self: &Rc<Self>, node: NodeId, button: &EventTarget) -> Vec<Listener> {
        self.pressed(Held::Click(node), button)
    }

    /// A button of a Message.
    pub fn answer(
        self: &Rc<Self>,
        node: NodeId,
        answer: Answer,
        button: &EventTarget,
    ) -> Vec<Listener> {
        self.pressed(Held::Answer(node, answer), button)
    }

    fn pressed(self: &Rc<Self>, held: Held, button: &EventTarget) -> Vec<Listener> {
        let input = Rc::clone(self);
        let element = button.dyn_ref::<Element>().cloned();
        let click = Listener::new(button, "click", move |event| {
            let element = element.as_ref();
            if !element.is_some_and(|button| input.is_astray(&event, button)) {
                input.report(held.clone());
            }
        });
        // A key that is held down does not press it again, nor the button that
        // the focus has gone to meanwhile. The browser would click with each
        // repeat of Enter, and when Space comes up after a repeat.
        let repeat = Listener::new(button, "keydown", |event| {
            let is_repeat = event
                .dyn_ref::<KeyboardEvent>()
                .is_some_and(|key| key.repeat() && matches!(key.key().as_str(), "Enter" | " "));
            if is_repeat {
                event.prevent_default();
            }
        });
        [click, repeat].into_iter().flatten().collect()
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

    /// A choice among the radio buttons of a group, whose `change` events come
    /// up to it. Put into `choice` at once, as that of a Select.
    pub fn radio_group(
        self: &Rc<Self>,
        node: NodeId,
        group: &HtmlElement,
        choice: &Rc<RefCell<String>>,
    ) -> Vec<Listener> {
        let (input, choice) = (Rc::clone(self), Rc::clone(choice));
        let changed = group.clone();
        let change = Listener::new(group, "change", move |event| {
            let radio = event
                .target()
                .and_then(|target| target.dyn_into::<HtmlInputElement>().ok());
            if let Some(radio) = radio.filter(HtmlInputElement::checked) {
                // A choice may come without the focus, and the core sends nothing
                // back that would move the Tab stop.
                let root = changed.get_root_node().dyn_into::<ShadowRoot>().ok();
                let focused = root.and_then(|root| root.active_element());
                radio::set_tab_stop(&changed, focused.as_ref());
                choice.replace(radio.value());
                input.report(Held::Chosen(node, radio.value()));
            }
        });
        let entered = group.clone();
        let focus_in = Listener::new(group, "focusin", move |event| {
            let focused = event
                .target()
                .and_then(|target| target.dyn_into::<Element>().ok());
            radio::set_tab_stop(&entered, focused.as_ref());
        });
        let left = group.clone();
        let focus_out = Listener::new(group, "focusout", move |event| {
            let to = event
                .dyn_ref::<FocusEvent>()
                .and_then(FocusEvent::related_target)
                .and_then(|to| to.dyn_into::<web_sys::Node>().ok());
            if !left.contains(to.as_ref()) {
                radio::set_tab_stop(&left, None);
            }
        });
        [change, focus_in, focus_out]
            .into_iter()
            .flatten()
            .collect()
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

    fn edits(self: &Rc<Self>, node: NodeId, field: TextField) -> Option<Listener> {
        let input = Rc::clone(self);
        let control = field.element().clone();
        Listener::new(&control, "input", move |_| {
            input.report(Held::Text(node, field.clone()));
        })
    }

    /// Its keys are the browser's, but for those at the ends of the text.
    pub fn text_area(self: &Rc<Self>, node: NodeId, area: &HtmlTextAreaElement) -> Vec<Listener> {
        let edit = self.edits(node, TextField::Area(area.clone()));
        [edit, text::keep_wheel(area), text::keep_paging(area)]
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
        let edit = self.edits(node, TextField::Line(control.clone()));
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
            // A page around the application must not take it as well, nor
            // the window of the node.
            event.prevent_default();
            // A key that is held down submits once.
            if !key.repeat() {
                input.report(Held::Submit(node));
            }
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

/// Whether what a key has gone to does something with Enter itself: a button
/// of the application presses itself, a TextArea starts a new line, and the content of a NativeHost, which
/// comes up through a slot, keeps the key.
fn keeps_enter(event: &Event) -> bool {
    let path = event.composed_path();
    let focused = path.get(0);
    let button = focused.dyn_ref::<HtmlButtonElement>();
    // Enter does nothing to a tab, which is chosen already.
    let is_own = button
        .is_some_and(|button| button.get_attribute("role").as_deref() != Some("tab"))
        || focused.has_type::<HtmlTextAreaElement>();
    // A slot of the page around the application is further up.
    let is_in_slot = path
        .iter()
        .take_while(|above| !is_root(above))
        .any(|above| above.dyn_ref::<HtmlSlotElement>().is_some());
    is_own || is_in_slot
}

/// Which click of a series this is, from 1, as the browser counts them; 0 for
/// one that no pointer made.
fn clicks(event: &Event) -> i32 {
    event.dyn_ref::<UiEvent>().map_or(0, UiEvent::detail)
}

/// Whether this is the element of a Window, a Dialog or a Message.
fn is_root(above: &JsValue) -> bool {
    above.dyn_ref::<Element>().is_some_and(|element| {
        let classes = element.class_name();
        let own = ["nv-window", "nv-dialog", "nv-dialog nv-message"];
        own.contains(&classes.as_str())
    })
}

/// An event listener that is removed when this is dropped.
pub(crate) struct Listener {
    target: EventTarget,
    kind: &'static str,
    /// `Fn`, because a listener can be entered again from itself.
    callback: Closure<dyn Fn(Event)>,
    /// Whether it hears an event on its way down.
    is_capturing: bool,
}

impl Listener {
    pub fn new(
        target: &EventTarget,
        kind: &'static str,
        callback: impl Fn(Event) + 'static,
    ) -> Option<Listener> {
        Listener::add(target, kind, false, callback)
    }

    /// One that hears an event before anything below the target does.
    pub fn capturing(
        target: &EventTarget,
        kind: &'static str,
        callback: impl Fn(Event) + 'static,
    ) -> Option<Listener> {
        Listener::add(target, kind, true, callback)
    }

    fn add(
        target: &EventTarget,
        kind: &'static str,
        is_capturing: bool,
        callback: impl Fn(Event) + 'static,
    ) -> Option<Listener> {
        let callback = Closure::<dyn Fn(Event)>::new(callback);
        // Cannot fail for a callback that is a function.
        target
            .add_event_listener_with_callback_and_bool(
                kind,
                callback.as_ref().unchecked_ref(),
                is_capturing,
            )
            .ok()?;
        Some(Listener {
            target: target.clone(),
            kind,
            callback,
            is_capturing,
        })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let callback = self.callback.as_ref().unchecked_ref();
        let _ = self.target.remove_event_listener_with_callback_and_bool(
            self.kind,
            callback,
            self.is_capturing,
        );
    }
}
