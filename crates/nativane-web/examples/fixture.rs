//! The application the browser tests drive: a tree that JavaScript builds
//! through the core's API, with handlers that write down what happens.

// The functions of `Fixture` are the core's, one for one.
#![allow(missing_docs)]

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use nativane_core::{
    Action, Align, AlignSelf, Answer, Application, EnumValue, EventKind, ImageFit, Insets, Justify,
    Length, NodeId, PropertyId, RecordSource, RowSource, ScrollAxis, SignalId, SortOrder,
    TextAlign, TextStyle, UsageError, Value, ValueType, WidgetKind,
};
use nativane_web::Mounted;
use wasm_bindgen::prelude::*;
use web_sys::Element;

type Log = Rc<RefCell<Vec<String>>>;

/// A mounted application and what it reported.
#[wasm_bindgen]
pub struct Fixture {
    mounted: Mounted,
    log: Log,
    posted: Arc<AtomicUsize>,
}

#[wasm_bindgen]
impl Fixture {
    /// Mounts an application with a Window into the element or the body.
    #[wasm_bindgen(constructor)]
    pub fn new(element: Option<Element>) -> Result<Fixture, JsError> {
        let mounted = nativane_web::mount(element.as_ref(), |_| Ok(()))?;
        let log = Log::default();
        let errors = Rc::clone(&log);
        mounted.on_error(move |error| errors.borrow_mut().push(format!("error {error}")));
        Ok(Fixture {
            mounted,
            log,
            posted: Arc::default(),
        })
    }

    pub fn create(&self, kind: &str) -> Result<f64, JsError> {
        let kind = WidgetKind::ALL.iter().find(|k| k.name() == kind);
        let kind = *kind.ok_or_else(|| JsError::new("no such kind"))?;
        Ok(number(self.app()?.create(kind)?))
    }

    pub fn set(&self, node: f64, property: &str, value: JsValue) -> Result<(), JsError> {
        let property = property_named(property, &value)?;
        let value = convert(property, &value).ok_or_else(|| JsError::new("a bad value"))?;
        Ok(self.app()?.set(id(node)?, property, value)?)
    }

    pub fn append(&self, parent: f64, child: f64) -> Result<(), JsError> {
        Ok(self.app()?.append(id(parent)?, id(child)?)?)
    }

    pub fn insert(&self, parent: f64, child: f64, index: usize) -> Result<(), JsError> {
        Ok(self.app()?.insert(id(parent)?, id(child)?, index)?)
    }

    pub fn detach(&self, node: f64) -> Result<(), JsError> {
        Ok(self.app()?.detach(id(node)?)?)
    }

    pub fn destroy(&self, node: f64) -> Result<(), JsError> {
        Ok(self.app()?.destroy(id(node)?)?)
    }

    pub fn open(&self, node: f64, owner: f64) -> Result<(), JsError> {
        Ok(self.app()?.open(id(node)?, id(owner)?)?)
    }

    pub fn close(&self, node: f64) -> Result<(), JsError> {
        Ok(self.app()?.close(id(node)?)?)
    }

