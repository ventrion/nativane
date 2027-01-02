//! A Window in a widget that a GTK application puts into a window of its own.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::glib;
use gtk4::prelude::*;
use nativane_core::{
    Action, ActionError, Application, EventKind, Insets, NodeId, PropertyId, UsageError, WidgetKind,
};
use nativane_gtk::Running;

use crate::appearance::has;
use crate::list::fill;
use crate::support::{gtk_test, key_presses, px, text, wait_until};
use crate::x11::{ALT, CONTROL, ESCAPE, RETURN, SHIFT, TAB, User};

/// An application with one embedded Window, whose events are counted.
struct Page {
    app: Application,
    running: Running,
    window: NodeId,
    column: NodeId,
    closed: Rc<Cell<usize>>,
}

type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// Starts an application with an embedded Window, which has a Column, and gives its widget
/// to `place`.
fn page(place: impl FnOnce(&gtk4::Widget)) -> Page {
    let mut made = None;
    let closed = Rc::new(Cell::new(0));
    let count = Rc::clone(&closed);
    let running = nativane_gtk::start(|app| {
        let window = app.create(WidgetKind::Window)?;
        let column = app.create(WidgetKind::Column)?;
        app.append(window, column)?;
        app.set_handler(window, EventKind::Closed, move |_| {
            count.set(count.get() + 1);
        })?;
        app.set_handler(window, EventKind::CloseRequested, |_| {
            panic!("nobody has asked");
        })?;
        place(&nativane_gtk::widget(app, window)?);
        made = Some((app.clone(), window, column));
        Ok::<_, BoxError>(())
    })
    .unwrap();
    let (app, window, column) = made.unwrap();
    Page {
        app,
        running,
        window,
        column,
        closed,
    }
}

impl Page {
    fn add(&self, kind: WidgetKind, name: &str) -> NodeId {
        let node = self.app.create(kind).unwrap();
        self.app.set(node, PropertyId::Text, name).unwrap();
        self.app.append(self.column, node).unwrap();
        node
    }

    fn input(&self) -> NodeId {
        let node = self.app.create(WidgetKind::TextInput).unwrap();
        self.app.append(self.column, node).unwrap();
        node
    }

    fn widget(&self, node: NodeId) -> gtk4::Widget {
        self.running.gtk().widget(node).unwrap()
    }

    fn is_shown(&self, node: NodeId) -> bool {
        self.app.observe(node).unwrap().is_some()
    }

    fn has_focus(&self, node: NodeId) -> bool {
        self.app.observe(node).unwrap().is_some_and(|o| o.focused)
    }

    #[track_caller]
    fn wait_shown(&self, node: NodeId) {
        wait_until("the node to be shown", || {
            self.is_shown(node) && self.app.is_current(self.window).unwrap()
        });
    }
}

/// A window of another application, with a box for the widget.
fn around() -> (gtk4::Window, gtk4::Box) {
    let window = gtk4::Window::new();
    window.set_title(Some("Around"));
    let place = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    window.set_child(Some(&place));
    (window, place)
}

/// Whether the focus of the window is on a widget or in it.
fn is_in(window: &gtk4::Window, widget: &impl IsA<gtk4::Widget>) -> bool {
    let focus = gtk4::prelude::GtkWindowExt::focus(window);
    focus.is_some_and(|focus| focus.is_ancestor(widget) || focus == *widget.upcast_ref())
}

fn natural(widget: &gtk4::Widget, width: i32) -> (i32, i32) {
    let (min, natural, ..) = widget.measure(gtk4::Orientation::Vertical, width);
    (min, natural)
}

#[test]
fn the_widget_is_as_large_as_the_content_and_follows_it() {
    gtk_test(|| {
        let (window, place) = around();
        let page = page(|widget| {
            widget.set_valign(gtk4::Align::Start);
            place.append(widget);
        });
        let label = page.add(WidgetKind::Label, "one two three four five six");
        let padding = Insets::uniform(10.0).unwrap();
        page.app
            .set(page.column, PropertyId::Padding, padding)
            .unwrap();
        window.set_default_size(400, 300);
        window.present();
        page.wait_shown(label);
        let shell = place.first_child().unwrap();
        let one_line = shell.height();
        assert_eq!(shell.width(), 400);
        assert!(one_line > 0 && one_line < 60, "{one_line}");
        // Exact for a width that it has never had: the text wraps.
        let least = shell.measure(gtk4::Orientation::Horizontal, -1).0;
        assert!(least > 0 && least < 100, "{least}");
        let (min, high) = natural(&shell, least);
        assert!(high > one_line, "{high}");
        assert_eq!(min, high);

        let more = page.add(WidgetKind::Button, "More");
        wait_until("the widget to grow", || shell.height() > one_line);
        page.app.destroy(more).unwrap();
        wait_until("the widget to shrink", || shell.height() == one_line);
        // Only the natural width changes by this.
        let before = shell.measure(gtk4::Orientation::Horizontal, -1).1;
        page.app
            .set(label, PropertyId::Text, "one two three four five six seven")
            .unwrap();
        wait_until("the natural width to follow", || {
            shell.measure(gtk4::Orientation::Horizontal, -1).1 > before
        });
        page.app
            .set(page.window, PropertyId::Visible, false)
            .unwrap();
        wait_until("the widget to be empty", || shell.height() == 0);
        window.destroy();
    });
}

#[test]
fn the_width_and_height_of_the_window_are_the_natural_size() {
    gtk_test(|| {
        let (window, place) = around();
        let page = page(|widget| place.append(widget));
        page.app
            .set(page.window, PropertyId::Width, px(321.0))
            .unwrap();
        page.app
            .set(page.window, PropertyId::Height, px(123.0))
            .unwrap();
        let label = page.add(WidgetKind::Label, "Hello");
        let shell = place.first_child().unwrap();
        wait_until("the natural width", || {
            shell.measure(gtk4::Orientation::Horizontal, -1).1 == 321
        });
        window.present();
        page.wait_shown(label);
        assert_eq!((shell.width(), shell.height()), (321, 123));
        let frame = page.app.observe(page.window).unwrap().unwrap().frame;
        assert_eq!((frame.width, frame.height), (321.0, 123.0));
        // The window around decides, and the tree is laid out in what it gives.
        window.set_default_size(500, 400);
        wait_until("the size of the window around", || {
            let frame = page.app.observe(page.window).unwrap().unwrap().frame;
            frame.width == 500.0
        });
        let resize = Action::Resize {
            width: Some(200.0),
            height: None,
        };
        let refused = page.app.perform(page.window, &resize);
        assert_eq!(refused, Err(ActionError::Unsupported));
        let refused = page.app.perform(page.window, &Action::Close);
        assert_eq!(refused, Err(ActionError::Unsupported));
        window.destroy();
    });
}

