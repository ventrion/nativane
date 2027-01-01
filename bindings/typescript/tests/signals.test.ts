// Values, signals and what a property takes.

import assert from "node:assert/strict";
import { test } from "node:test";

import { Application } from "../src/application.ts";
import type { Align, Ui } from "../src/generated.ts";
import type { Signal } from "../src/signal.ts";
import type { Insets } from "../src/values.ts";
import { described, refusal, run, runToEnd } from "./support.ts";

test("a property follows a signal until it is set", async () => {
  await run(function* (ui) {
    const count = ui.state(1);
    const label = ui.label().text(count.map(String));
    ui.window().child(label);
    assert.equal(described(label), 'Label text=String("1")');
    yield;
    count.set(2);
    assert.equal(count.get(), 2);
    yield;
    assert.equal(described(label), 'Label text=String("2")');
    label.text("fixed");
    count.set(3);
    yield;
    assert.equal(described(label), 'Label text=String("fixed")');
  });
});

test("every type of property takes values and signals", async () => {
  await run(function* (ui) {
    const one = ui.state(1);
    const column = ui.column();
    const select = ui.select();
    const image = ui.image();
    ui.window().child(column.children(select, image));
    const all = (is: <T>(value: T) => T | Signal<T>): string => {
      column.gap(is(1.5)).width(is(10)).height(is<"auto">("auto")).visible(is<boolean>(false));
      column.padding(is<Insets>([1, 2.5, 3, 4])).justify(is<"space-between">("space-between"));
      select.options(is(["a", "b"])).value(is("b"));
      image.data(is(new Uint8Array([1, 2])));
      return described(column);
    };
    const byValue = all((value) => value);
    assert.match(byValue, /SpaceBetween/);
    column.gap(0).width("auto").visible(true).padding(0).justify("start");
    select.options([]).value("");
    image.data(new Uint8Array());
    yield;
    assert.notEqual(described(column), byValue);
    all((value) => one.map(() => value));
    yield;
    assert.equal(described(column), byValue);
  });
});

test("values of another type are refused, by the property and by a signal", () => {
  const refused = refusal((ui) => {
    const any = ui as any;
    const label = any.label();
    label.text(5);
    label.text(ui.state(5));
    label.visible(1);
    label.grow(true);
    label.width(null);
    label.width("wide");
    any.column().padding([1, 2]);
    any.column().padding("3");
    any.column().align("left");
    any.column().align("toString");
    any.column().align(101);
    any.column().align(ui.state("left"));
    any.image().data([1, 2]);
    any.select().options("A4");
    any.select().options(["A4", 5]);
  });
  const align = 'Column.align: property "align" takes "start", "center", "end" or "stretch", not';
  const padding = 'Column.padding: property "padding" takes a number for all sides, or an array ' +
    "of four numbers, not";
  assert.deepEqual(refused, [
    'Label.text: property "text" takes a string, not 5',
    'Label.text: property "text" takes a string, not 5',
    'Label.visible: property "visible" takes a boolean, not 1',
    'Label.grow: property "grow" takes a number, not true',
    'Label.width: property "width" takes a number or "auto", not null',
    'Label.width: property "width" takes a number or "auto", not "wide"',
    `${padding} [ 1, 2 ]`,
    `${padding} "3"`,
    `${align} "left"`,
    `${align} "toString"`,
    `${align} 101`,
    `${align} "left"`,
    'Image.data: property "data" takes a Uint8Array, not [ 1, 2 ]',
    'Select.options: property "options" takes an array of strings, not "A4"',
    `Select.options: property "options" takes an array of strings, not [ 'A4', 5 ]`,
  ]);
});

test("numbers out of range are refused", () => {
  const refused = refusal((ui) => {
    ui.row().gap(-1).gap(NaN).width(-2).width(-1e300).padding([0, 0, 0, Infinity]);
  });
  const methods = refused.map((error) => error.split(":")[0]);
  assert.deepEqual(methods, ["Row.gap", "Row.gap", "Row.width", "Row.padding"]);
  assert.equal(refused[0], 'Row.gap: property "gap" takes numbers >= 0, not -1');
});

test("a text may have any character but half a pair", async () => {
  await run(function* (ui) {
    const typed = ui.state("a\0b é🙂");
    const label = ui.label().text("a\0b é🙂");
    const bound = ui.label().text(typed);
    ui.window().child(ui.row().children(label, bound));
    yield;
    assert.equal(described(label), described(bound));
    assert.match(described(label).replace("\\u{0}", "\\0"), /a\\0b é🙂/);
  });
  const half = "a string without halves of surrogate pairs";
  assert.deepEqual(
    refusal((ui) => {
      ui.label().text("bad \ud800").text(ui.state("\udc00"));
      ui.select().options(["good", "bad \ud800"]);
    }),
    [
      `Label.text: property "text" takes ${half}, not "bad \\ud800"`,
      `Label.text: property "text" takes ${half}, not "\\udc00"`,
      `Select.options: property "options" takes an array of strings without halves of surrogate ` +
      `pairs, not [ 'good', 'bad \\ud800' ]`,
    ],
  );
});

test("an array of texts is copied, and a change in place is told with set", async () => {
  await run(function* (ui) {
    const texts = ["A4"];
    const select = ui.select();
    ui.window().child(select);
    const changing = ui.state(texts);
    select.options(changing);
    yield;
    texts.push("Letter");
    assert.doesNotMatch(described(select), /Letter/);
    changing.set(texts);
    yield;
    assert.match(described(select), /Letter/);
  });
});

