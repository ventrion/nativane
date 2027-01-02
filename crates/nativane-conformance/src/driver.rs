//! What a check can do: operate the application like a user, and compare what
//! the inspection reports.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt::Display;
use std::time::{Duration, Instant};

use nativane::untyped::{
    Capability, PropertyId, ScrollAxis, Value, ValueType, WITHOUT_CONTEXT_MENUS, WidgetKind,
};
use nativane_inspect::protocol::{
    ActionKind, ActionParams, ActionResult, Argument, Call, Defect, Error, Frame, Issue, Issues,
    Node, NodeParams, PropertyValue, Refusal, Row, Rows, Screenshot, ScreenshotParams, Tree, codes,
};
use serde_json::json;

use crate::Log;
use crate::coverage::{Coverage, is_unfinished};

/// How many pixels a frame may be off.
const TOLERANCE: f64 = 1.0;

/// The way to an application under test.
pub trait Transport {
    /// Sends a request and returns the result as JSON.
    fn call(&mut self, call: Call) -> Result<String, CallError>;

    /// Waits until the application has ended by itself. The error says what
    /// happened instead.
    fn wait_for_end(&mut self) -> Result<(), String>;

    /// What the application has printed so far.
    fn output(&self) -> String;
}

/// Why there is no result.
#[derive(Debug)]
pub enum CallError {
    /// The application has answered with an error.
    Refused(Error),
    /// There is no answer: what has happened to the application.
    Lost(String),
}

/// The application under test, for a check. Every method panics if something is
/// not as expected, and the message says what.
///
/// A target is an id or a path, as in the inspection.
pub struct Driver {
    transport: Box<dyn Transport>,
    patience: Duration,
    backend: String,
    capabilities: Vec<String>,
    /// The kind of every id seen so far.
    kinds: BTreeMap<String, String>,
    /// How many lines of the [`Log`] have been compared.
    lines_read: usize,
    /// The issues that are there on purpose.
    issues: Vec<String>,
    /// Whether the issues of the interface are not compared at all.
    ignores_issues: bool,
    /// The lines of the output that are there on purpose.
    printed: Vec<String>,
    has_ended: bool,
    coverage: Coverage,
}

impl Driver {
    /// A driver for an application that has just started, which must have this
    /// backend. An answer counts at once, except one that says that the platform
    /// has not drawn the last change yet. That happens on a machine so busy that
    /// a picture takes longer than an answer waits for it, so the driver then
    /// asks again for as long as `patience`.
    #[track_caller]
    pub fn new(transport: Box<dyn Transport>, backend: &str, patience: Duration) -> Driver {
        let mut driver = Driver {
            transport,
            patience,
            backend: backend.into(),
            capabilities: Vec::new(),
            kinds: BTreeMap::new(),
            lines_read: 0,
            issues: Vec::new(),
            ignores_issues: false,
            printed: Vec::new(),
            has_ended: false,
            coverage: Coverage::default(),
        };
        let tree = driver.tree();
        driver.expect_equal("the backend", &tree.backend, &backend.to_owned());
        driver.capabilities = tree.capabilities;
        driver
    }

    /// The names of the capabilities that the backend reports.
    pub fn capabilities(&self) -> &[String] {
        &self.capabilities
    }

    /// Whether the backend reports this capability. A scenario that makes no
    /// sense without it says so in `needs` instead.
    pub fn has(&self, capability: Capability) -> bool {
        self.capabilities
            .iter()
            .any(|name| name == capability.name())
    }

    /// Whether the backend does not have the kind with this name yet.
    pub fn lacks(&self, kind: &str) -> bool {
        let kind = WidgetKind::ALL.iter().find(|one| one.name() == kind);
        kind.is_some_and(|kind| is_unfinished(*kind, &self.backend))
    }