/// The rows are no trap for the keyboard where nothing else in the tree takes the focus.
#[test]
fn tab_leaves_a_tree_with_nothing_but_a_list() {
    gtk_test(|| {
        let (window, place) = around();
        let before = gtk4::Entry::new();
        let after = gtk4::Entry::new();
        place.append(&before);
        let page = page(|widget| place.append(widget));
        place.append(&after);
        let list = page.app.create(WidgetKind::List).unwrap();
        page.app.set(list, PropertyId::RowHeight, px(40.0)).unwrap();
        page.app.set(list, PropertyId::Height, px(100.0)).unwrap();
        page.app.append(page.column, list).unwrap();
        let records = fill(&page.app, list, 2, WidgetKind::Button, None);
        window.present();
        wait_until("the rows", || page.app.children(list).unwrap().len() == 2);
        let rows = [records.row(0), records.row(1)];
        page.wait_shown(rows[1].other);
        let user = User::at(&window);
        wait_until("the field before", || is_in(&window, &before));
        let stops = [
            list,
            rows[0].check,
            rows[0].other,
            rows[1].check,
            rows[1].other,
        ];
        for node in stops {
            user.press(TAB);
            wait_until("the next in the tree", || page.has_focus(node));
        }
        user.press(TAB);
        wait_until("the one after the tree", || is_in(&window, &after));
        for node in stops.into_iter().rev() {
            user.shift_press(TAB);
            wait_until("the one before in the tree", || page.has_focus(node));
        }
        user.shift_press(TAB);
        wait_until("the one before the tree", || is_in(&window, &before));
        window.destroy();
    });
}

#[test]
fn tab_goes_into_the_tree_and_out_again_in_both_directions() {
    gtk_test(|| {
        let (window, place) = around();
        let before = gtk4::Entry::new();
        let after = gtk4::Entry::new();
        place.append(&before);
        let page = page(|widget| place.append(widget));
        place.append(&after);
        let first = page.input();
        let second = page.input();
        window.present();
        page.wait_shown(second);
        let user = User::at(&window);
        // The tree does not take the focus by itself.
        wait_until("the first control to have the focus", || {
            is_in(&window, &before)
        });
        user.press(TAB);
        wait_until("the first in the tree", || page.has_focus(first));
        user.type_text("a");
        wait_until("the text", || {
            page.app.property(first, PropertyId::Value) == Ok(text("a"))
        });
        user.press(TAB);
        wait_until("the second in the tree", || page.has_focus(second));
        user.press(TAB);
        wait_until("the one after the tree", || is_in(&window, &after));
        assert!(!page.has_focus(second));
        user.shift_press(TAB);
        wait_until("the last in the tree", || page.has_focus(second));
        user.shift_press(TAB);
        user.shift_press(TAB);
        wait_until("the one before the tree", || is_in(&window, &before));
        // The application may take it from there.
        page.app.focus(second).unwrap();
        wait_until("the focus that was given", || page.has_focus(second));
        window.destroy();
    });
}

/// A control in the tree loses the focus to nobody.
#[test]
fn tab_goes_on_in_the_tree_and_out_of_it_from_where_the_focus_was() {
    gtk_test(|| {
        let (window, place) = around();
        let before = gtk4::Entry::new();
        let after = gtk4::Entry::new();
        place.append(&before);
        // As deep as in a program.
        let inner = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        let beside = gtk4::Entry::new();
        inner.append(&beside);
        let page = page(|widget| inner.append(widget));
        place.append(&inner);
        place.append(&after);
        let first = page.input();
        let second = page.input();
        window.present();
        page.wait_shown(second);
        let user = User::at(&window);
        let lose = |node| {
            page.app.focus(node).unwrap();
            wait_until("the focus", || page.has_focus(node));
            page.app.set(node, PropertyId::Enabled, false).unwrap();
            wait_until("nobody to have it", || {
                gtk4::prelude::GtkWindowExt::focus(&window).is_none()
            });
        };
        let enable = |node| page.app.set(node, PropertyId::Enabled, true).unwrap();
        lose(first);
        user.press(TAB);
        wait_until("the second in the tree", || page.has_focus(second));
        enable(first);
        lose(second);
        user.shift_press(TAB);
        wait_until("the first in the tree", || page.has_focus(first));
        enable(second);
        lose(second);
        user.press(TAB);
        wait_until("the one after the tree", || is_in(&window, &after));
        enable(second);
        lose(first);
        user.shift_press(TAB);
        wait_until("the one before the tree", || is_in(&window, &beside));
        // What GTK knows of the way is as it was.
        user.shift_press(TAB);
        wait_until("the first of all", || is_in(&window, &before));
        user.press(TAB);
        wait_until("the one before the tree", || is_in(&window, &beside));
        enable(first);
        // Around, where nothing comes after the tree.
        after.set_sensitive(false);
        lose(second);
        user.press(TAB);
        wait_until("the first of all", || is_in(&window, &before));
        after.set_sensitive(true);
        enable(second);
        // A control of the program that had the focus since ends it. Then GTK decides.
        lose(first);
        after.grab_focus();
        assert!(is_in(&window, &after));
        // Before it is disabled, or GTK warns of its caret.
        gtk4::prelude::GtkWindowExt::set_focus(&window, None::<&gtk4::Widget>);
        after.set_sensitive(false);
        user.press(TAB);
        wait_until("the first of all", || is_in(&window, &before));
        window.destroy();
    });
}

#[test]
fn enter_stays_in_the_tree_and_escape_leaves_it() {
    gtk_test(|| {
        let (window, place) = around();
        let page = page(|widget| place.append(widget));
        let check = page.add(WidgetKind::Checkbox, "Check");
        let button = page.add(WidgetKind::Button, "Save");
        page.app.set(button, PropertyId::Primary, true).unwrap();
        let clicks = Rc::new(Cell::new(0));
        let count = Rc::clone(&clicks);
        page.app
            .set_handler(button, EventKind::Click, move |_| {
                count.set(count.get() + 1)
            })
            .unwrap();
        // The default button of the window around.
        let ok = gtk4::Button::with_label("OK");
        let oks = Rc::new(Cell::new(0));
        let count = Rc::clone(&oks);
        ok.connect_clicked(move |_| count.set(count.get() + 1));
        let other = gtk4::Entry::new();
        other.set_activates_default(true);
        place.append(&other);
        place.append(&ok);
        window.set_default_widget(Some(&ok));
        let keys = gtk4::EventControllerKey::new();
        let escapes = Rc::new(Cell::new(0));
        let count = Rc::clone(&escapes);
        keys.connect_key_pressed(move |_, key, _, _| {
            count.set(count.get() + i32::from(key == gtk4::gdk::Key::Escape));
            glib::Propagation::Proceed
        });
        window.add_controller(keys);
        window.present();
        page.wait_shown(button);
        let user = User::at(&window);
        page.app.focus(check).unwrap();
        wait_until("the focus", || page.has_focus(check));
        user.press(RETURN);
        wait_until("the primary button", || clicks.get() == 1);
        assert_eq!(
            page.app.property(check, PropertyId::Checked),
            Ok(false.into())
        );
        user.press(ESCAPE);
        wait_until("Escape in the window around", || escapes.get() == 1);
        assert_eq!(oks.get(), 0);
        // And the other way round.
        other.grab_focus();
        user.press(RETURN);
        wait_until("the default button around", || oks.get() == 1);
        assert_eq!(clicks.get(), 1);
        window.destroy();
    });
}

