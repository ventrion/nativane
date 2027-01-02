// The handle of an extension: a class of its own, which is used like those of Nativane. The
// tests of the bindings for Python and Go are the model. Without a screen the library is a
// stand-in, and with GTK it shows a widget.

import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import {
  copyFileSync,
  mkdirSync,
  mkdtempSync,
  realpathSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, describe, test } from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import { Worker } from "node:worker_threads";

import koffi from "koffi";

import "./packages.ts";

import { Application } from "../src/application.ts";
import { type NativaneError, InterfaceError } from "../src/errors.ts";
import { Computed, enumeration, Extension, held, Library, report } from "../src/extension.ts";
import type { Ui } from "../src/generated.ts";
import { native } from "../src/native.ts";
import type { Node } from "../src/node.ts";
import { packageFor } from "../src/platforms.ts";
import { hasPlatform } from "./running.ts";
import {
  acts,
  line,
  perform,
  run,
  runToEnd,
  type Steps,
  until,
  untilCollected,
  wrongCalls,
} from "./support.ts";

import type { Stepper, Tone } from "../../extension-test/typescript/src/index.ts";

const { stepper, StepperDrawing, library_ } = await import(
  "../../extension-test/typescript/src/index.ts"
);
const { ffi } = await import("../../extension-test/typescript/src/ffi.ts");
const { Sample } = await import("./extension-sample.ts");

const sample = new Sample();

const told = (errors: readonly NativaneError[]): string[] =>
  errors.map((error) => `${error.method}: ${error.reason}`);

/** Runs an application, and returns the errors that its handler for errors got. */
async function runTold(
  steps: (ui: Ui, app: Application) => Steps,
): Promise<NativaneError[]> {
  const errors: NativaneError[] = [];
  await run(steps, (error) => errors.push(error));
  return errors;
}

const property = (node: Node, name: string): string => acts.testProperty(node.handle_, name);
const parts = (node: Node): string => acts.testParts(node.handle_);

/** As a package writes what only it uses. */
type Hidden = {
  _hear: (method: string, function_: string, type: unknown, handler: unknown) => void;
  _invoke: (method: string, function_: string) => void;
};
const hidden = (number: Stepper): Hidden => number as unknown as Hidden;

const { number: numberType } = await import("../src/extension.ts");

