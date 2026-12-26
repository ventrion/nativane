//! Section 6 of the architecture document: a widget of the application in a
//! NativeHost.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::glib;
use gtk4::prelude::*;
use nativane_core::{
    Action, ActionError, EventKind, NodeId, PropertyId, UsageError, Value, WidgetKind,
};

use crate::support::{Ui, gtk_test, px, text, wait_until};
use crate::x11::{RETURN, TAB, User};

/// A window with a column, and in it a button, an empty host and a button.
struct Form {
    ui: Ui,
    window: NodeId,
    column: NodeId,
    before: NodeId,
    host: NodeId,
    after: NodeId,
}

fn form() -> Form {
    let ui = Ui::new();
    let window = ui.window(400.0, 300.0);
    // The simulated user finds the window by it.
    ui.set(window, PropertyId::Title, "Host");
    let column = ui.add(window, WidgetKind::Column, &[]);
    let button = |label| {
        ui.add(
            column,
            WidgetKind::Button,
            &[(PropertyId::Text, text(label))],
        )
    };
    let before = button("Before");
    let host = ui.add(column, WidgetKind::NativeHost, &[]);
    let after = button("After");
    Form {
        ui,
        window,
        column,
        before,
        host,
        after,
    }
}

impl Form {
    #[track_caller]
    fn attach(&self, widget: &impl IsA<gtk4::Widget>) {
        nativane_gtk::attach(&self.ui.app, self.host, widget).unwrap();
    }

    fn detach(&self) -> Option<gtk4::Widget> {
        nativane_gtk::detach(&self.ui.app, self.host).unwrap()
    }

    fn type_name(&self) -> Option<String> {
        self.ui.app.content_type(self.host).unwrap()
    }

    /// The size of the host, which is where the core put it.
    #[track_caller]
    fn size(&self) -> [f64; 2] {
        self.ui.settle();
        self.ui
            .assert_placed(self.window, &[self.before, self.host, self.after]);
        let [_, _, width, height] = self.ui.place(self.window, self.host);
        [width, height]
    }

    fn is_focused(&self, node: NodeId) -> bool {
        let observed = self.ui.app.observe(node).unwrap();
        observed.is_some_and(|observed| observed.focused)
    }
}

fn area(width: i32, height: i32) -> gtk4::DrawingArea {
    let area = gtk4::DrawingArea::new();
    area.set_content_width(width);
    area.set_content_height(height);
    area
}

fn allocated(widget: &impl IsA<gtk4::Widget>) -> [i32; 2] {
    [widget.width(), widget.height()]
}

#[test]
fn a_widget_has_its_natural_size_unless_the_properties_say_otherwise() {
    gtk_test(|| {
        let form = form();
        // Also before the turn that makes the control of the host.
        let area = area(120, 80);
        form.attach(&area);
        assert_eq!(form.size(), [120.0, 80.0]);
        assert_eq!(allocated(&area), [120, 80]);
        assert_eq!(form.type_name().as_deref(), Some("GtkDrawingArea"));

        form.ui.set(form.host, PropertyId::Width, px(200.0));
        form.ui.set(form.host, PropertyId::Grow, 1.0);
        let [width, height] = form.size();
        assert_eq!(width, 200.0);
        assert!(height > 150.0, "{height}");
        assert_eq!(allocated(&area).map(f64::from), [width, height]);

        // It follows the window like everything else.
        form.ui.resize(form.window, 400, 500);
        let [_, taller] = form.size();
        assert_eq!(taller, height + 200.0);
        assert_eq!(allocated(&area)[1], taller as i32);
    });
}

#[test]
fn a_widget_gets_whole_pixels_and_no_less_than_it_needs() {
    gtk_test(|| {
        let form = form();
        let area = area(50, 30);
        form.attach(&area);
        form.ui.set(form.host, PropertyId::Width, px(80.5));
        form.ui.set(form.host, PropertyId::Height, px(40.25));
        form.ui.settle();
        let [_, y, ..] = form.ui.core_place(form.host);
        let height = (y + 40.25).round() - y.round();
        assert_eq!(allocated(&area), [81, height as i32]);
        // GTK warns about less than the minimum, which fails the test.
        form.ui.set(form.host, PropertyId::Width, px(10.0));
        form.ui.set(form.host, PropertyId::Height, px(10.0));
        form.ui.settle();
        assert_eq!(allocated(&area), [50, 30]);
    });
}

