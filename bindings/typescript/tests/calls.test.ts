// The addon and the typed handles, against the library without a screen and with
// the feature `test-support`: scripts/binding-tests.sh builds both.

import assert from "node:assert/strict";
import { test } from "node:test";
import { setImmediate } from "node:timers/promises";

import { Application } from "../src/application.ts";
import { NativaneError } from "../src/errors.ts";
import { Ui } from "../src/generated.ts";
import { native } from "../src/native.ts";
import type { Node } from "../src/node.ts";
import { acts, perform, printed, run, until } from "./support.ts";

const property = (node: Node, name: string): string => acts.testProperty(node.handle_, name);

test("every kind can be made", async () => {
  await run(function* (ui) {
    const kinds = Object.getOwnPropertyNames(Ui.prototype).filter((name) => name !== "constructor");
    assert.ok(kinds.length > 20, kinds.join());
    for (const name of kinds) {
      const make = (ui as unknown as Record<string, () => Node>)[name]!;
      assert.notEqual(make.call(ui).handle_, 0n, name);
    }
  });
});

test("each shape of a setter arrives", async () => {
  await run(function* (ui) {
    const label = ui.label().text("Wörter\0more").visible(false);
    const field = ui.textInput();
    const column = ui.column().gap(4).padding([1, 2, 3, 4]).align("center").width(200)
      .height("auto");
    const image = ui.image().data(new Uint8Array([1, 2, 3]));
    const select = ui.select().options(["a", "ö"]);
    label.names(field);
    column.child(select).insert(0, label).children(field, image);
    field.focus().scrollIntoView();
    const window = ui.window().child(column);
    assert.equal(property(label, "text"), 'String("Wörter\\0more")');
    assert.equal(property(label, "visible"), "Bool(false)");
    assert.equal(property(column, "gap"), "F64(4.0)");
    assert.match(property(column, "padding"), /Insets.*1\.0.*2\.0.*3\.0.*4\.0/);
    assert.match(property(column, "align"), /Center/);
    assert.match(property(column, "width"), /200/);
    assert.equal(property(column, "height"), "Length(Length(None))");
    assert.match(property(select, "options"), /a.*ö/);
    assert.match(property(image, "data"), /1, 2, 3|3 bytes/);
    assert.notEqual(property(label, "names"), "no such property");
    yield;
    column.clear();
    window.close();
  });
});

test("each shape of an event reaches its handler", async () => {
  const got: unknown[] = [];
  await run(function* (ui) {
    const before = native.callbacks();
    const button = ui.button().onClick(() => got.push("replaced"));
    button.onClick(() => got.push("click"));
    const box = ui.checkbox().onChange((checked) => got.push(checked));
    const slider = ui.slider().onChange((value) => got.push(value));
    const field = ui.textInput().onChange((text) => got.push(text));
    const chooser = ui.openDialog().onConfirm((paths) => got.push(paths));
    const window = ui.window().child(ui.column().children(button, box, slider, field));
    // The one that was replaced is released.
    assert.equal(native.callbacks() - before, 5);
    yield;
    chooser.open(window);
    yield;
    perform(chooser, "type /Wörter");
    yield;
    perform(button, "click");
    perform(box, "toggle");
    perform(slider, "number 5");
    perform(field, "type Wörter");
    yield;
  });
  assert.deepEqual(got, [["/Wörter"], "click", true, 5, "Wörter"]);
});

test("a value of an event that Node cannot hold is an error, and not lost", async () => {
  const got: unknown[] = [];
  const errors: NativaneError[] = [];
  await run(function* (ui) {
    const field = ui.textInput().onChange((text) => got.push(text));
    const chooser = ui.openDialog().onConfirm((paths) => got.push(paths));
    const window = ui.window().child(field);
    yield;
    chooser.open(window);
    yield;
    acts.testNoRoom(true);
    perform(chooser, "type /a");
    yield* until(() => errors.length === 1);
    perform(field, "type a");
    yield* until(() => errors.length === 2);
    acts.testNoRoom(false);
    perform(field, "type b");
    yield;
  }, (error) => errors.push(error));
  assert.deepEqual(got, ["b"]);
  const why = "Node cannot hold the value of the event, as it is too long";
  assert.deepEqual(errors.map((error) => error.message), [
    `nva_open_dialog_on_confirm: ${why}`,
    `nva_text_input_on_change: ${why}`,
  ]);
});

test("promises go on after each handler, and not while something computes", async () => {
  const log: string[] = [];
  const app = new Application("dev.nativane.Test");
  app.build((ui) => {
    const count = ui.state(0);
    ui.window().child(ui.label().text(count.map((n) => {
      log.push(`compute ${n}`);
      return `${n}`;
    })));
    const task = (name: string, n: number) => async (): Promise<void> => {
      count.set(n);
      log.push(name);
      await undefined;
      log.push(`${name} after await`);
      count.get();
    };
    log.length = 0;
    ui.post(task("first", 1));
    ui.post(task("second", 2));
    ui.post(() => ui.post(() => ui.quit()));
  });
  await new Promise<void>((done) => native.loopRun(app.handle, () => done()));
  // The addon lets go of `done` when that has returned.
  await setImmediate();
  app.ended();
  const tasks = log.filter((entry) => !entry.startsWith("compute"));
  assert.deepEqual(tasks, ["first", "first after await", "second", "second after await"]);
  // What a promise goes on with reads the new value, so nothing was computing.
  assert.equal(log.at(-1), "compute 2");
});