    /// The first kind in the interface that the backend does not have yet, or that it opens
    /// no context menus, if there is one. Then the scenario is left out.
    pub fn unfinished(&mut self) -> Option<&'static str> {
        let tree = self.tree();
        let mut waiting: Vec<&Node> = tree.roots.iter().collect();
        while let Some(node) = waiting.pop() {
            if self.lacks(&node.kind) {
                let kind = WidgetKind::ALL.iter().find(|kind| kind.name() == node.kind);
                return kind.map(|kind| kind.name());
            }
            let is_without = WITHOUT_CONTEXT_MENUS.contains(&self.backend.as_str());
            if node.context_menu.is_some() && is_without {
                return Some("context menu");
            }
            waiting.extend(&node.children);
        }
        None
    }

    // ---------------------------------------------------------- actions -----

    /// Clicks on a node. `events` are the lines that this adds to the
    /// [`Log`], exactly and in order; the same goes for every action.
    #[track_caller]
    pub fn click(&mut self, target: &str, events: &[&str]) {
        self.act(target, ActionKind::Click, None, events);
    }

    /// Presses a button of a Message: `confirm`, `reject` or `cancel`.
    #[track_caller]
    pub fn answer(&mut self, target: &str, button: &str, events: &[&str]) {
        let value = Argument::String(button.into());
        self.act(target, ActionKind::Click, Some(value), events);
    }

    /// Expects that a Message has these buttons and no other.
    #[track_caller]
    pub fn expect_buttons(&mut self, target: &str, buttons: &[&str]) {
        let call = action_call(target, ActionKind::Click, None);
        let Err(error) = self.request(call) else {
            self.fail(format!("{target} was answered without a button"));
        };
        let names: Vec<_> = buttons.iter().map(|name| format!("{name:?}")).collect();
        if !error
            .message
            .ends_with(&format!("has {}", names.join(", ")))
        {
            self.fail(format!("expected {buttons:?} in {target}, got: {error}"));
        }
    }

    /// Changes a check mark to the other state.
    #[track_caller]
    pub fn toggle(&mut self, target: &str, events: &[&str]) {
        self.act(target, ActionKind::Toggle, None, events);
    }

    /// Replaces the content of a text input.
    #[track_caller]
    pub fn set_value(&mut self, target: &str, value: &str, events: &[&str]) {
        let value = Argument::String(value.into());
        self.act(target, ActionKind::SetValue, Some(value), events);
    }

    /// Selects the records with these keys in a Table, and no others.
    #[track_caller]
    pub fn select(&mut self, target: &str, keys: &[&str], events: &[&str]) {
        let value = keys_argument(keys);
        self.act(target, ActionKind::SetValue, Some(value), events);
    }

    /// Expects that a Table refuses to select these keys, and selects as before.
    #[track_caller]
    pub fn refuse_keys(&mut self, target: &str, keys: &[&str]) {
        let call = action_call(target, ActionKind::SetValue, Some(keys_argument(keys)));
        self.expect_failed(&format!("set_value {keys:?} on {target}"), call);
    }

    /// Scrolls a Table to the record with this key, and expects that its row is in
    /// view then.
    #[track_caller]
    pub fn scroll_to_key(&mut self, target: &str, key: &str) {
        let value = Argument::String(key.into());
        self.act(target, ActionKind::ScrollTo, Some(value), &[]);
        self.expect_key_in_view(target, key);
    }

    /// Expects that the row of the record with this key is in view in a Table.
    #[track_caller]
    pub fn expect_key_in_view(&mut self, target: &str, key: &str) {
        let (_, view) = self.view(target);
        let is_key = |line: &String| {
            line.split('|')
                .next()
                .is_some_and(|k| k.trim_start_matches('*') == key)
        };
        if !view.iter().any(is_key) {
            self.fail(format!("{key} in {target}: in view are {view:?}"));
        }
    }

    /// Expects that a Table refuses to scroll to a key that no record has.
    #[track_caller]
    pub fn refuse_scroll_to_key(&mut self, target: &str, key: &str) {
        let value = Some(Argument::String(key.into()));
        let call = action_call(target, ActionKind::ScrollTo, value);
        self.expect_failed(&format!("scroll_to {key:?} on {target}"), call);
    }

    /// Moves a slider to a number.
    #[track_caller]
    pub fn set_number(&mut self, target: &str, number: f64, events: &[&str]) {
        let value = Argument::Number(number);
        self.act(target, ActionKind::SetValue, Some(value), events);
    }

    /// Expects that a slider refuses to be moved to a number, and stays.
    #[track_caller]
    pub fn refuse_number(&mut self, target: &str, number: f64) {
        let value = Some(Argument::Number(number));
        let call = action_call(target, ActionKind::SetValue, value);
        self.expect_failed(&format!("set_value {number} on {target}"), call);
    }

    /// Expects that the control cannot do what a request asks.
    #[track_caller]
    fn expect_failed(&mut self, what: &str, call: Call) {
        self.expect_refusal(what, call, Refusal::Failed, &[]);
    }

    /// Clicks on a part of the widget in a host.
    #[track_caller]
    pub fn click_part(&mut self, target: &str, part: &str, events: &[&str]) {
        let value = Argument::String(part.into());
        self.act(target, ActionKind::Click, Some(value), events);
    }

    /// Expects that a click on a part is refused for this reason, and does nothing.
    #[track_caller]
    pub fn refuse_part(&mut self, target: &str, part: &str, reason: Refusal) {
        let value = Some(Argument::String(part.into()));
        let call = action_call(target, ActionKind::Click, value);
        self.expect_refusal(&format!("click {part} on {target}"), call, reason, &[]);
    }

    /// Expects that the pointer or keys are refused for this reason, and nothing happens.
    #[track_caller]
    pub fn refuse_input(&mut self, target: &str, action: ActionKind, value: &str, reason: Refusal) {
        let call = action_call(target, action, Some(Argument::String(value.into())));
        self.expect_refusal(&format!("{} on {target}", action.name()), call, reason, &[]);
    }

    /// Expects that the application is asked for a value of a widget and does not take it,
    /// and that the answer tells which one the widget still has.
    #[track_caller]
    pub fn leave_value(&mut self, target: &str, value: &str, events: &[&str]) {
        let argument = Some(Argument::String(value.into()));
        let call = action_call(target, ActionKind::SetValue, argument);
        let result: ActionResult = self.call(call);
        if result.value_unchanged.is_none() {
            self.fail(format!(
                "set_value {value} on {target}: the answer does not say that the value is unchanged"
            ));
        }
        self.expect_caused(events);
    }

    /// Expects that a host has these parts: name, text, and how far each is from the left
    /// edge of the host.
    #[track_caller]
    pub fn expect_parts(&mut self, target: &str, parts: &[(&str, &str, f64)]) {
        let node = self.node(target);
        let from_left = |frame: &Frame| {
            let host = node.window_frame.unwrap_or_default();
            (frame.x - host.x).round()
        };
        let told: Vec<_> = node
            .parts
            .iter()
            .map(|part| {
                let at = part.window_frame.as_ref().map_or(-1.0, from_left);
                (part.name.as_str(), part.text.as_str(), at)
            })
            .collect();
        self.expect_equal(&format!("parts of {target}"), &told, &parts.to_vec());
    }

    #[track_caller]
    fn expect_refusal(&mut self, what: &str, call: Call, expected: Refusal, events: &[&str]) {
        let error = match self.request(call) {
            Ok(_) => self.fail(format!("{what}: it was performed")),
            Err(error) => error,
        };
        let reason = error.data.as_ref().and_then(|data| data.reason);
        if reason != Some(expected) {
            self.fail(format!("{what}: expected {expected:?}, got {error}"));
        }
        self.expect_caused(events);
    }

    /// Confirms the content of a text input.
    #[track_caller]
    pub fn submit(&mut self, target: &str, events: &[&str]) {
        self.act(target, ActionKind::Submit, None, events);
    }

    /// Gives a node the keyboard focus, and expects that it has it then.
    #[track_caller]
    pub fn focus(&mut self, target: &str, events: &[&str]) {
        self.act(target, ActionKind::Focus, None, events);
        self.expect_focused(target, true);
    }

    /// Scrolls until a node is in view, and expects that it is.
    #[track_caller]
    pub fn scroll_to(&mut self, target: &str) {
        self.act(target, ActionKind::ScrollTo, None, &[]);
        self.expect_in_view(target, true);
    }

    /// Asks a window to close, like its close button. Another window has to be
    /// left, or this one has to stay open; see [`close_last`](Self::close_last).
    #[track_caller]
    pub fn close(&mut self, target: &str, events: &[&str]) {
        self.act(target, ActionKind::Close, None, events);
    }

    /// Resizes a window like dragging its border, to `400x300`, `400x` or
    /// `x300`. Which size it gets shows in its frame.
    #[track_caller]
    pub fn resize(&mut self, target: &str, size: &str) {
        let value = Some(Argument::String(size.into()));
        self.act(target, ActionKind::Resize, value, &[]);
    }

    /// Closes the last window, and expects that the application ends with it.
    /// Nothing is left then that could tell of events.
    #[track_caller]
    pub fn close_last(&mut self, target: &str) {
        self.act_to_end(target, ActionKind::Close, None);
    }

    #[track_caller]
    fn act_to_end(&mut self, target: &str, action: ActionKind, value: Option<Argument>) {
        let result = self.perform(target, action, value);
        if let Some(node) = result.node {
            self.fail(format!("{} is still there after the end", node.path));
        }
        self.has_ended = true;
        if let Err(instead) = self.transport.wait_for_end() {
            self.fail(format!("the application should end, but {instead}"));
        }
    }

    /// Clicks on a node whose handler closes the last window, and expects that
    /// the application ends with it.
    #[track_caller]
    pub fn click_to_end(&mut self, target: &str) {
        self.act_to_end(target, ActionKind::Click, None);
    }

    /// Presses the button of a Message whose handler closes the last window.
    #[track_caller]
    pub fn answer_to_end(&mut self, target: &str, button: &str) {
        let value = Argument::String(button.into());
        self.act_to_end(target, ActionKind::Click, Some(value));
    }

    /// The same with a path for an OpenDialog or a SaveDialog.
    #[track_caller]
    pub fn set_value_to_end(&mut self, target: &str, value: &str) {
        let value = Argument::String(value.into());
        self.act_to_end(target, ActionKind::SetValue, Some(value));
    }

    /// Expects that an action is refused for this reason, and does nothing.
    #[track_caller]
    pub fn expect_refused(&mut self, target: &str, action: ActionKind, reason: Refusal) {
        let what = format!("{} on {target}", action.name());
        let value = match action {
            // A number that no slider allows by default, so that one that is
            // refused for no other reason is refused for its limits.
            ActionKind::SetValue if self.node(target).kind == WidgetKind::Slider.name() => {
                Some(Argument::Number(1000.0))
            }
            ActionKind::SetValue => Some(Argument::String("refused".into())),
            ActionKind::Resize => Some(Argument::String("400x300".into())),
            _ => None,
        };
        let error = match self.request(action_call(target, action, value)) {
            Ok(_) => self.fail(format!("{what}: expected {reason:?}, but it was performed")),
            Err(error) => error,
        };
        let actual = error.data.as_ref().and_then(|data| data.reason);
        if actual != Some(reason) {
            self.fail(format!("{what}: expected {reason:?}, got: {error}"));
        }
        self.expect_events(&[]);
    }

    #[track_caller]
    fn act(&mut self, target: &str, action: ActionKind, value: Option<Argument>, events: &[&str]) {
        self.perform(target, action, value);
        self.expect_caused(events);
    }

    /// Expects these events, and records that they were caused.
    #[track_caller]
    fn expect_caused(&mut self, events: &[&str]) {
        for line in self.expect_events(events) {
            let (id, event) = line.split_once('.').unwrap_or_default();
            let event = event.split(':').next().unwrap_or_default();
            match self.kinds.get(id) {
                Some(kind) => self.coverage.event(kind, event),
                None => self.fail(format!("the log has {line:?}, but no node has this id")),
            }
        }
    }

    /// Performs an action, which must succeed.
    #[track_caller]
    fn perform(
        &mut self,
        target: &str,
        action: ActionKind,
        value: Option<Argument>,
    ) -> ActionResult {
        let kind = self.node(target).kind;
        let result: ActionResult = self.call(action_call(target, action, value));
        if let Some(error) = &result.turn_error {
            self.fail(format!("{} on {target}: {error}", action.name()));
        }
        self.coverage.action(&kind, action);
        result
    }

    /// Compares the new lines of the log, and returns them.
    #[track_caller]
    fn expect_events(&mut self, expected: &[&str]) -> Vec<String> {
        let log = self.tree().roots.iter().find_map(find_log);
        let lines: Vec<String> = log.iter().flat_map(|l| l.lines().map(Into::into)).collect();
        let new = lines.get(self.lines_read..).unwrap_or_default().to_vec();
        self.lines_read = lines.len().max(self.lines_read);
        self.expect_equal(
            "the events",
            &new,
            &expected.iter().map(ToString::to_string).collect(),
        );
        new
    }

    // ------------------------------------------------------- comparisons -----

    /// Expects the value of a node's own property.
    ///
    /// The value is the one the core has. That the platform follows it shows
    /// only in its effect, which a scenario compares as well where the
    /// inspection reports one.
    #[track_caller]
    pub fn expect(&mut self, target: &str, property: PropertyId, value: impl Into<Value>) {
        let node = self.node(target);
        let mut kinds = WidgetKind::ALL.iter();
        let has_property = kinds
            .find(|kind| kind.name() == node.kind)
            .is_some_and(|kind| kind.has_property(property));
        if !has_property {
            self.fail(format!("a {} has no {}", node.kind, property.name()));
        }
        let default = PropertyValue::from(property.default_value());
        let actual = match property {
            // Not among the others in a message.
            PropertyId::Id => PropertyValue::String(node.id),
            _ => node
                .properties
                .get(property.name())
                .unwrap_or(&default)
                .clone(),
        };
        let what = format!("{} of {target}", property.name());
        self.expect_equal(&what, &actual, &value.into().into());
        if actual != default {
            self.coverage.property(&node.kind, property.name());
            if let (ValueType::Enum(_), PropertyValue::String(value)) =
                (property.value_type(), &actual)
            {
                self.coverage.value(property, value);
            }
        }
    }

    /// Expects that a node and everything it is in is visible, or not. Only one
    /// that is has a frame.
    #[track_caller]
    pub fn expect_shown(&mut self, target: &str, is_shown: bool) {
        let node = self.node(target);
        self.expect_equal(&format!("visible of {target}"), &node.visible, &is_shown);
        let has_frame = node.frame.is_some() && node.window_frame.is_some();
        self.expect_equal(&format!("{target} has a frame"), &has_frame, &is_shown);
    }

    /// Expects that a node is visible and has no frame: a Tab whose page is not shown.
    #[track_caller]
    pub fn expect_without_frame(&mut self, target: &str) {
        let node = self.node(target);
        self.expect_equal(&format!("visible of {target}"), &node.visible, &true);
        self.expect_equal(&format!("frame of {target}"), &node.frame, &None);
        self.expect_equal(
            &format!("window_frame of {target}"),
            &node.window_frame,
            &None,
        );
    }

    /// Expects that a node is shown, and that some of it is in view, or that the
    /// user would have to scroll to it.
    #[track_caller]
    pub fn expect_in_view(&mut self, target: &str, is_in_view: bool) {
        self.expect_shown(target, true);
        let actual = !self.node(target).out_of_view;
        self.expect_equal(&format!("{target} is in view"), &actual, &is_in_view);
    }

    /// Expects that a node and everything it is in is enabled, or not.
    #[track_caller]
    pub fn expect_enabled(&mut self, target: &str, is_enabled: bool) {
        let enabled = self.node(target).enabled;
        self.expect_equal(&format!("enabled of {target}"), &enabled, &is_enabled);
    }

    /// Expects that a node has the keyboard focus, or not.
    #[track_caller]
    pub fn expect_focused(&mut self, target: &str, is_focused: bool) {
        let focused = self.node(target).focused;
        self.expect_equal(&format!("focused of {target}"), &focused, &is_focused);
    }

    /// Expects that no node has the keyboard focus.
    #[track_caller]
    pub fn expect_nobody_focused(&mut self) {
        fn collect(nodes: &[Node], focused: &mut Vec<String>) {
            for node in nodes {
                if node.focused {
                    focused.push(node.path.clone());
                }
                collect(&node.children, focused);
            }
        }
        let mut focused = Vec::new();
        collect(&self.tree().roots, &mut focused);
        self.expect_equal("the nodes with the focus", &focused, &Vec::new());
    }

    /// Expects what a Label calls a node, or nothing if none does, or if the node has an
    /// `accessible_label` of its own.
    #[track_caller]
    pub fn expect_name(&mut self, target: &str, name: &str) {
        let found = self.node(target).name.unwrap_or_default();
        self.expect_equal(&format!("the name of {target}"), &found, &name.to_owned());
    }

    /// Expects that a NativeHost has a widget, or not. Its type is the
    /// platform's own business.
    #[track_caller]
    pub fn expect_content(&mut self, target: &str, has_content: bool) {
        let content = self.node(target).content;
        let is_named = content.is_some_and(|name| !name.is_empty());
        self.expect_equal(&format!("{target} has content"), &is_named, &has_content);
    }

    /// Expects that a NativeHost has a widget of this type, as the platform
    /// names it, so that one widget can be told from another.
    #[track_caller]
    pub fn expect_content_type(&mut self, target: &str, name: &str) {
        let content = self.node(target).content.unwrap_or_default();
        let what = format!("the content of {target}");
        self.expect_equal(&what, &content, &name.to_owned());
    }

    /// Expects that a node is of this kind and has exactly these properties: its
    /// own values that differ from the default, and those that the user edits.
    /// The id is not among them, as `target` is one.
    #[track_caller]
    pub fn expect_node(
        &mut self,
        target: &str,
        kind: &str,
        properties: &BTreeMap<String, PropertyValue>,
    ) {
        let node = self.node(target);
        self.expect_equal(&format!("kind of {target}"), &node.kind, &kind.to_owned());
        self.expect_equal(
            &format!("properties of {target}"),
            &node.properties,
            properties,
        );
        self.record(&node);
    }

    // ------------------------------------------------------------- rows -----

    /// The place of the first row in view of a Table, and the rows in view, each as
    /// `key|text|text`, with a `*` before the key of a selected one. How many there
    /// are depends on the platform.
    #[track_caller]
    pub fn view(&mut self, target: &str) -> (usize, Vec<String>) {
        let rows = self.rows(target, None);
        (rows.first, rows.shown.iter().map(row_line).collect())
    }

    /// Expects that the rows in view of a Table begin with these, the first of them
    /// at the place `first`.
    #[track_caller]
    pub fn expect_view(&mut self, target: &str, first: usize, rows: &[&str]) {
        let (place, mut view) = self.view(target);
        view.truncate(rows.len());
        let found = (place, view);
        let expected = (first, rows.iter().map(ToString::to_string).collect());
        self.expect_equal(&format!("the view of {target}"), &found, &expected);
    }

    /// Expects how many rows a Table has, and these at the places from `first` on,
    /// whether they are in view or not.
    #[track_caller]
    pub fn expect_rows(&mut self, target: &str, count: usize, first: usize, rows: &[&str]) {
        let last = first + rows.len().max(1) - 1;
        let found = self.rows(target, Some(format!("{first}-{last}")));
        let shown = found.shown.iter().take(rows.len()).map(row_line);
        let found = (found.count, shown.collect::<Vec<_>>());
        let expected = (count, rows.iter().map(ToString::to_string).collect());
        let what = format!("the rows of {target} from {first}");
        self.expect_equal(&what, &found, &expected);
    }

    #[track_caller]
    fn rows(&mut self, target: &str, range: Option<String>) -> Rows {
        let node = self.node_with_rows(target, range);
        match node.rows {
            Some(rows) => rows,
            None => self.fail(format!("{target} has no rows")),
        }
    }

    /// Expects the children of a node, by their ids, in this order.
    #[track_caller]
    pub fn expect_children(&mut self, target: &str, ids: &[&str]) {
        let children = self.node(target).children;
        let found: Vec<String> = children.into_iter().map(|child| child.id).collect();
        let expected = ids.iter().map(ToString::to_string).collect();
        self.expect_equal(&format!("the children of {target}"), &found, &expected);
    }

    /// The `text` of a node, for a check that cannot say all of it.
    #[track_caller]
    pub fn text(&mut self, target: &str) -> String {
        let node = self.node(target);
        self.record(&node);
        match node.properties.get(PropertyId::Text.name()) {
            Some(PropertyValue::String(text)) => text.clone(),
            _ => String::new(),
        }
    }

    /// Waits until a node has this `text`, for work that another thread has
    /// handed over, which nothing else tells of. Gives up after the patience of
    /// this driver.
    #[track_caller]
    pub fn wait_for_text(&mut self, target: &str, text: &str) {
        let deadline = Instant::now() + self.patience;
        loop {
            let found = self.text(target);
            if found == text {
                return;
            }
            if Instant::now() >= deadline {
                let patience = self.patience;
                self.fail(format!(
                    "text of {target}: still {found:?} after {patience:?}, not {text:?}"
                ));
            }
            std::thread::yield_now();
        }
    }

    /// Expects one line in what the application has printed that `is_meant`
    /// picks. It is no error then, also if it starts with `nativane`.
    #[track_caller]
    pub fn expect_printed(&mut self, what: &str, is_meant: impl Fn(&str) -> bool) {
        let output = self.transport.output();
        let lines: Vec<_> = output.lines().filter(|line| is_meant(line)).collect();
        match lines[..] {
            [line] => self.printed.push(line.to_owned()),
            _ => self.fail(format!("{what}: expected one printed line, got {lines:?}")),
        }
    }

    /// Records the properties of a node that have been read.
    fn record(&mut self, node: &Node) {
        for (name, value) in &node.properties {
            let property = WidgetKind::ALL
                .iter()
                .find(|kind| kind.name() == node.kind)
                .and_then(|kind| kind.properties().iter().find(|p| p.name() == name));
            let Some(property) = property else {
                continue;
            };
            if *value == PropertyValue::from(property.default_value()) {
                continue;
            }
            self.coverage.property(&node.kind, name);
            if let (ValueType::Enum(_), PropertyValue::String(value)) =
                (property.value_type(), value)
            {
                self.coverage.value(*property, value);
            }
        }
    }

    /// Expects that no node has this id or path.
    #[track_caller]
    pub fn expect_gone(&mut self, target: &str) {
        let node = NodeParams {
            target: target.into(),
            rows: None,
        };
        match self.request(Call::Node(node)) {
            Err(error) if error.code == codes::TARGET_NOT_FOUND => {}
            Err(error) => self.fail(format!("{target} should be gone, but: {error}")),
            Ok(_) => self.fail(format!("{target} should be gone, but is there")),
        }
    }

    /// Expects a picture of a node: a PNG that has the shape of the node, at
    /// its size or larger. No pixel is compared.
    #[track_caller]
    pub fn expect_screenshot(&mut self, target: &str) {
        self.expect_picture(target, target);
    }

    /// The same for a node of which the ScrollView `view` shows only a part.
    #[track_caller]
    pub fn expect_screenshot_in(&mut self, target: &str, view: &str) {
        self.expect_picture(target, view);
    }

    /// Expects that there is no picture of a node that is out of view.
    #[track_caller]
    pub fn expect_no_screenshot(&mut self, target: &str) {
        let params = ScreenshotParams {
            target: Some(target.into()),
        };
        match self.request(Call::Screenshot(params)) {
            Ok(_) => self.fail(format!("there is a picture of {target}")),
            Err(error) => {
                let reason = error.data.as_ref().and_then(|data| data.reason);
                self.expect_equal("the reason", &reason, &Some(Refusal::Failed));
            }
        }
    }

    #[track_caller]
    fn expect_picture(&mut self, target: &str, view: &str) {
        let params = ScreenshotParams {
            target: Some(target.into()),
        };
        let picture: Screenshot = self.look(Call::Screenshot(params), |picture: &Screenshot| {
            picture.outdated
        });
        let Some([width, height]) = png_size(&picture.png) else {
            self.fail(format!("screenshot of {target}: not a PNG"));
        };
        self.expect_layout(|at| {
            // Of a node in a ScrollView, the part in view.
            let shown = at.shown(target, view);
            let scale = width / shown.width;
            at.at_least(&format!("scale of the picture of {target}"), scale, 1.0);
            let expected = shown.height * scale;
            at.equal(
                &format!("height of the picture of {target}"),
                height,
                expected,
            );
        });
    }

    /// Expects these issues and no others, each as `<id or path>: <type>`, in
    /// the order of the tree. Without this call a scenario must end without
    /// any.
    #[track_caller]
    pub fn expect_issues(&mut self, expected: &[&str]) {
        self.issues = expected.iter().map(ToString::to_string).collect();
        self.compare_issues();
    }

    #[track_caller]
    fn compare_issues(&mut self) {
        let found = self.look(Call::Issues, |found: &Issues| !found.outdated.is_empty());
        let lines = found.issues.iter();
        let lines = lines.map(|found| issue_line(&found.id, &found.path, &found.issue));
        let lines: Vec<_> = lines.collect();
        if lines != self.issues {
            let messages = found.issues.iter().map(|f| f.issue.message.as_str());
            self.fail(format!(
                "the issues: expected {}, got {}\n  {}",
                json!(self.issues),
                json!(lines),
                messages.collect::<Vec<_>>().join("\n  ")
            ));
        }
    }

    /// Leaves the issues of the interface unchecked: for a scenario that sets
    /// values to read them, whatever they look like.
    pub fn ignore_issues(&mut self) {
        self.ignores_issues = true;
    }

    /// Compares frames: `relations` is called with those of one moment, that
    /// after the last action. An unexpected `frame_mismatch` is a difference as
    /// well: with it, the frames could fit by accident.
    #[track_caller]
    pub fn expect_layout(&mut self, relations: impl Fn(&Layout)) {
        let layout = Layout::new(&self.tree(), &self.issues);
        relations(&layout);
        let differences = layout.differences.take();
        if !differences.is_empty() {
            self.fail(format!(
                "the layout:\n  {}\nthe frames in the window:\n{}",
                differences.join("\n  "),
                layout.describe()
            ));
        }
    }

    // --------------------------------------------------------------- end -----

    /// Ends the scenario: whatever it has not mentioned must be in order.
    /// Returns what it covers.
    #[track_caller]
    pub fn finish(mut self) -> Coverage {
        if !self.has_ended {
            self.expect_events(&[]);
            if !self.ignores_issues {
                self.compare_issues();
            }
        }
        // The platform's libraries may print what they like.
        let output = self.transport.output();
        let is_ours = |line: &&str| {
            line.starts_with("nativane") && !self.printed.iter().any(|expected| expected == line)
        };
        if let Some(line) = output.lines().find(is_ours) {
            self.fail(format!("the application reports an error: {line}"));
        }
        self.coverage
    }

    // ---------------------------------------------------------- requests -----

    /// A node with its subtree.
    #[track_caller]
    fn node(&mut self, target: &str) -> Node {
        self.node_with_rows(target, None)
    }

    /// The same, with these rows of a Table instead of those in view.
    #[track_caller]
    fn node_with_rows(&mut self, target: &str, rows: Option<String>) -> Node {
        let params = NodeParams {
            target: target.into(),
            rows,
        };
        let node = self.look(Call::Node(params), |node: &Node| node.outdated);
        self.learn(&node);
        if node.id == target {
            self.coverage.property(&node.kind, PropertyId::Id.name());
        }
        node
    }

    #[track_caller]
    fn tree(&mut self) -> Tree {
        let is_outdated = |tree: &Tree| tree.roots.iter().any(|root| root.outdated);
        let tree = self.look(Call::Tree, is_outdated);
        tree.roots.iter().for_each(|root| self.learn(root));
        tree
    }

    fn learn(&mut self, node: &Node) {
        self.kinds.insert(node.id.clone(), node.kind.clone());
        node.children.iter().for_each(|child| self.learn(child));
    }

    /// Asks for something that the platform shows, see [`new`](Self::new).
    #[track_caller]
    fn look<T: serde::de::DeserializeOwned>(
        &mut self,
        call: Call,
        is_outdated: impl Fn(&T) -> bool,
    ) -> T {
        let deadline = Instant::now() + self.patience;
        loop {
            let answer = self.call(call.clone());
            if !is_outdated(&answer) {
                return answer;
            }
            if Instant::now() >= deadline {
                let patience = self.patience;
                self.fail(format!("the platform has not drawn it in {patience:?}"));
            }
        }
    }

    #[track_caller]
    fn call<T: serde::de::DeserializeOwned>(&mut self, call: Call) -> T {
        let result = match self.request(call) {
            Ok(result) => result,
            Err(error) => self.fail(error),
        };
        match serde_json::from_str(&result) {
            Ok(result) => result,
            Err(error) => self.fail(format!("the answer is not as expected: {error}")),
        }
    }

    #[track_caller]
    fn request(&mut self, call: Call) -> Result<String, Error> {
        match self.transport.call(call) {
            Ok(result) => Ok(result),
            Err(CallError::Refused(error)) => Err(error),
            Err(CallError::Lost(reason)) => self.fail(reason),
        }
    }

    #[track_caller]
    fn expect_equal<T: PartialEq + serde::Serialize>(&self, what: &str, actual: &T, expected: &T) {
        if actual != expected {
            let (expected, actual) = (json!(expected), json!(actual));
            self.fail(format!("{what}: expected {expected}, got {actual}"));
        }
    }

    #[track_caller]
    fn fail(&self, difference: impl Display) -> ! {
        let output = self.transport.output();
        match output.trim() {
            "" => panic!("{difference}"),
            output => panic!("{difference}\nthe application has printed:\n{output}"),
        }
    }
}