#[test]
fn a_widget_can_need_more_height_when_it_is_narrow() {
    gtk_test(|| {
        let form = form();
        let label = gtk4::Label::new(Some("several words that need lines"));
        label.set_wrap(true);
        form.attach(&label);
        let [wide, one_line] = form.size();
        form.ui.set(form.host, PropertyId::MaxWidth, px(wide / 3.0));
        let [narrow, lines] = form.size();
        assert!(narrow <= wide / 3.0);
        assert!(lines >= 3.0 * one_line, "{lines} {one_line}");
        // The narrowest it can be limits the window.
        let (min, ..) = label.measure(gtk4::Orientation::Horizontal, -1);
        let limit = form.ui.tap.min_sizes.borrow()[&form.window].width;
        assert!(limit >= f64::from(min), "{limit} {min}");
    });
}

#[test]
fn the_layout_follows_a_widget_that_changes_its_size() {
    gtk_test(|| {
        let form = form();
        let area = area(120, 80);
        form.attach(&area);
        assert_eq!(form.size(), [120.0, 80.0]);

        area.set_content_width(150);
        area.set_content_height(40);
        assert_eq!(form.size(), [150.0, 40.0]);
        // Inside another widget, and by its visibility.
        let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        let (left, right) = (self::area(30, 20), self::area(40, 25));
        row.append(&left);
        row.append(&right);
        form.attach(&row);
        assert_eq!(form.size(), [70.0, 25.0]);
        right.set_content_width(60);
        assert_eq!(form.size(), [90.0, 25.0]);
        left.set_visible(false);
        assert_eq!(form.size(), [60.0, 25.0]);
        row.set_visible(false);
        assert_eq!(form.size(), [0.0, 0.0]);
        row.set_visible(true);
        assert_eq!(form.size(), [60.0, 25.0]);

        // Then it is quiet, and no turn is asked for by drawing.
        let layouts = form.ui.tap.layouts.get();
        form.ui.settle();
        form.ui.settle();
        assert_eq!(form.ui.tap.layouts.get(), layouts);
        assert!(!form.ui.app.is_turn_requested());
    });
}

mod restless {
    use gtk4::glib;
    use gtk4::subclass::prelude::*;

    #[derive(Default)]
    pub struct Restless;

    #[glib::object_subclass]
    impl ObjectSubclass for Restless {
        const NAME: &'static str = "TestRestless";
        type Type = super::Restless;
        type ParentType = gtk4::Widget;
    }

    impl ObjectImpl for Restless {}

