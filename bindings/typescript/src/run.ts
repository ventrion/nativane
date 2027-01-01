// Runs an application on the loop of Node, which goes on meanwhile: what a handler awaits
// arrives, and so do timers and connections. ../native/loop.c says how.

import process from "node:process";
import { isMainThread } from "node:worker_threads";

import { Application } from "./application.ts";
import { RunError, type NativaneError } from "./errors.ts";
import type { Ui } from "./generated.ts";
import { native } from "./native.ts";

/** What {@link run} takes besides the interface. */
export interface RunOptions {
  /**
   * Gets each error that comes after the interface was built: a wrong call in a handler, or
   * what a handler has thrown. Without it they are printed to stderr. It may open a
   * {@link Message}, and may be `async`.
   */
  onError?: ((error: NativaneError) => unknown) | undefined;
}

/** The applications of this thread that run. */
const running = new Set<Application>();

/**
 * Ctrl-C. Without a listener, Node would end the process at once, and no handler of `closed`
 * could save anything. A program that listens itself decides itself, as always in Node.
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
  app.ended();
  if (running.size === 0) process.off("SIGINT", interrupted);
}

/**
 * Starts an application: `build` makes its interface, which is then shown. The promise is
 * fulfilled when the last window has closed, or after `ui.quit()`.
 *
 * ```ts
 * import { run } from "nativane";
 *
 * await run("org.example.Counter", (ui) => {
 *   const count = ui.state(0);
 *   ui.window().title("Counter").child(
 *     ui.button()
 *       .text(count.map((n) => `Clicked ${n} times`))
 *       .onClick(() => count.update((n) => n + 1)),
 *   );
 * });
 * ```
 *
 * `id` names the application for the platform, in the form `org.example.Counter`. `build`
 * cannot be `async`, as the interface is shown when it returns.
 *
 * Node goes on while the application runs, so a handler may be `async` and wait for a file or
 * a server. What computes for long keeps the windows waiting, as it does for everything in
 * Node: give it to a worker.
 *
 * The promise is rejected with an {@link InterfaceError} if `build` has made wrong calls, with
 * what `build` has thrown, or with a {@link RunError} if the interface could not be shown or
 * something went wrong later that is the fault of no call.
 */
export async function run(
  id: string,
  build: (ui: Ui) => void,
  options: RunOptions = {},
): Promise<void> {
  const app = new Application(id, options.onError);
  app.build(build);
  const { promise, resolve, reject } = Promise.withResolvers<void>();
  begins(app);
  native.loopRun(app.handle, (status, message) => {
    ends(app);
    if (status === 0) resolve();
    else reject(new RunError(message));
  });
  return promise;
}
