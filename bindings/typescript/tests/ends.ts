// Runs in a process of its own for ends.test.ts, which says how it is to end.

import { writeSync } from "node:fs";
import { setTimeout as after } from "node:timers/promises";

import type { Button, Window } from "../src/generated.ts";
import { native } from "../src/native.ts";
import { run } from "../src/run.ts";
import { acts, appOf, perform } from "./running.ts";

const how = process.argv[2];
/** At once, also if nothing runs any more after it. */
const say = (line: string): void => void writeSync(1, `${line}\n`);
/** As the user does, and only for this process, which has a console of its own on Windows. */
const pressCtrlC = (): void =>
  process.platform === "win32" ? acts.testCtrlC() : void process.kill(process.pid, "SIGINT");
let window!: Window;
let button!: Button;

process.on("exit", (code) => say(`exit ${code}`));
if (how === "interrupted with a listener") {
  process.on("SIGINT", () => {
    say("the listener");
    window.close();
  });
}
const running = run("org.example.Ends", (ui) => {
  button = ui.button().onClick(() => {
    if (how === "exit in a handler") process.exit(4);
    if (how === "quit") native.appQuit(appOf(window));
  });
  window = ui.window().child(button).onClosed(() => {
    say("closed");
    if (how !== "interrupted twice") return;
    pressCtrlC();
    // It keeps the application from ending.
    while (true);
  });
});
await after(5);
say("runs");
switch (how) {
  case "close": window.close(); break;
  case "interrupted": case "interrupted twice": case "interrupted with a listener":
    pressCtrlC();
    break;
  case "exit in a timer": setTimeout(() => process.exit(4), 1); break;
  case "an exception": setTimeout(() => { throw new Error("nobody catches this"); }, 1); break;
  case "a rejection": void Promise.reject(new Error("nobody catches this")); break;
  case "quit": case "exit in a handler":
    await perform(button, "click");
}
await running;
say("over");
