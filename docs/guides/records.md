# Many records

<!-- summary: A table of 10,000 items that can be sorted and selected. -->

At the end you have a window that lists the stock of a warehouse: 10,000 items in a table. A click on a header sorts them. You can select several items and add to their count. Below the table are totals.

<!-- picture: guide_records main -->

The program is `guide_records`. It is in [docs/guides/records](records) in Rust, C++, Python, Go, TypeScript and C#. All six do the same and use the same ids. If you have not used Nativane yet, read [A form](form.md) first: it explains states and ids.

## 1. The records

Your data is a list of items, and the table must be able to name each one. So each item has a key: a text that no other item has. A position in the list is not a key, because sorting changes it.

<!-- code: record -->

**Rust**

```rust
#[derive(Clone)]
struct Item {
    key: String,
    name: String,
    count: u32,
}

/// 10,000 items with made-up names and counts.
fn stock() -> Vec<Item> {
    let kinds = ["Bolt", "Nut", "Washer", "Screw", "Hinge"];
    (0..10_000)
        .map(|n| Item {
            key: n.to_string(),
            name: format!("{} {n:05}", kinds[n % 5]),
            count: (n * 37 % 500) as u32,
        })
        .collect()
}
```

**C++**

```cpp
struct item {
    std::string key;
    std::string name;
    int count;
};

// 10,000 items with made-up names and counts.
std::vector<item> stock()
{
    const char* kinds[] = {"Bolt", "Nut", "Washer", "Screw", "Hinge"};
    std::vector<item> items;
    for (int n = 0; n < 10'000; ++n) {
        auto number = std::to_string(n);
        auto name = kinds[n % 5] + (" " + std::string(5 - number.size(), '0') + number);
        items.push_back({number, name, n * 37 % 500});
    }
    return items;
}
```

**Python**

```python
@dataclass(frozen=True)
class Item:
    key: str
    name: str
    count: int


def stock() -> list[Item]:
    """10,000 items with made-up names and counts."""
    kinds = ["Bolt", "Nut", "Washer", "Screw", "Hinge"]
    return [Item(str(n), f"{kinds[n % 5]} {n:05}", n * 37 % 500) for n in range(10_000)]
```

**Go**

```go
type Item struct {
	Key, Name string
	Count     int
}

// stock makes 10,000 items with made-up names and counts.
func stock() []Item {
	kinds := []string{"Bolt", "Nut", "Washer", "Screw", "Hinge"}
	items := make([]Item, 10_000)
	for n := range items {
		name := fmt.Sprintf("%s %05d", kinds[n%5], n)
		items[n] = Item{Key: strconv.Itoa(n), Name: name, Count: n * 37 % 500}
	}
	return items
}
```

**TypeScript**

```ts
interface Item {
  readonly key: string;
  readonly name: string;
  readonly count: number;
}

/** 10,000 items with made-up names and counts. */
function stock(): Item[] {
  const kinds = ["Bolt", "Nut", "Washer", "Screw", "Hinge"];
  return Array.from({ length: 10_000 }, (_, n) => ({
    key: String(n),
    name: `${kinds[n % 5]} ${String(n).padStart(5, "0")}`,
    count: (n * 37) % 500,
  }));
}
```

**C#**

```csharp
// 10,000 items with made-up names and counts.
static IEnumerable<Item> Stock()
{
    string[] kinds = ["Bolt", "Nut", "Washer", "Screw", "Hinge"];
    return Enumerable.Range(0, 10_000)
        .Select(n => new Item($"{n}", $"{kinds[n % 5]} {n:00000}", n * 37 % 500));
}

internal sealed record Item(string Key, string Name, int Count);
```

<!-- end code -->

## 2. A table

`records` takes over your items and keeps them. You give it the function that returns the key. The table gets two columns and a second function, which returns the texts of one item, one for each column.

The table asks only for the rows that are in view. This is why 10,000 items are no problem. The function for the texts must only compute. It must not change anything.

<!-- code: table -->

**Rust**

```rust
let items = ui.records(stock(), |item: &Item| item.key.clone());
let by_name = ui.table_column().id("by-name").text("Name").grow(1);
let by_count = ui
    .table_column()
    .id("by-count")
    .text("Count")
    .width(90)
    .text_align(TextAlign::End);
let table = ui
    .table()
    .id("stock")
    .accessible_label("Stock")
    .multiple(true)
    .grow(1)
    .child(by_name)
    .child(by_count)
    .records(items, |item| [item.name.clone(), item.count.to_string()]);
```

**C++**