    /// Registers a handler that writes down the event and then does `then`.
    pub fn on(&self, node: f64, event: &str, then: Option<String>) -> Result<(), JsError> {
        let event_kind = EventKind::ALL.iter().find(|k| k.name() == event);
        let event_kind = *event_kind.ok_or_else(|| JsError::new("no such event"))?;
        let (app, mounted, log) = (self.app()?, self.mounted.clone(), Rc::clone(&self.log));
        let node = id(node)?;
        let name = event.to_owned();
        let handled = app.clone();
        app.set_handler(node, event_kind, move |event| {
            let value = match &event.value {
                Some(Value::String(text)) => format!(" {text}"),
                Some(Value::Bool(on)) => format!(" {on}"),
                Some(Value::F64(number)) => format!(" {number}"),
                // Of a long selection the ends, and how long it is.
                Some(Value::Strings(keys)) if keys.len() > 5 => {
                    let last = keys.last().map_or("", |key| key);
                    format!(" {}..{last} ({})", keys[0], keys.len())
                }
                Some(Value::Strings(keys)) => format!(" {}", keys.join(",")),
                _ => String::new(),
            };
            let line = format!("{name} {}{value}", number(event.node));
            log.borrow_mut().push(line);
            let result = match then.as_deref() {
                Some("uppercase") => match &event.value {
                    Some(Value::String(text)) => {
                        handled.set(event.node, PropertyId::Value, text.to_uppercase())
                    }
                    _ => Ok(()),
                },
                Some(edit @ ("digits" | "thousands")) => match &event.value {
                    Some(Value::String(text)) => {
                        let mut digits: String =
                            text.chars().filter(char::is_ascii_digit).collect();
                        if edit == "thousands" {
                            for at in (1..digits.len()).rev().skip(2).step_by(3) {
                                digits.insert(at, ',');
                            }
                        }
                        handled.set(event.node, PropertyId::Value, digits)
                    }
                    _ => Ok(()),
                },
                Some("write-back") => match event.value.clone() {
                    Some(value @ Value::F64(_)) => {
                        handled.set(event.node, PropertyId::Number, value)
                    }
                    Some(value @ Value::Strings(_)) => {
                        handled.set(event.node, PropertyId::Selection, value)
                    }
                    Some(value) => handled.set(event.node, PropertyId::Value, value),
                    None => Ok(()),
                },
                Some("at-most-50") => match event.value {
                    Some(Value::F64(value)) => {
                        handled.set(event.node, PropertyId::Number, value.min(50.0))
                    }
                    _ => Ok(()),
                },
                Some("destroy") => handled.destroy(event.node),
                Some("unmount") => {
                    mounted.unmount();
                    Ok(())
                }
                _ => Ok(()),
            };
            if let Err(error) = result {
                log.borrow_mut().push(format!("error {error}"));
            }
        })?;
        Ok(())
    }

    /// Registers a handler that calls a function.
    pub fn on_call(&self, node: f64, event: &str, call: js_sys::Function) -> Result<(), JsError> {
        let event = EventKind::ALL.iter().find(|k| k.name() == event);
        let event = *event.ok_or_else(|| JsError::new("no such event"))?;
        self.app()?.set_handler(id(node)?, event, move |_| {
            let _ = call.call0(&JsValue::NULL);
        })?;
        Ok(())
    }

    pub fn copy_text(&self, text: &str) -> Result<(), JsError> {
        Ok(self.app()?.copy_text(text)?)
    }

    /// Writes the text to the log as JSON, so that nothing in it is lost.
    pub fn paste_text(&self) -> Result<(), JsError> {
        let log = Rc::clone(&self.log);
        let paste = move |text: String| {
            let text = js_sys::JSON::stringify(&text.into());
            let text = text.map(String::from).unwrap_or_default();
            log.borrow_mut().push(format!("pasted {text}"));
        };
        Ok(self.app()?.paste_text(paste)?)
    }

    /// Puts an element into a NativeHost.
    pub fn focus(&self, node: f64) -> Result<(), JsError> {
        Ok(self.app()?.focus(id(node)?)?)
    }

    pub fn scroll_into_view(&self, node: f64) -> Result<(), JsError> {
        Ok(self.app()?.scroll_into_view(id(node)?)?)
    }

    pub fn is_out_of_view(&self, node: f64) -> Result<bool, JsError> {
        Ok(self.app()?.is_out_of_view(id(node)?)?)
    }

    pub fn attach(&self, node: f64, element: &Element) -> Result<(), JsError> {
        Ok(nativane_web::attach(&self.app()?, id(node)?, element)?)
    }

    /// Takes the element out of a NativeHost.
    pub fn detach_content(&self, node: f64) -> Result<Option<Element>, JsError> {
        Ok(nativane_web::detach(&self.app()?, id(node)?)?)
    }

    pub fn content_type(&self, node: f64) -> Result<Option<String>, JsError> {
        Ok(self.app()?.content_type(id(node)?)?)
    }