/// The width and height that a PNG file says it has.
fn png_size(png: &[u8]) -> Option<[f64; 2]> {
    let header = png.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
    // The first chunk: its length, its name, the width and the height.
    let (name, sizes) = header.get(4..16)?.split_at(4);
    let number = |bytes: &[u8]| Some(f64::from(u32::from_be_bytes(bytes.try_into().ok()?)));
    let size = [number(&sizes[..4])?, number(&sizes[4..])?];
    (name == b"IHDR" && size.iter().all(|side| *side >= 1.0)).then_some(size)
}

/// How a check names an issue.
fn issue_line(id: &str, path: &str, issue: &Issue) -> String {
    let target = if id.is_empty() { path } else { id };
    let defect = json!(issue.defect);
    format!("{target}: {}", defect["type"].as_str().unwrap_or("?"))
}

fn action_call(target: &str, action: ActionKind, value: Option<Argument>) -> Call {
    Call::Action(ActionParams::new(target, action, value))
}

fn keys_argument(keys: &[&str]) -> Argument {
    Argument::Strings(keys.iter().map(ToString::to_string).collect())
}

/// `key|text|text`, with a `*` before the key of a selected row.
fn row_line(row: &Row) -> String {
    let mark = if row.selected { "*" } else { "" };
    let mut line = format!("{mark}{}", row.key);
    for cell in &row.cells {
        line.push('|');
        line.push_str(cell);
    }
    line
}

