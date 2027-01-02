// The rules of the pen in TypeScript, as section 11 of the architecture document has them,
// with the library in ../../tests/stand_in.c, which scripts/binding-tests.sh builds.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { describe, test } from "node:test";

import "../../../../bindings/typescript/tests/packages.ts";

import type { NativaneError } from "../../../../bindings/typescript/src/errors.ts";
import type { Ui } from "../../../../bindings/typescript/src/generated.ts";
import {
  line,
  refusal,
  run,
  type Steps,
  untilCollected,
} from "../../../../bindings/typescript/tests/support.ts";
import type { Brush, Color, Pen, Rect } from "../src/index.ts";

const { canvas } = await import("../src/index.ts");
const { default: koffi } = await import("koffi");

const library = koffi.load(process.env["NATIVANE_CANVAS_LIBRARY"]!);

function standIn(name: string, result: string, ...parameters: string[]) {
  return library.func(`nativane_canvas_test_${name}`, result, parameters);
}

const setView = standIn("view", "void", "double", "double", "double", "int32_t");
const nextFrame = standIn("frame", "void", "int32_t");
const choose: (name: string) => void = standIn("choose", "void", "str");
const readNumbers = standIn("numbers", "size_t", "void *");
const readText = standIn("text", "size_t", "void *");
const drawn: () => number = standIn("drawn", "int32_t");
const tried: () => number = standIn("tried", "int32_t");
const animated: () => number = standIn("animated", "int32_t");

/** What the library says about the next drawing. */
function view(width = 300, height = 150, time = 0, isAnimated = false): void {
  setView(width, height, time, Number(isAnimated));
}

/** The next picture comes: the library calls the pen at once. */
function frame(isOutdated: boolean): void {
  nextFrame(Number(isOutdated));
}

function numbers(): number[] {
  const first = new BigUint64Array(1);
  const count = Number(readNumbers(first));
  return count === 0 ? [] : Array.from(koffi.decode(first[0], "double", count));
}

function text(): string {
  const first = new BigUint64Array(1);
  const size = Number(readText(first));
  return size === 0 ? "" : Buffer.from(koffi.view(first[0]!, size)).toString("utf8");
}

/** How often it was drawn and tried since the last question. */
const was = (): [drawn: number, tried: number] => [drawn(), tried()];

const toldOf = (errors: readonly NativaneError[]): string[] =>
  errors.map((error) => `${error.method}: ${error.reason}`);

/** Runs an interface, and returns its errors, all of which name this file. */
async function runTold(steps: (ui: Ui) => Steps): Promise<NativaneError[]> {
  view();
  was();
  animated();
  const errors: NativaneError[] = [];
  await run(steps, (error) => errors.push(error));
  for (const error of errors) assert.equal(error.file, import.meta.filename, error.stack);
  return errors;
}

const NOWHERE: Rect = { x: 0, y: 0, width: 0, height: 0 };
const rect = (x: number, y: number, width: number, height: number): Rect =>
  ({ x, y, width, height });

/** What a type checker refuses, for those who run none. */
const any = (value: unknown): never => value as never;

/**
 * What an error says of a drawing that is wrong unless the state is 0. The one before stays.
 */
async function refuses(at: number, message: string, draw: (pen: Pen) => unknown): Promise<void> {
  const errors = await runTold(function* (ui) {
    const value = ui.state(0);
    // With what it returns, as the promise of an `async` one.
    const both = (pen: Pen, now: number): unknown => {
      pen.part(now === 0 ? "before" : "after", "", NOWHERE);
      return now === 0 ? undefined : draw(pen);
    };
    ui.window().child(canvas(ui, value, both));
    yield;
    was();
    value.set(1);
    yield;
    assert.deepEqual([was(), text()], [[0, 1], "before"], message);
    // It is not tried again without a reason, but with one.
    frame(false);
    assert.deepEqual(was(), [0, 0]);
    frame(true);
    assert.deepEqual(was(), [0, 1]);
    yield;
    value.set(0);
    yield;
    assert.deepEqual([was(), animated()], [[1, 0], 0]);
  });
  assert.deepEqual(toldOf(errors), [message, message]);
  assert.deepEqual(errors.map((error) => error.line), [at, at], message);
}

