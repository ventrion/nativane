// What goes, and when: with the node, when nothing refers to it any more, or at the end.

import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { Worker } from "node:worker_threads";

import { Application } from "../src/application.ts";
import { native } from "../src/native.ts";
import type { Child } from "../src/node.ts";
import type { Signal } from "../src/signal.ts";
import { acts, collected, ID, rows, run, runToEnd, untilCollected } from "./support.ts";

/** Whether the library has given the signal up. */
const isGone = (signal: bigint): boolean => native.signalRefresh(signal) !== 0;

test("signals that nobody uses any more are released", async () => {
  await run(function* (ui) {
    ui.window();
    yield;
    const before = native.callbacks();
    const handles: bigint[] = [];
    const make = (): void => {
      const count = ui.state(0);
      // Its function holds itself, through the variables that both share.
      const derived: Signal<number> = count.map((n) => n < 0 ? derived.get() : n);
      const both = derived.combine(count, (a, b) => a + b);
      const records = ui.records([1], String);
      const some = records.selected(ui.state(["1"])).map((found) => found.length);
      for (const signal of [count, derived, both, records.source_, some]) {
        handles.push(signal.handle_);
      }
    };
    for (let i = 0; i < 100; i++) make();
    assert.ok(native.callbacks() > before);
    yield* untilCollected(() => native.callbacks() === before);
    for (const handle of handles) assert.ok(isGone(handle));
  }, () => {});
});

test("a signal stays for as long as something needs it", async () => {
  await run(function* (ui) {
    const count = ui.state(1);
    const seen: number[] = [];
    const label = ui.label();
    const host = ui.nativeHost();
    ui.window().child(ui.column().children(label, host));
    yield;
    const before = native.callbacks();
    const gone: bigint[] = [];
    const make = (): Signal<number> => {
      const first = count.map((n) => n + 1);
      const second = first.map((n) => n * 2);
      const unused = count.map((n) => n);
      gone.push(unused.handle_);
      label.text(second.map(String));
      host.follow(first.map((n) => -n), (n) => seen.push(n));
      return second;
    };
    const kept = make();
    yield* untilCollected(() => gone.every(isGone));
    count.set(5);
    assert.equal(kept.get(), 12);
    yield;
    yield;
    assert.equal(seen.at(-1), -6);
    // The application has nothing of what computes this text.
    assert.equal(acts.testProperty(label.handle_, "text"), 'String("12")');
    label.text("a value");
    host.destroy();
    // `kept` and the one that it is made of.
    yield* untilCollected(() => native.callbacks() <= before + 2);
    assert.equal(kept.get(), 12);
  });
});

test("a row and a selection follow after the collector has run", async () => {
  await run(function* (ui) {
    const notes = ui.records([{ key: "a", text: "one" }, { key: "b", text: "two" }], (n) => n.key);
    const keys = ui.state<readonly string[]>(["b"]);
    const label = ui.label();
    const list = ui.list().rowHeight(20).height(100);
    const unused: bigint[] = [];
    const make = (): void => {
      label.text(notes.selected(keys).map((found) => found.map((n) => n.text).join()));
      list.records(notes, (note) => ui.label().text(note.map((n) => n.text.toUpperCase())));
      unused.push(ui.state(0).map((n) => n).handle_);
    };
    make();
    ui.window().child(ui.column().children(label, list));
    yield;
    yield* untilCollected(() => unused.every(isGone));
    notes.put({ key: "b", text: "three" });
    yield;
    yield;
    assert.equal(acts.testProperty(label.handle_, "text"), 'String("three")');
    assert.match(rows(list), /=THREE$/);
    keys.set(["a", "b"]);
    yield;
    yield;
    assert.equal(acts.testProperty(label.handle_, "text"), 'String("one,three")');
  });
});

