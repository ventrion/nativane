//! Copying a text for other programs and reading theirs. A second connection to the
//! display stands for another program: what it has goes through the display.

use std::cell::RefCell;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{gdk, gio, glib};
use nativane_core::{NodeId, PropertyId, Value, WidgetKind};

use crate::support::{Ui, gtk_test, take_warnings, wait_until};
use crate::x11::{CONTROL, DOWN, END, HOME, LEFT, RETURN, RIGHT, User};

struct Scene {
    ui: Ui,
    /// The text control, if there is one.
    control: Option<NodeId>,
    other: gdk::Clipboard,
}

impl Scene {
    fn new() -> Scene {
        let ui = Ui::new();
        let window = ui.window(200., 100.);
        ui.add(window, WidgetKind::Button, &[]);
        ui.settle();
        Scene::around(ui)
    }

    fn around(ui: Ui) -> Scene {
        // Has the name of the display that GTK runs on.
        let own = gdk::Display::default().unwrap();
        let other = gdk::Display::open(Some(own.name().as_str())).unwrap();
        assert_ne!(own, other);
        Scene {
            ui,
            control: None,
            other: other.clipboard(),
        }
    }

    fn paste(&self) -> String {
        let pasted: Rc<RefCell<Vec<String>>> = Rc::default();
        let note = Rc::clone(&pasted);
        let paste = move |text| note.borrow_mut().push(text);
        self.ui.app.paste_text(paste).unwrap();
        wait_until("the answer", || !pasted.borrow().is_empty());
        assert_eq!(self.ui.gtk.take_errors(), []);
        let mut pasted = pasted.take();
        assert_eq!(pasted.len(), 1);
        pasted.remove(0)
    }

    /// What the other program reads.
    fn read(&self) -> Option<String> {
        read(&self.other)
    }

    /// The other program puts something there, and this one hears of it.
    fn give(&self, content: Option<&gdk::ContentProvider>) {
        let own = gdk::Display::default().unwrap().clipboard();
        self.other.set_content(content).unwrap();
        wait_until("the news", || !own.is_local());
    }

    fn give_text(&self, text: &str) {
        self.give(Some(&gdk::ContentProvider::for_value(&text.to_value())));
    }
}

fn read(clipboard: &gdk::Clipboard) -> Option<String> {
    let found: Rc<RefCell<Option<Option<glib::GString>>>> = Rc::default();
    let note = Rc::clone(&found);
    clipboard.read_text_async(gio::Cancellable::NONE, move |text| {
        *note.borrow_mut() = Some(text.ok().flatten());
    });
    wait_until("the text of a clipboard", || found.borrow().is_some());
    found.take().flatten().map(String::from)
}

#[test]
fn another_program_gets_what_was_copied() {
    gtk_test(|| {
        let scene = Scene::new();
        for text in ["https://example.org/?a=1", "a\nb\u{1F600}\n"] {
            scene.ui.app.copy_text(text).unwrap();
            assert!(scene.paste() == text, "in the application");
            let read = scene.read();
            assert!(read.as_deref() == Some(text), "in the other program");
        }
        scene.ui.app.copy_text("").unwrap();
        assert_eq!(scene.paste(), "");
    });
}

#[test]
fn the_text_of_another_program_is_pasted() {
    gtk_test(|| {
        let scene = Scene::new();
        scene.give_text("a\r\nb\rc\n\u{1F600}");
        assert_eq!(scene.paste(), "a\nb\nc\n\u{1F600}");
    });
}

#[test]
fn something_else_or_nothing_is_an_empty_text() {
    gtk_test(|| {
        let scene = Scene::new();
        scene.give_text("a text");
        let picture = glib::Bytes::from_static(b"no text");
        let picture = gdk::ContentProvider::for_bytes("image/png", &picture);
        scene.give(Some(&picture));
        let own = gdk::Display::default().unwrap().clipboard();
        wait_until("the picture", || {
            own.formats().contain_mime_type("image/png")
        });
        assert_eq!(scene.paste(), "");
        scene.ui.app.copy_text("a text").unwrap();
        assert_eq!(scene.paste(), "a text");
        own.set_content(gdk::ContentProvider::NONE).unwrap();
        assert_eq!(scene.paste(), "");
    });
}