describe("an extension", () => {
  const before = held();
  // Nothing of the library stays, whatever the test has done.
  afterEach(() => {
    assert.equal(sample.count(), 0);
    assert.equal(held(), before);
  });

  test("has what every node has", async () => {
    const errors = await runTold(function* (ui) {
      const menu = ui.menu().child(ui.menuItem().text("Reset"));
      const number = stepper(ui).id("number").width(120).grow(1);
      number.enabled(ui.state(false));
      const same = number.accessibleLabel("Amount").contextMenu(menu);
      assert.equal(same.focus().scrollIntoView(), number);
      ui.window().child(ui.column().children(number));
      yield;
      assert.equal(property(number, "id"), 'String("number")');
      assert.equal(property(number, "kind_name"), 'String("Stepper")');
      assert.equal(property(number, "enabled"), "Bool(false)");
      assert.match(parts(number), /more/);
    });
    assert.deepEqual(told(errors), []);
  });

  test("has shared and own methods that chain in any order", async () => {
    const followed: number[] = [];
    const errors = await runTold(function* (ui) {
      const number = stepper(ui);
      // A shared one, an own one, a shared one, an own one.
      const chained = number.width(200).amount(5).grow(1).unit("m").focus().wrap(true);
      assert.equal(chained, number);
      ui.window().child(chained);
      const signal = ui.state(2);
      assert.equal(number.width(100).follow(signal, (value) => followed.push(value)).amount(7),
        number);
      yield;
      assert.equal(sample.amount(), 7);
      signal.set(3);
      number.visible(true).amount(8);
      assert.equal(sample.amount(), 8);
      yield;
      // The handle after the end of the node: each of the two is refused.
      number.destroy();
      number.width(1).amount(9).grow(1).reset().amount(10);
      assert.equal(sample.count(), 0);
    });
    assert.deepEqual(followed, [2, 3]);
    assert.deepEqual(errors.map((error) => error.method), [
      "Stepper.width", "Stepper.amount", "Stepper.grow", "Stepper.reset", "Stepper.amount",
    ]);
  });

  test("has properties that take a value or follow a signal", async () => {
    const errors = await runTold(function* (ui) {
      const number = stepper(ui).amount(2);
      ui.window().child(number);
      assert.equal(sample.amount(), 2);
      const first = ui.state(3);
      const second = ui.state(4);
      number.amount(first);
      assert.equal(sample.amount(), 2);
      yield;
      assert.equal(sample.amount(), 3);
      assert.equal(property(number, "value"), 'String("3")');
      number.amount(second.map((n) => n));
      first.set(30);
      yield;
      assert.equal(sample.amount(), 4);
      number.amount(5.5);
      assert.equal(sample.amount(), 5.5);
      second.set(40);
      yield;
      assert.equal(sample.amount(), 5.5);
      assert.equal(sample.given(), 4);
      assert.equal(property(number, "value"), 'String("5.5")');
      // One that is refused changes nothing.
      number.amount(second).amount(-1);
      yield;
      assert.equal(sample.amount(), 40);
      // A number for an agent is written as C writes it, in every language.
      for (const [value, written] of [
        [0.0000001, "1e-07"], [Infinity, "inf"], [0.1 + 0.2, "0.30000000000000004"],
        [1e21, "1e+21"], [123456789012345680, "1.2345678901234568e+17"], [0.0001, "0.0001"],
      ] as const) {
        number.amount(value);
        assert.equal(property(number, "value"), `String("${written}")`);
      }
    });
    assert.deepEqual(told(errors), ["Stepper.amount: the amount cannot be -1"]);
  });

  test("refuses a value of another type", async () => {
    const errors = await runTold(function* (ui) {
      const number = stepper(ui);
      ui.window().child(number);
      yield;
      number.amount("3" as unknown as number);
      number.wraps(1 as unknown as boolean);
      number.tone("bold" as Tone);
      number.unit(ui.state(3) as unknown as string);
      number.rename(null as unknown as string);
      yield;
    });
    assert.deepEqual(told(errors), [
      'Stepper.amount: property "amount" takes a number, not a string',
      'Stepper.wraps: property "wraps" takes a boolean, not 1',
      'Stepper.tone: property "tone" takes "plain" or "strong", not a string',
      "Stepper.rename: it takes a string, not null",
      'Stepper.unit: property "unit" takes a string, not 3',
    ]);
  });

  test("runs a handler in the next turn, which replaces the one before", async () => {
    const log: string[] = [];
    let isHeld: WeakRef<object> | undefined;
    const errors = await runTold(function* (ui) {
      sample.begin(7, false);
      const number = stepper(ui);
      number.onChange(() => log.push("it was replaced"));
      number.onChange((now) => log.push(`first ${now}`));
      ui.window().child(number);
      yield;
      sample.idle();
      sample.step(1);
      yield;
      assert.deepEqual(log, ["first 7", "first 8"]);
      assert.equal(property(number, "value"), 'String("8")');

      // Made here, as a function that is made within the other one would keep what that one has.
      const next = (now: number) => log.push(`next ${now}`);
      (() => {
        const thing = { name: "thing" };
        isHeld = new WeakRef(thing);
        number.onChange(() => {
          number.onChange(next);
          log.push(`held ${thing.name}`);
        });
      })();
      sample.step(1);
      sample.step(1);
      assert.equal(log.length, 2);
      yield;
      assert.deepEqual(log.slice(2), ["held thing", "next 10"]);
      yield* untilCollected(() => isHeld!.deref() === undefined);

      number.onChange(() => {
        throw new Error("no");
      });
      sample.step(1);
      yield;
      yield;
    });
    assert.deepEqual(told(errors), ["Stepper.onChange: the function has thrown Error: no"]);
  });

  test("ends an event that waits with a value that is set", async () => {
    const log: number[] = [];
    const errors = await runTold(function* (ui) {
      sample.begin(7, false);
      const number = stepper(ui).amount(5);
      number.onChange((now) => log.push(now));
      ui.window().child(number);
      yield;
      sample.idle();
      yield;
      assert.deepEqual(log, []);
    });
    assert.deepEqual(told(errors), []);
  });

  test("has an event take its turn among the posted functions", async () => {
    const log: string[] = [];
    const errors = await runTold(function* (ui) {
      const number = stepper(ui).onChange((now) => log.push(`heard ${now}`));
      ui.window().child(number);
      yield;
      ui.post(() => log.push("before"));
      sample.step(1);
      ui.post(() => log.push("after"));
      yield;
      assert.deepEqual(log, ["before", "heard 1", "after"]);
    });
    assert.deepEqual(told(errors), []);
  });

  test("has what is posted after an event find the widget compared", async () => {
    const seen: number[] = [];
    const errors = await runTold(function* (ui) {
      const number = stepper(ui).amount(ui.state(1));
      number.onChange(() => {});
      ui.window().child(number);
      yield;
      const look = () => seen.push(sample.amount());
      // Nobody takes the edits over, so they are undone before what follows the last of them.
      for (let i = 0; i < 3; i++) {
        sample.step(1);
        ui.post(look);
      }
      yield;
      assert.deepEqual(seen, [4, 4, 1]);
    });
    assert.deepEqual(told(errors), []);
  });

  test("tells the library that an event was handled", async () => {
    const log: string[] = [];
    const errors = await runTold(function* (ui) {
      // The handler rounds the number, which comes to the widget by three states.
      const first = ui.state(0);
      const second = ui.state(0);
      const third = ui.state(0);
      const number = stepper(ui).amount(third).onChange((now) => {
        log.push(`handler ${now}${sample.heard()}`);
        first.set(Math.round(now));
      });
      number.follow(first, (value) => second.set(value));
      number.follow(second, (value) => third.set(value));
      ui.window().child(number);
      sample.onHeard(() => log.push(property(number, "value")));
      yield;
      sample.step(3.4);
      yield;
      yield;
      assert.deepEqual(log, ["handler 3.4", 'String("3")']);
      assert.equal(sample.heard(), "change 3;");
      // What the handler itself has posted comes before it too.
      log.length = 0;
      number.onChange(() => ui.post(() => log.push("posted")));
      sample.step(1);
      yield;
      yield;
      assert.deepEqual(log, ["posted", 'String("3")']);
    });
    assert.deepEqual(told(errors), []);
  });

  test("tells the library of each event once, also without a handler", async () => {
    const errors = await runTold(function* (ui) {
      const number = stepper(ui);
      ui.window().child(number);
      yield;
      for (const by of [60, 40, -1]) sample.step(by);
      yield;
      yield;
      let all = "change 99;change 99;limit 99;change 99;";
      assert.equal(sample.heard(), all);
      // A handler that replaces itself takes none away, nor does one that fails.
      number.onChange(() => number.onChange(() => {
        throw new Error("no");
      }));
      sample.step(1);
      sample.step(-2);
      number.amount(5).rename("kg").wrap(true);
      yield;
      yield;
      all += "change 5;limit 5;change 5;";
      assert.equal(sample.heard(), all);
    });
    assert.deepEqual(told(errors), ["Stepper.onChange: the function has thrown Error: no"]);
  });

  test("does not tell it before the handler, however much is posted", async () => {
    const log: string[] = [];
    const errors = await runTold(function* (ui) {
      const work = (name: string) => () => {
        // Each takes more than all of a turn has.
        const end = performance.now() + 9;
        while (performance.now() < end);
        log.push(name);
      };
      const number = stepper(ui).onChange(() => log.push("handler"));
      ui.window().child(number);
      sample.onHeard(() => log.push("heard"));
      yield;
      ui.post(work("before"));
      ui.post(work("before"));
      sample.step(1);
      ui.post(work("after"));
      ui.post(work("after"));
      yield* until(() => log.includes("heard"));
      assert.deepEqual(log, ["before", "before", "handler", "after", "after", "heard"]);
    });
    assert.deepEqual(told(errors), []);
  });

  test("tells the library nothing once the node has ended", async () => {
    const errors = await runTold(function* (ui) {
      const ending = (isPosted: boolean) => {
        const number = stepper(ui);
        return number.onChange(() => {
          if (isPosted) ui.post(() => number.destroy());
          else number.destroy();
        });
      };
      const around = ui.column();
      ui.window().child(around);
      // The handler ends the node, or what it has posted does.
      for (const isPosted of [false, true]) {
        around.child(ending(isPosted));
        yield;
        sample.step(1);
        yield;
        yield;
        assert.equal(sample.count(), 0);
        assert.equal(sample.heard(), "");
      }
      around.child(stepper(ui).onChange(() => ui.quit()));
      yield;
      sample.step(1);
      yield;
    });
    assert.deepEqual(told(errors), []);
    assert.equal(sample.heard(), "");
  });

  test("lets the library be called when it learns of an event", async () => {
    let made = 0;
    const errors = await runTold(function* (ui) {
      made = line(1);
      const number = stepper(ui);
      ui.window().child(number);
      yield;
      // It tells of another event within it.
      sample.whenHeard(2, false);
      sample.step(1);
      for (let turn = 0; turn < 4; turn++) yield;
      assert.equal(sample.heard(), "change 1;change 3;");
      sample.onHeard(() => number.amount(20));
      sample.step(1);
      yield;
      yield;
      assert.equal(sample.amount(), 20);
      assert.equal(property(number, "value"), 'String("20")');
      sample.whenHeard(0, true);
      sample.step(1);
      yield;
      yield;
    });
    assert.deepEqual(told(errors), ["Stepper.change_heard: it has ended"]);
    assert.equal(errors[0]!.line, made);
  });

  test("runs no handler for a value of an enum that is unknown", async () => {
    const log: Tone[] = [];
    let handled = 0;
    let made = 0;
    const errors = await runTold(function* (ui) {
      const number = stepper(ui).tone(ui.state<Tone>("plain"));
      handled = line(1);
      number.onToneChange((tone) => log.push(tone));
      ui.window().child(number);
      yield;
      sample.tellTone(7);
      sample.tellTone(2);
      yield;
      assert.deepEqual(log, ["strong"]);
      // The signal is compared as after every event.
      sample.tellTone(7);
      yield;
      assert.equal(sample.tone(), 1);
      number.destroy();
      // Without a handler, the line that has made the node.
      made = line(1);
      const other = stepper(ui);
      ui.window().child(other);
      sample.tellTone(8);
      yield;
      yield;
    });
    assert.deepEqual(told(errors), [7, 7, 8].map((value) =>
      `Stepper.onToneChange: the library tells the value ${value}, ` +
      "which this binding does not know"
    ));
    assert.deepEqual(errors.map((error) => error.line), [handled, handled, made]);
  });

  test("leaves nothing behind when a handler throws", async () => {
    const errors = await runTold(function* (ui) {
      const number = stepper(ui).amount(ui.state(1));
      number.onChange(() => {
        throw new Error("no");
      });
      ui.window().child(number);
      yield;
      sample.step(1);
      yield;
      // The edit that nobody has taken over is undone, and the next value is given at once.
      assert.equal(sample.amount(), 1);
      number.amount(3);
      assert.equal(sample.amount(), 3);
    });
    assert.deepEqual(told(errors), ["Stepper.onChange: the function has thrown Error: no"]);
  });

  test("follows a signal of the application", async () => {
    const followed: number[] = [];
    const errors = await runTold(function* (ui) {
      const level = ui.state(2);
      const number = stepper(ui);
      assert.equal(number.follow(level, (value) => followed.push(value)).amount(1), number);
      ui.window().child(number);
      yield;
      level.set(3);
      yield;
      assert.deepEqual(followed, [2, 3]);
    });
    assert.deepEqual(told(errors), []);
  });

  /** What the host says when it is given the widget, in place of what the library does. */
  async function showing(status: number): Promise<{ errors: NativaneError[]; shown: number }> {
    const { nativeHostSetContent } = native;
    let shown = 0;
    native.nativeHostSetContent = () => {
      shown += 1;
      return status;
    };
    sample.showSomething(true);
    try {
      const errors = await runTold(function* (ui) {
        const window = ui.window();
        yield;
        // Once the application runs, so that an error does not refuse the whole interface.
        window.child(stepper(ui).amount(2));
        yield;
        assert.equal(sample.count(), status === -11 ? 1 : 0);
      });
      return { errors, shown };
    } finally {
      native.nativeHostSetContent = nativeHostSetContent;
      sample.showSomething(false);
    }
  }

  test("is made without a screen, and its widget not shown", async () => {
    const { errors, shown } = await showing(-11);
    assert.deepEqual(told(errors), []);
    assert.equal(shown, 1);
  });

  test("cannot be made if its widget cannot be shown", async () => {
    const { errors } = await showing(-9);
    assert.equal(errors[0]?.method, "Stepper.new");
  });

  test("has errors that name the application, from every module of the binding", async () => {
    // As `import.meta.url` has it, without links, one of which leads there on macOS.
    const directory = realpathSync(mkdtempSync(join(tmpdir(), "nativane-")));
    try {
      // A package `nobody`, whose module `binding` declares the library and whose module
      // `helper` was written by hand.
      mkdirSync(join(directory, "src"));
      const helper = join(directory, "src/helper.mjs");
      writeFileSync(helper, "export const fill = (number) => {\n  number.amount(-1);\n};\n");
      new Library({
        module: pathToFileURL(join(directory, "src/binding.mjs")).href,
        package: "@nobody/nobody",
        name: "nativane_extension_test",
        version: [0, 1],
        ffi,
      });
      const { fill } = await import(pathToFileURL(helper).href);
      let here = 0;
      const errors = wrongCalls((ui) => {
        here = line(1);
        fill(stepper(ui));
      });
      assert.deepEqual(errors.map((error) => [error.file, error.line]), [
        [fileURLToPath(import.meta.url), here],
      ]);
    } finally {
      rmSync(directory, { recursive: true, force: true });
    }
  });

  test("does not overwrite what the user does with what was heard before", async () => {
    const errors = await runTold(function* (ui) {
      const state = ui.state(1);
      const number = stepper(ui).amount(state);
      ui.window().child(number);
      let given = 0;
      const steps = (by: number) => {
        given = sample.given();
        sample.step(by);
        sample.step(by);
      };
      yield;
      // The handler sets the state: the widget has it all already.
      number.onChange((now) => state.set(now));
      steps(1);
      yield;
      assert.deepEqual([state.get(), sample.amount()], [3, 3]);
      assert.equal(sample.given(), given);
      // It changes the value, here to what the state has already.
      number.onChange((now) => state.set(Math.min(now, 3)));
      steps(1);
      yield;
      assert.deepEqual([state.get(), sample.amount()], [3, 3]);
      assert.equal(sample.given(), given + 1);
      assert.equal(property(number, "value"), 'String("3")');
      // It does nothing: an edit that nobody takes over is undone.
      number.onChange(() => {});
      steps(1);
      yield;
      assert.equal(sample.amount(), 3);
      assert.equal(sample.given(), given + 1);
      state.set(4);
      // But not without a signal, and the last of two values counts.
      yield;
      assert.equal(sample.amount(), 4);
      number.amount(1).onChange((now) => number.amount(now * 10));
      steps(1);
      yield;
      assert.equal(sample.amount(), 30);
      assert.equal(sample.given(), given + 1);
      number.onChange(() => {}).reset();
      assert.equal(sample.amount(), 0);
      yield;
      assert.equal(property(number, "value"), 'String("0")');
      // One that is given after a call waits for the event of that.
      number.reset().amount(4);
      sample.step(1);
      number.amount(6);
      yield;
      assert.equal(sample.amount(), 6);
      assert.equal(property(number, "value"), 'String("6")');
      sample.step(1);
      yield;
      assert.equal(sample.amount(), 7);
    });
    assert.deepEqual(told(errors), []);
  });

  test("has properties, events and calls with every type of value", async () => {
    const log: unknown[] = [];
    const errors = await runTold(function* (ui) {
      const wraps = ui.state(true);
      const unit = ui.state("m");
      const look = ui.state<Tone>("strong");
      const number = stepper(ui).wraps(wraps).unit(unit).tone(look);
      number.onWrapsChange((now) => {
        log.push(now);
        wraps.set(now);
      });
      number.onUnitChange((now) => {
        log.push(now);
        unit.set(now);
      });
      number.onToneChange((now) => {
        log.push(now);
        look.set(now);
      });
      ui.window().child(number);
      const has = () => [sample.wraps(), sample.unit(), sample.tone()];
      yield;
      assert.deepEqual(has(), [1, "m", 2]);
      number.wrap(false).rename("km").paint("plain");
      assert.deepEqual(has(), [0, "km", 1]);
      assert.deepEqual(log, []);
      yield;
      assert.deepEqual(log, [false, "km", "plain"]);
      assert.deepEqual([wraps.get(), unit.get(), look.get()], [false, "km", "plain"]);
      assert.equal(sample.given(), 3);
      number.wraps(true).unit("s").tone("strong");
      yield;
      assert.deepEqual(has(), [1, "s", 2]);
      number.unit("a unit that is too long");
      yield;
      assert.deepEqual(has(), [1, "s", 2]);
    });
    assert.deepEqual(told(errors), [
      'Stepper.unit: the unit "a unit that is too long" is too long',
    ]);
  });

  test("gives the library a drawing with all that is in it", async () => {
    let drawn = 0;
    const has = () => {
      const { numbers, text } = sample.shown();
      const dot = [2, 1.5, -2, 3, 0xff0000ff, -2];
      const panel = [3, 1, 2, 3, 4, 1, 2];
      const sign = [40, 3, 1, 5, 6, 5, 2, 7, 8, 9, 10, 0.5];
      assert.deepEqual(numbers, [...dot, ...panel, ...sign, 1]);
      assert.equal(text, "n\u00e9\u20ac b");
    };
    const errors = await runTold(function* (ui) {
      const number = stepper(ui);
      ui.window().child(number);
      const drawing = new StepperDrawing().dot([1.5, -2], 3, [0xff0000ff, -2]);
      drawing.panel([1, 2, 3, 4], true, "strong");
      drawing.sign("n\u00e9", [[5, 6]], "\u20ac b", [[7, 8], [9, 10]], 0.5);
      assert.equal(number.draw(drawing.clear()), number);
      has();
      assert.equal(number.count(), 4);
      assert.deepEqual(number.find("\u20ac"), { at: 3, isLast: false });
      assert.deepEqual(number.find(" b"), { at: 6, isLast: true });
      yield;
      // What is refused leaves the drawing as it was, and a result that is none is zero.
      for (let i = 0; i < 100; i++) drawing.clear();
      drawn = line(1);
      number.draw(drawing);
      assert.deepEqual(number.find(""), { at: 0, isLast: false });
      has();
    });
    assert.deepEqual(told(errors), [
      "Stepper.draw: the drawing is too large",
      "Stepper.find: nothing is everywhere",
    ]);
    assert.equal(errors[0]!.line, drawn);
  });

  test("throws for what no drawing takes", () => {
    const drawing = new StepperDrawing();
    assert.throws(() => drawing.sign("\ud800", [], "", [], 1), TypeError);
    assert.throws(() => drawing.panel([1, 2, 3, 4], true, "bold" as Tone), /"plain" or "strong"/);
    assert.deepEqual([drawing._numbers, drawing._text], [[], ""]);
  });

  test("has events without a value and calls with several", async () => {
    const log: unknown[] = [];
    const errors = await runTold(function* (ui) {
      const state = ui.state(96);
      const number = stepper(ui).amount(state).onChange((now) => {
        log.push(now);
        state.set(now);
      });
      number.onLimit(() => log.push("limit"));
      ui.window().child(number);
      yield;
      number.step(2, 3);
      assert.equal(sample.amount(), 102);
      yield;
      assert.deepEqual(log, [98, 100, "limit", 102]);
    });
    assert.deepEqual(errors, []);
  });

  test("changes nothing with a value that has waited and is refused", async () => {
    const errors = await runTold(function* (ui) {
      const state = ui.state(1);
      const number = stepper(ui).amount(state);
      number.onChange((now) => state.set(now));
      ui.window().child(number);
      yield;
      sample.step(1);
      number.amount(-1);
      yield;
      assert.equal(sample.amount(), 2);
      // The signal is still followed.
      state.set(8);
      yield;
      assert.equal(sample.amount(), 8);
    });
    assert.deepEqual(told(errors), ["Stepper.amount: the amount cannot be -1"]);
  });

  test("has an agent read what the widget keeps and not what it was given", async () => {
    try {
      const errors = await runTold(function* (ui) {
        const state = ui.state(1);
        const number = stepper(ui).amount(state);
        ui.window().child(number);
        const shows = (amount: number) => {
          assert.equal(sample.amount(), amount);
          assert.equal(property(number, "value"), `String("${amount}")`);
        };
        yield;
        // The signal says 1, and the widget has gone from there to 8.
        sample.lead(8);
        yield;
        assert.equal(sample.calls(), 2);
        shows(8);
        state.set(2);
        yield;
        shows(2);
        // What it was led to is no longer what it has.
        state.set(8);
        yield;
        shows(8);
        sample.lead(9);
        yield;
        // A value takes the place of the signal also then.
        number.amount(8);
        shows(9);
        state.set(3);
        yield;
        shows(9);
        sample.lead(10);
        number.amount(9);
        yield;
        shows(10);
        number.amount(4);
        shows(4);
        sample.lead(5);
        yield;
        shows(5);
        // A status that there is not is as 0.
        sample.keepWith(2);
        number.amount(4);
        assert.equal(property(number, "value"), 'String("4")');
      });
      assert.deepEqual(told(errors), []);
    } finally {
      sample.keepWith(1);
    }
  });

  test("gives nothing back after a handler that takes over what the widget keeps", async () => {
    const errors = await runTold(function* (ui) {
      const state = ui.state(1);
      const number = stepper(ui).amount(state).onChange((now) => state.set(now));
      ui.window().child(number);
      yield;
      sample.lead(8);
      yield;
      assert.deepEqual([state.get(), sample.calls()], [8, 1]);
      assert.equal(property(number, "value"), 'String("8")');
      state.set(1);
      yield;
      // It is known to have it still, also after a value that is refused.
      assert.equal(sample.calls(), 2);
      assert.equal(property(number, "value"), 'String("8")');
      number.amount(-1);
      assert.equal(property(number, "value"), 'String("8")');
      state.set(8);
      yield;
      assert.deepEqual([sample.amount(), sample.calls()], [8, 3]);
      assert.equal(property(number, "value"), 'String("8")');
    });
    assert.deepEqual(told(errors), ["Stepper.amount: the amount cannot be -1"]);
  });

  test("is freed when its node ends", async () => {
    const calls: number[] = [];
    const errors = await runTold(function* (ui) {
      const number = stepper(ui).amount(ui.state(1));
      const window = ui.window().child(ui.label());
      ui.window().child(number);
      number.onChange((now) => {
        calls.push(now);
        number.destroy();
      });
      // One for each event, and for what learns of it.
      assert.ok(held() > 0);
      yield;
      sample.step(1);
      sample.step(1);
      assert.equal(sample.count(), 1);
      yield;
      assert.deepEqual([calls.length, sample.count(), held()], [1, 0, 0]);
      number.amount(2).onChange((now) => calls.push(now)).reset().width(1);
      window.child(ui.column());
      ui.window().child(stepper(ui)).close();
      assert.equal(sample.count(), 1);
      yield;
      assert.deepEqual([sample.count(), held()], [0, 0]);
      // The end of the application ends this one.
      stepper(ui).amount(ui.state(1));
    });
    assert.equal(errors.length, 5, told(errors).join("\n"));
    assert.deepEqual(errors.slice(0, 4).map((error) => error.method.split(".")[0]),
      ["Stepper", "Stepper", "Stepper", "Stepper"]);
  });

  test("has its callbacks kept for as long as the library may call them", async () => {
    const log: number[] = [];
    const errors = await runTold(function* (ui) {
      const number = stepper(ui);
      // Nothing of the application holds the handler or the handle but the binding.
      number.onChange((now) => log.push(now));
      ui.window().child(number);
      yield;
      let rounds = 0;
      yield* untilCollected(() => ++rounds > 5);
      sample.step(1);
      yield;
      assert.deepEqual(log, [1]);
    });
    assert.deepEqual(told(errors), []);
  });

  test("does nothing with a call after the node has ended", async () => {
    const log: number[] = [];
    const errors = await runTold(function* (ui) {
      const number = stepper(ui).onChange((now) => log.push(now));
      ui.window().child(number);
      yield;
      // The library calls from within `free`, and afterwards, which the contract forbids.
      sample.tellOnFree();
      number.destroy();
      sample.tellLate(5);
      yield;
      assert.deepEqual(log, []);
    });
    sample.tellLate(6);
    assert.deepEqual(log, []);
    assert.deepEqual(told(errors), []);
  });

  test("does nothing with a call after the application has ended", async () => {
    const log: number[] = [];
    const errors = await runTold(function* (ui) {
      const number = stepper(ui).onChange((now) => log.push(now));
      ui.window().child(number);
      hidden(number)._hear("testOnAsk", "test_on_ask", null, () => number.destroy());
      yield;
      // The application ends before the turn that would free it.
      sample.ask();
      ui.quit();
    });
    // The instance is freed with the application.
    assert.equal(sample.count(), 0);
    sample.tellLate(5);
    assert.deepEqual([log, told(errors)], [[], []]);
  });

  test("takes a call from another thread to that of the application", async () => {
    const log: number[] = [];
    const errors = await runTold(function* (ui) {
      const number = stepper(ui).onChange((now) => log.push(now));
      ui.window().child(number);
      yield;
      // The other thread waits until this one has heard it.
      sample.tellElsewhere(5);
      yield* until(() => log.length > 0 && sample.toldElsewhere());
      assert.deepEqual(log, [5]);
      number.destroy();
      sample.tellElsewhere(6);
      yield* until(() => sample.toldElsewhere());
      yield;
    });
    assert.deepEqual([log, told(errors)], [[5], []]);
  });

  test("runs an internal event at once, which only computes", async () => {
    const calls: string[] = [];
    let at = 0;
    const errors: NativaneError[] = [];
    await run(function* (ui) {
      const count = ui.state(0);
      const number = stepper(ui);
      ui.window().child(number);
      const asked = () => {
        calls.push("asked");
        // Never within itself.
        sample.ask();
        if (calls.length === 1) count.set(1);
        else throw new Error("no");
      };
      at = line(1);
      hidden(number)._hear("testOnAsk", "test_on_ask", null, asked);
      yield;
      sample.ask();
      // At once, and told in a turn that comes.
      assert.deepEqual([calls, count.get(), errors], [["asked"], 0, []]);
      yield;
      assert.equal(errors.length, 1);
      sample.ask();
      assert.deepEqual([calls.length, errors.length], [2, 1]);
      yield;
    }, (error) => errors.push(error));
    assert.deepEqual(told(errors), [
      "State.set: nothing can be changed while a signal, a text of a row or an order is computed",
      "Stepper.testOnAsk: the function has thrown Error: no",
    ]);
    assert.equal(errors[1]!.line, at);
    assert.ok(errors[1]!.cause instanceof Error);
  });

  test("gives an internal event with a value its value at once", async () => {
    let at = 0;
    const heard: number[] = [];
    const errors = await runTold(function* (ui) {
      const number = stepper(ui);
      ui.window().child(number);
      at = line(1);
      hidden(number)._hear("testOnLevel", "test_on_level", numberType, (amount: number) => {
        heard.push(amount);
        if (amount > 3) throw new Error("no");
      });
      yield;
      sample.level(3);
      assert.deepEqual(heard, [3]);
      yield;
      sample.level(5);
      yield;
    });
    assert.deepEqual(heard, [3, 5]);
    assert.deepEqual(told(errors), ["Stepper.testOnLevel: the function has thrown Error: no"]);
    assert.equal(errors[0]!.line, at);
  });

  test("refuses an internal function that returns a promise", async () => {
    const errors = await runTold(function* (ui) {
      const number = stepper(ui);
      ui.window().child(number);
      hidden(number)._hear("testOnAsk", "test_on_ask", null, async () => {});
      yield;
      sample.ask();
      yield;
    });
    assert.deepEqual(errors.map((error) => error.method), ["Stepper.testOnAsk"]);
    assert.match(errors[0]!.reason, /returned a promise/);
  });

  test("drops an event that waits when an internal event ends its node", async () => {
    const changed: number[] = [];
    const errors = await runTold(function* (ui) {
      const number = stepper(ui).onChange((now) => changed.push(now));
      ui.window().child(number);
      hidden(number)._hear("testOnAsk", "test_on_ask", null, () => number.destroy());
      yield;
      // It waits for its turn when the code of the package ends the node.
      sample.step(1);
      sample.ask();
      yield;
    });
    assert.deepEqual([changed, told(errors)], [[], []]);
  });

  test("is never freed within an internal event", async () => {
    const errors = await runTold(function* (ui) {
      const window = ui.column();
      ui.window().child(window);
      for (const isOfTheExtension of [false, true]) {
        const number = stepper(ui);
        window.child(number);
        hidden(number)._hear("testOnAsk", "test_on_ask", null, () => number.destroy());
        yield;
        if (isOfTheExtension) hidden(number)._invoke("testAskOf", "test_ask_of");
        else sample.ask();
        // Kept until the library is through with it.
        assert.deepEqual([sample.count(), sample.freedWithin()], [1, -1]);
        yield;
        assert.deepEqual([sample.count(), sample.freedWithin()], [0, 0]);
      }
    });
    assert.deepEqual(told(errors), []);
  });

  test("has errors that name the line of the application", async () => {
    let here = 0;
    const errors = wrongCalls((ui) => {
      here = line(1);
      stepper(ui).amount(-1);
      sample.begin(-1, true);
      stepper(ui).amount(-2).onChange(() => {}).reset().width(-3);
    });
    const file = fileURLToPath(import.meta.url);
    assert.deepEqual(errors.map((error) => [error.file, error.line, error.method]), [
      [file, here, "Stepper.amount"],
      [file, here + 2, "Stepper.new"],
    ]);
    assert.equal(errors[1]!.reason, "the engine is missing");

    // In a later value of a signal, that of the call which was given the signal.
    const later = await runTold(function* (ui) {
      const amount = ui.state(1);
      here = line(1);
      ui.window().child(stepper(ui).amount(amount));
      yield;
      amount.set(-7);
      yield;
    });
    assert.deepEqual(later.map((error) => [error.file, error.line, error.method]), [
      [file, here, "Stepper.amount"],
    ]);
  });

  test("has an agent enter a value and click a part", async () => {
    const errors = await runTold(function* (ui) {
      const amount = ui.state(3);
      const number = stepper(ui).amount(amount);
      number.onChange((now) => amount.set(now));
      ui.window().child(number);
      yield;
      perform(number, "type 12");
      yield* until(() => amount.get() === 12);
      perform(number, "part more");
      yield* until(() => amount.get() === 13);
      perform(number, "type many");
      yield;
      assert.equal(amount.get(), 13);
    });
    assert.deepEqual(told(errors), ['Stepper.enter: "many" is no number']);
  });

  test("runs a function that computes from a signal when it is asked to", async () => {
    const drawn: string[] = [];
    let at = 0;
    const errors = await runTold(function* (ui) {
      const level = ui.state(1);
      const other = ui.state(0);
      ui.window();
      yield;
      at = line(1);
      const computed = new Computed(ui, "Stepper", "draw", level, (...given: unknown[]) => {
        drawn.push(given.join(" "));
        if (given[1] === 3) other.get();
        if (given[1] === 4) throw new Error("no");
      });
      assert.ok(computed.isOutdated);
      assert.ok(computed.run("a"));
      assert.ok(!computed.isOutdated);
      level.set(2);
      assert.ok(computed.isOutdated);
      assert.ok(computed.run("b"));
      level.set(3);
      computed.run("c");
      level.set(4);
      assert.ok(!computed.run("d"));
      computed.complain("that is wrong");
      report(ui, computed.given.call, "that too");
      yield;
    });
    assert.deepEqual(drawn, ["a 1", "b 2", "c 3", "d 4"]);
    assert.deepEqual(errors.map((error) => [error.method, error.line]),
      Array.from({ length: 4 }, () => ["Stepper.draw", at]));
    assert.match(errors[0]!.reason, /no input/);
  });

  test("has a function that computes refused if it is none", () => {
    const errors = wrongCalls((ui) => {
      new Computed(ui, "Stepper", "draw", 1 as never, () => {});
      new Computed(ui, "Stepper", "draw", ui.state(1), 2 as never);
    });
    assert.deepEqual(told(errors), [
      "Stepper.draw: takes a signal, not 1",
      "Stepper.draw: takes a function, not 2",
    ]);
  });

  test("knows the size that the layout has given it", async () => {
    await run(function* (ui) {
      const number = stepper(ui).width(120).height(40);
      ui.window().child(ui.column().child(number));
      const size = () => (number as unknown as { _computedSize(): unknown })._computedSize();
      yield;
      assert.deepEqual(size(), [120, 40]);
      number.destroy();
      assert.equal(size(), undefined);
    });
  });
});