```cpp
auto items = ui.records(stock(), &item::key);
auto by_name = ui.table_column().id("by-name").text("Name").grow(1);
auto by_count = ui.table_column()
                    .id("by-count")
                    .text("Count")
                    .width(90)
                    .text_align(nativane::text_align::end);
auto table = ui.table()
                 .id("stock")
                 .accessible_label("Stock")
                 .multiple(true)
                 .grow(1)
                 .child(by_name)
                 .child(by_count)
                 .records(items, [](const item& i) {
                     return std::vector{i.name, std::to_string(i.count)};
                 });
```

**Python**

```python
items = ui.records(stock(), key=lambda item: item.key)
by_name = ui.table_column().id("by-name").text("Name").grow(1)
by_count = (
    ui.table_column()
    .id("by-count")
    .text("Count")
    .width(90)
    .text_align(TextAlign.END)
)
table = (
    ui.table()
    .id("stock")
    .accessible_label("Stock")
    .multiple(True)
    .grow(1)
    .child(by_name)
    .child(by_count)
    .records(items, lambda item: [item.name, str(item.count)])
)
```

**Go**

```go
items := nativane.NewRecords(ui, stock(), func(item Item) string { return item.Key })
byName := ui.TableColumn().ID("by-name").Text("Name").Grow(1)
byCount := ui.TableColumn().ID("by-count").Text("Count").Width(90).
	TextAlign(nativane.TextAlignEnd)
table := ui.Table().ID("stock").AccessibleLabel("Stock").Multiple(true).Grow(1).
	Children(byName, byCount)
nativane.TableRecords(table, items, func(item Item) []string {
	return []string{item.Name, strconv.Itoa(item.Count)}
})
```

**TypeScript**

```ts
const items = ui.records(stock(), (item) => item.key);
const byName = ui.tableColumn().id("by-name").text("Name").grow(1);
const byCount = ui.tableColumn().id("by-count").text("Count").width(90).textAlign("end");
const table = ui.table()
  .id("stock")
  .accessibleLabel("Stock")
  .multiple(true)
  .grow(1)
  .child(byName)
  .child(byCount)
  .records(items, (item) => [item.name, String(item.count)]);
```

**C#**

```csharp
var items = ui.Records(Stock(), item => item.Key);
var byName = ui.TableColumn().Id("by-name").Text("Name").Grow(1);
var byCount = ui.TableColumn().Id("by-count").Text("Count").Width(90).TextAlign(TextAlign.End);
var table = ui.Table().Id("stock").AccessibleLabel("Stock").Multiple(true).Grow(1)
    .Children(byName, byCount)
    .Records(items, item => [item.Name, $"{item.Count}"]);
```

<!-- end code -->

## 3. Sorting

Only your program knows what the order of your data is. So you tell the records, once for each column, with `keep_sorted`: it names the column and the order. In TypeScript the method is `keepSorted`, and the order is a comparison of two items, as for `Array.sort`. The records start in the order of the column that you name first. A click on the other header sorts by that column, a second click on the same header reverses the order, and the arrow moves along.

The records stay sorted. An item that you add or change goes to its place, and items that compare equal keep their order.

<!-- code: sort -->

**Rust**

```rust
items.keep_sorted(by_name, |a, b| a.name.cmp(&b.name));
items.keep_sorted(by_count, |a, b| a.count.cmp(&b.count));
```

**C++**

```cpp
items.keep_sorted(by_name, &item::name);
items.keep_sorted(by_count, &item::count);
```

**Python**

```python
items.keep_sorted(by_name, key=lambda item: item.name)
items.keep_sorted(by_count, key=lambda item: item.count)
```

**Go**

```go
items.KeepSorted(byName, func(a, b Item) int { return cmp.Compare(a.Name, b.Name) })
items.KeepSorted(byCount, func(a, b Item) int { return cmp.Compare(a.Count, b.Count) })
```

**TypeScript**

```ts
items.keepSorted(byName, (a, b) => a.name.localeCompare(b.name));
items.keepSorted(byCount, (a, b) => a.count - b.count);
```

**C#**

```csharp
items.KeepSorted(byName, item => item.Name);
items.KeepSorted(byCount, item => item.Count);
```

<!-- end code -->

## 4. The selection

The table tells you which keys are selected. You keep them in a state. The table follows the same state, so the selection and your program always agree.

Because the selection is a list of keys, it survives sorting. The rows move, and the same items stay selected. A selected row can be far out of view after that. The same is true of an item that moves because its count changed while the table was sorted by count.

The button adds 100 to each selected item. `update` changes one item and only its row is drawn again. The button is disabled while nothing is selected, and a label says how many items are.

<!-- code: selection -->

**Rust**