/// The text of the [`Log`] in a subtree.
fn find_log(node: &Node) -> Option<String> {
    match node.properties.get(PropertyId::Text.name()) {
        Some(PropertyValue::String(text)) if node.id == Log::ID => Some(text.clone()),
        _ => node.children.iter().find_map(find_log),
    }
}

/// The frames of one moment, all in the coordinates of the window. Nodes are
/// named by id or path. Every comparison has a tolerance of one pixel.
pub struct Layout {
    /// In the order of the tree.
    order: Vec<String>,
    frames: BTreeMap<String, Frame>,
    differences: RefCell<Vec<String>>,
}

impl Layout {
    /// `expected` are the issues that are there on purpose.
    fn new(tree: &Tree, expected: &[String]) -> Layout {
        let mut layout = Layout {
            order: Vec::new(),
            frames: BTreeMap::new(),
            differences: RefCell::default(),
        };
        for root in &tree.roots {
            layout.add(root, Frame::default(), None, expected);
        }
        layout
    }

    /// Adds a subtree. The two frames of each node have to agree, except for how
    /// far a ScrollView or a List around it is scrolled, on this axis: 0 for x and 1 for y.
    fn add(&mut self, node: &Node, parent: Frame, scrolls: Option<usize>, expected: &[String]) {
        let (Some(frame), Some(in_window)) = (node.frame, node.window_frame) else {
            return;
        };
        let name = if node.id.is_empty() {
            &node.path
        } else {
            &node.id
        };
        for issue in &node.issues {
            let is_expected = expected.contains(&issue_line(&node.id, &node.path, issue));
            if matches!(issue.defect, Defect::FrameMismatch { .. }) && !is_expected {
                self.differ(format!("{name}: {}", issue.message));
            }
        }
        self.order.push(name.clone());
        for name in [&node.path, name] {
            self.frames.insert(name.clone(), in_window);
        }
        let summed = [
            parent.x + frame.x,
            parent.y + frame.y,
            frame.width,
            frame.height,
        ];
        let sides = ["x", "y", "width", "height"].into_iter().zip(summed);
        for (index, ((side, summed), actual)) in sides.zip(numbers(in_window)).enumerate() {
            let what = format!("{side} of {name} in the window, by the frames of its parents");
            if scrolls == Some(index) {
                self.at_least(&what, summed, actual);
            } else {
                self.equal(&what, actual, summed);
            }
        }
        let views = [WidgetKind::ScrollView.name(), WidgetKind::List.name()];
        let scrolls = views.contains(&&*node.kind).then(|| {
            let axis = node.properties.get(PropertyId::Axis.name());
            let sideways = PropertyValue::String(ScrollAxis::Horizontal.name().into());
            usize::from(axis != Some(&sideways))
        });
        for child in &node.children {
            self.add(child, in_window, scrolls, expected);
        }
    }

