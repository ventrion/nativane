// The rows of a List, which a function of the application builds, and when the handler for
// errors runs.

import assert from "node:assert/strict";
import { test } from "node:test";

import { Application } from "../src/application.ts";
import type { NativaneError } from "../src/errors.ts";
import type { List, Message, Ui, Window } from "../src/generated.ts";
import type { Child } from "../src/node.ts";
import type { Records } from "../src/records.ts";
import type { Signal, State } from "../src/signal.ts";
import {
  childOf,
  perform,
  printed,
  rows,
  run,
  runToEnd,
  type Steps,
  until,
  untilCollected,
} from "./support.ts";

interface Task {
  key: string;
  title: string;
}

const tasksUpTo = (count: number): Task[] =>
  Array.from({ length: count }, (_, n) => ({ key: `${n}`, title: `t${n}` }));

/** The texts of the rows in view, such as `a b`, with `?` for an empty one. */
const shown = (list: List): string =>
  rows(list).split(" in view")[1]!.split(", ").slice(1).map((row) => row.split("=")[1] || "?")
    .join(" ");

class Scene {
  readonly ui: Ui;
  readonly tasks: Records<Task>;
  readonly list: List;
  readonly window: Window;
  readonly column;
  /** The titles for which rows were built since the last look. */
  built: string[] = [];

  constructor(ui: Ui, count: number) {
    this.ui = ui;
    this.tasks = ui.records(tasksUpTo(count), (task) => task.key);
    this.list = ui.list().rowHeight(20).height(100);
    this.column = ui.column().child(this.list);
    this.window = ui.window().child(this.column);
  }

  readonly titles = (task: Signal<Task>): Child => {
    this.built.push(task.get().title);
    return this.ui.label().text(task.map((task) => task.title));
  };

  *expect(expected: string): Steps {
    const end = performance.now() + 5_000;
    do yield; while (shown(this.list) !== expected && performance.now() < end);
    assert.equal(shown(this.list), expected);
  }
}

/** Returns the errors, with `untold` for those that the steps have not looked at. */
async function inList(
  count: number,
  steps: (scene: Scene, told: () => string[]) => Steps,
): Promise<void> {
  const errors: NativaneError[] = [];
  const told = (): string[] =>
    errors.splice(0).map((error) => `${error.method}: ${error.reason}`);
  await run(function* (ui) {
    const scene = new Scene(ui, count);
    yield;
    yield* steps(scene, told);
    yield;
    yield;
    assert.deepEqual(told(), []);
  }, (error) => {
    assert.match(error.file!, /rows\.test\.ts$/);
    errors.push(error);
  });
}

test("rows follow their records", () =>
  inList(3, function* (scene) {
    const { list, tasks } = scene;
    let first!: Signal<Task>;
    const before = list.records(tasks, (task) => {
      if (task.get().key === "0") first = task;
      return scene.titles(task);
    });
    assert.equal(before, list);
    yield* scene.expect("t0 t1 t2");
    scene.built = [];
    tasks.update("1", (task) => ({ ...task, title: "one" }));
    yield* scene.expect("t0 one t2");
    tasks.put({ key: "2", title: "two" });
    yield* scene.expect("t0 one two");
    assert.deepEqual(scene.built, []);
    tasks.insert(0, { key: "n", title: "new" });
    yield* scene.expect("new t0 one two");
    tasks.sort((a, b) => a.title < b.title ? -1 : 1);
    yield* scene.expect("new one t0 two");
    // A row stays with its record.
    assert.deepEqual(scene.built, ["new"]);
    assert.equal(tasks.remove("0"), true);
    yield* scene.expect("new one two");
    // What has held on to the signal of a row keeps its last value.
    assert.deepEqual(first.get(), { key: "0", title: "t0" });
    tasks.set([{ key: "x", title: "ex" }, { key: "n", title: "old" }]);
    yield* scene.expect("ex old");
  }));

test("an object that was changed in place counts as changed", () =>
  inList(0, function* (scene) {
    const item = { title: "before" };
    const items = scene.ui.records([item], () => "a");
    scene.list.records(items, (item) => scene.ui.label().text(item.map((item) => item.title)));
    yield* scene.expect("before");
    item.title = "after";
    items.put(item);
    yield* scene.expect("after");
  }));

test("a row may be any node and reads its record", () =>
  inList(2, function* (scene) {
    const { list, tasks, ui } = scene;
    const toggled: string[] = [];
    list.records(tasks, (task) => {
      const title = task.map((task) => task.title);
      if (task.get().key === "1") return ui.label().text(title);
      return ui.checkbox().text(title).onChange(() => {
        toggled.push(task.get().title);
        tasks.update(task.get().key, (task) => ({ ...task, title: `${task.title}!` }));
      });
    });
    yield* scene.expect("t0 t1");
    perform(childOf(list, 0), "toggle");
    yield* scene.expect("t0! t1");
    assert.deepEqual(toggled, ["t0"]);
    // Other rows in the place of these, which scroll to a record.
    list.records(tasks, scene.titles).scrollTo("1");
    yield* scene.expect("t0! t1");
  }));

