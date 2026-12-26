//! Nodes that move and go, several windows, the loop of `run`, and requests
//! for turns from other threads.

use std::cell::Cell;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{gio, glib};
use nativane_core::{Action, Capability, EventKind, PropertyId, WidgetKind};
use nativane_gtk::RunError;

use crate::support::{Ui, gtk_test, take_warnings, text, wait_until};

#[test]
fn a_warning_of_gtk_is_noticed() {
    gtk_test(|| {
        glib::g_warning!("nativane-test", "on purpose");
        assert_eq!(take_warnings(), ["on purpose"]);
    });
}

#[test]
fn the_backend_says_what_it_can() {
    gtk_test(|| {
        let ui = Ui::new();
        let info = ui.app.backend_info();
        assert_eq!(info.name, "gtk4");
        assert_eq!(
            info.capabilities,
            [
                Capability::MultipleWindows,
                Capability::Screenshot,
                Capability::NativeHost
            ]
        );
    });
}

#[test]
fn a_moved_node_keeps_its_control() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(400.0, 300.0);
        let other = ui.window(300.0, 200.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let target = ui.add(other, WidgetKind::Column, &[]);
        let group = ui.add(column, WidgetKind::Row, &[]);
        let input = ui.add(
            group,
            WidgetKind::TextInput,
            &[(PropertyId::Value, text("kept"))],
        );
        ui.settle();
        let entry: gtk4::Entry = ui.widget(input);
        entry.grab_focus();
        entry.set_position(2);

        ui.app.detach(group).unwrap();
        ui.settle();
        assert_eq!(ui.app.observe(input).unwrap(), None);
        ui.app.append(target, group).unwrap();
        ui.settle();
        assert_eq!(ui.widget::<gtk4::Entry>(input), entry);
        assert_eq!(entry.text(), "kept");
        ui.assert_placed(other, &[group, input]);
        let root = entry.root().and_downcast::<gtk4::Window>();
        assert_eq!(root, Some(ui.gtk_window(other)));
    });
}

#[test]
fn destroying_windows_with_handlers_and_focus_is_quiet() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(400.0, 300.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let input = ui.add(
            column,
            WidgetKind::TextInput,
            &[(PropertyId::Value, text("x"))],
        );
        let button = ui.add(column, WidgetKind::Button, &[]);
        ui.listen(input, EventKind::Change);
        ui.listen(window, EventKind::Closed);
        let app = ui.app.downgrade();
        ui.app
            .set_handler(button, EventKind::Click, move |event| {
                app.upgrade().unwrap().destroy(event.node).unwrap();
            })
            .unwrap();
        ui.settle();
        ui.app.perform(input, &Action::Focus).unwrap();
        ui.app.perform(button, &Action::Click).unwrap();
        ui.settle();
        assert_eq!(ui.gtk.widget(button), None);

        let gtk = ui.gtk_window(window);
        ui.app.close(window).unwrap();
        wait_until("the end", || ui.app.is_finished());
        assert_eq!(ui.gtk.widget(window), None);
        assert!(!gtk.is_visible());
        assert_eq!(ui.take_events(), [(window, EventKind::Closed, None)]);
    });
}

#[test]
fn dropping_the_application_destroys_its_windows() {
    gtk_test(|| {
        let (app, handle) = nativane_gtk::application().unwrap();
        let window = app.create(WidgetKind::Window).unwrap();
        wait_until("the window", || {
            handle.widget(window).is_some_and(|w| w.is_mapped())
        });
        let gtk = handle.widget(window).unwrap();
        let clone = app.clone();
        drop(app);
        assert!(gtk.is_mapped(), "a clone of the application is left");
        drop(clone);
        wait_until("the end of the window", || !gtk.is_mapped());
        assert_eq!(handle.widget(window), None);
    });
}

#[test]
fn another_thread_can_post() {
    gtk_test(|| {
        let ui = Ui::new();
        let poster = ui.app.poster();
        for _ in 0..3 {
            let poster = poster.clone();
            std::thread::spawn(move || {
                poster.post(|app| {
                    app.create(WidgetKind::Window).unwrap();
                })
            })
            .join()
            .unwrap()
            .unwrap();
        }
        wait_until("the windows", || ui.app.roots().len() == 3);
    });
}

#[test]
fn run_returns_when_the_last_window_closes() {
    gtk_test(|| {
        let clicks = Rc::new(Cell::new(0));
        let count = Rc::clone(&clicks);
        let result = nativane_gtk::run("dev.nativane.Test", move |app| {
            // For a dialog or an action of its own.
            let platform = gio::Application::default().ok_or("no application")?;
            assert_eq!(platform.application_id().unwrap(), "dev.nativane.Test");
            let window = app.create(WidgetKind::Window)?;
            let button = app.create(WidgetKind::Button)?;
            app.append(window, button)?;
            let weak = app.downgrade();
            app.set_handler(button, EventKind::Click, move |_| {
                count.set(count.get() + 1);
                weak.upgrade().unwrap().close(window).unwrap();
            })?;
            // Once the first turn has shown the window.
            app.poster().post(move |app| {
                let app = app.downgrade();
                glib::idle_add_local_once(move || {
                    let app = app.upgrade().unwrap();
                    app.perform(button, &Action::Click).unwrap();
                });
            })?;
            Ok(())
        });
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(clicks.get(), 1);
    });
}

#[test]
fn run_reports_what_went_wrong() {
    gtk_test(|| {
        let result = nativane_gtk::run("no id", |_| Ok(()));
        assert!(matches!(result, Err(RunError::Id(_))), "{result:?}");
        let result = nativane_gtk::run("dev.nativane.Test", |app| {
            app.create(WidgetKind::Window)?;
            Err("no data".into())
        });
        let message = result.unwrap_err().to_string();
        assert!(message.contains("no data"), "{message}");
    });
}

#[test]
fn run_ends_for_an_application_that_is_finished_at_once() {
    gtk_test(|| {
        let result = nativane_gtk::run("dev.nativane.Test", |app| {
            let window = app.create(WidgetKind::Window)?;
            app.destroy(window)?;
            Ok(())
        });
        assert!(result.is_ok(), "{result:?}");
    });
}

/// No loop runs any more that could release it, also after an error.
#[test]
fn a_hosted_widget_is_free_when_run_returns() {
    gtk_test(|| {
        for fails in [false, true] {
            let area = gtk4::DrawingArea::new();
            // In no window, so it is there until the application ends.
            let spare = gtk4::DrawingArea::new();
            let (hosted, kept) = (area.clone(), spare.clone());
            let was_shown = Rc::new(Cell::new(false));
            let shown = Rc::clone(&was_shown);
            let result = nativane_gtk::run("dev.nativane.Test", move |app| {
                let window = app.create(WidgetKind::Window)?;
                let host = app.create(WidgetKind::NativeHost)?;
                app.append(window, host)?;
                nativane_gtk::attach(app, host, &hosted)?;
                nativane_gtk::attach(app, app.create(WidgetKind::NativeHost)?, &kept)?;
                let weak = app.downgrade();
                hosted.connect_map(move |_| {
                    shown.set(kept.parent().is_some());
                    weak.upgrade().unwrap().close(window).unwrap();
                });
                if fails { Err("no data".into()) } else { Ok(()) }
            });
            assert_eq!(result.is_err(), fails);
            assert_eq!(was_shown.get(), !fails);
            assert_eq!(area.parent(), None);
            assert_eq!(spare.parent(), None);
        }
    });
}