const KP_ENTER: u32 = 0xff8d;
const ISO_ENTER: u32 = 0xfe34;

#[test]
fn no_form_of_enter_reaches_the_default_button_around() {
    gtk_test(|| {
        let (window, place) = around();
        let page = page(|widget| place.append(widget));
        let check = page.add(WidgetKind::Checkbox, "Check");
        let button = page.add(WidgetKind::Button, "Save");
        let input = page.input();
        let host = page.app.create(WidgetKind::NativeHost).unwrap();
        page.app.append(page.column, host).unwrap();
        // A widget of the application that takes the focus and no key, and one that
        // does something with Enter itself.
        let deaf = gtk4::DrawingArea::new();
        deaf.set_focusable(true);
        deaf.set_size_request(80, 20);
        nativane_gtk::attach(&page.app, host, &deaf).unwrap();
        let other_host = page.app.create(WidgetKind::NativeHost).unwrap();
        page.app.append(page.column, other_host).unwrap();
        let entry = gtk4::Entry::new();
        let activated = Rc::new(Cell::new(0));
        let count = Rc::clone(&activated);
        entry.connect_activate(move |_| count.set(count.get() + 1));
        nativane_gtk::attach(&page.app, other_host, &entry).unwrap();

        // Not its clicks: GTK reports one that a key causes only some time later.
        let ok = gtk4::Button::with_label("OK");
        let oks = Rc::new(Cell::new(0));
        let count = Rc::clone(&oks);
        ok.connect_activate(move |_| count.set(count.get() + 1));
        place.append(&ok);
        window.set_default_widget(Some(&ok));
        // Shortcuts of the window around.
        let shortcuts = gtk4::ShortcutController::new();
        shortcuts.set_scope(gtk4::ShortcutScope::Global);
        let [escapes, chords, enters] = ["Escape", "<Control>k", "<Control>Return"].map(|keys| {
            let seen = Rc::new(Cell::new(0));
            let count = Rc::clone(&seen);
            let action = gtk4::CallbackAction::new(move |_, _| {
                count.set(count.get() + 1);
                glib::Propagation::Stop
            });
            let trigger = gtk4::ShortcutTrigger::parse_string(keys);
            shortcuts.add_shortcut(gtk4::Shortcut::new(trigger, Some(action)));
            seen
        });
        window.add_controller(shortcuts);
        window.present();
        page.wait_shown(host);
        let user = User::at(&window);

        // Every key is through once Escape, pressed after it, has arrived.
        let through = || {
            let before = escapes.get();
            user.press(ESCAPE);
            wait_until("Escape in the window around", || escapes.get() > before);
        };
        let forms: [(&str, &[u32], u32); 6] = [
            ("Enter", &[], RETURN),
            ("the key of the number pad", &[], KP_ENTER),
            ("ISO Enter", &[], ISO_ENTER),
            ("Shift+Enter", &[SHIFT], RETURN),
            ("Alt+Enter", &[ALT], RETURN),
            ("Ctrl+Shift+Enter", &[CONTROL, SHIFT], RETURN),
        ];
        let mut reached = Vec::new();
        let places = [
            (
                "the widget of the application",
                deaf.clone().upcast::<gtk4::Widget>(),
            ),
            ("the Checkbox", page.widget(check)),
            ("the Button", page.widget(button)),
            ("the TextInput", page.widget(input)),
        ];
        for (at, widget) in &places {
            widget.grab_focus();
            wait_until("the focus", || is_in(&window, widget));
            for (form, held, key) in forms {
                let before = oks.get();
                user.chord(held, key);
                through();
                if oks.get() > before {
                    reached.push(format!("{form} on {at}"));
                }
            }
        }
        // Held down, so that it repeats.
        deaf.grab_focus();
        let presses = key_presses(&window);
        let before = oks.get();
        user.while_held(RETURN, || {
            wait_until("the key to repeat", || presses.get() > 2)
        });
        through();
        if oks.get() > before {
            reached.push("a repeated Enter".to_owned());
        }
        assert_eq!(reached, Vec::<String>::new());

        // The widget does with it what it does.
        entry.grab_focus();
        user.press(RETURN);
        wait_until("the widget of the application", || activated.get() == 1);
        // And the shortcuts of the window around get there.
        deaf.grab_focus();
        user.chord(&[CONTROL], u32::from('k'));
        user.chord(&[CONTROL], RETURN);
        through();
        assert_eq!((chords.get(), enters.get()), (1, 1));
        window.destroy();
    });
}

#[test]
fn the_window_closes_with_the_window_around_it() {
    gtk_test(|| {
        let (window, place) = around();
        let page = page(|widget| place.append(widget));
        let label = page.add(WidgetKind::Label, "Hello");
        window.present();
        page.wait_shown(label);
        drop(place);
        window.destroy();
        drop(window);
        wait_until("the application to end", || !page.running.is_running());
        assert_eq!(page.closed.get(), 1);
        assert!(page.app.is_finished());
        // Too late, and no error.
        page.running.quit();
        assert_eq!(page.closed.get(), 1);
    });
}

#[test]
fn the_widget_stays_empty_when_the_application_ends_first() {
    gtk_test(|| {
        let window = gtk4::Window::new();
        let panes = gtk4::Paned::new(gtk4::Orientation::Horizontal);
        window.set_child(Some(&panes));
        panes.set_start_child(Some(&gtk4::Label::new(Some("List"))));
        let page = page(|widget| panes.set_end_child(Some(widget)));
        let input = page.input();
        window.present();
        page.wait_shown(input);
        page.app.focus(input).unwrap();
        wait_until("the focus", || page.has_focus(input));
        page.running.quit();
        // The handler has run already.
        assert_eq!(page.closed.get(), 1);
        assert!(!page.running.is_running());
        let shell = panes.end_child().unwrap();
        wait_until("the widget to be empty", || shell.first_child().is_none());
        assert_eq!(shell.measure(gtk4::Orientation::Horizontal, -1).1, 0);
        assert!(gtk4::prelude::GtkWindowExt::focus(&window).is_none());
        // The application around it goes on.
        panes.set_end_child(None::<&gtk4::Widget>);
        assert!(window.is_visible());
        window.destroy();
    });
}

#[test]
fn closing_the_window_from_a_handler_ends_the_application() {
    gtk_test(|| {
        let (window, place) = around();
        let page = page(|widget| place.append(widget));
        let button = page.add(WidgetKind::Button, "Done");
        let (app, running, own) = (page.app.downgrade(), page.running.clone(), page.window);
        let count = Rc::clone(&page.closed);
        let seen = Rc::new(Cell::new(None));
        let in_handler = Rc::clone(&seen);
        page.app
            .set_handler(button, EventKind::Click, move |_| {
                running.quit();
                // Not within the turn.
                in_handler.set(Some(count.get()));
                app.upgrade().unwrap().close(own).unwrap();
            })
            .unwrap();
        window.present();
        page.wait_shown(button);
        let user = User::at(&window);
        user.click(&window, &page.widget(button));
        wait_until("the application to end", || !page.running.is_running());
        assert_eq!((seen.get(), page.closed.get()), (Some(0), 1));
        window.destroy();
    });
}

