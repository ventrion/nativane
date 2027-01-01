// Records that a click on a header sorts, and that stay sorted.

import assert from "node:assert/strict";
import { test } from "node:test";

import type { NativaneError } from "../src/errors.ts";
import type { Table, TableColumn, Ui } from "../src/generated.ts";
import type { Records } from "../src/records.ts";
import { childOf, described, perform, rows, run, type Steps, until } from "./support.ts";

interface File {
  name: string;
  size: number;
}

const file = (name: string, size: number): File => ({ name, size });
const byName = (a: File, b: File): number => a.name < b.name ? -1 : a.name > b.name ? 1 : 0;
const bySize = (a: File, b: File): number => a.size - b.size;

/** A Table with a column for the name and one for the size, of `c2 a1 d1 b2`. */
class Scene {
  readonly ui: Ui;
  readonly files: Records<File>;
  readonly name: TableColumn;
  readonly size: TableColumn;
  readonly table: Table;

  constructor(ui: Ui) {
    this.ui = ui;
    const all = [file("c", 2), file("a", 1), file("d", 1), file("b", 2)];
    this.files = ui.records(all, (file) => file.name);
    this.name = ui.tableColumn().text("Name");
    this.size = ui.tableColumn().text("Size");
    this.table = this.shows(this.name, this.size);
  }

  shows(...columns: TableColumn[]): Table {
    // As high as all rows: what a Table shows is what is in view.
    const table = this.ui.table().multiple(true).height(400)
      .records(this.files, (file) => [file.name, `${file.size}`].slice(0, columns.length))
      .children(...columns);
    this.ui.window().child(table);
    return table;
  }

  keep(): void {
    this.files.keepSorted(this.name, byName);
    this.files.keepSorted(this.size, bySize);
  }

  /** What a Table shows, such as `a1 b2`, with a `*` for what is selected. */
  shown(table = this.table): string {
    return rows(table).split(" in view")[1]!.split(", ").slice(1).map((row) => {
      const [key, cells] = row.split("=") as [string, string];
      return (key.startsWith("*") ? "*" : "") + cells.replaceAll("|", "");
    }).join(" ");
  }

  *expect(expected: string, table = this.table): Steps {
    const end = performance.now() + 5_000;
    do yield; while (this.shown(table) !== expected && performance.now() < end);
    assert.equal(this.shown(table), expected);
  }

  /** A click on the header of a column, by its place. */
  click(column: number, table = this.table): void {
    perform(childOf(table, column), "click");
  }

  /** Those of the two columns, `^` for ascending, `v` for descending. */
  arrows(): string {
    return [this.name, this.size].map((column) => {
      const text = described(column);
      return text.includes("(Ascending)") ? "^" : text.includes("(Descending)") ? "v" : "-";
    }).join("");
  }
}

/** Returns the errors. */
async function inScene(steps: (scene: Scene) => Steps): Promise<string[]> {
  const errors: NativaneError[] = [];
  await run(function* (ui) {
    const scene = new Scene(ui);
    yield;
    yield* steps(scene);
  }, (error) => errors.push(error));
  return errors.map((error) => `${error.method}: ${error.reason}`);
}

test("the first column sorts, and a click changes it", async () => {
  const errors = await inScene(function* (scene) {
    scene.keep();
    yield* scene.expect("a1 b2 c2 d1");
    const seen = [scene.arrows()];
    for (const column of [0, 0, 1, 1, 0]) {
      scene.click(column);
      yield;
      seen.push(`${scene.arrows()} ${scene.shown()}`);
    }
    assert.deepEqual(seen, [
      "^-",
      "v- d1 c2 b2 a1",
      "^- a1 b2 c2 d1",
      // Those of one size keep their order, also when reversed.
      "-^ a1 d1 b2 c2",
      "-v b2 c2 a1 d1",
      "^- a1 b2 c2 d1",
    ]);
  });
  assert.deepEqual(errors, []);
});

test("the click of the application runs after the records are sorted", async () => {
  for (const isSetBefore of [true, false]) {
    const seen: string[] = [];
    const errors = await inScene(function* (scene) {
      const hear = (): void => {
        seen.push(scene.files.all().map((file) => file.name).join(""));
      };
      if (isSetBefore) scene.size.onClick(hear);
      scene.keep();
      if (!isSetBefore) scene.size.onClick(() => assert.fail()).onClick(hear);
      yield;
      scene.click(1);
      yield;
      scene.click(1);
      yield;
    });
    // It sees the new order.
    assert.deepEqual(seen, ["adbc", "bcad"]);
    assert.deepEqual(errors, []);
  }
});

