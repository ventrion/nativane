//! Section 7 of the architecture document: the pointer and keys of a user for the widget in a
//! NativeHost, made within the process.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk4::prelude::*;
use gtk4::{gdk, glib};
use nativane_core::{
    ActionError, Application, EventKind, HostInput, Inputting, KeyPress, Modifiers, NodeId, Place,
    PointerButton, PropertyId, TurnError, WidgetKind,
};

use crate::support::{Ui, gtk_test, px, text, wait_until};
use crate::x11::{SHIFT, User};

type Log = Rc<RefCell<Vec<String>>>;

/// A window with a host of 200 by 60 between two Buttons, and what its widget has heard.
struct Form {
    ui: Ui,
    window: NodeId,
    host: NodeId,
    after: NodeId,
    log: Log,
    area: gtk4::DrawingArea,
}

fn form() -> Form {
    let ui = Ui::new();
    let window = ui.window(400.0, 300.0);
    ui.set(window, PropertyId::Title, "Input");
    let column = ui.add(window, WidgetKind::Column, &[]);
    let button = |label| {
        ui.add(
            column,
            WidgetKind::Button,
            &[(PropertyId::Text, text(label))],
        )
    };
    button("Before");
    let size = [
        (PropertyId::Width, px(200.0)),
        (PropertyId::Height, px(60.0)),
    ];
    let host = ui.add(column, WidgetKind::NativeHost, &size);
    let after = button("After");
    ui.listen(after, EventKind::Click);
    let (area, log) = logging();
    nativane_gtk::attach(&ui.app, host, &area).unwrap();
    ui.settle();
    Form {
        ui,
        window,
        host,
        after,
        log,
        area,
    }
}

/// A place as it is compared. GTK reckons with `f32`, whose last digits differ between
/// processors: 12 may be 12.000001. Adding 0 makes 0 of -0.
fn near(x: f64, y: f64) -> String {
    let rounded = |n: f64| (n * 100.0).round() / 100.0 + 0.0;
    format!("{},{}", rounded(x), rounded(y))
}

/// A control that writes down what it gets, with the place and what is held.
fn logging() -> (gtk4::DrawingArea, Log) {
    let area = gtk4::DrawingArea::new();
    area.set_focusable(true);
    let log = Log::default();
    let state = |controller: &gtk4::EventController| {
        controller
            .current_event()
            .map_or(0, |event| event.modifier_state().bits())
    };
    let say = |log: &Log| {
        let log = Rc::clone(log);
        move |line: String| log.borrow_mut().push(line)
    };
    let click = gtk4::GestureClick::builder().button(0).build();
    let (write, focused) = (say(&log), area.clone());
    click.connect_pressed(move |click, n, x, y| {
        focused.grab_focus();
        let (button, state) = (click.current_button(), state(click.upcast_ref()));
        write(format!("press {button} {n} {} {state:#x}", near(x, y)));
    });
    let write = say(&log);
    click.connect_released(move |click, n, x, y| {
        let (button, state) = (click.current_button(), state(click.upcast_ref()));
        write(format!("release {button} {n} {} {state:#x}", near(x, y)));
    });
    area.add_controller(click);
    let drag = gtk4::GestureDrag::new();
    let write = say(&log);
    drag.connect_drag_update(move |_, x, y| write(format!("drag {}", near(x, y))));
    let write = say(&log);
    drag.connect_drag_end(move |_, x, y| write(format!("dragged {}", near(x, y))));
    area.add_controller(drag);
    let motion = gtk4::EventControllerMotion::new();
    let write = say(&log);
    motion.connect_motion(move |motion, x, y| {
        write(format!(
            "motion {} {:#x}",
            near(x, y),
            state(motion.upcast_ref())
        ));
    });
    let write = say(&log);
    motion.connect_leave(move |_| write("leave".into()));
    area.add_controller(motion);
    let wheel = gtk4::EventControllerScroll::new(gtk4::EventControllerScrollFlags::VERTICAL);
    let write = say(&log);
    wheel.connect_scroll(move |_, x, y| {
        write(format!("wheel {x},{y}"));
        glib::Propagation::Stop
    });
    area.add_controller(wheel);
    let keys = gtk4::EventControllerKey::new();
    let write = say(&log);
    keys.connect_key_pressed(move |_, key, code, state| {
        write(format!("key {:?} {code} {:#x}", key.name(), state.bits()));
        match key {
            gdk::Key::Tab | gdk::Key::Escape => glib::Propagation::Proceed,
            _ => glib::Propagation::Stop,
        }
    });
    let write = say(&log);
    keys.connect_key_released(move |_, key, code, state| {
        write(format!(
            "key up {:?} {code} {:#x}",
            key.name(),
            state.bits()
        ));
    });
    area.add_controller(keys);
    (area, log)
}