#[test]
fn a_dialog_is_over_the_window_around_and_goes_with_the_page() {
    gtk_test(|| {
        let window = gtk4::Window::new();
        let stack = gtk4::Stack::new();
        window.set_child(Some(&stack));
        let page = page(|widget| {
            stack.add_named(widget, Some("own"));
        });
        stack.add_named(&gtk4::Label::new(Some("Other")), Some("other"));
        let button = page.add(WidgetKind::Button, "Ask");
        let dialog = page.app.create(WidgetKind::Dialog).unwrap();
        let name = page.app.create(WidgetKind::TextInput).unwrap();
        page.app.append(dialog, name).unwrap();
        // Before there is a window: it waits for that.
        page.app.open(dialog, page.window).unwrap();
        window.present();
        wait_until("the Dialog", || page.is_shown(name));
        let shown: gtk4::Window = page.widget(dialog).downcast().unwrap();
        assert_eq!(shown.transient_for().as_ref(), Some(&window));
        assert!(shown.is_modal());
        let refused = page.app.perform(button, &Action::Click);
        assert_eq!(refused, Err(ActionError::Covered(dialog)));

        stack.set_visible_child_name("other");
        wait_until("the Dialog to go", || !shown.is_visible());
        assert_eq!(page.app.observe(button), Ok(None));
        let refused = page.app.perform(name, &Action::Focus);
        assert_eq!(refused, Err(ActionError::Hidden), "nor is the Dialog");
        stack.set_visible_child_name("own");
        wait_until("the Dialog to come back", || page.is_shown(name));
        page.app.close(dialog).unwrap();
        wait_until("the Dialog to close", || page.app.kind(dialog).is_err());
        page.app.perform(button, &Action::Click).unwrap();
        window.destroy();
    });
}

/// A button of GTK that counts its clicks.
fn counting(label: &str) -> (gtk4::Button, Rc<Cell<usize>>) {
    let button = gtk4::Button::with_label(label);
    let clicks = Rc::new(Cell::new(0));
    let count = Rc::clone(&clicks);
    button.connect_clicked(move |_| count.set(count.get() + 1));
    (button, clicks)
}

/// Takes a double click to be as short as it can be, until it goes.
struct ShortDoubleClick(i32);

impl ShortDoubleClick {
    fn new() -> ShortDoubleClick {
        let settings = gtk4::Settings::default().unwrap();
        let before = settings.gtk_double_click_time();
        settings.set_gtk_double_click_time(1);
        ShortDoubleClick(before)
    }
}

impl Drop for ShortDoubleClick {
    fn drop(&mut self) {
        let settings = gtk4::Settings::default().unwrap();
        settings.set_gtk_double_click_time(self.0);
    }
}

#[test]
fn a_dialog_blocks_only_the_window_around_its_owner() {
    gtk_test(|| {
        let mut places = Vec::new();
        let scenes: Vec<_> = ["First", "Second"]
            .into_iter()
            .map(|title| {
                let (window, place) = around();
                window.set_title(Some(title));
                let (own, clicks) = counting("Own");
                place.append(&own);
                places.push(place);
                (window, own, clicks)
            })
            .collect();
        // Without anything of Nativane.
        let (plain, place) = around();
        plain.set_title(Some("Plain"));
        let (button, plain_clicks) = counting("Plain");
        place.append(&button);

        let first = page(|widget| places[0].append(widget));
        let (app, running) = (first.app.clone(), first.running.clone());
        let second = app.create(WidgetKind::Window).unwrap();
        places[1].append(&nativane_gtk::widget(&app, second).unwrap());
        for (window, ..) in &scenes {
            window.present();
        }
        plain.present();
        let user = User::at(&plain);
        for (index, window) in [&scenes[0].0, &scenes[1].0, &plain].into_iter().enumerate() {
            user.move_to(window, 420 * index as i32, 0);
        }

        // A Dialog with a button that closes it, and where it is on the screen.
        let ask = |owner: NodeId, title: &str, x: i32| {
            let dialog = app.create(WidgetKind::Dialog).unwrap();
            app.set(dialog, PropertyId::Title, title).unwrap();
            let answer = app.create(WidgetKind::Button).unwrap();
            app.set(answer, PropertyId::Text, "Answer").unwrap();
            app.append(dialog, answer).unwrap();
            let closing = app.clone();
            app.set_handler(answer, EventKind::Click, move |_| {
                closing.close(dialog).unwrap();
            })
            .unwrap();
            app.open(dialog, owner).unwrap();
            wait_until("the Dialog", || {
                app.observe(answer).unwrap().is_some() && app.is_current(dialog).unwrap()
            });
            let shown: gtk4::Window = running.gtk().widget(dialog).unwrap().downcast().unwrap();
            user.move_to(&shown, x, 500);
            (dialog, shown, running.gtk().widget(answer).unwrap())
        };
        // One answer must not count as the second half of a double click that began in the
        // Dialog before.
        let _short = ShortDoubleClick::new();
        let answer = |(dialog, shown, button): (NodeId, gtk4::Window, gtk4::Widget)| {
            user.click(&shown, &button);
            wait_until("the answer", || app.kind(dialog).is_err());
        };

        let dialog = ask(first.window, "Ask first", 0);
        user.click(&scenes[0].0, &scenes[0].1);
        user.click(&scenes[1].0, &scenes[1].1);
        wait_until("the second window", || scenes[1].2.get() == 1);
        user.click(&plain, &button);
        wait_until("the plain window", || plain_clicks.get() == 1);
        assert_eq!(scenes[0].2.get(), 0);
        answer(dialog);
        assert!(!scenes[0].0.has_group());

        for first_is_first in [true, false] {
            let one = ask(first.window, "Ask first", 0);
            let two = ask(second, "Ask second", 420);
            user.click(&plain, &button);
            let (then, last) = if first_is_first {
                (one, two)
            } else {
                (two, one)
            };
            answer(then);
            answer(last);
            assert!(!scenes[0].0.has_group());
            assert!(!scenes[1].0.has_group());
        }
        wait_until("the plain window again", || plain_clicks.get() == 3);
        user.click(&scenes[0].0, &scenes[0].1);
        wait_until("the first window again", || scenes[0].2.get() == 1);

        // A dialog for files of GTK's own.
        let files = app.create(WidgetKind::OpenDialog).unwrap();
        app.set(files, PropertyId::Title, "Pick").unwrap();
        app.open(files, first.window).unwrap();
        let mut chooser = None;
        wait_until("the dialog for files", || {
            let all = gtk4::Window::list_toplevels().into_iter();
            let mut windows = all.filter_map(|window| window.downcast::<gtk4::Window>().ok());
            chooser = windows.find(|w| w.title().as_deref() == Some("Pick") && w.is_mapped());
            chooser.is_some()
        });
        // It is large and comes up over the others.
        user.move_to(&chooser.unwrap(), 0, 500);
        user.click(&scenes[1].0, &scenes[1].1);
        wait_until("the second window meanwhile", || scenes[1].2.get() == 2);
        app.destroy(files).unwrap();
        wait_until("the group to go", || !scenes[0].0.has_group());

        // What the application gives meanwhile stays.
        let dialog = ask(first.window, "Ask first", 0);
        let group = gtk4::WindowGroup::new();
        group.add_window(&scenes[0].0);
        app.close(dialog.0).unwrap();
        wait_until("the Dialog to close", || app.kind(dialog.0).is_err());
        assert_eq!(scenes[0].0.group(), group);

        group.remove_window(&scenes[0].0);

        // A window around that is modal itself still is, with the group and without.
        scenes[0].0.set_modal(true);
        for _ in 0..2 {
            let dialog = ask(first.window, "Ask first", 0);
            answer(dialog);
        }
        let before = plain_clicks.get();
        user.click(&plain, &button);
        user.click(&scenes[0].0, &scenes[0].1);
        wait_until("the modal window", || scenes[0].2.get() == 2);
        assert_eq!(plain_clicks.get(), before);
        scenes[0].0.set_modal(false);
        user.click(&plain, &button);
        wait_until("the plain window at last", || plain_clicks.get() > before);

        // And nothing is left when the application ends while one is open.
        let _ = ask(second, "Ask second", 420);
        assert!(scenes[1].0.has_group());
        running.quit();
        wait_until("the group of the second to go", || !scenes[1].0.has_group());
        for window in [&scenes[0].0, &scenes[1].0, &plain] {
            window.destroy();
        }
    });
}

