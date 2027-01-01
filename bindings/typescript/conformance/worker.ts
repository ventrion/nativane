// The other thread of the scenarios `post` and `flood`.

import { type MessagePort, workerData } from "node:worker_threads";

export type Task =
  | { kind: "post"; port: MessagePort }
  | { kind: "flood"; port: MessagePort; waiting: Int32Array };

const task = workerData as Task | null;

if (task?.kind === "post") {
  for (const part of ["one ", "two"]) task.port.postMessage(part);
} else if (task?.kind === "flood") {
  const { port, waiting } = task;
  // Without a pause, but for the memory: 20,000 pieces are work for two seconds.
  for (;;) {
    if (Atomics.load(waiting, 0) >= 20_000) {
      Atomics.wait(waiting, 0, 20_000, 1);
      continue;
    }
    Atomics.add(waiting, 0, 1);
    port.postMessage(null);
  }
}
