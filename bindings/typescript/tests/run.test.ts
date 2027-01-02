// An application on the loop of Node, against the library without a screen.

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import type { AddressInfo } from "node:net";
import { afterEach, test } from "node:test";
import { setTimeout as after } from "node:timers/promises";
import { Worker } from "node:worker_threads";

import koffi from "koffi";

import { InterfaceError, NativaneError } from "../src/errors.ts";
import type { Button, Ui, Window } from "../src/generated.ts";
import { native } from "../src/native.ts";
import { run } from "../src/run.ts";
import { acts, appOf, begin, endAll, hasPlatform, perform, stepped } from "./running.ts";

const ID = "org.example.Test";

afterEach(endAll);

test("what a handler awaits goes on while the application runs", { timeout: 20_000 }, async () => {
  const server = createServer((_, response) => void setTimeout(() => response.end("7"), 20));
  await new Promise<void>((done) => server.listen(0, "127.0.0.1", done));
  const { port } = server.address() as AddressInfo;
  const seen: string[] = [];
  let button!: Button;
  let window!: Window;
  const running = begin(ID, (ui) => {
    button = ui.button().onClick(async () => {
      seen.push("clicked");
      await null;
      seen.push("went on");
      await after(5);
      const answer = await fetch(`http://127.0.0.1:${port}`);
      seen.push(await answer.text());
      seen.push((await readFile(import.meta.filename, "utf8")).slice(0, 2));
      window.close();
    });
    window = ui.window().onClosed(() => void seen.push("closed")).child(button);
  });
  await perform(button, "click");
  await running;
  server.close();
  server.closeAllConnections();
  assert.deepEqual(seen, ["clicked", "went on", "7", "//", "closed"]);
});

test("microtasks run right after a handler", { timeout: 20_000 }, async () => {
  const seen: string[] = [];
  let button!: Button;
  const running = begin(ID, (ui) => {
    const window = ui.window();
    button = ui.button().onClick(() => {
      void Promise.resolve().then(() => seen.push("microtask"));
      process.nextTick(() => seen.push("tick"));
      // In the same step, one after the other.
      native.appPost(appOf(window), () => void seen.push("posted"));
      native.appPost(appOf(window), () => window.close());
      seen.push("handler");
    });
    window.child(button);
  });
  await perform(button, "click");
  await running;
  assert.deepEqual(seen, ["handler", "tick", "microtask", "posted"]);
});

test("the process rests while nothing happens", { timeout: 20_000 }, async () => {
  let window!: Window;
  const running = begin(ID, (ui) => void (window = ui.window()));
  await stepped();
  assert.ok(acts.testLoop().watches);
  // A platform has something to draw at first.
  const counts: number[] = [];
  do {
    assert.ok(counts.length < 20, `steps in 300 ms each: ${counts.join(", ")}`);
    const before = acts.testLoop().steps;
    await after(300);
    counts.push(acts.testLoop().steps - before);
  } while (counts.at(-1)! > 5);
  window.close();
  await running;
});

test("neither side keeps the other waiting when both are busy", { timeout: 20_000 }, async () => {
  let button!: Button;
  let window!: Window;
  let posts = 0;
  let isOver = false;
  const clicks: number[] = [];
  const running = begin(ID, (ui) => {
    button = ui.button().onClick(() => void clicks.push(posts));
    window = ui.window().child(button);
  });
  const app = appOf(window);
  const again = (): void => {
    posts += 1;
    if (!isOver) native.appPost(app, again);
  };
  for (let count = 0; count < 100; count++) native.appPost(app, again);
  const rounds = (): void => void (isOver || setImmediate(rounds));
  rounds();
  for (let count = 0; count < 5; count++) await perform(button, "click");
  let timers = 0;
  for (let count = 0; count < 20; count++) await after(1).then(() => (timers += 1));
  isOver = true;
  window.close();
  await running;
  assert.equal(clicks.length, 5);
  assert.equal(timers, 20);
  assert.ok(posts > 100);
});

