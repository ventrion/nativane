//! Value types and generated tables through the public interface.

#![allow(clippy::unwrap_used)]

use std::num::NonZeroU64;

use nativane_core::{
    Align, AlignSelf, Children, EventKind, Insets, InvalidValue, Justify, Length, NodeId,
    PropertyId, Value, ValueType, WidgetKind,
};

#[test]
fn a_length_is_auto_or_a_finite_number_that_is_not_negative() {
    assert_eq!(Length::AUTO.as_px(), None);
    assert_eq!(Length::px(0.0).unwrap().as_px(), Some(0.0));
    for bad in [-1.0, f64::NAN, f64::INFINITY] {
        assert!(Length::px(bad).is_err(), "{bad}");
    }
}

#[test]
fn insets_are_four_finite_numbers() {
    let insets = Insets::new(1.0, 2.0, 3.0, 4.0).unwrap();
    assert_eq!(
        [insets.top(), insets.right(), insets.bottom(), insets.left()],
        [1.0, 2.0, 3.0, 4.0]
    );
    assert!(Insets::new(0.0, 0.0, f64::NAN, 0.0).is_err());
    assert!(Insets::uniform(f64::INFINITY).is_err());
}

#[test]
fn a_node_id_converts_to_a_number_and_back_and_is_never_zero() {
    assert_eq!(NodeId::from_u64(0), None);
    assert_eq!(NodeId::new(0, 0), None);
    for raw in [1, 1 << 32, u64::MAX] {
        let id = NodeId::from_u64(raw).unwrap();
        assert_eq!(id.to_u64(), NonZeroU64::new(raw).unwrap());
        assert_eq!(NodeId::new(id.index(), id.generation()), Some(id));
    }
    let id = NodeId::new(7, 2).unwrap();
    assert_eq!((id.index(), id.generation()), (7, 2));
}

#[test]
fn every_default_has_the_type_of_its_property() {
    for &property in PropertyId::ALL {
        assert_eq!(
            property.default_value().value_type(),
            property.value_type(),
            "{}",
            property.name()
        );
    }
    assert_eq!(PropertyId::Visible.default_value(), Value::Bool(true));
    assert_eq!(PropertyId::Shrink.default_value(), Value::F64(1.0));
    assert_eq!(
        PropertyId::Width.default_value(),
        Value::Length(Length::AUTO)
    );
    assert_eq!(
        PropertyId::Padding.default_value(),
        Value::Insets(Insets::uniform(0.0).unwrap())
    );
    assert_eq!(PropertyId::Align.default_value(), Value::from(Align::Start));
    assert_eq!(
        PropertyId::AlignSelf.default_value(),
        Value::from(AlignSelf::Auto)
    );
}

#[test]
fn kinds_know_their_properties_events_and_children() {
    assert!(!WidgetKind::Window.has_property(PropertyId::Enabled));
    assert!(!WidgetKind::Window.has_property(PropertyId::Grow));
    assert!(WidgetKind::Window.has_property(PropertyId::Width));
    assert!(WidgetKind::Button.has_property(PropertyId::Grow));
    assert!(!WidgetKind::Button.has_property(PropertyId::Gap));

    let change = |kind: WidgetKind| kind.event(EventKind::Change).and_then(|e| e.payload);
    assert_eq!(change(WidgetKind::TextInput), Some(ValueType::String));
    assert_eq!(change(WidgetKind::Checkbox), Some(ValueType::Bool));
    assert_eq!(WidgetKind::Button.event(EventKind::Change), None);
    assert_eq!(
        WidgetKind::Button
            .event(EventKind::Click)
            .map(|e| e.payload),
        Some(None)
    );

    assert_eq!(WidgetKind::Window.children(), Children::One);
    assert_eq!(WidgetKind::Row.children(), Children::Any);
    assert_eq!(WidgetKind::Label.children(), Children::None);
    assert_eq!(WidgetKind::TextInput.name(), "TextInput");
}

#[test]
fn check_accepts_every_default_and_allowed_values() {
    for &property in PropertyId::ALL {
        assert_eq!(property.check(&property.default_value()), Ok(()));
    }
    assert_eq!(PropertyId::Gap.check(&Value::F64(0.0)), Ok(()));
    assert_eq!(
        PropertyId::Width.check(&Length::px(10.0).unwrap().into()),
        Ok(())
    );
}

#[test]
fn check_refuses_and_names_the_property() {
    assert_eq!(
        PropertyId::Gap.check(&Value::Bool(true)),
        Err(InvalidValue::WrongType {
            property: "gap",
            expected: ValueType::F64,
            found: ValueType::Bool,
        })
    );
    assert!(matches!(
        PropertyId::Align.check(&Justify::Start.into()),
        Err(InvalidValue::WrongType {
            property: "align",
            ..
        })
    ));
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(matches!(
            PropertyId::Grow.check(&Value::F64(bad)),
            Err(InvalidValue::NotFinite {
                property: "grow",
                ..
            })
        ));
    }
    for property in [PropertyId::Gap, PropertyId::Grow, PropertyId::Shrink] {
        assert_eq!(
            property.check(&Value::F64(-1.0)),
            Err(InvalidValue::BelowMin {
                property: property.name(),
                value: -1.0,
                min: 0.0,
            })
        );
    }
    let insets = Insets::new(0.0, 0.0, -2.0, 0.0).unwrap();
    assert_eq!(
        PropertyId::Padding.check(&insets.into()),
        Err(InvalidValue::BelowMin {
            property: "padding",
            value: -2.0,
            min: 0.0,
        })
    );
}

#[test]
fn an_edit_event_names_the_property_it_updates() {
    let edited = |kind: WidgetKind| kind.event(EventKind::Change).and_then(|e| e.property);
    assert_eq!(edited(WidgetKind::TextInput), Some(PropertyId::Value));
    assert_eq!(edited(WidgetKind::Checkbox), Some(PropertyId::Checked));
    assert_eq!(
        WidgetKind::Button
            .event(EventKind::Click)
            .and_then(|e| e.property),
        None
    );
}
