// What is wrong, where it is told, and when.

import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { EventEmitter } from "node:events";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { inspect } from "node:util";
import { fileURLToPath } from "node:url";

import { Application } from "../src/application.ts";
import { InterfaceError, NativaneError, RunError } from "../src/errors.ts";
import type { Ui } from "../src/generated.ts";
import { native } from "../src/native.ts";
import type { Signal } from "../src/signal.ts";
import {
  acts,
  ID,
  line,
  perform,
  printed,
  refusal,
  run,
  runToEnd,
  until,
  wrongCalls,
} from "./support.ts";

const FILE = fileURLToPath(import.meta.url);

test("all wrong calls of an interface come together, each with its line", () => {
  let first = 0;
  const errors = wrongCalls((ui) => {
    first = line(1);
    ui.column().gap(-1);
    const row = ui.row()
      .gap(-2);
    // A call in a function that Node calls.
    [-3].forEach((gap) => row.gap(gap));
    ui.label().text(ui.state(5) as unknown as Signal<string>);
  });
  const numbers = (n: number): string => `property "gap" takes numbers >= 0, not ${n}`;
  assert.deepEqual(errors.map((error) => error.message), [
    `Column.gap: ${numbers(-1)} (errors.test.ts:${first})`,
    `Row.gap: ${numbers(-2)} (errors.test.ts:${first + 2})`,
    `Row.gap: ${numbers(-3)} (errors.test.ts:${first + 4})`,
    `Label.text: property "text" takes a string, not 5 (errors.test.ts:${first + 5})`,
  ]);
  const [error] = errors as [NativaneError];
  assert.equal(error.method, "Column.gap");
  assert.equal(error.reason, numbers(-1));
  assert.deepEqual([error.file, error.line], [FILE, first]);
  // An editor finds the call.
  const [, place] = error.stack!.split("\n    at ");
  assert.ok(place!.startsWith(`${FILE}:${first}:`), place);
});

test("what the function throws leaves build as it is, or comes after the wrong calls", () => {
  const mine = new Error("the application's own error");
  const alone = new Application(ID);
  assert.throws(() => alone.build(() => { throw mine; }), (error) => error === mine);
  assert.equal(native.callbacks(), 0);

  const errors = wrongCalls((ui) => {
    ui.column().gap(-1);
    throw mine;
  });
  assert.equal(errors.length, 2);
  assert.equal(errors[1], mine);
});

test("the errors have names, and are told apart", () => {
  const app = new Application(ID);
  assert.throws(() => app.build((ui) => ui.row().gap(-1)), (error) => {
    assert.ok(error instanceof InterfaceError);
    assert.equal(error.name, "InterfaceError");
    assert.equal(error.message, "the interface cannot be built");
    assert.ok(error.errors[0] instanceof NativaneError);
    assert.equal(error.errors[0].name, "NativaneError");
    return true;
  });
});

test("an interface that cannot be built is over", () => {
  let kept!: Ui;
  refusal((ui) => {
    kept = ui;
    ui.row().gap(-1);
  });
  assert.equal(kept.post(() => {}), false);
  assert.equal(kept.label().text(5 as unknown as string).handle_, 0n);
});

test("an application that the library refuses is thrown", () => {
  for (const id of ["", "no dots", 5 as unknown as string]) {
    assert.throws(() => new Application(id), (error) => {
      assert.ok(error instanceof RunError);
      assert.match(error.message, /^the application cannot start: ./);
      return true;
    });
  }
  assert.equal(native.callbacks(), 0);
});

test("the function that builds the interface has to do it at once", () => {
  const [wrong, ...more] = refusal(async (ui) => {
    ui.window();
    await undefined;
    throw new Error("nobody is to hear of this");
  });
  assert.match(wrong!, /^run: the function that builds the interface has returned a promise/);
  assert.deepEqual(more, []);
  assert.deepEqual(refusal("build" as unknown as () => void), [
    'run: takes the function that builds the interface, not "build"',
  ]);
  const app = new Application(ID, "log" as unknown as () => void);
  assert.throws(() => app.build(() => {}), (error) => {
    assert.ok(error instanceof InterfaceError);
    assert.match(String(error.errors[0]), /run: takes a function for the errors, not "log"/);
    return true;
  });
});

