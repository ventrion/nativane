# A list with controls in its rows

<!-- summary: A shopping list whose rows have a check box, a text field and a button. -->

At the end you have a shopping list. Each row has a check box for "bought", a field with the name and a button that removes the item. A button below the list adds a row, and the cursor is in its field.

<!-- picture: guide_list main -->

The program is `guide_list`. It is in [docs/guides/list](list) in Rust, C++, Python, Go, TypeScript and C#. All six do the same and use the same ids. If you have not used Nativane yet, read [A form](form.md) first. The idea of records and keys is explained in [Many records](records.md).

## 1. The records

A `Table` shows texts. When a row needs controls of its own, use a `List`. Your data stays in records: one for each row, each with a key that no other record has. Here the key is a number that goes up with each new item.

<!-- code: record -->

**Rust**

```rust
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
```

**C++**

```cpp
struct item {
    std::string key;
    std::string name;
    bool is_bought = false;
};

item make_item(int number, const char* name)
{
    return {std::to_string(number), name};
}
```

**Python**

```python
@dataclass(frozen=True)
class Item:
    key: str
    name: str
    is_bought: bool = False


def item(number: int, name: str) -> Item:
    return Item(str(number), name)
```

**Go**

```go
type Item struct {
	Key, Name string
	IsBought  bool
}

func item(number int, name string) Item {
	return Item{Key: strconv.Itoa(number), Name: name}
}
```

**TypeScript**

```ts
interface Item {
  readonly key: string;
  readonly name: string;
  readonly isBought: boolean;
}

function item(number: number, name: string): Item {
  return { key: String(number), name, isBought: false };
}
```

**C#**

```csharp
internal sealed record Item(string Key, string Name, bool IsBought = false);
```

<!-- end code -->

<!-- code: records -->

**Rust**

```rust
let first = [item(1, "Bread"), item(2, "Milk"), item(3, "Apples")];
let items = ui.records(first, |item: &Item| item.key.clone());
let left = items.map(|all| {
    let left = all.iter().filter(|item| !item.is_bought).count();
    format!("{left} to buy")
});
```

**C++**

```cpp
std::vector<item> first{make_item(1, "Bread"), make_item(2, "Milk"), make_item(3, "Apples")};
auto items = ui.records(first, &item::key);
auto left = items.map([](const std::vector<item>& all) {
    return std::to_string(std::ranges::count(all, false, &item::is_bought)) + " to buy";
});
```

**Python**

```python
first = [item(1, "Bread"), item(2, "Milk"), item(3, "Apples")]
items = ui.records(first, key=lambda item: item.key)
left = items.map(lambda all: f"{sum(not i.is_bought for i in all)} to buy")
```

**Go**

```go
first := []Item{item(1, "Bread"), item(2, "Milk"), item(3, "Apples")}
items := nativane.NewRecords(ui, first, func(item Item) string { return item.Key })
left := nativane.MapRecords(items, func(all []Item) string {
	count := 0
	for _, item := range all {
		if !item.IsBought {
			count++
		}
	}
	return fmt.Sprint(count, " to buy")
})
```

**TypeScript**

```ts
const first = [item(1, "Bread"), item(2, "Milk"), item(3, "Apples")];
const items = ui.records(first, (item) => item.key);
const left = items.map((all) => `${all.filter((item) => !item.isBought).length} to buy`);
```

**C#**

```csharp
Item[] first = [new("1", "Bread"), new("2", "Milk"), new("3", "Apples")];
var items = ui.Records(first, item => item.Key);
var left = items.Map(all => $"{all.Count(item => !item.IsBought)} to buy");
```

<!-- end code -->

The label below the list shows how many items are still to buy. It is computed from the records, so it is right after every change.

## 2. A list that builds its rows

A `List` gets the records and a function that builds one row. The list calls it only for the rows that are in view and some around them. That is why a list can have many thousands of items.

<!-- code: list -->

**Rust**

```rust
let wanted = Wanted::default();
let list = ui
    .list()
    .id("items")
    .accessible_label("Shopping list")
    .grow(1);
let built = wanted.clone();
list.records(items, move |item| row(ui, items, item, &built));
```

**C++**

