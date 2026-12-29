//! Which page Tabs show, what is on the others, and how large they are.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

use nativane_core::{
    Action, ActionError, Application, EventKind, NodeId, PropertyId, RecordSource, RowSource,
    SignalId, UsageError, Value, WidgetKind,
};

use crate::support::{Ui, length, px, text};

const FRAME: f64 = 2.0;
const ROW: f64 = 30.0;

fn key(key: &str) -> (PropertyId, Value) {
    (PropertyId::Key, key.into())
}

fn value(ui: &Ui, node: NodeId) -> String {
    match ui.app.property(node, PropertyId::Value) {
        Ok(Value::String(text)) => text,
        other => panic!("{other:?}"),
    }
}

fn shown(ui: &Ui, tabs: NodeId) -> Option<NodeId> {
    ui.headless.control(tabs).unwrap().page
}

/// Tabs in a Column, with a page of this text and a TextInput for each name.
fn tabs(ui: &Ui, names: &[&str]) -> (NodeId, Vec<(NodeId, NodeId)>) {
    let window = ui.window(400.0, 300.0);
    let column = ui.add(window, WidgetKind::Column, &[]);
    let tabs = ui.add(column, WidgetKind::Tabs, &[]);
    let pages = names.iter().map(|name| {
        let tab = ui.add(tabs, WidgetKind::Tab, &[text(name)]);
        (tab, ui.add(tab, WidgetKind::TextInput, &[]))
    });
    (tabs, pages.collect())
}

fn changes(ui: &Ui, tabs: NodeId) -> Rc<RefCell<Vec<Value>>> {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let heard = Rc::clone(&changes);
    let listen = move |event: &nativane_core::Event| {
        heard.borrow_mut().extend(event.value.clone());
    };
    ui.app.set_handler(tabs, EventKind::Change, listen).unwrap();
    changes
}

fn focus(ui: &Ui, node: NodeId) {
    ui.app.perform(node, &Action::Focus).unwrap();
    ui.run();
}

fn is_focused(ui: &Ui, node: NodeId) -> bool {
    ui.headless.control(node).unwrap().focused
}

#[test]
fn the_value_names_the_page_by_its_key_or_its_text() {
    let ui = Ui::new();
    let (tabs, pages) = tabs(&ui, &["One", "Two", "Three"]);
    let changes = changes(&ui, tabs);
    ui.run();
    assert_eq!(shown(&ui, tabs), Some(pages[0].0));
    for (value, page) in [("Two", 1), ("no such page", 0), ("Three", 2), ("", 0)] {
        ui.set(tabs, PropertyId::Value, value);
        ui.run();
        assert_eq!(shown(&ui, tabs), Some(pages[page].0), "{value}");
    }
    // The text does not count once there is a key, and neither does a line break.
    ui.set(tabs, PropertyId::Value, "Two");
    ui.set(pages[1].0, PropertyId::Key, "se\r\ncond");
    ui.run();
    assert_eq!(shown(&ui, tabs), Some(pages[0].0));
    ui.set(tabs, PropertyId::Value, "second");
    ui.set(pages[1].0, PropertyId::Text, "Two (3)");
    ui.run();
    assert_eq!(shown(&ui, tabs), Some(pages[1].0));
    assert_eq!(*changes.borrow(), []);
}