test("Node keeps its speed while it is busy", { timeout: 20_000 }, async () => {
  let window!: Window;
  const running = begin(ID, (ui) => void (window = ui.window()));
  await stepped();
  const before = acts.testLoop().steps;
  const since = performance.now();
  for (let round = 0; round < 20_000; round++) await new Promise(setImmediate);
  const most = (performance.now() - since) / 4 + 2;
  const steps = acts.testLoop().steps - before;
  assert.ok(steps <= most, `${steps} steps, and at most ${most} are due`);
  window.close();
  await running;
});

test("what cannot be shown rejects the promise", { timeout: 20_000 }, async () => {
  await assert.rejects(run(ID, () => {}), /window/);
  await assert.rejects(run("no id", (ui) => void ui.window()), /id/);
  await assert.rejects(run(ID, (ui) => void ui.window().width(-1)), (error) => {
    assert.ok(error instanceof InterfaceError);
    assert.match(String(error.errors[0]), /Window.width: .*not -1 \(run\.test\.ts:\d+\)/);
    return true;
  });
  await assert.rejects(run(ID, () => { throw new RangeError("mine"); }), RangeError);
  await assert.rejects(run(ID, async (ui) => void ui.window()), InterfaceError);
  assert.equal(native.callbacks(), 0);
});

test("an error of an async handler reaches the handler for errors", { timeout: 20_000 }, async () => {
  const errors: NativaneError[] = [];
  let button!: Button;
  const running = run(ID, (ui) => {
    button = ui.button().onClick(async () => {
      await after(2);
      throw new Error("no luck");
    });
    ui.window().child(button);
  }, {
    onError: (error) => {
      errors.push(error);
      native.appQuit(button.app_.handle);
    },
  });
  await perform(button, "click");
  await running;
  assert.equal(errors.length, 1);
  assert.match(errors[0]!.message, /^Button\.onClick: .*no luck.* \(run\.test\.ts:\d+\)$/);
  assert.equal((errors[0]!.cause as Error).message, "no luck");
});

test("applications run one after the other and at the same time", { timeout: 20_000 }, async () => {
  const closed: string[] = [];
  const open = (name: string, more?: (ui: Ui) => Button): [Promise<void>, Window] => {
    let window!: Window;
    const ends = begin(`${ID}.${name}`, (ui) => {
      window = ui.window().onClosed(() => void closed.push(name));
      if (more !== undefined) window.child(more(ui));
    });
    return [ends, window];
  };
  const [first, one] = open("One");
  one.close();
  await first;
  // The third begins in a handler of the second, and the second ends before it.
  let third: [Promise<void>, Window] | undefined;
  let button!: Button;
  const [second, two] = open("Two", (ui) => (button = ui.button().onClick(() => (third = open("Three")))));
  await perform(button, "click");
  // The limit of the test is that of this.
  while (third === undefined) await stepped();
  two.close();
  await second;
  await stepped();
  assert.deepEqual(closed, ["One", "Two"]);
  third[1].close();
  await third[0];
  assert.deepEqual(closed, ["One", "Two", "Three"]);
  assert.equal(native.callbacks(), 0);
});

// koffi runs C on a stack of its own, where the library can call no JavaScript. So what a turn
// calls is lost if C runs a loop of the platform there, as a modal dialog does.