fn at(x: f64, y: f64) -> Place {
    Place::At { x, y }
}

fn double(x: f64, y: f64) -> HostInput {
    HostInput::Press {
        place: at(x, y),
        button: PointerButton::Primary,
        with: Modifiers::default(),
        is_double: true,
    }
}

fn wheel(x: f64, y: f64, notches: i32) -> HostInput {
    let place = at(x, y);
    HostInput::Wheel { place, notches }
}

fn press(x: f64, y: f64) -> HostInput {
    HostInput::Press {
        place: at(x, y),
        button: PointerButton::Primary,
        with: Modifiers::default(),
        is_double: false,
    }
}

fn drag(places: &[(f64, f64)]) -> HostInput {
    HostInput::Drag {
        places: places.iter().map(|(x, y)| at(*x, *y)).collect(),
        button: PointerButton::Primary,
        with: Modifiers::default(),
    }
}

fn keys(keys: &[&str]) -> HostInput {
    HostInput::Keys(
        keys.iter()
            .map(|key| key.parse::<KeyPress>().unwrap())
            .collect(),
    )
}

impl Form {
    fn begin(&self, input: &HostInput) -> Result<Inputting, ActionError> {
        self.ui.app.input(self.host, input)
    }

    #[track_caller]
    fn input(&self, input: &HostInput) -> Result<(), ActionError> {
        let begun = self.begin(input)?;
        wait_until("the input to be over", || begun.result().is_some());
        begun.result().unwrap()
    }

    /// Why it was refused, as the user of the command reads it.
    #[track_caller]
    fn refusal(&self, input: &HostInput) -> String {
        self.input(input).unwrap_err().to_string()
    }

    /// Puts another widget into the host.
    fn attach(&self, widget: &impl IsA<gtk4::Widget>) {
        nativane_gtk::attach(&self.ui.app, self.host, widget).unwrap();
        self.ui.settle();
    }

    /// Counts what the Button after the host hears of keys.
    fn keys_elsewhere(&self) -> Rc<Cell<usize>> {
        let heard = Rc::new(Cell::new(0));
        let listener = gtk4::EventControllerKey::new();
        let count = Rc::clone(&heard);
        listener.connect_key_pressed(move |_, _, _, _| {
            count.set(count.get() + 1);
            glib::Propagation::Proceed
        });
        let count = Rc::clone(&heard);
        listener.connect_key_released(move |_, _, _, _| count.set(count.get() + 1));
        let after = self.ui.widget::<gtk4::Widget>(self.after);
        after.add_controller(listener);
        heard
    }

    fn take_log(&self) -> Vec<String> {
        self.log.take()
    }

    fn user(&self) -> User {
        User::at(&self.ui.gtk_window(self.window))
    }

    /// Nobody else has heard anything.
    #[track_caller]
    fn assert_silent(&self) {
        self.ui.settle();
        assert_eq!(self.take_log(), Vec::<String>::new());
        assert_eq!(self.ui.take_events(), []);
    }
}

/// Once by XTEST, and once within the process: the widget cannot tell them apart.
#[test]
fn a_widget_hears_the_same_as_from_a_user() {
    gtk_test(|| {
        let form = form();
        let user = form.user();
        let window = form.ui.gtk_window(form.window);
        let last = |line: &str| {
            let line = line.to_owned();
            let log = Rc::clone(&form.log);
            wait_until(&line.clone(), move || {
                log.borrow()
                    .last()
                    .is_some_and(|last| last.starts_with(&line))
            });
        };
        let point = |x, y| {
            user.point_at(&window, &form.area, (x, y));
            let log = Rc::clone(&form.log);
            wait_until("the pointer", move || {
                let start = format!("motion {x},{y} ");
                log.borrow().iter().any(|line| line.starts_with(&start))
            });
        };
        let real = |act: &dyn Fn()| {
            form.take_log();
            act();
            form.take_log()
        };
        point(5.0, 5.0);
        let moved = real(&|| point(30.0, 12.0));
        let pressed = real(&|| {
            user.button(true);
            last("press 1 1");
            user.button(false);
            last("release 1 1");
        });
        let dragged = real(&|| {
            point(10.0, 12.0);
            user.button(true);
            last("press 1");
            point(50.0, 20.0);
            last("drag 40,8");
            point(92.0, 12.0);
            last("drag 82,0");
            user.button(false);
            last("release 1");
        });
        let turned = real(&|| {
            user.turn_wheel();
            last("wheel");
        });
        let typed = real(&|| {
            user.press(gdk::ffi::GDK_KEY_Right as u32);
            user.chord(&[SHIFT], gdk::ffi::GDK_KEY_End as u32);
            user.press(u32::from('a'));
            user.press(u32::from('A'));
            // Of Right 2, and with Shift 4 each; of a 2.
            let log = Rc::clone(&form.log);
            wait_until("the keys", move || log.borrow().len() == 12);
        });
        // The second press counts as a second click while GTK remembers the first.
        let without_count = |log: Vec<String>| -> Vec<String> {
            let lines = log.into_iter();
            lines.map(|line| line.replace(" 1 2 ", " 1 1 ")).collect()
        };
        let made = |input: &HostInput| {
            form.take_log();
            assert_eq!(form.input(input), Ok(()));
            form.take_log()
        };
        made(&HostInput::Hover(at(5.0, 5.0)));
        assert_eq!(made(&HostInput::Hover(at(30.0, 12.0))), moved);
        let mut click = made(&press(30.0, 12.0));
        assert!(click.remove(0).starts_with("motion 30,12"));
        assert_eq!(click, pressed);
        let way = drag(&[(10.0, 12.0), (50.0, 20.0), (92.0, 12.0)]);
        assert_eq!(made(&way), without_count(dragged));
        let mut notch = made(&wheel(92.0, 12.0, 1));
        notch.retain(|line| !line.starts_with("motion"));
        assert_eq!(notch, turned);
        assert_eq!(made(&keys(&["Right", "Shift+End", "a", "A"])), typed);
    });
}