#[test]
fn the_value_stays_while_its_page_comes_and_goes() {
    let ui = Ui::new();
    let window = ui.window(400.0, 300.0);
    let tabs = ui.add(window, WidgetKind::Tabs, &[]);
    ui.set(tabs, PropertyId::Value, "b");
    ui.run();
    assert_eq!(shown(&ui, tabs), None);
    assert!(ui.app.perform(tabs, &Action::Focus).is_err());
    let first = ui.add(tabs, WidgetKind::Tab, &[key("a")]);
    ui.run();
    assert_eq!(shown(&ui, tabs), Some(first));
    let second = ui.add(tabs, WidgetKind::Tab, &[key("b")]);
    ui.run();
    assert_eq!(shown(&ui, tabs), Some(second));
    ui.app.insert(tabs, second, 0).unwrap();
    ui.run();
    assert_eq!(shown(&ui, tabs), Some(second));
    ui.set(second, PropertyId::Visible, false);
    ui.run();
    assert_eq!(shown(&ui, tabs), Some(first));
    ui.set(second, PropertyId::Visible, true);
    ui.run();
    assert_eq!(shown(&ui, tabs), Some(second));
    ui.app.destroy(second).unwrap();
    ui.run();
    assert_eq!(shown(&ui, tabs), Some(first));
    ui.app.destroy(first).unwrap();
    ui.run();
    assert_eq!((shown(&ui, tabs), value(&ui, tabs)), (None, "b".into()));
}

#[test]
fn a_tab_without_a_name_is_shown_only_as_the_first() {
    let ui = Ui::new();
    let (tabs, pages) = tabs(&ui, &["One", "", "Two"]);
    let changes = changes(&ui, tabs);
    ui.run();
    assert_eq!(shown(&ui, tabs), Some(pages[0].0));
    ui.set(tabs, PropertyId::Value, "Two");
    ui.run();
    // Nothing could name it afterwards, so the choice does not count.
    ui.headless.choose_page(tabs, pages[1].0);
    ui.run();
    assert_eq!(shown(&ui, tabs), Some(pages[2].0));
    assert_eq!(value(&ui, tabs), "Two");
    assert!(ui.app.perform(tabs, &Action::SetValue("".into())).is_err());
    assert_eq!(*changes.borrow(), []);
    ui.set(pages[0].0, PropertyId::Visible, false);
    ui.set(tabs, PropertyId::Value, "");
    ui.run();
    assert_eq!(shown(&ui, tabs), Some(pages[1].0));
}

#[test]
fn a_choice_that_comes_when_no_page_is_left_shows_none() {
    let ui = Ui::new();
    let (tabs, pages) = tabs(&ui, &["One", "Two"]);
    ui.run();
    ui.headless.choose_page(tabs, pages[1].0);
    for (tab, _) in &pages {
        ui.set(*tab, PropertyId::Visible, false);
    }
    ui.run();
    assert_eq!(shown(&ui, tabs), None);
    assert!(ui.app.perform(tabs, &Action::Focus).is_err());
}

#[test]
fn a_choice_of_the_user_is_not_sent_back() {
    let ui = Ui::new();
    let (tabs, pages) = tabs(&ui, &["One", "Two"]);
    let changes = changes(&ui, tabs);
    ui.run();
    ui.tap.batches.take();
    ui.headless.choose_page(tabs, pages[1].0);
    ui.run();
    assert_eq!(*changes.borrow(), [Value::from("Two")]);
    assert_eq!(value(&ui, tabs), "Two");
    let batches = ui.tap.batches.take();
    assert!(batches.iter().all(Vec::is_empty), "{batches:?}");
    // Something else changes, and the page stays.
    ui.set(pages[0].0, PropertyId::Text, "Other");
    ui.run();
    assert_eq!(shown(&ui, tabs), Some(pages[1].0));
}

#[test]
fn a_choice_comes_before_what_the_application_sets_meanwhile() {
    let ui = Ui::new();
    let (tabs, pages) = tabs(&ui, &["One", "Two", "Three"]);
    ui.run();
    ui.headless.choose_page(tabs, pages[1].0);
    ui.set(tabs, PropertyId::Value, "Three");
    ui.run();
    assert_eq!(value(&ui, tabs), "Two");
    assert_eq!(shown(&ui, tabs), Some(pages[1].0));
    // The page that was chosen has gone before the application could hear of it.
    ui.headless.choose_page(tabs, pages[2].0);
    ui.app.destroy(pages[2].0).unwrap();
    ui.run();
    assert_eq!(value(&ui, tabs), "Two");
    assert_eq!(shown(&ui, tabs), Some(pages[1].0));
}