describe("the library of an extension", () => {
  class Other extends Extension {
    constructor(ui: Ui, library: Library) {
      super(ui, library, "stepper");
    }
  }

  // Nothing is there. On Windows the path of a module has a drive.
  const nowhere = pathToFileURL(join(tmpdir(), "nobody/src/a.ts")).href;
  const declare = (name: string, version: [number, number], module = nowhere) =>
    new Library({ module, package: "@nobody/other", name, version, ffi });

  const why = (...libraries: Library[]) =>
    wrongCalls((ui) => {
      for (const library of libraries) new Other(ui, library).width(1).destroy();
    });

  /** With the variable of the environment that names the file of this library. */
  function at<T>(file: string, run: () => T): T {
    process.env["NATIVANE_NOTHING_LIBRARY"] = file;
    try {
      return run();
    } finally {
      delete process.env["NATIVANE_NOTHING_LIBRARY"];
    }
  }

  const own = process.env["NATIVANE_EXTENSION_TEST_LIBRARY"]!;

  test("is an error of `new` if it has another version", () => {
    const errors = why(
      declare("nativane_extension_test", [0, 2]),
      declare("nativane_extension_test", [1, 0]),
    );
    assert.deepEqual(errors.map((error) => [error.method, error.reason]), [
      ["Other.new", "the library of the package @nobody/other has the version 0.1, and this " +
        "needs 0.2"],
      ["Other.new", "the library of the package @nobody/other has the version 0.1, and this " +
        "needs 1.0"],
    ]);
  });

  test("is an error of `new` if the package has none for the platform", () => {
    const [missing] = why(declare("nativane_nothing", [0, 1]));
    assert.match(
      missing!.reason,
      /^the package @nobody\/other has no library nativane_nothing for [a-z0-9]+-[a-z0-9]+: there is no .*nativane_nothing\.(so|dll|dylib)\. The variable NATIVANE_NOTHING_LIBRARY can name the file$/,
    );
    const { arch } = process;
    Object.defineProperty(process, "arch", { value: "mips" });
    try {
      const [unknown] = why(declare("nativane_nothing", [0, 1]));
      assert.equal(
        unknown!.reason,
        `the package @nobody/other has no library nativane_nothing for ${process.platform} on ` +
          "mips. The variable NATIVANE_NOTHING_LIBRARY can name the file",
      );
    } finally {
      Object.defineProperty(process, "arch", { value: arch });
    }
  });

  test("is an error of `new` if it cannot be loaded or is another one", () => {
    const library = () => declare("nativane_nothing", [0, 1]);
    const [broken] = at(fileURLToPath(import.meta.url), () => why(library()));
    assert.match(broken!.reason, /^the library nativane_nothing of the package @nobody\/other cannot be loaded: .*NATIVANE_NOTHING_LIBRARY/);
    const [wrong] = at(own, () => why(library()));
    assert.match(wrong!.reason, /cannot be loaded: .*: it has no function nativane_nothing_version\./);
  });

  test("says what to install if it is missing", () => {
    const library = declare("nativane_nothing", [0, 1]);
    library.missing = { somewhat: "Not this.", nativane_nothing: "Install it." };
    const [error] = at("/nowhere/libnativane_nothing.so", () => why(library));
    assert.ok(error!.reason.endsWith(". Install it."), error!.reason);
    assert.doesNotMatch(error!.reason, /Not this/);
  });

  test("is taken from the directory of the platform in the package", () => {
    const directory = mkdtempSync(join(tmpdir(), "nativane-"));
    const variable = process.env["NATIVANE_EXTENSION_TEST_LIBRARY"];
    try {
      const platform = packageFor(process.platform, process.arch)!.replace("@nativane/", "");
      const file = own.split(/[\\/]/).at(-1)!;
      mkdirSync(join(directory, "lib", platform), { recursive: true });
      copyFileSync(own, join(directory, "lib", platform, file));
      delete process.env["NATIVANE_EXTENSION_TEST_LIBRARY"];
      const module = pathToFileURL(join(directory, "src/generated.ts")).href;
      const library = declare("nativane_extension_test", [0, 1], module);
      assert.equal(library.function("version", "u32", [])(), 1);
      // A function that it does not have is an error, and no crash.
      assert.equal(library.function("nothing", "i32", [])(), -1);
      assert.equal(
        library.lastError(),
        "the library nativane_extension_test has no function nativane_extension_test_nothing",
      );
    } finally {
      process.env["NATIVANE_EXTENSION_TEST_LIBRARY"] = variable;
      // Windows keeps a file that is loaded.
      if (process.platform !== "win32") rmSync(directory, { recursive: true, force: true });
    }
  });

  test("is not needed to import the binding", () => {
    assert.equal(library_.name, "nativane_extension_test");
  });
});