#[test]
fn a_press_has_a_button_modifiers_and_a_second_click_only_if_asked() {
    gtk_test(|| {
        let form = form();
        let with = Modifiers {
            ctrl: true,
            shift: true,
            alt: false,
        };
        let right = HostInput::Press {
            place: at(3.0, 4.0),
            button: PointerButton::Secondary,
            with,
            is_double: false,
        };
        let presses = |form: &Form| {
            let mut log = form.take_log();
            log.retain(|line| line.starts_with("press"));
            log
        };
        form.input(&right).unwrap();
        assert_eq!(presses(&form), ["press 3 1 3,4 0x5"]);
        form.input(&press(3.0, 4.0)).unwrap();
        form.input(&press(3.0, 4.0)).unwrap();
        assert_eq!(presses(&form), ["press 1 1 3,4 0x0", "press 1 1 3,4 0x0"]);
        form.input(&double(3.0, 4.0)).unwrap();
        assert_eq!(presses(&form), ["press 1 1 3,4 0x0", "press 1 2 3,4 0x0"]);
    });
}

#[test]
fn the_pointer_of_the_person_stays_and_a_held_button_refuses_everything() {
    gtk_test(|| {
        let form = form();
        let user = form.user();
        user.point(
            &form.ui.gtk_window(form.window),
            &form.ui.widget::<gtk4::Widget>(form.after),
        );
        let before = user.pointer();
        form.input(&drag(&[(10.0, 10.0), (90.0, 10.0)])).unwrap();
        form.input(&keys(&["Shift+Right"])).unwrap();
        assert_eq!(user.pointer(), before);
        form.ui.settle();
        form.take_log();
        form.ui.take_events();
        // Not in the window, whose Button would have it.
        let window = form.ui.gtk_window(form.window);
        user.point_at(&window, &form.area, (900.0, 700.0));
        user.button(true);
        // `Button1Mask`. The X server hears this program and the user one after the other.
        wait_until("the button", || user.pointer().2 & 0x100 != 0);
        let refused = [
            press(1.0, 1.0),
            HostInput::Hover(at(1.0, 1.0)),
            keys(&["Up"]),
        ];
        let refused = refused.map(|input| form.input(&input));
        user.button(false);
        for result in refused {
            let Err(ActionError::Failed(why)) = result else {
                panic!("{result:?}");
            };
            assert!(why.contains("holds a button"), "{why}");
        }
        form.take_log()
            .iter()
            .for_each(|line| assert!(!line.starts_with("press"), "{line}"));
    });
}

type Does = Box<dyn FnOnce()>;
/// What happens as the widget of a [`Form`] hears something next, once.
type Once = Rc<RefCell<Option<Does>>>;

