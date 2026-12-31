//! Whatever the application and the user do, after a turn the backend's
//! mirror equals the tree. The recording backend also checks each op on the
//! way, among other things that no value is sent that the control has.

use std::cell::RefCell;
use std::rc::Rc;

use nativane_core::{
    Application, Bytes, EventKind, InputEvent, Insets, Justify, Length, NodeId, PropertyId,
    Strings, Value, ValueType, WidgetKind,
};
use proptest::prelude::*;

use crate::recording::Harness;

/// Nodes are numbers that wrap around all handles so far, stale ones too.
#[derive(Clone, Debug)]
enum Step {
    Create(WidgetKind),
    Set(usize, PropertyId, usize),
    Insert(usize, usize, usize),
    Append(usize, usize),
    Detach(usize),
    AddRoot(usize),
    SetContextMenu(usize, Option<usize>),
    /// A Label, which is a new one if there is none here, names a node.
    Name(Option<usize>, Option<usize>),
    Destroy(usize),
    Close(usize),
    Edit(usize, usize),
    Click(usize),
    RequestClose(usize),
    Handle(usize, EventKind, Reaction),
    Turn,
}

/// What a handler does.
#[derive(Clone, Copy, Debug)]
enum Reaction {
    Destroy,
    DestroyParent,
    Reset,
    MoveFirst,
    AddSibling,
}

type Nodes = Rc<RefCell<Vec<NodeId>>>;

fn steps() -> impl Strategy<Value = Vec<Step>> {
    let node = || 0..24_usize;
    let reaction = prop::sample::select(vec![
        Reaction::Destroy,
        Reaction::DestroyParent,
        Reaction::Reset,
        Reaction::MoveFirst,
        Reaction::AddSibling,
    ]);
    let kind = prop::sample::select(WidgetKind::ALL);
    let property = prop::sample::select(PropertyId::ALL);
    let event = prop::sample::select(EventKind::ALL);
    let step = prop_oneof![
        6 => kind.prop_map(Step::Create),
        6 => (node(), property, 0..4_usize).prop_map(|(n, p, v)| Step::Set(n, p, v)),
        6 => (node(), node(), 0..4_usize).prop_map(|(p, c, i)| Step::Insert(p, c, i)),
        10 => (node(), node()).prop_map(|(p, c)| Step::Append(p, c)),
        2 => node().prop_map(Step::Detach),
        1 => node().prop_map(Step::AddRoot),
        // Few of all kinds are a Menu, so most of them get a new one.
        2 => (node(), prop::option::weighted(0.8, node()))
            .prop_map(|(n, m)| Step::SetContextMenu(n, m)),
        6 => (prop::option::of(node()), prop::option::weighted(0.8, node()))
            .prop_map(|(l, n)| Step::Name(l, n)),
        2 => node().prop_map(Step::Destroy),
        1 => node().prop_map(Step::Close),
        8 => (node(), 0..4_usize).prop_map(|(n, v)| Step::Edit(n, v)),
        3 => node().prop_map(Step::Click),
        1 => node().prop_map(Step::RequestClose),
        6 => (node(), event, reaction).prop_map(|(n, e, r)| Step::Handle(n, e, r)),
        4 => Just(Step::Turn),
    ];
    prop::collection::vec(step, 1..120)
}

/// One of a few values, the default included; some do not fit.
fn value(property: PropertyId, choice: usize) -> Value {
    let number = [0.0, 1.0, 2.5, -1.0][choice];
    match property.value_type() {
        ValueType::Bool => (choice > 1).into(),
        ValueType::F64 => number.into(),
        ValueType::String => ["", "a", "b", "c"][choice].into(),
        ValueType::Length => Length::px(number).unwrap_or(Length::AUTO).into(),
        ValueType::Insets => Insets::uniform(number).unwrap().into(),
        // The last one is refused.
        ValueType::Strings => {
            let texts = [vec![], vec!["a"], vec!["b", "a"], vec!["a", "a"]];
            Strings::from_iter(texts[choice].clone()).into()
        }
        ValueType::Bytes => Bytes::from(vec![choice as u8]).into(),
        ValueType::Node => Value::Node(None),
        ValueType::Enum(_) => Justify::ALL[choice].into(),
    }
}

struct World {
    harness: Harness,
    nodes: Nodes,
}

impl World {
    fn node(&self, number: usize) -> Option<NodeId> {
        let nodes = self.nodes.borrow();
        nodes.get(number % nodes.len().max(1)).copied()
    }