test("rows that are made by hand leave nothing", async () => {
  await run(function* (ui) {
    const selected = ui.state(0);
    const column = ui.column();
    ui.window().child(column);
    yield;
    const before = native.callbacks();
    const handles: bigint[] = [];
    const row = (number: number): Child => {
      const isOpen = ui.state(false);
      const isSelected = selected.map((n) => n === number);
      const both = isSelected.combine(isOpen, (a, b) => a && b);
      for (const signal of [isOpen, isSelected, both]) handles.push(signal.handle_);
      return ui.row().children(
        ui.button().text(both.map(String)).onClick(() => isOpen.set(!both.get())),
        ui.checkbox().checked(isOpen).onChange((isOn) => isOpen.set(isOn)),
      );
    };
    for (let round = 0; round < 20; round++) {
      column.children(...Array.from({ length: 20 }, (_, number) => row(number)));
      selected.update((n) => n + 1);
      yield;
      column.clear();
      yield;
    }
    yield* untilCollected(() => native.callbacks() === before);
    for (const handle of handles) assert.ok(isGone(handle));
  });
});

test("what is replaced, destroyed or refused is released at once", async () => {
  await run(function* (ui) {
    const button = ui.button();
    ui.window().child(button);
    yield;
    const before = native.callbacks();
    button.onClick(() => {});
    button.onClick(() => {});
    assert.equal(native.callbacks(), before + 1);
    button.destroy();
    assert.equal(native.callbacks(), before);
    button.onClick(() => {});
    button.text(ui.state("a"));
    assert.equal(native.callbacks(), before);
    yield;
  }, () => {});
});

test("nothing keeps an application that has ended", async () => {
  const things: WeakRef<object>[] = [];
  const make = async (): Promise<void> => {
    const app = new Application(ID, () => {});
    app.build((ui) => {
      const count = ui.state(0);
      const derived = count.map((n) => n + 1);
      const window = ui.window();
      const names = ui.records(["a"], (name) => name);
      const list = ui.list().records(names, (name) => ui.label().text(name));
      window.child(ui.column().children(list, ui.button().text(derived.map(String))));
      window.onClosed(() => [ui, window, list, names, derived]);
      things.push(...[app, ui, count, derived, window, names, list].map((x) => new WeakRef(x)));
      ui.post(() => ui.post(() => ui.quit()));
    });
    await runToEnd(app);
  };
  await make();
  assert.equal(native.callbacks(), 0);
  await collected(() => things.every((thing) => thing.deref() === undefined));
});

const WORKER = fileURLToPath(new URL("worker.ts", import.meta.url));

/** What the worker has sent before its end, and the code of that. */
function inWorker(what: string): Promise<[unknown[], number]> {
  return new Promise((resolve, reject) => {
    const messages: unknown[] = [];
    const worker = new Worker(WORKER, { workerData: what });
    worker.on("message", (message) => {
      messages.push(message);
      if (message === "terminate") void worker.terminate();
    });
    worker.on("error", reject);
    worker.on("exit", (code) => resolve([messages, code]));
  });
}

test("two workers have an application each", async () => {
  const before = native.callbacks();
  const both = await Promise.all([inWorker("one"), inWorker("two")]);
  assert.deepEqual(both, [
    [["one 0", "one 1", "one: 0 callbacks"], 0],
    [["two 0", "two 1", "two: 0 callbacks"], 0],
  ]);
  assert.equal(native.callbacks(), before);
});

test("a worker may end while the library has its functions", async () => {
  // Once by itself, once in a handler, and once from outside.
  assert.deepEqual(await inWorker("leave"), [[], 0]);
  // And once with an application that ends after its environment.
  assert.deepEqual(await inWorker("late"), [[], 0]);
  assert.deepEqual(await inWorker("exit"), [["before"], 3]);
  assert.deepEqual(await inWorker("terminate"), [["terminate"], 1]);
  // And the process that has run them goes on.
  assert.equal(native.callbacks(), 0);
});

test("the process may end while the library has its functions", () => {
  for (const [what, code] of [["leave", 0], ["late", 0], ["exit", 3]] as const) {
    let status = 0;
    let text = "";
    try {
      execFileSync(process.execPath, [WORKER, what], { stdio: "pipe" });
    } catch (error) {
      status = (error as { status: number }).status;
      text = String((error as { stderr: Buffer }).stderr);
    }
    assert.equal(status, code, text);
    assert.equal(text, "");
  }
});