describe("a value of an enum", () => {
  // As in every language, and as the library takes it from the agent.
  test("is for an agent what it is in the description", () => {
    const look = enumeration<"plain" | "very-bright">({ "plain": 1, "very-bright": 2 });
    assert.equal(look.text(1), "plain");
    assert.equal(look.text(2), "very_bright");
    assert.equal(look.text(7), "7");
  });
});

describe("a number", () => {
  // `%.15g` of C, or with 16 or 17 digits if fewer do not give it back.
  test("is for an agent what C writes", () => {
    const written: [number, string][] = [
      [0, "0"],
      [-0, "-0"],
      [3, "3"],
      [-2.5, "-2.5"],
      [0.1, "0.1"],
      [0.1 + 0.2, "0.30000000000000004"],
      [1e-7, "1e-07"],
      [0.0001, "0.0001"],
      [123456789012345, "123456789012345"],
      [1e15, "1e+15"],
      [1e100, "1e+100"],
      [5e-324, "4.94065645841247e-324"],
      // Halfway between two of 16 digits C takes the even one.
      [908408491457564.25, "908408491457564.2"],
      [908408491457564.75, "908408491457564.8"],
      [-908408491457564.25, "-908408491457564.2"],
      [Infinity, "inf"],
      [-Infinity, "-inf"],
      [NaN, "nan"],
    ];
    for (const [value, text] of written) assert.equal(numberType.text(value), text);
  });
});

