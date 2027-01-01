//! The core's layout with the headless backend, in the page of the browser
//! tests: `tests/browser/compare.js` compares it with the browser's.

use js_sys::{Array, Object, Reflect};
use nativane_core::{
    Align, AlignSelf, Application, EnumValue, Insets, Justify, Length, NodeId, PropertyId,
    ScrollAxis, Size, Value, ValueType, WidgetKind,
};
use nativane_headless::{Headless, StandIn};
use wasm_bindgen::prelude::*;

/// Lays out a window that is given as `[kind, properties, ...children]`.
/// Returns x, y, width and height of each node in the order of the tree, NaN
/// for what is invisible, but not for the pages of Tabs that are not shown, and then the minimum width and height of the window.
///
/// The kind `Root` stands for a content area of exactly `width` by `height`, as
/// a host may give a root that is no Window: its one child is made such a root
/// and takes the place of the Window in the result.
#[wasm_bindgen]
pub fn core_layout(window: &Array) -> Result<Vec<f64>, JsError> {
    let tree = Tree::open(window)?;
    let frames = tree.frames()?;
    tree.close()?;
    Ok(frames)
}

/// Lays out a tree as [`core_layout`] does, gives it the `sizes`, pairs of a
/// width and a height, one after the other, and then its first size again,
/// twice. Returns what `core_layout` does three times over: at first, when the
/// first size is back, and when it has been reported once more.
#[wasm_bindgen]
pub fn core_resized(window: &Array, sizes: &[f64]) -> Result<Vec<f64>, JsError> {
    let tree = Tree::open(window)?;
    let mut frames = tree.frames()?;
    let pairs = sizes.as_chunks::<2>().0;
    for &[width, height] in pairs {
        tree.resize(Size { width, height })?;
    }
    for _ in 0..2 {
        tree.resize(tree.size)?;
        frames.extend(tree.frames()?);
    }
    tree.close()?;
    Ok(frames)
}

struct Tree {
    app: Application,
    headless: Headless,
    /// In the order of the tree; the first one is the root.
    nodes: Vec<NodeId>,
    /// The size of the content area that the first layout is in.
    size: Size,
}

impl Tree {
    fn open(window: &Array) -> Result<Tree, JsError> {
        let (app, headless) = nativane_headless::application()?;
        let mut nodes = Vec::new();
        let mut given = None;
        if window.get(0).as_string().as_deref() == Some("Root") {
            let size = |name: &str| Reflect::get(&window.get(1), &name.into()).ok()?.as_f64();
            let size = size("width").zip(size("height"));
            let (width, height) = size.ok_or_else(|| JsError::new("a Root without a size"))?;
            let root = build(&app, &headless, &Array::from(&window.get(2)), &mut nodes)?;
            app.add_root(root)?;
            headless.run()?;
            headless.resize(root, Size { width, height })?;
            given = Some(Size { width, height });
        } else {
            build(&app, &headless, window, &mut nodes)?;
        }
        headless.run()?;
        let frame = headless.control(nodes[0]).map(|control| control.frame);
        let frame = frame.ok_or_else(|| JsError::new("no control"))?;
        let size = given.unwrap_or(Size {
            width: frame.width,
            height: frame.height,
        });
        Ok(Tree {
            app,
            headless,
            nodes,
            size,
        })
    }

    fn resize(&self, size: Size) -> Result<(), JsError> {
        self.headless.resize(self.nodes[0], size)?;
        self.headless.run()?;
        Ok(())
    }

    /// Whether neither the node nor what it is in has `visible` false.
    fn is_laid_out(&self, node: NodeId) -> Result<bool, JsError> {
        let mut next = Some(node);
        while let Some(node) = next {
            if self.app.property(node, PropertyId::Visible)? == Value::Bool(false) {
                return Ok(false);
            }
            next = self.app.parent(node)?;
        }
        Ok(true)
    }

    fn frames(&self) -> Result<Vec<f64>, JsError> {
        let mut frames = Vec::with_capacity(self.nodes.len() * 4 + 2);
        let mut min_size = [0.0; 2];
        for (index, &node) in self.nodes.iter().enumerate() {
            let control = self.headless.control(node);
            let control = control.ok_or_else(|| JsError::new("no control"))?;
            if index == 0 {
                min_size = [control.min_size.width, control.min_size.height];
            }
            let frame = control.frame;
            frames.extend(if self.is_laid_out(node)? {
                [frame.x, frame.y, frame.width, frame.height]
            } else {
                [f64::NAN; 4]
            });
        }
        frames.extend(min_size);
        Ok(frames)
    }

    /// Frees the nodes: many trees are built in one page.
    fn close(self) -> Result<(), JsError> {
        self.app.destroy(self.nodes[0])?;
        self.headless.run()?;
        Ok(())
    }
}