/// Between the movement to a place and the press there, the real pointer leaves the window or
/// goes to another widget. GTK gives a press to what it has seen under the pointer last, and
/// to nobody if that has left.
#[test]
fn a_press_arrives_whatever_the_real_pointer_does_before_it() {
    gtk_test(|| {
        let form = form();
        let user = Rc::new(form.user());
        let window = form.ui.gtk_window(form.window);
        let after = form.ui.widget::<gtk4::Widget>(form.after);
        let moved = Once::default();
        let motion = gtk4::EventControllerMotion::new();
        let now = Rc::clone(&moved);
        motion.connect_motion(move |_, _, _| now.take().into_iter().for_each(|does| does()));
        form.area.add_controller(motion);

        let away = {
            let (user, window, area) = (Rc::clone(&user), window.clone(), form.area.clone());
            move || user.point_at(&window, &area, (900.0, 700.0))
        };
        let elsewhere = {
            let (user, window) = (Rc::clone(&user), window.clone());
            move || user.point(&window, &after)
        };
        let all: [(&str, Does); 2] = [("away", Box::new(away)), ("elsewhere", Box::new(elsewhere))];
        form.input(&press(3.0, 4.0)).unwrap();
        for (what, does) in all {
            user.point_at(&window, &form.area, (5.0, 50.0));
            user.pointer();
            form.ui.settle();
            form.take_log();
            // The press waits for a while after the movement, as it would be the second one of
            // a double click.
            moved.replace(Some(does));
            let result = form.input(&press(30.0, 12.0));
            assert!(moved.take().is_none(), "{what}");
            let mut log = form.take_log();
            log.retain(|line| line.starts_with("press") || line.starts_with("release"));
            let click = ["press 1 1 30,12 0x0", "release 1 1 30,12 0x100"];
            let expected = (Ok(()), click.map(String::from).into());
            assert_eq!((result, log), expected, "{what}");
        }
        form.ui.settle();
        assert_eq!(form.ui.take_events(), []);
    });
}

/// GDK makes one movement of two that follow each other.
#[test]
fn a_movement_arrives_while_the_real_pointer_moves() {
    gtk_test(|| {
        let form = form();
        let user = form.user();
        let window = form.ui.gtk_window(form.window);
        for place in [5.0, 9.0] {
            user.point_at(&window, &form.area, (place, 20.0));
            // The X server has told the window of it, and GDK has not looked yet.
            user.pointer();
            assert_eq!(form.input(&HostInput::Hover(at(30.0, 12.0))), Ok(()));
            let log = form.take_log();
            assert!(log.contains(&"motion 30,12 0x0".into()), "{log:?}");
            form.ui.settle();
            form.take_log();
        }
    });
}

/// A drag goes on over a neighbour, which hears nothing of it.
#[test]
fn a_drag_that_leaves_the_widget_stays_with_it() {
    gtk_test(|| {
        let form = form();
        form.input(&drag(&[(10.0, 50.0), (10.0, 75.0)])).unwrap();
        let log = form.take_log();
        assert!(log.iter().any(|line| line == "drag 0,25"), "{log:?}");
        assert!(
            log.iter().any(|line| line.starts_with("release 1 1 10,75")),
            "{log:?}"
        );
        form.ui.settle();
        assert_eq!(form.ui.take_events(), []);
    });
}

#[test]
fn keys_go_nowhere_once_tab_has_led_out() {
    gtk_test(|| {
        let form = form();
        let Err(ActionError::Failed(why)) = form.input(&keys(&["Up"])) else {
            panic!("keys without the focus");
        };
        assert!(why.contains("not in the NativeHost"), "{why}");
        form.assert_silent();
        form.input(&press(1.0, 1.0)).unwrap();
        form.take_log();
        let heard = form.keys_elsewhere();
        // Space would click the Button.
        let why = form.refusal(&keys(&["Up", "Tab", "Space", "Up"]));
        assert!(why.contains("after 2 of 4 keys"), "{why}");
        let observed = form.ui.app.observe(form.after).unwrap();
        assert!(observed.unwrap().focused);
        assert_eq!(heard.get(), 0);
        let log = form.take_log();
        assert!(log.iter().all(|line| !line.contains("space")), "{log:?}");
        assert_eq!(form.ui.take_events(), []);
    });
}

#[test]
fn a_password_field_gets_no_keys() {
    gtk_test(|| {
        let form = form();
        let hidden = gtk4::Entry::new();
        hidden.set_visibility(false);
        let shown = gtk4::Entry::new();
        let password = gtk4::PasswordEntry::new();
        let typed = HostInput::Text("aB1 é\n".into());
        for (widget, is_refused) in [
            (hidden.upcast::<gtk4::Widget>(), true),
            (password.upcast(), true),
            (shown.clone().upcast(), false),
        ] {
            nativane_gtk::attach(&form.ui.app, form.host, &widget).unwrap();
            form.ui.settle();
            form.input(&press(60.0, 30.0)).unwrap();
            let result = form.input(&typed);
            if is_refused {
                assert!(
                    matches!(result, Err(ActionError::NotPossible(_))),
                    "{result:?}"
                );
                let editable = widget.downcast::<gtk4::Editable>().unwrap();
                assert_eq!(editable.text(), "");
            }
        }
        // The keyboard of the tests has no é, and then nothing is typed.
        assert_eq!(shown.text(), "");
        form.input(&HostInput::Text("aB1 %".into())).unwrap();
        assert_eq!(shown.text(), "aB1 %");
    });
}