    fn step(&self, step: &Step) -> Option<()> {
        let app = &self.harness.app;
        let platform = &self.harness.platform;
        let mut before = self.snapshot();
        let result = match *step {
            Step::Turn => {
                self.turn();
                return Some(());
            }
            Step::Create(kind) => app.create(kind).map(|node| {
                self.nodes.borrow_mut().push(node);
            }),
            Step::Set(node, property, choice) => {
                app.set(self.node(node)?, property, value(property, choice))
            }
            Step::Insert(parent, child, index) => {
                app.insert(self.node(parent)?, self.node(child)?, index)
            }
            Step::Append(parent, child) => app.append(self.node(parent)?, self.node(child)?),
            Step::Detach(node) => app.detach(self.node(node)?),
            Step::AddRoot(node) => app.add_root(self.node(node)?),
            Step::SetContextMenu(node, menu) => {
                let menu = match menu {
                    Some(menu) if menu % 2 == 0 => {
                        let menu = app.create(WidgetKind::Menu).unwrap();
                        self.nodes.borrow_mut().push(menu);
                        Some(menu)
                    }
                    Some(menu) => self.node(menu),
                    None => None,
                };
                before = self.snapshot();
                app.set_context_menu(self.node(node)?, menu)
            }
            Step::Name(label, node) => {
                let label = match label {
                    Some(label) => self.node(label)?,
                    None => {
                        let label = app.create(WidgetKind::Label).unwrap();
                        app.set(label, PropertyId::Text, "name").unwrap();
                        self.nodes.borrow_mut().push(label);
                        label
                    }
                };
                before = self.snapshot();
                let node = node.and_then(|node| self.node(node));
                app.set(label, PropertyId::Names, Value::Node(node))
            }
            Step::Destroy(node) => app.destroy(self.node(node)?),
            Step::Close(node) => app.close(self.node(node)?),
            Step::Edit(node, choice) => {
                // The control may exist although the node does not any more.
                let node = self.node(node)?;
                platform.choose_page(node, choice);
                platform.edit(node, value(platform.edited_property(node)?, choice));
                Ok(())
            }
            Step::Click(node) => {
                let node = self.node(node)?;
                if app.kind(node) == Ok(WidgetKind::Button) {
                    platform.click(node);
                }
                Ok(())
            }
            Step::RequestClose(node) => {
                let node = self.node(node)?;
                if app.kind(node) == Ok(WidgetKind::Window) {
                    platform.sink.push(InputEvent::CloseRequested { node });
                }
                Ok(())
            }
            Step::Handle(node, event, reaction) => {
                let (handler_app, nodes) = (app.clone(), Rc::clone(&self.nodes));
                app.set_handler(self.node(node)?, event, move |event| {
                    react(&handler_app, &nodes, event.node, reaction);
                })
            }
        };
        if result.is_err() {
            assert_eq!(self.snapshot(), before, "{step:?} failed: {result:?}");
        }
        Some(())
    }

    fn turn(&self) {
        self.harness.turn();
        self.check_tree();
        let nodes = self.nodes.borrow();
        let alive = nodes.iter().filter(|node| self.harness.is_alive(**node));
        assert_eq!(alive.count(), self.harness.platform.len());
        assert_eq!(self.harness.turn(), [], "a second turn has nothing to do");
    }

    /// Links go both ways, and exactly the roots and the detached nodes have
    /// no parent.
    fn check_tree(&self) {
        let app = &self.harness.app;
        for root in app.roots() {
            assert_eq!(app.parent(root), Ok(None));
        }
        for &node in self.nodes.borrow().iter() {
            for child in app.children(node).unwrap_or_default() {
                assert_eq!(app.parent(child), Ok(Some(node)));
            }
            if let Ok(Some(menu)) = app.context_menu(node) {
                assert_eq!(app.parent(menu), Ok(None));
            }
            if let Ok(Some(parent)) = app.parent(node) {
                assert!(app.children(parent).unwrap().contains(&node));
            }
        }
    }

    /// Everything the application can read.
    fn snapshot(&self) -> String {
        let app = &self.harness.app;
        let nodes = self.nodes.borrow();
        let states = nodes.iter().filter_map(|&node| {
            let kind = app.kind(node).ok()?;
            let properties = kind.properties().iter();
            let values: Vec<_> = properties.map(|p| app.property(node, *p)).collect();
            let events = kind.events().iter();
            let handlers: Vec<_> = events.map(|e| app.has_handler(node, e.kind)).collect();
            let links = (app.parent(node), app.children(node), app.context_menu(node));
            let links = (links, app.name(node));
            Some((node, kind, links, values, handlers))
        });
        format!("{:?} {:?}", app.roots(), states.collect::<Vec<_>>())
    }
}

/// What does not apply to the node fails without an effect.
fn react(app: &Application, nodes: &Nodes, node: NodeId, reaction: Reaction) {
    let parent = app.parent(node).ok().flatten();
    let _ = match (reaction, parent) {
        (Reaction::Destroy, _) => app.destroy(node),
        (Reaction::Reset, _) => app
            .set(node, PropertyId::Value, "")
            .or_else(|_| app.set(node, PropertyId::Checked, false)),
        (Reaction::DestroyParent, Some(parent)) => app.destroy(parent),
        (Reaction::MoveFirst, Some(parent)) => app.insert(parent, node, 0),
        (Reaction::AddSibling, Some(parent)) => {
            let new = app.create(WidgetKind::TextInput).unwrap();
            nodes.borrow_mut().push(new);
            app.append(parent, new)
        }
        (_, None) => Ok(()),
    };
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 400,
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    #[test]
    fn the_mirror_equals_the_tree_after_every_turn(steps in steps()) {
        let world = World { harness: Harness::new(), nodes: Nodes::default() };
        for step in &steps {
            world.step(step);
        }
        world.turn();
    }
}
