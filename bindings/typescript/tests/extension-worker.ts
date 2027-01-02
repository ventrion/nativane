// A worker uses an extension and is terminated while an instance is alive. The library is one for
// the process, so the thread of the program uses it afterwards. A program for extension.test.ts,
// which would end with it if that crashed.

import { once } from "node:events";
import { setImmediate } from "node:timers/promises";
import { isMainThread, parentPort, Worker } from "node:worker_threads";

import "./packages.ts";

const { hasPlatform } = await import("./running.ts");
const { Application } = await import("../src/application.ts");
const { acts, perform, runToEnd } = await import("./support.ts");
const { stepper } = await import("../../extension-test/typescript/src/index.ts");
const { Sample } = await import("./extension-sample.ts");

const sample = new Sample();

if (!isMainThread) {
  const app = new Application("dev.nativane.Worker");
  app.build((ui) => {
    ui.window().child(stepper(ui).onChange(() => {}).amount(ui.state(1)));
  });
  acts.testStep(app.handle);
  parentPort!.postMessage(`${sample.count()} in the worker`);
  // It runs until it is terminated.
  await runToEnd(app);
} else {
  const worker = new Worker(new URL(import.meta.url));
  const [message] = await once(worker, "message");
  console.log(message);
  await worker.terminate();
  console.log("terminated");
  // GTK stays with the thread that had the first application, so there is no other one.
  if (hasPlatform && process.platform === "linux") process.exit();

  const app = new Application("dev.nativane.Main");
  const heard: number[] = [];
  let left: number[] = [];
  app.build((ui) => {
    const number = stepper(ui).onChange((now) => heard.push(now));
    ui.window().child(number);
    ui.post(() => ui.post(async () => {
      perform(number, "part more");
      while (heard.length === 0) await setImmediate();
      number.amount(3);
      sample.step(1);
      await setImmediate();
      number.destroy();
      // The instance of the worker was not freed, as no JavaScript of it could run any more.
      left = [sample.count(), ...heard.slice(1)];
      ui.quit();
    }));
  });
  await runToEnd(app);
  console.log(left[0], heard.length, left[1]);
}