#[test]
fn an_application_that_ends_leaves_an_answer_alone() {
    gtk_test(|| {
        let pasted = Rc::new(RefCell::new(Vec::new()));
        let own = gdk::Display::default().unwrap().clipboard();
        {
            let scene = Scene::new();
            scene.give_text("a text");
            let note = Rc::clone(&pasted);
            let paste = move |text: String| note.borrow_mut().push(text);
            scene.ui.app.paste_text(paste).unwrap();
            scene.ui.app.run_turn().unwrap();
            scene.ui.app.quit();
        }
        assert_eq!(Rc::strong_count(&pasted), 1, "the handler is released");
        let read = Rc::new(RefCell::new(false));
        let note = Rc::clone(&read);
        own.read_text_async(gio::Cancellable::NONE, move |_| *note.borrow_mut() = true);
        wait_until("a later question", || *read.borrow());
        assert_eq!(*pasted.borrow(), [""; 0]);
    });
}

/// What [`the_other_program`] is to do, and the file that it writes when it is done.
const JOB: &str = "NATIVANE_TEST_CLIPBOARD";

fn long() -> String {
    "0123456789 \u{e4}\u{1F600}\n".repeat(600_000)
}

/// Longer than what X11 takes at once, and short enough for a control to lay it out soon.
fn pages() -> String {
    "0123456789 \u{e4}\u{1F600}\n".repeat(20_000)
}

/// As long as [`pages`], in one line.
fn line() -> String {
    "0123456789 \u{e4}\u{1F600} ".repeat(20_000)
}

/// Runs [`the_other_program`]. On X11 GDK gives a long text in parts and waits for each to be
/// read, so the two cannot be one process.
fn other_program(job: &str) -> std::process::Child {
    let program = std::env::current_exe().unwrap();
    std::process::Command::new(program)
        .args(["--ignored", "--exact", "clipboard::the_other_program"])
        .env(JOB, job)
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap()
}

/// Has another program read a text and compare it, see [`the_other_program`].
fn read_elsewhere(job: &str) {
    let mut reader = other_program(job);
    let mut status = None;
    wait_until(job, || {
        status = reader.try_wait().unwrap();
        status.is_some()
    });
    assert!(status.unwrap().success(), "{job}");
}

/// Not a test of its own.
#[test]
#[ignore = "the program that other tests start"]
fn the_other_program() {
    let Ok(job) = std::env::var(JOB) else {
        return;
    };
    gtk_test(move || {
        let clipboard = gdk::Display::default().unwrap().clipboard();
        if job == "give" {
            // Not `set_text`, with which GTK 4.18 hangs on X11 when it gives a long text.
            let text = glib::Bytes::from_owned(long().into_bytes());
            let text = gdk::ContentProvider::for_bytes("text/plain;charset=utf-8", &text);
            clipboard.set_content(Some(&text)).unwrap();
            // Until the test puts something else there.
            wait_until("the end", || !clipboard.is_local());
            return;
        }
        let (clipboard, expected) = match job.as_str() {
            "read" => (clipboard, long()),
            "line" => (clipboard, line()),
            _ => {
                let clipboard = match job.as_str() {
                    "selection" => gdk::Display::default().unwrap().primary_clipboard(),
                    _ => clipboard,
                };
                (clipboard, pages())
            }
        };
        // It learns of what is there soon after its start.
        wait_until("the kinds", || {
            clipboard.formats().contains_type(glib::Type::STRING)
        });
        let found: Rc<RefCell<Option<bool>>> = Rc::default();
        let note = Rc::clone(&found);
        clipboard.read_text_async(gio::Cancellable::NONE, move |text| {
            let text = text.unwrap().unwrap();
            *note.borrow_mut() = Some(text == expected.as_str());
        });
        wait_until("the text", || found.borrow().is_some());
        assert_eq!(found.take(), Some(true), "it is another text");
    });
}

