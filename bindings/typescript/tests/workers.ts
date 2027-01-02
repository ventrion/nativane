// Runs in a worker for run.test.ts, which says how it is to end.

import { setTimeout as after } from "node:timers/promises";
import { parentPort, workerData } from "node:worker_threads";

import type { Button, Window } from "../src/generated.ts";
import { run } from "../src/run.ts";
import { acts, perform, stepped } from "./running.ts";

const how = workerData as string;
const send = (message: string): void => parentPort!.postMessage(message);

if (how === "blind") acts.testBlind();
let window!: Window;
let button!: Button;
const running = run("org.example.Worker", (ui) => {
  button = ui.button().onClick(() => process.exit(3));
  window = ui.window().onClosed(() => send("closed")).child(button);
});
await stepped();
if (acts.testLoop().watches === (how === "blind")) send("the wrong way to wait");
send("runs");
if (how === "exit in a timer") setTimeout(() => process.exit(3), 1);
if (how === "exit in a handler") await perform(button, "click");
if (how === "close" || how === "blind") {
  await after(20);
  send("a timer");
  window.close();
}
await running;
send("over");
