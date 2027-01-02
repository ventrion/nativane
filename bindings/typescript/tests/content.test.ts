// Widgets of the platform in a NativeHost, where there is a platform. Without a screen
// host.test.ts has what is an error then.

import assert from "node:assert/strict";
import process from "node:process";
import { after as afterAll, test } from "node:test";

import koffi from "koffi";

import { widgets } from "../conformance/widgets.ts";
import { InterfaceError, type NativaneError } from "../src/errors.ts";
import type { Column, NativeHost, Ui } from "../src/generated.ts";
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

// The examples of the skill for coding agents, which `cargo xtask gen` copies into it.

function volumeOfGtk(ui: Ui): Column {
  // snippet: gtk
  // The functions of GTK that this takes, with the package koffi: `npm install koffi`.
  const gtk = koffi.load("libgtk-4.so.1");
  const newScale = gtk.func(
    "void *gtk_scale_new_with_range(int orientation, double min, double max, double step)",
  );
  const getValue = gtk.func("double gtk_range_get_value(void *range)");
  const setValue = gtk.func("void gtk_range_set_value(void *range, double value)");
  const connect = gtk.func(
    "unsigned long g_signal_connect_data(void *instance, str signal, void *handler, " +
      "void *data, void *destroy, int flags)",
  );

  const volume = ui.state(50);
  const scale = newScale(0, 0, 100, 1) as bigint;
  // What happens in the widget comes into the interface through a state.
  const type = koffi.pointer(koffi.proto("void", ["void *", "void *"]));
  const changed = koffi.register(() => volume.set(getValue(scale) as number), type);
  connect(scale, "value-changed", changed, null, null, 0);

  // A widget asks for little space, so say what it gets.
  const host = ui.nativeHost()
    .id("volume")
    .width(240)
    .height(40)
    .content(scale)
    // What changes the state gets to the widget through this.
    .follow(volume, (value) => setValue(scale, value));
  const mute = ui.button().text("Mute").onClick(() => volume.set(0));
  const label = ui.label().text(volume.map((volume) => `${volume.toFixed(0)} %`));
  return ui.column().child(host).child(label).child(mute);
  // end: gtk
}

function calendarOfWindows(ui: Ui): NativeHost {
  // snippet: win32
  // The class "SysMonthCal32" with no text, and the natural size in logical pixels. With
  // WS_TABSTOP, Tab stops at it. From "nativane/win32".
  const WS_TABSTOP = 0x00010000;
  const calendar = control(ui, "SysMonthCal32", "", WS_TABSTOP, 230, 165);
  const host = ui.nativeHost().id("calendar").content(calendar);
  // end: win32
  return host;
}

function datePickerOfMacOs(ui: Ui): NativeHost {
  // snippet: appkit
  // The runtime of Objective-C, with the package koffi: `npm install koffi`.
  const objc = koffi.load("/usr/lib/libobjc.A.dylib");
  const classOf = objc.func("void *objc_getClass(const char *name)");
  const selector = objc.func("void *sel_registerName(const char *name)");
  const send = objc.func("void *objc_msgSend(void *object, void *selector)");

  const picker = send(classOf("NSDatePicker"), selector("new")) as bigint;
  const host = ui.nativeHost().id("date").content(picker);
  // The host keeps it now, so what `new` has made is let go.
  send(picker, selector("release"));
  // end: appkit
  return host;
}

const examples = { linux: volumeOfGtk, win32: calendarOfWindows, darwin: datePickerOfMacOs };

test("the example of the skill runs", options, async () => {
  const example = examples[process.platform as keyof typeof examples];
  await run(ID, (ui) => {
    ui.window().child(example(ui));
    ui.quit();
  });
});