```rust
let chosen = ui.state(Vec::new());
table
    .selection(chosen)
    .on_change(move |keys| chosen.set(keys));
let restock = ui
    .button()
    .id("restock")
    .text("Add 100")
    .enabled(chosen.map(|keys| !keys.is_empty()))
    .on_click(move || {
        for key in chosen.get() {
            items.update(&key, |item| item.count += 100);
        }
    });
let marked = ui
    .label()
    .id("chosen")
    .grow(1)
    .text(chosen.map(|keys| format!("{} chosen", keys.len())));
```

**C++**

```cpp
auto chosen = ui.state(std::vector<std::string>{});
table.selection(chosen).on_change(
    [=](const std::vector<std::string>& keys) { chosen.set(keys); });
auto restock = ui.button()
                   .id("restock")
                   .text("Add 100")
                   .enabled(chosen.map([](const auto& keys) { return !keys.empty(); }))
                   .on_click([=] {
                       for (const auto& key : chosen.get())
                           items.update(key, [](item& i) { i.count += 100; });
                   });
auto marked = ui.label().id("chosen").grow(1).text(chosen.map(
    [](const auto& keys) { return std::to_string(keys.size()) + " chosen"; }));
```

**Python**

```python
chosen: State[list[str]] = ui.state([])
table.selection(chosen).on_change(chosen.set)

def add_100() -> None:
    for key in chosen.get():
        items.update(key, lambda item: replace(item, count=item.count + 100))

restock = (
    ui.button()
    .id("restock")
    .text("Add 100")
    .enabled(chosen.map(lambda keys: len(keys) > 0))
    .on_click(add_100)
)
marked = (
    ui.label()
    .id("chosen")
    .grow(1)
    .text(chosen.map(lambda keys: f"{len(keys)} chosen"))
)
```

**Go**

```go
chosen := nativane.NewState(ui, []string{})
table.BindSelection(chosen).OnChange(chosen.Set)
restock := ui.Button().ID("restock").Text("Add 100").
	BindEnabled(nativane.Map(chosen, func(keys []string) bool { return len(keys) > 0 })).
	OnClick(func() {
		for _, key := range chosen.Get() {
			items.Update(key, func(item *Item) { item.Count += 100 })
		}
	})
marked := ui.Label().ID("chosen").Grow(1).
	BindText(nativane.Map(chosen, func(keys []string) string {
		return fmt.Sprint(len(keys), " chosen")
	}))
```

**TypeScript**

```ts
const chosen = ui.state<string[]>([]);
table.selection(chosen).onChange((keys) => chosen.set(keys));

const add100 = () => {
  for (const key of chosen.get()) {
    items.update(key, (item) => ({ ...item, count: item.count + 100 }));
  }
};

const restock = ui.button()
  .id("restock")
  .text("Add 100")
  .enabled(chosen.map((keys) => keys.length > 0))
  .onClick(add100);
const marked = ui.label()
  .id("chosen")
  .grow(1)
  .text(chosen.map((keys) => `${keys.length} chosen`));
```

**C#**

```csharp
var chosen = ui.State<IReadOnlyList<string>>([]);
table.Selection(chosen).OnChange(chosen.Set);
var restock = ui.Button().Id("restock").Text("Add 100")
    .Enabled(chosen.Map(keys => keys.Count > 0))
    .OnClick(() =>
    {
        foreach (var key in chosen.Value)
        {
            items.Update(key, item => item with { Count = item.Count + 100 });
        }
    });
var marked = ui.Label().Id("chosen").Grow(1).Text(chosen.Map(keys => $"{keys.Count} chosen"));
```

<!-- end code -->

## 5. Read all records

There are two ways to use all items.

The first is a signal that is computed from the records. It is computed again after each change, so a total that follows it is always right.

The second is to ask for all items when you need them, for example to save them. You get a copy of all of them, in the order that they have now. The button "Report" names the first and the last item, so you can see that the order is the one of your last sort.

<!-- code: all -->

**Rust**

```rust
let total = items.map(|all| {
    let pieces: u32 = all.iter().map(|item| item.count).sum();
    format!("{} items, {pieces} pieces", all.len())
});
let ends = ui.state(String::new());
let report = ui.button().id("report").text("Report").on_click(move || {
    let all = items.all();
    if let (Some(first), Some(last)) = (all.first(), all.last()) {
        ends.set(format!("From {} to {}", first.name, last.name));
    }
});
```

**C++**

```cpp
auto total = items.map([](const std::vector<item>& all) {
    int pieces = 0;
    for (const auto& i : all)
        pieces += i.count;
    return std::to_string(all.size()) + " items, " + std::to_string(pieces) + " pieces";
});
auto ends = ui.state("");
auto report = ui.button().id("report").text("Report").on_click([=] {
    const auto all = items.all();
    if (!all.empty())
        ends.set("From " + all.front().name + " to " + all.back().name);
});
```