```cpp
// The key of the row whose name field gets the focus when it is built.
auto wanted = std::make_shared<std::string>();
auto list = ui.list().id("items").accessible_label("Shopping list").grow(1);
list.records(items, [=](nativane::signal<item> record) {
    return make_row(ui, items, record, wanted);
});
```

**Python**

```python
# The key of the row whose name field gets the focus when it is built.
wanted: list[str] = []
shopping = ui.list().id("items").accessible_label("Shopping list").grow(1)
shopping.records(items, lambda record: row(ui, items, record, wanted))
```

**Go**

```go
// The key of the row whose name field gets the focus when it is built.
wanted := ""
list := ui.List().ID("items").AccessibleLabel("Shopping list").Grow(1)
nativane.ListRecords(list, items, func(record nativane.Signal[Item]) nativane.Child {
	return row(ui, items, record, &wanted)
})
```

**TypeScript**

```ts
// The key of the row whose name field gets the focus when it is built.
const wanted = new Set<string>();
const shopping = ui.list().id("items").accessibleLabel("Shopping list").grow(1);
shopping.records(items, (record) => row(ui, items, record, wanted));
```

**C#**

```csharp
// The key of the row whose name field gets the focus when it is built.
string? wanted = null;
var list = ui.List().Id("items").AccessibleLabel("Shopping list").Grow(1).Records(items, Row);
```

<!-- end code -->

`grow` gives the list the space that is left. A list scrolls by itself.

## 3. One row

The function gets a signal of one record. Bind what can change to this signal: the check box to `is_bought`, the field to the name. When the user changes a control, `update` changes the record. The signal follows, and the control shows the new value.

The key of a record never changes. So the function reads it once and uses it in the ids and in the handlers.

<!-- code: row -->

**Rust**

```rust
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
    if wanted.borrow().as_ref() == Some(&key) {
        wanted.borrow_mut().take();
        name.focus();
    }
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
```

**C++**

```cpp
// Builds the row of one record. It runs when the row comes into view.
nativane::row make_row(nativane::ui ui, nativane::records<item> items,
    nativane::signal<item> record, std::shared_ptr<std::string> wanted)
{
    // The key of a record never changes, so it can be read once.
    const auto key = record.get().key;
    auto bought = ui.checkbox()
                      .id("bought-" + key)
                      .accessible_label("Bought")
                      .checked(record.map([](const item& i) { return i.is_bought; }))
                      .on_change([=](bool is_bought) {
                          items.update(key, [=](item& i) { i.is_bought = is_bought; });
                      });
    auto name = ui.text_input()
                    .id("name-" + key)
                    .accessible_label("Name")
                    .grow(1)
                    .value(record.map([](const item& i) { return i.name; }))
                    .on_change([=](const std::string& text) {
                        items.update(key, [=](item& i) { i.name = text; });
                    });
    if (*wanted == key) {
        wanted->clear();
        name.focus();
    }
    auto remove = ui.button().id("remove-" + key).text("Remove").on_click([=] {
        items.remove(key);
    });
    return ui.row()
        .gap(8)
        .align(nativane::align::center)
        .child(bought)
        .child(name)
        .child(remove);
}
```

**Python**

```python
def row(ui: Ui, items: Records[Item], record: Signal[Item], wanted: list[str]) -> Row:
    """Builds the row of one record. It runs when the row comes into view."""
    # The key of a record never changes, so it can be read once.
    key = record.get().key

    def check(is_bought: bool) -> None:
        items.update(key, lambda item: replace(item, is_bought=is_bought))

    def rename(name: str) -> None:
        items.update(key, lambda item: replace(item, name=name))

    bought = (
        ui.checkbox()
        .id(f"bought-{key}")
        .accessible_label("Bought")
        .checked(record.map(lambda item: item.is_bought))
        .on_change(check)
    )
    name = (
        ui.text_input()
        .id(f"name-{key}")
        .accessible_label("Name")
        .grow(1)
        .value(record.map(lambda item: item.name))
        .on_change(rename)
    )
    if wanted == [key]:
        wanted.clear()
        name.focus()
    remove = (
        ui.button()
        .id(f"remove-{key}")
        .text("Remove")
        .on_click(lambda: items.remove(key))
    )
    return ui.row().gap(8).align(Align.CENTER).child(bought).child(name).child(remove)
```

**Go**

