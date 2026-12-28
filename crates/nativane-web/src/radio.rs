//! The elements of a RadioGroup: in a `div` with `role="radiogroup"`, for each
//! option a `label` around an `input type="radio"` and its text. The inputs of
//! one group share a `name`, which makes them one to the browser: arrow keys
//! that choose and wrap around, one Tab stop, and the place of each for
//! assistive technology.

use nativane_core::{BackendError, NodeId, Strings};
use wasm_bindgen::JsCast;
use web_sys::{Document, Element, HtmlElement, HtmlInputElement};

use crate::backend::{create_element, create_input, failed};

/// The inputs of the options, in their order.
pub(crate) fn inputs(group: &HtmlElement) -> Vec<HtmlInputElement> {
    let labels = group.children();
    (0..labels.length())
        .filter_map(|index| {
            let input = labels.item(index)?.first_element_child()?;
            input.dyn_into().ok()
        })
        .collect()
}

/// The option that shows its dot.
pub(crate) fn chosen(group: &HtmlElement) -> Option<HtmlInputElement> {
    inputs(group).into_iter().find(HtmlInputElement::checked)
}

/// Where Tab goes to: the chosen option, or else the first one.
pub(crate) fn target(group: &HtmlElement) -> Option<HtmlInputElement> {
    chosen(group).or_else(|| inputs(group).into_iter().next())
}

/// Makes one option the only Tab stop: the one with the focus, which is what
/// `focused` names if it is one of them, else the chosen one, else the first.
/// A browser would go from a focused option that is not chosen to the chosen
/// one, and enter a group without one from behind at its last.
pub(crate) fn set_tab_stop(group: &HtmlElement, focused: Option<&Element>) {
    let inputs = inputs(group);
    let is_focused =
        |input: &HtmlInputElement| focused.is_some_and(|focused| input.is_same_node(Some(focused)));
    let stop = inputs.iter().position(is_focused);
    let stop = stop.or_else(|| inputs.iter().position(HtmlInputElement::checked));
    for (index, input) in inputs.iter().enumerate() {
        input.set_tab_index(if index == stop.unwrap_or(0) { 0 } else { -1 });
    }
}

/// Chooses the option with this text, or none.
pub(crate) fn show(group: &HtmlElement, value: &str) {
    for input in inputs(group) {
        input.set_checked(input.value() == value);
    }
}

/// Writes the options, keeping the elements that are there, which may have the
/// focus.
pub(crate) fn write(
    document: &Document,
    node: NodeId,
    group: &HtmlElement,
    options: &Strings,
) -> Result<(), BackendError> {
    let labels = group.children();
    while labels.length() as usize > options.len() {
        if let Some(label) = group.last_element_child() {
            label.remove();
        }
    }
    while (labels.length() as usize) < options.len() {
        let label = create_element(document, "label")?;
        let input = create_input(document, "radio")?;
        // Unique within the shadow root, which is the scope of a group.
        input.set_name(&format!("nv-radio-{}", node.to_u64()));
        label.append_child(&input).map_err(failed)?;
        let text = create_element(document, "span")?;
        label.append_child(&text).map_err(failed)?;
        group.append_child(&label).map_err(failed)?;
    }
    for (input, text) in inputs(group).iter().zip(options.iter()) {
        input.set_value(text);
        if let Some(span) = input.next_element_sibling() {
            span.set_text_content(Some(text));
        }
    }
    Ok(())
}
