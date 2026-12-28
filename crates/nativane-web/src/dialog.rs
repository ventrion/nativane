//! Dialogs, which are modal `dialog` elements in the top layer of the page, in
//! the order in which they were opened, and their focus.
//!
//! The browser puts the dialog that was shown last in front, so one that is
//! shown again behind later ones has these shown after it. It makes the whole
//! page inert, also what is around the application and other applications, so
//! a Dialog is closed while the page shows its application nowhere.

use std::cell::RefCell;
use std::rc::Rc;

use nativane_core::{Answer, NodeId, PropertyId, WidgetKind};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{
    Element, FocusOptions, HtmlDialogElement, HtmlElement, KeyboardEvent, ResizeObserver,
};

use crate::backend::{Page, is_inert, is_shown};
use crate::input::{Input, Listener};
use crate::radio;

thread_local! {
    /// The modal Dialogs of every application in the page, in the order in
    /// which they were shown, which is that of the top layer.
    static TOP_LAYER: RefCell<Vec<HtmlDialogElement>> = const { RefCell::new(Vec::new()) };
}

fn is_modal(dialog: &HtmlDialogElement) -> bool {
    dialog.matches(":modal").unwrap_or_default()
}

/// Shows a `dialog` element as a modal one, in front. Returns whether it is one
/// now, which it is not if it is outside the document.
fn show_modal(dialog: &HtmlDialogElement) -> bool {
    if dialog.show_modal().is_err() {
        return false;
    }
    TOP_LAYER.with_borrow_mut(|layer| {
        layer.retain(|other| other != dialog && is_modal(other));
        layer.push(dialog.clone());
    });
    true
}

/// Whether a modal Dialog of any application makes the page inert, and the one
/// in front that is to be seen.
fn front_of_page() -> (bool, Option<HtmlDialogElement>) {
    TOP_LAYER.with_borrow_mut(|layer| {
        layer.retain(is_modal);
        let front = layer.iter().rev().find(|dialog| is_shown(dialog));
        (!layer.is_empty(), front.cloned())
    })
}

/// The Dialogs of an application.
#[derive(Default)]
pub(crate) struct Dialogs {
    /// Those that are open, in the order in which they were opened.
    pub opened: RefCell<Vec<Opened>>,
    /// Those that are modal now, the one in front at the end.
    pub modal: Rc<RefCell<Vec<(NodeId, HtmlDialogElement)>>>,
}

pub(crate) struct Opened {
    pub node: NodeId,
    pub owner: NodeId,
    /// What had the focus before it came up; `None` while it is not shown.
    before: Option<Option<Focus>>,
}

impl Opened {
    pub fn new(node: NodeId, owner: NodeId) -> Opened {
        let before = None;
        Opened {
            node,
            owner,
            before,
        }
    }
}

/// What is to have the focus.
#[derive(Clone)]
enum Focus {
    Element(HtmlElement),
    /// The first control of a Dialog, once it is in front.
    First(NodeId),
}

/// The listeners of a `dialog` element, besides those for the keys.
pub(crate) fn listeners(
    input: &Rc<Input>,
    node: NodeId,
    dialog: &HtmlDialogElement,
    modal: &Rc<RefCell<Vec<(NodeId, HtmlDialogElement)>>>,
) -> Vec<Listener> {
    // Another way to close it than Escape, such as the back button of Android.
    let (input, own) = (Rc::clone(input), dialog.clone());
    let cancel = Listener::new(dialog, "cancel", move |event| {
        // Not that of a file input in a NativeHost, which comes up as well.
        let target = event.target();
        if target.is_some_and(|target| target.loose_eq(&own)) {
            event.prevent_default();
            // Not while the page shows it nowhere.
            if is_shown(&own) {
                input.close_requested(node);
            }
        }
    });
    // The browser or a script of the page has closed it all the same.
    let (modal, own) = (Rc::clone(modal), dialog.clone());
    let close = Listener::new(dialog, "close", move |_| {
        let is_ours = modal.borrow().iter().any(|(open, _)| *open == node);
        if is_ours && !own.open() && own.is_connected() {
            show_modal(&own);
        }
    });
    [cancel, close].into_iter().flatten().collect()
}

impl Page {
    /// Shows the Dialogs that are to be shown, hides the others and moves the
    /// focus with them, after a batch.
    pub(crate) fn follow_dialogs(&self) {
        if self.dialogs.opened.borrow().is_empty() {
            return;
        }
        let start = self.focused_element();
        let shown = self.shown_dialogs();
        let has_moved = self.order_dialogs(&shown);

        let mut focus = start.clone().map(Focus::Element);
        let mut has_changed = false;
        {
            let nodes = self.nodes.borrow();
            let mut opened = self.dialogs.opened.borrow_mut();
            let mut index = 0;
            while index < opened.len() {
                let node = opened[index].node;
                let is_there = shown.contains(&node);
                let (this, later) = opened.split_at_mut(index + 1);
                let mut later = later.iter_mut();
                let front = later.find_map(|later| later.before.as_mut());
                let before = &mut this[index].before;
                if !is_there && let Some(gone) = before.take() {
                    has_changed = true;
                    // To the next one that came up while this one was there.
                    match front {
                        Some(front) => *front = gone,
                        None => focus = gone,
                    }
                } else if is_there && before.is_none() {
                    has_changed = true;
                    let first = Some(Focus::First(node));
                    // Only the one in front takes the focus.
                    *before = Some(match front {
                        Some(front) => std::mem::replace(front, first),
                        None => std::mem::replace(&mut focus, first),
                    });
                }
                if nodes.contains_key(&node) {
                    index += 1;
                } else {
                    opened.remove(index);
                }
            }
        }
        if has_changed || has_moved {
            self.give_focus_to(focus);
        }
    }

