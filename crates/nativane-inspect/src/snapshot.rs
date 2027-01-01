//! The tree at one moment: nodes in the order of the tree, with their paths
//! and issues.
//!
//! It is taken in two steps, because a platform may show a turn later than it
//! was run: [`Snapshot::take`] has what the application says and belongs right
//! after a turn, [`Snapshot::look`] adds what the platform shows of that.

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

use nativane_core::{
    Application, ImageFileError, NodeId, Observed, PropertyId, Rect, Value, ValueType, WidgetKind,
};

use crate::issues;
use crate::protocol::{
    Error, ErrorData, FoundIssue, Frame, Issue, Issues, Node, Part, Pixels, PropertyValue, Row,
    Rows, codes,
};

pub(crate) struct Snapshot {
    /// A node comes before its children.
    pub entries: Vec<Entry>,
    pub roots: Vec<usize>,
    /// The nodes with each id, apart from the empty one, in the order of the
    /// tree.
    ids: BTreeMap<String, Vec<usize>>,
    /// Those of `roots` that the platform has not drawn since the last change.
    outdated: Vec<usize>,
}

pub(crate) struct Entry {
    pub node: NodeId,
    pub kind: WidgetKind,
    /// The index of the root that a root was opened over.
    pub owner: Option<usize>,
    /// The type of the widget in a NativeHost, as the platform names it.
    pub content: Option<String>,
    /// What the application tells of the widget in a NativeHost.
    pub parts: nativane_core::Parts,
    pub children: Vec<usize>,
    context_menu: Option<usize>,
    /// `None` for what is in no context menu.
    pub place_in_context_menu: Option<InContextMenu>,
    pub id: String,
    /// What a Label names it, if it has no `accessible_label`.
    pub name: Option<String>,
    /// See [`Snapshot::path`].
    path: String,
    pub visible: bool,
    pub enabled: bool,
    /// `None` if the platform does not show the node, or before
    /// [`Snapshot::look`].
    pub observed: Option<Observed>,
    pub out_of_view: bool,
    /// The frame that the core has computed, if it does the layout.
    pub computed: Option<Rect>,
    /// Why an Image shows nothing.
    pub image_error: Option<ImageFileError>,
    pub issues: Vec<Issue>,
    pub properties: BTreeMap<String, PropertyValue>,
    /// Those in view, for a Table or a List.
    rows: Option<Rows>,
}

/// The most parts of one node in an answer.
const MAX_PARTS: usize = 1000;

/// What a node gets from above.
struct Above {
    /// The node's own path.
    path: String,
    visible: bool,
    enabled: bool,
    place_in_context_menu: Option<InContextMenu>,
}

/// What a node is in a context menu.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum InContextMenu {
    /// The Menu that belongs to another node.
    Itself,
    Entry,
}

impl Entry {
    /// The value of a string property; empty if the kind does not have it.
    pub fn text(&self, property: PropertyId) -> &str {
        // One that is left out has the default, which is empty.
        match self.properties.get(property.name()) {
            Some(PropertyValue::String(text)) => text,
            _ => "",
        }
    }

    /// Whether it is an Image with a file.
    pub(crate) fn has_file(&self) -> bool {
        let file = self.properties.get(PropertyId::Data.name());
        matches!(file, Some(PropertyValue::Bytes { bytes }) if *bytes > 0)
    }

    /// Whether it has `options`, at least one.
    pub(crate) fn has_options(&self) -> bool {
        let options = self.properties.get(PropertyId::Options.name());
        matches!(options, Some(PropertyValue::Strings(options)) if !options.is_empty())
    }
}

impl Snapshot {
    /// The tree without what the platform shows of it.
    pub fn take(app: &Application) -> Snapshot {
        let mut snapshot = Snapshot {
            entries: Vec::new(),
            roots: Vec::new(),
            ids: BTreeMap::new(),
            outdated: Vec::new(),
        };
        let roots = app.roots();
        let paths = root_paths(app, &roots);
        for (root, path) in roots.into_iter().zip(paths) {
            // An owner comes before what is over it.
            let owner = app.owner(root).ok().flatten();
            let owner = owner.and_then(|owner| snapshot.position(owner));
            let above = Above {
                path,
                visible: owner.is_none_or(|owner| snapshot.entries[owner].visible),
                enabled: true,
                place_in_context_menu: None,
            };
            let root = snapshot.add(app, root, above);
            if let Some(root) = root {
                snapshot.entries[root].owner = owner;
            }
            snapshot.roots.extend(root);
        }
        snapshot.refer(app);
        snapshot
    }