/// A Dialog with a Button, over an embedded Window, and on the screen.
fn dialog_over(app: &Application, running: &Running, owner: NodeId) -> (NodeId, NodeId) {
    let dialog = app.create(WidgetKind::Dialog).unwrap();
    // The simulated user finds it by the title.
    let title = format!("Over {dialog:?}");
    app.set(dialog, PropertyId::Title, title.as_str()).unwrap();
    let button = app.create(WidgetKind::Button).unwrap();
    app.set(button, PropertyId::Text, "Answer").unwrap();
    app.append(dialog, button).unwrap();
    app.open(dialog, owner).unwrap();
    wait_until("the Dialog", || {
        app.observe(button).unwrap().is_some() && app.is_current(dialog).unwrap()
    });
    assert!(running.gtk().widget(dialog).is_some());
    (dialog, button)
}

/// A Button that counts its clicks.
fn clicked(app: &Application, node: NodeId) -> Rc<Cell<usize>> {
    let clicks = Rc::new(Cell::new(0));
    let count = Rc::clone(&clicks);
    app.set_handler(node, EventKind::Click, move |_| count.set(count.get() + 1))
        .unwrap();
    clicks
}

#[test]
fn a_dialog_keeps_the_user_out_of_all_embedded_windows_in_its_window() {
    gtk_test(|| {
        let (window, place) = around();
        let first = page(|widget| place.append(widget));
        let (app, running) = (first.app.clone(), first.running.clone());
        let second = app.create(WidgetKind::Window).unwrap();
        place.append(&nativane_gtk::widget(&app, second).unwrap());
        let save = app.create(WidgetKind::Button).unwrap();
        app.set(save, PropertyId::Text, "Save").unwrap();
        app.append(second, save).unwrap();
        let saved = clicked(&app, save);
        let other = page(|widget| place.append(widget));
        let theirs = other.add(WidgetKind::Button, "Theirs");
        window.present();
        other.wait_shown(theirs);
        wait_until("the second Window", || app.observe(save).unwrap().is_some());
        let user = User::at(&window);
        user.move_to(&window, 0, 0);
        let shown = |dialog| {
            let widget = running.gtk().widget(dialog).unwrap();
            widget.downcast::<gtk4::Window>().unwrap()
        };

        let (one, in_one) = dialog_over(&app, &running, first.window);
        let answered = clicked(&app, in_one);
        user.move_to(&shown(one), 500, 400);
        // The user is kept out of the whole window.
        user.click(&window, &running.gtk().widget(save).unwrap());
        user.click(&shown(one), &running.gtk().widget(in_one).unwrap());
        wait_until("the Dialog", || answered.get() == 1);
        assert_eq!(saved.get(), 0);
        // And so is an agent.
        assert_eq!(
            app.perform(save, &Action::Click),
            Err(ActionError::Covered(one))
        );
        assert_eq!(
            app.perform(save, &Action::Focus),
            Err(ActionError::Covered(one))
        );
        assert_eq!(
            other.app.perform(theirs, &Action::Click),
            Err(ActionError::Disabled)
        );
        app.perform(in_one, &Action::Click).unwrap();

        // GTK gives the input to the modal window that came last.
        let (two, in_two) = dialog_over(&app, &running, second);
        let second_answered = clicked(&app, in_two);
        user.move_to(&shown(two), 500, 600);
        let before = answered.get();
        user.click(&shown(one), &running.gtk().widget(in_one).unwrap());
        user.click(&shown(two), &running.gtk().widget(in_two).unwrap());
        wait_until("the second Dialog", || second_answered.get() == 1);
        assert_eq!(answered.get(), before);
        assert_eq!(
            app.perform(in_one, &Action::Click),
            Err(ActionError::Covered(two))
        );
        app.perform(in_two, &Action::Click).unwrap();
        app.close(two).unwrap();
        wait_until("the second Dialog to close", || app.kind(two).is_err());
        app.perform(in_one, &Action::Click).unwrap();
        app.close(one).unwrap();
        wait_until("the first Dialog to close", || app.kind(one).is_err());
        app.perform(save, &Action::Click).unwrap();
        other.app.perform(theirs, &Action::Click).unwrap();

        // What is behind a Dialog has no focus, though the window keeps it there.
        app.perform(save, &Action::Focus).unwrap();
        let has_focus = || app.observe(save).unwrap().unwrap().focused;
        wait_until("the focus", has_focus);
        let (one, in_one) = dialog_over(&app, &running, first.window);
        assert!(is_in(&window, &running.gtk().widget(save).unwrap()));
        assert!(!has_focus());

        // A Dialog of another application keeps the user from one of this.
        let (of_theirs, in_theirs) = dialog_over(&other.app, &other.running, other.window);
        assert_eq!(
            app.perform(in_one, &Action::Click),
            Err(ActionError::Disabled)
        );
        other.app.perform(in_theirs, &Action::Click).unwrap();
        other.app.close(of_theirs).unwrap();
        wait_until("their Dialog to close", || {
            other.app.kind(of_theirs).is_err()
        });
        app.perform(in_one, &Action::Click).unwrap();

        // The Dialog that came first goes first.
        let (two, in_two) = dialog_over(&app, &running, second);
        let answered = clicked(&app, in_two);
        app.close(one).unwrap();
        wait_until("the first Dialog to close", || app.kind(one).is_err());
        user.move_to(&shown(two), 500, 600);
        user.click(&shown(two), &running.gtk().widget(in_two).unwrap());
        wait_until("the second Dialog", || answered.get() == 1);
        app.perform(in_two, &Action::Click).unwrap();
        assert_eq!(
            app.perform(save, &Action::Click),
            Err(ActionError::Covered(two))
        );
        app.close(two).unwrap();
        wait_until("the second Dialog to close", || app.kind(two).is_err());
        app.perform(save, &Action::Click).unwrap();
        other.app.perform(theirs, &Action::Click).unwrap();
        window.destroy();
    });
}

