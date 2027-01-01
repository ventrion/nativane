// The addon and the typed handles, against the library without a screen and with
// the feature `test-support`: scripts/binding-tests.sh builds both.

import assert from "node:assert/strict";
import { test } from "node:test";

import { Ui } from "../src/generated.ts";
import { native, type ForTests } from "../src/native.ts";
import { Application, type Node } from "../src/node.ts";
import { State } from "../src/signal.ts";

const acts = native as typeof native & ForTests;

function application(): { app: Application; ui: Ui } {
  const app = new Application("org.example.Test");
  return { app, ui: new Ui(app) };
}

/** Runs the application, with each step in a turn of its own. */
function run(app: Application, ...steps: (() => void)[]): void {
  let done = 0;
  let thrown: unknown;
  const next = (): void => {
    // What a callback throws only reaches the library, so it is kept for the test.
    try {
      steps[done]?.();
    } catch (error) {
      thrown ??= error;
    }
    done += 1;
    if (done < steps.length && thrown === undefined) acts.testPost(app.handle, next);
    else acts.testQuit(app.handle);
  };
  assert.equal(acts.testPost(app.handle, next), 0);
  const status = acts.testRun(app.handle);
  if (thrown !== undefined) throw thrown;
  assert.equal(status, 0, native.lastError());
  assert.equal(done, steps.length);
}

const property = (node: Node, name: string): string => acts.testProperty(node.handle_, name);

test("every kind can be made", () => {
  const { app, ui } = application();
  const kinds = Object.getOwnPropertyNames(Ui.prototype).filter((name) => name !== "constructor");
  assert.ok(kinds.length > 20, kinds.join());
  for (const name of kinds) {
    const make = (ui as unknown as Record<string, () => Node>)[name]!;
    assert.notEqual(make.call(ui).handle_, 0n, name);
  }
  assert.deepEqual(app.errors, []);
  assert.equal(native.appDestroy(app.handle), 0);
});

test("each shape of a setter arrives", () => {
  const { app, ui } = application();
  const label = ui.label().text("Wörter\0more").visible(false);
  const field = ui.textInput();
  const column = ui.column().gap(4).padding([1, 2, 3, 4]).align("center").width(200).height("auto");
  const image = ui.image().data(new Uint8Array([1, 2, 3]));
  const select = ui.select().options(["a", "ö"]);
  label.names(field);
  column.child(select).insert(0, label).children(field, image);
  field.focus().scrollIntoView();
  const window = ui.window().child(column);
  assert.deepEqual(app.errors, []);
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

  column.clear();
  window.close();
  run(app, () => {});
  assert.deepEqual(app.errors, []);
});

test("a wrong call of the library is an error with its name", () => {
  const { app, ui } = application();
  const label = ui.label();
  label.destroy();
  label.text("gone");
  assert.equal(app.errors.length, 1);
  assert.match(app.errors[0]!, /^Label\.text: /);
  // A callback that comes with a call that is refused is released.
  label.text(new State(app, "a"));
  assert.equal(app.errors.length, 2);
  ui.button().onClick(() => {});
  assert.equal(native.callbacks(), 1);
  assert.equal(native.appDestroy(app.handle), 0);
  assert.equal(native.callbacks(), 0);
});

test("a bound property follows its signal", () => {
  const { app, ui } = application();
  const name = new State(app, "first");
  const wide = new State<number>(app, 100);
  const label = ui.label().text(name).width(wide);
  ui.window().child(label);
  assert.equal(native.callbacks(), 2);
  run(
    app,
    () => {
      assert.equal(property(label, "text"), 'String("first")');
      name.set("second");
      wide.set(120);
    },
    () => {
      assert.equal(property(label, "text"), 'String("second")');
      assert.match(property(label, "width"), /120/);
    },
  );
  assert.deepEqual(app.errors, []);
  assert.equal(native.callbacks(), 0);
});

test("each shape of an event reaches its handler", () => {
  const { app, ui } = application();
  const got: unknown[] = [];
  const button = ui.button().onClick(() => got.push("replaced"));
  button.onClick(() => got.push("click"));
  const box = ui.checkbox().onChange((checked) => got.push(checked));
  const slider = ui.slider().onChange((value) => got.push(value));
  const field = ui.textInput().onChange((text) => got.push(text));
  const chooser = ui.openDialog().onConfirm((paths) => got.push(paths));
  const window = ui.window().child(ui.column().children(button, box, slider, field));
  // The one that was replaced is released.
  assert.equal(native.callbacks(), 5);
  run(
    app,
    () => {
      chooser.open(window);
    },
    () => {
      assert.equal(acts.testPerform(chooser.handle_, "type /Wörter"), 0, native.lastError());
    },
    () => {
      assert.equal(acts.testPerform(button.handle_, "click"), 0, native.lastError());
      assert.equal(acts.testPerform(box.handle_, "toggle"), 0, native.lastError());
      assert.equal(acts.testPerform(slider.handle_, "number 5"), 0, native.lastError());
      assert.equal(acts.testPerform(field.handle_, "type Wörter"), 0, native.lastError());
    },
    () => {},
  );
  assert.deepEqual(app.errors, []);
  assert.deepEqual(got, [["/Wörter"], "click", true, 5, "Wörter"]);
  assert.equal(native.callbacks(), 0);
});

test("a handler that throws does not stop the application", () => {
  const { app, ui } = application();
  let clicks = 0;
  const button = ui.button().onClick(() => {
    clicks += 1;
    // Also what cannot be made a text.
    throw clicks === 1 ? new Error("no luck") : { toString: () => assert.fail() };
  });
  ui.window().child(button);
  const click = (): void => {
    assert.equal(acts.testPerform(button.handle_, "click"), 0, native.lastError());
  };
  // Nothing can be done with a widget before the turn that shows it.
  run(app, () => {}, click, click, () => {});
  assert.equal(clicks, 2);
  assert.equal(native.callbacks(), 0);
});

test("a wrong type or number of arguments throws", () => {
  const { app, ui } = application();
  const column = ui.column();
  const name = new State(app, "a");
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
    ["appNew", 1],
  ];
  for (const [call, ...args] of wrong) {
    assert.throws(() => untyped[call]!(...args), TypeError, `${call}(${args.map(String)})`);
  }
  // What JavaScript throws while an argument is read arrives as it is.
  const trap = Object.defineProperty(["a"], 0, { get: () => assert.fail("trap") });
  assert.throws(() => untyped["selectSetOptions"]!(node, trap), /trap/);
  // The same through the handles, with what the compiler would refuse.
  assert.throws(() => column.align("toString" as "center"), TypeError);
  assert.throws(() => column.gap("3" as unknown as number), TypeError);
  assert.equal(native.callbacks(), 0);
  assert.deepEqual(app.errors, []);
  assert.equal(native.appDestroy(app.handle), 0);
});