#[test]
fn a_long_text_goes_to_another_program_and_comes_from_one() {
    gtk_test(|| {
        let ui = Ui::new();
        ui.window(200., 100.);
        ui.settle();
        let scene = Scene::around(ui);
        scene.ui.app.copy_text(long()).unwrap();
        assert!(scene.paste() == long(), "in the application");
        read_elsewhere("read");

        let mut giver = other_program("give");
        let own = gdk::Display::default().unwrap().clipboard();
        wait_until("the text of the other", || {
            !own.is_local() && own.formats().contains_type(glib::Type::STRING)
        });
        assert!(scene.paste() == long(), "from another program");
        scene.ui.app.copy_text("").unwrap();
        wait_until("the giver", || giver.try_wait().unwrap().is_some());
        assert!(giver.wait().unwrap().success());
    });
}

/// A TextArea with a text, all of it selected with the keyboard.
fn selected(text: &str) -> (Scene, User) {
    let ui = Ui::new();
    let window = ui.window(300., 300.);
    ui.set(window, PropertyId::Title, "Long");
    let column = ui.add(window, WidgetKind::Column, &[]);
    let control = ui.add(column, WidgetKind::TextArea, &[]);
    ui.set(control, PropertyId::Value, text);
    ui.settle();
    let user = User::at(&ui.gtk_window(window));
    let widget: gtk4::Widget = ui.widget(control);
    widget.grab_focus();
    user.chord(&[CONTROL], u32::from('a'));
    let mut scene = Scene::around(ui);
    scene.control = Some(control);
    (scene, user)
}

/// The view of GTK in a TextArea.
fn view_of(ui: &Ui, area: NodeId) -> gtk4::TextView {
    let widget: gtk4::Widget = ui.widget(area);
    let scrolled = widget.first_child().and_downcast::<gtk4::ScrolledWindow>();
    let view = scrolled.unwrap().child().and_downcast::<gtk4::TextView>();
    view.unwrap()
}

/// A window with these controls, each with its value, and the user in front of it.
fn controls<const N: usize>(wanted: [(WidgetKind, &str); N]) -> (Ui, User, [NodeId; N]) {
    let ui = Ui::new();
    let window = ui.window(300., 300.);
    ui.set(window, PropertyId::Title, "Selection");
    let column = ui.add(window, WidgetKind::Column, &[]);
    let nodes = wanted.map(|(kind, value)| {
        let node = ui.add(column, kind, &[]);
        ui.set(node, PropertyId::Value, value);
        node
    });
    ui.settle();
    let user = User::at(&ui.gtk_window(window));
    (ui, user, nodes)
}

fn primary() -> gdk::Clipboard {
    gdk::Display::default().unwrap().primary_clipboard()
}

#[test]
fn a_selection_in_a_second_text_area_takes_the_primary_clipboard_over() {
    gtk_test(|| {
        let area = WidgetKind::TextArea;
        let (ui, user, areas) = controls([(area, "first"), (area, "second")]);
        let [first, second] = areas.map(|area| view_of(&ui, area));
        for view in [&first, &second] {
            view.grab_focus();
            user.chord(&[CONTROL], u32::from('a'));
            wait_until("the selection", || view.buffer().has_selection());
        }
        ui.settle();
        assert_eq!(read(&primary()).as_deref(), Some("second"));
        assert!(!first.buffer().has_selection());
        assert!(second.buffer().has_selection());
    });
}

#[test]
fn a_text_input_keeps_what_is_selected_in_it_after_a_text_area() {
    gtk_test(|| {
        let wanted = [
            (WidgetKind::TextArea, "area"),
            (WidgetKind::TextInput, "input"),
        ];
        let (ui, user, [area, input]) = controls(wanted);
        let view = view_of(&ui, area);
        view.grab_focus();
        user.chord(&[CONTROL], u32::from('a'));
        wait_until("the selection", || view.buffer().has_selection());

        let entry: gtk4::Entry = ui.widget(input);
        let window = entry.root().and_downcast::<gtk4::Window>().unwrap();
        user.click(&window, &entry);
        wait_until("the focus", || {
            entry.delegate().is_some_and(|text| text.has_focus())
        });
        user.chord(&[CONTROL], u32::from('a'));
        wait_until("the selection", || !view.buffer().has_selection());
        ui.settle();
        assert_eq!(entry.selection_bounds(), Some((0, 5)));
        assert_eq!(read(&primary()).as_deref(), Some("input"));
    });
}