test("a row that changes something is refused", () =>
  inList(1, function* (scene, told) {
    const { list, tasks, ui } = scene;
    const count = ui.state(0);
    list.records(tasks, (task) => {
      const own = ui.state(1);
      own.set(2);
      // It could not be made, and keeps its value.
      assert.equal(own.get(), 1);
      count.set(2);
      tasks.remove("0");
      return scene.titles(task);
    });
    yield* scene.expect("t0");
    yield;
    yield;
    assert.deepEqual(
      told().map((error) => error.split(":")[0]),
      ["Ui.state", "State.set", "Records.remove"],
    );
    assert.equal(count.get(), 0);
    assert.ok(tasks.get("0"));
  }));

test("a row function that throws leaves the row empty", () =>
  inList(3, function* (scene, told) {
    const { list, tasks, ui } = scene;
    list.records(tasks, (task) => {
      if (task.get().key === "1") {
        ui.button().onClick(() => {});
        throw new RangeError("no row");
      }
      return scene.titles(task);
    });
    yield* scene.expect("t0 ? t2");
    yield;
    assert.deepEqual(told(), ["List.records: the function has thrown RangeError: no row"]);
    // The List lives on.
    tasks.put({ key: "3", title: "t3" });
    yield* scene.expect("t0 ? t2 t3");
  }));

test("a row that is of no use stays empty", async () => {
  const other = new Application("dev.nativane.Other");
  let foreign!: Child;
  other.build((ui) => {
    foreign = ui.label();
    ui.window();
    ui.quit();
  });
  await inList(2, function* (scene, told) {
    const { list, tasks, ui } = scene;
    const wrong: [unknown, string][] = [
      [undefined, "the function has to return a node, not undefined"],
      ["t0", "the function has to return a node, not a string"],
      [foreign, "the signals or nodes belong to different applications"],
      [ui.window(), "a Window cannot be a child"],
    ];
    for (const [answer, why] of wrong) {
      list.records(tasks, () => answer as Child);
      yield* scene.expect("? ?");
      yield;
      yield;
      const all = told();
      assert.equal(all.length, 2);
      for (const error of all) assert.ok(error.startsWith("List.records: "), error);
      if (answer === foreign || !(answer instanceof Object)) {
        assert.equal(all[0], `List.records: ${why}`);
      }
    }
  });
  await runToEnd(other);
});

test("a row function may destroy its list", () =>
  inList(3, function* (scene, told) {
    scene.list.records(scene.tasks, (task) => {
      const label = scene.titles(task);
      scene.list.destroy();
      return label;
    });
    yield* until(() => scene.built.length > 0);
    yield;
    yield;
    assert.deepEqual(scene.built, ["t0"]);
    assert.deepEqual(told(), ["List.records: the node was destroyed"]);
  }));

test("wrong calls are errors and change nothing", () =>
  inList(1, function* (scene, told) {
    const any = scene.list as any;
    any.records(scene.tasks, scene.titles);
    any.records([1], scene.titles).records(scene.tasks, "title").scrollTo(1);
    assert.deepEqual(told(), [
      "List.records: takes records, which `ui.records` makes, not an array",
      "List.records: takes a function, not a string",
      "List.scrollTo: takes a key, a string, not 1",
    ]);
    yield* scene.expect("t0");
  }));

test("what a row makes goes with it", () =>
  inList(20_000, function* (scene) {
    const { list, tasks, ui } = scene;
    list.rowHeight(2).height(400);
    const tokens: WeakRef<object>[] = [];
    const living = (): number => tokens.filter((token) => token.deref() !== undefined).length;
    const token = (): { use: () => void } => {
      const made = { use: (): void => {} };
      tokens.push(new WeakRef(made));
      return made;
    };
    let functions = 0;
    const make = (): void => {
      functions += 1;
      const mine = token();
      list.records(tasks, (task) => {
        mine.use();
        const one = token(), two = token();
        // The handler uses the signal, so the function of it holds it through the variables
        // of this one, which they share.
        const title = task.map((task) => (one.use(), task.title));
        return ui.button().text(title).onClick(() => {
          two.use();
          title.get();
        });
      });
    };
    make();
    for (let next = 0; tokens.length < 4_000; yield) {
      next = (next + 997) % 20_000;
      list.scrollTo(`${next}`);
    }
    // About 200 rows in view and as many on each side, with two each.
    yield* untilCollected(() => living() <= 2_001);
    assert.ok(living() > 1);
    list.records(tasks, scene.titles);
    yield* untilCollected(() => living() === 0);
    make();
    const before = tokens.length;
    yield* until(() => tokens.length > before);
    list.destroy();
    yield* untilCollected(() => living() === 0);
    assert.equal(functions, 2);
  }));