    impl WidgetImpl for Restless {
        fn measure(&self, _: gtk4::Orientation, _: i32) -> (i32, i32, i32, i32) {
            use gtk4::prelude::WidgetExt;
            self.obj().queue_resize();
            (10, 20, -1, -1)
        }
    }
}
glib::wrapper! {
    pub struct Restless(ObjectSubclass<restless::Restless>)
        @extends gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

/// A widget that asks for another size whenever it is measured, as a careless
/// one may, neither hangs a turn nor makes it fail.
#[test]
fn a_widget_that_never_stops_asking_does_not_stop_the_turns() {
    gtk_test(|| {
        let form = form();
        let widget: Restless = glib::Object::new();
        form.attach(&widget);
        wait_until("the widget", || widget.is_mapped());
        form.ui.set(form.before, PropertyId::Text, "Still here");
        let button: gtk4::Button = form.ui.widget(form.before);
        wait_until("a turn", || button.label().as_deref() == Some("Still here"));
        assert_eq!(form.ui.gtk.take_errors(), []);
        form.detach();
        form.ui.settle();
    });
}

/// The weak references are to the widgets themselves, so one that is empty
/// proves that nobody holds the widget: neither the host nor a closure. The
/// closures of the widgets hold nothing here.
#[test]
fn whoever_attaches_is_not_left_with_a_leak() {
    gtk_test(|| {
        let form = form();
        let attach = || {
            let area = area(10, 10);
            form.attach(&area);
            area.downgrade()
        };
        let first = attach();
        form.ui.settle();
        assert!(first.upgrade().is_some(), "the host holds it");

        // Replace.
        let second = attach();
        form.ui.settle();
        assert!(first.upgrade().is_none());
        assert!(second.upgrade().is_some());

        // Detach.
        drop(form.detach());
        form.ui.settle();
        assert!(second.upgrade().is_none());

        // Destroy, also with an ancestor, and also if somebody still has the
        // control of the host.
        let third = attach();
        form.ui.settle();
        let control: gtk4::Widget = form.ui.widget(form.host);
        form.ui.app.destroy(form.column).unwrap();
        form.ui.settle();
        assert!(third.upgrade().is_none());
        assert_eq!(control.first_child(), None);

        // A host that comes and goes before a turn has seen it.
        let host = form.ui.app.create(WidgetKind::NativeHost).unwrap();
        let area = area(10, 10);
        nativane_gtk::attach(&form.ui.app, host, &area).unwrap();
        let fourth = area.downgrade();
        drop(area);
        form.ui.app.destroy(host).unwrap();
        assert!(fourth.upgrade().is_some());
        form.ui.settle();
        assert!(fourth.upgrade().is_none());
    });
}

#[test]
fn the_end_of_the_application_releases_the_widgets() {
    gtk_test(|| {
        let (app, _) = nativane_gtk::application().unwrap();
        let window = app.create(WidgetKind::Window).unwrap();
        let shown = app.create(WidgetKind::NativeHost).unwrap();
        app.append(window, shown).unwrap();
        let area = area(10, 10);
        nativane_gtk::attach(&app, shown, &area).unwrap();
        wait_until("the widget", || area.is_mapped());
        // And one that no turn has seen.
        let waiting = app.create(WidgetKind::NativeHost).unwrap();
        let other = self::area(10, 10);
        nativane_gtk::attach(&app, waiting, &other).unwrap();
        // The application keeps a reference of its own, and can go on.
        drop(app);
        assert_eq!(area.parent(), None);
        assert_eq!(other.parent(), None);
        let weak = [area.downgrade(), other.downgrade()];
        drop((area, other));
        assert!(weak.iter().all(|weak| weak.upgrade().is_none()));
    });
}

#[test]
fn what_cannot_be_hosted_is_refused_and_changes_nothing() {
    gtk_test(|| {
        let form = form();
        let own = area(20, 20);
        form.attach(&own);
        form.ui.settle();
        let refused = |host, widget: &gtk4::Widget| {
            let error = nativane_gtk::attach(&form.ui.app, host, widget).unwrap_err();
            assert_eq!(own.parent(), Some(form.ui.widget(form.host)));
            error
        };
        let reason = |widget: &gtk4::Widget| match refused(form.host, widget) {
            UsageError::InvalidContent(reason) => reason,
            error => panic!("{error}"),
        };

        let parent = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        let child = area(5, 5);
        parent.append(&child);
        assert_eq!(reason(child.upcast_ref()), "it has a parent already");
        assert_eq!(child.parent().as_ref(), Some(parent.upcast_ref()));
        let window = gtk4::Window::new();
        assert_eq!(reason(window.upcast_ref()), "it is a window or a popover");
        window.destroy();
        let popover = gtk4::Popover::new();
        assert_eq!(reason(popover.upcast_ref()), "it is a window or a popover");
        let column: gtk4::Widget = form.ui.widget(form.column);
        assert_eq!(reason(&column), "the NativeHost is inside it");
        let label = form.ui.app.create(WidgetKind::Label).unwrap();
        form.ui.settle();
        let label: gtk4::Widget = form.ui.widget(label);
        assert_eq!(reason(&label), "it is the control of a node");

        // That of another host, also of one that no turn has seen.
        let other = form.ui.app.create(WidgetKind::NativeHost).unwrap();
        assert_eq!(
            refused(other, own.upcast_ref()),
            UsageError::InvalidContent("it has a parent already")
        );
        nativane_gtk::attach(&form.ui.app, other, &parent).unwrap();
        assert_eq!(reason(parent.upcast_ref()), "it has a parent already");

        let free = area(5, 5);
        assert_eq!(
            refused(form.before, free.upcast_ref()),
            UsageError::NotAHost(WidgetKind::Button)
        );
        form.ui.app.destroy(other).unwrap();
        assert_eq!(
            refused(other, free.upcast_ref()),
            UsageError::StaleNode(other)
        );
        assert_eq!(free.parent(), None);
        // The one it has is no error.
        form.attach(&own);
        assert_eq!(form.size(), [20.0, 20.0]);
    });
}

#[test]
fn the_application_may_take_the_widget_away_itself() {
    gtk_test(|| {
        let form = form();
        let widget = gtk4::Entry::new();
        form.attach(&widget);
        form.ui.settle();
        widget.grab_focus();
        assert!(form.is_focused(form.host));

        widget.unparent();
        assert_eq!(form.type_name(), None);
        assert_eq!(form.size(), [0.0, 0.0]);
        assert_eq!(form.detach(), None);
        let area = area(30, 40);
        form.attach(&area);
        assert_eq!(form.size(), [30.0, 40.0]);
        // It is free to be used again.
        form.attach(&widget);
        assert_eq!(area.parent(), None);
        form.ui.settle();
        assert_eq!(form.type_name().as_deref(), Some("GtkEntry"));
    });
}

#[test]
fn a_host_that_is_moved_hidden_or_disabled_keeps_its_widget() {
    gtk_test(|| {
        let form = form();
        let (ui, app) = (&form.ui, &form.ui.app);
        let entry = gtk4::Entry::new();
        form.attach(&entry);
        ui.settle();
        entry.set_text("kept");
        let is_kept = || form.type_name().as_deref() == Some("GtkEntry") && entry.text() == "kept";

        // Another position, another parent, and none.
        app.insert(form.column, form.host, 0).unwrap();
        form.size();
        assert!(is_kept() && entry.is_mapped());
        let row = ui.add(form.column, WidgetKind::Row, &[]);
        app.append(row, form.host).unwrap();
        form.size();
        assert!(is_kept() && entry.is_mapped());
        app.detach(form.host).unwrap();
        ui.settle();
        assert!(is_kept() && !entry.is_mapped());
        app.append(row, form.host).unwrap();
        ui.set(form.host, PropertyId::Visible, false);
        ui.settle();
        assert!(is_kept() && !entry.is_mapped());
        // What changes meanwhile is seen when it is shown.
        entry.set_size_request(230, 60);
        ui.set(form.host, PropertyId::Visible, true);
        assert_eq!(form.size(), [230.0, 60.0]);

        // Disabled as in any insensitive container.
        entry.grab_focus();
        assert!(form.is_focused(form.host));
        ui.set(row, PropertyId::Enabled, false);
        ui.settle();
        assert!(is_kept() && entry.get_sensitive() && !entry.is_sensitive());
        assert!(!form.is_focused(form.host));
        assert!(!entry.grab_focus());
        ui.set(row, PropertyId::Enabled, true);
        ui.settle();
        assert!(entry.is_sensitive() && entry.grab_focus());
    });
}

/// The names of what gets the focus with each press of Tab, or Shift and Tab.
fn tour(form: &Form, user: &User, inside: &[&gtk4::Widget], back: bool) -> Vec<&'static str> {
    let window = form.ui.gtk_window(form.window);
    let (before, after) = (form.before, form.after);
    let ends: [gtk4::Widget; 2] = [form.ui.widget(before), form.ui.widget(after)];
    let focus = || gtk4::prelude::GtkWindowExt::focus(&window);
    let is_in = |outer: &gtk4::Widget| {
        focus().is_some_and(|focus| focus == *outer || focus.is_ancestor(outer))
    };
    let (start, end) = if back { (1, 0) } else { (0, 1) };
    assert!(ends[start].grab_focus());
    let mut names = Vec::new();
    while !is_in(&ends[end]) {
        assert!(names.len() < 9, "{names:?}");
        let last = focus();
        if back {
            user.shift_press(TAB);
        } else {
            user.press(TAB);
        }
        wait_until("the focus to move", || focus() != last);
        let place = inside.iter().position(|widget| is_in(widget));
        names.push(place.map_or("end", |place| ["first", "second"][place]));
        assert_eq!(form.is_focused(form.host), place.is_some());
    }
    names
}