/// A modal window of the program, which is not shown yet.
fn modal(title: &str) -> (gtk4::Window, gtk4::Button, Rc<Cell<usize>>) {
    let window = gtk4::Window::new();
    window.set_title(Some(title));
    window.set_modal(true);
    let (button, clicks) = counting("Close");
    window.set_child(Some(&button));
    (window, button, clicks)
}

#[test]
fn a_modal_window_of_the_program_keeps_the_user_out() {
    gtk_test(|| {
        let (window, place) = around();
        let page = page(|widget| place.append(widget));
        let save = page.add(WidgetKind::Button, "Save");
        let saved = clicked(&page.app, save);
        window.present();
        page.wait_shown(save);
        let user = User::at(&window);
        user.move_to(&window, 0, 0);
        let click = || page.app.perform(save, &Action::Click);
        let shown = |window: &gtk4::Window| {
            window.present();
            wait_until("the window", || window.is_mapped());
        };

        // Without a group.
        let (asking, button, closed) = modal("Asking");
        assert_eq!(click(), Ok(()), "one that is not shown");
        wait_until("the click", || saved.get() == 1);
        shown(&asking);
        user.move_to(&asking, 500, 400);
        user.click(&window, &page.widget(save));
        user.click(&asking, &button);
        wait_until("the modal window", || closed.get() == 1);
        assert_eq!(saved.get(), 1, "the user is kept out");
        assert_eq!(click(), Err(ActionError::Disabled));
        asking.set_modal(false);
        assert_eq!(click(), Ok(()), "one that is not modal");
        asking.set_modal(true);
        asking.set_visible(false);
        assert_eq!(click(), Ok(()), "one that is hidden");

        // One of another group blocks that alone.
        let group = gtk4::WindowGroup::new();
        group.add_window(&asking);
        shown(&asking);
        assert_eq!(click(), Ok(()), "another group");
        asking.set_visible(false);
        // And the window around in a group of its own.
        let own = gtk4::WindowGroup::new();
        own.add_window(&window);
        let (without, ..) = modal("Without");
        shown(&without);
        assert_eq!(click(), Ok(()), "a window without a group");
        without.set_visible(false);
        group.remove_window(&asking);
        own.add_window(&asking);
        shown(&asking);
        assert_eq!(click(), Err(ActionError::Disabled), "the same group");
        asking.set_visible(false);

        // Over a Dialog that is over the embedded Window.
        let (app, running) = (page.app.clone(), page.running.clone());
        // Shown before the Dialog: that gets the input.
        shown(&asking);
        let (dialog, answer) = dialog_over(&app, &running, page.window);
        assert_eq!(app.perform(answer, &Action::Click), Ok(()), "came before");
        asking.set_visible(false);
        shown(&asking);
        assert_eq!(
            app.perform(answer, &Action::Click),
            Ok(()),
            "one that was there before is not noticed"
        );
        asking.destroy();
        let (later, ..) = modal("Later");
        own.add_window(&later);
        shown(&later);
        assert_eq!(
            app.perform(answer, &Action::Click),
            Err(ActionError::Disabled),
            "came after"
        );
        later.destroy();
        assert_eq!(app.perform(answer, &Action::Click), Ok(()));
        app.close(dialog).unwrap();
        wait_until("the Dialog to close", || app.kind(dialog).is_err());

        // A window around that is modal itself is not kept out by one beside it.
        own.remove_window(&window);
        window.set_modal(true);
        assert_eq!(click(), Ok(()), "the window around is modal");
        let (child, ..) = modal("Child");
        child.set_transient_for(Some(&window));
        shown(&child);
        assert_eq!(
            click(),
            Err(ActionError::Disabled),
            "a modal window over it"
        );
        for window in [&window, &without, &child] {
            window.destroy();
        }
    });
}

#[test]
fn a_window_that_is_transient_for_a_modal_one_is_not_kept_from_the_user() {
    gtk_test(|| {
        let (window, place) = around();
        let page = page(|widget| place.append(widget));
        let save = page.add(WidgetKind::Button, "Save");
        let saved = clicked(&page.app, save);
        // The window around is over one over a modal one, so GTK lets the user in.
        let (asking, ..) = modal("Asking");
        let between = gtk4::Window::new();
        between.set_transient_for(Some(&asking));
        window.set_transient_for(Some(&between));
        asking.present();
        between.present();
        window.present();
        page.wait_shown(save);
        let user = User::at(&window);
        user.move_to(&window, 0, 0);
        user.click(&window, &page.widget(save));
        wait_until("the click", || saved.get() == 1);
        assert_eq!(page.app.perform(save, &Action::Click), Ok(()));
        for window in [&window, &between, &asking] {
            window.destroy();
        }
    });
}

#[test]
fn a_dialog_over_a_window_that_is_over_a_modal_one_is_not_kept_from_the_user() {
    gtk_test(|| {
        let (window, place) = around();
        let page = page(|widget| place.append(widget));
        let save = page.add(WidgetKind::Button, "Save");
        let (asking, ..) = modal("Asking");
        let group = gtk4::WindowGroup::new();
        group.add_window(&asking);
        group.add_window(&window);
        window.set_transient_for(Some(&asking));
        window.present();
        page.wait_shown(save);
        let (app, running) = (page.app.clone(), page.running.clone());
        let (dialog, answer) = dialog_over(&app, &running, page.window);
        let answered = clicked(&app, answer);
        // Shown after the Dialog, which would be behind it.
        asking.present();
        wait_until("the modal window", || asking.is_mapped());
        let shown: gtk4::Window = running.gtk().widget(dialog).unwrap().downcast().unwrap();
        let user = User::at(&window);
        user.move_to(&shown, 500, 400);
        user.click(&shown, &running.gtk().widget(answer).unwrap());
        wait_until("the Dialog", || answered.get() == 1);
        assert_eq!(app.perform(answer, &Action::Click), Ok(()));
        for window in [&window, &asking] {
            window.destroy();
        }
    });
}

#[test]
fn a_window_around_that_is_hidden_and_presented_again_keeps_nobody_out() {
    gtk_test(|| {
        let (window, place) = around();
        window.set_modal(true);
        let page = page(|widget| place.append(widget));
        let save = page.add(WidgetKind::Button, "Save");
        window.present();
        page.wait_shown(save);
        let (app, running) = (page.app.clone(), page.running.clone());
        let (_, answer) = dialog_over(&app, &running, page.window);
        // Before the loop goes on.
        window.set_visible(false);
        window.present();
        wait_until("the Dialog", || app.observe(answer).unwrap().is_some());
        assert_eq!(app.perform(answer, &Action::Click), Ok(()));
        window.destroy();
    });
}