```go
// row builds the row of one record. It runs when the row comes into view.
func row(
	ui nativane.UI, items *nativane.Records[Item], record nativane.Signal[Item], wanted *string,
) nativane.Child {
	// The key of a record never changes, so it can be read once.
	key := record.Get().Key
	bought := ui.Checkbox().
		ID("bought-" + key).
		AccessibleLabel("Bought").
		BindChecked(nativane.Map(record, func(item Item) bool { return item.IsBought })).
		OnChange(func(isBought bool) {
			items.Update(key, func(item *Item) { item.IsBought = isBought })
		})
	name := ui.TextInput().
		ID("name-" + key).
		AccessibleLabel("Name").
		Grow(1).
		BindValue(nativane.Map(record, func(item Item) string { return item.Name })).
		OnChange(func(text string) {
			items.Update(key, func(item *Item) { item.Name = text })
		})
	if *wanted == key {
		*wanted = ""
		name.Focus()
	}
	remove := ui.Button().ID("remove-" + key).Text("Remove").
		OnClick(func() { items.Remove(key) })
	return ui.Row().Gap(8).Align(nativane.AlignCenter).Children(bought, name, remove)
}
```

**TypeScript**

```ts
/** Builds the row of one record. It runs when the row comes into view. */
function row(ui: Ui, items: Records<Item>, record: Signal<Item>, wanted: Set<string>): Row {
  // The key of a record never changes, so it can be read once.
  const { key } = record.get();

  const check = (isBought: boolean) => items.update(key, (item) => ({ ...item, isBought }));
  const rename = (name: string) => items.update(key, (item) => ({ ...item, name }));

  const bought = ui.checkbox()
    .id(`bought-${key}`)
    .accessibleLabel("Bought")
    .checked(record.map((item) => item.isBought))
    .onChange(check);
  const name = ui.textInput()
    .id(`name-${key}`)
    .accessibleLabel("Name")
    .grow(1)
    .value(record.map((item) => item.name))
    .onChange(rename);
  if (wanted.delete(key)) name.focus();
  const remove = ui.button()
    .id(`remove-${key}`)
    .text("Remove")
    .onClick(() => items.remove(key));
  return ui.row().gap(8).align("center").child(bought).child(name).child(remove);
}
```

**C#**

```csharp
// Builds the row of one record. It runs when the row comes into view.
Row Row(Signal<Item> record)
{
    // The key of a record never changes, so it can be read once.
    var key = record.Value.Key;
    var bought = ui.Checkbox().Id($"bought-{key}").AccessibleLabel("Bought")
        .Checked(record.Map(item => item.IsBought))
        .OnChange(isBought => items.Update(key, item => item with { IsBought = isBought }));
    var name = ui.TextInput().Id($"name-{key}").AccessibleLabel("Name").Grow(1)
        .Value(record.Map(item => item.Name))
        .OnChange(text => items.Update(key, item => item with { Name = text }));
    if (wanted == key)
    {
        wanted = null;
        name.Focus();
    }
    var remove = ui.Button().Id($"remove-{key}").Text("Remove")
        .OnClick(() => items.Remove(key));
    return ui.Row().Gap(8).Align(Align.Center).Children(bought, name, remove);
}
```

<!-- end code -->

A check box and a field have no text of their own that names them here. So both get an accessible label. It is what a screen reader says.

## 4. What survives scrolling

A row that is far out of view is destroyed. It is built again when the user scrolls back. So a row must keep nothing of its own.

What is in the record survives: the name and the check mark. What is only in a control does not: for example, the position of the cursor in a field. That is why the field writes each change to the record at once, and not only when the user presses Enter.

The one exception is the row that has the focus. The list keeps it, so that the user can go on typing after scrolling.

## 5. Add a row and give it the focus

A new row does not exist yet when `put` returns. It is built later, when the application draws. So you cannot call `focus` on its field in the handler of the button.

This is how it works today. The handler of the button writes down the key that shall get the focus. Then it adds the record and scrolls to it, so that its row is built even when the list is long. The function that builds the row compares keys, and focuses the field.

<!-- code: add -->

**Rust**

```rust
let made = ui.state(3);
let add = ui.button().id("add").text("Add item").on_click(move || {
    let number = made.get() + 1;
    made.set(number);
    // First say who gets the focus, then add the record and show its row.
    *wanted.borrow_mut() = Some(number.to_string());
    items.put(item(number, ""));
    list.scroll_to(&number.to_string());
});
```

