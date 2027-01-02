// What comes from outside the binding: widgets of the platform, and work from another thread,
// a worker of Node, whose messages arrive on the thread of the application. What each has to do says `platform.rs` of the program in Rust.

import { MessageChannel, receiveMessageOnPort, Worker } from "node:worker_threads";

import type { Ui } from "nativane";

import { Log } from "./log.ts";
import { button } from "./scenarios.ts";
import { widgets } from "./widgets.ts";
import type { Task } from "./worker.ts";

export function content(ui: Ui): void {
  const { drawing, field } = widgets();
  const log = new Log(ui);
  const host = ui.nativeHost().id("host").content(drawing(ui));
  ui.window().id("main").child(
    ui.column()
      .child(host)
      .child(button(ui, log, "replace", () => host.content(field(ui))))
      .child(button(ui, log, "focus", () => host.focus()))
      .child(button(ui, log, "remove", () => host.removeContent()))
      .child(log.label()),
  );
}

function startWorker(task: Task): void {
  const worker = new Worker(new URL("./worker.ts", import.meta.url), {
    workerData: task,
    transferList: [task.port],
  });
  // The end of the program ends it.
  worker.unref();
}

export function post(ui: Ui): void {
  const log = new Log(ui);
  const done = ui.state("");

  const start = () => {
    const { port1, port2 } = new MessageChannel();
    port1.on("message", (part: string) => done.update((text) => text + part));
    port1.unref();
    startWorker({ kind: "post", port: port2 });
  };

  ui.window().id("main").child(
    ui.column()
      .child(button(ui, log, "start", start))
      .child(ui.label().id("done").text(done))
      .child(log.label()),
  );
}

/** Keeps the application busy for 100 microseconds. */
function work(): void {
  const end = performance.now() + 0.1;
  while (performance.now() < end);
}

export function flood(ui: Ui): void {
  const log = new Log(ui);
  const done = ui.state(0);
  // How many pieces the workers have sent and the application has not done.
  const waiting = new Int32Array(new SharedArrayBuffer(Int32Array.BYTES_PER_ELEMENT));
  let ran = 0;

  const add = () => {
    work();
    done.update((number) => number + 1);
  };
  const piece = () => {
    work();
    Atomics.sub(waiting, 0, 1);
    ran += 1;
    if (ran === 1000) ui.quit();
  };

  const some = () => {
    for (let n = 0; n < 500; n += 1) ui.post(add);
  };
  const start = () => {
    const ports = Array.from({ length: 4 }, () => {
      const { port1, port2 } = new MessageChannel();
      startWorker({ kind: "flood", port: port2, waiting });
      return port1;
    });
    // A message would arrive after this handler, when the application has settled. So it
    // takes the first itself, until 1,100 pieces wait in the application.
    for (let received = 0; received < 1100;) {
      for (const port of ports) {
        if (receiveMessageOnPort(port) === undefined) continue;
        ui.post(piece);
        received += 1;
      }
    }
    for (const port of ports) {
      port.on("message", () => ui.post(piece));
      port.unref();
    }
  };

  ui.window().id("main").child(
    ui.column()
      .children(button(ui, log, "some", some), button(ui, log, "start", start))
      .child(ui.label().id("done").text(done.map(String)))
      .child(log.label()),
  );
}
