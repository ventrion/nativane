// What a NativeHost has for the widget in it, `follow` and `parts`, and the clipboard.

import assert from "node:assert/strict";
import { test } from "node:test";

import { Application } from "../src/application.ts";
import type { NativaneError } from "../src/errors.ts";
import type { Part } from "../src/host.ts";
import { native } from "../src/native.ts";
import type { Node } from "../src/node.ts";
import { control } from "../src/win32.ts";
import { acts, perform, refusal, run, runToEnd, until } from "./support.ts";

const parts = (host: Node): string => acts.testParts(host.handle_);

test("a function follows a signal, first in the next turn and then with each change", async () => {
  await run(function* (ui) {
    const seen: unknown[] = [];
    const level = ui.state(1);
    const other = ui.state(10);
    const host = ui.nativeHost();
    assert.equal(host.follow(level, (value) => seen.push(value)), host);
    level.set(2);
    assert.equal(seen.length, 0);
    ui.window().child(host);
    yield;
    assert.deepEqual(seen.splice(0), [2]);
    // A second call adds one.
    host.follow(level.map((n) => n > 5), (isHigh) => seen.push(isHigh, other.get()));
    yield;
    assert.deepEqual(seen.splice(0), [false, 10]);
    level.set(3);
    level.set(4);
    assert.equal(seen.length, 0);
    yield;
    assert.deepEqual(seen.splice(0), [4]);
    other.set(20);
    yield;
    assert.equal(seen.length, 0);
    level.set(6);
    yield;
    assert.deepEqual(seen, [6, true, 20]);
  });
});

test("it may set what it follows, and ends with the node", async () => {
  await run(function* (ui) {
    const seen: number[] = [];
    const level = ui.state(0);
    const host = ui.nativeHost().follow(level, (value) => {
      seen.push(value);
      level.set(Math.min(value + 1, 3));
    });
    ui.window().child(host);
    yield;
    assert.deepEqual(seen, [0, 1, 2, 3]);
    const before = native.callbacks();
    host.destroy();
    assert.equal(native.callbacks(), before - 1);
    level.set(7);
    yield;
    assert.deepEqual(seen, [0, 1, 2, 3]);
  });
});

test("wrong calls of follow and parts are errors", async () => {
  const refused = refusal((ui) => {
    const host = ui.nativeHost() as any;
    const level = ui.state(0);
    host.follow(5, () => {});
    host.follow(level, "show");
    host.follow(level, undefined);
    host.parts(5);
    const gone = ui.nativeHost();
    gone.destroy();
    gone.follow(level, () => {});
    // One that could not be made and has no value is no error of its own.
    host.follow((level as any).map("text"), () => assert.fail());
  });
  assert.deepEqual(refused, [
    "NativeHost.follow: takes a signal, not 5",
    'NativeHost.follow: takes a function, not "show"',
    "NativeHost.follow: takes a function, not undefined (is it called here, as in `save()`, " +
      "instead of named?)",
    "NativeHost.parts: takes a function, not 5",
    "NativeHost.follow: the node was destroyed",
    'Signal.map: takes a function, not "text"',
  ]);
});

test("without a screen there is no place for a widget", async () => {
  const none = 'the backend does not have the capability "native_host"';
  const address = (wrong: string) => `takes the address of a widget, a bigint, not ${wrong}`;
  const style = 0x10000;
  assert.deepEqual(
    refusal((ui) => {
      const host = ui.nativeHost();
      ui.window().child(host);
      assert.equal(host.content(1n), host);
      host.removeContent();
      for (const wrong of [1, "1", null, -1n, 2n ** 64n]) host.content(wrong as never);
      assert.equal(control(ui, "Static", "", style, 100, 20), 0n);
    }),
    [
      `NativeHost.content: ${none}`,
      `NativeHost.removeContent: ${none}`,
      ...["1", '"1"', "null", "-1n", "18446744073709551616n"].map((wrong) =>
        `NativeHost.content: ${address(wrong)}`
      ),
      `win32.control: ${none}`,
    ],
  );
});

test("the parts are asked for when somebody looks", async () => {
  await run(function* (ui) {
    const clicked: string[] = [];
    const wide = ui.state(20);
    let asked = 0;
    function* tell(): Generator<Part> {
      asked += 1;
      yield { name: "a", text: "Wörter", frame: { x: 0, y: 0, width: wide.get(), height: 10 } };
      yield { name: "b", text: "", frame: { x: 20.5, y: 0, width: 20, height: 10 } };
    }
    const host = ui.nativeHost();
    ui.window().child(host);
    assert.equal(parts(host), "nobody tells them");
    assert.equal(host.parts(tell).onClickPart((name) => clicked.push(name)), host);
    yield;
    assert.equal(asked, 0);
    assert.equal(parts(host), "a=Wörter 0,0,20,10; b= 20.5,0,20,10");
    wide.set(30);
    assert.equal(parts(host), "a=Wörter 0,0,30,10; b= 20.5,0,20,10");
    assert.equal(asked, 2);
    perform(host, "part b");
    yield;
    assert.deepEqual(clicked, ["b"]);
    host.parts(() => []);
    assert.equal(parts(host), "");
  });
});

