//! Accessibility and pictures.

use std::cell::Cell;
use std::ffi::CStr;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{gdk, glib};
use nativane_core::{Action, CaptureError, EventKind, NodeId, PropertyId, TextStyle, WidgetKind};

use crate::support::{Ui, gtk_test, px, text, wait_until};

/// Whether GTK's accessibility API has `expected` for a property.
pub(crate) fn has(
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

/// Whether a widget has a relation such as `LabelledBy`.
pub(crate) fn is_related(widget: &gtk4::Widget, relation: gtk4::AccessibleRelation) -> bool {
    use glib::translate::{IntoGlib, ToGlibPtr};
    let accessible: &gtk4::Accessible = widget.upcast_ref();
    let accessible = accessible.to_glib_none();
    let relation = relation.into_glib();
    // SAFETY: the accessible is alive.
    #[allow(unsafe_code)]
    let has = unsafe { gtk4::ffi::gtk_test_accessible_has_relation(accessible.0, relation) };
    has != glib::ffi::GFALSE
}

/// The number of a relation such as `PosInSet`, if the widget has it.
pub(crate) fn relation(widget: &gtk4::Widget, relation: gtk4::AccessibleRelation) -> Option<i32> {
    use glib::translate::{IntoGlib, ToGlibPtr};
    if !is_related(widget, relation) {
        return None;
    }
    let accessible: &gtk4::Accessible = widget.upcast_ref();
    let accessible = accessible.to_glib_none();
    let relation = relation.into_glib();
    (0..=1_000).find(|&number: &i32| {
        // SAFETY: the accessible is alive, such a relation takes one number
        // as its value, and the answer is ours to free.
        #[allow(unsafe_code)]
        unsafe {
            let actual =
                gtk4::ffi::gtk_test_accessible_check_relation(accessible.0, relation, number);
            let is_equal = actual.is_null();
            glib::ffi::g_free(actual.cast());
            is_equal
        }
    })
}

/// Whether assistive technology is told that the widget is not there.
pub(crate) fn is_hidden(widget: &gtk4::Widget) -> bool {
    has_state(widget, gtk4::AccessibleState::Hidden, glib::ffi::GTRUE)
}

/// Whether assistive technology is told that a state of the widget has this value.
pub(crate) fn has_state(
    widget: &gtk4::Widget,
    state: gtk4::AccessibleState,
    expected: std::ffi::c_int,
) -> bool {
    use glib::translate::{IntoGlib, ToGlibPtr};
    let accessible: &gtk4::Accessible = widget.upcast_ref();
    let accessible = accessible.to_glib_none();
    let state = state.into_glib();
    // SAFETY: the accessible is alive.
    #[allow(unsafe_code)]
    let has = unsafe { gtk4::ffi::gtk_test_accessible_has_state(accessible.0, state) };
    if has == glib::ffi::GFALSE {
        return false;
    }
    // SAFETY: the accessible is alive, this state takes one number, which a
    // truth value and a tristate are, and the answer is ours to free.
    #[allow(unsafe_code)]
    unsafe {
        let actual = gtk4::ffi::gtk_test_accessible_check_state(accessible.0, state, expected);
        let is_equal = actual.is_null();
        glib::ffi::g_free(actual.cast());
        is_equal
    }
}

/// Whether a widget tells this level of a heading.
fn has_level(widget: &gtk4::Label, level: i32) -> bool {
    use glib::translate::ToGlibPtr;
    let accessible = widget.upcast_ref::<gtk4::Accessible>().to_glib_none();
    // SAFETY: the widget lives as long as the call, and the property takes an integer. What
    // comes back is null or a text that belongs to the caller.
    #[allow(unsafe_code)]
    unsafe {
        let property = gtk4::ffi::GTK_ACCESSIBLE_PROPERTY_LEVEL;
        let actual = gtk4::ffi::gtk_test_accessible_check_property(accessible.0, property, level);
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

/// The widget that a screen reader comes to for a control: the one that has the focus, or
/// the control itself.
fn told(ui: &Ui, node: NodeId) -> gtk4::Widget {
    let widget: gtk4::Widget = ui.widget(node);
    let mut waiting = vec![widget.clone()];
    while let Some(inside) = waiting.pop() {
        if inside.is::<gtk4::Text>() || inside.is::<gtk4::TextView>() || inside.is::<gtk4::Switch>()
        {
            return inside;
        }
        waiting.extend(std::iter::successors(
            inside.first_child(),
            WidgetExt::next_sibling,
        ));
    }
    widget
}

#[test]
fn a_label_names_the_control_beside_it() {
    use gtk4::AccessibleProperty::Label;
    use gtk4::AccessibleRelation::LabelledBy;
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(400.0, 600.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let pairs = [
            WidgetKind::TextInput,
            WidgetKind::TextArea,
            WidgetKind::Slider,
            WidgetKind::Toggle,
            WidgetKind::Checkbox,
            WidgetKind::Button,
            WidgetKind::Row,
        ]
        .map(|kind| {
            let label = ui.add(
                column,
                WidgetKind::Label,
                &[(PropertyId::Text, text("City"))],
            );
            let has_text = kind.has_property(PropertyId::Text);
            let own = (PropertyId::Text, text("own"));
            let node = ui.add(
                column,
                kind,
                if has_text {
                    std::slice::from_ref(&own)
                } else {
                    &[]
                },
            );
            ui.set(label, PropertyId::Names, node);
            (kind, label, node)
        });
        ui.settle();
        let is = |node, name| {
            let told = told(&ui, node);
            (has(&told, Label, name), is_related(&told, LabelledBy))
        };
        for (kind, label, node) in pairs {
            assert_eq!(is(node, c"City"), (true, true), "{kind:?}");
            ui.set(label, PropertyId::Text, "Town");
            // Its role changes, for which it leaves its place.
            ui.set(label, PropertyId::Style, TextStyle::Heading);
            ui.settle();
            assert_eq!(is(node, c"Town"), (true, true), "{kind:?}");
            ui.set(node, PropertyId::AccessibleLabel, "Mine");
            ui.settle();
            assert_eq!(is(node, c"Mine"), (true, false), "{kind:?}");
            ui.set(node, PropertyId::AccessibleLabel, "");
            ui.settle();
            assert_eq!(is(node, c"Town"), (true, true), "{kind:?}");
            // A Label that says nothing gives no name, and a control with a text of its own
            // is named by that again.
            let has_text = kind.has_property(PropertyId::Text);
            ui.set(label, PropertyId::Text, "");
            ui.settle();
            assert_eq!(is(node, c"Town"), (false, has_text), "{kind:?}");
            if matches!(kind, WidgetKind::Button | WidgetKind::Checkbox) {
                assert!(is_named_by(&ui.widget(node), c"own"), "{kind:?}");
            }
            ui.set(label, PropertyId::Text, "Town");
            ui.settle();
            assert_eq!(is(node, c"Town"), (true, true), "{kind:?}");
            ui.app.destroy(label).unwrap();
            ui.settle();
            assert_eq!(is(node, c"Town"), (false, has_text), "{kind:?}");
        }
    });
}

/// Whether `text` is what names a control in GTK's accessibility API: a Label
/// and a Checkbox by their own label property, a Button and a Checkbox also by
/// the label inside, which they say names them.
fn is_named_by(widget: &gtk4::Widget, text: &CStr) -> bool {
    use gtk4::AccessibleProperty::Label;
    let own = widget.is::<gtk4::Button>() || has(widget, Label, text);
    if widget.is::<gtk4::Label>() {
        return own;
    }
    let inside = std::iter::successors(widget.first_child(), WidgetExt::next_sibling)
        .find(|child| child.is::<gtk4::Label>())
        .unwrap();
    let relation = gtk4::AccessibleRelation::LabelledBy;
    own && gtk4::test_accessible_has_relation(widget, relation) && has(&inside, Label, text)
}

#[test]
fn a_description_alone_leaves_the_text_of_the_application_as_the_name() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(400.0, 300.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let kinds = [WidgetKind::Label, WidgetKind::Button, WidgetKind::Checkbox];
        let described = (PropertyId::AccessibleDescription, text("What it is for"));
        let nodes = kinds.map(|kind| {
            let set = [(PropertyId::Text, text("שלום")), described.clone()];
            ui.add(column, kind, &set)
        });
        let check = |name: &CStr, when: &str| {
            ui.settle();
            for (node, kind) in nodes.into_iter().zip(kinds) {
                let widget: gtk4::Widget = ui.widget(node);
                assert!(is_named_by(&widget, name), "{kind:?} {when}");
            }
        };
        let set = |property, value: &str| {
            for node in nodes {
                ui.set(node, property, value);
            }
        };
        check(c"שלום", "at first");
        set(PropertyId::Text, "مرحبا");
        check(c"مرحبا", "with a new text");

        set(PropertyId::AccessibleLabel, "Close");
        set(PropertyId::Text, "Open");
        ui.settle();
        set(PropertyId::AccessibleLabel, "");
        check(c"Open", "with the label cleared");
        set(PropertyId::Text, "שלום");
        check(c"שלום", "with a text after that");

        // Also with nothing else of the application left.
        set(PropertyId::AccessibleDescription, "");
        check(c"שלום", "without a description");
        set(PropertyId::AccessibleLabel, "Close");
        ui.settle();
        set(PropertyId::AccessibleLabel, "");
        check(c"שלום", "with a label alone set and cleared");
    });
}

