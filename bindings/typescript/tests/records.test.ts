// Records and the Table that shows them.

import assert from "node:assert/strict";
import { test } from "node:test";

import { Application } from "../src/application.ts";
import type { NativaneError } from "../src/errors.ts";
import type { Table, Ui } from "../src/generated.ts";
import type { Records } from "../src/records.ts";
import {
  perform,
  refusal,
  rows,
  run,
  runToEnd,
  type Steps,
  until,
  untilCollected,
} from "./support.ts";

interface File {
  name: string;
  size: number;
}

const file = (name: string, size: number): File => ({ name, size });
const byName = (a: File, b: File): number => a.name < b.name ? -1 : a.name > b.name ? 1 : 0;
const bySize = (a: File, b: File): number => a.size - b.size;
const COMPUTES = "nothing can be changed while a signal, a text of a row or an order is computed";

/** What a Table shows, such as `a4 b3`, with a `*` for what is selected. */
function shown(table: Table): string {
  return rows(table).split(" in view")[1]!.split(", ").slice(1).map((row) => {
    const [key, cells] = row.split("=") as [string, string | undefined];
    return (key.startsWith("*") ? "*" : "") + (cells ?? "").replaceAll("|", "");
  }).join(" ");
}

/** An application with a Table of files, `a` to `d`. */
class Scene {
  readonly ui: Ui;
  readonly files: Records<File>;
  readonly table: Table;
  /** The names for which texts were made since the last look. */
  asked = "";
  readonly #errors: NativaneError[];

  constructor(ui: Ui, errors: NativaneError[]) {
    this.ui = ui;
    this.#errors = errors;
    this.files = ui.records([..."abcd"].map((n, i) => file(n, 4 - i)), (file) => file.name);
    this.table = this.shows(this.files, (file) => {
      this.asked += file.name;
      return [file.name, `${file.size}`];
    }, 2);
  }

  /** A Table in a window of its own. */
  shows<T>(records: Records<T>, texts: (record: T) => string[], columns: number): Table {
    const table = this.ui.table().multiple(true).records(records, texts);
    for (let i = 0; i < columns; i++) table.child(this.ui.tableColumn());
    this.ui.window().child(table);
    return table;
  }

  /** In a later turn if it is not there yet. */
  *expect(expected: string, table = this.table): Steps {
    yield;
    const end = performance.now() + 5_000;
    while (shown(table) !== expected && performance.now() < end) yield;
    assert.equal(shown(table), expected);
  }

  /** The errors since the last look, without their places. */
  told(): string[] {
    return this.#errors.splice(0).map((error) => {
      assert.match(error.file!, /records\.test\.ts$/);
      return `${error.method}: ${error.reason}`;
    });
  }
}

async function inScene(steps: (scene: Scene) => Steps): Promise<void> {
  const errors: NativaneError[] = [];
  await run(function* (ui) {
    const scene = new Scene(ui, errors);
    yield;
    yield* scene.expect("a4 b3 c2 d1");
    scene.asked = "";
    yield* steps(scene);
    yield;
    yield;
    assert.deepEqual(scene.told(), []);
  }, (error) => errors.push(error));
}

test("every change reaches the table", () =>
  inScene(function* (scene) {
    const { files } = scene;
    files.put(file("e", 9));
    yield* scene.expect("a4 b3 c2 d1 e9");
    files.put(file("b", 7));
    yield* scene.expect("a4 b7 c2 d1 e9");
    files.insert(0, file("z", 5));
    files.insert(6, file("y", 5));
    yield* scene.expect("z5 a4 b7 c2 d1 e9 y5");
    assert.equal(files.remove("b"), true);
    yield* scene.expect("z5 a4 c2 d1 e9 y5");
    files.sort(bySize);
    yield* scene.expect("d1 c2 a4 z5 y5 e9");
    // Equal ones keep their order.
    files.sort((a, b) => bySize(b, a));
    yield* scene.expect("e9 z5 y5 a4 c2 d1");
    // Each is still found by its key.
    for (const name of "dcazye") {
      assert.equal(files.update(name, (file) => ({ ...file, size: file.size + 10 })), true);
      assert.equal(files.get(name)!.name, name);
    }
    yield* scene.expect("e19 z15 y15 a14 c12 d11");
    files.set(new Set([file("x", 1), file("a", 2)]));
    yield* scene.expect("x1 a2");
    assert.deepEqual(files.get("a"), file("a", 2));
    assert.equal(files.get("b"), undefined);
    const all = files.all();
    assert.deepEqual(all, [file("x", 1), file("a", 2)]);
    all.length = 0;
    assert.equal(files.all().length, 2);
    assert.equal(String(files), "<Records 2>");
  }));