    /// Adds the properties whose value is a node, each as the path of that. One that is in
    /// no window has none.
    fn refer(&mut self, app: &Application) {
        for index in 0..self.entries.len() {
            let Entry { node, kind, .. } = self.entries[index];
            for property in kind.properties() {
                if property.value_type() == ValueType::Node
                    && let Ok(Value::Node(Some(other))) = app.property(node, *property)
                    && let Some(other) = self.position(other)
                {
                    let path = PropertyValue::String(self.path(other));
                    let properties = &mut self.entries[index].properties;
                    properties.insert(property.name().into(), path);
                }
            }
        }
    }

    /// A node and all that is reported with it.
    pub fn subtree(&self, index: usize) -> Vec<usize> {
        let mut found = vec![index];
        let mut next = 0;
        while let Some(entry) = found.get(next).map(|index| &self.entries[*index]) {
            found.extend(&entry.children);
            found.extend(entry.context_menu);
            next += 1;
        }
        found
    }

    /// Adds what the platform shows now, and the issues. The application is asked for
    /// the parts of the hosts among `reported`, the nodes that the answer tells of.
    pub fn look(&mut self, app: &Application, reported: &[usize]) {
        for &index in reported {
            let entry = &mut self.entries[index];
            if entry.kind == WidgetKind::NativeHost {
                entry.parts = app.parts(entry.node).ok().flatten().unwrap_or_default();
            }
        }
        for entry in &mut self.entries {
            entry.content = app.content_type(entry.node).ok().flatten();
            entry.observed = app.observe(entry.node).ok().flatten();
            entry.image_error = app.image_error(entry.node).ok().flatten();
            entry.out_of_view = app.is_out_of_view(entry.node) == Ok(true);
            entry.computed = app.computed_frame(entry.node).ok().flatten();
        }
        for index in 0..self.entries.len() {
            self.entries[index].rows = self.shown_rows(app, index);
        }
        let is_outdated = |root: &usize| app.is_current(self.entries[*root].node) == Ok(false);
        self.outdated = self.roots.iter().copied().filter(is_outdated).collect();
        issues::find(self);
    }

    /// The rows of a Table or a List that are in view, as the platform was told them.
    fn shown_rows(&self, app: &Application, index: usize) -> Option<Rows> {
        let entry = &self.entries[index];
        match entry.kind {
            WidgetKind::Table => shown_rows(app, entry.node),
            WidgetKind::List => {
                let (rows, view) = app.list_rows(entry.node).ok()?;
                let first = view.start;
                let shown = view.map(|place| self.list_row(app, entry.node, place, None));
                Some(Rows {
                    count: rows.count,
                    first,
                    shown: shown.collect(),
                })
            }
            _ => None,
        }
    }

    /// A row of a List, with this key if it is not built.
    fn list_row(&self, app: &Application, list: NodeId, place: usize, key: Option<String>) -> Row {
        let row = app.list_row(list, place).ok().flatten();
        let (known, node) = row.unwrap_or_default();
        let node = node.and_then(|node| self.position(node));
        Row {
            key: key.unwrap_or(known),
            node: node.map(|node| self.path(node)),
            ..Row::default()
        }
    }