    fn describe(&self) -> String {
        let lines = self.order.iter().filter_map(|name| {
            let [x, y, width, height] = numbers(*self.frames.get(name)?);
            Some(format!("  {name}: {x},{y} {width}x{height}"))
        });
        lines.collect::<Vec<_>>().join("\n")
    }

    /// NaN, which is equal to nothing, if the node is not shown.
    fn frame(&self, target: &str) -> Frame {
        self.frames.get(target).copied().unwrap_or_else(|| {
            self.differ(format!("{target} is not shown"));
            Frame {
                x: f64::NAN,
                y: f64::NAN,
                width: f64::NAN,
                height: f64::NAN,
            }
        })
    }

    /// The part of a node that lies in another one.
    fn shown(&self, target: &str, view: &str) -> Frame {
        let (node, view) = (self.frame(target), self.frame(view));
        let (x, y) = (node.x.max(view.x), node.y.max(view.y));
        Frame {
            x,
            y,
            width: (node.x + node.width).min(view.x + view.width) - x,
            height: (node.y + node.height).min(view.y + view.height) - y,
        }
    }

    fn differ(&self, difference: String) {
        let mut differences = self.differences.borrow_mut();
        if !differences.contains(&difference) {
            differences.push(difference);
        }
    }

    /// The left edge of a node.
    pub fn left(&self, target: &str) -> f64 {
        self.frame(target).x
    }

