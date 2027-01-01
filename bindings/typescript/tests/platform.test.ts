// What only a platform does. Without a screen there is nothing to test here.

import assert from "node:assert/strict";
import { createServer } from "node:http";
import type { AddressInfo } from "node:net";
import { test } from "node:test";

import type { Window } from "../src/generated.ts";
import { run } from "../src/run.ts";
import { acts, stepped } from "./support.ts";

const skip = (process.env["NATIVANE_TEST_BACKEND"] ?? "headless") === "headless";

test("Node goes on while the platform runs a loop of its own", { skip, timeout: 60_000 }, async () => {
  const server = createServer((_, response) => void setTimeout(() => response.end("x"), 10));
  await new Promise<void>((done) => server.listen(0, "127.0.0.1", done));
  const { port } = server.address() as AddressInfo;
  let window!: Window;
  const running = run("org.example.Nested", (ui) => void (window = ui.window().width(200).height(100)));
  await stepped();
  let worst = 0, last = performance.now(), ticks = 0;
  const clock = setInterval(() => {
    const now = performance.now();
    worst = Math.max(worst, now - last);
    last = now;
    ticks += 1;
  }, 5);
  const before = acts.testLoop().roundsWithin;
  assert.ok(acts.testNested(1000));
  // Until that loop is over, which begins only after this.
  let answers = 0;
  for (const end = performance.now() + 1200; performance.now() < end; answers++) {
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
