// Widgets of the platform in a NativeHost, where there is a platform. Without a screen
// host.test.ts has what is an error then.

import assert from "node:assert/strict";
import { after as afterAll, test } from "node:test";

import { widgets } from "../conformance/widgets.ts";
import { InterfaceError, type NativaneError } from "../src/errors.ts";
import type { NativeHost } from "../src/generated.ts";
import { run } from "../src/run.ts";
import { control } from "../src/win32.ts";
import { begin, endAll, hasPlatform, stepped } from "./running.ts";

const ID = "dev.nativane.Content";
const options = { timeout: 20_000, skip: !hasPlatform };
const isWindows = process.platform === "win32";

afterAll(endAll);

/** Until the widget has a parent, or has none: with GTK that takes an iteration of the loop. */
async function until(isSo: () => boolean): Promise<void> {
  const since = Date.now();
  while (!isSo()) {
    assert.ok(Date.now() - since < 10_000, "the widget does not get there");
    await stepped();
  }
}

test("a widget is shown, and can be used again", options, async () => {
  const { drawing, field, parentOf } = widgets();
  let first!: NativeHost, second!: NativeHost, widget!: bigint, another!: bigint;
  let quit!: () => void;
  const running = begin(ID, (ui) => {
    quit = () => ui.quit();
    [first, second] = [ui.nativeHost().id("a"), ui.nativeHost().id("b")];
    [widget, another] = [drawing(ui), field(ui)];
    assert.equal(first.content(widget), first);
    ui.window().child(ui.column().children(first, second));
  });
  await until(() => parentOf(widget) !== null);
  first.removeContent();
  second.content(widget);
  first.content(another);
  await until(() => parentOf(widget) !== null && parentOf(another) !== null);
  // Without effect, as there is none.
  first.removeContent();
  first.removeContent();
  await until(() => parentOf(another) === null);
  assert.notEqual(parentOf(widget), null);
  quit();
  await running;
  // Nothing is said after the end.
  assert.equal(first.content(widget), first);
  first.removeContent();
});

test("what is no free widget is refused", options, async () => {
  const { drawing, other } = widgets();
  let errors: readonly NativaneError[] = [];
  const build = run(ID, (ui) => {
    const host = ui.nativeHost();
    const widget = drawing(ui);
    ui.window().child(ui.column().children(host, ui.nativeHost().content(widget)));
    host.content(0n);
    host.content(other());
    host.content(widget);
  });
  await assert.rejects(build, (error) => {
    assert.ok(error instanceof InterfaceError);
    errors = error.errors as NativaneError[];
    return true;
  });
  const reasons = errors.map(({ method, reason }) => `${method}: ${reason}`);
  assert.equal(reasons.length, 3, reasons.join("\n"));
  assert.match(reasons[0]!, /^NativeHost\.content: the (widget|window|view) is NULL$/);
  assert.match(reasons[1]!, /^NativeHost\.content: (the object is not an? |.*cannot be hosted)/);
  assert.match(reasons[2]!, /^NativeHost\.content: .*cannot be hosted/);
  for (const error of errors) assert.match(String(error), /\(content\.test\.ts:\d+\)$/);
});

test("a control that Windows does not make is an error", { ...options, skip: !isWindows || !hasPlatform }, async () => {
  const build = run(ID, (ui) => {
    ui.window();
    assert.equal(control(ui, "NoSuchClass", "", 0, 10, 10), 0n);
    for (const wrong of [["Static", 5, 0, 10], ["Static", "", "0", 10], ["Static", "", 0, NaN]]) {
      const [name, text, style, width] = wrong as [string, string, number, number];
      assert.equal(control(ui, name, text, style, width, 10), 0n);
    }
  });
  await assert.rejects(build, (error) => {
    assert.ok(error instanceof InterfaceError);
    const reasons = error.errors.map(String);
    assert.equal(reasons.length, 4, reasons.join("\n"));
    assert.match(reasons[0]!, /win32\.control: .*NoSuchClass/);
    for (const reason of reasons) assert.match(reason, /win32\.control: .*\(content\.test\.ts:\d+\)/);
    return true;
  });
});
