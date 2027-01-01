// Runs an application on the loop of Node, which goes on meanwhile: what a handler awaits
// arrives, and so do timers and connections. ../native/loop.c says how.

import process from "node:process";
import { isMainThread } from "node:worker_threads";

import { Ui } from "./generated.ts";
import { native } from "./native.ts";
import { Application } from "./node.ts";

/** The applications of this thread that run. */
const running = new Set<Application>();

/**
 * Ctrl-C. Without a listener, Node would end the process at once, and no handler of `closed`
 * could save anything. An application that listens itself decides itself, as always in Node.
 */
function interrupted(): void {
  if (process.listenerCount("SIGINT") > 1) return;
  // The second one ends the process, if something keeps the application from ending.
  process.off("SIGINT", interrupted);
  // What a shell expects of a program that was interrupted.
  process.exitCode ??= 130;
  for (const app of running) native.appQuit(app.handle);
}

function begins(app: Application): void {
  running.add(app);
  // A worker gets no signals.
  if (isMainThread && running.size === 1) process.on("SIGINT", interrupted);
}

function ends(app: Application): void {
  running.delete(app);
  if (running.size === 0) process.off("SIGINT", interrupted);
}

/**
 * Builds an interface and shows it. The promise is fulfilled when the last window has
 * closed or the application has called `quit`.
 *
 * It is rejected if the interface could not be built or shown, or the platform has failed.
 */
export async function run(id: string, build: (ui: Ui) => void): Promise<void> {
  const app = new Application(id);
  try {
    // A promise would be fulfilled after the interface is shown.
    const result: unknown = build(new Ui(app));
    if (result instanceof Promise) {
      result.catch(() => {});
      throw new TypeError("the function that builds the interface cannot be async");
    }
    if (app.errors.length > 0) throw new Error(app.errors.join("\n"));
  } catch (error) {
    native.appDestroy(app.handle);
    throw error;
  }
  const { promise, resolve, reject } = Promise.withResolvers<void>();
  begins(app);
  native.loopRun(app.handle, (status, message) => {
    ends(app);
    if (status === 0) resolve();
    else reject(new Error(`run: ${message}`));
  });
  return promise;
}