fn build(
    app: &Application,
    headless: &Headless,
    tree: &Array,
    nodes: &mut Vec<NodeId>,
) -> Result<NodeId, JsError> {
    let kind = tree.get(0).as_string().unwrap_or_default();
    let kind = WidgetKind::ALL.iter().find(|k| k.name() == kind);
    let kind = *kind.ok_or_else(|| JsError::new("no such kind"))?;
    let node = app.create(kind)?;
    nodes.push(node);
    // An empty host has no size. This one holds what `compare.js` puts into
    // the browser's.
    if kind == WidgetKind::NativeHost {
        let natural = Size {
            width: 32.0,
            height: 32.0,
        };
        let content = StandIn {
            type_name: "box".to_owned(),
            min_width: natural.width,
            natural,
            takes_focus: false,
        };
        headless.attach(node, content)?;
    }
    let properties = Object::from(tree.get(1));
    for name in Object::keys(&properties).iter() {
        let value = Reflect::get(&properties, &name).unwrap_or_default();
        let name = name.as_string().unwrap_or_default();
        // The decoration of a control is the business of the stand-in in the
        // browser: the core sees a control with its natural size only.
        if name.starts_with("control_") {
            continue;
        }
        // A kind has each name once; "value" is a text or a number.
        let property = kind.properties().iter().find(|p| p.name() == name);
        let property = *property
            .ok_or_else(|| JsError::new(&format!("a {} has no property {name}", kind.name())))?;
        let value = convert(property, &value)
            .ok_or_else(|| JsError::new(&format!("a bad value of {name}: {value:?}")))?;
        app.set(node, property, value)?;
    }
    for child in tree.iter().skip(2) {
        let child = build(app, headless, &Array::from(&child), nodes)?;
        app.append(node, child)?;
    }
    Ok(node)
}

fn convert(property: PropertyId, value: &JsValue) -> Option<Value> {
    Some(match property.value_type() {
        ValueType::Bool => Value::Bool(value.as_bool()?),
        ValueType::F64 => Value::F64(value.as_f64()?),
        ValueType::String => Value::String(value.as_string()?),
        ValueType::Length => Value::Length(Length::px(value.as_f64()?).ok()?),
        // The width and height of a picture, whose header is all that counts here.
        ValueType::Bytes => {
            let sides = Array::from(value);
            let side = |index| Some((sides.get(index).as_f64()? as u32).to_be_bytes());
            let start = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR";
            let header = [
                &start[..],
                &side(0)?,
                &side(1)?,
                &[8, 2, 0, 0, 0, 0, 0, 0, 0],
            ];
            Value::Bytes(header.concat().into())
        }
        ValueType::Strings => {
            let texts = js_sys::Array::from(value);
            let texts = texts.iter().map(|text| text.as_string());
            Value::Strings(texts.collect::<Option<Vec<_>>>()?.into())
        }
        // It has nothing to do with the layout.
        ValueType::Node => return None,
        ValueType::Insets => {
            let sides = Array::from(value);
            let side = |index| sides.get(index).as_f64();
            Value::Insets(Insets::new(side(0)?, side(1)?, side(2)?, side(3)?).ok()?)
        }
        ValueType::Enum(_) => Value::Enum(match (property, value.as_string()?.as_str()) {
            (PropertyId::Align, "start") => EnumValue::Align(Align::Start),
            (PropertyId::Align, "center") => EnumValue::Align(Align::Center),
            (PropertyId::Align, "end") => EnumValue::Align(Align::End),
            (PropertyId::Align, "stretch") => EnumValue::Align(Align::Stretch),
            (PropertyId::AlignSelf, "auto") => EnumValue::AlignSelf(AlignSelf::Auto),
            (PropertyId::AlignSelf, "start") => EnumValue::AlignSelf(AlignSelf::Start),
            (PropertyId::AlignSelf, "center") => EnumValue::AlignSelf(AlignSelf::Center),
            (PropertyId::AlignSelf, "end") => EnumValue::AlignSelf(AlignSelf::End),
            (PropertyId::AlignSelf, "stretch") => EnumValue::AlignSelf(AlignSelf::Stretch),
            (PropertyId::Axis, "vertical") => EnumValue::ScrollAxis(ScrollAxis::Vertical),
            (PropertyId::Axis, "horizontal") => EnumValue::ScrollAxis(ScrollAxis::Horizontal),
            (PropertyId::Justify, "start") => EnumValue::Justify(Justify::Start),
            (PropertyId::Justify, "center") => EnumValue::Justify(Justify::Center),
            (PropertyId::Justify, "end") => EnumValue::Justify(Justify::End),
            (PropertyId::Justify, "space_between") => EnumValue::Justify(Justify::SpaceBetween),
            _ => return None,
        }),
    })
}
