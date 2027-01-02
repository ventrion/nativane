//! Typing with an input method: Fcitx 5 in the session of the test, and the keys of a user.
//! Only the engines for Chinese and Korean: between them they compose in the two ways
//! that differ here, with a list to choose from, and a syllable that any other key ends.

use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use nativane_core::{Action, EventKind, NodeId, PropertyId, WidgetKind};

use crate::support::{Ui, gtk_test, text, wait_until};
use crate::x11::{BACKSPACE, ESCAPE, RETURN, SPACE, User};

/// Asks or tells the daemon of the session, and returns whether it answered.
fn fcitx5_remote(words: &[&str]) -> bool {
    let mut remote = Command::new("fcitx5-remote");
    remote
        .args(words)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    remote.status().is_ok_and(|status| status.success())
}

/// Whether the daemon is on the bus of the session. `fcitx5-remote` cannot be asked before: the
/// bus starts a daemon for it, one without the engines, which then has the name.
fn is_on_the_bus() -> bool {
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).unwrap();
    let answer = bus.call_sync(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "NameHasOwner",
        Some(&("org.fcitx.Fcitx5",).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        -1,
        gio::Cancellable::NONE,
    );
    answer.unwrap().get::<(bool,)>().unwrap().0
}

/// Fcitx 5 with both engines, which every text control that gets the focus types with.
/// Ends it, and puts the setting of GTK back, when dropped. A process starts only one:
/// GTK does not find its way to a second one.
struct InputMethod {
    daemon: Child,
    config: PathBuf,
    module: Option<glib::GString>,
}

impl InputMethod {
    fn start() -> InputMethod {
        let config = std::env::temp_dir().join(format!("fcitx-{}", std::process::id()));
        fs::create_dir_all(config.join("fcitx5")).unwrap();
        let profile = "[Groups/0]\nName=Default\nDefault Layout=us\nDefaultIM=pinyin\n\
             [Groups/0/Items/0]\nName=keyboard-us\n[Groups/0/Items/1]\nName=pinyin\n\
             [Groups/0/Items/2]\nName=hangul\n[GroupOrder]\n0=Default\n";
        fs::write(config.join("fcitx5/profile"), profile).unwrap();
        let behaviour = "[Behavior]\nActiveByDefault=True\nShareInputState=All\n";
        fs::write(config.join("fcitx5/config"), behaviour).unwrap();
        let daemon = Command::new("fcitx5")
            .env("XDG_CONFIG_HOME", &config)
            .env("XDG_DATA_HOME", config.join("data"))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("fcitx5, which the image of the checks has");
        let settings = gtk4::Settings::default().unwrap();
        let module = settings.gtk_im_module();
        settings.set_gtk_im_module(Some("fcitx"));
        let method = InputMethod {
            daemon,
            config,
            module,
        };
        // A field that gets the focus before the daemon is there is connected late.
        wait_until("Fcitx on the bus", is_on_the_bus);
        wait_until("Fcitx to answer", || fcitx5_remote(&[]));
        method
    }
}

impl Drop for InputMethod {
    fn drop(&mut self) {
        let settings = gtk4::Settings::default().unwrap();
        settings.set_gtk_im_module(self.module.as_deref());
        // Nothing here may panic, as the drop of a test that has failed runs it too.
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
        let _ = fs::remove_dir_all(&self.config);
    }
}

/// What an input method shows in a control and has not committed.
#[derive(Clone, Default)]
struct Composed(Rc<RefCell<String>>);

impl Composed {
    fn watch(ui: &Ui, node: NodeId) -> Composed {
        let composed = Composed::default();
        let own = composed.clone();
        let note = move |text: &str| *own.0.borrow_mut() = text.to_owned();
        if let Some(entry) = ui
            .widget::<gtk4::Widget>(node)
            .downcast_ref::<gtk4::Entry>()
        {
            let delegate = entry.delegate().and_downcast::<gtk4::Text>().unwrap();
            delegate.connect_preedit_changed(move |_, text| note(text));
        } else {
            let area = ui.widget::<gtk4::Widget>(node);
            let view = area.first_child().and_downcast::<gtk4::ScrolledWindow>();
            let view = view.unwrap().child().and_downcast::<gtk4::TextView>();
            view.unwrap()
                .connect_preedit_changed(move |_, text| note(text));
        }
        composed
    }

    /// Waits until the field types with the input method, which GTK connects to it on
    /// its own time: until then a key comes into the field as it is, or is lost. Types
    /// one letter after the other until one is composed, and takes it back.
    fn wait_for_the_method(&self, engine: &str, ui: &Ui, field: NodeId, user: &User) {
        let start = Instant::now();
        loop {
            let method = "the input method takes no key";
            assert!(start.elapsed() < Duration::from_secs(30), "{method}");
            // It is off now and then for a control that it has just learnt of.
            fcitx5_remote(&["-s", engine]);
            fcitx5_remote(&["-o"]);
            ui.set(field, PropertyId::Value, "");
            user.type_text("n");
            // Long enough for an engine that loads its words: a key that is typed again
            // before the first one is answered would arrive later, as it is.
            let typed = Instant::now();
            wait_until("a letter or a moment", || {
                !self.0.borrow().is_empty()
                    || ui.value(field, PropertyId::Value) != text("")
                    || typed.elapsed() > Duration::from_secs(2)
            });
            if self.0.borrow().is_empty() {
                continue;
            }
            while !self.0.borrow().is_empty() {
                let before = self.0.borrow().clone();
                user.press(BACKSPACE);
                wait_until("a letter less", || *self.0.borrow() != before);
            }
            ui.settle();
            if ui.value(field, PropertyId::Value) == text("") {
                break;
            }
        }
        ui.take_events();
    }