    /// Any rows of a Table or a List, for which the application is asked now. `None` for
    /// another kind, or while the application answers another question.
    pub fn read_rows(&self, app: &Application, node: NodeId, wanted: Range<usize>) -> Option<Rows> {
        let known = app.table_rows(node).map(|(rows, _)| rows).ok();
        let count = match &known {
            Some(rows) => rows.count,
            None => app.list_rows(node).ok()?.0.count,
        };
        let first = wanted.start.min(count);
        let read = app.read_rows(node, wanted).ok()??;
        let shown = read
            .into_iter()
            .zip(first..)
            .map(|(row, place)| match &known {
                Some(rows) => Row {
                    key: row.key,
                    cells: row.cells,
                    selected: rows.is_selected(place),
                    node: None,
                },
                None => self.list_row(app, node, place, Some(row.key)),
            });
        Some(Rows {
            count,
            first,
            shown: shown.collect(),
        })
    }

    /// The index of a node, if it still exists.
    pub fn position(&self, node: NodeId) -> Option<usize> {
        self.entries.iter().position(|entry| entry.node == node)
    }

    /// The index of the root of a node.
    pub fn root(&self, index: usize) -> usize {
        // The nodes of a root lie between it and the next one.
        let before = self.roots.iter().rfind(|root| **root <= index);
        before.copied().unwrap_or(index)
    }

    /// Whether the frames of a node may be from before the last change.
    pub fn is_outdated(&self, index: usize) -> bool {
        self.outdated.contains(&self.root(index))
    }

    /// Adds a node with its subtree. A tree has at most
    /// [`nativane_core::MAX_DEPTH`] levels, so recursion is safe.
    fn add(&mut self, app: &Application, node: NodeId, above: Above) -> Option<usize> {
        let kind = app.kind(node).ok()?;
        let is_on = |property| app.property(node, property) != Ok(Value::Bool(false));
        let id = text(app, node, PropertyId::Id);
        let visible = above.visible && is_on(PropertyId::Visible);
        let enabled = above.enabled && is_on(PropertyId::Enabled);
        let index = self.entries.len();
        if !id.is_empty() {
            self.ids.entry(id.clone()).or_default().push(index);
        }
        self.entries.push(Entry {
            node,
            kind,
            content: None,
            parts: Default::default(),
            owner: None,
            children: Vec::new(),
            context_menu: None,
            place_in_context_menu: above.place_in_context_menu,
            id,
            name: name(app, node),
            path: above.path.clone(),
            visible,
            enabled,
            observed: None,
            out_of_view: false,
            computed: None,
            image_error: None,
            issues: Vec::new(),
            properties: properties(app, node, kind),
            rows: None,
        });
        // No child of the same kind can be next to it.
        if let Ok(Some(menu)) = app.context_menu(node) {
            let of_menu = Above {
                path: format!("{}/menu[0]", above.path),
                visible,
                enabled,
                place_in_context_menu: Some(InContextMenu::Itself),
            };
            self.entries[index].context_menu = self.add(app, menu, of_menu);
        }
        let in_context_menu = above.place_in_context_menu;
        let in_context_menu = in_context_menu.map(|_| InContextMenu::Entry);
        let children = app.children(node).unwrap_or_default();
        let segments = segments(app, &children);
        // The Tab of a hidden page is there, and what is on the page is not.
        let tabs = app.parent(node).ok().flatten();
        let page = tabs.filter(|_| kind == WidgetKind::Tab);
        let page = page.and_then(|tabs| app.shown_page(tabs).ok());
        let visible = visible && page.is_none_or(|page| page == Some(node));
        for (child, segment) in children.into_iter().zip(segments) {
            let below = Above {
                path: format!("{}/{segment}", above.path),
                visible,
                enabled,
                place_in_context_menu: in_context_menu,
            };
            let child = self.add(app, child, below);
            self.entries[index].children.extend(child);
        }
        Some(index)
    }

    /// The path of a node, which [`find`](Self::find) resolves to this node and
    /// no other. If it is also the id of another node, it starts with a slash,
    /// which marks a target that can only be a path.
    pub fn path(&self, index: usize) -> String {
        let path = &self.entries[index].path;
        let mut same_id = self.ids.get(path).into_iter().flatten();
        if same_id.any(|other| *other != index) {
            format!("/{path}")
        } else {
            path.clone()
        }
    }

    /// The ids that several nodes have.
    pub fn duplicates(&self) -> impl Iterator<Item = (&str, &[usize])> {
        let ids = self.ids.iter().filter(|(_, nodes)| nodes.len() > 1);
        ids.map(|(id, nodes)| (id.as_str(), nodes.as_slice()))
    }