#[test]
fn what_another_program_selects_stays_its_own() {
    gtk_test(|| {
        let (scene, _user) = selected("one two");
        let view = view_of(&scene.ui, scene.control.unwrap());
        wait_until("the selection", || primary().content().is_some());

        // Else the other program may only then hear that we have selected something, and
        // take that for news after its own.
        let other = scene.other.display().primary_clipboard();
        wait_until("the news", || !other.is_local());
        assert_eq!(read(&other).as_deref(), Some("one two"));
        other.set_text("elsewhere");
        wait_until("no selection", || !view.buffer().has_selection());
        scene.ui.settle();
        assert!(!primary().is_local(), "taken back");
        assert_eq!(read(&primary()).as_deref(), Some("elsewhere"));
        assert_eq!(read(&other).as_deref(), Some("elsewhere"));
    });
}

#[test]
fn one_character_more_or_less_selected_is_offered_or_not() {
    gtk_test(|| {
        let (ui, user, [area]) = controls([(WidgetKind::TextArea, "one two")]);
        view_of(&ui, area).grab_focus();
        user.chord(&[CONTROL], HOME);
        ui.settle();
        user.shift_press(RIGHT);
        wait_until("the first character", || primary().content().is_some());
        assert_eq!(read(&primary()).as_deref(), Some("o"));
        user.shift_press(LEFT);
        wait_until("nothing", || primary().content().is_none());
    });
}

#[test]
fn copy_and_cut_in_the_menu_of_a_text_area_give_a_long_text() {
    gtk_test(|| {
        // The menu begins with Cut and Copy, and its first entry has the focus. Each
        // has a window of its own: on X11 a GtkTextView can miss the right click that
        // follows a menu from which a program has chosen at once, also one without
        // Nativane.
        for down in [true, false] {
            let (scene, user) = selected(&pages());
            let area = scene.control.unwrap();
            let view = view_of(&scene.ui, area);
            // The view is as long as the text, so the click is on what shows it.
            let shown: gtk4::Widget = scene.ui.widget(area);
            let window = view.root().and_downcast::<gtk4::Window>().unwrap();
            let menu = || {
                let mut children =
                    std::iter::successors(view.first_child(), WidgetExt::next_sibling);
                children.any(|child| child.is::<gtk4::PopoverMenu>() && child.is_mapped())
            };
            let own = gdk::Display::default().unwrap().clipboard();
            own.set_text("before");
            let before = own.content();
            scene.ui.settle();
            user.right_click(&window, &shown);
            wait_until("the menu of GTK", menu);
            if down {
                user.press(DOWN);
            }
            user.press(RETURN);
            wait_until("the copy", || own.content() != before);
            read_elsewhere("clipboard");
            wait_until("the menu to close", || !menu());
            if !down {
                wait_until("the cut", || {
                    scene.ui.value(area, PropertyId::Value) == Value::String(String::new())
                });
            }
            // As in the test of the keys.
            take_warnings();
        }
    });
}

/// Copies or cuts with the keyboard and waits for the clipboard to have it.
fn press_for_clipboard(user: &User, key: char) {
    let own = gdk::Display::default().unwrap().clipboard();
    // At once, unlike a copy of the application, which takes a turn.
    own.set_text("before");
    let before = own.content();
    user.chord(&[CONTROL], u32::from(key));
    wait_until("the copy", || own.content() != before);
}

/// GTK writes what is copied from a text itself, with which it hangs, see the clipboard of
/// the crate. The same holds for what is only selected, which the middle button pastes.
#[test]
fn a_long_text_of_a_text_area_goes_to_another_program() {
    gtk_test(|| {
        let (_scene, user) = selected(&pages());
        read_elsewhere("selection");
        press_for_clipboard(&user, 'c');
        read_elsewhere("clipboard");
        press_for_clipboard(&user, 'x');
        read_elsewhere("clipboard");
        // GTK may complain as so much text goes at once, also when Delete takes it
        // away, which is none of this crate's doing.
        let others: Vec<String> = take_warnings()
            .into_iter()
            .filter(|warning| !warning.starts_with("Trying to snapshot GtkGizmo"))
            .collect();
        assert_eq!(others, Vec::<String>::new());
    });
}