**Python**

```python
total = items.map(
    lambda items: f"{len(items)} items, {sum(i.count for i in items)} pieces"
)
ends = ui.state("")

def report_ends() -> None:
    everything = items.all()
    if everything:
        ends.set(f"From {everything[0].name} to {everything[-1].name}")

report = ui.button().id("report").text("Report").on_click(report_ends)
```

**Go**

```go
total := nativane.MapRecords(items, func(all []Item) string {
	pieces := 0
	for _, item := range all {
		pieces += item.Count
	}
	return fmt.Sprintf("%d items, %d pieces", len(all), pieces)
})
ends := nativane.NewState(ui, "")
report := ui.Button().ID("report").Text("Report").OnClick(func() {
	if all := items.All(); len(all) > 0 {
		ends.Set("From " + all[0].Name + " to " + all[len(all)-1].Name)
	}
})
```

**TypeScript**

```ts
const total = items.map((items) => {
  const pieces = items.reduce((sum, item) => sum + item.count, 0);
  return `${items.length} items, ${pieces} pieces`;
});
const ends = ui.state("");

const reportEnds = () => {
  const everything = items.all();
  const first = everything.at(0);
  const last = everything.at(-1);
  if (first && last) ends.set(`From ${first.name} to ${last.name}`);
};

const report = ui.button().id("report").text("Report").onClick(reportEnds);
```

**C#**

```csharp
var total = items.Map(all => $"{all.Count} items, {all.Sum(item => item.Count)} pieces");
var ends = ui.State("");
var report = ui.Button().Id("report").Text("Report").OnClick(() =>
{
    if (items.Count > 0)
    {
        ends.Value = $"From {items[0].Name} to {items[^1].Name}";
    }
});
```

<!-- end code -->

## 6. The window

The table gets the space that is left, because it has `grow`. A table scrolls by itself, so the window needs a height.

<!-- code: window -->

**Rust**

```rust
let buttons = ui
    .row()
    .gap(8)
    .align(Align::Center)
    .child(restock)
    .child(marked)
    .child(report);
ui.window()
    .id("main")
    .title("Stock")
    .width(420)
    .height(420)
    .child(
        ui.column()
            .padding(12)
            .gap(8)
            .align(Align::Stretch)
            .child(table)
            .child(buttons)
            .child(ui.label().id("total").text(total))
            .child(ui.label().id("ends").text(ends)),
    );
```

**C++**

```cpp
auto buttons = ui.row()
                   .gap(8)
                   .align(nativane::align::center)
                   .child(restock)
                   .child(marked)
                   .child(report);
ui.window().id("main").title("Stock").width(420).height(420).child(
    ui.column()
        .padding(12)
        .gap(8)
        .align(nativane::align::stretch)
        .child(table)
        .child(buttons)
        .child(ui.label().id("total").text(total))
        .child(ui.label().id("ends").text(ends)));
```

**Python**

```python
buttons = (
    ui.row().gap(8).align(Align.CENTER).child(restock).child(marked).child(report)
)
ui.window().id("main").title("Stock").width(420).height(420).child(
    ui.column()
    .padding(12)
    .gap(8)
    .align(Align.STRETCH)
    .child(table)
    .child(buttons)
    .child(ui.label().id("total").text(total))
    .child(ui.label().id("ends").text(ends))
)
```

**Go**

```go
buttons := ui.Row().Gap(8).Align(nativane.AlignCenter).Children(restock, marked, report)
ui.Window().ID("main").Title("Stock").Width(420).Height(420).Child(
	ui.Column().Padding(12).Gap(8).Align(nativane.AlignStretch).Children(
		table,
		buttons,
		ui.Label().ID("total").BindText(total),
		ui.Label().ID("ends").BindText(ends),
	),
)
```

**TypeScript**

```ts
const buttons = ui.row().gap(8).align("center").child(restock).child(marked).child(report);
ui.window().id("main").title("Stock").width(420).height(420).child(
  ui.column()
    .padding(12)
    .gap(8)
    .align("stretch")
    .child(table)
    .child(buttons)
    .child(ui.label().id("total").text(total))
    .child(ui.label().id("ends").text(ends)),
);
```

**C#**

```csharp
ui.Window().Id("main").Title("Stock").Width(420).Height(420).Child(
    ui.Column().Padding(12).Gap(8).Align(Align.Stretch).Children(
        table,
        ui.Row().Gap(8).Align(Align.Center).Children(restock, marked, report),
        ui.Label().Id("total").Text(total),
        ui.Label().Id("ends").Text(ends)));
```

<!-- end code -->

## The whole program

<!-- code -->

**Rust**

