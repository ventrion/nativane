// What the tests of the loop share: acting as the user, and looking behind the handles.

import assert from "node:assert/strict";
import { setTimeout as after } from "node:timers/promises";

import { native, type ForTests } from "../src/native.ts";
import type { Node } from "../src/node.ts";

/** The functions of the addon with those of a build for the tests. */
export const acts = native as typeof native & ForTests;

/** Whether the library shows windows, and is not the one without a screen. */
export const hasPlatform = (process.env["NATIVANE_TEST_BACKEND"] ?? "headless") !== "headless";

/** The application of a node. */
export const appOf = (node: Node): bigint =>
  (node as unknown as { app_: { handle: bigint } }).app_.handle;

/** Once every application that runs has had a step, the first of which shows its interface.
 * A step comes before Node looks for events, and an immediate after that. The first may be
 * of the round in which the application was begun. */
export const stepped = (): Promise<void> =>
  new Promise((done) => void setImmediate(() => void setImmediate(done)));

/** Acts as the user, as soon as the node is shown. */
export async function perform(node: Node, action: string): Promise<void> {
  const since = Date.now();
  // A wrong call before that would be one of the function that builds the interface.
  await stepped();
  while (acts.testPerform(node.handle_, action) !== 0) {
    assert.ok(Date.now() - since < 10_000, native.lastError());
    await after(1);
  }
}