/// A TextInput holds a text of that length too.
#[test]
fn a_long_text_of_a_text_input_goes_to_another_program() {
    gtk_test(|| {
        let (ui, user, [input]) = controls([(WidgetKind::TextInput, &line())]);
        let entry: gtk4::Entry = ui.widget(input);
        for (key, left) in [('c', line()), ('x', String::new())] {
            entry.grab_focus();
            entry.select_region(0, -1);
            press_for_clipboard(&user, key);
            read_elsewhere("line");
            wait_until("what is left", || {
                ui.value(input, PropertyId::Value) == Value::String(left.clone())
            });
        }
        // It can be taken back.
        user.chord(&[CONTROL], u32::from('z'));
        wait_until("the text again", || entry.text() == line().as_str());
    });
}

/// What GTK does around the copy, which is ours now.
#[test]
fn a_cut_can_be_undone_and_a_copy_pasted_in_a_text_area() {
    gtk_test(|| {
        let (scene, user) = selected("one two");
        let value = |text: &str| {
            wait_until(&format!("{text:?}"), || {
                let area = scene.control.unwrap();
                scene.ui.value(area, PropertyId::Value) == Value::String(text.into())
            });
        };
        press_for_clipboard(&user, 'x');
        value("");
        assert_eq!(scene.read().as_deref(), Some("one two"));
        user.chord(&[CONTROL], u32::from('z'));
        value("one two");
        user.chord(&[CONTROL], u32::from('a'));
        press_for_clipboard(&user, 'c');
        user.press(END);
        user.chord(&[CONTROL], u32::from('v'));
        value("one twoone two");
    });
}

#[test]
fn what_is_selected_in_a_text_area_is_the_primary_clipboard() {
    gtk_test(|| {
        let (scene, user) = selected("one two");
        let widget: gtk4::Widget = scene.ui.widget(scene.control.unwrap());
        let view = widget.first_child().and_downcast::<gtk4::ScrolledWindow>();
        let view = view
            .unwrap()
            .child()
            .and_downcast::<gtk4::TextView>()
            .unwrap();
        let primary = gdk::Display::default().unwrap().primary_clipboard();
        let buffer = view.buffer();
        wait_until("the selection", || primary.content().is_some());
        // As the middle button asks for it.
        let pasted: Rc<RefCell<Option<String>>> = Rc::default();
        let note = Rc::clone(&pasted);
        primary.read_value_async(
            gtk4::TextBuffer::static_type(),
            glib::Priority::DEFAULT,
            gio::Cancellable::NONE,
            move |value| {
                let other: gtk4::TextBuffer = value.unwrap().get().unwrap();
                let (start, end) = other.bounds();
                *note.borrow_mut() = Some(other.text(&start, &end, false).into());
            },
        );
        wait_until("the paste", || pasted.borrow().is_some());
        assert_eq!(pasted.take().as_deref(), Some("one two"));

        // Nothing stays selected when another program has selected something.
        let other = gdk::Display::open(Some(view.display().name().as_str())).unwrap();
        other.primary_clipboard().set_text("elsewhere");
        wait_until("the news", || !buffer.has_selection());

        // Nothing selected, nothing to paste.
        user.chord(&[CONTROL], u32::from('a'));
        wait_until("the selection", || primary.content().is_some());
        user.press(END);
        wait_until("no selection", || primary.content().is_none());

        // Nor after the control has gone. The other program has read the selection, so
        // the display knows that it is ours, and nothing is under way that could take it
        // from us: it is gone as the control goes, before any event is handled.
        user.chord(&[CONTROL], u32::from('a'));
        wait_until("the selection", || primary.content().is_some());
        let theirs = scene.other.display().primary_clipboard();
        wait_until("the news", || !theirs.is_local());
        assert_eq!(read(&theirs).as_deref(), Some("one two"));
        scene.ui.settle();
        assert!(primary.content().is_some());
        scene.ui.app.destroy(scene.control.unwrap()).unwrap();
        scene.ui.app.run_turn().unwrap();
        assert!(primary.content().is_none());
    });
}
