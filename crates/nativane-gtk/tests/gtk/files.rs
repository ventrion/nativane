//! An OpenDialog and a SaveDialog with the dialog that GTK has by itself, as there is no
//! portal in the container of the checks.

use gtk4::prelude::*;
use nativane_core::{Action, EventKind, NodeId, PropertyId, Value, WidgetKind};

use crate::support::{Ui, gtk_test, key_presses, text, wait_until};
use crate::x11::{ESCAPE, RETURN, User};

struct Scene {
    ui: Ui,
    window: NodeId,
}

impl Scene {
    fn new() -> Scene {
        let ui = Ui::new();
        let window = ui.window(300., 200.);
        ui.add(window, WidgetKind::TextInput, &[]);
        ui.settle();
        Scene { ui, window }
    }

    fn open(&self, kind: WidgetKind, set: &[(PropertyId, Value)]) -> NodeId {
        let node = self.ui.app.create(kind).unwrap();
        for (property, value) in set {
            self.ui.set(node, *property, value.clone());
        }
        self.ui.listen(node, EventKind::Confirm);
        self.ui.listen(node, EventKind::Cancel);
        self.ui.app.open(node, self.window).unwrap();
        node
    }

    /// The windows on the screen over that of the owner.
    fn dialogs(&self) -> Vec<gtk4::Window> {
        let owner = self.ui.gtk_window(self.window);
        let all = gtk4::Window::list_toplevels().into_iter();
        all.filter_map(|window| window.downcast::<gtk4::Window>().ok())
            .filter(|window| window.transient_for().as_ref() == Some(&owner))
            .filter(gtk4::Window::is_mapped)
            .collect()
    }

    fn dialog(&self) -> gtk4::Window {
        wait_until("the dialog of GTK", || self.dialogs().len() == 1);
        self.dialogs().remove(0)
    }

    /// Presses a key in a dialog until that answers: GTK reads the folder after it has shown
    /// the dialog, and does nothing with the key before.
    #[track_caller]
    fn answer_with(&self, dialog: &gtk4::Window, key: u32) -> (NodeId, EventKind, Option<Value>) {
        let (user, seen) = (User::at(dialog), key_presses(dialog));
        let mut pressed = 0;
        let mut events = Vec::new();
        wait_until("an answer", || {
            events.extend(self.ui.take_events());
            // Not before the last one has arrived.
            if events.is_empty() && dialog.is_mapped() && seen.get() >= pressed {
                user.press(key);
                pressed += 1;
            }
            !events.is_empty()
        });
        assert_eq!(events.len(), 1, "{events:?}");
        events.remove(0)
    }

    #[track_caller]
    fn answer(&self) -> (NodeId, EventKind, Option<Value>) {
        let mut events = Vec::new();
        wait_until("an answer", || {
            events.extend(self.ui.take_events());
            !events.is_empty()
        });
        assert_eq!(events.len(), 1, "{events:?}");
        events.remove(0)
    }
}

fn extensions(all: &[&str]) -> (PropertyId, Value) {
    let all: Vec<_> = all.iter().map(ToString::to_string).collect();
    (PropertyId::Extensions, Value::Strings(all.into()))
}

#[test]
fn escape_cancels_every_form_of_the_dialog() {
    gtk_test(|| {
        let scene = Scene::new();
        let mut forms = vec![(WidgetKind::SaveDialog, vec![])];
        for folder in [false, true] {
            for multiple in [false, true] {
                let set = vec![
                    (PropertyId::Folder, folder.into()),
                    (PropertyId::Multiple, multiple.into()),
                    (PropertyId::Title, text("Which one?")),
                    extensions(&["txt", "md"]),
                ];
                forms.push((WidgetKind::OpenDialog, set));
            }
        }
        for (kind, set) in forms {
            let node = scene.open(kind, &set);
            let dialog = scene.dialog();
            assert!(dialog.is_modal());
            // So that it blocks its owner alone.
            assert_eq!(dialog.group(), scene.ui.gtk_window(scene.window).group());
            if kind == WidgetKind::OpenDialog {
                assert_eq!(dialog.title().as_deref(), Some("Which one?"));
            }
            let answer = scene.answer_with(&dialog, ESCAPE);
            assert_eq!(answer, (node, EventKind::Cancel, None));
            wait_until("the dialog to go", || scene.dialogs().is_empty());
            assert!(scene.ui.app.kind(node).is_err());
        }
    });
}

#[test]
fn a_save_dialog_gives_the_full_path_of_the_name() {
    gtk_test(|| {
        let scene = Scene::new();
        let name = (PropertyId::FileName, text("nobody has this é.txt"));
        let node = scene.open(WidgetKind::SaveDialog, &[name, extensions(&["txt"])]);
        let dialog = scene.dialog();
        let (answered, kind, value) = scene.answer_with(&dialog, RETURN);
        assert_eq!((answered, kind), (node, EventKind::Confirm));
        let Some(Value::String(path)) = value else {
            panic!("no path: {value:?}");
        };
        assert!(path.starts_with('/'), "{path}");
        assert!(path.ends_with("/nobody has this é.txt"), "{path}");
        assert!(!std::path::Path::new(&path).exists());
    });
}

#[test]
fn the_dialog_goes_with_its_node_and_while_it_is_hidden() {
    gtk_test(|| {
        let scene = Scene::new();
        let node = scene.open(WidgetKind::OpenDialog, &[]);
        scene.dialog();
        scene.ui.set(node, PropertyId::Visible, false);
        wait_until("the dialog to go", || scene.dialogs().is_empty());
        scene.ui.set(node, PropertyId::Title, text("Again"));
        scene.ui.set(node, PropertyId::Visible, true);
        assert_eq!(scene.dialog().title().as_deref(), Some("Again"));
        scene.ui.app.destroy(node).unwrap();
        wait_until("the dialog to go", || scene.dialogs().is_empty());
        assert_eq!(scene.ui.take_events(), []);

        let node = scene.open(WidgetKind::OpenDialog, &[]);
        scene.dialog();
        let path = Action::SetValue("/a.txt".into());
        scene.ui.app.perform(node, &path).unwrap();
        let (_, kind, value) = scene.answer();
        assert_eq!(kind, EventKind::Confirm);
        assert_eq!(
            value,
            Some(Value::Strings(vec!["/a.txt".to_owned()].into()))
        );
        wait_until("the dialog to go", || scene.dialogs().is_empty());

        scene.open(WidgetKind::SaveDialog, &[]);
        scene.dialog();
        scene.ui.app.close(scene.window).unwrap();
        wait_until("the end", || scene.ui.app.is_finished());
        assert_eq!(scene.ui.take_events(), []);
    });
}