/// The pixels of a PNG: width, height and four bytes each.
pub fn decode(png: &[u8]) -> (i32, i32, Vec<u8>) {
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

        // GTK draws in its own loop, and until then there is the last picture.
        ui.set(label, PropertyId::Text, "Something else");
        ui.app.run_turn().unwrap();
        assert_eq!(ui.app.is_current(window), Ok(false));
        let (_, _, same) = decode(&ui.app.capture(window).unwrap().png);
        assert!(before == same);
        let place = ui.place(window, label);
        let (width, height, pixels) = decode(&ui.app.capture(label).unwrap().png);
        assert_eq!([width, height].map(f64::from), [place[2], place[3]]);
        assert!(pixels.chunks(4).any(|pixel| pixel != &pixels[..4]));
        ui.settle();
        assert_eq!(ui.app.is_current(window), Ok(true));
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
                // Clicked, but not drawn yet.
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

/// A right-to-left text, which is shown with a mark in front, and the same as
/// the accessibility API has to have it.
const HEBREW: (&str, &CStr) = (
    "\u{5e9}\u{5dc}\u{5d5}\u{5dd}",
    c"\xd7\xa9\xd7\x9c\xd7\x95\xd7\x9d",
);

/// Gives a control a right-to-left text, a left-to-right one and none, as a
/// property. `check` gets the control and the name that the text gives it.
fn named_by_its_text(
    kind: WidgetKind,
    property: PropertyId,
    check: impl Fn(&gtk4::Widget, Option<&CStr>) + Send + std::panic::UnwindSafe + 'static,
) {
    gtk_test(move || {
        let ui = Ui::new();
        let window = ui.window(240.0, 160.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let node = ui.add(column, kind, &[]);
        ui.settle();
        for (value, name) in [HEBREW, ("abc", c"abc"), HEBREW, ("", c"")] {
            ui.set(node, property, value);
            ui.settle();
            check(&ui.widget(node), (!value.is_empty()).then_some(name));
        }
    });
}

/// The label that a control has built to show a text.
fn inner_label(widget: &gtk4::Widget) -> Option<gtk4::Widget> {
    let mut children = std::iter::successors(widget.first_child(), WidgetExt::next_sibling);
    children.find(|child| child.is::<gtk4::Label>())
}

#[test]
fn the_mark_is_not_in_the_name_of_a_label() {
    use gtk4::AccessibleProperty::Label;
    named_by_its_text(WidgetKind::Label, PropertyId::Text, |label, name| {
        assert!(has(label, Label, name.unwrap_or(c"")));
    });
}

#[test]
fn the_mark_is_not_in_the_name_of_a_button() {
    use gtk4::AccessibleProperty::Label;
    // A button is named by its label.
    named_by_its_text(WidgetKind::Button, PropertyId::Text, |button, name| {
        let label = inner_label(button).unwrap();
        assert!(has(&label, Label, name.unwrap_or(c"")));
    });
}

#[test]
fn the_mark_is_not_in_the_name_of_a_checkbox() {
    use gtk4::AccessibleProperty::Label;
    named_by_its_text(
        WidgetKind::Checkbox,
        PropertyId::Text,
        |check, name| match name {
            Some(name) => {
                assert!(has(check, Label, name));
                assert!(has(&inner_label(check).unwrap(), Label, name));
            }
            None => assert!(!has(check, Label, HEBREW.1) && !has(check, Label, c"abc")),
        },
    );
}

#[test]
fn the_mark_is_not_in_the_placeholder_of_a_text_input() {
    use gtk4::AccessibleProperty::{Label, Placeholder};
    named_by_its_text(
        WidgetKind::TextInput,
        PropertyId::Placeholder,
        |entry, name| {
            let inner = entry.downcast_ref::<gtk4::Entry>().unwrap().delegate();
            let inner = inner.and_downcast::<gtk4::Text>().unwrap();
            let shown = inner_label(inner.upcast_ref());
            match name {
                Some(name) => {
                    assert!(has(entry, Placeholder, name));
                    assert!(has(&shown.unwrap(), Label, name));
                }
                None => {
                    assert!(!has(entry, Placeholder, HEBREW.1));
                    assert!(!has(entry, Placeholder, c"abc"));
                }
            }
        },
    );
}

/// Changes the style of a Label that a screen reader may have seen already, in each place
/// that a Label can have.
#[test]
fn a_heading_has_the_look_and_the_role_of_one_and_keeps_its_place_when_that_changes() {
    use gtk4::AccessibleRole::{Heading, Label};
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(400.0, 300.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let labels = ["Sound", "Volume", "Balance"].map(|name| {
            let set = [(PropertyId::Text, text(name))];
            ui.add(column, WidgetKind::Label, &set)
        });
        ui.set(labels[0], PropertyId::Style, TextStyle::Heading);
        ui.settle();
        let widgets = labels.map(|label| ui.widget::<gtk4::Label>(label));
        let role = |place: usize| widgets[place].accessible_role();
        let level = |place: usize, level| has_level(&widgets[place], level);
        let height = |place: usize| ui.core_place(labels[place])[3];
        assert_eq!([role(0), role(1)], [Heading, Label]);
        assert!(widgets[0].has_css_class("heading") && level(0, 2));
        let body = height(1);

        for (place, _) in labels.iter().enumerate() {
            ui.set(labels[place], PropertyId::Style, TextStyle::Title);
            ui.settle();
            assert!(role(place) == Heading && level(place, 1), "{place}");
            assert!(widgets[place].has_css_class("title-2"), "{place}");
            assert!(!widgets[place].has_css_class("heading"), "{place}");
            assert!(height(place) > body + 2.0, "{place}: {}", height(place));
            assert!(has(
                &widgets[place],
                gtk4::AccessibleProperty::Label,
                [c"Sound", c"Volume", c"Balance"][place]
            ));
            ui.assert_placed(window, &labels);
        }
        ui.set(labels[1], PropertyId::Style, TextStyle::Body);
        ui.settle();
        assert_eq!([role(0), role(1), role(2)], [Heading, Label, Heading]);
        assert!(!widgets[1].has_css_class("title-2") && height(1) == body);
        ui.assert_placed(window, &labels);
        assert!(widgets.iter().all(|widget| widget.is_mapped()));
    });
}