test("one change asks for one row, and none for nothing", () =>
  inScene(function* (scene) {
    const { files } = scene;
    files.update("c", (file) => ({ ...file, size: 5 }));
    files.put(file("d", 5));
    yield* scene.expect("a4 b3 c5 d5");
    assert.equal(scene.asked, "cd");
    scene.asked = "";
    assert.equal(files.update("missing", () => assert.fail()), false);
    assert.equal(files.remove("missing"), false);
    // They are in this order.
    files.sort(byName);
    yield;
    assert.equal(scene.asked, "");
  }));

test("a signal follows the records", () =>
  inScene(function* (scene) {
    const { files, ui } = scene;
    let runs = 0;
    const sizes = files.map((files) => {
      runs += 1;
      return files.map((file) => file.size);
    });
    assert.deepEqual(sizes.get(), [4, 3, 2, 1]);
    files.sort(bySize);
    files.update("a", (file) => ({ ...file, size: 0 }));
    assert.deepEqual(sizes.get(), [1, 2, 3, 0]);
    assert.equal(runs, 2);
    // Also if the function gives the array itself, which is the same one.
    const count = files.map((files) => files).map((files) => files.length);
    files.put(file("e", 1));
    assert.equal(count.get(), 5);
    ui.label().text(count.map(String));
  }));

test("several tables, until they get others or go", () =>
  inScene(function* (scene) {
    const { files, ui } = scene;
    const second = scene.shows(files, (file) => [file.name.toUpperCase()], 1);
    yield* scene.expect("A B C D", second);
    files.remove("a");
    yield* scene.expect("B C D", second);
    yield* scene.expect("b3 c2 d1");

    const others = ui.records([1, 2], String);
    scene.table.records(others, (n) => [`${n}`, "!"]);
    yield* scene.expect("1! 2!");
    // Neither changes what the other one has.
    files.set([]);
    yield* scene.expect("1! 2!");
    yield* scene.expect("", second);
    others.put(3);
    yield* scene.expect("1! 2! 3!");
    second.destroy();
    files.put(file("e", 1));
    yield;
  }));

test("a table that is gone before the start keeps nothing from it", async () => {
  await run(function* (ui) {
    ui.window();
    const names = ui.records(["a"], (name) => name);
    const gone = ui.table().child(ui.tableColumn()).records(names, (name) => [name]);
    gone.destroy();
    names.put("b");
    yield;
  });
});

test("a change may change the records itself", () =>
  inScene(function* (scene) {
    const { files } = scene;
    const isThere = files.update("b", (b) => {
      files.remove("a");
      files.insert(0, file("z", 0));
      files.insert(0, file("y", 0));
      return { ...b, size: 8 };
    });
    assert.equal(isThere, true);
    yield* scene.expect("y0 z0 b8 c2 d1");
    // It was there.
    assert.equal(files.update("c", (c) => (files.remove("c"), { ...c, size: 8 })), true);
    yield* scene.expect("y0 z0 b8 d1");
  }));

test("the selection goes with the record", () =>
  inScene(function* (scene) {
    const { files, table, ui } = scene;
    const chosen = ui.state(["b"]);
    const submitted: string[][] = [];
    table.selection(chosen).onChange((keys) => chosen.set(keys));
    table.onSubmit(() => submitted.push(chosen.get()));
    files.sort(bySize);
    yield* scene.expect("d1 c2 *b3 a4");
    // Without a rest between the change and the user.
    files.put(file("ä", 9));
    yield;
    perform(table, "select a d");
    yield;
    assert.deepEqual(chosen.get(), ["d", "a"]);
    perform(table, "submit");
    yield;
    chosen.set(["ä", "gone"]);
    yield* scene.expect("d1 c2 b3 a4 *ä9");
    assert.deepEqual(submitted, [["d", "a"]]);
  }));