/// Whether a widget of a type whose name has `name` in it is on the screen.
fn has_shown(widget: &gtk4::Widget, name: &str) -> bool {
    let mut children = std::iter::successors(widget.first_child(), WidgetExt::next_sibling);
    children.any(|child| {
        child.type_().name().contains(name) && child.is_mapped() || has_shown(&child, name)
    })
}

#[test]
fn a_menu_of_the_window_is_not_shown_and_a_context_menu_opens() {
    gtk_test(|| {
        let (window, place) = around();
        let page = page(|widget| place.append(widget));
        let label = page.add(WidgetKind::Label, "Text");
        let input = page.input();
        let app = &page.app;
        let item = |menu, name: &str| {
            let item = app.create(WidgetKind::MenuItem).unwrap();
            app.set(item, PropertyId::Text, name).unwrap();
            app.append(menu, item).unwrap();
            item
        };
        let bar = app.create(WidgetKind::Menu).unwrap();
        app.set(bar, PropertyId::Text, "File").unwrap();
        app.append(page.window, bar).unwrap();
        let save = item(bar, "Save");
        app.set(save, PropertyId::Shortcut, "Ctrl+S").unwrap();
        let saved = clicked(app, save);
        let menu = app.create(WidgetKind::Menu).unwrap();
        let open = item(menu, "Open");
        app.set_context_menu(label, Some(menu)).unwrap();
        let opened = clicked(app, open);
        window.present();
        page.wait_shown(label);
        let user = User::at(&window);

        assert!(!has_shown(window.upcast_ref(), "MenuBar"));
        assert_eq!(
            app.perform(save, &Action::Click),
            Err(ActionError::Unsupported)
        );
        app.focus(input).unwrap();
        wait_until("the focus", || page.has_focus(input));
        user.chord(&[CONTROL], u32::from('s'));
        user.right_click(&window, &page.widget(label));
        wait_until("the context menu", || {
            has_shown(window.upcast_ref(), "PopoverMenu")
        });
        user.press(RETURN);
        wait_until("its item", || opened.get() == 1);
        assert_eq!(saved.get(), 0);
        window.destroy();
    });
}

#[test]
fn a_message_and_a_dialog_for_files_are_over_the_window_around() {
    gtk_test(|| {
        let (window, place) = around();
        let page = page(|widget| place.append(widget));
        let button = page.add(WidgetKind::Button, "Ask");
        window.present();
        page.wait_shown(button);
        let app = &page.app;
        for kind in [WidgetKind::Message, WidgetKind::OpenDialog] {
            let over = app.create(kind).unwrap();
            app.set(over, PropertyId::Title, "Pick").unwrap();
            if kind == WidgetKind::Message {
                app.set(over, PropertyId::Confirm, "Yes").unwrap();
            }
            app.open(over, page.window).unwrap();
            let mut shown = None;
            wait_until("what is over the window", || {
                let all = gtk4::Window::list_toplevels().into_iter();
                let mut all = all.filter_map(|w| w.downcast::<gtk4::Window>().ok());
                shown = all.find(|w| w.is_mapped() && w.transient_for().as_ref() == Some(&window));
                shown.is_some()
            });
            assert!(shown.unwrap().is_modal());
            assert_eq!(
                app.perform(button, &Action::Click),
                Err(ActionError::Covered(over))
            );
            app.destroy(over).unwrap();
            wait_until("its end", || app.perform(button, &Action::Click).is_ok());
        }
        window.destroy();
    });
}

#[test]
fn the_title_names_the_widget_for_screen_readers() {
    gtk_test(|| {
        let (window, place) = around();
        let page = page(|widget| place.append(widget));
        window.present();
        let content = place.first_child().unwrap().first_child().unwrap();
        let set = |property, value: &str| {
            page.app.set(page.window, property, value).unwrap();
        };
        let is_named = |name| has(&content, gtk4::AccessibleProperty::Label, name);
        set(PropertyId::Title, "Settings");
        wait_until("the title", || is_named(c"Settings"));
        set(PropertyId::AccessibleLabel, "All settings");
        wait_until("the label", || is_named(c"All settings"));
        set(PropertyId::AccessibleLabel, "");
        wait_until("the title again", || is_named(c"Settings"));
        window.destroy();
    });
}

#[test]
fn a_loop_in_a_loop_runs_turns_and_another_scale_is_measured_for() {
    gtk_test(|| {
        let (window, place) = around();
        let page = page(|widget| place.append(widget));
        let label = page.add(WidgetKind::Label, "Before");
        window.present();
        page.wait_shown(label);
        // A handler of the application around runs a loop of its own.
        let ran = Rc::new(Cell::new(false));
        let done = Rc::clone(&ran);
        let app = page.app.clone();
        let (button, _) = counting("Run");
        button.connect_clicked(move |_| {
            app.set(label, PropertyId::Text, "Inside").unwrap();
            wait_until("a turn in the loop", || !app.is_turn_requested());
            done.set(true);
        });
        place.append(&button);
        button.emit_clicked();
        assert!(ran.get());
        let text = page.widget(label).downcast::<gtk4::Label>().unwrap();
        assert_eq!(text.text(), "Inside");

        // GTK says so when the widget comes to a screen of another scale.
        wait_until("the application to settle", || {
            !glib::MainContext::default().pending() && !page.app.is_turn_requested()
        });
        place.first_child().unwrap().notify("scale-factor");
        wait_until("everything to be measured again", || {
            page.app.is_turn_requested()
        });
        window.destroy();
    });
}

#[test]
fn what_is_around_it_disables_and_hides_the_tree() {
    gtk_test(|| {
        let (window, place) = around();
        let page = page(|widget| place.append(widget));
        let button = page.add(WidgetKind::Button, "Save");
        window.present();
        page.wait_shown(button);
        place.set_sensitive(false);
        let refused = page.app.perform(button, &Action::Click);
        assert_eq!(refused, Err(ActionError::Disabled));
        place.set_sensitive(true);
        assert_eq!(page.app.perform(button, &Action::Click), Ok(()));
        place.set_visible(false);
        assert_eq!(page.app.observe(button), Ok(None));
        let refused = page.app.perform(button, &Action::Click);
        assert_eq!(refused, Err(ActionError::Hidden));
        assert_eq!(
            page.app.property(button, PropertyId::Visible),
            Ok(true.into())
        );
        window.destroy();
    });
}