#[test]
fn what_is_on_top_of_the_widget_covers_it() {
    gtk_test(|| {
        let form = form();
        // A window of the application that Nativane knows nothing of.
        let window = form.ui.gtk_window(form.window);
        let modal = gtk4::Window::builder()
            .modal(true)
            .transient_for(&window)
            .build();
        modal.present();
        wait_until("the window", || modal.is_mapped());
        for input in [press(1.0, 1.0), keys(&["Up"])] {
            let result = form.input(&input);
            assert!(matches!(result, Err(ActionError::Behind(_))), "{result:?}");
        }
        modal.destroy();
        let popover = gtk4::Popover::new();
        popover.set_parent(&form.area);
        popover.popup();
        wait_until("the popover", || popover.is_mapped());
        let result = form.input(&press(1.0, 1.0));
        assert!(matches!(result, Err(ActionError::Behind(_))), "{result:?}");
        popover.popdown();
        wait_until("no popover", || !popover.is_mapped());
        popover.unparent();
        form.take_log();
        form.area.set_sensitive(false);
        let result = form.input(&press(1.0, 1.0));
        assert!(matches!(result, Err(ActionError::Failed(_))), "{result:?}");
        form.assert_silent();
    });
}

/// GTK would take the real pointer.
#[test]
fn nothing_is_dragged_out_of_the_widget() {
    gtk_test(|| {
        let form = form();
        form.area.add_controller(gtk4::DragSource::new());
        let result = form.input(&drag(&[(10.0, 10.0), (90.0, 10.0)]));
        assert!(
            matches!(result, Err(ActionError::NotPossible(_))),
            "{result:?}"
        );
        assert!(
            form.take_log()
                .iter()
                .all(|line| !line.starts_with("press"))
        );
    });
}

/// Whatever ends a drag, the next real click is a click, and the answer says where it ended.
#[test]
fn nothing_stays_pressed_when_a_drag_cannot_go_on() {
    type Act = fn(&Application, NodeId, NodeId);
    let gone: Act = |app, host, _| app.destroy(host).unwrap();
    let hidden: Act = |app, host, _| app.set(host, PropertyId::Visible, false).unwrap();
    let disabled: Act = |app, host, _| app.set(host, PropertyId::Enabled, false).unwrap();
    let covered: Act = |app, _, window| {
        let dialog = app.create(WidgetKind::Dialog).unwrap();
        app.open(dialog, window).unwrap();
    };
    gtk_test(move || {
        for (act, expected) in [
            (gone, "the widget is no longer in the NativeHost"),
            (hidden, "the node is not shown"),
            (disabled, "the node is disabled"),
            (covered, "a Dialog or Message is in front"),
        ] {
            let form = form();
            let (app, host, window) = (form.ui.app.clone(), form.host, form.window);
            let gesture = gtk4::GestureClick::new();
            gesture.connect_pressed(move |_, _, _, _| {
                let post = move |app: &Application| act(app, host, window);
                app.poster().post(post).unwrap();
            });
            form.area.add_controller(gesture);
            let why = form.refusal(&drag(&[(10.0, 10.0), (50.0, 10.0), (10.0, 75.0)]));
            let expected = format!("after 1 of 3 places: {expected}");
            assert!(why.starts_with(&expected), "{expected}: {why}");
            form.ui.settle();
            assert_eq!(form.ui.take_events(), []);
            let log = form.take_log();
            let moves = log.iter().filter(|line| line.starts_with("drag "));
            assert_eq!(moves.count(), 0, "{expected}: {log:?}");
            for root in form.ui.app.roots() {
                if root != form.window {
                    form.ui.app.destroy(root).unwrap();
                }
            }
            form.ui.settle();
            let window = form.ui.gtk_window(form.window);
            let pointer = form.area.display().default_seat().unwrap().pointer();
            let state = window.surface().unwrap().device_position(&pointer.unwrap());
            let held = state.map_or(gdk::ModifierType::empty(), |(_, _, state)| state);
            assert!(!held.contains(gdk::ModifierType::BUTTON1_MASK));
            if form.area.display().type_().name() != "GdkX11Display" {
                // Run by hand with Wayland, where the tests have no user.
                continue;
            }
            form.user()
                .click(&window, &form.ui.widget::<gtk4::Widget>(form.after));
            let mut events = Vec::new();
            wait_until("the click", || {
                events.extend(form.ui.take_events());
                !events.is_empty()
            });
            assert_eq!(events, [(form.after, EventKind::Click, None)], "{expected}");
        }
    });
}