    /// The Dialogs that are visible over a window that is.
    fn shown_dialogs(&self) -> Vec<NodeId> {
        // None while the page shows the application nowhere: a modal one would
        // leave the page inert, with nothing to see.
        if self.host.get_client_rects().length() == 0 {
            return Vec::new();
        }
        let nodes = self.nodes.borrow();
        let is_visible = |id: &NodeId| {
            nodes
                .get(id)
                .is_some_and(|node| node.is_on(PropertyId::Visible))
        };
        let mut shown: Vec<NodeId> = Vec::new();
        // Each comes after its owner.
        for opened in self.dialogs.opened.borrow().iter() {
            let is_over_shown = match nodes.get(&opened.owner).map(|owner| owner.kind) {
                Some(WidgetKind::Dialog) => shown.contains(&opened.owner),
                _ => is_visible(&opened.owner),
            };
            if is_over_shown && is_visible(&opened.node) {
                shown.push(opened.node);
            }
        }
        shown
    }

    /// Has the top layer hold these, the last one in front. Returns whether it
    /// has changed.
    fn order_dialogs(&self, shown: &[NodeId]) -> bool {
        let kept = {
            let modal = self.dialogs.modal.borrow();
            let kept = modal.iter().zip(shown);
            kept.take_while(|((node, dialog), shown)| node == *shown && is_modal(dialog))
                .count()
        };
        let count = self.dialogs.modal.borrow().len();
        if kept == count && kept == shown.len() {
            return false;
        }
        self.keep_positions();
        // The front one first. Not borrowed while the browser may run code.
        let closed = self.dialogs.modal.borrow_mut().split_off(kept);
        for (_, dialog) in closed.iter().rev() {
            dialog.close();
        }
        for &node in &shown[kept..] {
            let dialog = {
                let nodes = self.nodes.borrow();
                let element = nodes.get(&node).map(|node| node.element.clone());
                element.and_then(|element| element.dyn_into::<HtmlDialogElement>().ok())
            };
            if let Some(dialog) = dialog
                && show_modal(&dialog)
            {
                self.dialogs.modal.borrow_mut().push((node, dialog));
            }
        }
        self.restore_positions();
        true
    }

    /// The element of the page that has the focus, also one in the application
    /// or in a NativeHost of it.
    fn focused_element(&self) -> Option<HtmlElement> {
        if let Some(own) = self.shadow.active_element() {
            return own.dyn_into().ok();
        }
        if let Some((hosted, _)) = self.hosts.focused() {
            return Some(hosted);
        }
        let mut active: Element = self.document.active_element()?;
        while let Some(inner) = active.shadow_root().and_then(|root| root.active_element()) {
            active = inner;
        }
        let is_nothing = self.document.body().is_some_and(|body| **body == *active);
        let is_root = self.document.document_element() == Some(active.clone());
        active.dyn_into().ok().filter(|_| !is_nothing && !is_root)
    }

    fn give_focus_to(&self, focus: Option<Focus>) {
        match focus {
            Some(Focus::Element(element)) => {
                if self.focused_element().as_ref() != Some(&element) {
                    let options = FocusOptions::new();
                    options.set_prevent_scroll(true);
                    // Nothing if it cannot have it any more.
                    let _ = element.focus_with_options(&options);
                }
            }
            Some(Focus::First(dialog)) => self.give_first_focus(dialog),
            None => {
                if let Some(focused) = self.focused_element() {
                    let _ = focused.blur();
                }
            }
        }
    }

