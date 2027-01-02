//! An OpenDialog and a SaveDialog with the dialog that GTK has by itself, as there is no
//! portal in the container of the checks.

// The interface through which its dialog tells what it was asked for. GTK advises
// applications against it, and has no other.
#![allow(deprecated)]

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk4::prelude::*;
use nativane_core::{Action, EventKind, NodeId, PropertyId, Value, WidgetKind};

use crate::support::{Ui, gtk_test, text, wait_until};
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
        self.open_over(self.window, kind, set)
    }

    fn open_over(&self, owner: NodeId, kind: WidgetKind, set: &[(PropertyId, Value)]) -> NodeId {
        let node = self.ui.app.create(kind).unwrap();
        for (property, value) in set {
            self.ui.set(node, *property, value.clone());
        }
        if kind != WidgetKind::Dialog {
            self.ui.listen(node, EventKind::Confirm);
            self.ui.listen(node, EventKind::Cancel);
        }
        self.ui.app.open(node, owner).unwrap();
        node
    }

    /// A Dialog with a TextInput over the window.
    fn open_dialog(&self) -> (NodeId, NodeId) {
        let dialog = self.ui.app.create(WidgetKind::Dialog).unwrap();
        self.ui.set(dialog, PropertyId::Title, text("between"));
        let input = self.ui.add(dialog, WidgetKind::TextInput, &[]);
        self.ui.app.open(dialog, self.window).unwrap();
        self.ui.settle();
        (dialog, input)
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

    /// Presses a key in a dialog for files until that answers.
    #[track_caller]
    fn answer_with(&self, dialog: &gtk4::Window, key: u32) -> (NodeId, EventKind, Option<Value>) {
        let mut events = Vec::new();
        User::at(dialog).press_until(dialog, key, || {
            events.extend(self.ui.take_events());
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

/// A directory with a folder and two files, which goes with this.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("nativane-{name}-{}", std::process::id()));
        std::fs::create_dir_all(path.join("inner")).unwrap();
        for file in ["a.txt", "b.png"] {
            std::fs::write(path.join(file), "").unwrap();
        }
        Folder(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn chooser(dialog: &gtk4::Window) -> gtk4::FileChooser {
    dialog.clone().dynamic_cast().unwrap()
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
fn what_the_user_chooses_arrives_in_every_form() {
    gtk_test(|| {
        let scene = Scene::new();
        let folder = Folder::new("choose");
        for (is_folder, name) in [(false, "a.txt"), (true, "inner")] {
            for multiple in [false, true] {
                let set = [
                    (PropertyId::Folder, is_folder.into()),
                    (PropertyId::Multiple, multiple.into()),
                    extensions(&["txt", "md"]),
                ];
                let node = scene.open(WidgetKind::OpenDialog, &set);
                let dialog = scene.dialog();
                let chooser = chooser(&dialog);
                let action = match is_folder {
                    true => gtk4::FileChooserAction::SelectFolder,
                    false => gtk4::FileChooserAction::Open,
                };
                assert_eq!(chooser.action(), action);
                assert_eq!(chooser.selects_multiple(), multiple);
                let filter = chooser.filter().and_then(|filter| filter.name());
                let expected = (!is_folder).then_some("*.txt, *.md");
                assert_eq!(filter.as_deref(), expected);
                let path = folder.0.join(name);
                let file = gtk4::gio::File::for_path(&path);
                chooser.set_file(&file).unwrap();
                // It reads the folder first.
                wait_until("the choice", || {
                    chooser.file().and_then(|file| file.path()).as_ref() == Some(&path)
                });
                let paths = vec![path.to_str().unwrap().to_owned()];
                let buttons = dialog.clone().downcast::<gtk4::Dialog>().unwrap();
                let mut events = Vec::new();
                wait_until("an answer", || {
                    // It does nothing before it has found the file in the folder.
                    if events.is_empty() && dialog.is_mapped() {
                        buttons.response(gtk4::ResponseType::Accept);
                    }
                    events.extend(scene.ui.take_events());
                    !events.is_empty()
                });
                let paths = Value::Strings(paths.into());
                assert_eq!(events, [(node, EventKind::Confirm, Some(paths))]);
                wait_until("the dialog to go", || scene.dialogs().is_empty());
            }
        }
    });
}

/// Where a portal shows the dialog, it is a window of another process, and GTK keeps the
/// user from nothing of the application. A dialog of GTK that is not modal stands in for it.
#[test]
fn a_dialog_of_another_process_keeps_the_user_from_its_owner_alone() {
    gtk_test(|| {
        let ui = Ui::new();
        let owner = ui.window(300., 200.);
        let column = ui.add(owner, WidgetKind::Column, &[]);
        let name = ui.add(column, WidgetKind::TextInput, &[]);
        let checkbox = ui.add(column, WidgetKind::Checkbox, &[]);
        let other = ui.window(200., 100.);
        let elsewhere = ui.add(other, WidgetKind::TextInput, &[]);
        ui.settle();
        let scene = Scene { ui, window: owner };
        let ui = &scene.ui;
        // By which `User` finds them.
        ui.set(owner, PropertyId::Title, "owner");
        ui.set(other, PropertyId::Title, "other");
        let title = (PropertyId::Title, text("files"));
        let node = scene.open(WidgetKind::OpenDialog, &[title]);
        let dialog = scene.dialog();
        dialog.set_modal(false);

        let [below, beside] = [owner, other].map(|window| ui.gtk_window(window));
        let user = User::at(&dialog);
        user.move_to(&dialog, 700, 0);
        user.move_to(&beside, 0, 500);
        let presses = Rc::new(Cell::new(0));
        let press = gtk4::GestureClick::new();
        press.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let counted = Rc::clone(&presses);
        press.connect_pressed(move |_, _, _, _| counted.set(counted.get() + 1));
        below.add_controller(press);
        let type_and_click = |typed: &str| {
            let user = User::at(&below);
            user.type_text(typed);
            // The others may still be over it, where they came up, and get the click.
            let click = || {
                user.raise(&below);
                user.click(&below, &ui.widget::<gtk4::CheckButton>(checkbox));
                Instant::now()
            };
            let (before, mut clicked) = (presses.get(), click());
            wait_until("a click in the owner", || {
                if clicked.elapsed() > Duration::from_secs(1) {
                    clicked = click();
                }
                presses.get() > before
            });
        };
        type_and_click("no");
        // It is handled after them.
        let user = User::at(&beside);
        user.type_text("yes");
        wait_until("the other window", || {
            ui.value(elsewhere, PropertyId::Value) == text("yes")
        });
        assert_eq!(ui.value(name, PropertyId::Value), text(""));
        assert_eq!(ui.value(checkbox, PropertyId::Checked), false.into());

        ui.app.destroy(node).unwrap();
        wait_until("the dialog to go", || scene.dialogs().is_empty());
        type_and_click("now");
        wait_until("the owner again", || {
            ui.value(checkbox, PropertyId::Checked) == true.into()
        });
        assert_eq!(ui.value(name, PropertyId::Value), text("now"));
    });
}

#[test]
fn a_dialog_that_is_shown_again_stays_behind_a_later_message() {
    gtk_test(|| {
        let scene = Scene::new();
        let ui = &scene.ui;
        let title = |title| [(PropertyId::Title, text(title))];
        let node = scene.open(WidgetKind::OpenDialog, &title("files"));
        scene.dialog();
        ui.set(node, PropertyId::Visible, false);
        wait_until("the dialog to go", || scene.dialogs().is_empty());
        let message = scene.open(WidgetKind::Message, &title("question"));
        let front = scene.dialog();
        ui.set(node, PropertyId::Visible, true);
        wait_until("both", || scene.dialogs().len() == 2);
        ui.settle();
        let mut dialogs = scene.dialogs();
        dialogs.retain(|dialog| *dialog != front);
        let user = User::at(&front);
        assert!(user.is_above(&front, &dialogs[0]));
        user.press(RETURN);
        assert_eq!(scene.answer(), (message, EventKind::Confirm, None));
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
        assert!(!Path::new(&path).exists());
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

/// The window on the screen with this title, once it is there.
#[track_caller]
fn titled_window(title: &str) -> gtk4::Window {
    let find = || {
        let all = gtk4::Window::list_toplevels().into_iter();
        all.filter_map(|window| window.downcast::<gtk4::Window>().ok())
            .find(|window| window.title().as_deref() == Some(title) && window.is_mapped())
    };
    wait_until("a window with a title", || find().is_some());
    find().unwrap()
}

/// The button with which the user cancels a dialog for files.
fn cancel_button(widget: &gtk4::Widget) -> Option<gtk4::Button> {
    if let Some(button) = widget.downcast_ref::<gtk4::Button>()
        && button
            .label()
            .is_some_and(|label| label.ends_with("Cancel"))
    {
        return Some(button.clone());
    }
    let mut children = std::iter::successors(widget.first_child(), WidgetExt::next_sibling);
    children.find_map(|child| cancel_button(&child))
}

/// The user goes to the button to cancel of a dialog, above all other windows.
fn point_at_cancel(dialog: &gtk4::Window) -> (User, gtk4::Button) {
    let user = User::at(dialog);
    user.raise(dialog);
    let button = cancel_button(dialog.upcast_ref()).unwrap();
    wait_until("the button to be there", || button.width() > 0);
    user.point(dialog, &button);
    (user, button)
}

/// The same, and a click on it, which nothing keeps from the dialog.
fn click_cancel(dialog: &gtk4::Window) {
    let (user, _) = point_at_cancel(dialog);
    user.click_again();
}

/// How often a button of the pointer has come up in a window.
fn releases(window: &gtk4::Window) -> Rc<Cell<usize>> {
    let count = Rc::new(Cell::new(0));
    let watch = gtk4::EventControllerLegacy::new();
    watch.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let counted = Rc::clone(&count);
    watch.connect_event(move |_, event| {
        if event.event_type() == gtk4::gdk::EventType::ButtonRelease {
            counted.set(counted.get() + 1);
        }
        gtk4::glib::Propagation::Proceed
    });
    window.add_controller(watch);
    count
}

#[test]
fn a_dialog_behind_another_window_takes_no_input() {
    gtk_test(|| {
        let in_front = [
            WidgetKind::Message,
            WidgetKind::Dialog,
            WidgetKind::OpenDialog,
            WidgetKind::SaveDialog,
        ];
        // Also one over a Dialog, with the other over the Window.
        for (over_dialog, kind) in [false, true]
            .into_iter()
            .flat_map(|over_dialog| in_front.map(|kind| (over_dialog, kind)))
        {
            let scene = Scene::new();
            let ui = &scene.ui;
            let owner = match over_dialog {
                true => scene.open_dialog().0,
                false => scene.window,
            };
            let title = (PropertyId::Title, text("behind"));
            let node = scene.open_over(owner, WidgetKind::OpenDialog, &[title]);
            let behind = titled_window("behind");
            let (other, input) = match kind {
                WidgetKind::Dialog => {
                    let (other, input) = scene.open_dialog();
                    // The user finds a window by its title.
                    ui.set(other, PropertyId::Title, text("in front"));
                    (other, Some(input))
                }
                _ => {
                    let title = (PropertyId::Title, text("in front"));
                    (scene.open(kind, &[title]), None)
                }
            };
            ui.settle();
            let front = match kind {
                WidgetKind::Dialog => {
                    let widget: gtk4::Widget = ui.widget(input.unwrap());
                    widget.root().and_downcast::<gtk4::Window>().unwrap()
                }
                _ => titled_window("in front"),
            };
            wait_until("the front one", || front.is_mapped());
            // Where it does not cover the other one.
            User::at(&front).move_to(&front, 700, 500);
            // Under a grab, GTK gives a click to the window that has it.
            let clicks = releases(&front);
            let (user, _) = point_at_cancel(&behind);
            user.click_again();
            wait_until("the click in the front one", || clicks.get() > 0);
            // What the user does in the front one is handled after that click.
            match input {
                Some(input) => {
                    User::at(&front).type_text("x");
                    wait_until("the letter", || {
                        ui.value(input, PropertyId::Value) == text("x")
                    });
                    ui.app.destroy(other).unwrap();
                }
                None => {
                    let (answered, ..) = if kind == WidgetKind::Message {
                        User::at(&front).press(RETURN);
                        scene.answer()
                    } else {
                        scene.answer_with(&front, ESCAPE)
                    };
                    assert_eq!(answered, other, "over a Dialog: {over_dialog}, {kind:?}");
                }
            }
            wait_until("the front one to go", || !front.is_visible());
            ui.settle();
            assert_eq!(ui.take_events(), []);
            assert!(behind.is_mapped());
            // Now the click does what it does.
            click_cancel(&behind);
            assert_eq!(scene.answer(), (node, EventKind::Cancel, None));
        }
    });
}

/// A Dialog that was hidden and is shown again was opened before the dialog for files, and
/// so comes up behind it.
#[test]
fn a_dialog_stays_in_front_of_one_that_comes_back_behind_it() {
    gtk_test(|| {
        let scene = Scene::new();
        let ui = &scene.ui;
        let (behind, _) = scene.open_dialog();
        let title = (PropertyId::Title, text("files"));
        let node = scene.open(WidgetKind::OpenDialog, &[title]);
        let dialog = titled_window("files");
        ui.set(behind, PropertyId::Visible, false);
        ui.settle();
        ui.set(behind, PropertyId::Visible, true);
        ui.settle();
        let below = titled_window("between");
        let user = User::at(&dialog);
        assert!(user.is_above(&dialog, &below));
        click_cancel(&dialog);
        assert_eq!(scene.answer(), (node, EventKind::Cancel, None));
    });
}

/// Hidden means closed: what has changed meanwhile counts for the new one, also where it is
/// the owner that was hidden.
#[test]
fn a_dialog_comes_back_with_its_properties_after_its_owner_was_hidden() {
    gtk_test(|| {
        // What is hidden: the owner, or the Window that the owner is over.
        for (over_dialog, hides_window) in [(false, true), (true, false), (true, true)] {
            let scene = Scene::new();
            let ui = &scene.ui;
            let owner = match over_dialog {
                true => scene.open_dialog().0,
                false => scene.window,
            };
            let set = [
                (PropertyId::Title, text("First")),
                (PropertyId::FileName, text("first.txt")),
                extensions(&["txt"]),
            ];
            let node = scene.open_over(owner, WidgetKind::SaveDialog, &set);
            let dialog = titled_window("First");
            let hidden = if hides_window { scene.window } else { owner };
            ui.set(hidden, PropertyId::Visible, false);
            wait_until("the dialog to go", || !dialog.is_visible());
            ui.set(node, PropertyId::Title, text("Again"));
            ui.set(node, PropertyId::FileName, text("second.md"));
            let (property, value) = extensions(&["md"]);
            ui.set(node, property, value);
            ui.set(hidden, PropertyId::Visible, true);
            let new = chooser(&titled_window("Again"));
            assert_eq!(new.current_name().as_deref(), Some("second.md"));
            let filter = new.filter().and_then(|filter| filter.name());
            assert_eq!(filter.as_deref(), Some("*.md"));
            assert_eq!(ui.take_events(), []);
        }
    });
}

/// The bar with the path in the dialog of GTK.
fn path_bar(widget: &gtk4::Widget) -> Option<gtk4::Widget> {
    if widget.type_().name() == "GtkPathBar" {
        return Some(widget.clone());
    }
    let mut children = std::iter::successors(widget.first_child(), WidgetExt::next_sibling);
    children.find_map(|child| path_bar(&child))
}

/// GTK reads the folders of the path one after the other, and has done so after about ten
/// rounds of the loop. A dialog that goes in between leaves the rest to come, which GTK
/// then complains about, or ends the program.
#[test]
fn a_dialog_can_go_while_gtk_reads_its_folder() {
    gtk_test(|| {
        let scene = Scene::new();
        let ui = &scene.ui;
        for rounds in 0..15 {
            let title = format!("reads {rounds}");
            let set = [(PropertyId::Title, text(&title))];
            let node = scene.open(WidgetKind::SaveDialog, &set);
            // At once, as the loop runs a turn only when there is nothing else to do.
            ui.app.run_turn().unwrap();
            let bar = path_bar(titled_window(&title).upcast_ref());
            let bar = bar.unwrap().downgrade();
            let mut left = rounds;
            wait_until("the loop to go round", || {
                left -= 1;
                left < 0
            });
            ui.app.destroy(node).unwrap();
            ui.app.run_turn().unwrap();
            // GTK goes on with the bar, and puts the buttons for the folders into it.
            wait_until("GTK to have read a folder", || {
                let bar = bar.upgrade().expect("the bar is still in use");
                let scrolled = bar.first_child().and_downcast::<gtk4::ScrolledWindow>();
                let buttons = scrolled.unwrap().child().unwrap().first_child().unwrap();
                buttons.first_child().is_some()
            });
        }
        assert_eq!(ui.take_events(), []);
    });
}