**C++**

```cpp
auto made = ui.state(3);
auto add = ui.button().id("add").text("Add item").on_click([=] {
    const int number = made.get() + 1;
    made.set(number);
    // First say who gets the focus, then add the record and show its row.
    const auto key = std::to_string(number);
    *wanted = key;
    items.put(make_item(number, ""));
    list.scroll_to(key);
});
```

**Python**

```python
made = ui.state(3)

def add_item() -> None:
    number = made.get() + 1
    made.set(number)
    # First say who gets the focus, then add the record and show its row.
    wanted[:] = [str(number)]
    items.put(item(number, ""))
    shopping.scroll_to(str(number))

add = ui.button().id("add").text("Add item").on_click(add_item)
```

**Go**

```go
made := nativane.NewState(ui, 3)
add := ui.Button().ID("add").Text("Add item").OnClick(func() {
	number := made.Get() + 1
	made.Set(number)
	// First say who gets the focus, then add the record and show its row.
	wanted = strconv.Itoa(number)
	items.Put(item(number, ""))
	list.ScrollTo(strconv.Itoa(number))
})
```

**TypeScript**

```ts
const made = ui.state(3);

const addItem = () => {
  const number = made.get() + 1;
  made.set(number);
  // First say who gets the focus, then add the record and show its row.
  wanted.clear();
  wanted.add(String(number));
  items.put(item(number, ""));
  shopping.scrollTo(String(number));
};

const add = ui.button().id("add").text("Add item").onClick(addItem);
```

**C#**

```csharp
var made = first.Length;
var add = ui.Button().Id("add").Text("Add item").OnClick(() =>
{
    // First say who gets the focus, then add the record and show its row.
    wanted = $"{++made}";
    items.Put(new Item(wanted, ""));
    list.ScrollTo(wanted);
});
```

<!-- end code -->

<!-- code: focus -->

**Rust**

```rust
if wanted.borrow().as_ref() == Some(&key) {
    wanted.borrow_mut().take();
    name.focus();
}
```

**C++**

```cpp
if (*wanted == key) {
    wanted->clear();
    name.focus();
}
```

**Python**

```python
if wanted == [key]:
    wanted.clear()
    name.focus()
```

**Go**

```go
if *wanted == key {
	*wanted = ""
	name.Focus()
}
```

**TypeScript**

```ts
if (wanted.delete(key)) name.focus();
```

**C#**

```csharp
if (wanted == key)
{
    wanted = null;
    name.Focus();
}
```

<!-- end code -->

It is more work than it should be. A way to say this in one call is wanted, but there is none yet.

## 6. The window

<!-- code: window -->

**Rust**

```rust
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
```

**C++**

```cpp
ui.window()
    .id("main")
    .title("Shopping")
    .width(360)
    .height(320)
    .child(ui.column()
            .padding(12)
            .gap(8)
            .align(nativane::align::stretch)
            .child(list)
            .child(ui.row()
                    .gap(8)
                    .align(nativane::align::center)
                    .child(ui.label().id("left").text(left).grow(1))
                    .child(add)));
```

**Python**

```python
ui.window().id("main").title("Shopping").width(360).height(320).child(
    ui.column()
    .padding(12)
    .gap(8)
    .align(Align.STRETCH)
    .child(shopping)
    .child(
        ui.row()
        .gap(8)
        .align(Align.CENTER)
        .child(ui.label().id("left").text(left).grow(1))
        .child(add)
    )
)
```

**Go**

```go
ui.Window().ID("main").Title("Shopping").Width(360).Height(320).Child(
	ui.Column().Padding(12).Gap(8).Align(nativane.AlignStretch).Children(
		list,
		ui.Row().Gap(8).Align(nativane.AlignCenter).Children(
			ui.Label().ID("left").BindText(left).Grow(1),
			add,
		),
	),
)
```

**TypeScript**

```ts
ui.window().id("main").title("Shopping").width(360).height(320).child(
  ui.column()
    .padding(12)
    .gap(8)
    .align("stretch")
    .child(shopping)
    .child(
      ui.row()
        .gap(8)
        .align("center")
        .child(ui.label().id("left").text(left).grow(1))
        .child(add),
    ),
);
```

