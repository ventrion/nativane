//! A Message: a modal `dialog` element like that of a Dialog, with content of our
//! own, as a browser has no question with named buttons.

use std::rc::Rc;

use nativane_core::{Answer, BackendError, NodeId, PropertyId};
use web_sys::{Document, HtmlElement};

use crate::backend::{create_element, failed, set_attribute};
use crate::input::{Input, Listener};

/// What is in the `dialog` element of a Message below its title.
pub(crate) struct Message {
    pub text: HtmlElement,
    /// The one that confirms is the last, as in the direction of reading, and has the
    /// colour.
    buttons: Vec<(Answer, HtmlElement)>,
}

/// Fills the `dialog` element of a Message, which has `title` in it already.
pub(crate) fn fill(
    document: &Document,
    input: &Rc<Input>,
    node: NodeId,
    dialog: &HtmlElement,
    title: &HtmlElement,
) -> Result<(Message, Vec<Listener>), BackendError> {
    set_attribute(dialog, "role", "alertdialog")?;
    // Scrolls if there is no room for all of it, so that the buttons stay.
    let said = create_element(document, "div")?;
    said.set_class_name("nv-said");
    let text = create_element(document, "p")?;
    text.set_class_name("nv-text");
    text.set_id(&format!("nv-text-{}", node.to_u64()));
    text.set_hidden(true);
    // Until it gets a description of its own.
    set_attribute(dialog, "aria-describedby", &text.id())?;
    said.append_child(title).map_err(failed)?;
    said.append_child(&text).map_err(failed)?;
    dialog.append_child(&said).map_err(failed)?;
    let row = create_element(document, "div")?;
    row.set_class_name("nv-buttons");
    dialog.append_child(&row).map_err(failed)?;
    let (mut buttons, mut listeners) = (Vec::new(), Vec::new());
    for answer in [Answer::Cancel, Answer::Reject, Answer::Confirm] {
        let around = create_element(document, "div")?;
        around.set_class_name("nv-button");
        let button = create_element(document, "button")?;
        set_attribute(&button, "type", "button")?;
        if answer == Answer::Confirm {
            button.set_class_name("nv-primary");
        }
        around.append_child(&button).map_err(failed)?;
        row.append_child(&around).map_err(failed)?;
        listeners.extend(input.answer(node, answer, &button));
        buttons.push((answer, button));
    }
    Ok((Message { text, buttons }, listeners))
}

impl Message {
    pub fn button(&self, answer: Answer) -> Option<&HtmlElement> {
        let mut buttons = self.buttons.iter();
        let found = buttons.find(|(other, _)| *other == answer);
        found.map(|(_, button)| button)
    }

    /// Shows the text of the button that `property` is about, or no button.
    pub fn set_button(&self, property: PropertyId, text: &str) {
        for (answer, button) in &self.buttons {
            if answer.property() == property {
                button.set_text_content(Some(text));
                if let Some(around) = button.parent_element() {
                    let _ = around.toggle_attribute_with_force("hidden", text.is_empty());
                }
            }
        }
    }

    pub fn set_text(&self, text: &str) {
        self.text.set_text_content(Some(text));
        self.text.set_hidden(text.is_empty());
    }
}