    fn type_text(&self, user: &User, keys: &str) {
        user.type_text(keys);
        wait_until("the composition", || !self.0.borrow().is_empty());
    }

    fn wait_for_end(&self) {
        wait_until("the composition to end", || self.0.borrow().is_empty());
    }
}

/// A window, or a Dialog in front of one, with a text control that has the focus.
fn scene(ui: &Ui, kind: WidgetKind, is_dialog: bool) -> (NodeId, NodeId, Composed, User) {
    let mut window = ui.window(400.0, 300.0);
    ui.set(window, PropertyId::Title, "Form");
    let dialog = is_dialog.then(|| ui.app.create(WidgetKind::Dialog).unwrap());
    if let Some(dialog) = dialog {
        ui.app.open(dialog, window).unwrap();
        ui.set(dialog, PropertyId::Title, "Dialog");
        ui.listen(dialog, EventKind::Closed);
        window = dialog;
    }
    let field = ui.add(window, kind, &[]);
    ui.listen(field, EventKind::Change);
    if kind == WidgetKind::TextInput {
        ui.listen(field, EventKind::Submit);
    }
    ui.settle();
    let user = User::at(&ui.gtk_window(window));
    ui.app.focus(field).unwrap();
    let composed = Composed::watch(ui, field);
    (window, field, composed, user)
}

#[test]
fn typing_with_an_input_method() {
    gtk_test(|| {
        let _method = InputMethod::start();
        what_is_composed_is_told_once_it_is_committed();
        escape_of_a_composition_does_not_close_a_dialog();
        a_syllable_does_not_join_a_text_that_is_written_over_it();
    });
}

fn what_is_composed_is_told_once_it_is_committed() {
    for kind in [WidgetKind::TextInput, WidgetKind::TextArea] {
        let ui = Ui::new();
        let (_, field, composed, user) = scene(&ui, kind, false);
        composed.wait_for_the_method("pinyin", &ui, field, &user);
        composed.type_text(&user, "nihao");
        assert_eq!(ui.take_events(), []);
        assert_eq!(ui.value(field, PropertyId::Value), text(""));
        // Return commits the letters, and neither submits nor starts a line.
        user.press(RETURN);
        composed.wait_for_end();
        wait_until("the change", || !ui.events.borrow().is_empty());
        ui.settle();
        let change = (field, EventKind::Change, Some(text("nihao")));
        assert_eq!(ui.take_events(), [change]);
        assert_eq!(ui.value(field, PropertyId::Value), text("nihao"));

        // Another text of the application ends the composition, and nothing of it
        // comes into the text.
        composed.type_text(&user, "ni");
        ui.set(field, PropertyId::Value, "abc");
        composed.wait_for_end();
        user.press(SPACE);
        wait_until("the space", || !ui.events.borrow().is_empty());
        ui.settle();
        let change = (field, EventKind::Change, Some(text("abc ")));
        assert_eq!(ui.take_events(), [change]);
    }
}

fn escape_of_a_composition_does_not_close_a_dialog() {
    let ui = Ui::new();
    let (dialog, field, composed, user) = scene(&ui, WidgetKind::TextInput, true);
    composed.wait_for_the_method("pinyin", &ui, field, &user);
    composed.type_text(&user, "ni");
    user.press(ESCAPE);
    composed.wait_for_end();
    ui.settle();
    assert_eq!(ui.take_events(), []);
    user.press(ESCAPE);
    wait_until("the dialog to close", || !ui.events.borrow().is_empty());
    assert_eq!(ui.take_events(), [(dialog, EventKind::Closed, None)]);
}

fn a_syllable_does_not_join_a_text_that_is_written_over_it() {
    for kind in [WidgetKind::TextInput, WidgetKind::TextArea] {
        let ui = Ui::new();
        let (_, field, composed, user) = scene(&ui, kind, false);
        composed.wait_for_the_method("hangul", &ui, field, &user);
        composed.type_text(&user, "gks");
        ui.set(field, PropertyId::Value, "abc");
        composed.wait_for_end();
        ui.settle();
        assert_eq!(ui.value(field, PropertyId::Value), text("abc"), "{kind:?}");

        // As an agent writes it.
        ui.set(field, PropertyId::Value, "");
        composed.type_text(&user, "gks");
        ui.settle();
        let action = Action::SetValue(text("agent"));
        ui.app.perform(field, &action).unwrap();
        composed.wait_for_end();
        ui.settle();
        assert_eq!(
            ui.value(field, PropertyId::Value),
            text("agent"),
            "{kind:?}"
        );
        ui.take_events();
    }
}
