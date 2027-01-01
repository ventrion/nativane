//! A Label that names another node.

use nativane_core::{NodeId, Op, PropertyId, UsageError, Value, WidgetKind};

use crate::recording::Harness;

/// A window with a TextInput and a Label "City" that names it, which the backend has.
struct Form {
    harness: Harness,
    column: NodeId,
    label: NodeId,
    input: NodeId,
}

impl Form {
    fn new() -> Form {
        let harness = Harness::new();
        let (_, column) = harness.window();
        let label = harness.child(column, WidgetKind::Label);
        let input = harness.child(column, WidgetKind::TextInput);
        let form = Form {
            harness,
            column,
            label,
            input,
        };
        form.set(label, PropertyId::Text, "City");
        form.names(label, input).unwrap();
        form.harness.turn();
        form
    }

    fn set(&self, node: NodeId, property: PropertyId, value: impl Into<Value>) {
        self.harness.app.set(node, property, value).unwrap();
    }

    fn names(&self, label: NodeId, node: NodeId) -> Result<(), UsageError> {
        self.harness.app.set(label, PropertyId::Names, node)
    }

    fn name(&self) -> String {
        self.harness.app.name(self.input).unwrap()
    }

    /// What the backend is sent as the name.
    fn sent(&self) -> Vec<Op> {
        self.harness.turn()
    }
}

/// The Label whose `names` it is, and whether it has its name from there.
fn named(node: NodeId, label: impl Into<Option<NodeId>>, gives_name: bool) -> Op {
    let label = label.into();
    Op::SetNamedBy {
        node,
        label,
        gives_name,
    }
}

fn label(node: NodeId, name: &str) -> Op {
    Op::Set {
        node,
        property: PropertyId::AccessibleLabel,
        value: name.into(),
    }
}

#[test]
fn a_node_is_called_what_the_label_says_and_the_backend_is_told() {
    let form = Form::new();
    let (node, by) = (form.input, form.label);
    assert_eq!(form.name(), "City");
    let text = |value: &str| Op::Set {
        node: by,
        property: PropertyId::Text,
        value: value.into(),
    };
    form.set(by, PropertyId::Text, "Town");
    assert_eq!(form.sent(), [text("Town"), label(node, "Town")]);
    // What a screen reader says of the Label.
    form.set(by, PropertyId::AccessibleLabel, "City or town");
    assert_eq!(
        form.sent(),
        [label(by, "City or town"), label(node, "City or town")]
    );
    form.set(by, PropertyId::AccessibleLabel, "");
    form.sent();

    // The name that the application gives the node itself wins, and leaves the property.
    form.set(node, PropertyId::AccessibleLabel, "Where you live");
    assert_eq!(
        form.sent(),
        [label(node, "Where you live"), named(node, by, false)]
    );
    form.set(by, PropertyId::Text, "Place");
    assert_eq!(form.sent(), [text("Place")]);
    assert_eq!(form.harness.value(by, PropertyId::Names), node.into());
    form.set(node, PropertyId::AccessibleLabel, "");
    assert_eq!(form.sent(), [label(node, "Place"), named(node, by, true)]);
    assert_eq!(form.name(), "Place");
}

#[test]
fn a_label_that_gives_no_name_still_belongs_to_the_node() {
    let form = Form::new();
    let (node, by) = (form.input, form.label);
    // A text from a signal may be empty at first.
    form.set(by, PropertyId::Text, "");
    assert!(form.sent().contains(&named(node, by, false)));
    assert_eq!(form.name(), "");
    form.set(by, PropertyId::AccessibleLabel, "City");
    assert!(form.sent().contains(&named(node, by, true)));

    // With a name of its own from the start.
    let other = form.harness.child(form.column, WidgetKind::Checkbox);
    form.set(other, PropertyId::AccessibleLabel, "Mine");
    form.sent();
    form.names(by, other).unwrap();
    let ops = form.sent();
    assert_eq!(
        ops,
        [
            named(node, None, false),
            label(node, ""),
            named(other, by, false)
        ]
    );
    // It ends with the Label all the same.
    form.harness.app.destroy(by).unwrap();
    let destroy = Op::Destroy { node: by };
    assert_eq!(form.sent(), [named(other, None, false), destroy]);
}