    /// The top edge of a node.
    pub fn top(&self, target: &str) -> f64 {
        self.frame(target).y
    }

    /// The right edge of a node.
    pub fn right(&self, target: &str) -> f64 {
        let frame = self.frame(target);
        frame.x + frame.width
    }

    /// The bottom edge of a node.
    pub fn bottom(&self, target: &str) -> f64 {
        let frame = self.frame(target);
        frame.y + frame.height
    }

    /// The width of a node.
    pub fn width(&self, target: &str) -> f64 {
        self.frame(target).width
    }

    /// The height of a node.
    pub fn height(&self, target: &str) -> f64 {
        self.frame(target).height
    }

    /// `what` is `expected`.
    pub fn equal(&self, what: &str, actual: f64, expected: f64) {
        let is_unknown = actual.is_nan() || expected.is_nan();
        if !is_unknown && (actual - expected).abs() > TOLERANCE {
            self.differ(format!("{what}: expected {expected}, got {actual}"));
        }
    }

    /// `what` is at least `least`.
    pub fn at_least(&self, what: &str, actual: f64, least: f64) {
        if actual < least - TOLERANCE {
            self.differ(format!("{what}: expected at least {least}, got {actual}"));
        }
    }

    /// A node has this width and height.
    pub fn size(&self, target: &str, [width, height]: [f64; 2]) {
        self.equal(&format!("width of {target}"), self.width(target), width);
        self.equal(&format!("height of {target}"), self.height(target), height);
    }

    /// A node does not stick out of another one.
    pub fn inside(&self, target: &str, outer: &str) {
        let (inner, around) = (self.frame(target), self.frame(outer));
        let distances = [
            ("left", inner.x - around.x),
            ("top", inner.y - around.y),
            ("right", around.x + around.width - inner.x - inner.width),
            ("bottom", around.y + around.height - inner.y - inner.height),
        ];
        for (side, distance) in distances {
            if distance < -TOLERANCE {
                let amount = -distance;
                self.differ(format!(
                    "{target} sticks out of {outer} at the {side} by {amount}"
                ));
            }
        }
    }
}

fn numbers(frame: Frame) -> [f64; 4] {
    [frame.x, frame.y, frame.width, frame.height]
}