describe("the ffi of a package", () => {
  test("takes texts and addresses, and its callbacks can be released", () => {
    const loaded = ffi.open(process.env["NATIVANE_EXTENSION_TEST_LIBRARY"]!);
    assert.equal(loaded.function("nativane_extension_test_nothing", "void", []), undefined);
    const error = loaded.function("nativane_extension_test_last_error", "text", [])!;
    assert.equal(typeof error(), "string");
    const last = loaded.function("nativane_extension_test_test_last", "address", [])!;
    assert.equal(last(), 0n);
    const callback = ffi.callback("i32", ["address"], () => 0);
    assert.equal(typeof callback.address, "bigint");
    callback.release();
    assert.throws(() => callback.release());
  });
});

// koffi runs C on a stack of its own, on which the library calls the addon only if C runs a loop
// of the platform there, as a modal dialog does. Steps stand for that.
describe("a loop of the platform within koffi", () => {
  const library = fileURLToPath(
    new URL(
      process.platform === "win32" ? "nativane_ffi.dll"
        : process.platform === "darwin" ? "libnativane_ffi.dylib" : "libnativane_ffi.so",
      pathToFileURL(process.env["NATIVANE_ADDON"]!),
    ),
  );
  const step = koffi.load(library).func("nva_app_step", "int32_t", ["uint64_t", "double"]);
  const post = koffi.load(library).func("nva_app_post", "int32_t",
    ["uint64_t", koffi.pointer(koffi.proto("void NativaneTestTask(void *data)")), "void *", "void *"]);

  /**
   * Runs the loop within koffi until the functions posted so far have come due there. A step is
   * one iteration of the loop, which may do something else than a turn, such as a picture. So a
   * function of koffi is posted after them, which koffi, unlike the addon, calls there.
   */
  function turnWithinKoffi(app: Application): void {
    let isOver = false;
    const last = koffi.register(() => void (isOver = true), "NativaneTestTask *");
    try {
      assert.equal(post(app.handle, last, null, null), 0, native.lastError());
      const end = performance.now() + 10_000;
      while (!isOver && performance.now() < end) assert.equal(step(app.handle, 0), 1);
      assert.ok(isOver, "no turn within koffi");
    } finally {
      koffi.unregister(last);
    }
  }

  test("is an error once JavaScript can run again", async () => {
    const errors: NativaneError[] = [];
    const app = new Application("org.example.Elsewhere", (error) => errors.push(error));
    const ran: string[] = [];
    app.build((ui) => void ui.window());
    acts.testStep(app.handle);
    native.appPost(app.handle, () => ran.push("first"));
    native.appPost(app.handle, () => ran.push("second"));
    turnWithinKoffi(app);
    assert.deepEqual([ran, errors.length], [[], 0]);
    native.appPost(app.handle, () => ran.push("third"));
    while (ran.length === 0) acts.testStep(app.handle);
    assert.deepEqual(ran, ["third"]);
    assert.deepEqual(errors.map(({ method }) => method), ["run"]);
    assert.match(errors[0]!.reason, /koffi has run a loop of the platform/);
    native.appQuit(app.handle);
    await runToEnd(app);
    assert.equal(errors.length, 1);
  });

  test("frees what ends in it once JavaScript can run again", async () => {
    const app = new Application("org.example.Elsewhere", () => {});
    let number!: Stepper;
    app.build((ui) => void ui.window().child(ui.column().child(number = stepper(ui))));
    acts.testStep(app.handle);
    native.appPost(app.handle, () => {});
    const destroy = koffi.load(library).func("nva_node_destroy", "int32_t", ["uint64_t"]);
    destroy(number.handle_);
    assert.equal(sample.count(), 1);
    acts.testStep(app.handle);
    assert.equal(sample.count(), 0);
    native.appQuit(app.handle);
    await runToEnd(app);
  });
});

describe("a worker with an extension", () => {
  // WebKit has threads that run until the process ends. With the library they would lose their
  // code, as Node gives up what koffi has loaded at the end of a worker, and of the program.
  test("leaves the library loaded at its end", () => {
    const program = fileURLToPath(new URL("extension-stays.ts", import.meta.url));
    const output = execFileSync(process.execPath, [program], { encoding: "utf8", timeout: 30_000 });
    assert.equal(output, "false\ntrue\ntrue\n");
  });

  // On macOS only the main thread can have an application.
  const skip = hasPlatform && process.platform === "darwin";
  test("leaves the process intact when it is terminated", { skip }, () => {
    const program = fileURLToPath(new URL("extension-worker.ts", import.meta.url));
    const output = execFileSync(process.execPath, [program], { encoding: "utf8", timeout: 30_000 });
    const isOver = hasPlatform && process.platform === "linux";
    assert.equal(output, `1 in the worker\nterminated\n${isOver ? "" : "1 2 4\n"}`);
  });
});