```rust
//! The program of the guide "Many records": the stock of a warehouse.

use nativane::{Align, App, RunError, TextAlign, Ui};

#[derive(Clone)]
struct Item {
    key: String,
    name: String,
    count: u32,
}

/// 10,000 items with made-up names and counts.
fn stock() -> Vec<Item> {
    let kinds = ["Bolt", "Nut", "Washer", "Screw", "Hinge"];
    (0..10_000)
        .map(|n| Item {
            key: n.to_string(),
            name: format!("{} {n:05}", kinds[n % 5]),
            count: (n * 37 % 500) as u32,
        })
        .collect()
}

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.GuideRecords").run(build)
}

fn build(ui: Ui) {
    let items = ui.records(stock(), |item: &Item| item.key.clone());
    let by_name = ui.table_column().id("by-name").text("Name").grow(1);
    let by_count = ui
        .table_column()
        .id("by-count")
        .text("Count")
        .width(90)
        .text_align(TextAlign::End);
    let table = ui
        .table()
        .id("stock")
        .accessible_label("Stock")
        .multiple(true)
        .grow(1)
        .child(by_name)
        .child(by_count)
        .records(items, |item| [item.name.clone(), item.count.to_string()]);

    items.keep_sorted(by_name, |a, b| a.name.cmp(&b.name));
    items.keep_sorted(by_count, |a, b| a.count.cmp(&b.count));

    let chosen = ui.state(Vec::new());
    table
        .selection(chosen)
        .on_change(move |keys| chosen.set(keys));
    let restock = ui
        .button()
        .id("restock")
        .text("Add 100")
        .enabled(chosen.map(|keys| !keys.is_empty()))
        .on_click(move || {
            for key in chosen.get() {
                items.update(&key, |item| item.count += 100);
            }
        });
    let marked = ui
        .label()
        .id("chosen")
        .grow(1)
        .text(chosen.map(|keys| format!("{} chosen", keys.len())));

    let total = items.map(|all| {
        let pieces: u32 = all.iter().map(|item| item.count).sum();
        format!("{} items, {pieces} pieces", all.len())
    });
    let ends = ui.state(String::new());
    let report = ui.button().id("report").text("Report").on_click(move || {
        let all = items.all();
        if let (Some(first), Some(last)) = (all.first(), all.last()) {
            ends.set(format!("From {} to {}", first.name, last.name));
        }
    });

    let buttons = ui
        .row()
        .gap(8)
        .align(Align::Center)
        .child(restock)
        .child(marked)
        .child(report);
    ui.window()
        .id("main")
        .title("Stock")
        .width(420)
        .height(420)
        .child(
            ui.column()
                .padding(12)
                .gap(8)
                .align(Align::Stretch)
                .child(table)
                .child(buttons)
                .child(ui.label().id("total").text(total))
                .child(ui.label().id("ends").text(ends)),
        );
}
```

**C++**

```cpp
// The program of the guide "Many records": the stock of a warehouse.

#include <nativane.hpp>

#include <string>
#include <vector>

namespace {

struct item {
    std::string key;
    std::string name;
    int count;
};

// 10,000 items with made-up names and counts.
std::vector<item> stock()
{
    const char* kinds[] = {"Bolt", "Nut", "Washer", "Screw", "Hinge"};
    std::vector<item> items;
    for (int n = 0; n < 10'000; ++n) {
        auto number = std::to_string(n);
        auto name = kinds[n % 5] + (" " + std::string(5 - number.size(), '0') + number);
        items.push_back({number, name, n * 37 % 500});
    }
    return items;
}

void build(nativane::ui ui)
{
    auto items = ui.records(stock(), &item::key);
    auto by_name = ui.table_column().id("by-name").text("Name").grow(1);
    auto by_count = ui.table_column()
                        .id("by-count")
                        .text("Count")
                        .width(90)
                        .text_align(nativane::text_align::end);
    auto table = ui.table()
                     .id("stock")
                     .accessible_label("Stock")
                     .multiple(true)
                     .grow(1)
                     .child(by_name)
                     .child(by_count)
                     .records(items, [](const item& i) {
                         return std::vector{i.name, std::to_string(i.count)};
                     });

    items.keep_sorted(by_name, &item::name);
    items.keep_sorted(by_count, &item::count);

    auto chosen = ui.state(std::vector<std::string>{});
    table.selection(chosen).on_change(
        [=](const std::vector<std::string>& keys) { chosen.set(keys); });
    auto restock = ui.button()
                       .id("restock")
                       .text("Add 100")
                       .enabled(chosen.map([](const auto& keys) { return !keys.empty(); }))
                       .on_click([=] {
                           for (const auto& key : chosen.get())
                               items.update(key, [](item& i) { i.count += 100; });
                       });
    auto marked = ui.label().id("chosen").grow(1).text(chosen.map(
        [](const auto& keys) { return std::to_string(keys.size()) + " chosen"; }));

    auto total = items.map([](const std::vector<item>& all) {
        int pieces = 0;
        for (const auto& i : all)
            pieces += i.count;
        return std::to_string(all.size()) + " items, " + std::to_string(pieces) + " pieces";
    });
    auto ends = ui.state("");
    auto report = ui.button().id("report").text("Report").on_click([=] {
        const auto all = items.all();
        if (!all.empty())
            ends.set("From " + all.front().name + " to " + all.back().name);
    });

    auto buttons = ui.row()
                       .gap(8)
                       .align(nativane::align::center)
                       .child(restock)
                       .child(marked)
                       .child(report);
    ui.window().id("main").title("Stock").width(420).height(420).child(
        ui.column()
            .padding(12)
            .gap(8)
            .align(nativane::align::stretch)
            .child(table)
            .child(buttons)
            .child(ui.label().id("total").text(total))
            .child(ui.label().id("ends").text(ends)));
}

} // namespace

int main()
{
    return nativane::app("dev.nativane.GuideRecords").run(build);
}
```

