// What a function that computes a signal may read: the inputs of the signal (ADR 0036). And
// `selected`, which makes an input of what is chosen.

import assert from "node:assert/strict";
import { test } from "node:test";

import type { NativaneError } from "../src/errors.ts";
import type { Ui } from "../src/generated.ts";
import type { Records } from "../src/records.ts";
import type { Signal } from "../src/signal.ts";
import { described, line, perform, run, until, wrongCalls } from "./support.ts";

const STATE = "this state is read but is no input: name it with `combine`";
const SIGNAL = "this signal is read but is no input: name it with `combine`";
const RECORDS = "these records are read but are no input: name what `selected` or `map` makes " +
  "of them with `combine`";

const namesOf = (ui: Ui): Records<string> => ui.records(["Ada", "Bob"], (name) => name);

const told = (errors: NativaneError[], first: number): [number, string, string][] =>
  errors.map(({ line, method, reason }) => [line! - first, method, reason]);

test("what is no input is told with the line of the signal", () => {
  let first = 0;
  const errors = wrongCalls((ui) => {
    const amount = ui.state(100), tip = ui.state(10);
    first = line(1);
    const share = amount.map((n) => n + tip.get());
    // The value is the one computed.
    assert.equal(share.get(), 110);
    const twice = tip.map((n) => 2 * n);
    const both = amount.combine(tip, (a, b) => a + b + twice.get());
    assert.equal(both.get(), 130);
    const some = namesOf(ui).map((names) => names.length > tip.get());
    assert.equal(some.get(), false);
  });
  assert.deepEqual(told(errors, first), [
    [0, "Signal.map", STATE],
    [4, "Signal.combine", SIGNAL],
    [6, "Records.map", STATE],
  ]);
});

test("records that are read are told of too", () => {
  let first = 0;
  const errors = wrongCalls((ui) => {
    const names = namesOf(ui), chosen = ui.state("Ada");
    first = line(1);
    assert.equal(chosen.map((key) => names.get(key)).get(), "Ada");
    assert.equal(chosen.map(() => names.all().length).get(), 2);
    // Its own.
    names.map((all) => all.length === names.all().length);
  });
  assert.deepEqual(told(errors, first), [[0, "Signal.map", RECORDS], [1, "Signal.map", RECORDS]]);
});

test("a line is told of once", () => {
  let first = 0;
  const errors = wrongCalls((ui) => {
    const amount = ui.state(100), tip = ui.state(10);
    first = line(2);
    for (let i = 0; i < 3; i++) {
      amount.map((n) => n + tip.get() + tip.get());
    }
    amount.map((n) => n - tip.get());
  });
  assert.deepEqual(told(errors, first), [[0, "Signal.map", STATE], [2, "Signal.map", STATE]]);
});

test("inputs and nested functions are read", () => {
  let first = 0;
  const errors = wrongCalls((ui) => {
    const a = ui.state(1), b = ui.state(2);
    const twice = b.map((n) => n + b.get());
    const both = a.combine(twice, () => a.get() + twice.get());
    assert.equal(both.get(), 5);
    b.set(3);
    assert.equal(both.get(), 7);
    // A signal that is made within a function has inputs of its own.
    const nested = a.map(() => b.map((n) => n + b.get()).handle_ !== 0n);
    assert.equal(nested.get(), true);
    first = line(1);
    const hidden = a.map((n) => n + b.map((n) => -n).get());
    assert.equal(hidden.get(), -2);
  });
  assert.deepEqual(told(errors, first), [[0, "Signal.map", SIGNAL]]);
});

test("a wrong change and an exception are one error", () => {
  let first = 0;
  const errors = wrongCalls((ui) => {
    const a = ui.state(1), b = ui.state(2);
    first = line(1);
    a.map(() => b.update((n) => n + 1));
    assert.throws(() => a.map(() => { throw new RangeError(); }), RangeError);
    assert.equal(b.get(), 2);
  });
  const why = "nothing can be changed while a signal, a text of a row or an order is computed";
  assert.deepEqual(told(errors, first), [[0, "State.update", why]]);
});