#[test]
fn of_two_pages_with_one_name_the_first_is_shown() {
    let ui = Ui::new();
    let (tabs, pages) = tabs(&ui, &["Other", "Same", "Same"]);
    let changes = changes(&ui, tabs);
    ui.run();
    ui.headless.choose_page(tabs, pages[2].0);
    ui.run();
    assert_eq!(*changes.borrow(), [Value::from("Same")]);
    assert_eq!(shown(&ui, tabs), Some(pages[1].0));
    ui.headless.choose_page(tabs, pages[2].0);
    ui.run();
    assert_eq!(changes.borrow().len(), 1);
    assert_eq!(shown(&ui, tabs), Some(pages[1].0));
}

#[test]
fn an_action_chooses_a_page_that_the_user_could_choose() {
    let ui = Ui::new();
    let (tabs, pages) = tabs(&ui, &["One", "Two", "Three"]);
    ui.set(pages[2].0, PropertyId::Enabled, false);
    ui.run();
    let choose = |name: &str| ui.app.perform(tabs, &Action::SetValue(name.into()));
    assert_eq!(choose("Two"), Ok(()));
    ui.run();
    assert_eq!(value(&ui, tabs), "Two");
    assert!(matches!(choose("Four"), Err(ActionError::Failed(_))));
    assert!(matches!(choose("Three"), Err(ActionError::Failed(_))));
    ui.run();
    assert_eq!(shown(&ui, tabs), Some(pages[1].0));
    // The application may show it, and nothing on it can be used.
    ui.set(tabs, PropertyId::Value, "Three");
    ui.run();
    assert_eq!(shown(&ui, tabs), Some(pages[2].0));
    let refused = ui.app.perform(pages[2].1, &Action::Focus);
    assert_eq!(refused, Err(ActionError::Disabled));
}

#[test]
fn what_is_on_a_hidden_page_is_not_shown_and_stays_as_it_is() {
    let ui = Ui::new();
    let (tabs, pages) = tabs(&ui, &["One", "Two"]);
    ui.run();
    let typed = Action::SetValue("typed".into());
    ui.app.perform(pages[0].1, &typed).unwrap();
    ui.run();
    ui.set(tabs, PropertyId::Value, "Two");
    ui.run();
    assert_eq!(ui.app.observe(pages[0].0), Ok(None));
    assert_eq!(ui.app.observe(pages[0].1), Ok(None));
    assert!(ui.app.observe(pages[1].1).unwrap().is_some());
    let refused = ui.app.perform(pages[0].1, &typed);
    assert_eq!(refused, Err(ActionError::Hidden));
    ui.set(tabs, PropertyId::Value, "One");
    ui.run();
    assert_eq!(value(&ui, pages[0].1), "typed");
}

#[test]
fn the_focus_goes_from_a_page_that_goes_to_the_tabs() {
    let ui = Ui::new();
    let (tabs, pages) = tabs(&ui, &["One", "Two", "Three"]);
    ui.run();
    focus(&ui, pages[0].1);
    ui.headless.choose_page(tabs, pages[1].0);
    ui.run();
    assert!(is_focused(&ui, tabs));
    focus(&ui, pages[1].1);
    ui.set(tabs, PropertyId::Value, "Three");
    ui.run();
    assert!(is_focused(&ui, tabs));
    // As everywhere, nobody inherits it from what the application hides or destroys.
    focus(&ui, pages[2].1);
    ui.set(pages[2].0, PropertyId::Visible, false);
    ui.run();
    assert!(!is_focused(&ui, tabs) && !is_focused(&ui, pages[2].1));
    focus(&ui, pages[0].1);
    ui.app.destroy(pages[0].0).unwrap();
    ui.run();
    assert!(!is_focused(&ui, tabs));
}

