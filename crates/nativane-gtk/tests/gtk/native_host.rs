//! Section 6 of the architecture document: a widget of the application in a
//! NativeHost.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::glib;
use gtk4::prelude::*;
use nativane_core::{
    Action, ActionError, Capability, EventKind, NodeId, PropertyId, UsageError, Value, WidgetKind,
};

use crate::support::{Ui, gtk_test, px, take_warnings, text, wait_until};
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
        let drawn = Rc::new(Cell::new([0, 0]));
        let draws = Rc::clone(&drawn);
        area.set_draw_func(move |_, _, width, height| draws.set([width, height]));
        form.attach(&area);
        assert_eq!(form.size(), [120.0, 80.0]);
        assert_eq!(allocated(&area), [120, 80]);
        assert_eq!(drawn.get(), [120, 80]);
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
        let (app, gtk) = nativane_gtk::application().unwrap();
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
        // The application keeps references of its own, also to the controls of
        // the hosts, and can go on.
        wait_until("the other", || other.parent().is_some());
        let controls = [gtk.widget(shown).unwrap(), other.parent().unwrap()];
        drop(app);
        wait_until("the release", || area.parent().is_none());
        for control in controls {
            assert_eq!(control.first_child(), None);
        }
        assert_eq!(area.parent(), None);
        assert_eq!(other.parent(), None);
        let weak = [area.downgrade(), other.downgrade()];
        drop((area, other));
        assert!(weak.iter().all(|weak| weak.upgrade().is_none()));
    });
}

/// The focus is on nothing then, not on the next control as GTK would have it
/// with the next drawing. Until that drawing GTK would hold the widget.
#[test]
fn a_widget_that_goes_takes_the_focus_with_it() {
    gtk_test(|| {
        let form = form();
        form.ui.settle();
        let window = form.ui.gtk_window(form.window);
        let focus = || gtk4::prelude::GtkWindowExt::focus(&window);
        for replaces in [false, true] {
            let entry = gtk4::Entry::new();
            form.attach(&entry);
            form.ui.settle();
            entry.grab_focus();
            assert!(form.is_focused(form.host));
            let weak = entry.downgrade();
            drop(entry);
            if replaces {
                form.attach(&area(10, 10));
            } else {
                drop(form.detach());
            }
            assert!(!form.is_focused(form.host));
            wait_until("the release", || weak.upgrade().is_none());
            assert_eq!(focus(), None);
            form.ui.settle();
            assert_eq!(focus(), None);
        }
    });
}

/// GTK can leave a window without a focus, but with the state of one.
#[test]
fn a_widget_goes_after_gtk_has_lost_the_focus() {
    gtk_test(|| {
        let form = form();
        form.ui.app.destroy(form.after).unwrap();
        form.ui.settle();
        // A control goes that has the focus, and there is no other.
        let before: gtk4::Widget = form.ui.widget(form.before);
        before.grab_focus();
        form.ui.app.destroy(form.before).unwrap();
        form.ui.settle();
        let area = area(10, 10);
        form.attach(&area);
        form.ui.settle();
        form.detach();
        wait_until("the release", || area.parent().is_none());

        // The application takes a widget away that has the focus.
        let entry = gtk4::Entry::new();
        form.attach(&entry);
        form.ui.settle();
        entry.grab_focus();
        entry.unparent();
        form.ui.settle();
        form.attach(&area);
        form.ui.settle();
        form.detach();
        wait_until("the release", || area.parent().is_none());
    });
}

/// A turn is enough, as for a property. GTK itself would ask for one only when
/// it draws, and show the widget with the old size first.
#[test]
fn another_widget_is_laid_out_with_the_next_turn() {
    gtk_test(|| {
        let form = form();
        form.attach(&area(10, 10));
        assert_eq!(form.size(), [10.0, 10.0]);
        let height = || form.ui.core_place(form.host)[3];
        form.attach(&area(50, 60));
        assert!(form.ui.app.is_turn_requested());
        wait_until("the turn", || !form.ui.app.is_turn_requested());
        assert_eq!(height(), 60.0);
        form.detach();
        assert!(form.ui.app.is_turn_requested());
        wait_until("the turn", || !form.ui.app.is_turn_requested());
        assert_eq!(height(), 0.0);
    });
}

#[test]
fn an_application_of_another_backend_is_refused() {
    gtk_test(|| {
        let (app, _) = nativane_headless::application().unwrap();
        let host = app.create(WidgetKind::NativeHost).unwrap();
        let area = area(5, 5);
        let refused = UsageError::MissingCapability(Capability::NativeHost);
        assert_eq!(
            nativane_gtk::attach(&app, host, &area),
            Err(refused.clone())
        );
        assert_eq!(nativane_gtk::detach(&app, host), Err(refused));
        assert_eq!(area.parent(), None);
    });
}