#[test]
fn tab_enters_and_leaves_the_widget_in_both_directions() {
    gtk_test(|| {
        let form = form();
        form.ui.settle();
        let user = User::at(&form.ui.gtk_window(form.window));

        let widgets = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        let (first, second) = (gtk4::Entry::new(), gtk4::Button::with_label("b"));
        widgets.append(&first);
        widgets.append(&second);
        let inside: [&gtk4::Widget; 2] = [first.upcast_ref(), second.upcast_ref()];
        form.attach(&widgets);
        form.ui.settle();
        assert_eq!(
            tour(&form, &user, &inside, false),
            ["first", "second", "end"]
        );
        assert_eq!(
            tour(&form, &user, &inside, true),
            ["second", "first", "end"]
        );

        // The widget itself, and a place that is not the one on screen.
        let area = area(20, 20);
        area.set_focusable(true);
        form.attach(&area);
        form.ui.settle();
        let inside: [&gtk4::Widget; 1] = [area.upcast_ref()];
        assert_eq!(tour(&form, &user, &inside, false), ["first", "end"]);
        assert_eq!(tour(&form, &user, &inside, true), ["first", "end"]);

        // Nothing to focus: it cannot, it is hidden, or there is nothing.
        area.set_focusable(false);
        assert_eq!(tour(&form, &user, &inside, false), ["end"]);
        assert_eq!(tour(&form, &user, &inside, true), ["end"]);
        area.set_focusable(true);
        area.set_visible(false);
        form.ui.settle();
        assert_eq!(tour(&form, &user, &inside, false), ["end"]);
        assert_eq!(tour(&form, &user, &inside, true), ["end"]);
        form.detach();
        form.ui.settle();
        assert_eq!(tour(&form, &user, &inside, false), ["end"]);
    });
}

