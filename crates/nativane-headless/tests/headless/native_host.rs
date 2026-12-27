//! A NativeHost and the stand-in for a platform widget in it.

use nativane_core::{Action, ActionError, NodeId, PropertyId, Size, UsageError, WidgetKind};
use nativane_headless::StandIn;

use crate::support::{Ui, length, text};

fn map(min_width: f64, width: f64, height: f64) -> StandIn {
    StandIn {
        type_name: "Map".into(),
        min_width,
        natural: Size { width, height },
        takes_focus: false,
    }
}

/// A 200 x 100 window with a row and an empty host in it.
fn host() -> (Ui, NodeId, NodeId) {
    let ui = Ui::new();
    let window = ui.window(200., 100.);
    let row = ui.add(window, WidgetKind::Row, &[]);
    let host = ui.add(row, WidgetKind::NativeHost, &[]);
    (ui, row, host)
}

#[test]
fn the_content_decides_the_natural_size() {
    let (ui, row, host) = host();
    ui.run();
    assert_eq!(ui.size(host), [0., 0.]);
    assert_eq!(ui.app.content_type(host), Ok(None));

    ui.headless.attach(host, map(30., 80., 50.)).unwrap();
    ui.run();
    assert_eq!(ui.size(host), [80., 50.]);
    assert_eq!(ui.app.content_type(host), Ok(Some("Map".into())));
    // It is as adaptable as a text: down to its minimum.
    let label = ui.add(row, WidgetKind::Label, &[text(&"a".repeat(19))]);
    ui.run();
    assert_eq!(ui.size(host), [48., 50.]);
    ui.set(label, PropertyId::Text, "a".repeat(24));
    ui.run();
    assert_eq!(ui.size(host), [30., 50.]);
    ui.app.destroy(label).unwrap();

    // Another one takes its place, and then nothing does.
    ui.headless.attach(host, map(0., 10., 20.)).unwrap();
    ui.run();
    assert_eq!(ui.size(host), [10., 20.]);
    let old = ui.headless.detach(host).unwrap();
    assert_eq!(old, Some(map(0., 10., 20.)));
    ui.run();
    assert_eq!(ui.size(host), [0., 0.]);
}

#[test]
fn the_properties_of_the_host_win() {
    let (ui, _, host) = host();
    ui.headless.attach(host, map(30., 80., 50.)).unwrap();
    for (property, pixels) in [(PropertyId::Width, 120.), (PropertyId::Height, 10.)] {
        let (property, value) = length(property, pixels);
        ui.set(host, property, value);
    }
    ui.run();
    assert_eq!(ui.size(host), [120., 10.]);
}

/// Only the leaf that changed is measured again.
#[test]
fn a_change_of_the_content_is_measured_alone() {
    let (ui, row, host) = host();
    ui.headless.attach(host, map(30., 80., 50.)).unwrap();
    ui.add(row, WidgetKind::Label, &[text("a b c")]);
    ui.run();
    ui.tap.measured.take();
    ui.headless.attach(host, map(30., 60., 50.)).unwrap();
    ui.run();
    let measured = ui.tap.measured.take();
    assert!(!measured.is_empty());
    assert!(measured.iter().all(|node| *node == host), "{measured:?}");
    assert_eq!(ui.size(host), [60., 50.]);
}

#[test]
fn the_content_stays_until_the_node_is_destroyed() {
    let (ui, row, host) = host();
    ui.headless.attach(host, map(30., 80., 50.)).unwrap();
    ui.app.detach(host).unwrap();
    ui.run();
    assert_eq!(ui.app.content_type(host), Ok(Some("Map".into())));
    ui.app.append(row, host).unwrap();
    ui.set(host, PropertyId::Visible, false);
    ui.run();
    assert_eq!(ui.app.content_type(host), Ok(Some("Map".into())));
    ui.app.destroy(host).unwrap();
    ui.run();
    assert_eq!(ui.app.content_type(host), Err(UsageError::StaleNode(host)));
}

#[test]
fn only_a_native_host_of_the_application_takes_content() {
    let (ui, row, host) = host();
    let error = ui.headless.attach(row, map(0., 1., 1.)).unwrap_err();
    assert_eq!(error, UsageError::NotAHost(WidgetKind::Row));
    assert_eq!(error.to_string(), "a Row cannot host a platform widget");
    ui.app.destroy(host).unwrap();
    let error = ui.headless.attach(host, map(0., 1., 1.));
    assert_eq!(error, Err(UsageError::StaleNode(host)));
    assert_eq!(ui.headless.detach(host), Err(UsageError::StaleNode(host)));
}

#[test]
fn a_host_takes_the_focus_if_its_content_does() {
    let (ui, _, host) = host();
    ui.run();
    let focused = || ui.app.observe(host).unwrap().unwrap().focused;
    let empty = ActionError::Failed("the NativeHost is empty".into());
    assert_eq!(ui.app.perform(host, &Action::Focus), Err(empty));
    ui.headless.attach(host, map(0., 10., 10.)).unwrap();
    ui.run();
    let nothing = ActionError::Failed("nothing in the NativeHost takes the focus".into());
    assert_eq!(ui.app.perform(host, &Action::Focus), Err(nothing));
    // For the application it is no error.
    ui.app.focus(host).unwrap();
    ui.run();
    assert!(!focused());

    let field = StandIn {
        takes_focus: true,
        ..map(0., 10., 10.)
    };
    for goes in [true, false] {
        ui.headless.attach(host, field.clone()).unwrap();
        ui.app.focus(host).unwrap();
        ui.run();
        assert!(focused());
        // A content that goes with the focus leaves it to nobody.
        if goes {
            ui.headless.detach(host).unwrap();
        } else {
            ui.headless.attach(host, map(0., 10., 10.)).unwrap();
        }
        assert!(!focused());
    }
}