**C#**

```csharp
ui.Window().Id("main").Title("Shopping").Width(360).Height(320).Child(
    ui.Column().Padding(12).Gap(8).Align(Align.Stretch).Children(
        list,
        ui.Row().Gap(8).Align(Align.Center).Children(
            ui.Label().Id("left").Text(left).Grow(1),
            add)));
```

<!-- end code -->

To remove an item, the button of a row calls `remove` with its key. The row goes with its record. You do not destroy it yourself.

## The whole program

<!-- code -->

**Rust**

```rust
//! The program of the guide "A list with controls in its rows": a shopping list.

use std::cell::RefCell;
use std::rc::Rc;

use nativane::{Align, App, Child, Records, RunError, Signal, Ui};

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

/// The key of the row whose name field gets the focus when it is built.
type Wanted = Rc<RefCell<Option<String>>>;

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.GuideList").run(build)
}

fn build(ui: Ui) {
    let first = [item(1, "Bread"), item(2, "Milk"), item(3, "Apples")];
    let items = ui.records(first, |item: &Item| item.key.clone());
    let left = items.map(|all| {
        let left = all.iter().filter(|item| !item.is_bought).count();
        format!("{left} to buy")
    });

    let wanted = Wanted::default();
    let list = ui
        .list()
        .id("items")
        .accessible_label("Shopping list")
        .grow(1);
    let built = wanted.clone();
    list.records(items, move |item| row(ui, items, item, &built));

    let made = ui.state(3);
    let add = ui.button().id("add").text("Add item").on_click(move || {
        let number = made.get() + 1;
        made.set(number);
        // First say who gets the focus, then add the record and show its row.
        *wanted.borrow_mut() = Some(number.to_string());
        items.put(item(number, ""));
        list.scroll_to(&number.to_string());
    });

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
}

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
    if wanted.borrow().as_ref() == Some(&key) {
        wanted.borrow_mut().take();
        name.focus();
    }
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
```

**C++**

```cpp
// The program of the guide "A list with controls in its rows": a shopping list.

#include <nativane.hpp>

#include <algorithm>
#include <memory>
#include <string>
#include <vector>

namespace {

struct item {
    std::string key;
    std::string name;
    bool is_bought = false;
};

item make_item(int number, const char* name)
{
    return {std::to_string(number), name};
}

// Builds the row of one record. It runs when the row comes into view.
nativane::row make_row(nativane::ui ui, nativane::records<item> items,
    nativane::signal<item> record, std::shared_ptr<std::string> wanted)
{
    // The key of a record never changes, so it can be read once.
    const auto key = record.get().key;
    auto bought = ui.checkbox()
                      .id("bought-" + key)
                      .accessible_label("Bought")
                      .checked(record.map([](const item& i) { return i.is_bought; }))
                      .on_change([=](bool is_bought) {
                          items.update(key, [=](item& i) { i.is_bought = is_bought; });
                      });
    auto name = ui.text_input()
                    .id("name-" + key)
                    .accessible_label("Name")
                    .grow(1)
                    .value(record.map([](const item& i) { return i.name; }))
                    .on_change([=](const std::string& text) {
                        items.update(key, [=](item& i) { i.name = text; });
                    });
    if (*wanted == key) {
        wanted->clear();
        name.focus();
    }
    auto remove = ui.button().id("remove-" + key).text("Remove").on_click([=] {
        items.remove(key);
    });
    return ui.row()
        .gap(8)
        .align(nativane::align::center)
        .child(bought)
        .child(name)
        .child(remove);
}

void build(nativane::ui ui)
{
    std::vector<item> first{make_item(1, "Bread"), make_item(2, "Milk"), make_item(3, "Apples")};
    auto items = ui.records(first, &item::key);
    auto left = items.map([](const std::vector<item>& all) {
        return std::to_string(std::ranges::count(all, false, &item::is_bought)) + " to buy";
    });

    // The key of the row whose name field gets the focus when it is built.
    auto wanted = std::make_shared<std::string>();
    auto list = ui.list().id("items").accessible_label("Shopping list").grow(1);
    list.records(items, [=](nativane::signal<item> record) {
        return make_row(ui, items, record, wanted);
    });

    auto made = ui.state(3);
    auto add = ui.button().id("add").text("Add item").on_click([=] {
        const int number = made.get() + 1;
        made.set(number);
        // First say who gets the focus, then add the record and show its row.
        const auto key = std::to_string(number);
        *wanted = key;
        items.put(make_item(number, ""));
        list.scroll_to(key);
    });

    ui.window()
        .id("main")
        .title("Shopping")
        .width(360)
        .height(320)
        .child(ui.column()
                .padding(12)
                .gap(8)
                .align(nativane::align::stretch)
                .child(list)
                .child(ui.row()
                        .gap(8)
                        .align(nativane::align::center)
                        .child(ui.label().id("left").text(left).grow(1))
                        .child(add)));
}

} // namespace

int main()
{
    return nativane::app("dev.nativane.GuideList").run(build);
}
```