#[test]
fn the_focus_stays_on_a_page_that_moves_and_stays_shown() {
    let ui = Ui::new();
    let (tabs, pages) = tabs(&ui, &["One", "Two", "Three"]);
    ui.set(tabs, PropertyId::Value, "One");
    ui.run();
    focus(&ui, pages[0].1);
    ui.app.insert(tabs, pages[0].0, 2).unwrap();
    ui.run();
    assert_eq!(shown(&ui, tabs), Some(pages[0].0));
    assert!(is_focused(&ui, pages[0].1));
    // Now the first page is shown, whichever that is, so the move shows another one.
    ui.set(tabs, PropertyId::Value, "");
    ui.run();
    focus(&ui, pages[1].1);
    ui.app.insert(tabs, pages[1].0, 2).unwrap();
    ui.run();
    assert_eq!(shown(&ui, tabs), Some(pages[2].0));
    assert!(is_focused(&ui, tabs));
}

/// Its Menu is on no page, so it is there whichever is shown.
#[test]
fn an_item_of_their_context_menu_can_be_chosen_and_one_on_a_hidden_page_not() {
    let ui = Ui::new();
    let (tabs, pages) = tabs(&ui, &["One", "Two"]);
    let give = |node: NodeId| {
        let menu = ui.app.create(WidgetKind::Menu).unwrap();
        ui.app.set_context_menu(node, Some(menu)).unwrap();
        ui.add(menu, WidgetKind::MenuItem, &[text("Close")])
    };
    let [own, hidden] = [give(tabs), give(pages[1].1)];
    ui.run();
    assert_eq!(ui.app.perform(own, &Action::Click), Ok(()));
    let refused = ui.app.perform(hidden, &Action::Click);
    assert_eq!(refused, Err(ActionError::Hidden));
}

#[test]
fn enter_presses_no_button_on_a_hidden_page() {
    let ui = Ui::new();
    let (tabs, pages) = tabs(&ui, &["One", "Two"]);
    let presses = Rc::new(Cell::new([0, 0]));
    for (index, (tab, input)) in pages.iter().enumerate() {
        ui.app.destroy(*input).unwrap();
        let primary = [(PropertyId::Primary, true.into())];
        let button = ui.add(*tab, WidgetKind::Button, &primary);
        let presses = Rc::clone(&presses);
        let count = move |_: &nativane_core::Event| {
            let mut now = presses.get();
            now[index] += 1;
            presses.set(now);
        };
        ui.app.set_handler(button, EventKind::Click, count).unwrap();
    }
    ui.set(tabs, PropertyId::Value, "Two");
    ui.run();
    ui.headless.press_enter(ui.app.roots()[0]);
    ui.run();
    assert_eq!(presses.get(), [0, 1]);
}

#[test]
fn they_are_as_large_as_the_largest_page_whichever_is_shown() {
    let ui = Ui::new();
    let window = ui.window(400.0, 300.0);
    let column = ui.add(window, WidgetKind::Column, &[]);
    let tabs = ui.add(column, WidgetKind::Tabs, &[]);
    let sizes = [
        ("One", 100.0, 80.0),
        ("Two", 200.0, 20.0),
        ("Three", 10.0, 10.0),
    ];
    let pages = sizes.map(|(name, width, height)| {
        let tab = ui.add(tabs, WidgetKind::Tab, &[text(name)]);
        let size = [
            length(PropertyId::Width, width),
            length(PropertyId::Height, height),
        ];
        ui.add(tab, WidgetKind::Column, &size);
        tab
    });
    let below = ui.add(column, WidgetKind::Label, &[text("below")]);
    ui.run();
    let whole = [0.0, 0.0, 200.0 + 2.0 * FRAME, ROW + 80.0 + FRAME];
    for name in ["One", "Two", "Three"] {
        ui.set(tabs, PropertyId::Value, name);
        ui.run();
        assert_eq!(ui.frame(tabs), whole);
        assert_eq!(ui.frame(below)[1], whole[3]);
        for page in pages {
            assert_eq!(ui.frame(page), [FRAME, ROW, 200.0, 80.0]);
        }
    }
    // A page that the application hides takes no room.
    ui.set(pages[0], PropertyId::Visible, false);
    ui.run();
    assert_eq!(ui.frame(tabs)[3], ROW + 20.0 + FRAME);
}

