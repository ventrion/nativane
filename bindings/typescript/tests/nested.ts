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

/** How long that loop runs if nothing ends it, in ms. */
const LENGTH = 5000;

/** `isBlind` says that the addon does not know what Node waits for. */
export function nestedTests(isBlind: boolean): void {
  const options = { skip: !hasPlatform, timeout: 60_000 };
  afterEach(endAll);

  /** Runs in a handler, once the platform runs that loop, and ends the loop after it. */
  const within = async (act: () => Promise<void>): Promise<void> => {
    let window!: Window;
    const running = begin("org.example.Nested", (ui) => {
      window = ui.window().width(200).height(100);
    });
    await stepped();
    assert.equal(acts.testLoop().watches, !isBlind);
    const { promise, resolve, reject } = Promise.withResolvers<void>();
    // Turns run in that loop. Nothing of Node is waited for meanwhile.
    const handler = (): void => {
      if (acts.testIsNested()) act().then(resolve, reject);
      else native.appPost(appOf(window), handler);
    };
    assert.ok(acts.testNested(LENGTH));
    native.appPost(appOf(window), handler);
    try {
      await promise;
      assert.ok(acts.testIsNested(), "it came only when the loop of the platform was over");
    } finally {
      acts.testEndNested();
    }
    window.close();
    await running;
  };

  test("timers and connections go on", options, async () => {
    const server = createServer((_, response) => void setTimeout(() => response.end("x"), 10));
    await new Promise<void>((done) => server.listen(0, "127.0.0.1", done));
    const { port } = server.address() as AddressInfo;
    await within(async () => {
      const before = acts.testLoop().roundsWithin;
      const since = performance.now();
      let worst = 0, last = since, ticks = 0, answers = 0;
      const clock = setInterval(() => {
        const now = performance.now();
        worst = Math.max(worst, now - last);
        last = now;
        ticks += 1;
      }, 5);
      for (; answers < 20; answers++) {
        assert.equal(await (await fetch(`http://127.0.0.1:${port}`)).text(), "x");
      }
      clearInterval(clock);
      const rounds = acts.testLoop().roundsWithin - before;
      const took = performance.now() - since;
      console.log(`${answers} answers in ${took.toFixed(0)} ms, ${ticks} ticks, ${rounds} rounds, longest pause ${worst.toFixed(0)} ms`);
      assert.ok(rounds > answers, `${rounds} rounds within`);
    });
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
        await new Promise((done) => setImmediate(done));
      }
    }],
  ] as const) {
    test(`${what} that a handler waits for meanwhile comes`, options, async () => {
      await within(async () => {
        const since = performance.now();
        await wait();
        console.log(`${what}: ${(performance.now() - since).toFixed(1)} ms`);
      });
    });
  }
}