    /// What was reported since the last call.
    pub fn log(&self) -> Vec<String> {
        std::mem::take(&mut self.log.borrow_mut())
    }

    /// The frame, the frame in the window and the content size, then 1 for
    /// the focus; empty if the node is not shown.
    pub fn observe(&self, node: f64) -> Result<Vec<f64>, JsError> {
        let observed = self.app()?.observe(id(node)?)?;
        Ok(observed.map_or_else(Vec::new, |o| {
            let (f, w, c) = (o.frame, o.window_frame, o.content_size);
            let focused = f64::from(u8::from(o.focused));
            vec![
                f.x, f.y, f.width, f.height, w.x, w.y, w.width, w.height, c.width, c.height,
                focused,
            ]
        }))
    }

    /// Gives a Table records. The record n has the key `kn`, and the texts that `cells`
    /// returns for n. It is at the place n; with `order` the record at a place is the one
    /// that `order` returns for it, so that records can move as they do when sorted.
    pub fn records(
        &self,
        table: f64,
        count: usize,
        cells: js_sys::Function,
        order: Option<js_sys::Function>,
    ) -> Result<(), JsError> {
        let records = Numbered { cells, order };
        Ok(self.app()?.set_records(id(table)?, count, records)?)
    }

    /// Gives a List records, with keys and places as `records` has them. `build` is called
    /// with n and the List, and puts the row of the record n into that.
    pub fn list_records(
        &self,
        list: f64,
        count: usize,
        build: js_sys::Function,
        order: Option<js_sys::Function>,
    ) -> Result<(), JsError> {
        let rows = Rows {
            build,
            records: Numbered {
                cells: js_sys::Function::default(),
                order,
            },
            log: Rc::clone(&self.log),
        };
        Ok(self.app()?.set_list_records(id(list)?, count, rows)?)
    }

    pub fn reset_records(&self, table: f64, count: usize) -> Result<(), JsError> {
        Ok(self.app()?.reset_records(id(table)?, count)?)
    }

    pub fn update_record(&self, table: f64, index: usize) -> Result<(), JsError> {
        Ok(self.app()?.update_record(id(table)?, index)?)
    }

    /// `"ok"` or the error.
    pub fn perform(&self, node: f64, action: &str, value: JsValue) -> String {
        let action = match action {
            "click" => Action::Click,
            "toggle" => Action::Toggle,
            "set_value" => Action::SetValue(match value.as_f64() {
                Some(number) => Value::F64(number),
                None => value.as_string().unwrap_or_default().into(),
            }),
            "answer" => {
                let name = value.as_string().unwrap_or_default();
                let answer = Answer::ALL.into_iter().find(|a| a.name() == name);
                let Some(answer) = answer else {
                    return "no such answer".to_owned();
                };
                Action::Answer(answer)
            }
            "select" => Action::SetValue(match convert(PropertyId::Selection, &value) {
                Some(keys) => keys,
                None => return "no list".to_owned(),
            }),
            "submit" => Action::Submit,
            "scroll_to_key" => Action::ScrollToKey(value.as_string().unwrap_or_default()),
            "focus" => Action::Focus,
            "scroll_to" => Action::ScrollTo,
            "close" => Action::Close,
            _ => return "no such action".to_owned(),
        };
        let result = self
            .app()
            .and_then(|app| Ok(app.perform(id(node)?, &action)?));
        match result {
            Ok(()) => "ok".to_owned(),
            Err(error) => JsValue::from(error)
                .dyn_ref::<js_sys::Error>()
                .map_or_else(String::new, |e| e.message().into()),
        }
    }

    /// A callback that posts itself until it has run 200 times.
    pub fn post_repeatedly(&self) -> Result<(), JsError> {
        fn again(app: &Application, count: Arc<AtomicUsize>) {
            if count.fetch_add(1, Ordering::SeqCst) < 199 {
                let _ = app.poster().post(move |app| again(app, count));
            }
        }
        let count = Arc::clone(&self.posted);
        let _ = self.app()?.poster().post(move |app| again(app, count));
        Ok(())
    }