    /// Gives the focus to the first control of a Dialog that takes it, or to
    /// the Dialog, so that the keys reach it.
    fn give_first_focus(&self, dialog: NodeId) {
        let mut waiting = vec![dialog];
        while let Some(id) = waiting.pop() {
            let (kind, control) = {
                let nodes = self.nodes.borrow();
                let Some(node) = nodes.get(&id) else {
                    continue;
                };
                let is_off = !node.is_on(PropertyId::Visible) || !node.is_on(PropertyId::Enabled);
                if id != dialog && is_off {
                    continue;
                }
                waiting.extend(node.children.iter().rev());
                (node.kind, node.control.clone())
            };
            if kind == WidgetKind::Message {
                // Enter there does the same as anywhere else in it.
                let nodes = self.nodes.borrow();
                let message = nodes.get(&id).and_then(|node| node.message.as_ref());
                let button = message.and_then(|message| message.button(Answer::Confirm));
                let button = button.cloned();
                drop(nodes);
                if let Some(button) = button {
                    let _ = button.focus();
                }
                return;
            }
            if kind == WidgetKind::NativeHost && self.hosts.give_focus(id).is_ok() {
                return;
            }
            // There is nothing to go to in a group without options.
            let control = match kind {
                WidgetKind::RadioGroup => radio::target(&control).map(HtmlElement::from),
                _ => Some(control),
            };
            if let Some(control) = control.filter(|_| kind.is_focusable()) {
                let target = self.input.initial_focus(id);
                let nodes = self.nodes.borrow();
                let target = match nodes.get(&target) {
                    Some(node) if node.kind == WidgetKind::RadioGroup => {
                        radio::target(&node.control).map(HtmlElement::from)
                    }
                    node => node.map(|node| node.control.clone()),
                };
                drop(nodes);
                let target = target.unwrap_or(control);
                let _ = target.focus();
                if self.focused_element().as_ref() == Some(&target) {
                    return;
                }
            }
        }
        let nodes = self.nodes.borrow();
        let element = nodes.get(&dialog).map(|node| node.element.clone());
        drop(nodes);
        if let Some(element) = element {
            let _ = element.focus();
        }
    }

    /// Enter and Escape while nothing has the focus: they go to the Dialog in
    /// front of the page, or, without any Dialog, to the Window of an
    /// application that has the whole page.
    pub(crate) fn listen_to_the_page(&self) -> Option<Listener> {
        let (input, modal) = (Rc::clone(&self.input), Rc::clone(&self.dialogs.modal));
        let (window, is_owned) = (Rc::clone(&self.window), self.is_owned);
        let document = self.document.clone();
        Listener::new(&self.document, "keydown", move |event| {
            let body = document.body().map(web_sys::EventTarget::from);
            let root = document.document_element().map(web_sys::EventTarget::from);
            let target = event.target();
            if target != body && target != root {
                return;
            }
            let (is_blocked, front) = front_of_page();
            if is_blocked {
                if let Some(front) = front {
                    // Nothing if it is that of another application.
                    let own = {
                        let modal = modal.borrow();
                        let own = modal.iter().find(|(_, dialog)| *dialog == front);
                        own.map(|(node, _)| *node)
                    };
                    if let Some(node) = own {
                        input.key(node, true, &event);
                    }
                } else if event
                    .dyn_ref::<KeyboardEvent>()
                    .is_some_and(|key| key.key() == "Escape")
                {
                    // What makes the page inert is not to be seen: it takes no
                    // key, and the browser is not to close it.
                    event.prevent_default();
                }
            } else if is_owned
                && let Some((node, element)) = window.borrow().clone()
                && is_shown(&element)
                && !is_inert(&element)
            {
                input.key(node, false, &event);
            }
        })
    }

    /// Follows the Dialogs when the page hides the application or shows it
    /// again, of which no batch tells.
    pub(crate) fn observe_host(page: &Rc<Page>) -> Option<SizeObserver> {
        let of = Rc::downgrade(page);
        SizeObserver::new(&page.host, move || {
            if let Some(page) = of.upgrade() {
                page.follow_dialogs();
            }
        })
    }
}

/// Watches the size of an element until it is dropped. The size goes to nothing where
/// the element is shown nowhere.
pub(crate) struct SizeObserver {
    observer: ResizeObserver,
    _callback: Closure<dyn Fn()>,
}

impl SizeObserver {
    pub fn new(element: &web_sys::Element, callback: impl Fn() + 'static) -> Option<SizeObserver> {
        let callback = Closure::<dyn Fn()>::new(callback);
        // Fails only for a callback that is no function.
        let observer = ResizeObserver::new(callback.as_ref().unchecked_ref()).ok()?;
        observer.observe(element);
        Some(SizeObserver {
            observer,
            _callback: callback,
        })
    }
}

impl Drop for SizeObserver {
    fn drop(&mut self) {
        self.observer.disconnect();
    }
}

/// What a `dialog` element is made of: its title as a heading, and the box for
/// its child, whose size is that of the node.
pub(crate) fn parts(
    document: &web_sys::Document,
    node: NodeId,
) -> Result<(HtmlDialogElement, HtmlElement, HtmlElement), nativane_core::BackendError> {
    use crate::backend::{create_element, failed};
    let dialog = create_element(document, "dialog")?
        .dyn_into::<HtmlDialogElement>()
        .map_err(|_| nativane_core::BackendError::new("\"dialog\" is no dialog element"))?;
    let title = create_element(document, "h2")?;
    title.set_class_name("nv-title");
    title.set_id(&format!("nv-title-{}", node.to_u64()));
    title.set_hidden(true);
    let content = create_element(document, "div")?;
    content.set_class_name("nv-content");
    dialog.append_child(&title).map_err(failed)?;
    dialog.append_child(&content).map_err(failed)?;
    Ok((dialog, title, content))
}