/// Whoever asks again has to know what the widget has got already.
#[test]
fn what_is_refused_on_the_way_says_how_much_has_arrived() {
    gtk_test(|| {
        let form = form();
        // The application disables the host when this has come for the nth time.
        let ends = Rc::new(Cell::new((gdk::EventType::Scroll, 0)));
        let watcher = gtk4::EventControllerLegacy::new();
        let (next, app, host) = (Rc::clone(&ends), form.ui.app.clone(), form.host);
        watcher.connect_event(move |_, event| {
            let (kind, left) = next.get();
            if event.event_type() == kind && left > 0 {
                next.set((kind, left - 1));
                if left == 1 {
                    let disable =
                        move |app: &Application| app.set(host, PropertyId::Enabled, false).unwrap();
                    app.poster().post(disable).unwrap();
                }
            }
            glib::Propagation::Proceed
        });
        form.area.add_controller(watcher);
        let drag = drag(&[(33.0, 12.0), (34.0, 12.0), (35.0, 12.0)]);
        use gdk::EventType::{ButtonRelease, MotionNotify, Scroll};
        for (input, kind, nth, expected) in [
            (
                press(30.0, 12.0),
                MotionNotify,
                1,
                "after 0 of 1 click, with the pointer at the place",
            ),
            (double(31.0, 12.0), ButtonRelease, 1, "after 1 of 2 clicks"),
            (wheel(32.0, 12.0, 3), Scroll, 1, "after 1 of 3 notches"),
            (drag, MotionNotify, 2, "after 2 of 3 places"),
        ] {
            form.ui.set(form.host, PropertyId::Enabled, true);
            form.ui.settle();
            ends.set((kind, nth));
            let expected = format!("{expected}: the node is disabled");
            assert_eq!(form.refusal(&input), expected);
        }
        // Nothing has arrived, so nothing is said of it.
        let refused = form.input(&press(30.0, 12.0));
        assert_eq!(refused, Err(ActionError::Disabled));
    });
}

/// The widget, or the application, gives the focus away when it gets a key.
#[test]
fn keys_stop_when_the_focus_goes_elsewhere_in_the_middle() {
    gtk_test(|| {
        let form = form();
        form.input(&press(1.0, 1.0)).unwrap();
        let after = form.ui.widget::<gtk4::Widget>(form.after);
        let others = form.keys_elsewhere();
        let giving = gtk4::EventControllerKey::new();
        giving.set_propagation_phase(gtk4::PropagationPhase::Capture);
        giving.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Down || key == gdk::Key::Shift_L {
                after.grab_focus();
            }
            glib::Propagation::Proceed
        });
        form.area.add_controller(giving);
        form.take_log();
        // Space would click the Button.
        let why = form.refusal(&keys(&["Up", "Down", "Space", "Up"]));
        assert!(why.starts_with("after 2 of 4 keys: the focus"), "{why}");
        let log = form.take_log();
        assert!(log.iter().all(|line| !line.contains("space")), "{log:?}");
        form.assert_silent();
        // Nor the release of the key that has led there.
        assert_eq!(others.get(), 0);

        // Between the modifier and its key, which is the last one, and is stopped on its way.
        form.input(&press(1.0, 1.0)).unwrap();
        form.take_log();
        let why = form.refusal(&keys(&["Shift+End"]));
        assert!(why.starts_with("after 0 of 1 key: the focus"), "{why}");
        let log = form.take_log();
        assert!(log.iter().all(|line| !line.contains("End")), "{log:?}");
        assert_eq!(others.get(), 0);
    });
}

/// A text goes on into a field for a password no more than it begins there.
#[test]
fn a_text_stops_before_a_password_field() {
    gtk_test(|| {
        let form = form();
        let fields = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        let (name, password) = (gtk4::Entry::new(), gtk4::PasswordEntry::new());
        fields.append(&name);
        fields.append(&password);
        form.attach(&fields);
        form.input(&press(20.0, 30.0)).unwrap();
        let why = form.refusal(&HostInput::Text("anna\tsecret".into()));
        let expected = "after 5 of 11 keys: the focus is in a field for a password";
        assert!(why.starts_with(expected), "{why}");
        assert_eq!(
            (name.text().as_str(), password.text().as_str()),
            ("anna", "")
        );
    });
}

/// The context menu of a text field has Paste, and Cut and Copy of what is selected.
#[test]
fn keys_do_not_reach_a_popover_of_the_widget_but_escape_closes_it() {
    gtk_test(|| {
        let form = form();
        let entry = gtk4::Entry::new();
        entry.set_width_chars(10);
        form.attach(&entry);
        entry.clipboard().set_text("of the person");
        form.input(&press(60.0, 30.0)).unwrap();
        let is_open = || {
            let text = entry.first_child().and_downcast::<gtk4::Text>().unwrap();
            let children = std::iter::successors(text.first_child(), |child| child.next_sibling());
            let mut children = children.filter(|child| child.is::<gtk4::Popover>());
            children.any(|child| child.is_mapped())
        };
        form.input(&keys(&["Shift+F10"])).unwrap();
        wait_until("the menu", is_open);
        for refused in [
            keys(&["Enter"]),
            keys(&["Down", "Enter"]),
            keys(&["Shift+Escape"]),
            HostInput::Text("a".into()),
        ] {
            let result = form.input(&refused);
            assert!(matches!(result, Err(ActionError::Behind(_))), "{result:?}");
        }
        assert!(is_open());
        form.input(&keys(&["Escape"])).unwrap();
        wait_until("no menu", || !is_open());
        // It opens in the middle, and the rest stays out.
        let result = form.input(&keys(&["Shift+F10", "Enter"]));
        let Err(ActionError::Partly { given, error }) = result else {
            panic!("{result:?}");
        };
        assert_eq!((given.done, given.of), (1, 2));
        assert!(matches!(*error, ActionError::Behind(_)), "{error:?}");
        assert_eq!(entry.text(), "");
        form.input(&keys(&["Escape", "a"])).unwrap();
        assert_eq!(entry.text(), "a");
        assert!(!is_open());
    });
}