#[test]
fn hidden_pages_are_laid_out_at_the_width_that_all_share() {
    let ui = Ui::new();
    let window = ui.window(400.0, 300.0);
    let column = ui.add(window, WidgetKind::Column, &[]);
    let tabs = ui.add(column, WidgetKind::Tabs, &[]);
    let shown = ui.add(tabs, WidgetKind::Tab, &[text("One")]);
    let wide = ui.add(shown, WidgetKind::Column, &[]);
    ui.set(wide, PropertyId::Width, Value::Length(px(100.0)));
    let hidden = ui.add(tabs, WidgetKind::Tab, &[text("Two")]);
    let grid = ui.add(
        hidden,
        WidgetKind::Grid,
        &[(PropertyId::Columns, 2.0.into())],
    );
    ui.add(grid, WidgetKind::Label, &[text("abc")]);
    // In 100 pixels are 76 for it, which is nine characters: three lines.
    let wrapped = ui.add(grid, WidgetKind::Label, &[text("aaaa bbbb cccc dddd eeee")]);
    ui.set(tabs, PropertyId::Width, Value::Length(px(104.0)));
    ui.run();
    assert_eq!(ui.frame(wrapped), [24.0, 0.0, 76.0, 3.0 * 16.0]);
    assert_eq!(ui.size(tabs), [104.0, ROW + 48.0 + FRAME]);
    // At the greater width it needs fewer lines, and all pages get lower.
    ui.set(tabs, PropertyId::Width, Value::Length(px(204.0)));
    ui.run();
    assert_eq!(ui.size(tabs), [204.0, ROW + 32.0 + FRAME]);
}

#[test]
fn a_long_row_of_tabs_makes_them_wider_only_where_there_is_room() {
    let ui = Ui::new();
    let (tabs, pages) = tabs(&ui, &["A long text", "Another", "A third one"]);
    ui.run();
    let row = ui.size(tabs)[0];
    // They have 29 characters of 8, and room at both sides.
    assert!(row > 29.0 * 8.0, "{row}");
    ui.set(pages[2].0, PropertyId::Text, "3");
    ui.run();
    assert_eq!(ui.size(tabs)[0], row - 10.0 * 8.0);
    ui.set(tabs, PropertyId::Width, Value::Length(px(50.0)));
    ui.run();
    assert_eq!(ui.size(tabs)[0], 50.0);
}

#[test]
fn a_page_with_a_view_gives_way_and_scrolls() {
    let ui = Ui::new();
    let window = ui.window(200.0, 150.0);
    let tabs = ui.add(window, WidgetKind::Tabs, &[]);
    let first = ui.add(tabs, WidgetKind::Tab, &[text("One")]);
    ui.add(first, WidgetKind::Label, &[text("short")]);
    let second = ui.add(tabs, WidgetKind::Tab, &[text("Two")]);
    let view = ui.add(second, WidgetKind::ScrollView, &[]);
    let long = [length(PropertyId::Height, 1000.0)];
    ui.add(view, WidgetKind::Column, &long);
    ui.run();
    assert_eq!(
        ui.frame(view),
        [0.0, 0.0, 200.0 - 2.0 * FRAME, 150.0 - ROW - FRAME]
    );
    // The label is one line high, and the view needs nothing.
    let least = ui.headless.control(window).unwrap().min_size;
    assert_eq!(least.height, ROW + 16.0 + FRAME);
}

