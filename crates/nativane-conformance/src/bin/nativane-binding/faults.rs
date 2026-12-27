//! Breaks the interface `every` in one way, as a method of the binding would if
//! it were wrong, to show that the suite notices. It is for this program alone:
//! a program in another language has nothing like it.
//!
//! | Fault | As if |
//! |---|---|
//! | `drop <id>.<property>` | the method did nothing |
//! | `swap <id>.<property> <property>` | two methods set the property of each other |
//! | `reverse <id>.<property>` | the four numbers of insets were in the wrong order |
//! | `other <id>.<property>` | an enum value arrived as another one |
//! | `mute <id>.<event>` | the handler was not attached |

use std::error::Error;

use nativane::Ui;
use nativane::untyped::{Application, Insets, NodeId, PropertyId, Value};

pub(crate) fn apply(ui: Ui, fault: &str) -> Result<(), Box<dyn Error + Send + Sync>> {
    let app = ui.application().ok_or("there is no application")?;
    let unknown = || format!("there is no fault {fault:?}");
    let mut words = fault.split(' ');
    let (Some(how), Some(at)) = (words.next(), words.next()) else {
        return Err(unknown().into());
    };
    let (id, name) = at.split_once('.').ok_or_else(unknown)?;
    let node = find(&app, &app.roots(), id).ok_or_else(unknown)?;
    let kind = app.kind(node)?;
    let property = |name: &str| {
        let mut properties = kind.properties().iter().copied();
        properties.find(|p| p.name() == name).ok_or_else(unknown)
    };
    match how {
        "drop" => {
            let property = property(name)?;
            app.set(node, property, property.default_value())?;
        }
        "swap" => {
            let other = property(words.next().ok_or_else(unknown)?)?;
            let property = property(name)?;
            let (one, two) = (app.property(node, property)?, app.property(node, other)?);
            app.set(node, property, two)?;
            app.set(node, other, one)?;
        }
        "reverse" => {
            let property = property(name)?;
            let Value::Insets(sides) = app.property(node, property)? else {
                return Err(unknown().into());
            };
            let [t, r, b, l] = [sides.top(), sides.right(), sides.bottom(), sides.left()];
            app.set(node, property, Insets::new(l, b, r, t)?)?;
        }
        "other" => {
            let property = property(name)?;
            let present = app.property(node, property)?;
            let mut values = nativane_conformance::enum_values(property).into_iter();
            let other = values.find(|value| Value::Enum(*value) != present);
            app.set(node, property, Value::Enum(other.ok_or_else(unknown)?))?;
        }
        "mute" => {
            let mut events = kind.events().iter();
            let event = events.find(|e| e.kind.name() == name).ok_or_else(unknown)?;
            app.set_handler(node, event.kind, |_| {})?;
        }
        _ => return Err(unknown().into()),
    }
    Ok(())
}

/// The node with this id, among these and all that is in them.
fn find(app: &Application, nodes: &[NodeId], id: &str) -> Option<NodeId> {
    nodes.iter().find_map(|node| {
        let own = app.property(*node, PropertyId::Id).ok();
        if own == Some(Value::from(id.to_owned())) {
            return Some(*node);
        }
        find(app, &app.children(*node).ok()?, id)
    })
}