/// GTK finds a shortcut on the key that has its letter in another layout.
#[test]
fn a_key_that_copies_in_another_layout_is_refused() {
    gtk_test(|| {
        let form = form();
        let entry = gtk4::Entry::new();
        entry.set_text("selected");
        form.attach(&entry);
        entry.clipboard().set_text("of the person");
        form.input(&press(60.0, 30.0)).unwrap();
        form.input(&keys(&["Ctrl+A"])).unwrap();
        let [section, plus_minus, small, capital] = ['§', '±', 'c', 'C'].map(u32::from);
        form.user()
            .with_key([section, plus_minus, small, capital], || {
                let result = form.input(&keys(&["Ctrl+§"]));
                let Err(ActionError::NotPossible(why)) = result else {
                    panic!("{result:?}");
                };
                assert!(why.contains("clipboard"), "{why}");
            });
        assert!(entry.clipboard().is_local());
        let read = glib::MainContext::default();
        let text = read.block_on(entry.clipboard().read_text_future());
        assert_eq!(text.unwrap().as_deref(), Some("of the person"));
    });
}

/// In a Dialog as in a Window, and not in the Window behind it.
#[test]
fn a_host_in_a_dialog_gets_it_and_one_behind_does_not() {
    gtk_test(|| {
        let form = form();
        form.input(&press(1.0, 1.0)).unwrap();
        let (app, window) = (&form.ui.app, form.window);
        let dialog = app.create(WidgetKind::Dialog).unwrap();
        form.ui.set(dialog, PropertyId::Title, "Over it");
        form.ui.listen(dialog, EventKind::CloseRequested);
        let size = [
            (PropertyId::Width, px(200.0)),
            (PropertyId::Height, px(60.0)),
        ];
        let host = form.ui.add(dialog, WidgetKind::NativeHost, &size);
        let (area, log) = logging();
        nativane_gtk::attach(app, host, &area).unwrap();
        // It comes up in the middle of the keys for the host behind it.
        let opens = gtk4::EventControllerKey::new();
        opens.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let poster = app.poster();
        opens.connect_key_pressed(move |_, _, _, _| {
            let open = move |app: &Application| app.open(dialog, window).unwrap();
            poster.post(open).unwrap();
            glib::Propagation::Proceed
        });
        form.area.add_controller(opens);
        form.ui.settle();
        form.take_log();
        let result = form.input(&keys(&["Up", "Down"]));
        let Err(ActionError::Partly { given, error }) = result else {
            panic!("{result:?}");
        };
        assert_eq!((given.done, *error), (1, ActionError::Covered(dialog)));
        let heard = form.take_log();
        assert!(heard.iter().all(|line| !line.contains("Down")), "{heard:?}");
        form.ui.settle();
        for input in [press(1.0, 1.0), keys(&["Up"])] {
            assert_eq!(form.input(&input), Err(ActionError::Covered(dialog)));
        }
        form.assert_silent();
        log.take();
        let input = |input: HostInput| {
            let begun = app.input(host, &input).unwrap();
            wait_until("the input to be over", || begun.result().is_some());
            begun.result().unwrap()
        };
        assert_eq!(input(press(30.0, 12.0)), Ok(()));
        assert_eq!(input(drag(&[(10.0, 12.0), (50.0, 12.0)])), Ok(()));
        assert_eq!(input(keys(&["Right", "Escape"])), Ok(()));
        let log = log.take();
        for line in ["press 1 1 30,12 0x0", "dragged 40,0"] {
            assert!(log.iter().any(|heard| heard == line), "{log:?}");
        }
        assert!(log.iter().any(|line| line.contains("Right")), "{log:?}");
        // The widget does not take Escape, so it goes on to the Dialog.
        form.ui.settle();
        let events = form.ui.take_events();
        assert_eq!(events, [(dialog, EventKind::CloseRequested, None)]);
        assert_eq!(form.take_log(), Vec::<String>::new());
    });
}