    /// The node with this id or path.
    pub fn find(&self, target: &str) -> Result<usize, Error> {
        let (path, by_id) = match target.strip_prefix('/') {
            Some(path) => (path, None),
            None => (target, self.ids.get(target)),
        };
        let mut found = by_id.cloned().unwrap_or_default();
        let by_path = self.entries.iter().position(|entry| entry.path == path);
        if let Some(index) = by_path.filter(|index| !found.contains(index)) {
            found.push(index);
        }
        match found[..] {
            [index] => Ok(index),
            [] => Err(Error::new(
                codes::TARGET_NOT_FOUND,
                format!("no node has the id or path {target:?}; \"tree\" lists all nodes"),
            )),
            _ => Err(self.ambiguous(&format!("the target {target:?} fits"), &found)),
        }
    }

    pub fn ambiguous(&self, subject: &str, nodes: &[usize]) -> Error {
        let paths: Vec<_> = nodes.iter().map(|index| self.path(*index)).collect();
        Error {
            code: codes::TARGET_AMBIGUOUS,
            message: format!(
                "{subject} {} nodes, use the path of one: {}",
                paths.len(),
                paths.join(", ")
            ),
            data: Some(ErrorData {
                paths,
                ..ErrorData::default()
            }),
        }
    }

    /// The node with its subtree, for a message.
    pub fn report(&self, index: usize) -> Node {
        Node {
            outdated: self.is_outdated(index),
            ..self.report_below(index)
        }
    }

    fn report_below(&self, index: usize) -> Node {
        let entry = &self.entries[index];
        let observed = entry.observed.as_ref();
        let all = &entry.parts.parts;
        let parts = all.iter().take(MAX_PARTS).map(|part| Part {
            name: part.name.clone(),
            text: part.text.clone(),
            frame: frame(part.frame),
            window_frame: observed.map(|observed| {
                frame(Rect {
                    x: observed.window_frame.x + part.frame.x,
                    y: observed.window_frame.y + part.frame.y,
                    ..part.frame
                })
            }),
        });
        Node {
            id: entry.id.clone(),
            name: entry.name.clone(),
            path: self.path(index),
            kind: entry.kind.name().into(),
            content: entry.content.clone(),
            parts: parts.collect(),
            more_parts: all.len().saturating_sub(MAX_PARTS),
            owner: entry.owner.map(|owner| self.path(owner)),
            visible: entry.visible,
            enabled: entry.enabled,
            focused: observed.is_some_and(|observed| observed.focused),
            frame: observed.map(|observed| frame(observed.frame)),
            window_frame: observed.map(|observed| frame(observed.window_frame)),
            out_of_view: entry.out_of_view,
            properties: entry.properties.clone(),
            rows: entry.rows.clone(),
            issues: entry.issues.clone(),
            context_menu: entry
                .context_menu
                .map(|menu| Box::new(self.report_below(menu))),
            children: entry
                .children
                .iter()
                .map(|c| self.report_below(*c))
                .collect(),
            outdated: false,
        }
    }

    pub fn report_issues(&self) -> Issues {
        let entries = self.entries.iter().enumerate();
        let issues = entries.flat_map(|(index, entry)| {
            entry.issues.iter().map(move |issue| FoundIssue {
                id: entry.id.clone(),
                path: self.path(index),
                kind: entry.kind.name().into(),
                issue: issue.clone(),
            })
        });
        Issues {
            issues: issues.collect(),
            outdated: self.outdated.iter().map(|root| self.path(*root)).collect(),
        }
    }
}

/// The path of a root is its id. It gets a segment like any other node if it
/// has none, if another root has the same, or if the id could be confused with
/// a longer path or is not one printable word.
fn root_paths(app: &Application, roots: &[NodeId]) -> Vec<String> {
    let ids: Vec<_> = roots
        .iter()
        .map(|root| text(app, *root, PropertyId::Id))
        .collect();
    let is_usable = |id: &&String| {
        let is_plain = |c: char| !c.is_whitespace() && !c.is_control() && !"/[]\"".contains(c);
        !id.is_empty()
            && id.chars().all(is_plain)
            && ids.iter().filter(|other| other == id).count() == 1
    };
    let segments = segments(app, roots).into_iter();
    segments
        .zip(&ids)
        .map(|(segment, id)| Some(id).filter(is_usable).cloned().unwrap_or(segment))
        .collect()
}

