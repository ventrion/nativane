//! An OpenDialog and a SaveDialog: GTK's `FileDialog`, which shows that of the desktop
//! through a portal where there is one, and else one of its own.
//!
//! Its dialog takes the properties that it has when it is shown, and can neither be hidden
//! nor changed. So one that is hidden is cancelled, and a new one comes up later.

use std::path::Path;
use std::rc::Weak;
use std::time::Duration;

use gtk4::prelude::*;
use gtk4::{gio, glib};
use nativane_core::{Files, NodeId, PropertyId, Value, WidgetKind};

use crate::backend::Shared;
use crate::controls::without_nul;
use crate::dialog::{group_of, keeping_grab};

/// Tells GLib the name of the program, unless the application has: it learns it only from
/// arguments, which it does not get here. GTK notes who has used a file that was chosen in
/// its dialog, and crashes without a name.
pub(crate) fn name_program() {
    let program = std::env::current_exe().ok();
    let name = program.as_deref().and_then(Path::file_name);
    let name = name.map_or("nativane".into(), std::ffi::OsStr::to_string_lossy);
    if glib::prgname().is_none() {
        glib::set_prgname(Some(&*name));
    }
}

/// Keeps the bar with the path in the dialog of GTK for a while after the dialog has gone,
/// whoever has closed it.
///
/// GTK reads the folders of the path one after the other. When the bar goes meanwhile, it
/// stops, and then takes the buttons that it has made so far out of a box that is no longer
/// there (4.18, `gtk_path_bar_set_file_finish`): it reads memory that it has given back, and
/// the program may end with that. A bar that is still there is not told to stop, and GTK
/// reads the rest and is done. It does not say when, so the time is one that no folder needs
/// which answers at all.
fn keep_path_bar(window: &gtk4::Window) {
    const LONG_ENOUGH: Duration = Duration::from_secs(60);
    let Some(bar) = path_bar(window.upcast_ref()) else {
        return;
    };
    window.connect_destroy(move |_| {
        let bar = bar.clone();
        glib::timeout_add_local_once(LONG_ENOUGH, move || drop(bar));
    });
}

fn path_bar(widget: &gtk4::Widget) -> Option<gtk4::Widget> {
    if widget.type_().name() == "GtkPathBar" {
        return Some(widget.clone());
    }
    let mut children = std::iter::successors(widget.first_child(), WidgetExt::next_sibling);
    children.find_map(|child| path_bar(&child))
}

/// An OpenDialog or a SaveDialog.
#[derive(Default)]
pub(crate) struct FileDialog {
    title: String,
    extensions: Vec<String>,
    file_name: String,
    is_multiple: bool,
    is_for_folders: bool,
    shown: Option<Shown>,
}

/// The dialog on the screen, which goes with this.
struct Shown {
    cancellable: gio::Cancellable,
    /// The window of the dialog that GTK has by itself. None is there for a portal.
    window: Option<glib::WeakRef<gtk4::Window>>,
}

impl Drop for Shown {
    fn drop(&mut self) {
        self.cancellable.cancel();
    }
}

impl FileDialog {
    fn set(&mut self, property: PropertyId, value: &Value) {
        match (property, value) {
            (PropertyId::Title, Value::String(title)) => self.title = without_nul(title),
            (PropertyId::FileName, Value::String(name)) => self.file_name = without_nul(name),
            (PropertyId::Extensions, Value::Strings(texts)) => self.extensions = texts.to_vec(),
            (PropertyId::Multiple, Value::Bool(is_on)) => self.is_multiple = *is_on,
            (PropertyId::Folder, Value::Bool(is_on)) => self.is_for_folders = *is_on,
            _ => {}
        }
    }

    /// The dialog of GTK as the properties are now.
    fn make(&self) -> gtk4::FileDialog {
        let dialog = gtk4::FileDialog::new();
        dialog.set_modal(true);
        if !self.title.is_empty() {
            dialog.set_title(&self.title);
        }
        if !self.file_name.is_empty() {
            dialog.set_initial_name(Some(&self.file_name));
        }
        if !self.extensions.is_empty() && !self.is_for_folders {
            let filter = gtk4::FileFilter::new();
            for extension in &self.extensions {
                filter.add_suffix(extension);
            }
            // The user sees it, and it needs no translation.
            let patterns: Vec<_> = self.extensions.iter().map(|e| format!("*.{e}")).collect();
            filter.set_name(Some(&patterns.join(", ")));
            let filters = gio::ListStore::new::<gtk4::FileFilter>();
            filters.append(&filter);
            dialog.set_filters(Some(&filters));
            dialog.set_default_filter(Some(&filter));
        }
        dialog
    }
}

impl Shared {
    /// Takes a property over. Whether the node is of this kind.
    pub fn set_file_dialog(&self, node: NodeId, property: PropertyId, value: &Value) -> bool {
        let mut dialogs = self.file_dialogs.borrow_mut();
        let dialog = dialogs.get_mut(&node);
        dialog.map(|dialog| dialog.set(property, value)).is_some()
    }

