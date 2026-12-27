//! Elements of the page inside a NativeHost.
//!
//! Such an element is a child of `<nativane-app>`, so that the style sheets of
//! the page apply to it. Its `slot` attribute names the slot in the element of
//! the node, which is where it is shown. Nothing else says that it is attached:
//! an element that the application removes itself is no longer the content.
//! Connecting and removing an element and its `slot` attribute can run code of
//! the application at once, that of a custom element or of an event such as
//! `blur`, so nothing may be borrowed then.

use std::cell::Cell;

use nativane_core::{ActionError, BackendError, InputSink, NodeId, UsageError};
use wasm_bindgen::JsCast;
use web_sys::{Document, Element, HtmlElement, HtmlSlotElement, Node, ShadowRoot, SvgElement};

use crate::backend::{create_element, failed};

const SLOT_PREFIX: &str = "nv-host-";

/// What an element shows: its shadow tree if it has an open one, for a slot
/// what is assigned to it, and else its children. This is the order of Tab,
/// apart from positive values of `tabindex`.
fn shown_in(element: &Element) -> Vec<Element> {
    let first = match element.shadow_root() {
        Some(shadow) => shadow.first_element_child(),
        None => {
            if let Some(slot) = element.dyn_ref::<HtmlSlotElement>() {
                let assigned = slot.assigned_nodes();
                if assigned.length() > 0 {
                    let assigned = assigned.iter().map(|e| e.dyn_into::<Element>());
                    return assigned.filter_map(Result::ok).collect();
                }
            }
            element.first_element_child()
        }
    };
    std::iter::successors(first, Element::next_element_sibling).collect()
}

/// Asks the browser to focus an element, which does nothing if it does not
/// take the focus.
fn try_to_focus(element: &Element) {
    // Fails only if code of the page throws.
    let _ = if let Some(element) = element.dyn_ref::<HtmlElement>() {
        element.focus()
    } else if let Some(element) = element.dyn_ref::<SvgElement>() {
        element.focus()
    } else {
        return;
    };
}

/// The content of all NativeHosts of an application.
pub(crate) struct Hosts {
    /// The `<nativane-app>`.
    app: HtmlElement,
    sink: InputSink,
    /// Set when the application is taken off the page.
    is_gone: Cell<bool>,
}

fn slot_name(node: NodeId) -> String {
    format!("{SLOT_PREFIX}{}", node.to_u64())
}

/// What an element is in, across the border of a shadow root.
fn container(node: &Node) -> Option<Node> {
    let shadow = node.dyn_ref::<ShadowRoot>();
    node.parent_node()
        .or_else(|| shadow.map(|shadow| shadow.host().into()))
}

impl Hosts {
    pub fn new(app: HtmlElement, sink: InputSink) -> Hosts {
        Hosts {
            app,
            sink,
            is_gone: Cell::new(false),
        }
    }

    /// The slot for the element of a NativeHost. What is in it has the writing
    /// direction of the page around the application, not that of Nativane. It is
    /// read here once and does not follow the page.
    pub fn slot(&self, document: &Document, node: NodeId) -> Result<HtmlElement, BackendError> {
        let slot = create_element(document, "slot")?;
        slot.set_attribute("name", &slot_name(node))
            .map_err(failed)?;
        let mut around = container(&self.app);
        while let Some(node) = around.take_if(|node| !node.is_instance_of::<Element>()) {
            around = container(&node);
        }
        let around = around.and_then(|node| node.dyn_into::<Element>().ok());
        if let (Some(around), Some(window)) = (around, web_sys::window())
            && let Some(style) = window.get_computed_style(&around).map_err(failed)?
        {
            let direction = style.get_property_value("direction").map_err(failed)?;
            slot.style()
                .set_property("direction", &direction)
                .map_err(failed)?;
        }
        Ok(slot)
    }

    /// The element in a NativeHost, also before the turn that creates the host.
    pub fn content(&self, node: NodeId) -> Option<Element> {
        let selector = format!(":scope > [slot=\"{}\"]", slot_name(node));
        // Fails only for a selector that is none.
        self.app.query_selector(&selector).ok().flatten()
    }

    /// Whether the focus is on the content or inside it.
    pub fn is_focused(&self, node: NodeId) -> bool {
        let active = self.active_element();
        let content = self.content(node);
        content.is_some_and(|content| content.contains(active.as_deref()) && active.is_some())
    }

    /// Gives the focus to the content, or to the first thing in it that takes
    /// it, unless it is inside it already. The browser says what takes it:
    /// each element is asked in turn. A custom element with `delegatesFocus`
    /// passes it on itself; what is in a closed shadow root without that is
    /// not found.
    pub fn give_focus(&self, node: NodeId) -> Result<(), ActionError> {
        let Some(content) = self.content(node) else {
            return Err(ActionError::Failed("the NativeHost is empty".to_owned()));
        };
        let mut waiting = vec![content];
        while !self.is_focused(node) {
            let Some(element) = waiting.pop() else {
                let reason = "nothing in the NativeHost takes the focus";
                return Err(ActionError::Failed(reason.to_owned()));
            };
            waiting.extend(shown_in(&element).into_iter().rev());
            try_to_focus(&element);
        }
        Ok(())
    }