#[test]
fn events_inside_the_widget_belong_to_the_application() {
    gtk_test(|| {
        let form = form();
        let ui = &form.ui;
        let input = ui.add(form.column, WidgetKind::TextInput, &[]);
        for (node, event) in [
            (form.before, EventKind::Click),
            (form.after, EventKind::Click),
            (input, EventKind::Change),
            (input, EventKind::Submit),
        ] {
            ui.listen(node, event);
        }
        let widgets = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        let (entry, button) = (gtk4::Entry::new(), gtk4::Button::with_label("own"));
        widgets.append(&entry);
        widgets.append(&button);
        let heard = Rc::new(RefCell::new(Vec::new()));
        let hears = Rc::clone(&heard);
        entry.connect_activate(move |entry| hears.borrow_mut().push(entry.text().to_string()));
        let hears = Rc::clone(&heard);
        button.connect_clicked(move |_| hears.borrow_mut().push("click".into()));
        form.attach(&widgets);
        ui.settle();

        let window = ui.gtk_window(form.window);
        let user = User::at(&window);
        user.click(&window, &entry);
        wait_until("the focus", || form.is_focused(form.host));
        user.type_text("hi");
        user.press(RETURN);
        user.click(&window, &button);
        wait_until("both", || heard.borrow().len() == 2);
        ui.settle();
        assert_eq!(*heard.borrow(), ["hi", "click"]);
        assert_eq!(ui.take_events(), []);

        // Nor does the inspection operate it.
        for action in [Action::Click, Action::Focus, Action::Submit] {
            let result = ui.app.perform(form.host, &action);
            assert_eq!(result, Err(ActionError::Unsupported));
        }
        assert_eq!(
            ui.app.focus(form.host),
            Err(UsageError::NotFocusable(WidgetKind::NativeHost))
        );
    });
}