/** A turn of such a loop, with little waiting or none. */
function turnOfKoffi(): () => void {
  if (process.platform === "win32") {
    const user32 = koffi.load("user32.dll");
    const peek = user32.func("PeekMessageW", "int", ["void *", "void *", "uint", "uint", "uint"]);
    const dispatch = user32.func("DispatchMessageW", "intptr_t", ["void *"]);
    const message = Buffer.alloc(48);
    return () => {
      if (peek(message, null, 0, 0, 1)) dispatch(message);
    };
  }
  if (process.platform === "darwin") {
    const core = koffi.load("/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation");
    const text = core.func("CFStringCreateWithCString", "void *", ["void *", "str", "uint32_t"]);
    const turn = core.func("CFRunLoopRunInMode", "int32_t", ["void *", "double", "int"]);
    // As while a menu is open.
    const mode = text(null, "NSEventTrackingRunLoopMode", 0x08000100);
    return () => void turn(mode, 0.005, 0);
  }
  const iterate = koffi.load("libglib-2.0.so.0")
    .func("g_main_context_iteration", "int", ["void *", "int"]);
  return () => void iterate(null, 0);
}

const koffiLoop = {
  skip: !hasPlatform && "there is no loop of a platform",
  timeout: 20_000,
};

test("a loop of koffi within a handler loses nothing", koffiLoop, async () => {
  const turn = turnOfKoffi();
  const errors: NativaneError[] = [];
  const ran: string[] = [];
  let window!: Window;
  const running = run(ID, (ui) => {
    window = ui.window();
    ui.post(() => {
      ui.post(() => {
        ran.push("posted");
        window.close();
      });
      // The handler is in a turn, and the next one waits for its end.
      for (let count = 0; count < 200; count++) turn();
      ran.push("handler");
    });
  }, { onError: (error) => void errors.push(error) });
  await running;
  assert.deepEqual(ran, ["handler", "posted"]);
  assert.deepEqual(errors, []);
  assert.equal(native.callbacks(), 0);
});

// Node runs a timer between two steps, or within one that lasts long. The latter is in a turn.
test("what a loop of koffi within a timer loses is told, also if the last window goes", koffiLoop, async () => {
  const turn = turnOfKoffi();
  const errors: NativaneError[] = [];
  let window!: Window;
  const running = run(ID, (ui) => void (window = ui.window()), {
    onError: (error) => void errors.push(error),
  });
  await stepped();
  while (acts.testLoop().isStepping) await after(1);
  native.appPost(appOf(window), () => assert.fail("no JavaScript runs there"));
  window.close();
  // One that is gone refuses a title.
  for (const since = Date.now(); native.windowSetTitle(window.handle_, "") === 0;) {
    assert.ok(Date.now() - since < 5_000, "the window does not go");
    turn();
  }
  await running;
  assert.deepEqual(errors.map(({ method }) => method), ["run"]);
  assert.match(errors[0]!.reason, /koffi has run a loop of the platform/);
  assert.equal(native.callbacks(), 0);
});

// A platform has the interface on one thread: macOS on the first of the process, GTK on that
// which has used it first.
const skip = hasPlatform && "the platform has one thread";

/** Runs `tests/workers.ts` in a worker, and gives what it has sent and its exit code. */
async function work(how: string, act?: (worker: Worker) => void): Promise<[unknown[], number]> {
  const worker = new Worker(new URL("./workers.ts", import.meta.url), { workerData: how });
  const sent: unknown[] = [];
  worker.on("message", (message) => {
    sent.push(message);
    if (message === "runs") act?.(worker);
  });
  const code = await new Promise<number>((done, fail) => worker.on("exit", done).on("error", fail));
  return [sent, code];
}

test("workers have applications of their own", { skip, timeout: 30_000 }, async () => {
  const results = await Promise.all([work("close"), work("close"), work("blind")]);
  for (const [sent, code] of results) {
    assert.deepEqual(sent, ["runs", "a timer", "closed", "over"]);
    assert.equal(code, 0);
  }
});

test("a worker can end in the middle", { skip, timeout: 30_000 }, async () => {
  assert.deepEqual(await work("wait", (worker) => void worker.terminate()), [["runs"], 1]);
  assert.deepEqual(await work("exit in a timer"), [["runs"], 3]);
  assert.deepEqual(await work("exit in a handler"), [["runs"], 3]);
});