#[test]
fn tabs_in_tabs_can_be_as_deep_as_anything() {
    let ui = Ui::new();
    let window = ui.window(2000.0, 4000.0);
    let mut parent = window;
    let mut last = None;
    while let Ok(tabs) = ui.app.create(WidgetKind::Tabs) {
        let tab = ui.app.create(WidgetKind::Tab).unwrap();
        ui.app.append(tabs, tab).unwrap();
        if ui.app.append(parent, tabs) == Err(UsageError::TooDeep) {
            break;
        }
        (parent, last) = (tab, Some(tabs));
    }
    ui.run();
    let depth = ui.frame(last.unwrap())[3];
    assert_eq!(depth, 4000.0 - 62.0 * (ROW + FRAME));
}

/// Counts the rows that it builds.
#[derive(Clone, Default)]
struct Counted(Rc<Cell<usize>>);

impl RowSource for Counted {
    fn build(&mut self, app: &Application, list: NodeId, _: usize, _: SignalId) -> bool {
        self.0.set(self.0.get() + 1);
        let row = app.create(WidgetKind::Label).unwrap();
        app.append(list, row).is_ok()
    }

    fn keys(&mut self, _: &Application, rows: Range<usize>) -> Vec<String> {
        rows.map(|row| row.to_string()).collect()
    }

    fn find(&mut self, _: &Application, _: &[String]) -> Option<Vec<Option<usize>>> {
        None
    }

    fn refused(&mut self, _: &Application, error: UsageError) {
        panic!("{error}");
    }
}

#[test]
fn a_list_builds_no_row_before_its_page_is_shown() {
    let ui = Ui::new();
    let (tabs, pages) = tabs(&ui, &["One", "Two"]);
    ui.app.destroy(pages[1].1).unwrap();
    let list = ui.add(pages[1].0, WidgetKind::List, &[]);
    let rows = Counted::default();
    ui.app.set_list_records(list, 1000, rows.clone()).unwrap();
    ui.run();
    assert_eq!(rows.0.get(), 0);
    ui.set(tabs, PropertyId::Value, "Two");
    ui.run();
    assert!(rows.0.get() > 0);
    assert!(!ui.app.children(list).unwrap().is_empty());
}

/// Counts what it is asked for, and cannot find a key itself.
#[derive(Clone, Default)]
struct Asked(Rc<Cell<usize>>);

impl RecordSource for Asked {
    fn cells(&mut self, _: &Application, rows: Range<usize>, columns: usize) -> Vec<String> {
        self.0.set(self.0.get() + 1);
        vec!["cell".to_owned(); rows.len() * columns]
    }

    fn keys(&mut self, _: &Application, rows: Range<usize>) -> Vec<String> {
        self.0.set(self.0.get() + 1);
        rows.map(|row| row.to_string()).collect()
    }

    fn find(&mut self, _: &Application, _: &[String]) -> Option<Vec<Option<usize>>> {
        self.0.set(self.0.get() + 1);
        None
    }
}

#[test]
fn a_table_asks_for_nothing_before_its_page_is_shown() {
    let ui = Ui::new();
    let (tabs, pages) = tabs(&ui, &["One", "Two"]);
    ui.app.destroy(pages[1].1).unwrap();
    let table = ui.add(pages[1].0, WidgetKind::Table, &[]);
    ui.add(table, WidgetKind::TableColumn, &[text("Name")]);
    let selection = Value::Strings(vec!["7".to_owned()].into());
    ui.set(table, PropertyId::Selection, selection);
    let records = Asked::default();
    ui.app.set_records(table, 1000, records.clone()).unwrap();
    ui.run();
    assert_eq!(records.0.get(), 0);
    assert!(!ui.app.is_behind());
    ui.set(tabs, PropertyId::Value, "Two");
    ui.run();
    assert!(records.0.get() > 0);
    let shown = ui.headless.control(table).unwrap().rows;
    assert_eq!(shown.selected.first(), Some(&(7..8)));
    assert!(!shown.rows.is_empty());
}
