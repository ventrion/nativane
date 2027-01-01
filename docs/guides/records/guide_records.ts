// The program of the guide "Many records": the stock of a warehouse.

import { run, type Ui } from "nativane";

// snippet: record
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
// end: record

function build(ui: Ui): void {
  // snippet: table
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
  // end: table

  // snippet: sort
  items.keepSorted(byName, (a, b) => a.name.localeCompare(b.name));
  items.keepSorted(byCount, (a, b) => a.count - b.count);
  // end: sort

  // snippet: selection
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
  // end: selection

  // snippet: all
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
  // end: all

  // snippet: window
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
  // end: window
}

await run("dev.nativane.GuideRecords", build);