**Python**

```python
"""The program of the guide "Many records": the stock of a warehouse."""

from dataclasses import dataclass, replace

from nativane import Align, App, State, TextAlign, Ui


@dataclass(frozen=True)
class Item:
    key: str
    name: str
    count: int


def stock() -> list[Item]:
    """10,000 items with made-up names and counts."""
    kinds = ["Bolt", "Nut", "Washer", "Screw", "Hinge"]
    return [Item(str(n), f"{kinds[n % 5]} {n:05}", n * 37 % 500) for n in range(10_000)]


def build(ui: Ui) -> None:
    items = ui.records(stock(), key=lambda item: item.key)
    by_name = ui.table_column().id("by-name").text("Name").grow(1)
    by_count = (
        ui.table_column()
        .id("by-count")
        .text("Count")
        .width(90)
        .text_align(TextAlign.END)
    )
    table = (
        ui.table()
        .id("stock")
        .accessible_label("Stock")
        .multiple(True)
        .grow(1)
        .child(by_name)
        .child(by_count)
        .records(items, lambda item: [item.name, str(item.count)])
    )

    items.keep_sorted(by_name, key=lambda item: item.name)
    items.keep_sorted(by_count, key=lambda item: item.count)

    chosen: State[list[str]] = ui.state([])
    table.selection(chosen).on_change(chosen.set)

    def add_100() -> None:
        for key in chosen.get():
            items.update(key, lambda item: replace(item, count=item.count + 100))

    restock = (
        ui.button()
        .id("restock")
        .text("Add 100")
        .enabled(chosen.map(lambda keys: len(keys) > 0))
        .on_click(add_100)
    )
    marked = (
        ui.label()
        .id("chosen")
        .grow(1)
        .text(chosen.map(lambda keys: f"{len(keys)} chosen"))
    )

    total = items.map(
        lambda items: f"{len(items)} items, {sum(i.count for i in items)} pieces"
    )
    ends = ui.state("")

    def report_ends() -> None:
        everything = items.all()
        if everything:
            ends.set(f"From {everything[0].name} to {everything[-1].name}")

    report = ui.button().id("report").text("Report").on_click(report_ends)

    buttons = (
        ui.row().gap(8).align(Align.CENTER).child(restock).child(marked).child(report)
    )
    ui.window().id("main").title("Stock").width(420).height(420).child(
        ui.column()
        .padding(12)
        .gap(8)
        .align(Align.STRETCH)
        .child(table)
        .child(buttons)
        .child(ui.label().id("total").text(total))
        .child(ui.label().id("ends").text(ends))
    )


if __name__ == "__main__":
    App("dev.nativane.GuideRecords").run(build)
```

**Go**