    /// Posts 150 callbacks, each with a batch of its own that has to wait until an
    /// effect has created another one.
    pub fn post_batches(&self, parent: f64) -> Result<(), JsError> {
        let parent = id(parent)?;
        for _ in 0..150 {
            let count = Arc::clone(&self.posted);
            let fill = move |app: &Application| {
                for _ in 0..50 {
                    let _ = app
                        .create(WidgetKind::Label)
                        .and_then(|label| app.append(parent, label));
                }
                let _ = app.create_effect(parent, &[], move |app| {
                    let count = Arc::clone(&count);
                    let count = move |_: &Application| {
                        count.fetch_add(1, Ordering::SeqCst);
                    };
                    let _ = app.create_effect(parent, &[], count);
                });
            };
            let _ = self.app()?.poster().post(fill);
        }
        Ok(())
    }

    pub fn posted(&self) -> usize {
        self.posted.load(Ordering::SeqCst)
    }

    /// An effect that changes what it depends on, so no turn settles.
    pub fn never_settle(&self) -> Result<(), JsError> {
        let app = self.app()?;
        let source = app.create_source()?;
        let changed = app.clone();
        let window = app.roots().first().copied();
        let window = window.ok_or_else(|| JsError::new("no window"))?;
        app.create_effect(window, &[source], move |_| {
            let _ = changed.source_changed(source);
        })?;
        Ok(())
    }

    pub fn finished(&self) -> bool {
        self.mounted.application().is_none()
    }

    pub fn unmount(&self) {
        self.mounted.unmount();
    }
}

/// Records that JavaScript makes the texts of.
struct Numbered {
    cells: js_sys::Function,
    order: Option<js_sys::Function>,
}

impl Numbered {
    /// Which record is at this place.
    fn record(&self, place: usize) -> usize {
        let order = self.order.as_ref();
        let record =
            order.and_then(|order| order.call1(&JsValue::NULL, &(place as f64).into()).ok());
        record
            .and_then(|record| record.as_f64())
            .map_or(place, |record| record as usize)
    }
}

impl RecordSource for Numbered {
    fn cells(&mut self, _: &Application, rows: Range<usize>, columns: usize) -> Vec<String> {
        let texts = rows.flat_map(|row| {
            let record = self.record(row) as f64;
            let texts = self.cells.call1(&JsValue::NULL, &record.into());
            let texts = js_sys::Array::from(&texts.unwrap_or_default());
            (0..columns).map(move |column| texts.get(column as u32).as_string().unwrap_or_default())
        });
        texts.collect()
    }

    fn keys(&mut self, _: &Application, rows: Range<usize>) -> Vec<String> {
        rows.map(|row| format!("k{}", self.record(row))).collect()
    }

    fn find(&mut self, _: &Application, keys: &[String]) -> Option<Vec<Option<usize>>> {
        // In another order the core has to search itself.
        if self.order.is_some() {
            return None;
        }
        let place = |key: &String| key.strip_prefix('k')?.parse().ok();
        Some(keys.iter().map(place).collect())
    }
}

/// The rows of a List, which JavaScript builds.
struct Rows {
    build: js_sys::Function,
    records: Numbered,
    log: Log,
}

impl RowSource for Rows {
    fn build(&mut self, _: &Application, list: NodeId, place: usize, _: SignalId) -> bool {
        let record = self.records.record(place) as f64;
        let list = number(list);
        let built = self
            .build
            .call2(&JsValue::NULL, &record.into(), &list.into());
        if let Err(error) = &built {
            self.log.borrow_mut().push(format!("row failed {error:?}"));
        }
        built.is_ok()
    }

    fn keys(&mut self, app: &Application, rows: Range<usize>) -> Vec<String> {
        self.records.keys(app, rows)
    }

