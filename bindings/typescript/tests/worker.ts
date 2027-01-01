// What lifetime.test.ts runs in a worker, or as a program.

import { copyFileSync, renameSync, rmSync } from "node:fs";
import { createRequire } from "node:module";
import { setImmediate } from "node:timers/promises";
import { parentPort, threadId, workerData } from "node:worker_threads";

import type { ForTests } from "../src/native.ts";

const what = (parentPort === null ? process.argv[2] : workerData) as string;
const say = (message: string): void => parentPort?.postMessage(message);

// A second addon, which Node takes down after the one of the application.
let other: ForTests | undefined;
if (what === "late") {
  // Next to the first, as Windows looks for the library there.
  const addon = process.env["NATIVANE_ADDON"]!;
  const copy = addon.replace(/\.node$/, ".second.node");
  const mine = `${copy}.${process.pid}.${threadId}`;
  copyFileSync(addon, mine);
  try {
    // At once, as another test may load it.
    renameSync(mine, copy);
  } catch {
    // Windows does not replace one that is loaded, which is the same.
    rmSync(mine);
  }
  other = createRequire(import.meta.url)(copy) as ForTests;
}

const { Application } = await import("../src/application.ts");
const { native } = await import("../src/native.ts");
const { runToEnd } = await import("./support.ts");

const app = new Application(`dev.nativane.${what}`);
app.build((ui) => {
  const count = ui.state(0);
  ui.window().child(ui.label().text(count.map(String))).onClosed(() => {});
  const names = ui.records(["a"], (name) => name);
  ui.window().child(ui.list().records(names, (name) => ui.label().text(name)));
  ui.post(async () => {
    switch (what) {
      case "exit":
        say("before");
        // The message is on its way.
        await setImmediate();
        ui.post(() => process.exit(3));
        break;
      case "terminate":
        say("terminate");
        break;
      case "leave":
      case "late":
        break;
      default:
        say(`${what} ${count.get()}`);
        count.set(1);
        await setImmediate();
        say(`${what} ${count.get()}`);
        ui.quit();
    }
  });
});

other?.testDestroyAtEnd(app.handle);
if (what === "leave" || what === "late") {
  // The application is not ended by anybody.
  (native as unknown as { testStep: (app: bigint) => number }).testStep(app.handle);
} else {
  await runToEnd(app);
  say(`${what}: ${native.callbacks()} callbacks`);
}