test("wrong arguments are named, and nothing is thrown", () => {
  const refused = refusal((ui) => {
    const any = ui as any;
    const column = any.column();
    const label = any.label();
    column.child("a").child(undefined).children(label, 5).insert(-1, label).insert(1.5, label);
    column.insert(0, null).insert("0", label).insert(7, label);
    label.names("city").contextMenu(5);
    any.button().onClick("save");
    any.button().onClick(any.column().clear() && undefined);
    any.dialog().open("window");
    any.state(1).map("text").get === undefined;
    any.state(1).combine(5, () => 1);
    any.state(1).update(2);
    any.post("task");
    any.records([1], 5);
  });
  assert.deepEqual(refused, [
    'Column.child: takes a node, not "a"',
    "Column.child: takes a node, not undefined",
    "Column.children: takes a node, not 5",
    "Column.insert: takes a position counted from 0, not -1",
    "Column.insert: takes a position counted from 0, not 1.5",
    "Column.insert: takes a node, not null",
    'Column.insert: takes a position counted from 0, not "0"',
    "Column.insert: index 7 is past the end of 0 children",
    'Label.names: takes a node, not "city"',
    "Label.contextMenu: takes a node, not 5",
    'Button.onClick: takes a function, not "save"',
    "Button.onClick: takes a function, not undefined (is it called here, as in `save()`, " +
      "instead of named?)",
    'Dialog.open: takes a node, not "window"',
    'Signal.map: takes a function, not "text"',
    "Signal.combine: takes a signal, not 5",
    "State.update: takes a function, not 2",
    'Ui.post: takes a function, not "task"',
    "Ui.records: takes a function, not 5",
  ]);
});

test("what could not be made is one error", () => {
  const refused = refusal((ui) => {
    const none = ui.state(1).map("text" as unknown as (n: number) => string);
    assert.throws(() => none.get(), (error) => {
      assert.ok(error instanceof NativaneError);
      assert.equal(error.reason, "there is no value, as the signal could not be computed");
      assert.equal(error.line, line(-3));
      return true;
    });
    // What is done with it is none.
    const both = none.map((text) => text.length).combine(ui.state(2), (a, b) => a + b);
    ui.label().text(none).width(both);
    const records = ui.records([1], 5 as unknown as () => string);
    records.put(1);
    ui.list().records(records, () => ui.label());
  });
  assert.deepEqual(refused.map((error) => error.split(":")[0]), ["Signal.map", "Ui.records"]);
});

test("a function that fails at once fails the map", async () => {
  await run(function* (ui) {
    ui.window();
    const before = native.callbacks();
    const count = ui.state(0);
    const fail = (): never => {
      throw new RangeError("no");
    };
    assert.throws(() => count.map(fail), RangeError);
    assert.throws(() => count.combine(count, fail), RangeError);
    assert.throws(() => count.update(fail), RangeError);
    assert.equal(count.get(), 0);
    assert.equal(native.callbacks(), before);
  });
});

test("a function that computes cannot be async", async () => {
  const errors: NativaneError[] = [];
  const later = async (): Promise<never> => {
    await undefined;
    throw new Error("nobody is to hear of this");
  };
  const why = "the function has returned a promise, but one that computes has to return the " +
    "value itself, so it cannot be `async`";
  const any = later as any;
  await run(function* (ui) {
    const count = ui.state(0);
    const names = ui.records(["a", "b"], (name) => name);
    const list = ui.list();
    const table = ui.table().height(100).child(ui.tableColumn());
    const host = ui.nativeHost();
    ui.window().child(ui.column().children(list, table, host));
    yield;
    yield;
    const told = (...methods: string[]): void => {
      assert.deepEqual(
        errors.splice(0).map(({ method, reason }) => `${method}: ${reason}`),
        methods.map((method) => `${method}: ${why}`),
      );
    };
    const none = count.map(any);
    assert.throws(() => none.get(), /there is no value/);
    count.combine(count, any);
    names.map(any);
    count.update(any);
    assert.equal(count.get(), 0);
    told("Signal.map", "Signal.combine", "Records.map", "State.update");
    names.update("a", any);
    names.sort(any);
    names.keepSorted(ui.tableColumn(), any);
    ui.records([1], any);
    assert.deepEqual(names.all(), ["a", "b"]);
    told("Records.update", "Records.sort", "Records.keepSorted", "Ui.records");
    host.parts(any);
    assert.equal(acts.testParts(host.handle_), "");
    yield* until(() => errors.length > 0);
    told("NativeHost.parts");
    table.records(names, any);
    yield* until(() => errors.length > 0);
    told("Table.records");
    list.records(names, any);
    yield* until(() => errors.length > 1);
    told("List.records", "List.records");
    // Later it is told as well, and the signal keeps its value.
    const text = count.map((n) => n === 0 ? "none" : any());
    ui.label().text(text);
    count.set(1);
    yield* until(() => errors.length > 0);
    told("Signal.map");
    assert.equal(text.get(), "none");
  }, (error) => errors.push(error));
});