    /// Shows the dialog of the platform, over the window of `owner`.
    pub fn show_files(&self, node: NodeId, kind: WidgetKind, owner: NodeId) {
        let Some(owner) = self.gtk_window(owner) else {
            return;
        };
        let cancellable = gio::Cancellable::new();
        let (made, is_multiple, is_for_folders) = {
            let mut dialogs = self.file_dialogs.borrow_mut();
            let Some(dialog) = dialogs.get_mut(&node) else {
                return;
            };
            dialog.shown = Some(Shown {
                cancellable: cancellable.clone(),
                window: None,
            });
            (dialog.make(), dialog.is_multiple, dialog.is_for_folders)
        };
        let (parent, stop) = (Some(&owner), Some(&cancellable));
        let end = Ending {
            shared: self.weak(),
            node,
            cancellable: cancellable.clone(),
        };
        let one = |file: gio::File| vec![file];
        let before = gtk4::Window::list_toplevels();
        match (kind, is_for_folders, is_multiple) {
            (WidgetKind::SaveDialog, ..) => {
                made.save(parent, stop, move |result| end.with(result.map(one)));
            }
            (_, false, false) => made.open(parent, stop, move |result| end.with(result.map(one))),
            (_, true, false) => {
                made.select_folder(parent, stop, move |result| end.with(result.map(one)));
            }
            (_, false, true) => {
                made.open_multiple(parent, stop, move |result| end.with(result.map(all)));
            }
            (_, true, true) => {
                made.select_multiple_folders(parent, stop, move |result| {
                    end.with(result.map(all));
                });
            }
        }
        self.group_files_with(&owner);
        let window = gtk4::Window::list_toplevels()
            .into_iter()
            .filter(|window| !before.contains(window))
            .filter_map(|window| window.downcast::<gtk4::Window>().ok())
            .find(|window| window.transient_for().as_ref() == Some(&owner));
        window.iter().for_each(keep_path_bar);
        let mut dialogs = self.file_dialogs.borrow_mut();
        let shown = dialogs
            .get_mut(&node)
            .and_then(|dialog| dialog.shown.as_mut());
        if let Some(shown) = shown {
            shown.window = window.map(|window| window.downgrade());
        }
    }

    /// The window of the dialog for files of a node, if GTK shows one of its own.
    pub fn files_window(&self, node: NodeId) -> Option<gtk4::Window> {
        let dialogs = self.file_dialogs.borrow();
        dialogs
            .get(&node)?
            .shown
            .as_ref()?
            .window
            .as_ref()?
            .upgrade()
    }

    /// Takes the dialog of the platform from the screen, if it is there, without an answer.
    pub fn hide_files(&self, node: NodeId) {
        let shown = {
            let mut dialogs = self.file_dialogs.borrow_mut();
            dialogs
                .get_mut(&node)
                .and_then(|dialog| dialog.shown.take())
        };
        // With nothing borrowed, as GTK may call back.
        drop(shown);
    }

    /// The dialog that GTK shows by itself keeps the user from all windows of its group. So
    /// it belongs into that of its owner, as all that is over it, and other Windows go on.
    fn group_files_with(&self, owner: &gtk4::Window) {
        for window in gtk4::Window::list_toplevels() {
            if let Ok(window) = window.downcast::<gtk4::Window>()
                && window.is_modal()
                && window.transient_for().as_ref() == Some(owner)
            {
                let group = group_of(owner);
                if window.group() != group {
                    keeping_grab(&window, || group.add_window(&window));
                }
            }
        }
    }
}

fn all(files: gio::ListModel) -> Vec<gio::File> {
    files.iter::<gio::File>().filter_map(Result::ok).collect()
}

/// What waits for the answer of a dialog.
struct Ending {
    shared: Weak<Shared>,
    node: NodeId,
    cancellable: gio::Cancellable,
}

impl Ending {
    fn with(self, result: Result<Vec<gio::File>, glib::Error>) {
        let Some(shared) = self.shared.upgrade() else {
            return;
        };
        // Taken from the screen by the application.
        if self.cancellable.is_cancelled() {
            return;
        }
        let files = match result {
            Ok(files) => chosen(&files),
            Err(error)
                if error.matches(gtk4::DialogError::Dismissed)
                    || error.matches(gtk4::DialogError::Cancelled) =>
            {
                Files::Cancelled
            }
            Err(error) => Files::Failed(error.message().to_owned()),
        };
        shared.answer_files(self.node, files);
    }
}

/// The paths as texts, or the names of those that have none.
fn chosen(files: &[gio::File]) -> Files {
    let path = |file: &gio::File| {
        file.path()
            .as_deref()
            .and_then(Path::to_str)
            .map(Into::into)
    };
    let paths: Vec<Option<String>> = files.iter().map(path).collect();
    let nameless = files.iter().zip(&paths).filter(|(_, path)| path.is_none());
    let nameless: Vec<_> = nameless.map(|(file, _)| name(file)).collect();
    if nameless.is_empty() {
        Files::Chosen(paths.into_iter().flatten().collect())
    } else {
        Files::WithoutPath(nameless)
    }
}

/// What the user knows a file by that has no path which is a text.
fn name(file: &gio::File) -> String {
    match file.path() {
        Some(path) => path.display().to_string(),
        None => file.uri().into(),
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    use super::*;

    #[test]
    fn one_file_without_a_path_spoils_the_choice() {
        let good = gio::File::for_path("/tmp/a b é.txt");
        let bytes = gio::File::for_path(OsStr::from_bytes(b"/tmp/b\xffd"));
        let far = gio::File::for_uri("sftp://example.org/c.txt");
        let paths = vec!["/tmp/a b é.txt".to_owned()];
        assert_eq!(chosen(std::slice::from_ref(&good)), Files::Chosen(paths));
        let names = vec!["/tmp/b\u{fffd}d".into(), "sftp://example.org/c.txt".into()];
        assert_eq!(chosen(&[good, bytes, far]), Files::WithoutPath(names));
    }
}
