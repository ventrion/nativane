// The program of the guide "A list with controls in its rows": a shopping list.

import { run, type Records, type Row, type Signal, type Ui } from "nativane";

// snippet: record
interface Item {
  readonly key: string;
  readonly name: string;
  readonly isBought: boolean;
}

function item(number: number, name: string): Item {
  return { key: String(number), name, isBought: false };
}
// end: record

function build(ui: Ui): void {
  // snippet: records
  const first = [item(1, "Bread"), item(2, "Milk"), item(3, "Apples")];
  const items = ui.records(first, (item) => item.key);
  const left = items.map((all) => `${all.filter((item) => !item.isBought).length} to buy`);
  // end: records

  // snippet: list
  // The key of the row whose name field gets the focus when it is built.
  const wanted = new Set<string>();
  const shopping = ui.list().id("items").accessibleLabel("Shopping list").grow(1);
  shopping.records(items, (record) => row(ui, items, record, wanted));
  // end: list

  // snippet: add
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
  // end: add

  // snippet: window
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
  // end: window
}

// snippet: row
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
  // snippet: focus
  if (wanted.delete(key)) name.focus();
  // end: focus
  const remove = ui.button()
    .id(`remove-${key}`)
    .text("Remove")
    .onClick(() => items.remove(key));
  return ui.row().gap(8).align("center").child(bought).child(name).child(remove);
}
// end: row

await run("dev.nativane.GuideList", build);