/// With the focus in the widget, out of its own signal, and in a turn.
#[test]
fn a_widget_can_go_at_any_moment() {
    #[derive(Clone, Copy, Debug)]
    enum How {
        Detach,
        Replace,
        Destroy,
        Close,
    }
    gtk_test(|| {
        for how in [How::Detach, How::Replace, How::Destroy, How::Close] {
            for in_turn in [false, true] {
                let form = form();
                let own = gtk4::Button::with_label("own");
                let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
                let entry = gtk4::Entry::new();
                row.append(&entry);
                row.append(&own);
                form.attach(&row);
                form.ui.settle();
                entry.grab_focus();

                let (app, host, window) = (form.ui.app.downgrade(), form.host, form.window);
                let done = Rc::new(Cell::new(false));
                let is_done = Rc::clone(&done);
                let go = move || {
                    let app = app.upgrade().unwrap();
                    match how {
                        How::Detach => drop(nativane_gtk::detach(&app, host).unwrap()),
                        How::Replace => {
                            nativane_gtk::attach(&app, host, &area(10, 10)).unwrap();
                        }
                        How::Destroy => app.destroy(host).unwrap(),
                        How::Close => app.close(window).unwrap(),
                    }
                    is_done.set(true);
                };
                let button: gtk4::Button = form.ui.widget(form.before);
                if in_turn {
                    let handler = move |_: &nativane_core::Event| go();
                    let set = form
                        .ui
                        .app
                        .set_handler(form.before, EventKind::Click, handler);
                    set.unwrap();
                    button.emit_clicked();
                } else {
                    own.connect_clicked(move |_| go());
                    own.emit_clicked();
                }
                wait_until("the change", || done.get());
                form.ui.settle();
                assert_eq!(row.parent(), None, "{how:?} in a turn: {in_turn}");
                let weak = (row.downgrade(), own.downgrade());
                drop((row, own, entry));
                assert!(weak.0.upgrade().is_none(), "{how:?}");
                assert!(weak.1.upgrade().is_none(), "{how:?}");
            }
        }
    });
}

/// A signal of the widget that goes may attach another one, which stays.
#[test]
fn a_widget_that_goes_may_change_its_host() {
    gtk_test(|| {
        let form = form();
        let (first, last) = (area(10, 10), area(50, 60));
        let (app, host, next) = (form.ui.app.downgrade(), form.host, last.clone());
        first.connect_parent_notify(move |first| {
            if first.parent().is_none() {
                nativane_gtk::attach(&app.upgrade().unwrap(), host, &next).unwrap();
            }
        });
        form.attach(&first);
        form.ui.settle();
        form.attach(&area(20, 20));
        assert_eq!(form.size(), [50.0, 60.0]);
        assert!(last.is_mapped());

        // Also while the core destroys the node.
        let (app, seen) = (form.ui.app.downgrade(), Rc::new(Cell::new(None)));
        let result = Rc::clone(&seen);
        last.connect_parent_notify(move |_| {
            let app = app.upgrade().unwrap();
            result.set(nativane_gtk::attach(&app, host, &area(1, 1)).err());
        });
        form.ui.app.destroy(form.host).unwrap();
        form.ui.settle();
        assert_eq!(seen.take(), Some(UsageError::StaleNode(host)));
    });
}

/// The largest size of a control and the rule that all runs from left to right
/// are Nativane's.
#[test]
fn what_is_inside_the_widget_follows_no_rule_of_nativane() {
    gtk_test(|| {
        let default = gtk4::Widget::default_direction();
        gtk4::Widget::set_default_direction(gtk4::TextDirection::Rtl);
        let form = form();
        let tall = area(20, 20_000);
        let scroll = gtk4::ScrolledWindow::new();
        scroll.set_child(Some(&tall));
        scroll.set_size_request(100, 100);
        let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        let label = gtk4::Label::new(Some("a"));
        row.append(&scroll);
        row.append(&label);
        form.attach(&row);
        form.ui
            .set(form.host, PropertyId::Enabled, Value::Bool(false));
        let _ = form.size();
        assert_eq!(tall.height(), 20_000);
        assert_eq!(label.direction(), gtk4::TextDirection::Rtl);
        let x = |widget: &gtk4::Widget| widget.compute_bounds(&row).unwrap().x();
        assert!(x(label.upcast_ref()) < x(scroll.upcast_ref()));
        gtk4::Widget::set_default_direction(default);

        // A widget larger than the limit is cut off, not made smaller.
        let huge = area(10, 9_000);
        form.attach(&huge);
        form.ui.settle();
        assert_eq!(huge.height(), 9_000);
    });
}