test("no promise goes on between two signals that are computed", async () => {
  const log: string[] = [];
  const app = new Application("dev.nativane.Test");
  app.build((ui) => {
    const count = ui.state(0);
    const column = ui.column();
    ui.window().child(column);
    for (const name of ["a", "b"]) {
      column.child(ui.label().text(count.map((n) => {
        log.push(`${name} ${n}`);
        void Promise.resolve().then(() => log.push(`after ${name} ${n}`));
        return String(n);
      })));
    }
    ui.post(() => count.set(1));
    ui.post(() => ui.post(() => ui.quit()));
  });
  await setImmediate();
  log.length = 0;
  await new Promise<void>((done) => native.loopRun(app.handle, () => done()));
  app.ended();
  await setImmediate();
  assert.deepEqual(log, ["a 1", "b 1", "after a 1", "after b 1"]);
});

test("promises go on after the handler for errors", async () => {
  const log: string[] = [];
  const app = new Application("dev.nativane.Test", async () => {
    log.push("told");
    await undefined;
    log.push("told after await");
  });
  app.build((ui) => {
    const gap = ui.state(0);
    ui.window().child(ui.row().gap(gap));
    ui.post(() => gap.set(-1));
    // A value that a property does not take is told of when the property gets it.
    ui.post(() => {
      log.push("next");
      ui.quit();
    });
  });
  await new Promise<void>((done) => native.loopRun(app.handle, () => done()));
  app.ended();
  await setImmediate();
  assert.deepEqual(log, ["told", "told after await", "next"]);
});

test("a handler that throws does not stop the application", async () => {
  let clicks = 0;
  const errors: NativaneError[] = [];
  await run(function* (ui) {
    const button = ui.button().onClick(() => {
      clicks += 1;
      // Also what cannot be made a text.
      throw clicks === 1 ? new Error("no luck") : { toString: () => assert.fail() };
    });
    ui.window().child(button);
    yield;
    perform(button, "click");
    yield;
    perform(button, "click");
    yield;
  }, (error) => errors.push(error));
  assert.equal(clicks, 2);
  assert.equal(errors.length, 2);
  assert.equal(errors[0]!.reason, "the function has thrown Error: no luck");
});

test("without a handler errors are printed", async () => {
  const text = await printed(async () => {
    const app = new Application("dev.nativane.Test");
    app.build((ui) => {
      const column = ui.column();
      ui.window().child(column);
      ui.post(() => {
        column.gap(-1);
        ui.quit();
      });
    });
    acts.testRun(app.handle);
    app.ended();
  });
  assert.match(text, /^nativane: Column\.gap: .*\(calls\.test\.ts:\d+\)\n$/);
});

test("a wrong type or number of arguments throws", () => {
  const app = new Application("dev.nativane.Test");
  const ui = new Ui(app);
  const column = ui.column();
  const name = ui.state("a");
  const before = native.callbacks();
  const untyped = native as unknown as Record<string, (...args: unknown[]) => unknown>;
  const node = column.handle_;
  const wrong: [string, ...unknown[]][] = [
    ["labelNew"],
    ["labelNew", 1],
    ["labelNew", -1n],
    ["labelNew", 1n << 64n],
    ["nodeDestroy", node, node],
    ["labelSetVisible", node, "yes"],
    ["columnSetGap", node, "3"],
    ["columnSetPadding", node, 1, 2, 3],
    ["columnSetPadding", node, 1, 2, 3, "4"],
    ["columnSetAlign", node, 1.5],
    ["columnSetAlign", node, undefined],
    ["labelSetText", node, 1],
    ["imageSetData", node, [1, 2]],
    ["imageSetData", node, new Uint16Array(1)],
    ["labelSetNames", node, "city"],
    ["nodeInsert", node, node, -1],
    ["nodeInsert", node, node, NaN],
    ["selectSetOptions", node, "A4"],
    ["selectSetOptions", node, ["A4", 5]],
    ["labelBindText", node, [1], () => {}],
    ["labelBindText", node, name.handle_, () => {}],
    ["labelBindText", node, [name.handle_], "text"],
    ["buttonOnClick", node, null],
    ["listSetRecords", node, 1, () => {}, () => {}, () => [], "released"],
    ["tableSetRecords", node, -1, () => {}, () => {}, () => [], () => {}],
    ["derivedNew", app.handle, [name.handle_], undefined],
    ["nodeUpdateRecord", node, 0.5],
    ["valueAddPart", node, "a", "b", 1, 2, 3, "4"],
    ["valueAddPart", node, "a", 5, 1, 2, 3, 4],
    ["appOnError", app.handle, () => {}, 5],
    ["appPost", app.handle, "task"],
    ["react", 5],
    ["appNew", 1],
  ];
  for (const [call, ...args] of wrong) {
    assert.throws(() => untyped[call]!(...args), TypeError, `${call}(${args.map(String)})`);
  }
  // What JavaScript throws while an argument is read arrives as it is.
  const trap = Object.defineProperty(["a"], 0, { get: () => assert.fail("trap") });
  assert.throws(() => untyped["selectSetOptions"]!(node, trap), /trap/);
  assert.equal(native.callbacks(), before);
  assert.equal(native.appDestroy(app.handle), 0);
  assert.equal(native.callbacks(), 0);
});