/// `kind[n]` for each of these siblings, where n counts those of its kind.
fn segments(app: &Application, siblings: &[NodeId]) -> Vec<String> {
    let mut counts = HashMap::new();
    let kinds = siblings.iter().filter_map(|node| app.kind(*node).ok());
    let segments = kinds.map(|kind| {
        let count = counts.entry(kind).or_insert(0_usize);
        let mut segment = String::new();
        for (index, letter) in kind.name().chars().enumerate() {
            if letter.is_uppercase() && index > 0 {
                segment.push('_');
            }
            segment.extend(letter.to_lowercase());
        }
        segment.push_str(&format!("[{count}]"));
        *count += 1;
        segment
    });
    segments.collect()
}

/// The rows of a Table that are in view, as the platform was told them.
fn shown_rows(app: &Application, node: NodeId) -> Option<Rows> {
    let (rows, view) = app.table_rows(node).ok()?;
    let shown = view.clone().map(|place| {
        let row = rows.get(place);
        Row {
            key: row.map(|row| row.key.clone()).unwrap_or_default(),
            cells: row.map(|row| row.cells.clone()).unwrap_or_default(),
            selected: rows.is_selected(place),
            node: None,
        }
    });
    Some(Rows {
        count: rows.count,
        first: view.start,
        shown: shown.collect(),
    })
}

/// The value of a string property; empty if the kind does not have it.
fn text(app: &Application, node: NodeId, property: PropertyId) -> String {
    match app.property(node, property) {
        Ok(Value::String(text)) => text,
        _ => String::new(),
    }
}

fn properties(
    app: &Application,
    node: NodeId,
    kind: WidgetKind,
) -> BTreeMap<String, PropertyValue> {
    let is_edited = |property| {
        let mut events = kind.events().iter();
        // The buttons of a Message are what the user has to know of it, also "OK".
        property == PropertyId::Confirm || events.any(|event| event.property == Some(property))
    };
    let own = kind.properties().iter().filter(|p| **p != PropertyId::Id);
    own.filter_map(|property| {
        let value = app.property(node, *property).ok()?;
        let is_told = value != property.default_value() || is_edited(*property);
        let is_told = is_told && property.value_type() != ValueType::Node;
        is_told.then(|| (property.name().into(), value.into()))
    })
    .collect()
}

/// What a Label names a node.
fn name(app: &Application, node: NodeId) -> Option<String> {
    let is_own = !text(app, node, PropertyId::AccessibleLabel).is_empty();
    let name = app.name(node).ok().filter(|_| !is_own)?;
    (!name.is_empty()).then_some(name)
}

impl From<Value> for PropertyValue {
    /// As a message shows the value. That of a node is its path, which only
    /// [`Snapshot::refer`] knows.
    fn from(value: Value) -> Self {
        match value {
            Value::Bool(value) => PropertyValue::Bool(value),
            Value::F64(value) => PropertyValue::Number(value),
            Value::String(value) => PropertyValue::String(value),
            Value::Length(length) => length.as_px().map_or_else(
                || PropertyValue::String("auto".into()),
                PropertyValue::Number,
            ),
            Value::Insets(sides) => PropertyValue::Insets(
                [sides.top(), sides.right(), sides.bottom(), sides.left()].map(Pixels),
            ),
            Value::Strings(texts) => PropertyValue::Strings(texts.to_vec()),
            Value::Bytes(file) => PropertyValue::Bytes { bytes: file.len() },
            Value::Node(_) => PropertyValue::String(String::new()),
            Value::Enum(value) => PropertyValue::String(value.name().into()),
        }
    }
}

pub(crate) fn frame(rect: Rect) -> Frame {
    Frame {
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
    }
}