**Python**

```python
"""The program of the guide "A list with controls in its rows": a shopping list."""

from dataclasses import dataclass, replace

from nativane import Align, App, Records, Row, Signal, Ui


@dataclass(frozen=True)
class Item:
    key: str
    name: str
    is_bought: bool = False


def item(number: int, name: str) -> Item:
    return Item(str(number), name)


def build(ui: Ui) -> None:
    first = [item(1, "Bread"), item(2, "Milk"), item(3, "Apples")]
    items = ui.records(first, key=lambda item: item.key)
    left = items.map(lambda all: f"{sum(not i.is_bought for i in all)} to buy")

    # The key of the row whose name field gets the focus when it is built.
    wanted: list[str] = []
    shopping = ui.list().id("items").accessible_label("Shopping list").grow(1)
    shopping.records(items, lambda record: row(ui, items, record, wanted))

    made = ui.state(3)

    def add_item() -> None:
        number = made.get() + 1
        made.set(number)
        # First say who gets the focus, then add the record and show its row.
        wanted[:] = [str(number)]
        items.put(item(number, ""))
        shopping.scroll_to(str(number))

    add = ui.button().id("add").text("Add item").on_click(add_item)

    ui.window().id("main").title("Shopping").width(360).height(320).child(
        ui.column()
        .padding(12)
        .gap(8)
        .align(Align.STRETCH)
        .child(shopping)
        .child(
            ui.row()
            .gap(8)
            .align(Align.CENTER)
            .child(ui.label().id("left").text(left).grow(1))
            .child(add)
        )
    )


def row(ui: Ui, items: Records[Item], record: Signal[Item], wanted: list[str]) -> Row:
    """Builds the row of one record. It runs when the row comes into view."""
    # The key of a record never changes, so it can be read once.
    key = record.get().key

    def check(is_bought: bool) -> None:
        items.update(key, lambda item: replace(item, is_bought=is_bought))

    def rename(name: str) -> None:
        items.update(key, lambda item: replace(item, name=name))

    bought = (
        ui.checkbox()
        .id(f"bought-{key}")
        .accessible_label("Bought")
        .checked(record.map(lambda item: item.is_bought))
        .on_change(check)
    )
    name = (
        ui.text_input()
        .id(f"name-{key}")
        .accessible_label("Name")
        .grow(1)
        .value(record.map(lambda item: item.name))
        .on_change(rename)
    )
    if wanted == [key]:
        wanted.clear()
        name.focus()
    remove = (
        ui.button()
        .id(f"remove-{key}")
        .text("Remove")
        .on_click(lambda: items.remove(key))
    )
    return ui.row().gap(8).align(Align.CENTER).child(bought).child(name).child(remove)


if __name__ == "__main__":
    App("dev.nativane.GuideList").run(build)
```

**Go**

