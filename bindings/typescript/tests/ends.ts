// Runs in a process of its own for ends.test.ts, which says how it is to end.

import { setTimeout as after } from "node:timers/promises";

import type { Button, Window } from "../src/generated.ts";
import { native } from "../src/native.ts";
import { run } from "../src/run.ts";
import { acts, appOf, perform } from "./support.ts";

const how = process.argv[2];
let window!: Window;
let button!: Button;

process.on("exit", (code) => console.log(`exit ${code}`));
if (how === "interrupted with a listener") {
  process.on("SIGINT", () => {
    console.log("the listener");
    window.close();
  });
}
const running = run("org.example.Ends", (ui) => {
  button = ui.button().onClick(() => {
    if (how === "exit in a handler") process.exit(4);
    if (how === "quit") native.appQuit(appOf(window));
    // For ever, as far as the application is concerned.
    if (how === "interrupted twice") acts.testPost(appOf(window), function again() {
      acts.testPost(appOf(window), again);
    });
  });
  window = ui.window().onClosed(() => console.log("closed")).child(button);
});
await after(5);
console.log("runs");
switch (how) {
  case "close": window.close(); break;
  case "exit in a timer": setTimeout(() => process.exit(4), 1); break;
  case "an exception": setTimeout(() => { throw new Error("nobody catches this"); }, 1); break;
  case "a rejection": void Promise.reject(new Error("nobody catches this")); break;
  case "quit": case "exit in a handler":
    await perform(button, "click");
}
await running;
console.log("over");