```go
// The program of the guide "Many records": the stock of a warehouse.
package main

import (
	"cmp"
	"fmt"
	"log"
	"strconv"

	nativane "github.com/ventrion/nativane/bindings/go"
)

type Item struct {
	Key, Name string
	Count     int
}

// stock makes 10,000 items with made-up names and counts.
func stock() []Item {
	kinds := []string{"Bolt", "Nut", "Washer", "Screw", "Hinge"}
	items := make([]Item, 10_000)
	for n := range items {
		name := fmt.Sprintf("%s %05d", kinds[n%5], n)
		items[n] = Item{Key: strconv.Itoa(n), Name: name, Count: n * 37 % 500}
	}
	return items
}


func main() {
	if err := nativane.NewApp("dev.nativane.GuideRecords").Run(build); err != nil {
		log.Fatal(err)
	}
}

func build(ui nativane.UI) error {
	items := nativane.NewRecords(ui, stock(), func(item Item) string { return item.Key })
	byName := ui.TableColumn().ID("by-name").Text("Name").Grow(1)
	byCount := ui.TableColumn().ID("by-count").Text("Count").Width(90).
		TextAlign(nativane.TextAlignEnd)
	table := ui.Table().ID("stock").AccessibleLabel("Stock").Multiple(true).Grow(1).
		Children(byName, byCount)
	nativane.TableRecords(table, items, func(item Item) []string {
		return []string{item.Name, strconv.Itoa(item.Count)}
	})

	items.KeepSorted(byName, func(a, b Item) int { return cmp.Compare(a.Name, b.Name) })
	items.KeepSorted(byCount, func(a, b Item) int { return cmp.Compare(a.Count, b.Count) })

	chosen := nativane.NewState(ui, []string{})
	table.BindSelection(chosen).OnChange(chosen.Set)
	restock := ui.Button().ID("restock").Text("Add 100").
		BindEnabled(nativane.Map(chosen, func(keys []string) bool { return len(keys) > 0 })).
		OnClick(func() {
			for _, key := range chosen.Get() {
				items.Update(key, func(item *Item) { item.Count += 100 })
			}
		})
	marked := ui.Label().ID("chosen").Grow(1).
		BindText(nativane.Map(chosen, func(keys []string) string {
			return fmt.Sprint(len(keys), " chosen")
		}))

	total := nativane.MapRecords(items, func(all []Item) string {
		pieces := 0
		for _, item := range all {
			pieces += item.Count
		}
		return fmt.Sprintf("%d items, %d pieces", len(all), pieces)
	})
	ends := nativane.NewState(ui, "")
	report := ui.Button().ID("report").Text("Report").OnClick(func() {
		if all := items.All(); len(all) > 0 {
			ends.Set("From " + all[0].Name + " to " + all[len(all)-1].Name)
		}
	})

	buttons := ui.Row().Gap(8).Align(nativane.AlignCenter).Children(restock, marked, report)
	ui.Window().ID("main").Title("Stock").Width(420).Height(420).Child(
		ui.Column().Padding(12).Gap(8).Align(nativane.AlignStretch).Children(
			table,
			buttons,
			ui.Label().ID("total").BindText(total),
			ui.Label().ID("ends").BindText(ends),
		),
	)
	return nil
}
```

**TypeScript**

```ts
// The program of the guide "Many records": the stock of a warehouse.

import { run, type Ui } from "nativane";

interface Item {
  readonly key: string;
  readonly name: string;
  readonly count: number;
}

/** 10,000 items with made-up names and counts. */
function stock(): Item[] {
  const kinds = ["Bolt", "Nut", "Washer", "Screw", "Hinge"];
  return Array.from({ length: 10_000 }, (_, n) => ({
    key: String(n),
    name: `${kinds[n % 5]} ${String(n).padStart(5, "0")}`,
    count: (n * 37) % 500,
  }));
}

function build(ui: Ui): void {
  const items = ui.records(stock(), (item) => item.key);
  const byName = ui.tableColumn().id("by-name").text("Name").grow(1);
  const byCount = ui.tableColumn().id("by-count").text("Count").width(90).textAlign("end");
  const table = ui.table()
    .id("stock")
    .accessibleLabel("Stock")
    .multiple(true)
    .grow(1)
    .child(byName)
    .child(byCount)
    .records(items, (item) => [item.name, String(item.count)]);

  items.keepSorted(byName, (a, b) => a.name.localeCompare(b.name));
  items.keepSorted(byCount, (a, b) => a.count - b.count);

  const chosen = ui.state<string[]>([]);
  table.selection(chosen).onChange((keys) => chosen.set(keys));

  const add100 = () => {
    for (const key of chosen.get()) {
      items.update(key, (item) => ({ ...item, count: item.count + 100 }));
    }
  };

  const restock = ui.button()
    .id("restock")
    .text("Add 100")
    .enabled(chosen.map((keys) => keys.length > 0))
    .onClick(add100);
  const marked = ui.label()
    .id("chosen")
    .grow(1)
    .text(chosen.map((keys) => `${keys.length} chosen`));

  const total = items.map((items) => {
    const pieces = items.reduce((sum, item) => sum + item.count, 0);
    return `${items.length} items, ${pieces} pieces`;
  });
  const ends = ui.state("");

  const reportEnds = () => {
    const everything = items.all();
    const first = everything.at(0);
    const last = everything.at(-1);
    if (first && last) ends.set(`From ${first.name} to ${last.name}`);
  };

  const report = ui.button().id("report").text("Report").onClick(reportEnds);

  const buttons = ui.row().gap(8).align("center").child(restock).child(marked).child(report);
  ui.window().id("main").title("Stock").width(420).height(420).child(
    ui.column()
      .padding(12)
      .gap(8)
      .align("stretch")
      .child(table)
      .child(buttons)
      .child(ui.label().id("total").text(total))
      .child(ui.label().id("ends").text(ends)),
  );
}

await run("dev.nativane.GuideRecords", build);
```