test("a new record is scrolled to", () =>
  inScene(function* (scene) {
    scene.files.set(Array.from({ length: 200 }, (_, n) => file(`${n}`, n)));
    scene.files.put(file("last", 0));
    assert.equal(scene.table.scrollTo("last"), scene.table);
    yield* until(() => shown(scene.table).endsWith("last0"));
  }));

test("any changes give what a plain array gives", async () => {
  const errors: NativaneError[] = [];
  await run(function* (ui) {
    const scene = new Scene(ui, errors);
    yield;
    const { files } = scene;
    let seed = 7;
    const below = (n: number): number => {
      seed = (seed * 48271) % 2147483647;
      return seed % n;
    };
    let plain: File[] = [];
    files.set([]);
    for (let turn = 0; turn < 600; turn++) {
      const key = `${below(8)}`;
      const size = below(4);
      const place = plain.findIndex((file) => file.name === key);
      switch (below(7)) {
        case 0:
        case 1:
          files.put(file(key, size));
          plain[place < 0 ? plain.length : place] = file(key, size);
          break;
        case 2: {
          const index = below(plain.length + 1);
          files.insert(index, file(key, size));
          if (place < 0) plain.splice(index, 0, file(key, size));
          break;
        }
        case 3:
          assert.equal(files.update(key, (file) => ({ ...file, size })), place >= 0);
          if (place >= 0) plain[place] = file(key, size);
          break;
        case 4:
          assert.equal(files.remove(key), place >= 0);
          if (place >= 0) plain.splice(place, 1);
          break;
        case 5: {
          const compare = below(2) === 0 ? bySize : (a: File, b: File) => bySize(b, a);
          files.sort(compare);
          plain = plain.toSorted(compare);
          break;
        }
        default:
          yield;
      }
      if (turn % 3 === 0) {
        for (let n = 0; n < 8; n++) {
          assert.deepEqual(files.get(`${n}`), plain.find((file) => file.name === `${n}`));
        }
      }
      assert.deepEqual(files.map((all) => [...all]).get(), plain);
    }
    yield* scene.expect(plain.map((file) => `${file.name}${file.size}`).join(" "));
  }, (error) => errors.push(error));
  // Those that were there.
  assert.ok(errors.length > 0);
  assert.deepEqual([...new Set(errors.map((error) => error.method))], ["Records.insert"]);
});

test("a wrong call is an error and changes nothing", () =>
  inScene(function* (scene) {
    const { files, ui } = scene;
    const any = files as any;
    files.insert(0, file("b", 1));
    files.insert(5, file("e", 1));
    files.insert(-1, file("e", 1));
    files.set([file("x", 1), file("y", 1), file("x", 2)]);
    assert.equal(files.update("a", (file) => ({ ...file, name: "b" })), true);
    files.put(file("", 1));
    files.insert(0, file("", 1));
    files.set([file("x", 1), file("", 1)]);
    any.put(file(5 as unknown as string, 1));
    files.put(file("\ud800", 1));
    any.set(5);
    any.set("ab");
    any.set(undefined);
    any.update("a", () => {});
    assert.equal(any.update("a", 5), false);
    any.sort(5);
    any.sort((a: File, b: File) => a.size > b.size);
    assert.equal(any.get(5), undefined);
    assert.equal(ui.records([1, 1], String).all().length, 0);
    assert.equal(ui.records("a", String).all().length, 0);
    yield* scene.expect("a4 b3 c2 d1");
    assert.equal(scene.asked, "");
    assert.deepEqual(scene.told(), [
      'Records.insert: two records have the key "b"',
      "Records.insert: there is no record 5, counted from 0, among 4",
      "Records.insert: takes a position counted from 0, not -1",
      'Records.set: two records have the key "x"',
      'Records.update: the key of a record cannot change from "a" to "b", put another record in',
      "Records.put: the key of a record cannot be empty",
      "Records.insert: the key of a record cannot be empty",
      "Records.set: the key of a record cannot be empty",
      "Records.put: the key of a record has to be a string, not 5",
      "Records.put: the key of a record has to be a string without halves of surrogate pairs, " +
      "not a string",
      "Records.set: takes several records, in an array for example, not 5",
      "Records.set: takes several records, in an array for example, not a string",
      "Records.set: takes several records, in an array for example, not undefined",
      "Records.update: the function has returned undefined, not the new record",
      "Records.update: takes a function, not 5",
      "Records.sort: takes a function, not 5",
      "Records.sort: the function has to return a number, as that of `Array.sort`, not false",
      "Records.get: takes a key, a string, not 5",
      'Ui.records: two records have the key "1"',
      "Ui.records: takes several records, in an array for example, not a string",
    ]);
  }));

