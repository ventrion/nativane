//! An OpenDialog and a SaveDialog: the panels of AppKit, `NSOpenPanel` and `NSSavePanel`.
//!
//! They are sheets with a place in the order of the others, see [`crate::dialog`].

use nativane_core::{Files, InputEvent, NodeId, PropertyId, Value, WidgetKind};
use objc2::rc::Retained;
use objc2_app_kit::{NSModalResponse, NSWindow};

use crate::backend::Shared;
use crate::presence;
use crate::sys::{Panel, Wish};

/// An OpenDialog or a SaveDialog.
pub(crate) struct FileDialog {
    wish: Wish,
    /// The panel, while it is up, with a number by which it is told from those before: one also
    /// ends when the backend takes it down, which is no answer. It does not work a second time.
    shown: Option<(u64, Panel)>,
    /// How the user has ended it, until the core knows.
    response: Option<NSModalResponse>,
    /// AppKit has made no panel for it, and the core does not know yet.
    is_missing: bool,
}

impl FileDialog {
    pub fn new(kind: WidgetKind) -> FileDialog {
        FileDialog {
            wish: Wish {
                is_save: kind == WidgetKind::SaveDialog,
                ..Wish::default()
            },
            shown: None,
            response: None,
            is_missing: false,
        }
    }

    /// Takes a property over. Whether it is one of this kind.
    pub fn set(&mut self, property: PropertyId, value: &Value) -> bool {
        let wish = &mut self.wish;
        match (property, value) {
            (PropertyId::Title, Value::String(title)) => wish.title.clone_from(title),
            (PropertyId::FileName, Value::String(name)) => wish.file_name.clone_from(name),
            (PropertyId::Extensions, Value::Strings(texts)) => wish.extensions = texts.to_vec(),
            (PropertyId::Multiple, Value::Bool(is_on)) => wish.is_multiple = *is_on,
            (PropertyId::Folder, Value::Bool(is_on)) => wish.is_for_folders = *is_on,
            _ => return false,
        }
        true
    }

    pub fn is_up(&self) -> bool {
        self.shown.is_some()
    }
}

impl Shared {
    fn with_files<T>(&self, node: NodeId, work: impl FnOnce(&mut FileDialog) -> T) -> Option<T> {
        self.with_node(node, |entry| entry.files.as_mut().map(work))?
    }

    /// Shows the panel of a node as a sheet of `over`, which is `window` or a sheet over that.
    /// `None` for a node of another kind, and if AppKit makes no panel: the core then hears
    /// that the dialog cannot be shown, and takes it back.
    pub fn show_panel(
        &self,
        node: NodeId,
        window: &NSWindow,
        over: &NSWindow,
    ) -> Option<Retained<NSWindow>> {
        let number = self.windows_made.get();
        self.windows_made.set(number + 1);
        let wish = self.with_files(node, |files| files.wish.clone())?;
        // With nothing borrowed, as the loop may run in it.
        let panel = Panel::new(self.main, &wish);
        self.with_files(node, |files| {
            files.is_missing = panel.is_none();
            files.shown = panel.clone().map(|panel| (number, panel));
        })?;
        let Some(panel) = panel else {
            // Not now: what arrives while the ops are applied does not count.
            self.requests.ask();
            return None;
        };
        let own = self.own.clone();
        let ended = move |response| {
            if let Some(shared) = own.upgrade() {
                shared.panel_ended(node, number, response);
            }
        };
        presence::show_sheet(window, || panel.begin(over, ended));
        Some(panel.window())
    }

    fn panel_ended(&self, node: NodeId, number: u64, response: NSModalResponse) {
        let is_answer = self.with_files(node, |files| {
            let is_answer = files
                .shown
                .as_ref()
                .is_some_and(|(shown, _)| *shown == number);
            if is_answer {
                files.response = Some(response);
            }
            is_answer
        });
        if is_answer == Some(true) {
            // The turn takes the answer first, see `take_answers`.
            self.requests.ask();
        }
    }

    /// The panel is about to be taken down, which is no answer.
    pub fn forget_panel(&self, node: NodeId) {
        let gone = self.with_files(node, |files| {
            files.response = None;
            files.is_missing = false;
            files.shown.take()
        });
        drop(gone);
    }

    /// Hands over what the user has chosen in the panels, and which dialogs have none.
    pub fn take_answers(&self) {
        let (answers, missing): (Vec<_>, Vec<_>) = {
            let mut nodes = self.nodes.borrow_mut();
            let answered = nodes.iter_mut().filter_map(|(node, entry)| {
                let files = entry.files.as_mut()?;
                let response = files.response.take()?;
                Some((*node, files.shown.as_ref()?.1.clone(), response))
            });
            let answers = answered.collect();
            let missing = nodes.iter_mut().filter_map(|(node, entry)| {
                let files = entry.files.as_mut()?;
                std::mem::take(&mut files.is_missing).then_some(*node)
            });
            (answers, missing.collect())
        };
        for (node, panel, response) in answers {
            let files = panel.answer(response);
            self.sink.push(InputEvent::Files { node, files });
        }
        for node in missing {
            let files = Files::Failed("AppKit has made no panel".into());
            self.sink.push(InputEvent::Files { node, files });
        }
    }
}