**C#**

```csharp
// The program of the guide "Many records": the stock of a warehouse.
using System.Collections.Generic;
using System.Linq;
using Nativane;

new App("dev.nativane.GuideRecords").Run(ui =>
{
    var items = ui.Records(Stock(), item => item.Key);
    var byName = ui.TableColumn().Id("by-name").Text("Name").Grow(1);
    var byCount = ui.TableColumn().Id("by-count").Text("Count").Width(90).TextAlign(TextAlign.End);
    var table = ui.Table().Id("stock").AccessibleLabel("Stock").Multiple(true).Grow(1)
        .Children(byName, byCount)
        .Records(items, item => [item.Name, $"{item.Count}"]);

    items.KeepSorted(byName, item => item.Name);
    items.KeepSorted(byCount, item => item.Count);

    var chosen = ui.State<IReadOnlyList<string>>([]);
    table.Selection(chosen).OnChange(chosen.Set);
    var restock = ui.Button().Id("restock").Text("Add 100")
        .Enabled(chosen.Map(keys => keys.Count > 0))
        .OnClick(() =>
        {
            foreach (var key in chosen.Value)
            {
                items.Update(key, item => item with { Count = item.Count + 100 });
            }
        });
    var marked = ui.Label().Id("chosen").Grow(1).Text(chosen.Map(keys => $"{keys.Count} chosen"));

    var total = items.Map(all => $"{all.Count} items, {all.Sum(item => item.Count)} pieces");
    var ends = ui.State("");
    var report = ui.Button().Id("report").Text("Report").OnClick(() =>
    {
        if (items.Count > 0)
        {
            ends.Value = $"From {items[0].Name} to {items[^1].Name}";
        }
    });

    ui.Window().Id("main").Title("Stock").Width(420).Height(420).Child(
        ui.Column().Padding(12).Gap(8).Align(Align.Stretch).Children(
            table,
            ui.Row().Gap(8).Align(Align.Center).Children(restock, marked, report),
            ui.Label().Id("total").Text(total),
            ui.Label().Id("ends").Text(ends)));
});

// 10,000 items with made-up names and counts.
static IEnumerable<Item> Stock()
{
    string[] kinds = ["Bolt", "Nut", "Washer", "Screw", "Hinge"];
    return Enumerable.Range(0, 10_000)
        .Select(n => new Item($"{n}", $"{kinds[n % 5]} {n:00000}", n * 37 % 500));
}

internal sealed record Item(string Key, string Name, int Count);
```

<!-- end code -->

In the Nativane repository, `cargo run -p nativane --example guide_records` starts the Rust program. The other languages are built as their bindings describe: [C++](../../bindings/cpp/README.md), [Python](../../bindings/python/README.md), [Go](../../bindings/go/README.md), [TypeScript](../../bindings/typescript/README.md), [C#](../../skills/nativane/reference/csharp.md#install-it).

## What to look out for

- A key must be unique and not empty. Two records with the same key are an error, and nothing changes.
- Records that are kept sorted have no `sort` and no `insert`, which would be a second order. `put` adds a record, and it goes to its place.
- Do not keep a large list in a state. A change of a state copies or compares the whole list, and a change of a record touches that record only.
- A signal of all records runs after every change. With very large data, keep a total yourself and change it when you change an item.
- Removing many items one by one moves all items after each of them. Call `set` once with the items that stay.

## Where to read on

- The next guide: [A list with controls in its rows](list.md).
- Many records in the reference for [Rust](../../skills/nativane/reference/rust.md#many-records), [C++](../../skills/nativane/reference/cpp.md#many-records), [Python](../../skills/nativane/reference/python.md#many-records), [Go](../../skills/nativane/reference/go.md#many-records), [TypeScript](../../skills/nativane/reference/typescript.md#many-records) and [C#](../../skills/nativane/reference/csharp.md#many-records).
- The `Table` in the reference for [Rust](../../skills/nativane/reference/rust.md#table), [C++](../../skills/nativane/reference/cpp.md#table), [Python](../../skills/nativane/reference/python.md#table), [Go](../../skills/nativane/reference/go.md#table), [TypeScript](../../skills/nativane/reference/typescript.md#table) and [C#](../../skills/nativane/reference/csharp.md#table). A table also takes a context menu, shown there.
