//! The parts of the widget in a NativeHost, of which the application tells the inspection,
//! and what an agent asks of the widget. Section 6 of the architecture document.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use crate::turn::Work;
use crate::{
    Action, ActionError, Application, EventKind, InputEvent, NodeId, Rect, UsageError, Value,
    WidgetKind,
};

/// A place in the widget of a NativeHost that has a name, such as a bar of a chart.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    /// By which it is clicked. Not empty, and no other part of the host has it.
    pub name: String,
    /// What it shows or means, for people, such as "Jan: 40".
    pub text: String,
    /// Where it is in the host, in logical pixels.
    pub frame: Rect,
}

/// What an application has told of the parts of a host.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parts {
    /// Those that can be used, in their order.
    pub parts: Vec<Part>,
    /// What is wrong with the others, for the developer, each thing once.
    pub wrong: Vec<String>,
}

/// The function that tells the parts of a host.
pub(crate) type PartsSource = Rc<RefCell<dyn FnMut() -> Vec<Part>>>;

impl Application {
    /// Has a function tell the parts of the widget in a NativeHost, in place of the one
    /// before, or none. It is asked for a request of the inspection that tells of the
    /// node, and to find the part that is clicked, and only then, so the parts may change
    /// without a word.
    ///
    /// It only [computes](Self::compute).
    pub fn set_parts(
        &self,
        host: NodeId,
        parts: Option<Box<dyn FnMut() -> Vec<Part>>>,
    ) -> Result<(), UsageError> {
        let new = parts.map(|tell| Rc::new(RefCell::new(tell)) as PartsSource);
        // Dropped once the tree has been released, as with a handler.
        let _old = self.inner.tree.borrow_mut().set_parts(host, new.as_ref())?;
        Ok(())
    }

    /// The parts of the widget in a NativeHost, asked for now. `None` if nobody tells
    /// them, and while the function that does is running.
    pub fn parts(&self, host: NodeId) -> Result<Option<Parts>, UsageError> {
        let Some(source) = self.inner.tree.borrow().parts(host)? else {
            return Ok(None);
        };
        let Ok(mut tell) = source.try_borrow_mut() else {
            return Ok(None);
        };
        let told = self.compute(&mut *tell);
        let mut parts = Parts::default();
        let mut names = HashSet::new();
        let mut wrongs = HashSet::new();
        for part in told {
            let Rect {
                x,
                y,
                width,
                height,
            } = part.frame;
            let is_frame = [x, y, width, height].iter().all(|n| n.is_finite());
            let wrong = if part.name.is_empty() {
                Some("a part has no name".to_owned())
            } else if !is_frame || width < 0.0 || height < 0.0 {
                Some(format!("the frame of the part {:?} is none", part.name))
            } else if !names.insert(part.name.clone()) {
                Some(format!("several parts have the name {:?}", part.name))
            } else {
                None
            };
            match wrong {
                Some(wrong) if !wrongs.insert(wrong.clone()) => {}
                Some(wrong) => parts.wrong.push(wrong),
                None => parts.parts.push(part),
            }
        }
        Ok(Some(parts))
    }

    /// Whether a NativeHost tells what its widget shows: its
    /// [`value`](crate::PropertyId::HostedValue) has been set or bound, also to an empty
    /// one. `false` for a node of another kind.
    pub fn tells_value(&self, host: NodeId) -> Result<bool, UsageError> {
        Ok(self.inner.tree.borrow().node(host)?.tells_value)
    }

    /// The part with this name, or an error that says which there are.
    pub(crate) fn part_named(&self, host: NodeId, name: &str) -> Result<Part, ActionError> {
        let told = self.parts(host).ok().flatten().unwrap_or_default().parts;
        let names: Vec<_> = told.iter().take(12).map(|part| part.name.clone()).collect();
        let more = if told.len() > 12 { ", ..." } else { "" };
        let found = told.into_iter().find(|part| part.name == name);
        found.ok_or_else(|| {
            ActionError::Failed(match names.is_empty() {
                true => "the widget has no parts now".to_owned(),
                false => {
                    let there = names.join(", ");
                    format!("there is no part {name:?}, only: {there}{more}")
                }
            })
        })
    }

    /// What an agent asks of the widget in a host goes to the application, as only that
    /// knows what the widget does with it. The answer comes with the next turn.
    pub(crate) fn ask_host(&self, host: NodeId, action: &Action) -> Result<(), ActionError> {
        let (event, text) = match action {
            Action::SetValue(Value::String(text)) => (EventKind::SetValue, text),
            Action::ClickPart(name) => (EventKind::ClickPart, name),
            _ => return Err(ActionError::Unsupported),
        };
        if self.has_handler(host, event) != Ok(true) {
            return Err(ActionError::Unsupported);
        }
        if event == EventKind::ClickPart {
            self.part_named(host, text)?;
        }
        self.inner.enqueue(Work::Input {
            event: InputEvent::Ask {
                node: host,
                event,
                text: text.clone(),
            },
            echo: false,
            seen: None,
        });
        Ok(())
    }
}

impl crate::tree::Tree {
    /// Returns the previous function, to be dropped when the tree is not borrowed.
    #[must_use = "drop the function only when the tree is no longer borrowed"]
    fn set_parts(
        &mut self,
        host: NodeId,
        parts: Option<&PartsSource>,
    ) -> Result<Option<PartsSource>, UsageError> {
        let node = self.node_mut(host)?;
        match node.kind() {
            WidgetKind::NativeHost => Ok(std::mem::replace(&mut node.parts, parts.cloned())),
            kind => Err(UsageError::NotAHost(kind)),
        }
    }

    fn parts(&self, host: NodeId) -> Result<Option<PartsSource>, UsageError> {
        let node = self.node(host)?;
        match node.kind() {
            WidgetKind::NativeHost => Ok(node.parts.clone()),
            kind => Err(UsageError::NotAHost(kind)),
        }
    }
}