test("it is told once, and not at each change or for each row", async () => {
  const errors: NativaneError[] = [];
  await run(function* (ui) {
    const amount = ui.state(100), tip = ui.state(10), unit = ui.state("kB");
    const share = amount.map((n) => n > 100 ? n + tip.get() : n);
    const label = ui.label().text(share.map(String));
    const names = namesOf(ui);
    const row = (name: Signal<string>) => ui.label().text(name.map((name) => name + unit.get()));
    const list = ui.list().height(200);
    ui.window().child(ui.column().children(label, list));
    yield;
    for (let i = 0; i < 3; i++) {
      amount.update((n) => n + 1);
      yield;
    }
    assert.match(described(label), /113/);
    assert.equal(errors.length, 1);
    list.records(names, row);
    yield* until(() => errors.length === 2);
    names.put("Cleo");
    yield;
    yield;
  }, (error) => errors.push(error));
  assert.deepEqual(errors.map((error) => error.reason), [STATE, STATE]);
});

test("what computes no signal reads what it likes", async () => {
  const seen = new Set<string>();
  await run(function* (ui) {
    const names = namesOf(ui), unit = ui.state("kB");
    const size = unit.map((unit) => unit.length);
    const see = (what: string): void => {
      assert.equal(unit.get().length, size.get());
      assert.deepEqual([names.all().length, names.get("Ada")], [2, "Ada"]);
      seen.add(what);
    };
    see("build");
    const list = ui.list().records(names, (name) => {
      see("row");
      return ui.label().text(name.get());
    });
    const table = ui.table().child(ui.tableColumn()).records(names, (name) => {
      see("cells");
      return [name];
    });
    const host = ui.nativeHost().follow(size, () => see("follow")).parts(() => {
      see("parts");
      return [];
    });
    const button = ui.button().onClick(() => {
      see("handler");
      ui.post(() => see("posted"));
      names.sort((a, b) => {
        see("order");
        return a < b ? 1 : -1;
      });
      unit.update((unit) => {
        see("update");
        return unit;
      });
      // A function that computes, called from here.
      assert.equal(unit.map((unit) => unit.length).get(), 2);
    });
    ui.window().child(ui.column().children(list, table, host, button));
    yield;
    perform(button, "click");
    yield* until(() => seen.has("posted") && seen.has("row") && seen.has("cells"));
  });
  assert.deepEqual(
    [...seen].sort(),
    ["build", "cells", "follow", "handler", "order", "posted", "row", "update"],
  );
});

test("the selected records are a signal that follows both", async () => {
  await run(function* (ui) {
    ui.window();
    interface File {
      name: string;
      size: number;
    }
    const all: File[] = ["a4", "b3", "c2", "d1"].map(([name, size]) => ({
      name: name!,
      size: Number(size),
    }));
    const files = ui.records(all, (file) => file.name);
    const chosen = ui.state(["c", "a", "x", "c"]);
    let runs = 0;
    const shown = files.selected(chosen).map((found) => {
      runs += 1;
      return found.map((file) => `${file.name}${file.size}`).join(" ");
    });
    // In the order of the records, each once, and none for a key that there is not.
    assert.equal(shown.get(), "a4 c2");
    files.update("c", (file) => ({ ...file, size: 9 }));
    assert.equal(shown.get(), "a4 c9");
    // The same object, changed in place.
    all[0]!.size = 5;
    files.put(all[0]!);
    assert.equal(shown.get(), "a5 c9");
    files.sort((a, b) => a.name < b.name ? 1 : -1);
    assert.equal(shown.get(), "c9 a5");
    files.remove("a");
    assert.equal(shown.get(), "c9");
    files.put({ name: "x", size: 1 });
    assert.equal(shown.get(), "c9 x1");
    chosen.set(["b"]);
    assert.equal(shown.get(), "b3");
    assert.equal(files.selected(chosen).get()[0], all[1]);
    chosen.set([]);
    assert.equal(shown.get(), "");
    // Without a selection no change of a record is a change.
    const before = runs;
    files.update("b", (file) => ({ ...file, size: 7 }));
    assert.equal(shown.get(), "");
    assert.equal(runs, before);
  });
});

test("something else than keys is an error", () => {
  let first = 0;
  const errors = wrongCalls((ui) => {
    const names = namesOf(ui) as any;
    first = line(1);
    assert.deepEqual(names.selected(ui.state("Ada")).get(), []);
    names.selected(["Ada"]);
  });
  assert.deepEqual(told(errors, first), [
    [0, "Records.selected", 'takes keys in an array of strings, not "Ada"'],
    [1, "Records.selected", "takes a signal of keys, not [ 'Ada' ]"],
  ]);
});
