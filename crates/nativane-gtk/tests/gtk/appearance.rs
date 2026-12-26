//! Accessibility and pictures.

use std::cell::Cell;
use std::ffi::CStr;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{gdk, glib};
use nativane_core::{Action, CaptureError, EventKind, NodeId, PropertyId, WidgetKind};

use crate::support::{Ui, gtk_test, px, text, wait_until};

/// Whether GTK's accessibility API has `expected` for a property.
fn has(
    widget: &impl IsA<gtk4::Widget>,
    property: gtk4::AccessibleProperty,
    expected: &CStr,
) -> bool {
    use glib::translate::{IntoGlib, ToGlibPtr};
    let widget: &gtk4::Widget = widget.upcast_ref();
    let accessible: &gtk4::Accessible = widget.upcast_ref();
    // SAFETY: the accessible is alive, a label and a description take one
    // string as their value, and the answer is ours to free.
    #[allow(unsafe_code)]
    unsafe {
        let actual = gtk4::ffi::gtk_test_accessible_check_property(
            accessible.to_glib_none().0,
            property.into_glib(),
            expected.as_ptr(),
        );
        let is_equal = actual.is_null();
        glib::ffi::g_free(actual.cast());
        is_equal
    }
}

#[test]
fn labels_and_descriptions_reach_the_accessibility_api() {
    use gtk4::AccessibleProperty::{Description, Label};
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(400.0, 300.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let names = [
            (PropertyId::AccessibleLabel, text("Name")),
            (PropertyId::AccessibleDescription, text("What it is for")),
        ];
        let mut nodes: Vec<NodeId> = [
            WidgetKind::Label,
            WidgetKind::Button,
            WidgetKind::TextInput,
            WidgetKind::Checkbox,
            WidgetKind::Row,
        ]
        .map(|kind| ui.add(column, kind, &names))
        .to_vec();
        for (property, value) in &names {
            ui.set(window, *property, value.clone());
        }
        nodes.push(window);
        ui.settle();
        for &node in &nodes {
            let widget: gtk4::Widget = ui.widget(node);
            let kind = ui.app.kind(node).unwrap();
            assert!(has(&widget, Label, c"Name"), "{kind:?}");
            assert!(has(&widget, Description, c"What it is for"), "{kind:?}");
            assert!(!has(&widget, Label, c"Other"), "the check checks");
        }
        let entry: gtk4::Entry = ui.widget(nodes[2]);
        let inner = entry.delegate().and_downcast::<gtk4::Text>().unwrap();
        assert!(has(&inner, Label, c"Name"));

        for &node in &nodes {
            ui.set(node, PropertyId::AccessibleLabel, "");
        }
        ui.settle();
        for &node in &nodes {
            let widget: gtk4::Widget = ui.widget(node);
            assert!(!has(&widget, Label, c"Name"));
        }
    });
}

#[test]
fn a_label_of_the_application_wins_over_the_text_of_a_button() {
    use gtk4::AccessibleRelation::LabelledBy;
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(400.0, 300.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let button = ui.add(column, WidgetKind::Button, &[(PropertyId::Text, text("x"))]);
        ui.settle();
        let widget: gtk4::Button = ui.widget(button);
        let labelled = || gtk4::test_accessible_has_relation(&widget, LabelledBy);
        assert!(labelled());
        ui.set(button, PropertyId::AccessibleLabel, "Close");
        ui.set(button, PropertyId::Text, "×");
        ui.settle();
        assert!(!labelled());
        ui.set(button, PropertyId::AccessibleLabel, "");
        ui.settle();
        assert!(labelled());
    });
}

/// The pixels of a PNG: width, height and four bytes each.
fn decode(png: &[u8]) -> (i32, i32, Vec<u8>) {
    let texture = gdk::Texture::from_bytes(&glib::Bytes::from(png)).unwrap();
    let (width, height) = (texture.width(), texture.height());
    let stride = 4 * usize::try_from(width).unwrap();
    let mut pixels = vec![0; stride * usize::try_from(height).unwrap()];
    texture.download(&mut pixels, stride);
    (width, height, pixels)
}

#[test]
fn a_picture_shows_the_window_or_a_node_as_it_is_now() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(240.0, 160.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let label = ui.add(
            column,
            WidgetKind::Label,
            &[(PropertyId::Text, text("Before"))],
        );
        let inner = ui.add(
            column,
            WidgetKind::Column,
            &[(PropertyId::Width, px(100.0))],
        );
        ui.add(
            inner,
            WidgetKind::Button,
            &[(PropertyId::Text, text("Button"))],
        );
        ui.settle();

        let (width, height, before) = decode(&ui.app.capture(window).unwrap().png);
        assert_eq!((width, height), (240, 160));
        // Opaque, because the window has a background, and not of one colour.
        assert!(before.chunks(4).all(|pixel| pixel[3] == 255));
        assert!(before.chunks(4).any(|pixel| pixel != &before[..4]));

        // Not yet drawn by GTK when the picture is asked for.
        ui.set(label, PropertyId::Text, "Something else");
        ui.app.run_turn().unwrap();
        let (_, _, after) = decode(&ui.app.capture(window).unwrap().png);
        assert!(before != after);

        for node in [label, inner] {
            let [_, _, expected_width, expected_height] = ui.place(window, node);
            let (width, height, pixels) = decode(&ui.app.capture(node).unwrap().png);
            assert_eq!(f64::from(width), expected_width);
            assert_eq!(f64::from(height), expected_height);
            assert!(pixels.chunks(4).any(|pixel| pixel[3] != 0));
        }

        ui.set(inner, PropertyId::Visible, false);
        ui.settle();
        assert!(matches!(
            ui.app.capture(inner),
            Err(CaptureError::Failed(_))
        ));
    });
}

#[test]
fn a_handler_can_take_a_picture() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(200.0, 100.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let button = ui.add(column, WidgetKind::Button, &[]);
        let pictures = Rc::new(Cell::new(0));
        let taken = Rc::clone(&pictures);
        let app = ui.app.downgrade();
        ui.app
            .set_handler(button, EventKind::Click, move |_| {
                let app = app.upgrade().unwrap();
                app.capture(window).unwrap();
                taken.set(taken.get() + 1);
            })
            .unwrap();
        ui.settle();
        ui.app.perform(button, &Action::Click).unwrap();
        wait_until("the picture", || pictures.get() == 1);
        // The turn that was asked for meanwhile still happens.
        ui.set(button, PropertyId::Text, "after");
        ui.settle();
        let button: gtk4::Button = ui.widget(button);
        assert_eq!(button.label().as_deref(), Some("after"));
    });
}