// When the handler for errors runs: never while a signal or a row is made, so that it can set
// states and open a Message whatever the error is.

/**
 * Runs `fail` in an application whose handler sets a state and opens a Message, which is then
 * answered. Returns what the handler was told.
 */
async function handled(fail: (scene: Scene) => void, count = 1): Promise<string[]> {
  const told: string[] = [];
  let scene!: Scene;
  let log!: State<string>;
  let asked: Message | undefined;
  let answered = 0;
  const text = await printed(() =>
    run(function* (ui) {
      scene = new Scene(ui, count);
      log = ui.state("");
      scene.column.child(ui.label().text(log));
      yield;
      fail(scene);
      yield* until(() => told.length > 0);
      for (let i = 0; i < 3; i++) yield;
      assert.equal(log.get(), told.map((method) => `${method} `).join(""));
      perform(asked!, "answer confirm");
      yield;
      assert.equal(answered, 1);
    }, (error) => {
      told.push(error.method);
      log.update((log) => `${log}${error.method} `);
      if (asked !== undefined) return;
      asked = scene.ui.message().title(error.message).confirm("OK");
      asked.onConfirm(() => answered += 1).open(scene.window);
    })
  );
  assert.equal(text, "");
  return told;
}

test("the handler for errors may set a state and open a Message whatever the error is", async () => {
  const failing = (): never => {
    throw new RangeError("no row");
  };
  // A row function that throws.
  assert.deepEqual(
    await handled(({ list, tasks }) => list.records(tasks, failing)),
    ["List.records"],
  );
  // Wrong calls and an exception in a row, in their order.
  assert.deepEqual(
    await handled(({ list, tasks, ui }) => {
      const count = ui.state(0);
      list.records(tasks, () => {
        count.set(1);
        ui.row().gap(-1);
        return failing();
      });
    }),
    ["State.set", "Row.gap", "List.records"],
  );
  // The texts of a Table.
  assert.deepEqual(
    await handled(({ column, tasks, ui }) => {
      const table = ui.table().height(100).child(ui.tableColumn());
      column.child(table);
      table.records(tasks, failing);
    }),
    ["Table.records"],
  );
  // A value that a property does not take.
  assert.deepEqual(
    await handled(({ column, ui }) => {
      const gap = ui.state(1);
      column.child(ui.row().gap(gap));
      gap.set(-1);
    }),
    ["Row.gap"],
  );
  // A computed signal.
  assert.deepEqual(
    await handled(({ column, ui }) => {
      const count = ui.state(1);
      column.child(ui.label().text(count.map((n) => n === 0 ? failing() : String(n))));
      count.set(0);
    }),
    ["Signal.map"],
  );
  // One in a function that computes, and then one outside of it.
  assert.deepEqual(
    await handled(({ column, ui }) => {
      const count = ui.state(0);
      const button = ui.button().onClick(() => {
        count.map(() => count.set(1));
        ui.row().gap(-1);
      });
      column.child(button);
      ui.post(() => ui.post(() => perform(button, "click")));
    }),
    ["State.set", "Row.gap"],
  );
  // Too many rows for their height.
  const tooMany = await handled(({ list, tasks, titles, ui }) => {
    tasks.set(tasksUpTo(100_000));
    list.records(tasks, titles);
    ui.post(() => list.rowHeight(1000));
  });
  assert.equal(tooMany.length, 1);
});

test("what the handler computes itself is printed and does not call it again", async () => {
  const told: string[] = [];
  const text = await printed(async () => {
    let scene!: Scene;
    let count!: State<number>;
    await run(function* (ui) {
      scene = new Scene(ui, 2);
      count = ui.state(0);
      yield;
      ui.row().gap(-2);
      for (let i = 0; i < 5; i++) yield;
    }, (error) => {
      told.push(error.method);
      scene.tasks.sort(() => (count.set(1), 0));
      count.map(() => scene.ui.row().gap(-1));
    });
  });
  assert.deepEqual(told, ["Row.gap"]);
  assert.match(text, /nativane: State\.set: nothing can be changed/);
  assert.match(text, /nativane: Row\.gap: property "gap" takes numbers >= 0, not -1/);
});

test("an error of the last turn is printed", async () => {
  const told: NativaneError[] = [];
  const text = await printed(async () => {
    const app = new Application("dev.nativane.Test", (error) => told.push(error));
    app.build((ui) => {
      const scene = new Scene(ui, 1);
      scene.list.records(scene.tasks, () => {
        ui.quit();
        throw new RangeError("too late");
      });
    });
    await runToEnd(app);
  });
  assert.deepEqual(told, []);
  assert.match(text, /^nativane: List\.records: the function has thrown RangeError: too late/);
});