#[test]
fn a_name_that_changes_and_changes_back_within_a_turn_is_right() {
    let form = Form::new();
    let app = &form.harness.app;
    form.set(form.input, PropertyId::AccessibleLabel, "x");
    app.destroy(form.label).unwrap();
    form.set(form.input, PropertyId::AccessibleLabel, "");
    // The mirror had "City", although the application has never set that.
    assert!(form.sent().contains(&label(form.input, "")));

    let again = form.harness.child(form.column, WidgetKind::Label);
    form.names(again, form.input).unwrap();
    form.set(again, PropertyId::Text, "Street");
    form.set(form.input, PropertyId::AccessibleLabel, "Street");
    assert!(form.sent().contains(&label(form.input, "Street")));
    // The same text from another place.
    form.set(form.input, PropertyId::AccessibleLabel, "");
    assert_eq!(form.sent(), [named(form.input, again, true)]);
    // Nothing changes, so there is nothing to do.
    form.names(again, form.input).unwrap();
    form.set(form.input, PropertyId::AccessibleLabel, "");
    assert!(!app.is_turn_requested());
}

#[test]
fn the_name_stays_wherever_the_two_are() {
    let form = Form::new();
    let app = &form.harness.app;
    form.set(form.label, PropertyId::Visible, false);
    assert_eq!(form.name(), "City");
    app.detach(form.label).unwrap();
    form.sent();
    assert_eq!(form.name(), "City");
    let (_, other) = form.harness.window();
    app.append(other, form.label).unwrap();
    app.detach(form.input).unwrap();
    form.set(form.label, PropertyId::Text, "Town");
    form.sent();
    assert_eq!(form.name(), "Town");
}

#[test]
fn the_name_ends_with_the_label_or_when_that_names_another_node() {
    let form = Form::new();
    let app = &form.harness.app;
    let other = form.harness.child(form.column, WidgetKind::Slider);
    form.names(form.label, other).unwrap();
    assert_eq!(
        (form.name(), app.name(other).unwrap()),
        (String::new(), "City".into())
    );
    form.sent();
    form.names(form.label, form.input).unwrap();
    form.sent();

    app.destroy(form.label).unwrap();
    assert_eq!(form.name(), "");
    let (node, gone) = (form.input, form.label);
    let destroy = Op::Destroy { node: gone };
    assert_eq!(
        form.sent(),
        [named(node, None, false), destroy, label(node, "")]
    );

    let again = form.harness.child(form.column, WidgetKind::Label);
    form.names(again, form.input).unwrap();
    form.sent();
    app.destroy(form.input).unwrap();
    assert_eq!(
        form.harness.value(again, PropertyId::Names),
        Value::Node(None)
    );
    let unnamed = named(node, None, false);
    assert_eq!(form.sent(), [unnamed, Op::Destroy { node }]);
}

#[test]
fn what_cannot_be_named_is_an_error_and_changes_nothing() {
    let form = Form::new();
    let app = &form.harness.app;
    let two = form.harness.child(form.column, WidgetKind::Label);
    let property = PropertyId::Names;
    assert_eq!(
        form.names(two, form.input),
        Err(UsageError::AlreadyNamed(WidgetKind::TextInput))
    );
    for kind in WidgetKind::ALL {
        let node = form.harness.create(*kind);
        let result = form.names(two, node);
        match property.takes().contains(kind) {
            true => assert_eq!(result, Ok(()), "{kind:?}"),
            false => {
                let kind = *kind;
                assert_eq!(result, Err(UsageError::WrongNode { property, kind }));
            }
        }
    }
    let kept = form.harness.value(two, property);
    let kind = WidgetKind::Label;
    for label in [two, form.label] {
        let refused = Err(UsageError::WrongNode { property, kind });
        assert_eq!(form.names(two, label), refused);
    }
    let gone = form.harness.create(WidgetKind::Slider);
    app.destroy(gone).unwrap();
    assert_eq!(form.names(two, gone), Err(UsageError::StaleNode(gone)));
    assert_eq!(form.harness.value(two, property), kept);
    assert_eq!(form.name(), "City");
}