```go
// The program of the guide "A list with controls in its rows": a shopping list.
package main

import (
	"fmt"
	"log"
	"strconv"

	nativane "github.com/ventrion/nativane/bindings/go"
)

type Item struct {
	Key, Name string
	IsBought  bool
}

func item(number int, name string) Item {
	return Item{Key: strconv.Itoa(number), Name: name}
}


func main() {
	if err := nativane.NewApp("dev.nativane.GuideList").Run(build); err != nil {
		log.Fatal(err)
	}
}

func build(ui nativane.UI) error {
	first := []Item{item(1, "Bread"), item(2, "Milk"), item(3, "Apples")}
	items := nativane.NewRecords(ui, first, func(item Item) string { return item.Key })
	left := nativane.MapRecords(items, func(all []Item) string {
		count := 0
		for _, item := range all {
			if !item.IsBought {
				count++
			}
		}
		return fmt.Sprint(count, " to buy")
	})

	// The key of the row whose name field gets the focus when it is built.
	wanted := ""
	list := ui.List().ID("items").AccessibleLabel("Shopping list").Grow(1)
	nativane.ListRecords(list, items, func(record nativane.Signal[Item]) nativane.Child {
		return row(ui, items, record, &wanted)
	})

	made := nativane.NewState(ui, 3)
	add := ui.Button().ID("add").Text("Add item").OnClick(func() {
		number := made.Get() + 1
		made.Set(number)
		// First say who gets the focus, then add the record and show its row.
		wanted = strconv.Itoa(number)
		items.Put(item(number, ""))
		list.ScrollTo(strconv.Itoa(number))
	})

	ui.Window().ID("main").Title("Shopping").Width(360).Height(320).Child(
		ui.Column().Padding(12).Gap(8).Align(nativane.AlignStretch).Children(
			list,
			ui.Row().Gap(8).Align(nativane.AlignCenter).Children(
				ui.Label().ID("left").BindText(left).Grow(1),
				add,
			),
		),
	)
	return nil
}

// row builds the row of one record. It runs when the row comes into view.
func row(
	ui nativane.UI, items *nativane.Records[Item], record nativane.Signal[Item], wanted *string,
) nativane.Child {
	// The key of a record never changes, so it can be read once.
	key := record.Get().Key
	bought := ui.Checkbox().
		ID("bought-" + key).
		AccessibleLabel("Bought").
		BindChecked(nativane.Map(record, func(item Item) bool { return item.IsBought })).
		OnChange(func(isBought bool) {
			items.Update(key, func(item *Item) { item.IsBought = isBought })
		})
	name := ui.TextInput().
		ID("name-" + key).
		AccessibleLabel("Name").
		Grow(1).
		BindValue(nativane.Map(record, func(item Item) string { return item.Name })).
		OnChange(func(text string) {
			items.Update(key, func(item *Item) { item.Name = text })
		})
	if *wanted == key {
		*wanted = ""
		name.Focus()
	}
	remove := ui.Button().ID("remove-" + key).Text("Remove").
		OnClick(func() { items.Remove(key) })
	return ui.Row().Gap(8).Align(nativane.AlignCenter).Children(bought, name, remove)
}
```

**TypeScript**

```ts
// The program of the guide "A list with controls in its rows": a shopping list.

import { run, type Records, type Row, type Signal, type Ui } from "nativane";

interface Item {
  readonly key: string;
  readonly name: string;
  readonly isBought: boolean;
}

function item(number: number, name: string): Item {
  return { key: String(number), name, isBought: false };
}

function build(ui: Ui): void {
  const first = [item(1, "Bread"), item(2, "Milk"), item(3, "Apples")];
  const items = ui.records(first, (item) => item.key);
  const left = items.map((all) => `${all.filter((item) => !item.isBought).length} to buy`);

  // The key of the row whose name field gets the focus when it is built.
  const wanted = new Set<string>();
  const shopping = ui.list().id("items").accessibleLabel("Shopping list").grow(1);
  shopping.records(items, (record) => row(ui, items, record, wanted));

  const made = ui.state(3);

  const addItem = () => {
    const number = made.get() + 1;
    made.set(number);
    // First say who gets the focus, then add the record and show its row.
    wanted.clear();
    wanted.add(String(number));
    items.put(item(number, ""));
    shopping.scrollTo(String(number));
  };

  const add = ui.button().id("add").text("Add item").onClick(addItem);

  ui.window().id("main").title("Shopping").width(360).height(320).child(
    ui.column()
      .padding(12)
      .gap(8)
      .align("stretch")
      .child(shopping)
      .child(
        ui.row()
          .gap(8)
          .align("center")
          .child(ui.label().id("left").text(left).grow(1))
          .child(add),
      ),
  );
}

/** Builds the row of one record. It runs when the row comes into view. */
function row(ui: Ui, items: Records<Item>, record: Signal<Item>, wanted: Set<string>): Row {
  // The key of a record never changes, so it can be read once.
  const { key } = record.get();

  const check = (isBought: boolean) => items.update(key, (item) => ({ ...item, isBought }));
  const rename = (name: string) => items.update(key, (item) => ({ ...item, name }));

  const bought = ui.checkbox()
    .id(`bought-${key}`)
    .accessibleLabel("Bought")
    .checked(record.map((item) => item.isBought))
    .onChange(check);
  const name = ui.textInput()
    .id(`name-${key}`)
    .accessibleLabel("Name")
    .grow(1)
    .value(record.map((item) => item.name))
    .onChange(rename);
  if (wanted.delete(key)) name.focus();
  const remove = ui.button()
    .id(`remove-${key}`)
    .text("Remove")
    .onClick(() => items.remove(key));
  return ui.row().gap(8).align("center").child(bought).child(name).child(remove);
}

await run("dev.nativane.GuideList", build);
```