#[test]
fn it_moves_to_another_window_and_looks_as_it_is_there() {
    gtk_test(|| {
        let provider = gtk4::CssProvider::new();
        provider.load_from_string(".large { font-size: 40px; }");
        let (window, place) = around();
        gtk4::style_context_add_provider_for_display(
            &gtk4::prelude::WidgetExt::display(&window),
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        let (other, large) = around();
        large.add_css_class("large");
        let page = page(|widget| place.append(widget));
        let input = page.input();
        let label = page.add(WidgetKind::Label, "Hello");
        page.app.set(input, PropertyId::Value, "kept").unwrap();
        window.present();
        page.wait_shown(label);
        let height = page.widget(label).height();
        let shell = place.first_child().unwrap();
        place.remove(&shell);
        large.append(&shell);
        other.present();
        window.destroy();
        wait_until("the font of the place", || {
            page.widget(label).height() >= height * 2
        });
        let entry: gtk4::Entry = page.widget(input).downcast().unwrap();
        assert_eq!(entry.text(), "kept");
        assert_eq!(page.closed.get(), 0);
        page.wait_shown(label);
        // The background is that of the window around.
        assert!(!page.widget(page.window).has_css_class("background"));
        assert!(!page.app.capture(page.window).unwrap().png.is_empty());
        drop((shell, large));
        other.destroy();
        drop(other);
        wait_until("the application to end", || !page.running.is_running());
    });
}

/// Two Windows are in one window of a program. The application takes the focus from one to
/// the other, where it is lost.
#[test]
fn tab_goes_on_in_the_tree_that_had_the_focus_last() {
    gtk_test(|| {
        let (window, place) = around();
        let page = page(|widget| place.append(widget));
        let [first, second] = [(); 2].map(|()| page.input());
        let root = page.app.create(WidgetKind::Window).unwrap();
        let column = page.app.create(WidgetKind::Column).unwrap();
        page.app.append(root, column).unwrap();
        let [third, fourth] = [(); 2].map(|()| {
            let node = page.app.create(WidgetKind::TextInput).unwrap();
            page.app.append(column, node).unwrap();
            node
        });
        place.append(&nativane_gtk::widget(&page.app, root).unwrap());
        window.present();
        page.wait_shown(first);
        wait_until("the other to be shown", || page.is_shown(fourth));
        for (from, lost, next) in [(first, third, fourth), (third, first, second)] {
            for node in [from, lost] {
                page.app.focus(node).unwrap();
                wait_until("the focus", || page.has_focus(node));
            }
            page.app.set(lost, PropertyId::Enabled, false).unwrap();
            wait_until("nobody to have it", || {
                gtk4::prelude::GtkWindowExt::focus(&window).is_none()
            });
            User::at(&window).press(TAB);
            wait_until("the focus", || {
                gtk4::prelude::GtkWindowExt::focus(&window).is_some()
            });
            assert!(page.has_focus(next));
            page.app.set(lost, PropertyId::Enabled, true).unwrap();
        }
        window.destroy();
    });
}

#[test]
fn two_applications_and_two_windows_of_one_live_side_by_side() {
    gtk_test(|| {
        let (window, place) = around();
        let first = page(|widget| place.append(widget));
        let second = page(|widget| place.append(widget));
        let third = {
            let node = second.app.create(WidgetKind::Window).unwrap();
            let button = second.app.create(WidgetKind::Button).unwrap();
            second.app.set(button, PropertyId::Text, "Third").unwrap();
            second.app.append(node, button).unwrap();
            place.append(&nativane_gtk::widget(&second.app, node).unwrap());
            button
        };
        let one = first.add(WidgetKind::Button, "First");
        let two = second.add(WidgetKind::Button, "Second");
        window.present();
        first.wait_shown(one);
        second.wait_shown(two);
        wait_until("the third", || second.is_shown(third));
        first.running.quit();
        assert!(second.running.is_running());
        // One of the two Windows closes, the application goes on with the other.
        second.app.close(second.window).unwrap();
        wait_until("the second to close", || second.closed.get() == 1);
        assert!(second.running.is_running() && second.is_shown(third));
        window.destroy();
        drop((window, place));
        wait_until("the end", || !second.running.is_running());
    });
}

#[test]
fn work_of_other_threads_arrives_without_a_loop_of_ours() {
    gtk_test(|| {
        let (window, place) = around();
        let page = page(|widget| place.append(widget));
        let label = page.add(WidgetKind::Label, "waits");
        window.present();
        let poster = page.app.poster();
        std::thread::spawn(move || {
            poster.post(move |app| {
                app.set(label, PropertyId::Text, "done").unwrap();
            })
        })
        .join()
        .unwrap()
        .unwrap();
        wait_until("the text", || {
            let shown = page.running.gtk().widget(label);
            shown
                .and_downcast::<gtk4::Label>()
                .is_some_and(|l| l.text() == "done")
        });
        window.destroy();
    });
}

#[test]
fn what_cannot_be_embedded_is_refused() {
    gtk_test(|| {
        let (window, place) = around();
        let page = page(|widget| place.append(widget));
        let refused = |node| nativane_gtk::widget(&page.app, node);
        assert!(matches!(
            refused(page.column),
            Err(UsageError::NotEmbeddable(_))
        ));
        assert_eq!(refused(page.window).ok(), place.first_child());
        let own = page.app.create(WidgetKind::Window).unwrap();
        wait_until("the other Window", || {
            page.running.gtk().widget(own).is_some()
        });
        assert!(matches!(refused(own), Err(UsageError::NotEmbeddable(_))));
        page.app.close(own).unwrap();
        // Given to nobody: it closes at once.
        let lost = page.app.create(WidgetKind::Window).unwrap();
        drop(refused(lost).unwrap());
        assert!(matches!(refused(lost), Err(UsageError::NotEmbeddable(_))));
        wait_until("the lost Window to close", || page.app.kind(lost).is_err());
        // One that is destroyed before a turn leaves an empty widget.
        let gone = page.app.create(WidgetKind::Window).unwrap();
        let shell = refused(gone).unwrap();
        page.app.destroy(gone).unwrap();
        wait_until("the widget to be empty", || shell.first_child().is_none());
        window.destroy();
    });
}

#[test]
fn the_widget_knows_its_size_when_the_start_returns() {
    gtk_test(|| {
        let shell = RefCell::new(None);
        let running = nativane_gtk::start(|app| {
            let window = app.create(WidgetKind::Window)?;
            app.set(window, PropertyId::Width, px(321.0))?;
            let button = app.create(WidgetKind::Button)?;
            app.set(button, PropertyId::Text, "Save")?;
            app.append(window, button)?;
            shell.replace(Some(nativane_gtk::widget(app, window)?));
            Ok(())
        })
        .unwrap();
        let shell = shell.take().unwrap();
        assert_eq!(shell.measure(gtk4::Orientation::Horizontal, -1).1, 321);
        assert!(natural(&shell, 321).0 > 10);
        running.quit();
    });
}

#[test]
fn an_interface_that_cannot_be_built_leaves_an_empty_widget() {
    gtk_test(|| {
        let (window, place) = around();
        let kept = RefCell::new(None);
        let failed = nativane_gtk::start(|app| {
            let page = app.create(WidgetKind::Window)?;
            place.append(&nativane_gtk::widget(app, page)?);
            kept.replace(Some(app.downgrade()));
            Err("no file".into())
        });
        assert!(failed.is_err());
        window.present();
        let shell = place.first_child().unwrap();
        wait_until("the widget to be empty", || shell.first_child().is_none());
        assert!(kept.take().unwrap().upgrade().is_none());
        window.destroy();
    });
}