/// In its own signal `unmap` a widget goes only when GTK is done with it. The
/// application can end before that.
#[test]
fn the_end_of_the_application_releases_a_widget_that_is_still_going() {
    gtk_test(|| {
        let (app, gtk) = nativane_gtk::application().unwrap();
        let window = app.create(WidgetKind::Window).unwrap();
        let host = app.create(WidgetKind::NativeHost).unwrap();
        app.append(window, host).unwrap();
        let area = area(10, 10);
        nativane_gtk::attach(&app, host, &area).unwrap();
        wait_until("the widget", || area.is_mapped());
        let weak = app.downgrade();
        area.connect_unmap(move |area| {
            if let Some(app) = weak.upgrade() {
                let detached = nativane_gtk::detach(&app, host).unwrap();
                assert_eq!(detached.as_ref(), Some(area.upcast_ref()));
                assert_eq!(app.content_type(host), Ok(None));
            }
        });
        area.set_visible(false);
        let control = gtk.widget(host).unwrap();
        assert_eq!(area.parent().as_ref(), Some(&control));
        drop(app);
        wait_until("the release", || area.parent().is_none());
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
        wait_until("the release", || area.parent().is_none());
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
        for action in [Action::Click, Action::Submit] {
            let result = ui.app.perform(form.host, &action);
            assert_eq!(result, Err(ActionError::Unsupported));
        }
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

/// Also what no turn has seen, and what is still to go to another host.
#[test]
fn a_widget_can_move_to_another_host_before_gtk_lets_it_go() {
    gtk_test(|| {
        let form = form();
        let app = &form.ui.app;
        let other = form.ui.add(form.column, WidgetKind::NativeHost, &[]);
        let attach = |host, widget: &gtk4::DrawingArea| {
            nativane_gtk::attach(app, host, widget).unwrap();
        };
        let detach = |host| nativane_gtk::detach(app, host).unwrap();
        let is_in = |host, widget: &gtk4::DrawingArea| {
            let control: gtk4::Widget = form.ui.widget(host);
            let is_only = control.first_child() == control.last_child();
            is_only && control.first_child().as_ref() == Some(widget.upcast_ref())
        };
        let is_empty = |host| form.ui.widget::<gtk4::Widget>(host).first_child().is_none();
        let (first, second) = (area(30, 40), area(50, 60));
        attach(form.host, &first);
        form.ui.settle();
        assert!(is_in(form.host, &first) && is_empty(other));

        // To another host, and back to the same.
        assert_eq!(detach(form.host).as_ref(), Some(first.upcast_ref()));
        assert_eq!(form.type_name(), None);
        attach(other, &first);
        assert_eq!(
            app.content_type(other).unwrap().as_deref(),
            Some("GtkDrawingArea")
        );
        // There it is the content, wherever GTK has it.
        assert_eq!(
            nativane_gtk::attach(app, form.host, &first),
            Err(UsageError::InvalidContent("it has a parent already"))
        );
        assert!(is_in(form.host, &first));
        form.ui.settle();
        assert!(is_in(other, &first) && is_empty(form.host));
        assert!(first.is_mapped());
        detach(other);
        attach(other, &first);
        form.ui.settle();
        assert!(is_in(other, &first));

        // Two change places.
        attach(form.host, &second);
        form.ui.settle();
        detach(form.host);
        detach(other);
        attach(form.host, &first);
        attach(other, &second);
        form.ui.settle();
        assert!(is_in(form.host, &first) && is_in(other, &second));
        assert_eq!(form.size(), [30.0, 40.0]);

        // The last word counts, also if it is that of a replacement.
        detach(form.host);
        attach(other, &first);
        detach(other);
        attach(form.host, &first);
        form.ui.settle();
        assert!(is_in(form.host, &first) && is_empty(other));
        assert_eq!(second.parent(), None);

        // Into an application of its own right, and out of one that has ended.
        let (last, gtk) = nativane_gtk::application().unwrap();
        let node = last.create(WidgetKind::NativeHost).unwrap();
        detach(form.host);
        nativane_gtk::attach(&last, node, &first).unwrap();
        wait_until("the turn", || {
            gtk.widget(node)
                .is_some_and(|it| it.first_child().is_some())
        });
        assert!(is_empty(form.host));
        drop(last);
        attach(other, &first);
        form.ui.settle();
        assert!(is_in(other, &first));

        // The node that it is to go to is destroyed first.
        detach(other);
        attach(form.host, &first);
        app.destroy(form.host).unwrap();
        form.ui.settle();
        assert_eq!(first.parent(), None);
        assert!(is_empty(other));

        // The one that it is in is destroyed, and no turn has told of it yet.
        let last = form.ui.add(form.column, WidgetKind::NativeHost, &[]);
        attach(last, &first);
        form.ui.settle();
        app.destroy(last).unwrap();
        attach(other, &first);
        form.ui.settle();
        assert!(is_in(other, &first));
        assert!(first.is_mapped());
    });
}

/// An application that cannot wait takes the widget itself.
#[test]
fn the_application_may_take_a_widget_that_is_still_going() {
    gtk_test(|| {
        let form = form();
        let own = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        let widget = area(10, 10);
        for is_moving in [false, true] {
            form.attach(&widget);
            form.ui.settle();
            form.detach();
            let other = form.ui.add(form.column, WidgetKind::NativeHost, &[]);
            if is_moving {
                nativane_gtk::attach(&form.ui.app, other, &widget).unwrap();
            }
            widget.unparent();
            own.append(&widget);
            assert_eq!(form.ui.app.content_type(other), Ok(None));
            form.ui.settle();
            assert_eq!(widget.parent().as_ref(), Some(own.upcast_ref()));
            assert_eq!(form.ui.app.content_type(other), Ok(None));
            own.remove(&widget);
        }
        // One that was never in a host.
        form.attach(&widget);
        own.append(&widget);
        assert_eq!(form.type_name(), None);
        form.ui.settle();
        assert_eq!(widget.parent().as_ref(), Some(own.upcast_ref()));
        assert_eq!(form.size(), [0.0, 0.0]);
    });
}

/// Also in a handler, and before the loop has run at all.
#[test]
fn a_widget_that_is_detached_is_free_with_the_next_iteration() {
    gtk_test(|| {
        let (app, _gtk) = nativane_gtk::application().unwrap();
        let host = app.create(WidgetKind::NativeHost).unwrap();
        let widget = area(10, 10);
        nativane_gtk::attach(&app, host, &widget).unwrap();
        assert_eq!(widget.parent(), None);
        nativane_gtk::detach(&app, host).unwrap();
        wait_until("the turn", || !app.is_turn_requested());
        assert_eq!(widget.parent(), None);
        drop(app);

        let form = form();
        form.attach(&widget);
        form.ui.settle();
        let (app, host, seen) = (form.ui.app.downgrade(), form.host, widget.clone());
        let handler = move |_: &nativane_core::Event| {
            let app = app.upgrade().unwrap();
            nativane_gtk::detach(&app, host).unwrap();
            assert_eq!(app.content_type(host), Ok(None));
            assert!(seen.parent().is_some());
        };
        form.ui
            .app
            .set_handler(form.before, EventKind::Click, handler)
            .unwrap();
        form.ui.widget::<gtk4::Button>(form.before).emit_clicked();
        wait_until("the release", || widget.parent().is_none());
    });
}

/// The reason for the rule: what the application calls in a handler can emit a
/// signal in which GTK does not bear that the widget goes.
#[test]
fn a_handler_may_cause_the_signal_that_detaches() {
    gtk_test(|| {
        for moment in [Moment::Unmap, Moment::FocusLeaves] {
            let form = form();
            let widget = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            let entry = gtk4::Entry::new();
            widget.append(&entry);
            form.attach(&widget);
            form.ui.settle();
            let (app, host) = (form.ui.app.downgrade(), form.host);
            let is_armed = Rc::new(Cell::new(false));
            let detaches = Rc::clone(&is_armed);
            moment.connect(widget.upcast_ref(), move || {
                if detaches.replace(false) {
                    nativane_gtk::detach(&app.upgrade().unwrap(), host).unwrap();
                }
            });
            entry.grab_focus();
            let (outer, before) = (widget.clone(), form.ui.widget::<gtk4::Widget>(form.before));
            let arms = Rc::clone(&is_armed);
            let handler = move |_: &nativane_core::Event| {
                arms.set(true);
                match moment {
                    Moment::Unmap => outer.unparent(),
                    _ => assert!(before.grab_focus()),
                }
                assert!(!arms.get(), "{moment:?} was not emitted");
            };
            form.ui
                .app
                .set_handler(form.after, EventKind::Click, handler)
                .unwrap();
            form.ui.widget::<gtk4::Button>(form.after).emit_clicked();
            wait_until("the release", || widget.parent().is_none());
            assert_eq!(form.type_name(), None);
            form.ui.settle();
        }
    });
}

/// GTK is still busy with the widget when the application takes it out itself
/// and puts it in again.
#[test]
fn a_widget_that_is_still_going_can_come_again() {
    gtk_test(|| {
        let form = form();
        let area = area(30, 40);
        form.attach(&area);
        form.ui.settle();
        let (app, host) = (form.ui.app.downgrade(), form.host);
        let is_first = Cell::new(true);
        area.connect_unmap(move |area| {
            if is_first.replace(false) {
                let app = app.upgrade().unwrap();
                nativane_gtk::detach(&app, host).unwrap();
                area.unparent();
                nativane_gtk::attach(&app, host, area).unwrap();
            }
        });
        form.ui.set(form.host, PropertyId::Visible, false);
        form.ui.settle();
        form.ui.set(form.host, PropertyId::Visible, true);
        assert_eq!(form.size(), [30.0, 40.0]);
        assert!(area.is_mapped());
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

/// A signal of a widget, or of a controller of it, that GTK emits while the
/// widget comes or goes.
#[derive(Clone, Copy, Debug)]
enum Moment {
    Realize,
    Map,
    Unmap,
    Unrealize,
    Parent,
    Root,
    State,
    FocusEnters,
    FocusLeaves,
}

impl Moment {
    const ALL: [Moment; 9] = [
        Moment::Realize,
        Moment::Map,
        Moment::Unmap,
        Moment::Unrealize,
        Moment::Parent,
        Moment::Root,
        Moment::State,
        Moment::FocusEnters,
        Moment::FocusLeaves,
    ];

    fn connect(self, widget: &gtk4::Widget, run: impl Fn() + 'static) {
        let focus = gtk4::EventControllerFocus::new();
        match self {
            Moment::Realize => drop(widget.connect_realize(move |_| run())),
            Moment::Map => drop(widget.connect_map(move |_| run())),
            Moment::Unmap => drop(widget.connect_unmap(move |_| run())),
            Moment::Unrealize => drop(widget.connect_unrealize(move |_| run())),
            Moment::Parent => drop(widget.connect_parent_notify(move |_| run())),
            Moment::Root => drop(widget.connect_root_notify(move |_| run())),
            Moment::State => drop(widget.connect_state_flags_changed(move |_, _| run())),
            Moment::FocusEnters => drop(focus.connect_enter(move |_| run())),
            Moment::FocusLeaves => drop(focus.connect_leave(move |_| run())),
        }
        widget.add_controller(focus);
    }
}

/// What makes a widget come or go, or the focus in it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Cause {
    Attach,
    AttachBeforeTheTurn,
    Replace,
    Detach,
    Hide,
    Show,
    HideWidget,
    ShowWidget,
    Unparent,
    Disable,
    FocusInside,
    FocusOutside,
    Move,
    DetachNode,
    Destroy,
    DestroyAbove,
}

impl Cause {
    const ALL: [Cause; 16] = [
        Cause::Attach,
        Cause::AttachBeforeTheTurn,
        Cause::Replace,
        Cause::Detach,
        Cause::Hide,
        Cause::Show,
        Cause::HideWidget,
        Cause::ShowWidget,
        Cause::Unparent,
        Cause::Disable,
        Cause::FocusInside,
        Cause::FocusOutside,
        Cause::Move,
        Cause::DetachNode,
        Cause::Destroy,
        Cause::DestroyAbove,
    ];
}

/// What the code of the application does in the signal.
#[derive(Clone, Copy, Debug)]
enum Reaction {
    Attach,
    /// Attaches the widget that is going once more.
    AttachAgain,
    Detach,
    Destroy,
}

/// GTK emits signals in the middle of taking a widget in or out, when it does
/// not bear that the widget goes. The application may change the host in every
/// one of them, whether it is the widget's own or that of one inside it.
#[test]
fn a_widget_may_change_its_host_while_it_comes_or_goes() {
    gtk_test(|| {
        let form = form();
        form.ui.settle();
        let mut emitted = Vec::new();
        for cause in Cause::ALL {
            for moment in Moment::ALL {
                for reaction in [
                    Reaction::Attach,
                    Reaction::AttachAgain,
                    Reaction::Detach,
                    Reaction::Destroy,
                ] {
                    // Only these let the widget go and leave the node.
                    let is_going = matches!(cause, Cause::Replace | Cause::Detach);
                    if matches!(reaction, Reaction::AttachAgain) && !is_going {
                        continue;
                    }
                    for is_inside in [false, true] {
                        // With `--nocapture`, says where GTK ended the process.
                        println!("{cause:?} {moment:?} {reaction:?}, inside: {is_inside}");
                        if change_in_signal(&form, cause, moment, reaction, is_inside) {
                            emitted.push(format!("{cause:?} {moment:?}"));
                        }
                        assert_eq!(take_warnings(), Vec::<String>::new());
                    }
                }
            }
        }
        // The ones that are the most dangerous have been there.
        for signal in [
            "Attach Realize",
            "Attach Map",
            "Attach Parent",
            "Attach Root",
            "AttachBeforeTheTurn Realize",
            "Replace Unmap",
            "Replace Unrealize",
            "Replace FocusLeaves",
            "Detach Unmap",
            "Detach Root",
            "Show Realize",
            "ShowWidget Realize",
            "Unparent Unmap",
            "Unparent Unrealize",
            "FocusInside FocusEnters",
            "FocusOutside FocusLeaves",
            "Move Root",
        ] {
            assert!(emitted.iter().any(|seen| seen == signal), "{signal}");
        }
    });
}

/// Returns whether the signal was emitted.
#[track_caller]
fn change_in_signal(
    form: &Form,
    cause: Cause,
    moment: Moment,
    reaction: Reaction,
    is_inside: bool,
) -> bool {
    let (ui, app) = (&form.ui, &form.ui.app);
    let turn = || idle(app);
    let before: gtk4::Widget = ui.widget(form.before);
    before.grab_focus();
    let above = ui.add(form.column, WidgetKind::Column, &[]);
    let host = ui.add(above, WidgetKind::NativeHost, &[]);
    ui.set(host, PropertyId::Visible, cause != Cause::Show);
    if cause != Cause::AttachBeforeTheTurn {
        turn();
    }

    let widget = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    let entry = gtk4::Entry::new();
    widget.append(&entry);
    widget.set_visible(cause != Cause::ShowWidget);
    // Whether the application waits for the signal, and what came of it.
    let is_armed = Rc::new(Cell::new(false));
    let outcome = Rc::new(RefCell::new(None));
    let react = {
        let (app, is_armed, outcome) = (app.downgrade(), Rc::clone(&is_armed), Rc::clone(&outcome));
        let again = widget.downgrade();
        move || {
            if !is_armed.replace(false) {
                return;
            }
            let app = app.upgrade().unwrap();
            let result = match reaction {
                Reaction::Attach => {
                    let other = gtk4::Label::new(None);
                    nativane_gtk::attach(&app, host, &other).map(|()| Some(other.upcast()))
                }
                Reaction::AttachAgain => {
                    // It is gone if the signal comes with its end.
                    let Some(again) = again.upgrade() else {
                        return;
                    };
                    nativane_gtk::attach(&app, host, &again).map(|()| Some(again.upcast()))
                }
                Reaction::Detach => nativane_gtk::detach(&app, host),
                Reaction::Destroy => app.destroy(host).map(|()| None),
            };
            *outcome.borrow_mut() = Some(result);
        }
    };
    let source: &gtk4::Widget = if is_inside {
        entry.upcast_ref()
    } else {
        widget.upcast_ref()
    };
    moment.connect(source, react);

    let next = area(3, 3);
    let attach = |widget: &gtk4::Widget| nativane_gtk::attach(app, host, widget);
    if !matches!(cause, Cause::Attach | Cause::AttachBeforeTheTurn) {
        attach(widget.upcast_ref()).unwrap();
        turn();
        if cause != Cause::FocusInside {
            entry.grab_focus();
        }
    }
    is_armed.set(true);
    match cause {
        Cause::Attach | Cause::AttachBeforeTheTurn => attach(widget.upcast_ref()).unwrap(),
        // An error if the node is destroyed meanwhile.
        Cause::Replace => drop(attach(next.upcast_ref())),
        Cause::Detach => {
            let detached = nativane_gtk::detach(app, host).unwrap();
            assert_eq!(detached.as_ref(), Some(widget.upcast_ref()));
        }
        Cause::Hide => ui.set(host, PropertyId::Visible, false),
        Cause::Show => ui.set(host, PropertyId::Visible, true),
        Cause::HideWidget => widget.set_visible(false),
        Cause::ShowWidget => widget.set_visible(true),
        Cause::Unparent => widget.unparent(),
        Cause::Disable => ui.set(above, PropertyId::Enabled, false),
        Cause::FocusInside => drop(entry.grab_focus()),
        Cause::FocusOutside => app.perform(form.before, &Action::Focus).unwrap(),
        Cause::Move => app.insert(form.column, host, 0).unwrap(),
        Cause::DetachNode => app.detach(host).unwrap(),
        Cause::Destroy => app.destroy(host).unwrap(),
        Cause::DestroyAbove => app.destroy(above).unwrap(),
    }
    turn();

    let outcome = outcome.take();
    let is_emitted = outcome.is_some();
    if let Some(result) = outcome {
        if !matches!(reaction, Reaction::AttachAgain) {
            assert_eq!(widget.parent(), None);
        }
        let is_going = matches!(cause, Cause::Replace | Cause::Detach);
        let is_gone = matches!(cause, Cause::Destroy | Cause::DestroyAbove);
        let content = match (reaction, result) {
            (_, Err(error)) => {
                assert!(is_gone, "{error}");
                assert_eq!(error, UsageError::StaleNode(host));
                None
            }
            (Reaction::Attach | Reaction::AttachAgain, Ok(attached)) => attached,
            (Reaction::Detach, Ok(detached)) => {
                // Nothing is left once `unparent` has done its work.
                if cause != Cause::Unparent || detached.is_some() {
                    let own = (!is_going).then(|| widget.clone().upcast());
                    // The next one is the content before the last one goes.
                    let next = (cause == Cause::Replace).then(|| next.clone().upcast());
                    assert_eq!(detached, own.or(next));
                }
                None
            }
            (Reaction::Destroy, Ok(_)) => {
                assert!(app.kind(host).is_err());
                None
            }
        };
        let control = ui.gtk.widget(host);
        assert_eq!(control.is_some(), app.kind(host).is_ok());
        let children = control.and_then(|control| control.first_child());
        assert_eq!(children, content);
        assert_eq!(content.and_then(|content| content.next_sibling()), None);
    }
    for node in [host, above] {
        if app.kind(node).is_ok() {
            app.destroy(node).unwrap();
        }
    }
    turn();
    let weak = [
        widget.upcast_ref::<gtk4::Widget>().downgrade(),
        next.upcast_ref::<gtk4::Widget>().downgrade(),
    ];
    drop((widget, entry, next));
    // GTK holds a widget that is hidden with the focus until it has drawn.
    wait_until("the release", || {
        weak.iter().all(|weak| weak.upgrade().is_none())
    });
    is_emitted
}

/// Where GTK calls the application, and what makes it do so. The pointer and the
/// keys are real ones.
#[derive(Clone, Copy, Debug)]
enum Call {
    In(Moment),
    PointerEnters,
    PointerMoves,
    PointerLeaves,
    Click,
    Key,
    Draw,
    Resize,
    Tick,
    Timeout,
}

impl Call {
    const ALL: [Call; 18] = [
        Call::In(Moment::Realize),
        Call::In(Moment::Map),
        Call::In(Moment::Unmap),
        Call::In(Moment::Unrealize),
        Call::In(Moment::Parent),
        Call::In(Moment::Root),
        Call::In(Moment::State),
        Call::In(Moment::FocusEnters),
        Call::In(Moment::FocusLeaves),
        Call::PointerEnters,
        Call::PointerMoves,
        Call::PointerLeaves,
        Call::Click,
        Call::Key,
        Call::Draw,
        Call::Resize,
        Call::Tick,
        Call::Timeout,
    ];

    fn connect(self, area: &gtk4::DrawingArea, run: impl Fn() + 'static) {
        let motion = gtk4::EventControllerMotion::new();
        let click = gtk4::GestureClick::new();
        let key = gtk4::EventControllerKey::new();
        match self {
            Call::In(moment) => moment.connect(area.upcast_ref(), run),
            Call::PointerEnters => drop(motion.connect_enter(move |_, _, _| run())),
            Call::PointerMoves => drop(motion.connect_motion(move |_, _, _| run())),
            Call::PointerLeaves => drop(motion.connect_leave(move |_| run())),
            Call::Click => drop(click.connect_pressed(move |_, _, _, _| run())),
            Call::Key => drop(key.connect_key_pressed(move |_, _, _, _| {
                run();
                glib::Propagation::Proceed
            })),
            Call::Draw => area.set_draw_func(move |_, _, _, _| run()),
            Call::Resize => drop(area.connect_resize(move |_, _, _| run())),
            Call::Tick => drop(area.add_tick_callback(move |_, _| {
                run();
                glib::ControlFlow::Continue
            })),
            Call::Timeout => drop(glib::timeout_add_local_once(
                std::time::Duration::from_millis(1),
                run,
            )),
        }
        area.add_controller(motion);
        area.add_controller(click);
        area.add_controller(key);
    }
}

/// What the application does when it is called.
#[derive(Clone, Copy, Debug)]
enum Change {
    Detach,
    Replace,
    Move,
    Destroy,
    /// Drops the application.
    End,
}

/// GTK is in the middle of something with the widget when it calls the
/// application, and in many cases does not bear that the widget goes at once.
#[test]
fn a_widget_may_change_its_host_in_any_signal() {
    gtk_test(|| {
        for call in Call::ALL {
            for change in [
                Change::Detach,
                Change::Replace,
                Change::Move,
                Change::Destroy,
                Change::End,
            ] {
                for is_inside in [false, true] {
                    // What is inside the widget keeps its parent.
                    if is_inside && matches!(call, Call::In(Moment::Parent)) {
                        continue;
                    }
                    let case = format!("{call:?}, {change:?}, inside: {is_inside}");
                    // With `--nocapture`, says where GTK ended the process.
                    println!("{case}");
                    change_when_called(&case, call, change, is_inside);
                    assert_eq!(take_warnings(), Vec::<String>::new(), "{case}");
                }
            }
        }
    });
}

#[track_caller]
fn change_when_called(case: &str, call: Call, change: Change, is_inside: bool) {
    let (app, gtk) = nativane_gtk::application().unwrap();
    let add = |parent, kind| {
        let node = app.create(kind).unwrap();
        app.append(parent, node).unwrap();
        node
    };
    let window = app.create(WidgetKind::Window).unwrap();
    app.set(window, PropertyId::Title, case).unwrap();
    let column = add(window, WidgetKind::Column);
    let before = add(column, WidgetKind::Button);
    app.set(before, PropertyId::Text, "Before").unwrap();
    let host = add(column, WidgetKind::NativeHost);
    let other = add(column, WidgetKind::NativeHost);

    let area = area(40, 40);
    area.set_focusable(true);
    let widget: gtk4::Widget = if is_inside {
        let outer = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        outer.append(&area);
        outer.upcast()
    } else {
        area.clone().upcast()
    };
    let comes = matches!(call, Call::In(Moment::Realize | Moment::Map));
    widget.set_visible(!comes);
    nativane_gtk::attach(&app, host, &widget).unwrap();
    idle(&app);
    let control = |node| gtk.widget(node).unwrap();
    let (host_control, other_control, before) = (control(host), control(other), control(before));
    let gtk_window: gtk4::Window = control(window).downcast().unwrap();
    let user = User::at(&gtk_window);
    wait_until("the place", || comes || area.width() > 0);
    let is_called = Rc::new(Cell::new(false));

    // The one reference to the application.
    let app = Rc::new(RefCell::new(Some(app)));
    let is_armed = Rc::new(Cell::new(false));
    let next = self::area(5, 5);
    let run = {
        let (app, is_armed, is_called) =
            (Rc::clone(&app), Rc::clone(&is_armed), Rc::clone(&is_called));
        let (weak, next) = (widget.downgrade(), next.downgrade());
        move || {
            if !is_armed.replace(false) {
                return;
            }
            is_called.set(true);
            let current = app.borrow().clone().unwrap();
            let (widget, next) = (weak.upgrade().unwrap(), next.upgrade().unwrap());
            let detach = || nativane_gtk::detach(&current, host).unwrap();
            match change {
                Change::Detach => drop(detach()),
                Change::Replace => nativane_gtk::attach(&current, host, &next).unwrap(),
                Change::Move => {
                    detach();
                    nativane_gtk::attach(&current, other, &widget).unwrap();
                }
                Change::Destroy => current.destroy(host).unwrap(),
                Change::End => {
                    let last = app.borrow_mut().take();
                    drop((last, current));
                    return;
                }
            }
            // The content is what was said last, wherever GTK is.
            let types = [host, other].map(|node| current.content_type(node).ok().flatten());
            let name = |widget: &gtk4::Widget| Some(widget.type_().name().to_owned());
            let expected = match change {
                Change::Replace => [name(next.upcast_ref()), None],
                Change::Move => [None, name(&widget)],
                _ => [None, None],
            };
            assert_eq!(types, expected);
        }
    };
    if !matches!(call, Call::Timeout) {
        call.connect(&area, run.clone());
    }

    // Everything is said to GTK alone, so that nobody else has the application.
    match call {
        Call::In(Moment::FocusLeaves) | Call::Key => {
            area.grab_focus();
        }
        Call::PointerMoves | Call::PointerLeaves | Call::Click => {
            let is_in = gtk4::EventControllerMotion::new();
            area.add_controller(is_in.clone());
            user.point(&gtk_window, &area);
            wait_until("the pointer", || is_in.contains_pointer());
            area.remove_controller(&is_in);
        }
        _ => {}
    }
    is_armed.set(true);
    match call {
        Call::In(Moment::Realize | Moment::Map) => widget.set_visible(true),
        Call::In(Moment::Unmap) => widget.set_visible(false),
        Call::In(Moment::Unrealize | Moment::Parent | Moment::Root) => widget.unparent(),
        Call::In(Moment::State) => widget.set_sensitive(false),
        Call::In(Moment::FocusEnters) => drop(area.grab_focus()),
        Call::In(Moment::FocusLeaves) => drop(before.grab_focus()),
        Call::PointerEnters => user.point(&gtk_window, &area),
        Call::PointerMoves | Call::Click => user.click(&gtk_window, &widget),
        Call::PointerLeaves => user.point(&gtk_window, &before),
        Call::Key => user.press(RETURN),
        Call::Draw => area.queue_draw(),
        Call::Resize => area.set_content_height(60),
        Call::Tick => {}
        Call::Timeout => call.connect(&area, run),
    }
    wait_until("the call", || is_called.get());
    let left = app.borrow().clone();
    match &left {
        Some(app) => idle(app),
        None => wait_until("the end", || !gtk_window.is_mapped()),
    }

    let children = |control: &gtk4::Widget| -> Vec<gtk4::Widget> {
        std::iter::successors(control.first_child(), WidgetExt::next_sibling).collect()
    };
    let expected = match change {
        Change::Replace => [vec![next.clone().upcast()], vec![]],
        Change::Move => [vec![], vec![widget.clone()]],
        _ => [vec![], vec![]],
    };
    assert_eq!([&host_control, &other_control].map(children), expected);
    let is_moved = matches!(change, Change::Move);
    assert_eq!(widget.parent(), is_moved.then_some(other_control));

    // Nobody else holds a widget, but for GTK until it has drawn.
    let weak = [
        widget.downgrade(),
        next.upcast_ref::<gtk4::Widget>().downgrade(),
    ];
    let is_held = || weak.each_ref().map(|weak| weak.upgrade().is_some());
    drop((widget, area, next, expected));
    let is_replaced = matches!(change, Change::Replace);
    wait_until("the release", || is_held() == [is_moved, is_replaced]);
    drop((left, app.take()));
    wait_until("the end", || {
        is_held() == [false; 2] && !gtk_window.is_mapped()
    });
}

/// Runs the turns that were asked for, and what else is waiting.
#[track_caller]
fn idle(app: &nativane_core::Application) {
    wait_until("the turn", || !app.is_turn_requested());
    let is_idle = Rc::new(Cell::new(false));
    let idle = Rc::clone(&is_idle);
    glib::idle_add_local_once(move || idle.set(true));
    wait_until("an idle loop", || is_idle.get());
}

fn entry_in_box() -> (gtk4::Box, gtk4::Entry) {
    let around = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    around.append(&gtk4::Label::new(Some("Name")));
    let entry = gtk4::Entry::new();
    around.append(&entry);
    (around, entry)
}

/// The window's focus is on this widget or inside it.
#[track_caller]
fn assert_focus_in(form: &Form, widget: &impl IsA<gtk4::Widget>) {
    let window = form.ui.gtk_window(form.window);
    let focus = gtk4::prelude::GtkWindowExt::focus(&window);
    let widget = widget.upcast_ref::<gtk4::Widget>();
    assert!(
        focus
            .as_ref()
            .is_some_and(|focus| focus == widget || focus.is_ancestor(widget)),
        "the focus is on {focus:?}"
    );
}

#[test]
fn a_host_gives_the_focus_to_its_widget_or_into_it() {
    gtk_test(|| {
        let form = form();
        let ui = &form.ui;
        let (around, entry) = entry_in_box();
        form.attach(&around);
        ui.settle();
        ui.app.focus(form.host).unwrap();
        ui.settle();
        assert_focus_in(&form, &entry);
        assert!(form.is_focused(form.host));

        // It stays where it is.
        let second = gtk4::Entry::new();
        around.append(&second);
        ui.settle();
        second.grab_focus();
        ui.app.perform(form.host, &Action::Focus).unwrap();
        assert_focus_in(&form, &second);

        let area = area(10, 10);
        area.set_focusable(true);
        form.attach(&area);
        ui.settle();
        ui.app.perform(form.host, &Action::Focus).unwrap();
        assert_focus_in(&form, &area);
    });
}

#[test]
fn a_host_without_anything_to_focus_refuses_it() {
    gtk_test(|| {
        let form = form();
        let ui = &form.ui;
        ui.settle();
        ui.app.focus(form.before).unwrap();
        ui.settle();
        let refused = |reason: &str| {
            let result = ui.app.perform(form.host, &Action::Focus);
            assert_eq!(result, Err(ActionError::Failed(reason.into())));
            // For the application it is no error.
            ui.app.focus(form.host).unwrap();
            ui.settle();
            assert!(form.is_focused(form.before));
        };
        refused("the NativeHost is empty");
        let nothing = "nothing in the NativeHost takes the focus";
        let label = gtk4::Label::new(Some("text"));
        form.attach(&label);
        ui.settle();
        refused(nothing);
        // What is hidden or insensitive takes none, itself or in the widget.
        for widget_itself in [true, false] {
            for hides in [true, false] {
                let (around, entry) = entry_in_box();
                let off: gtk4::Widget = if widget_itself {
                    around.clone().upcast()
                } else {
                    entry.clone().upcast()
                };
                if hides {
                    off.set_visible(false);
                } else {
                    off.set_sensitive(false);
                }
                form.attach(&around);
                ui.settle();
                refused(nothing);
            }
        }
    });
}

#[test]
fn the_focus_waits_for_a_widget_that_is_not_in_yet() {
    gtk_test(|| {
        // Asked for while the interface is built, before anything is shown.
        let form = form();
        let (around, entry) = entry_in_box();
        form.attach(&around);
        form.ui.app.focus(form.host).unwrap();
        form.ui.settle();
        assert_focus_in(&form, &entry);

        // In one turn, with the window shown. The widget that had the focus
        // may go with it, or none was there.
        for replaces in [true, false] {
            if !replaces {
                drop(form.detach());
                form.ui.settle();
            }
            let (around, entry) = entry_in_box();
            form.attach(&around);
            form.ui.app.focus(form.host).unwrap();
            form.ui.app.run_turn().unwrap();
            assert!(around.parent().is_none(), "GTK has the widget already");
            form.ui.settle();
            assert_focus_in(&form, &entry);
        }
    });
}

#[test]
fn a_later_focus_wins_over_one_that_waits_for_the_widget() {
    gtk_test(|| {
        let form = form();
        let ui = &form.ui;
        ui.settle();
        // By the application, and by the user.
        for by_user in [false, true] {
            drop(form.detach());
            ui.settle();
            ui.app.focus(form.before).unwrap();
            ui.settle();
            let (around, _entry) = entry_in_box();
            form.attach(&around);
            ui.app.focus(form.host).unwrap();
            ui.app.run_turn().unwrap();
            if by_user {
                assert!(ui.widget::<gtk4::Widget>(form.after).grab_focus());
            } else {
                ui.app.focus(form.after).unwrap();
                ui.app.run_turn().unwrap();
            }
            ui.settle();
            assert!(form.is_focused(form.after), "by the user: {by_user}");
        }
    });
}
