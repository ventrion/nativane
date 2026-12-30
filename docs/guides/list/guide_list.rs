//! The program of the guide "A list with controls in its rows": a shopping list.

use std::cell::RefCell;
use std::rc::Rc;

use nativane::{Align, App, Child, Records, RunError, Signal, Ui};

// snippet: record
#[derive(Clone)]
struct Item {
    key: String,
    name: String,
    is_bought: bool,
}

fn item(number: u32, name: &str) -> Item {
    Item {
        key: number.to_string(),
        name: name.to_owned(),
        is_bought: false,
    }
}
// end: record

/// The key of the row whose name field gets the focus when it is built.
type Wanted = Rc<RefCell<Option<String>>>;

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.GuideList").run(build)
}

fn build(ui: Ui) {
    // snippet: records
    let first = [item(1, "Bread"), item(2, "Milk"), item(3, "Apples")];
    let items = ui.records(first, |item: &Item| item.key.clone());
    let left = items.map(|all| {
        let left = all.iter().filter(|item| !item.is_bought).count();
        format!("{left} to buy")
    });
    // end: records

    // snippet: list
    let wanted = Wanted::default();
    let list = ui
        .list()
        .id("items")
        .accessible_label("Shopping list")
        .grow(1);
    let built = wanted.clone();
    list.records(items, move |item| row(ui, items, item, &built));
    // end: list

    // snippet: add
    let made = ui.state(3);
    let add = ui.button().id("add").text("Add item").on_click(move || {
        let number = made.get() + 1;
        made.set(number);
        // First say who gets the focus, then add the record and show its row.
        *wanted.borrow_mut() = Some(number.to_string());
        items.put(item(number, ""));
        list.scroll_to(&number.to_string());
    });
    // end: add

    // snippet: window
    ui.window()
        .id("main")
        .title("Shopping")
        .width(360)
        .height(320)
        .child(
            ui.column()
                .padding(12)
                .gap(8)
                .align(Align::Stretch)
                .child(list)
                .child(
                    ui.row()
                        .gap(8)
                        .align(Align::Center)
                        .child(ui.label().id("left").text(left).grow(1))
                        .child(add),
                ),
        );
    // end: window
}

// snippet: row
/// Builds the row of one record. It runs when the row comes into view.
fn row(ui: Ui, items: Records<Item>, item: Signal<Item>, wanted: &Wanted) -> impl Child + use<> {
    // The key of a record never changes, so it can be read once.
    let key = item.get().key;
    let bought = ui
        .checkbox()
        .id(format!("bought-{key}"))
        .accessible_label("Bought")
        .checked(item.map(|item| item.is_bought))
        .on_change({
            let key = key.clone();
            move |is_bought| {
                items.update(&key, |item| item.is_bought = is_bought);
            }
        });
    let name = ui
        .text_input()
        .id(format!("name-{key}"))
        .accessible_label("Name")
        .grow(1)
        .value(item.map(|item| item.name.clone()))
        .on_change({
            let key = key.clone();
            move |text| {
                items.update(&key, |item| item.name = text.to_owned());
            }
        });
    // snippet: focus
    if wanted.borrow().as_ref() == Some(&key) {
        wanted.borrow_mut().take();
        name.focus();
    }
    // end: focus
    let remove = ui
        .button()
        .id(format!("remove-{key}"))
        .text("Remove")
        .on_click(move || {
            items.remove(&key);
        });
    ui.row()
        .gap(8)
        .align(Align::Center)
        .child(bought)
        .child(name)
        .child(remove)
}
// end: row