test("what counts as a change", async () => {
  await run(function* (ui) {
    ui.window();
    let computed = 0;
    const state = ui.state<unknown>(1);
    const derived = state.map((value) => {
      computed += 1;
      return value;
    });
    const changes = (value: unknown): boolean => {
      const before = computed;
      state.set(value);
      derived.get();
      return computed > before;
    };
    assert.equal(changes(1), false);
    assert.equal(changes("1"), true);
    assert.equal(changes(NaN), true);
    assert.equal(changes(NaN), false);
    assert.equal(changes(null), true);
    assert.equal(changes(null), false);
    const notes = ["a"];
    assert.equal(changes(notes), true);
    // Nobody knows whether it was changed in place.
    assert.equal(changes(notes), true);
    // A signal that stays the same is no change for those after it.
    const length = state.map((value) => (value as string[]).length);
    let runs = 0;
    const text = length.map((n) => `${runs += 1} ${n}`);
    state.set(["b"]);
    assert.equal(text.get(), "1 1");
    state.set(["b", "c"]);
    assert.equal(text.get(), "2 2");
  });
});

test("signals of signals are current at once", async () => {
  await run(function* (ui) {
    ui.window();
    const a = ui.state(1);
    const b = ui.state(10);
    const doubled = a.combine(b, (a, b) => a + b).map((n) => n * 2);
    assert.equal(doubled.get(), 22);
    a.set(2);
    b.update((n) => n + 10);
    assert.equal(doubled.get(), 44);
  });
});

test("signals say what they are in a text", async () => {
  await run(function* (ui) {
    ui.window();
    const name = ui.state("a");
    assert.equal(`${name}`, '<State "a">');
    assert.equal(String(name.map((name) => name.length)), "<Signal 1>");
  });
});

test("after the end signals keep their value, and calls do nothing and say nothing", async () => {
  let kept!: { ui: Ui; use: () => void };
  await run(function* (ui) {
    const count = ui.state(1);
    const next = count.map((n) => n + 1);
    const names = ui.records(["a"], (name) => name);
    const column = ui.column();
    const window = ui.window().child(column);
    const list = ui.list();
    const table = ui.table();
    const host = ui.nativeHost();
    const button = ui.button();
    const menu = ui.menu();
    const use = (): void => {
      assert.deepEqual([count.get(), next.get(), names.get("a"), names.all()], [1, 2, "a", ["a"]]);
      count.set(5);
      count.update((n) => n + 1);
      assert.equal(count.get(), 1);
      assert.equal(count.map((n) => -n).get(), -1);
      assert.equal(count.combine(next, (a, b) => a + b).get(), 3);
      names.put("b");
      names.insert(0, "b");
      names.set([]);
      names.sort(() => 0);
      names.keepSorted(ui.tableColumn(), () => 0);
      assert.equal(names.remove("a"), false);
      assert.equal(names.update("a", (name) => name), false);
      assert.deepEqual(names.selected(ui.state(["a"])).get(), ["a"]);
      column.gap(-1).gap(count).child(ui.label()).children(ui.label()).insert(-1, button).clear();
      button.onClick(() => {}).text(5 as unknown as string).contextMenu(menu).focus().destroy();
      list.records(names, () => button).scrollTo("a");
      table.records(names, (name) => [name]).scrollTo("a");
      host.follow(count, () => {}).parts(() => []);
      window.onClosed(() => {}).close();
      assert.equal(ui.post(() => assert.fail()), false);
      ui.copyText("a");
      ui.pasteText(() => assert.fail());
      ui.quit();
    };
    kept = { ui, use };
  });
  // Without an error, as `run` fails for one, and nothing is thrown.
  kept.use();
});

test("signals of another application are refused", async () => {
  const app = new Application("dev.nativane.Other");
  app.build((other) => {
    other.window();
    const foreign = other.state(7);
    const text = foreign.map(String);
    const different = "the signals or nodes belong to different applications";
    assert.deepEqual(
      refusal((ui) => {
        const both = ui.state(1).combine(foreign, (a, b) => a + b);
        // It has the value computed once.
        assert.equal(both.get(), 8);
        foreign.set(8);
        assert.equal(both.get(), 8);
        ui.label().text(text).text(both.map(String));
      }),
      [`Signal.combine: ${different}`, `Label.text: ${different}`],
    );
    other.quit();
  });
  await runToEnd(app);
});

test("two applications on one thread run next to each other", async () => {
  const seen: string[] = [];
  const both = ["one", "two"].map((name) => {
    const errors: string[] = [];
    const app = new Application(`dev.nativane.${name}`, (error) => errors.push(error.method));
    app.build((ui) => {
      const count = ui.state(0);
      const align = ui.state<Align>("start");
      ui.window().child(ui.column().align(align).child(ui.label().text(count.map((n) => {
        seen.push(`${name} ${n}`);
        return String(n);
      }))));
      ui.post(async () => {
        count.set(1);
        await undefined;
        ui.row().gap(name === "one" ? -1 : 1);
        align.set("end");
        ui.post(() => ui.quit());
      });
    });
    return { app, errors };
  });
  await Promise.all(both.map(({ app }) => runToEnd(app)));
  assert.deepEqual(seen.sort(), ["one 0", "one 1", "two 0", "two 1"]);
  assert.deepEqual(both.map(({ errors }) => errors), [["Row.gap"], []]);
});