test("what an async handler throws goes where errors go, with the line of the handler", async () => {
  const errors: NativaneError[] = [];
  let given = 0;
  const mine = new Error("no luck");
  await run(function* (ui) {
    const fail = async (): Promise<void> => {
      await undefined;
      ui.row().gap(-1);
      throw mine;
    };
    given = line(1);
    const button = ui.button().onClick(fail);
    const host = ui.nativeHost().follow(ui.state(1), fail);
    ui.window().child(ui.column().children(button, host));
    yield* until(() => errors.length === 2);
    yield;
    perform(button, "click");
    yield* until(() => errors.length === 4);
    ui.post(fail);
    yield* until(() => errors.length === 6);
    ui.pasteText(fail);
    yield* until(() => errors.length === 8);
  }, (error) => errors.push(error));
  const failures = errors.filter((error) => error.method !== "Row.gap");
  assert.deepEqual(
    failures.map(({ method, line }) => `${method} ${line}`),
    [
      `NativeHost.follow ${given + 1}`,
      `Button.onClick ${given}`,
      `Ui.post ${given + 7}`,
      `Ui.pasteText ${given + 9}`,
    ],
  );
  for (const error of failures) {
    assert.equal(error.reason, "the function has thrown Error: no luck");
    assert.equal(error.cause, mine);
  }
});

test("a call after the await of a handler has its own line, and none after the end", async () => {
  const errors: NativaneError[] = [];
  let here = 0;
  let isDone = false;
  await run(function* (ui) {
    const row = ui.row();
    const count = ui.state(1);
    const records = ui.records(["a"], (text) => text);
    let goOn!: () => void;
    const end = new Promise<void>((done) => goOn = done);
    ui.window().child(row).onClosed(() => goOn());
    ui.post(async () => {
      await undefined;
      here = line(1);
      row.gap(-1);
      await end;
      await new Promise((done) => setImmediate(done));
      row.gap(-2);
      ui.state(1).set(2);
      assert.equal(records.get(undefined as never), undefined);
      records.put(5 as never);
      records.selected(ui.state(5) as never);
      count.map(async (n) => n);
      count.map((n) => n).combine(5 as never, () => 1);
      isDone = true;
    });
    yield* until(() => errors.length === 1);
  }, (error) => errors.push(error));
  const text = await printed(async () => {
    while (!isDone) await new Promise((done) => setImmediate(done));
  });
  assert.equal(text, "");
  assert.deepEqual(errors.map((error) => error.line), [here]);
});

