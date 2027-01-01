// What Node does while the platform runs a loop of its own, as for a menu that is open.
// platform.test.ts and platform-blind.test.ts run these, each in a process of its own.

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import type { AddressInfo } from "node:net";
import { afterEach, test } from "node:test";

import type { Window } from "../src/generated.ts";
import { native } from "../src/native.ts";
import { acts, appOf, begin, endAll, hasPlatform, stepped } from "./running.ts";

/** How long that loop runs, which begins 20 ms after the call. */
const LENGTH = 1000;

/** `isBlind` says that the addon does not know what Node waits for. */
export function nestedTests(isBlind: boolean): void {
  const options = { skip: !hasPlatform, timeout: 60_000 };
  afterEach(endAll);

  const open = async (): Promise<[Window, Promise<void>]> => {
    let window!: Window;
    const running = begin("org.example.Nested", (ui) => {
      window = ui.window().width(200).height(100);
    });
    await stepped();
    assert.equal(acts.testLoop().watches, !isBlind);
    return [window, running];
  };

  test("timers and connections go on", options, async () => {
    const server = createServer((_, response) => void setTimeout(() => response.end("x"), 10));
    await new Promise<void>((done) => server.listen(0, "127.0.0.1", done));
    const { port } = server.address() as AddressInfo;
    const [window, running] = await open();
    let worst = 0, last = performance.now(), ticks = 0;
    const clock = setInterval(() => {
      const now = performance.now();
      worst = Math.max(worst, now - last);
      last = now;
      ticks += 1;
    }, 5);
    const before = acts.testLoop().roundsWithin;
    assert.ok(acts.testNested(LENGTH));
    let answers = 0;
    for (const end = performance.now() + LENGTH + 200; performance.now() < end; answers++) {
      assert.equal(await (await fetch(`http://127.0.0.1:${port}`)).text(), "x");
    }
    clearInterval(clock);
    const rounds = acts.testLoop().roundsWithin - before;
    console.log(`${rounds} rounds within, ${ticks} ticks, ${answers} answers, longest pause ${worst.toFixed(0)} ms`);
    assert.ok(rounds > 10, `${rounds} rounds within`);
    assert.ok(worst < 500, `a pause of ${worst} ms`);
    window.close();
    await running;
    server.close();
    server.closeAllConnections();
  });

  // With nothing else for which Node would be woken: only what the handler begins.
  for (const [what, wait] of [
    ["a timer", () => new Promise((done) => setTimeout(done, 50))],
    ["an immediate", () => new Promise((done) => setImmediate(done))],
    ["a file", () => readFile(import.meta.filename)],
    ["one after the other", async () => {
      for (let count = 0; count < 5; count++) {
        await readFile(import.meta.filename);
        await new Promise((done) => setTimeout(done, 5));
      }
    }],
  ] as const) {
    test(`${what} that a handler waits for meanwhile comes`, options, async () => {
      const [window, running] = await open();
      const since = performance.now();
      let took = Number.NaN;
      const { promise, resolve } = Promise.withResolvers<void>();
      // Turns run in that loop, and this runs in one after the other until it is well in it.
      const handler = async (): Promise<void> => {
        if (performance.now() - since < 200) {
          native.appPost(appOf(window), handler);
          return;
        }
        const begun = performance.now();
        await wait();
        took = performance.now() - begun;
        resolve();
      };
      assert.ok(acts.testNested(LENGTH));
      native.appPost(appOf(window), handler);
      await promise;
      // What waits for the end of that loop takes 800 ms.
      assert.ok(took < 500, `it took ${took.toFixed(0)} ms`);
      window.close();
      await running;
    });
  }
}