    fn find(&mut self, app: &Application, keys: &[String]) -> Option<Vec<Option<usize>>> {
        self.records.find(app, keys)
    }

    fn refused(&mut self, _: &Application, error: UsageError) {
        self.log.borrow_mut().push(format!("refused {error}"));
    }
}

impl Fixture {
    fn app(&self) -> Result<Application, JsError> {
        let app = self.mounted.application();
        app.ok_or_else(|| JsError::new("unmounted"))
    }
}

fn number(node: NodeId) -> f64 {
    node.to_u64().get() as f64
}

fn id(number: f64) -> Result<NodeId, JsError> {
    NodeId::from_u64(number as u64).ok_or_else(|| JsError::new("no node"))
}

/// The property of that name. Two have the name "value", a text and a number,
/// which `value` tells apart.
fn property_named(name: &str, value: &JsValue) -> Result<PropertyId, JsError> {
    let mut named = PropertyId::ALL.iter().filter(|p| p.name() == name);
    let first = named.next();
    let is_number = value.as_f64().is_some();
    let property = named
        .find(|p| (p.value_type() == ValueType::F64) == is_number)
        .or(first);
    property
        .copied()
        .ok_or_else(|| JsError::new("no such property"))
}

fn convert(property: PropertyId, value: &JsValue) -> Option<Value> {
    Some(match property.value_type() {
        ValueType::Bool => Value::Bool(value.as_bool()?),
        ValueType::F64 => Value::F64(value.as_f64()?),
        ValueType::String => Value::String(value.as_string()?),
        ValueType::Length => match value.as_f64() {
            Some(pixels) => Value::Length(Length::px(pixels).ok()?),
            None => Value::Length(Length::AUTO),
        },
        ValueType::Bytes => Value::Bytes(js_sys::Uint8Array::new(value).to_vec().into()),
        ValueType::Strings => {
            let texts = js_sys::Array::from(value);
            let texts = texts.iter().map(|text| text.as_string());
            Value::Strings(texts.collect::<Option<Vec<_>>>()?.into())
        }
        ValueType::Node => Value::Node(NodeId::from_u64(value.as_f64()? as u64)),
        ValueType::Insets => {
            let sides = js_sys::Array::from(value);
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
            (PropertyId::Fit, "contain") => EnumValue::ImageFit(ImageFit::Contain),
            (PropertyId::Fit, "cover") => EnumValue::ImageFit(ImageFit::Cover),
            (PropertyId::Fit, "fill") => EnumValue::ImageFit(ImageFit::Fill),
            (PropertyId::Style, "body") => EnumValue::TextStyle(TextStyle::Body),
            (PropertyId::Style, "heading") => EnumValue::TextStyle(TextStyle::Heading),
            (PropertyId::Style, "title") => EnumValue::TextStyle(TextStyle::Title),
            (PropertyId::Axis, "vertical") => EnumValue::ScrollAxis(ScrollAxis::Vertical),
            (PropertyId::Axis, "horizontal") => EnumValue::ScrollAxis(ScrollAxis::Horizontal),
            (PropertyId::Justify, "start") => EnumValue::Justify(Justify::Start),
            (PropertyId::Justify, "center") => EnumValue::Justify(Justify::Center),
            (PropertyId::Justify, "end") => EnumValue::Justify(Justify::End),
            (PropertyId::Justify, "space_between") => EnumValue::Justify(Justify::SpaceBetween),
            (PropertyId::TextAlign, "start") => EnumValue::TextAlign(TextAlign::Start),
            (PropertyId::TextAlign, "center") => EnumValue::TextAlign(TextAlign::Center),
            (PropertyId::TextAlign, "end") => EnumValue::TextAlign(TextAlign::End),
            (PropertyId::Sort, "none") => EnumValue::SortOrder(SortOrder::None),
            (PropertyId::Sort, "ascending") => EnumValue::SortOrder(SortOrder::Ascending),
            (PropertyId::Sort, "descending") => EnumValue::SortOrder(SortOrder::Descending),
            _ => return None,
        }),
    })
}
