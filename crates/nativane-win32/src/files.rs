//! An OpenDialog and a SaveDialog: the common item dialogs of Windows, each on a thread of its
//! own, see [`crate::sys::OpenFiles`].
//!
//! They have their place in the order of the Dialogs, see [`crate::dialog`], but there is no
//! window of ours. Windows would disable the owner itself, and does not touch one that is
//! disabled already, so the backend decides about that as for every other Dialog.

use std::sync::Arc;
use std::time::Duration;

use nativane_core::{InputEvent, NodeId, PropertyId, Value, WidgetKind};

use crate::backend::{self, Shared};
use crate::sys::{self, OpenFiles, Wish};

/// How long the end of the application waits for a dialog to close. One that asks a server that
/// does not answer closes later.
const PATIENCE: Duration = Duration::from_secs(2);

/// An OpenDialog or a SaveDialog.
pub(crate) struct FileDialog {
    pub wish: Wish,
    /// The dialog on the screen.
    pub shown: Option<OpenFiles>,
}

impl FileDialog {
    pub fn new(kind: WidgetKind) -> FileDialog {
        let wish = Wish {
            is_save: kind == WidgetKind::SaveDialog,
            ..Wish::default()
        };
        FileDialog { wish, shown: None }
    }

    /// Takes a property over. Whether it is one of this kind.
    pub fn set(&mut self, property: PropertyId, value: &Value) -> bool {
        let wish = &mut self.wish;
        match (property, value) {
            (PropertyId::Title, _) => wish.title = backend::text(value),
            (PropertyId::FileName, _) => wish.file_name = backend::text(value),
            (PropertyId::Extensions, Value::Strings(texts)) => wish.extensions = texts.to_vec(),
            (PropertyId::Multiple, Value::Bool(is_on)) => wish.is_multiple = *is_on,
            (PropertyId::Folder, Value::Bool(is_on)) => wish.is_for_folders = *is_on,
            _ => return false,
        }
        true
    }
}

impl Shared {
    /// Shows the dialog of Windows, over the window of its owner, which is disabled by now.
    pub fn show_files(&self, node: NodeId) {
        let owner = self.owner_of(node).and_then(|owner| self.window(owner));
        let mut nodes = self.nodes.borrow_mut();
        let files = nodes.get_mut(&node).and_then(|entry| entry.files.as_mut());
        let (Some(owner), Some(files)) = (owner, files) else {
            return;
        };
        let requests = Arc::clone(&self.requests);
        // The turn takes the answer first, see `take_answers`.
        let wake = move || requests.ask();
        files.shown = Some(OpenFiles::new(files.wish.clone(), owner, wake));
        // One whose thread could not start has its answer already.
        self.requests.ask();
    }

    /// Has the user operate the dialog for files of a node, or not. Nothing for other nodes.
    pub fn cover_files(&self, node: NodeId, is_covered: bool) {
        let nodes = self.nodes.borrow();
        let files = nodes.get(&node).and_then(|entry| entry.files.as_ref());
        if let Some(shown) = files.and_then(|files| files.shown.as_ref()) {
            shown.cover(is_covered);
        }
    }

    /// Takes back a dialog of Windows that is not there yet and would come up in front of
    /// what is over it by now. It is shown once that is gone.
    pub fn withdraw_files(&self, node: NodeId) {
        let late = {
            let mut nodes = self.nodes.borrow_mut();
            let files = nodes.get_mut(&node).and_then(|entry| entry.files.as_mut());
            files.and_then(|files| files.shown.take_if(|shown| shown.is_on_its_way()))
        };
        self.stop_files(late);
    }

    /// Hands over what the user has chosen in the dialogs of Windows.
    pub fn take_answers(&self) {
        let answers: Vec<_> = {
            let mut nodes = self.nodes.borrow_mut();
            let shown = nodes.iter_mut().filter_map(|(node, entry)| {
                let shown = entry.files.as_mut()?.shown.as_mut()?;
                Some((*node, shown.take_answer()?))
            });
            shown.collect()
        };
        for (node, files) in answers {
            self.sink.push(InputEvent::Files { node, files });
        }
    }

    /// Has dialogs closed without an answer.
    pub fn stop_files(&self, all: impl IntoIterator<Item = OpenFiles>) {
        let mut leaving = self.leaving.borrow_mut();
        leaving.retain(|thread| !thread.is_finished());
        leaving.extend(all.into_iter().filter_map(OpenFiles::stop));
    }

    /// Closes all dialogs at the end of the application and waits for their threads, which must
    /// not outlive the library that they run in.
    pub fn end_files(&self) {
        let shown: Vec<_> = {
            let mut nodes = self.nodes.borrow_mut();
            let shown = nodes.values_mut();
            shown
                .filter_map(|entry| entry.files.as_mut()?.shown.take())
                .collect()
        };
        self.stop_files(shown);
        sys::wait_for(self.leaving.take(), PATIENCE);
    }
}