test("what cannot even be shown is told of all the same", async () => {
  const odd = { [inspect.custom]: () => { throw new Error("not to be seen"); } };
  let goOn!: () => void;
  const text = await printed(async () => {
    await run(function* (ui) {
      ui.window();
      ui.post(async () => {
        await new Promise<void>((done) => goOn = done);
        throw odd;
      });
      yield;
    });
    goOn();
    await new Promise((done) => setImmediate(done));
  });
  assert.match(text, /^nativane: Ui\.post: the function has thrown .*\(errors\./);
});

test("a method that is given itself has the line of that", () => {
  let here = 0;
  const errors = wrongCalls((ui) => {
    const row = ui.row();
    here = line(1);
    ui.state(-1).map(row.gap.bind(row));
    // Node calls it, and the application has not.
    const emitter = new EventEmitter();
    emitter.on("gap", row.gap.bind(row));
    emitter.emit("gap", -1);
  });
  assert.deepEqual(errors.map((error) => error.line), [here, here + 4]);
});

test("a source map has the line", () => {
  const directory = mkdtempSync(join(tmpdir(), "nativane-"));
  try {
    const src = new URL("../src/", import.meta.url).href;
    // Line 3 was line 8 of counter.ts, and the column is the same.
    const map = {
      version: 3,
      sources: ["counter.ts"],
      names: [],
      mappings: ";;AAOA",
    };
    const program = `import { Application } from ${JSON.stringify(`${src}application.ts`)};
const app = new Application("dev.nativane.Test"); try { app.build((ui) => {
ui.row().gap(-1);
}); } catch (error) { console.log(error.errors[0].message); }
//# sourceMappingURL=data:application/json;base64,${btoa(JSON.stringify(map))}
`;
    const file = join(directory, "counter.js");
    writeFileSync(join(directory, "package.json"), '{"type":"module"}');
    writeFileSync(file, program);
    const text = (...options: string[]): string =>
      execFileSync(process.execPath, [...options, file], { encoding: "utf8", stdio: "pipe" });
    assert.match(text(), /\(counter\.js:3\)\n$/);
    assert.match(text("--enable-source-maps"), /\(counter\.ts:8\)\n$/);
  } finally {
    rmSync(directory, { recursive: true });
  }
});

test("later values of a signal and functions that compute are told of with their line", async () => {
  const errors: NativaneError[] = [];
  let here = 0;
  await run(function* (ui) {
    const count = ui.state(1);
    const row = ui.row();
    here = line(1);
    row.gap(count);
    const inverse = count.map((n) => {
      if (n < 0) throw new RangeError("negative");
      return 1 / n;
    });
    ui.window().child(row.child(ui.label().width(inverse)));
    yield;
    count.set(-1);
    yield* until(() => errors.length === 2);
    assert.equal(inverse.get(), 1);
  }, (error) => errors.push(error));
  assert.deepEqual(errors.map(({ method, line }) => `${method} ${line}`).sort(), [
    `Row.gap ${here}`,
    `Signal.map ${here + 1}`,
  ]);
  // It may be what the user has typed, so only what can hold no text is shown.
  const gap = errors.find((error) => error.method === "Row.gap")!;
  assert.equal(gap.reason, 'property "gap" takes numbers >= 0, not -1');
});

test("no later error shows a text", async () => {
  const errors: NativaneError[] = [];
  const secret = "hunter2";
  await run(function* (ui) {
    const any = ui as any;
    const column = any.column();
    const state = any.state(0);
    const records = any.records(["a"], (name: string) => name);
    ui.window().child(column.gap(state));
    yield;
    const uses: ((value: unknown) => void)[] = [
      (text) => column.gap(text),
      (text) => column.align(text),
      (text) => state.set(text),
      (text) => state.update(text),
      (text) => any.button().onClick(text),
      (text) => column.children(text),
      (text) => records.set(text),
      (text) => records.sort(text),
      (text) => records.insert(text, "b"),
      (text) => any.list().records(text, String),
      (text) => any.select().options([text, 5]),
      (text) => ui.post(text as () => void),
    ];
    for (const use of uses) use(secret);
    yield* until(() => errors.length === uses.length);
  }, (error) => errors.push(error));
  for (const error of errors) assert.doesNotMatch(String(error.stack), /hunter2/);
  const reasons = errors.map((error) => error.reason);
  assert.ok(reasons.includes('property "gap" takes a number, not a string'));
  assert.ok(reasons.includes('property "options" takes an array of strings, not an array'));
});

test("the handler for errors may be async, and is not called for its own errors", async () => {
  const told: string[] = [];
  let ui!: Ui;
  const text = await printed(async () => {
    await run(function* (made) {
      ui = made;
      const row = ui.row();
      ui.window().child(row);
      yield;
      row.gap(-1);
      for (let i = 0; i < 5; i++) yield;
      row.gap(-4);
      for (let i = 0; i < 5; i++) yield;
    }, async (error) => {
      told.push(error.reason);
      ui.row().gap(-2);
      await undefined;
      ui.column().gap(-3);
      if (told.length === 2) throw new Error("the handler fails");
    });
  });
  const numbers = 'property "gap" takes numbers >= 0, not';
  assert.deepEqual(told, [`${numbers} -1`, `${numbers} -4`]);
  assert.equal(text.match(/nativane: Row\.gap: .* -2 /g)?.length, 2);
  assert.equal(text.match(/nativane: Column\.gap: .* -3 /g)?.length, 2);
  assert.match(text, /nativane: the handler for errors has failed:\nError: the handler fails/);
  assert.match(text, /nativane: Row\.gap: .* -4 /);
});

test("a handler for errors that throws loses no error", async () => {
  const text = await printed(async () => {
    await run(function* (ui) {
      const row = ui.row();
      ui.window().child(row);
      yield;
      row.gap(-1);
    }, () => {
      throw new Error("the handler fails");
    });
  });
  assert.match(
    text,
    /^nativane: Row\.gap: .*\nnativane: the handler for errors has failed:\nError: the handler/,
  );
});

test("what nobody handles is printed with its cause", async () => {
  const text = await printed(async () => {
    const app = new Application(ID);
    app.build((ui) => {
      ui.window();
      ui.post(() => {
        throw new Error("no luck");
      });
      ui.post(() => ui.post(() => ui.quit()));
    });
    await runToEnd(app);
  });
  assert.match(
    text,
    /^nativane: Ui\.post: the function has thrown Error: no luck \(errors\.test\.ts:\d+\)\nError: no luck\n    at /,
  );
});

test("a handler that fails after the end is printed", async () => {
  const told: NativaneError[] = [];
  let goOn!: () => void;
  const text = await printed(async () => {
    await run(function* (ui) {
      ui.window();
      ui.post(async () => {
        await new Promise<void>((done) => goOn = done);
        throw new Error("too late");
      });
      yield;
    }, (error) => told.push(error));
    goOn();
    await new Promise((done) => setImmediate(done));
  });
  assert.equal(told.length, 0);
  assert.match(text, /^nativane: Ui\.post: the function has thrown Error: too late \(errors\./);
});
