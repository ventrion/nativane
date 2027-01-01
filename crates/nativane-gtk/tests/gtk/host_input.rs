//! Section 7 of the architecture document: the pointer and keys of a user for the widget in a
//! NativeHost, made within the process.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{gdk, glib};
use nativane_core::{
    ActionError, EventKind, HostInput, Inputting, KeyPress, Modifiers, NodeId, Place,
    PointerButton, PropertyId, WidgetKind,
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
        write(format!("press {button} {n} {x},{y} {state:#x}"));
    });
    let write = say(&log);
    click.connect_released(move |click, n, x, y| {
        let (button, state) = (click.current_button(), state(click.upcast_ref()));
        write(format!("release {button} {n} {x},{y} {state:#x}"));
    });
    area.add_controller(click);
    let drag = gtk4::GestureDrag::new();
    let write = say(&log);
    drag.connect_drag_update(move |_, x, y| write(format!("drag {x},{y}")));
    let write = say(&log);
    drag.connect_drag_end(move |_, x, y| write(format!("dragged {x},{y}")));
    area.add_controller(drag);
    let motion = gtk4::EventControllerMotion::new();
    let write = say(&log);
    motion.connect_motion(move |motion, x, y| {
        write(format!("motion {x},{y} {:#x}", state(motion.upcast_ref())));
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
            gdk::Key::Tab => glib::Propagation::Proceed,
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
        let mut wheel = made(&HostInput::Wheel {
            place: at(92.0, 12.0),
            notches: 1,
        });
        wheel.retain(|line| !line.starts_with("motion"));
        assert_eq!(wheel, turned);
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
        let double = HostInput::Press {
            place: at(3.0, 4.0),
            button: PointerButton::Primary,
            with: Modifiers::default(),
            is_double: true,
        };
        form.input(&double).unwrap();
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
        let heard = Rc::new(Cell::new(0));
        let listener = gtk4::EventControllerKey::new();
        let count = Rc::clone(&heard);
        listener.connect_key_pressed(move |_, _, _, _| {
            count.set(count.get() + 1);
            glib::Propagation::Proceed
        });
        let count = Rc::clone(&heard);
        listener.connect_key_released(move |_, _, _, _| count.set(count.get() + 1));
        form.ui
            .widget::<gtk4::Widget>(form.after)
            .add_controller(listener);
        // Space would click the Button.
        let Err(ActionError::Failed(why)) = form.input(&keys(&["Up", "Tab", "Space", "Up"])) else {
            panic!("keys beyond the host");
        };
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

/// Whatever ends a drag, the next real click is a click.
#[test]
fn nothing_stays_pressed_when_the_host_goes_in_the_middle_of_a_drag() {
    gtk_test(|| {
        let form = form();
        let (app, host) = (form.ui.app.clone(), form.host);
        let gesture = gtk4::GestureClick::new();
        gesture.connect_pressed(move |_, _, _, _| {
            app.poster()
                .post(move |app| app.destroy(host).unwrap())
                .unwrap();
        });
        form.area.add_controller(gesture);
        let result = form.input(&drag(&[(10.0, 10.0), (50.0, 10.0), (10.0, 75.0)]));
        assert!(matches!(result, Err(ActionError::Failed(_))), "{result:?}");
        form.ui.settle();
        assert_eq!(form.ui.take_events(), []);
        let window = form.ui.gtk_window(form.window);
        form.user()
            .click(&window, &form.ui.widget::<gtk4::Widget>(form.after));
        let mut events = Vec::new();
        wait_until("the click", || {
            events.extend(form.ui.take_events());
            !events.is_empty()
        });
        assert_eq!(events, [(form.after, EventKind::Click, None)]);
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