describe("the pen", () => {
  test("draws when something has changed and not else", async () => {
    const errors = await runTold(function* (ui) {
      const value = ui.state(1);
      const other = ui.state(1);
      const chosen = ui.state("a");
      const node = canvas(ui, value, (pen, now) => {
        const isChosen = pen.part("a", "", NOWHERE);
        pen.fill("text").circle(isChosen ? 1 : 0, pen.width, now);
      }).value(chosen).onChange((now) => chosen.set(now));
      ui.window().child(node);
      yield;
      assert.deepEqual(numbers().slice(-3), [1, 300, 1]);
      // The value, and then the chosen part, which is a signal too.
      assert.deepEqual(was(), [2, 0]);
      value.set(1);
      other.set(2);
      chosen.set("a");
      frame(false);
      yield;
      assert.deepEqual(was(), [0, 0]);
      value.set(5);
      value.set(2);
      yield;
      assert.deepEqual([was(), numbers().at(-1)], [[1, 0], 2]);
      // The size is another one, and it is drawn before the picture comes.
      view(200, 100);
      frame(true);
      assert.deepEqual([was(), numbers().at(-2)], [[1, 0], 200]);
      // The user chooses, which is seen before the application knows.
      choose("b");
      assert.deepEqual([numbers().at(-3), chosen.get()], [0, "a"]);
      yield;
      assert.deepEqual([was(), chosen.get()], [[1, 0], "b"]);
      chosen.set("a");
      yield;
      assert.deepEqual([was(), numbers().at(-3)], [[1, 0], 1]);
      node.destroy();
      value.set(3);
      yield;
      assert.deepEqual(was(), [0, 0]);
    });
    assert.deepEqual(toldOf(errors), []);
  });

  test("draws a list that is changed in place again", async () => {
    const errors = await runTold(function* (ui) {
      const points = ui.state([1]);
      ui.window().child(canvas(ui, points, (pen, all) => {
        pen.fill("text").circle(all.length, 0, 0);
      }));
      yield;
      was();
      points.update((now) => {
        now.push(2);
        return now;
      });
      yield;
      assert.deepEqual([was(), numbers().at(-3)], [[1, 0], 2]);
    });
    assert.deepEqual(toldOf(errors), []);
  });

  test("has every shape with its paint in a drawing", async () => {
    const errors = await runTold(function* (ui) {
      ui.window().child(canvas(ui, ui.state(0), (pen) => {
        pen.fill("accent").rect(rect(1, 2, 3, 4));
        const own = { light: 0x1c71d8, dark: 0xffffff };
        pen.stroke(own, 2, 0.5).roundRect(rect(1, 2, 3, 4), 5);
        pen.stroke("muted", -1).polyline([[1, 2], [3, 4]]);
        pen.fill("background").polygon([[1, 2]]);
        pen.fill("separator").text(1, 2, "\u00e4");
        pen.textSize(20);
        assert.deepEqual(pen.measure("two"), { width: 60, height: 20 });
        // The size of the pen within the call of a shape.
        pen.fill("text").text(pen.width - 10, pen.height, "b");
        pen.part("name", "words", rect(1, 2, 3, 4));
        // What comes of itself in a small window shows nothing.
        pen.fill("text", 7).roundRect(rect(0, 0, -8, -1), -1);
        pen.fill("text").circle(16777216, 0, -1);
        // Of any size, as it is no place.
        assert.equal(pen.glide("sold", 1e300, 0.2), 1e300);
      }));
      yield;
      const blue = 0x1c71d8ff;
      const white = 0xffffffff;
      assert.deepEqual(numbers(), [
        ...[1, -1, -1, 1, -1, 1, 2, 3, 4],
        ...[2, blue, white, 0.5, 2, 1, 2, 3, 4, 5],
        ...[4, -3, -3, 1, 0, 2, 1, 2, 3, 4],
        ...[5, -4, -4, 1, -1, 1, 1, 2],
        ...[6, -5, -5, 1, -1, 1, 2, 0, 2],
        ...[6, -2, -2, 1, -1, 290, 150, 20, 1],
        ...[7, 4, 5, 1, 2, 3, 4],
        ...[2, -2, -2, 7, -1, 0, 0, -8, -1, -1],
        ...[3, -2, -2, 1, -1, 16777216, 0, -1],
      ]);
      assert.equal(text(), "\u00e4bnamewords");
    });
    assert.deepEqual(toldOf(errors), []);
  });

  test("names the line of a wrong call, and the drawing before stays", async () => {
    const no = " is no number to draw with";
    const most = " is too large to draw with: a place or a size is at most 16777216";
    const noColor = 'a colour is a role such as "accent", or { light: 0xRRGGBB, dark: 0xRRGGBB }';
    // Each draws on the line after that of `line(1)`, which the error names.
    const cases: [at: number, message: string, draw: (pen: Pen) => unknown][] = [
      [line(1), `circle: nan${no}`,
        (p) => p.fill("text").circle(1, NaN, 1)],
      [line(1), `glide: inf${no}`,
        (p) => p.glide("high", Infinity, 1)],
      [line(1), 'glide: the name "high" has two values in this drawing',
        (p) => [p.glide("high", 1, 0.2), p.glide("high", 2, 0.2)]],
      [line(1), "text: 0xff0000ff is no colour of the form 0xRRGGBB",
        (p) => p.stroke({ light: 0xff, dark: 0xff0000ff }, 1).text(0, 0, "")],
      [line(1), "rect: -0x1 is no colour of the form 0xRRGGBB",
        (p) => p.fill({ light: -1, dark: 0 }).rect(NOWHERE)],
      [line(1), "textSize: a font cannot have the size -1",
        (p) => p.textSize(-1)],
      [line(1), "textSize: a font cannot have the size 8193: it is at most 8192",
        (p) => p.textSize(8193)],
      [line(1), `part: -16777218${most}`,
        (p) => p.part("a", "", rect(-16777218, 0, 1, 1))],
      [line(1), `polyline: 100000000${most}`,
        (p) => p.stroke("text", 1e8).polyline([])],
      [line(1), `rect: inf${no}`,
        (p) => p.fill("text", Infinity).rect(NOWHERE)],
      [line(1), `roundRect: -inf${no}`,
        (p) => p.fill("text").roundRect(NOWHERE, -Infinity)],
      [line(1), `polygon: nan${no}`,
        (p) => p.fill("text").polygon([[0, 0], [NaN, 0]])],
      [line(1), `circle: nan${no}`,
        (p) => p.stroke("text", NaN).circle(0, 0, 1)],
      [line(1), 'measure: the text is not UTF-8: "\\udcff"',
        (p) => p.measure("\udcff")],
      // Of another type, which a type checker refuses.
      [line(1), `rect: ${noColor}`,
        (p) => p.fill(any("red")).rect(NOWHERE)],
      [line(1), `rect: ${noColor}`,
        (p) => p.fill(any(null)).rect(NOWHERE)],
      [line(1), `rect: ${noColor}`,
        (p) => p.fill(any({ light: "0", dark: 0 })).rect(NOWHERE)],
      [line(1), `circle: a string${no}`,
        (p) => p.fill("text").circle(any("5"), 0, 1)],
      [line(1), `circle: undefined${no}`,
        (p) => p.fill("text").circle(0, any(undefined), 1)],
      [line(1), `circle: null${no}`,
        (p) => p.fill("text").circle(0, 0, any(null))],
      [line(1), `rect: a string${no}`,
        (p) => p.fill("text").rect(any({ x: "5", y: 0, width: 1, height: 1 }))],
      [line(1), `roundRect: undefined${no}`,
        (p) => p.fill("text").roundRect(any(undefined), 1)],
      [line(1), `rect: a string${no}`,
        (p) => p.fill("text", any("1")).rect(NOWHERE)],
      [line(1), `rect: a string${no}`,
        (p) => p.stroke("text", any("1")).rect(NOWHERE)],
      [line(1), `polyline: a string${no}`,
        (p) => p.fill("text").polyline([[0, any("5")]])],
      [line(1), "polyline: undefined is no point to draw with",
        (p) => p.fill("text").polyline([any(undefined)])],
      [line(1), "polygon: undefined is no list of points",
        (p) => p.fill("text").polygon(any(undefined))],
      [line(1), "text: 5 is no text to draw with",
        (p) => p.fill("text").text(0, 0, any(5))],
      [line(1), "textSize: a string is no number to draw with",
        (p) => p.textSize(any("12"))],
      [line(1), "measure: undefined is no text to draw with",
        (p) => p.measure(any(undefined))],
      [line(1), `part: undefined${no}`,
        (p) => p.part("a", "", any(undefined))],
      [line(1), "part: 1 is no text to draw with",
        (p) => p.part(any(1), "", NOWHERE)],
      [line(1), "part: 1 is no text to draw with",
        (p) => p.part("a", any(1), NOWHERE)],
      [line(1), `glide: a string${no}`,
        (p) => p.glide("a", any("5"), 1)],
      [line(1), `glide: undefined${no}`,
        (p) => p.glide("a", 5, any(undefined))],
    ];
    for (const [at, message, draw] of cases) await refuses(at, `Pen.${message}`, draw);
  });

  test("has no second error for what is thrown or promised after a wrong call", async () => {
    const message = "Pen.circle: nan is no number to draw with";
    await refuses(line(1), message, (pen) => {
      pen.fill("text").circle(1, NaN, 1);
      throw new Error("it follows from that");
    });
    await refuses(line(1), message, async (pen) => {
      pen.fill("text").circle(1, NaN, 1);
      throw new Error("and so does this");
    });
  });

  test("refuses a drawing that returns a promise", async () => {
    let at = 0;
    const errors = await runTold(function* (ui) {
      const value = ui.state(0);
      at = line(1);
      ui.window().child(canvas(ui, value, async (pen, now) => {
        pen.part(String(now), "", NOWHERE);
        await null;
        // It is too late for the pen.
        pen.fill("text").circle(NaN, 0, 0);
      }));
      yield;
      assert.deepEqual(was(), [0, 1]);
      // What the library computes tells its errors in the next turn.
      yield;
    });
    assert.deepEqual(errors.map((error) => error.method), ["Canvas.draw"]);
    assert.match(errors[0]!.reason, /returned a promise/);
    assert.equal(errors[0]!.line, at);
  });

  test("does nothing, as its brushes, when it is kept", async () => {
    const kept: [Pen, Brush][] = [];
    const errors = await runTold(function* (ui) {
      const node = canvas(ui, ui.state(0), (pen) => {
        pen.fill("text").circle(1, 1, 1);
        kept.push([pen, pen.fill("accent")]);
      });
      ui.window().child(node);
      yield;
      const shown = numbers();
      const use = (): void => {
        const [pen, brush] = kept[0]!;
        brush.rect(rect(0, 0, 1, 1));
        brush.circle(NaN, 0, 0);
        pen.fill("text").text(0, 0, "a");
        pen.textSize(-1);
        assert.deepEqual(pen.measure("a"), { width: 0, height: 0 });
        assert.equal(pen.part("a", "", NOWHERE), false);
        assert.equal(pen.glide("a", 2, 1), 2);
      };
      use();
      was();
      frame(true);
      assert.deepEqual([was(), numbers()], [[1, 0], shown]);
      node.destroy();
      use();
      yield;
    });
    assert.deepEqual(toldOf(errors), []);
  });

  test("hears nothing of a brush of an earlier drawing", async () => {
    const kept: Brush[] = [];
    const errors = await runTold(function* (ui) {
      const value = ui.state(0);
      ui.window().child(canvas(ui, value, (pen, now) => {
        if (now) {
          const brush = kept[0]!;
          brush.rect(rect(NaN, 0, 1, 1));
          brush.roundRect(rect(0, 0, 1, 1), NaN);
          brush.circle(NaN, 0, 0);
          brush.polyline([[NaN, 0]]);
          brush.polygon([[NaN, 0]]);
          brush.text(0, 0, "\udcff");
        }
        kept.push(pen.fill("accent"));
        pen.fill("text").circle(now, 0, 0);
      }));
      yield;
      was();
      value.set(1);
      yield;
      assert.deepEqual([was(), numbers().at(-3)], [[1, 0], 1]);
    });
    assert.deepEqual(toldOf(errors), []);
  });

  test("has a value glide as in every language", async () => {
    const steps = readFileSync(new URL("../../tests/glide.txt", import.meta.url), "utf8")
      .split(/\r?\n/)
      .filter((one) => one !== "" && !one.startsWith("#"))
      .map((one) => one.trim().split(/\s+/).map(Number));
    assert.ok(steps.length > 20);
    const shown: number[] = [];
    const errors = await runTold(function* (ui) {
      view(undefined, undefined, steps[0]![0], true);
      ui.window().child(canvas(ui, ui.state(0), (pen) => {
        const [, value, seconds] = steps[shown.length]!;
        pen.part("a", "", NOWHERE);
        pen.fill("text").circle(0, 0, 0);
        shown.push(pen.glide("a", value!, seconds!));
      }));
      yield;
      assert.deepEqual([was(), animated()], [[1, 0], 0]);
      for (let at = 1; at < steps.length; at += 1) {
        const now = steps[at]!;
        view(undefined, undefined, now[0], now[3] !== 0);
        // The pen draws by itself while something is on its way.
        frame(steps[at - 1]![5] === 0);
        assert.deepEqual(was(), [1, 0]);
        assert.equal(animated(), now[5]);
      }
    });
    assert.deepEqual(toldOf(errors), []);
    assert.deepEqual(shown, steps.map((one) => one[4]));
  });

  test("has the computed size before the platform has laid it out", async () => {
    const errors = await runTold(function* (ui) {
      view(0, 0);
      const node = canvas(ui, ui.state(0), (pen) => {
        pen.fill("text").circle(pen.width, pen.height, 0);
      });
      ui.window().child(ui.column().child(node));
      yield;
      // Without a size there is nothing to draw on.
      assert.deepEqual(was(), [0, 0]);
      node.width(80).height(20);
      yield;
      frame(true);
      assert.deepEqual([was(), numbers().slice(5, 7)], [[1, 0], [80, 20]]);
    });
    assert.deepEqual(toldOf(errors), []);
  });

  test("lets a drawing only draw", async () => {
    let at = 0;
    let second = 0;
    const errors = await runTold(function* (ui) {
      const value = ui.state(0);
      const other = ui.state(1);
      at = line(1);
      ui.window().child(canvas(ui, value, (_pen, now) => {
        if (now === 0) return;
        value.get();
        other.get();
        other.set(5);
      }));
      yield;
      value.set(1);
      yield;
      second = other.get();
      value.set(2);
      yield;
      // What the library computes tells its errors in the next turn.
      yield;
    });
    assert.equal(second, 1);
    const read = "Canvas.draw: this state is read but is no input: name it with `combine`";
    const changed = "State.set: nothing can be changed while a signal, a text of a row or " +
      "an order is computed";
    assert.deepEqual(toldOf(errors), [read, changed, changed]);
    assert.equal(errors[0]!.line, at);
  });

  test("has a drawing that destroys its canvas be an error", async () => {
    let at = 0;
    const errors = await runTold(function* (ui) {
      const value = ui.state(0);
      const around = ui.column();
      at = line(1);
      around.child(canvas(ui, value, (pen, now) => {
        if (now === 0) return;
        around.destroy();
        // What the pen does after it is no other error.
        assert.equal(pen.part("a", "", NOWHERE), false);
        assert.equal(pen.measure("a").width, 0);
        pen.fill("text").circle(0, 0, 1);
      }));
      ui.window().child(ui.column().child(around));
      yield;
      value.set(1);
      yield;
      value.set(2);
      yield;
    });
    assert.deepEqual(toldOf(errors), ["Canvas.draw: the drawing has destroyed its canvas"]);
    assert.equal(errors[0]!.line, at);
  });

  // The same table as in the tests of the other languages.
  test("tells the first error of a drawing only", async () => {
    const wrong = "Pen.textSize: a font cannot have the size -1";
    const end = "Canvas.draw: the drawing has destroyed its canvas";
    const raised = "Canvas.draw: the function has thrown Error: no";
    const cases: [steps: string, expected: string][] = [
      ["wrong", wrong],
      ["wrong other", wrong],
      ["wrong end", wrong],
      ["end wrong", wrong],
      ["wrong raise", wrong],
      ["wrong end raise", wrong],
      ["end wrong raise", wrong],
      ["end", end],
      ["end raise", raised],
      ["raise", raised],
    ];
    for (const [steps, expected] of cases) {
      let made = 0;
      let at = 0;
      let last = 0;
      const errors = await runTold(function* (ui) {
        const value = ui.state(0);
        const around = ui.column();
        const draw = (pen: Pen, now: number): void => {
          if (now !== 1) return;
          for (const step of steps.split(" ")) {
            if (step === "wrong") {
              at = line(1);
              pen.textSize(-1);
            } else if (step === "other") {
              pen.fill("text").circle(0, 0, NaN);
            } else if (step === "end") {
              around.destroy();
            } else {
              throw new Error("no");
            }
          }
        };
        made = line(1);
        around.child(canvas(ui, value, draw));
        // One that draws well whatever became of the other one.
        const good = canvas(ui, value, (pen, now) => pen.fill("text").circle(now, 0, 1));
        ui.window().child(ui.column().child(around).child(good));
        yield;
        was();
        value.set(1);
        yield;
        // What the library computes tells its errors in the next turn.
        yield;
        was();
        value.set(2);
        yield;
        last = drawn();
      });
      assert.deepEqual(toldOf(errors), [expected], steps);
      assert.equal(errors[0]!.line, expected.startsWith("Pen") ? at : made, steps);
      // The second canvas, and the first one if it is still there.
      assert.equal(last, steps.includes("end") ? 1 : 2, steps);
    }
  });

  test("has one error for what is thrown after the canvas is destroyed", async () => {
    const errors = await runTold(function* (ui) {
      const value = ui.state(0);
      const around = ui.column();
      around.child(canvas(ui, value, (_pen, now) => {
        if (!now) return;
        around.destroy();
        throw new Error("no");
      }));
      ui.window().child(ui.column().child(around));
      yield;
      value.set(1);
      yield;
      // What the library computes tells its errors in the next turn.
      yield;
    });
    assert.deepEqual(toldOf(errors), ["Canvas.draw: the function has thrown Error: no"]);
  });

  test("lets a canvas be destroyed within the call of the library", async () => {
    const errors = await runTold(function* (ui) {
      const around = ui.column();
      let isLast = false;
      around.child(canvas(ui, ui.state(0), (pen) => {
        if (!isLast) return;
        around.destroy();
        pen.fill("text").circle(0, 0, 1);
      }));
      ui.window().child(ui.column().child(around));
      yield;
      was();
      isLast = true;
      // The library goes on with the instance when this returns.
      frame(true);
      assert.deepEqual(was(), [0, 0]);
      yield;
    });
    assert.deepEqual(toldOf(errors), ["Canvas.draw: the drawing has destroyed its canvas"]);
  });

  test("has what is thrown be an error of the drawing", async () => {
    let at = 0;
    const errors = await runTold(function* (ui) {
      const value = ui.state(0);
      const draw = function draw(pen: Pen, now: number): void {
        pen.part("a", "", NOWHERE);
        pen.glide("a", now, 1);
        if (now === 1) throw new Error("no");
      };
      view(undefined, undefined, 0, true);
      at = line(1);
      ui.window().child(canvas(ui, value, draw));
      yield;
      was();
      value.set(1);
      yield;
      assert.deepEqual(was(), [0, 1]);
      frame(false);
      assert.deepEqual(was(), [0, 0]);
      value.set(2);
      yield;
      assert.deepEqual(was(), [1, 0]);
    });
    assert.deepEqual(toldOf(errors), ["Canvas.draw: the function has thrown Error: no"]);
    assert.equal(errors[0]!.line, at);
    assert.match((errors[0]!.cause as Error).stack!, /at draw /);
  });

  test("takes a signal and a function, and says so", () => {
    assert.deepEqual(
      refusal((ui) => {
        ui.window().child(
          ui.column()
            .child(canvas(ui, any(3), () => {}))
            .child(canvas(ui, ui.state(0), any(4))),
        );
      }),
      ["Canvas.draw: takes a signal, not 3", "Canvas.draw: takes a function, not 4"],
    );
  });

  test("keeps neither the canvas nor the state after its end", async () => {
    const errors = await runTold(function* (ui) {
      const kept: WeakRef<object>[] = [];
      // In a function of its own, so that no variable of the test holds them.
      const make = () => {
        const value = ui.state(0);
        const thing = { size: 1 };
        const draw = (pen: Pen): void => pen.textSize(thing.size);
        const node = canvas(ui, value, draw);
        kept.push(new WeakRef(thing), new WeakRef(draw), new WeakRef(value), new WeakRef(node));
        return node;
      };
      let node: ReturnType<typeof make> | undefined = make();
      ui.window().child(node);
      yield;
      node.destroy();
      node = undefined;
      yield* untilCollected(() => kept.every((one) => one.deref() === undefined));
    });
    assert.deepEqual(toldOf(errors), []);
  });
});