    /// The focused element as the tree around the application sees it.
    fn active_element(&self) -> Option<Element> {
        let root = self.app.get_root_node();
        match root.dyn_ref::<ShadowRoot>() {
            Some(shadow) => shadow.active_element(),
            None => root
                .dyn_ref::<Document>()
                .and_then(Document::active_element),
        }
    }

    /// The element that has the focus, if it is the content of a NativeHost or
    /// inside it, and the slot that shows that content. There is none while the
    /// node is not in the tree of a window.
    pub fn focused(&self) -> Option<(HtmlElement, Option<HtmlElement>)> {
        let active = self.active_element()?;
        let mut content = active.clone();
        while content.parent_element().as_deref() != Some(&self.app) {
            content = content.parent_element()?;
        }
        let slot = content.assigned_slot().map(HtmlElement::from);
        Some((active.dyn_into().ok()?, slot))
    }

    pub fn attach(&self, node: NodeId, element: &Element) -> Result<(), UsageError> {
        self.check(node)?;
        // Also before the turn that tells of the destroyed ones. This may run code
        // of the application.
        self.release_unused();
        self.check(node)?;
        let old = self.content(node);
        if old.as_ref() == Some(element) {
            return Ok(());
        }
        self.check_content(element)?;
        if let Some(old) = old {
            self.release(&old);
            // Code of the old content may have done anything.
            self.check(node)?;
            self.check_content(element)?;
            if self.content(node).is_some() {
                // Attached since, so it is the one that counts.
                return Ok(());
            }
        }
        let refused = |_| UsageError::InvalidContent("the page refuses it");
        let slot = slot_name(node);
        element.set_attribute("slot", &slot).map_err(refused)?;
        // A custom element can watch the attribute, so again anything may have
        // happened.
        let content = self.content(node);
        let checked = match &content {
            Some(_) => Ok(()),
            None => self.check(node).and_then(|()| self.check_content(element)),
        };
        if content.is_none() && checked.is_ok() {
            self.app.append_child(element).map_err(refused)?;
        } else if content.as_ref() != Some(element) && element.get_attribute("slot") == Some(slot) {
            // Cannot fail for a valid name.
            let _ = element.remove_attribute("slot");
        }
        checked
    }

    pub fn detach(&self, node: NodeId) -> Result<Option<Element>, UsageError> {
        self.check(node)?;
        let content = self.content(node);
        if let Some(content) = &content {
            self.release(content);
        }
        Ok(content)
    }

    fn check(&self, node: NodeId) -> Result<(), UsageError> {
        if self.is_gone.get() {
            return Err(UsageError::ApplicationGone);
        }
        self.sink.check_host(node)
    }

    /// Whether an element can be put into a NativeHost.
    fn check_content(&self, element: &Element) -> Result<(), UsageError> {
        let mut around = Some(Node::from(self.app.clone()));
        while let Some(node) = around.take_if(|node| *node != **element) {
            around = container(&node);
        }
        let reason = if element.owner_document() != self.app.owner_document() {
            "it belongs to another document"
        } else if around.is_some() {
            "the NativeHost is inside it"
        } else if element.parent_node().is_some() {
            "it has a parent already"
        } else {
            return Ok(());
        };
        Err(UsageError::InvalidContent(reason))
    }

    /// Gives up the content of the nodes that were destroyed.
    pub fn release_unused(&self) {
        self.release_all_if(|name| {
            let node = name.parse().ok().and_then(NodeId::from_u64);
            node.is_none_or(|node| self.sink.check_host(node).is_err())
        });
    }

    /// Gives up all content, for good.
    pub fn close(&self) {
        self.is_gone.set(true);
        self.release_all_if(|_| true);
    }

    /// `is_unused` gets what follows the prefix in the name of the slot.
    fn release_all_if(&self, is_unused: impl Fn(&str) -> bool) {
        let is_in_unused = |element: &Element| {
            let slot = element.get_attribute("slot").unwrap_or_default();
            slot.strip_prefix(SLOT_PREFIX).is_some_and(&is_unused)
        };
        let mut unused = Vec::new();
        let mut next = self.app.first_element_child();
        while let Some(element) = next {
            next = element.next_element_sibling();
            if is_in_unused(&element) {
                unused.push(element);
            }
        }
        for element in unused {
            // Unless the code of another one has put it elsewhere, or into another
            // NativeHost.
            if element.parent_node().as_ref() == Some(&self.app) && is_in_unused(&element) {
                self.release(&element);
            }
        }
    }

    /// Leaves the element without a parent, as it came.
    fn release(&self, element: &Element) {
        // Before it is removed, so that it is no longer the content while code
        // of the application runs. Cannot fail for a valid name.
        let _ = element.remove_attribute("slot");
        if element.parent_node().as_ref() == Some(&self.app) {
            // Fails if a handler of `blur` has removed it already.
            let _ = self.app.remove_child(element);
        }
    }
}