test("a new or changed record goes to its place", async () => {
  const errors = await inScene(function* (scene) {
    const { files } = scene;
    scene.keep();
    yield;
    scene.click(1);
    scene.table.selection(["a"]);
    yield* scene.expect("*a1 d1 b2 c2");
    // After those that are equal to it.
    files.put(file("e", 1));
    yield* scene.expect("*a1 d1 e1 b2 c2");
    // Before those equal to it, when it moves down.
    files.update("a", (file) => ({ ...file, size: 2 }));
    yield* scene.expect("d1 e1 *a2 b2 c2");
    // And after them, when it moves up.
    files.put(file("c", 1));
    yield* scene.expect("d1 e1 c1 *a2 b2");
    // One that may stay does.
    files.put(file("e", 2));
    files.update("e", (file) => ({ ...file, size: 1 }));
    yield* scene.expect("d1 c1 e1 *a2 b2");
    files.remove("d");
    yield* scene.expect("c1 e1 *a2 b2");
    files.set([file("y", 3), file("x", 1), file("z", 1)]);
    yield* scene.expect("x1 z1 y3");
    assert.deepEqual(files.get("y"), file("y", 3));
    // The order is theirs: nothing else gives them another.
    files.sort(byName);
    files.insert(0, file("w", 9));
    yield;
    assert.equal(scene.shown(), "x1 z1 y3");
  });
  const why = "these records are kept sorted: put gives a record its place, and a click on a " +
    "column sorts them";
  assert.deepEqual(errors, [`Records.sort: ${why}`, `Records.insert: ${why}`]);
});

test("other tables and columns", async () => {
  const errors = await inScene(function* (scene) {
    const { files, ui } = scene;
    const other = ui.tableColumn().text("Name");
    const second = scene.shows(other);
    scene.keep();
    files.keepSorted(other, byName);
    // A window that is made now has its controls a turn later.
    yield;
    yield;
    scene.click(0, second);
    scene.click(0, second);
    yield* scene.expect("d1 c2 b2 a1");
    yield* scene.expect("d c b a", second);
    assert.equal(scene.arrows(), "--");
    // Named again, a column has the new order, and keeps its direction.
    files.keepSorted(other, bySize);
    yield* scene.expect("c2 b2 d1 a1");
    // A column sorts the records that named it last.
    const others = ui.records([file("y", 1), file("x", 2)], (file) => file.name);
    others.keepSorted(scene.name, byName);
    yield;
    assert.equal(scene.arrows(), "^-");
    scene.click(0);
    yield;
    assert.deepEqual(others.all().map((file) => file.name), ["y", "x"]);
    yield* scene.expect("c2 b2 d1 a1");
    // Without its column the order stays.
    second.destroy();
    files.put(file("aa", 7));
    yield* scene.expect("aa7 c2 b2 d1 a1");
    files.keepSorted(other, byName);
    yield* scene.expect("aa7 c2 b2 d1 a1");
  });
  assert.deepEqual(errors, ["Records.keepSorted: the node was destroyed"]);
});

test("an order that contradicts itself loses no record", async () => {
  const errors = await inScene(function* (scene) {
    const { files } = scene;
    files.put(file("n", NaN));
    scene.keep();
    yield;
    scene.click(1);
    files.put(file("e", 3));
    files.put(file("n", 0));
    files.put(file("n", NaN));
    yield;
    scene.click(1);
    yield;
    assert.equal(files.all().map((file) => file.name).sort().join(""), "abcden");
    for (const name of "abcden") assert.equal(files.get(name)!.name, name);
  });
  assert.deepEqual(errors, []);
});

test("a click whose order fails changes nothing", async () => {
  let heard = 0;
  const errors = await inScene(function* (scene) {
    let fails = false;
    scene.files.keepSorted(scene.name, byName);
    scene.files.keepSorted(scene.size, (a, b) => {
      if (fails) throw new RangeError("no size");
      return bySize(a, b);
    });
    scene.size.onClick(() => heard += 1);
    yield* scene.expect("a1 b2 c2 d1");
    fails = true;
    scene.click(1);
    yield* until(() => heard === 1);
    assert.equal(scene.shown(), "a1 b2 c2 d1");
    assert.equal(scene.arrows(), "^-");
  });
  assert.deepEqual(errors, [
    "Records.keepSorted: the function has thrown RangeError: no size",
  ]);
});

test("a wrong call is an error", async () => {
  const errors = await inScene(function* (scene) {
    const { files } = scene;
    const any = files as any;
    any.keepSorted(scene.table, byName);
    any.keepSorted(undefined, byName);
    any.keepSorted(scene.name, 3);
    let isFirst = true;
    files.keepSorted(scene.name, (a, b) => {
      if (isFirst) files.keepSorted(scene.size, bySize);
      isFirst = false;
      return byName(a, b);
    });
    files.keepSorted(scene.size, (a, b) => bySize(a, b) > 0 as unknown as number);
    yield;
    scene.click(1);
    yield* scene.expect("a1 b2 c2 d1");
  });
  const start = "Records.keepSorted: ";
  assert.deepEqual(errors, [
    `${start}takes a TableColumn, not an object of the class Table`,
    `${start}takes a TableColumn, not undefined`,
    `${start}takes a function, not 3`,
    `${start}nothing can be changed while a signal, a text of a row or an order is computed`,
    `${start}the function has to return a number, as that of \`Array.sort\`, not true`,
  ]);
});