/// Another program is in front, and has the keyboard of the person. It hears nothing.
#[test]
fn a_window_behind_another_program_gets_it_and_that_program_does_not() {
    gtk_test(|| {
        let form = form();
        let user = form.user();
        let window = form.ui.gtk_window(form.window);
        user.point(&window, &form.area);
        user.cover(&window);
        form.ui.settle();
        form.take_log();
        let before = user.pointer();
        form.input(&press(30.0, 12.0)).unwrap();
        form.input(&drag(&[(10.0, 12.0), (50.0, 12.0)])).unwrap();
        form.input(&wheel(92.0, 12.0, 1)).unwrap();
        form.input(&keys(&["Right"])).unwrap();
        let log = form.take_log();
        for line in [
            "press 1 1 30,12 ",
            "dragged 40,0",
            "wheel 0,1",
            "key Some(\"Right\")",
        ] {
            assert!(
                log.iter().any(|heard| heard.starts_with(line)),
                "{line}: {log:?}"
            );
        }
        assert_eq!(user.heard_elsewhere(), 0);
        assert_eq!(user.pointer(), before);
        assert!(!window.is_active());
    });
}

/// On X11 GTK asks the window manager to move the window with the real pointer.
#[test]
fn nothing_moves_the_window() {
    gtk_test(|| {
        let form = form();
        let handle = gtk4::WindowHandle::new();
        let (area, log) = logging();
        handle.set_child(Some(&area));
        form.attach(&handle);
        for input in [press(10.0, 10.0), drag(&[(10.0, 10.0), (90.0, 10.0)])] {
            let result = form.input(&input);
            assert!(
                matches!(result, Err(ActionError::NotPossible(_))),
                "{result:?}"
            );
            assert_eq!(log.take(), Vec::<String>::new());
        }
        form.input(&HostInput::Hover(at(10.0, 10.0))).unwrap();
        assert!(log.borrow().iter().any(|line| line.starts_with("motion")));
    });
}

/// Nobody waits for the answer any more. What has begun goes on to the release.
#[test]
fn a_drag_that_nobody_waits_for_is_carried_out() {
    gtk_test(|| {
        let form = form();
        drop(form.begin(&drag(&[(10.0, 10.0), (50.0, 10.0)])).unwrap());
        let log = Rc::clone(&form.log);
        wait_until("the release", move || {
            log.borrow().iter().any(|line| line.starts_with("release"))
        });
        assert_eq!(form.input(&HostInput::Hover(at(1.0, 1.0))), Ok(()));
    });
}

/// The end of the application, with the button down.
#[test]
fn an_application_that_ends_in_a_press_leaves_nothing_behind() {
    gtk_test(|| {
        let form = form();
        let app = form.ui.app.clone();
        let gesture = gtk4::GestureClick::new();
        gesture.connect_pressed(move |_, _, _, _| app.quit());
        form.area.add_controller(gesture);
        let begun = form.begin(&drag(&[(10.0, 10.0), (50.0, 10.0)])).unwrap();
        wait_until("the end", || form.ui.app.is_finished());
        drop(form);
        wait_until("the input to be given up", || begun.result().is_some());
    });
}

/// A host that is higher than what it is in, and a place in it that is out of view.
#[test]
fn a_place_out_of_view_is_scrolled_to() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(300.0, 200.0);
        let view = ui.add(window, WidgetKind::ScrollView, &[]);
        let size = [
            (PropertyId::Width, px(200.0)),
            (PropertyId::Height, px(900.0)),
        ];
        let host = ui.add(view, WidgetKind::NativeHost, &size);
        let (area, log) = logging();
        nativane_gtk::attach(&ui.app, host, &area).unwrap();
        ui.settle();
        let begun = ui.app.input(host, &press(20.0, 800.0)).unwrap();
        wait_until("the input to be over", || begun.result().is_some());
        assert_eq!(begun.result(), Some(Ok(())));
        let log = log.take();
        assert!(
            log.iter().any(|line| line.starts_with("press 1 1 20,800")),
            "{log:?}"
        );
    });
}
/// Whoever waits for the answer, as the inspection does, runs one turn after the other. Each
/// step waits for those of the application, and not for these.
#[test]
fn a_tool_that_follows_the_turns_holds_nothing_up() {
    gtk_test(|| {
        let form = form();
        let follows = move |_: &Application, _: &Result<(), TurnError>| {
            std::ops::ControlFlow::Continue(Ok(()))
        };
        form.ui.app.poster().follow_turns(follows).unwrap();
        let places: Vec<_> = (0..10).map(|n| (10.0 + f64::from(n), 10.0)).collect();
        let begun = Instant::now();
        form.input(&drag(&places)).unwrap();
        // It gave up on each of the twelve steps after a second.
        assert!(begun.elapsed() < Duration::from_secs(6));
    });
}