test("a wrong part is told of and left out", async () => {
  const errors: NativaneError[] = [];
  await run(function* (ui) {
    const state = ui.state(0);
    const frame = { x: 0, y: 0, width: 1, height: 1 };
    const odd = [
      "a",
      { name: 1, text: "", frame },
      { name: "c", text: "" },
      { name: "d", text: "", frame: { ...frame, x: "1" } },
      // Node would change half of a character without a word.
      { name: "f\ud83d", text: "", frame },
      { name: "g", text: "\ude00", frame },
    ] as unknown as Part[];
    const host = ui.nativeHost().parts(() => [...odd, { name: "e", text: "", frame }]);
    ui.window().child(host);
    yield;
    assert.equal(parts(host), "e= 0,0,1,1");
    yield* until(() => errors.length === 6);
    for (const error of errors.splice(0)) {
      assert.match(
        error.message,
        /^NativeHost\.parts: takes a function that returns parts, each .*, not .*host\.test\.ts:/,
      );
    }
    host.parts(() => {
      state.set(1);
      throw new RangeError("no parts today");
    });
    assert.equal(parts(host), "");
    yield* until(() => errors.length === 2);
    assert.deepEqual(errors.map((error) => error.method), ["State.set", "NativeHost.parts"]);
    assert.ok(errors[1]!.cause instanceof RangeError);
  }, (error) => errors.push(error));
});

test("what is copied is pasted later and once", async () => {
  const found: string[] = [];
  await run(function* (ui) {
    ui.window();
    ui.copyText("a\r\nbü😀");
    ui.pasteText((text) => found.push(text));
    assert.equal(found.length, 0);
    yield* until(() => found.length === 1);
    ui.copyText("");
    ui.pasteText((text) => found.push(text));
    yield* until(() => found.length === 2);
    yield;
    // Comes too late.
    ui.quit();
    ui.pasteText((text) => found.push(text));
  });
  assert.deepEqual(found, ["a\nbü😀", ""]);
});

test("what is wrong with the clipboard goes to the handler for errors", async () => {
  const errors: NativaneError[] = [];
  await run(function* (ui) {
    const any = ui as any;
    ui.window();
    yield;
    any.copyText(5);
    any.copyText("secret\ud800");
    any.pasteText("text");
    ui.pasteText(() => {
      throw new RangeError("bad text");
    });
    yield* until(() => errors.length === 4);
    // Nothing that computes may use it, whether the library knows of it or not.
    ui.state(1).map(() => ui.copyText("computed"));
    ui.records([1], (n) => {
      ui.pasteText(() => assert.fail());
      return String(n);
    });
    yield* until(() => errors.length === 6);
  }, (error) => errors.push(error));
  const why = "nothing can be changed while a signal, a text of a row or an order is computed";
  assert.deepEqual(errors.map(({ method, reason }) => `${method}: ${reason}`), [
    "Ui.copyText: takes a string, not a value of the type number",
    "Ui.copyText: takes a string without halves of surrogate pairs",
    "Ui.pasteText: takes a function, not a string",
    "Ui.pasteText: the function has thrown RangeError: bad text",
    `Ui.copyText: ${why}`,
    `Ui.pasteText: ${why}`,
  ]);
  for (const error of errors) assert.doesNotMatch(String(error.stack), /secret/);
});

test("what goes wrong in a turn is told as well", async () => {
  const errors: NativaneError[] = [];
  const app = new Application("dev.nativane.Test", (error) => errors.push(error));
  app.build((ui) => {
    ui.window();
    acts.testSetClipboard(app.handle, "", "no clipboard today");
    ui.copyText("secret");
    const end = performance.now() + 10_000;
    const wait = (): void => {
      if (errors.length > 0 || performance.now() > end) ui.quit();
      else ui.post(wait);
    };
    wait();
  });
  // The status of a run that has failed.
  await runToEnd(app, -15);
  assert.deepEqual(errors.map((error) => error.message), [
    "run: the text was not copied to the clipboard: no clipboard today",
  ]);
});

test("posted functions run in their order, later, and none after quit", async () => {
  const log: string[] = [];
  const app = new Application("dev.nativane.Test");
  app.build((ui) => {
    ui.window();
    assert.equal(ui.post(() => log.push("first")), true);
    ui.post(() => {
      ui.post(() => log.push("later"));
      log.push("second");
    });
    ui.post(() => {
      log.push("third");
      ui.post(() => {
        ui.quit();
        ui.post(() => log.push("never"));
      });
      ui.post(() => log.push("never"));
    });
    assert.deepEqual(log, []);
  });
  assert.equal(acts.testRun(app.handle), 0);
  app.ended();
  assert.deepEqual(log, ["first", "second", "third", "later"]);
  assert.equal(native.callbacks(), 0);
});
