//! What the tests of list.rs share between the two programs.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

use nativane_core::{
    Action, Align, Application, NodeId, PropertyId, RowSource, ScrollAxis, SignalId, UsageError,
    Value, WidgetKind,
};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;

use crate::common::scrolling::px;
use crate::support::{Ui, handled};

/// The nodes of a row: a Row with a Checkbox and another control.
#[derive(Clone, Copy, Debug)]
pub struct Nodes {
    pub row: NodeId,
    pub check: NodeId,
    pub other: NodeId,
}

struct Source {
    first: Rc<Cell<usize>>,
    kind: WidgetKind,
    align: Align,
    built: Rc<RefCell<Vec<(usize, Nodes)>>>,
}

impl RowSource for Source {
    fn build(&mut self, app: &Application, list: NodeId, place: usize, _: SignalId) -> bool {
        let number = place + self.first.get();
        let add = |parent, kind, set: &[(PropertyId, Value)]| {
            let node = app.create(kind).unwrap();
            for (property, value) in set {
                app.set(node, *property, value.clone()).unwrap();
            }
            handled(app.append(parent, node));
            node
        };
        let row = add(list, WidgetKind::Row, &[]);
        app.set(row, PropertyId::Align, self.align).unwrap();
        let name = format!("Task {number}");
        let check = add(
            row,
            WidgetKind::Checkbox,
            &[(PropertyId::Text, name.into())],
        );
        let other = add(row, self.kind, &[]);
        match self.kind {
            WidgetKind::Button => {
                app.set(other, PropertyId::Text, "Delete").unwrap();
            }
            WidgetKind::ScrollView => {
                // Wider than the view, and nothing that takes the focus.
                let long = format!("Long text {number} ").repeat(10);
                add(other, WidgetKind::Label, &[(PropertyId::Text, long.into())]);
                app.set(other, PropertyId::Axis, ScrollAxis::Horizontal)
                    .unwrap();
                app.set(other, PropertyId::Width, px(80.0)).unwrap();
            }
            WidgetKind::NativeHost => {
                // It is in no window again once the row goes, and stays until the test ends.
                let style = wm::WS_TABSTOP | wm::WS_BORDER;
                let field = nativane_win32::control("Edit", "", style, 80.0, 24.0).unwrap();
                nativane_win32::attach(app, other, field).unwrap();
            }
            WidgetKind::Select | WidgetKind::RadioGroup => {
                let options = Value::Strings(["One", "Two"].map(str::to_owned).to_vec().into());
                app.set(other, PropertyId::Options, options).unwrap();
            }
            WidgetKind::Tabs => {
                for name in ["One", "Two"] {
                    let tab = add(other, WidgetKind::Tab, &[(PropertyId::Text, name.into())]);
                    add(tab, WidgetKind::Label, &[(PropertyId::Text, name.into())]);
                }
            }
            _ => {}
        }
        let nodes = Nodes { row, check, other };
        self.built.borrow_mut().push((number, nodes));
        true
    }

    fn keys(&mut self, _: &Application, rows: Range<usize>) -> Vec<String> {
        let first = self.first.get();
        rows.map(|place| (place + first).to_string()).collect()
    }

    fn find(&mut self, _: &Application, keys: &[String]) -> Option<Vec<Option<usize>>> {
        let place = |key: &String| key.parse::<usize>().unwrap().checked_sub(self.first.get());
        Some(keys.iter().map(place).collect())
    }

    fn refused(&mut self, _: &Application, error: UsageError) {
        panic!("{error}");
    }
}

/// What a test knows about the records of a List.
pub struct Records {
    /// The number of the record at the first place.
    pub first: Rc<Cell<usize>>,
    built: Rc<RefCell<Vec<(usize, Nodes)>>>,
}

impl Records {
    /// The row of the record with this number that was built last.
    #[track_caller]
    pub fn row(&self, number: usize) -> Nodes {
        let built = self.built.borrow();
        let mut rows = built.iter().rev();
        rows.find(|(n, _)| *n == number).expect("the row").1
    }

    pub fn count_built(&self) -> usize {
        self.built.borrow().len()
    }
}

/// A List of 300 by 200 pixels with `count` records, and in each row a Checkbox and a
/// control of `kind`.
pub fn list_of(
    ui: &Ui,
    count: usize,
    height: f64,
    kind: WidgetKind,
    align: Align,
) -> (NodeId, Records) {
    let size = [
        (PropertyId::RowHeight, px(height)),
        (PropertyId::Height, px(200.0)),
        (PropertyId::Width, px(300.0)),
    ];
    let list = ui.node(WidgetKind::List, &size);
    (list, fill(&ui.app, list, count, kind, align))
}

/// Gives a List `count` records, and in each row a Checkbox and a control of `kind`.
pub fn fill(
    app: &Application,
    list: NodeId,
    count: usize,
    kind: WidgetKind,
    align: Align,
) -> Records {
    let (first, built): (Rc<Cell<usize>>, Rc<RefCell<_>>) = Default::default();
    let source = Source {
        first: Rc::clone(&first),
        kind,
        align,
        built: Rc::clone(&built),
    };
    app.set_list_records(list, count, source).unwrap();
    Records { first, built }
}

/// A Window with a Button, a List and a Button.
pub struct Scene {
    pub window: NodeId,
    pub before: NodeId,
    pub list: NodeId,
    pub after: NodeId,
    pub records: Records,
}

pub fn scene(ui: &Ui, count: usize, height: f64, kind: WidgetKind, align: Align) -> Scene {
    let before = ui.text(WidgetKind::Button, "Before");
    let after = ui.text(WidgetKind::Button, "After");
    let (list, records) = list_of(ui, count, height, kind, align);
    let (window, _) = ui.window(&[before, list, after]);
    ui.settle();
    Scene {
        window,
        before,
        list,
        after,
        records,
    }
}

impl Scene {
    #[track_caller]
    pub fn row(&self, number: usize) -> Nodes {
        self.records.row(number)
    }

    #[track_caller]
    pub fn scroll_to(&self, ui: &Ui, number: usize) {
        let action = Action::ScrollToKey(number.to_string());
        ui.app.perform(self.list, &action).unwrap();
        ui.settle();
    }
}
