// What the tests share: they act as the user, with the functions that the feature
// `test-support` of the library adds (crates/nativane-ffi/tests/c/support.h).

import assert from "node:assert/strict";
import { setImmediate } from "node:timers/promises";
import { setFlagsFromString } from "node:v8";
import { runInNewContext } from "node:vm";

import { Application } from "../src/application.ts";
import { InterfaceError, NativaneError } from "../src/errors.ts";
import type { Ui } from "../src/generated.ts";
import { native, type ForTests } from "../src/native.ts";
import type { Node } from "../src/node.ts";

export const ID = "dev.nativane.Test";

export const acts = native as typeof native & ForTests;

/** The steps of a test. Each goes on after a `yield` in a turn of its own. */
export type Steps = Generator<void, void, void>;

/**
 * Runs an application that ends by itself. `steps` builds the interface until its first `yield`.
 * What it throws comes out of here, and so do errors for which there is no `onError`.
 */
export async function run(
  steps: (ui: Ui, app: Application) => Steps,
  onError?: (error: NativaneError) => unknown,
): Promise<void> {
  const before = native.callbacks();
  const errors: NativaneError[] = [];
  const app = new Application(ID, onError ?? ((error) => errors.push(error)));
  let failure: { thrown: unknown } | undefined;
  app.build((ui) => {
    const left = steps(ui, app);
    left.next();
    const next = (): void => {
      try {
        if (left.next().done === true) ui.quit();
        else ui.post(next);
      } catch (thrown) {
        failure = { thrown };
        ui.quit();
      }
    };
    // In the first turn there are no controls yet.
    ui.post(() => ui.post(next));
  });
  await runToEnd(app);
  if (failure !== undefined) throw failure.thrown;
  assert.deepEqual(errors, []);
  // The library has released everything.
  assert.equal(native.callbacks(), before);
}

/** Does the steps of an application. Promises go on between them. */
export async function runToEnd(app: Application, expected = 0): Promise<void> {
  const end = performance.now() + 20_000;
  let status;
  while ((status = acts.testStep(app.handle)) === 1) {
    assert.ok(performance.now() < end, "the application does not end");
    await setImmediate();
  }
  assert.equal(status, expected, native.lastError());
  app.ended();
}

/** For a step that looks at what comes later, as after an `await`. */
export function* until(isThere: () => boolean): Steps {
  const end = performance.now() + 10_000;
  while (!isThere() && performance.now() < end) yield;
  assert.ok(isThere());
}

/** The errors of an interface, which was refused, without their places. */
export function refusal(build: (ui: Ui) => void): string[] {
  return wrongCalls(build).map(({ method, reason }) => `${method}: ${reason}`);
}

/** The same with all that is in them. */
export function wrongCalls(build: (ui: Ui) => void): NativaneError[] {
  const before = native.callbacks();
  const app = new Application(ID);
  let refused: NativaneError[] = [];
  assert.throws(() => app.build(build), (error) => {
    if (!(error instanceof InterfaceError)) throw error;
    refused = error.errors as NativaneError[];
    return true;
  });
  assert.equal(native.callbacks(), before);
  return refused;
}

/** What is printed to stderr meanwhile. */
export async function printed(run: () => unknown): Promise<string> {
  const { write } = process.stderr;
  let text = "";
  process.stderr.write = (chunk: string | Uint8Array): boolean => {
    text += chunk.toString();
    return true;
  };
  try {
    await run();
  } finally {
    process.stderr.write = write;
  }
  return text;
}

/**
 * Does what a user does: "click", "toggle", "submit", "focus", "close", "answer confirm",
 * "type <text>" or "select <key> <key>". The effect is there after the next turn.
 */
export function perform(node: Node | bigint, action: string): void {
  const handle = typeof node === "bigint" ? node : node.handle_;
  assert.equal(acts.testPerform(handle, action), 0, `${action}: ${native.lastError()}`);
}

/** What has no handle here, such as the row of a List. */
export function childOf(node: Node | bigint, index: number): bigint {
  return acts.testChild(typeof node === "bigint" ? node : node.handle_, index);
}

/** The node with all that is in it, as the core has it. */
export function described(node: Node | bigint): string {
  return acts.testDescribe(typeof node === "bigint" ? node : node.handle_);
}

/**
 * The rows that the platform was sent: "3 rows, 0-2 in view, a=x|y, *b=" with a * for a
 * selected one and a ? for one without texts.
 */
export function rows(table: Node): string {
  return acts.testRows(table.handle_);
}

/** The line of the caller, or one so many below it. */
export function line(below = 0): number {
  const frame = new Error().stack!.split("\n")[2]!;
  return Number(/:(\d+):\d+\)?$/.exec(frame)![1]) + below;
}

setFlagsFromString("--expose-gc");
const gc = runInNewContext("gc") as () => void;

/** Lets the garbage collector and its finalizers run until it is so. */
export async function collected(isSo: () => boolean): Promise<void> {
  const end = performance.now() + 10_000;
  do {
    gc();
    // What a WeakRef was asked for stays until this, so not before the check.
    await setImmediate();
    await setImmediate();
    if (isSo()) return;
    await setImmediate();
  } while (performance.now() < end);
  assert.fail("it is not collected");
}

/** The same for a step of an application. */
export function* untilCollected(isSo: () => boolean): Steps {
  let result: { error?: unknown } | undefined;
  collected(isSo).then(() => result = {}, (error) => result = { error });
  while (result === undefined) yield;
  if (result.error !== undefined) throw result.error;
}