test("what only computes changes nothing", () =>
  inScene(function* (scene) {
    const { files, table, ui } = scene;
    const state = ui.state(0);
    let isFirst = true;
    files.sort((a, b) => {
      // Reading is allowed.
      if (isFirst) {
        isFirst = false;
        assert.ok(files.get("b"));
        assert.equal(files.remove("a"), false);
        state.set(1);
      }
      return bySize(a, b);
    });
    yield* scene.expect("d1 c2 b3 a4");
    assert.equal(state.get(), 0);
    assert.deepEqual(scene.told(), [`Records.remove: ${COMPUTES}`, `State.set: ${COMPUTES}`]);

    table.records(files, (file) => {
      files.set([]);
      return [file.name, ""];
    });
    yield* scene.expect("d c b a");
    yield;
    assert.deepEqual(scene.told(), Array(4).fill(`Records.set: ${COMPUTES}`));

    const count = files.map((all) => {
      files.sort(byName);
      return all.length;
    });
    assert.equal(count.get(), 4);
    const numbers = ui.records([1], (n) => {
      files.set([]);
      return String(n);
    });
    assert.equal(numbers.get("1"), 1);
    yield;
    yield;
    assert.deepEqual(scene.told(), [`Records.sort: ${COMPUTES}`, `Records.set: ${COMPUTES}`]);
  }));

test("a record that was replaced meanwhile", () =>
  inScene(function* (scene) {
    const { files } = scene;
    const whileChanged = (change: () => void) => (file: File): File => {
      change();
      return { ...file, size: file.size + 1 };
    };
    files.update("a", whileChanged(() => files.update("a", (a) => ({ ...a, size: 99 }))));
    files.update("b", whileChanged(() => files.put(file("b", 98))));
    const every = [file("a", 99), file("b", 98), file("c", 97), file("d", 1)];
    files.update("c", whileChanged(() => files.set(every)));
    files.update("d", whileChanged(() => {
      files.remove("d");
      files.put(file("d", 96));
    }));
    yield* scene.expect("a99 b98 c97 d96");
    assert.deepEqual(
      scene.told(),
      [..."abcd"].map((key) =>
        `Records.update: the record "${key}" was replaced while \`update\` changed it: make all ` +
        "of the change in one `update`"
      ),
    );
    // What moves a record or changes another one replaces nothing.
    files.update("a", whileChanged(() => {
      files.put(file("b", 1));
      files.sort(bySize);
    }));
    yield* scene.expect("b1 d96 c97 a100");
  }));

test("a row that fails stays empty", () =>
  inScene(function* (scene) {
    const { files, table } = scene;
    const answers = new Map<string, unknown>();
    const texts = (file: File): string[] => {
      const answer = answers.get(file.name) ?? [file.name, "!"];
      if (answer instanceof Error) throw answer;
      return answer as string[];
    };
    table.records(files, texts);
    yield* scene.expect("a! b! c! d!");
    const wrong = [new RangeError("no"), ["b"], ["b", "!", "!"], "b!", 0, ["b", 5]];
    for (const [number, answer] of wrong.entries()) {
      answers.set("b", answer);
      files.put(file("b", number));
      yield* scene.expect("a!  c! d!");
      yield;
    }
    const start = "Table.records: the function";
    const each = `${start} has to return a text for each column, of which there are 2, not`;
    const array = `${start} has to return an array of strings, not`;
    assert.deepEqual(scene.told(), [
      `${start} has thrown RangeError: no`,
      `${each} 1 as for the record "b"`,
      `${each} 3 as for the record "b"`,
      `${array} a string, as for the record "b"`,
      `${array} 0, as for the record "b"`,
      `${array} an array, as for the record "b"`,
    ]);
    answers.clear();
    files.sort(bySize);
    yield* scene.expect("d! c! a! b!");
  }));