**C#**

```csharp
// The program of the guide "A list with controls in its rows": a shopping list.
using System.Linq;
using Nativane;

new App("dev.nativane.GuideList").Run(ui =>
{
    Item[] first = [new("1", "Bread"), new("2", "Milk"), new("3", "Apples")];
    var items = ui.Records(first, item => item.Key);
    var left = items.Map(all => $"{all.Count(item => !item.IsBought)} to buy");

    // The key of the row whose name field gets the focus when it is built.
    string? wanted = null;
    var list = ui.List().Id("items").AccessibleLabel("Shopping list").Grow(1).Records(items, Row);

    var made = first.Length;
    var add = ui.Button().Id("add").Text("Add item").OnClick(() =>
    {
        // First say who gets the focus, then add the record and show its row.
        wanted = $"{++made}";
        items.Put(new Item(wanted, ""));
        list.ScrollTo(wanted);
    });

    ui.Window().Id("main").Title("Shopping").Width(360).Height(320).Child(
        ui.Column().Padding(12).Gap(8).Align(Align.Stretch).Children(
            list,
            ui.Row().Gap(8).Align(Align.Center).Children(
                ui.Label().Id("left").Text(left).Grow(1),
                add)));

    // Builds the row of one record. It runs when the row comes into view.
    Row Row(Signal<Item> record)
    {
        // The key of a record never changes, so it can be read once.
        var key = record.Value.Key;
        var bought = ui.Checkbox().Id($"bought-{key}").AccessibleLabel("Bought")
            .Checked(record.Map(item => item.IsBought))
            .OnChange(isBought => items.Update(key, item => item with { IsBought = isBought }));
        var name = ui.TextInput().Id($"name-{key}").AccessibleLabel("Name").Grow(1)
            .Value(record.Map(item => item.Name))
            .OnChange(text => items.Update(key, item => item with { Name = text }));
        if (wanted == key)
        {
            wanted = null;
            name.Focus();
        }
        var remove = ui.Button().Id($"remove-{key}").Text("Remove")
            .OnClick(() => items.Remove(key));
        return ui.Row().Gap(8).Align(Align.Center).Children(bought, name, remove);
    }
});

internal sealed record Item(string Key, string Name, bool IsBought = false);
```

<!-- end code -->

In the Nativane repository, `cargo run -p nativane --example guide_list` starts the Rust program. The other languages are built as their bindings describe: [C++](../../bindings/cpp/README.md), [Python](../../bindings/python/README.md), [Go](../../bindings/go/README.md), [TypeScript](../../bindings/typescript/README.md), [C#](../../skills/nativane/reference/csharp.md#install-it).

## What to look out for

- All rows are equally high. A row cannot be higher because one item has more to show.
- The function that builds a row must not make states or change them. It may read them.
- Forget the key that shall get the focus after you used it. Otherwise the row takes the focus again each time it is built.
- Do not keep the signal of a row after the row. Read what you need by the key.
- The focus is not given back after `remove`. If it matters, give it to a control that stays.

## Where to read on

- The next guide: [A document](document.md).
- Rows of records in the reference for [Rust](../../skills/nativane/reference/rust.md#many-records), [C++](../../skills/nativane/reference/cpp.md#many-records), [Python](../../skills/nativane/reference/python.md#many-records), [Go](../../skills/nativane/reference/go.md#many-records), [TypeScript](../../skills/nativane/reference/typescript.md#many-records) and [C#](../../skills/nativane/reference/csharp.md#many-records).