test("what a function throws leaves the method", () =>
  inScene(function* (scene) {
    const { files, ui } = scene;
    const fail = (): never => {
      throw new RangeError("no");
    };
    const calls = [
      () => files.update("a", fail),
      () => files.sort(fail),
      () => ui.records([1], fail),
      () => files.map(fail),
      () => files.keepSorted(ui.tableColumn(), fail),
      () => files.put(null as unknown as File),
    ];
    for (const [i, call] of calls.entries()) {
      assert.throws(call, i < 5 ? RangeError : TypeError);
    }
    // And nothing is left over from it.
    files.update("a", (file) => ({ ...file, size: 9 }));
    files.put(file("a", 8));
    yield* scene.expect("a8 b3 c2 d1");
  }));

test("wrong records of a table, and those of another application", async () => {
  const app = new Application("dev.nativane.Other");
  let foreign!: Records<number>;
  app.build((ui) => {
    foreign = ui.records([1, 2], String);
    ui.window();
    ui.quit();
  });
  const texts = (n: number): string[] => [String(n)];
  assert.deepEqual(
    refusal((ui) => {
      const table = ui.table() as any;
      const own = ui.records([1], String);
      table.records(foreign, texts).records([1], texts).records(own, "n").scrollTo(1);
    }),
    [
      "Table.records: the signals or nodes belong to different applications",
      "Table.records: takes records, which `ui.records` makes, not [ 1 ]",
      'Table.records: takes a function, not "n"',
      "Table.scrollTo: takes a key, a string, not 1",
    ],
  );
  await runToEnd(app);
});

test("100,000 records are no more trouble than ten", () =>
  inScene(function* (scene) {
    const { files } = scene;
    files.set(Array.from({ length: 100_000 }, (_, n) => file(`${n}`, n)));
    yield;
    scene.asked = "";
    for (let n = 0; n < 1000; n++) {
      files.update(`${n * 97}`, (file) => ({ ...file, size: 0 }));
    }
    for (let n = 0; n < 1000; n++) files.insert(0, file(`new ${n}`, 1));
    assert.equal(files.get("99999")!.size, 99999);
    yield* until(() => rows(scene.table).startsWith("101000 rows"));
    assert.ok(scene.asked.length < 2000);
  }));

test("a table keeps its records and function until it goes", async () => {
  await run(function* (ui) {
    const held: Record<string, WeakRef<object>> = {};
    const others = ui.records([2], String);
    const column = ui.column();
    ui.window().child(column);
    const make = (name: string): Table => {
      const thing = {};
      held[name] = new WeakRef(thing);
      const records = ui.records([1], String);
      const table = ui.table().child(ui.tableColumn());
      // Holds the records, their function and the Table.
      table.records(records, (n) => [`${records.get("1")} ${n} ${thing} ${table.handle_}`]);
      column.child(table);
      return table;
    };
    make("stays");
    make("goes").destroy();
    make("replaced").records(others, (n) => [String(n)]);
    yield;
    yield* untilCollected(() => !held["goes"]!.deref() && !held["replaced"]!.deref());
    assert.ok(held["stays"]!.deref());
  });
});

test("a text of a row with half of a character is an error, and the row stays empty", async () => {
  const errors: NativaneError[] = [];
  await run(function* (ui) {
    const files = ui.records([file("a", 1), file("b\ud83d", 2)], ({ size }) => `${size}`);
    const table = ui.table().child(ui.tableColumn()).records(files, ({ name }) => [name]);
    ui.window().child(table);
    yield* until(() => errors.length > 0);
    assert.doesNotMatch(rows(table), /\ufffd/);
  }, (error) => errors.push(error));
  assert.equal(errors.length, 1);
  assert.match(errors[0]!.message, /^Table\.records: .*without halves of surrogate pairs.*"2".*\(records\./);
});
