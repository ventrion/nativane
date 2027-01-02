// An application, from its interface to its end: what it collects, and who is told of it.

import { AsyncLocalStorage } from "node:async_hooks";

import {
  Call,
  Given,
  InterfaceError,
  isPromise,
  kindOf,
  NativaneError,
  RunError,
  show,
  shown,
  summary,
  tell,
} from "./errors.ts";
import { Ui } from "./generated.ts";
import { native } from "./native.ts";
import type { Computation } from "./signal.ts";

const LOST = "a function that was called with a package such as koffi has run a loop of the " +
  "platform, as one that shows a modal dialog does. JavaScript cannot run within it, so " +
  "handlers that were due have not run. Call it within a handler, before the first await";

// Of the C ABI.
const ERROR_LIMIT = -13;
const ERROR_CALLBACK = -16;

/** An application. Every handle refers to it. */
export class Application {
  /** The `nva_app` of the C ABI. */
  readonly handle: bigint;
  /** How many functions are running that only compute, such as those given to `map`. */
  computing = 0;
  /** Those of them that compute a signal, the innermost last. */
  readonly computations: Computation[] = [];
  /** Whether the row of a List is being built, by a function that only builds. */
  isBuildingRow = false;
  /** What was wrong with a row of a List, until the library asks for it. */
  rowError: NativaneError | undefined;
  /** What is done when it has ended. */
  readonly atEnd = new Set<() => void>();
  /** Gives up the signals that the application has no handle of any more. */
  readonly signals: FinalizationRegistry<bigint>;

  readonly #onError: Given<(error: NativaneError) => unknown> | undefined;
  /** Is there while the handler for errors runs, and in what it goes on with after an `await`. */
  readonly #telling = new AsyncLocalStorage<true>();
  /** The errors so far, while the interface is being built. */
  #collected: NativaneError[] | undefined = [];
  /** Those that wait until the library computes nothing any more. */
  readonly #held: NativaneError[] = [];
  #isOver = false;
  /** Where signals have read what is no input of them. Each is told of once. */
  readonly #toldAt = new Set<string>();

  /** Throws a {@link RunError} if the library refuses it. */
  constructor(id: string, onError?: (error: NativaneError) => unknown) {
    const call = new Call("run");
    let why: string | undefined;
    let handle = 0n;
    try {
      handle = native.appNew(id);
      if (handle === 0n) why = native.lastError();
    } catch {
      why = `the id is a text such as "org.example.Notes", not ${shown(id)}`;
    }
    if (why !== undefined) throw new RunError(`the application cannot start: ${why}`);
    this.handle = handle;
    if (typeof onError === "function") {
      this.#onError = new Given(call, onError);
    } else if (onError !== undefined) {
      this.report(call.error(`takes a function for the errors, not ${shown(onError)}`));
    }
    this.signals = new FinalizationRegistry((signal) => {
      if (!this.#isOver) native.signalRelease(signal);
    });
    native.appOnError(
      handle,
      (status, isReturned) => this.#hear(status, isReturned),
      () => this.#isOver = true,
      () => this.report(new NativaneError("run", LOST)),
    );
  }

  /** Whether it has ended. Whatever is called then does nothing. */
  get isOver(): boolean {
    return this.#isOver;
  }

  /**
   * Builds the interface. Throws an {@link InterfaceError} if calls were wrong, or what
   * `build` has thrown, and the application has ended then.
   */
  build(build: (ui: Ui) => void): void {
    const call = new Call("run");
    const thrown: unknown[] = [];
    if (typeof build !== "function") {
      const message = `takes the function that builds the interface, not ${shown(build)}`;
      this.report(call.error(message));
    } else {
      try {
        const result: unknown = new Given(call, build).runGiven(new Ui(this));
        if (isPromise(result)) {
          result.catch(() => {});
          this.report(call.error(
            "the function that builds the interface has returned a promise, but the " +
              "interface has to be there when it returns, so it cannot be `async`",
          ));
        }
      } catch (error) {
        thrown.push(error);
      }
    }
    const wrong = this.#collected ?? [];
    this.#collected = undefined;
    if (wrong.length === 0 && thrown.length === 0) return;
    native.appDestroy(this.handle);
    this.ended();
    if (wrong.length === 0) throw thrown[0];
    throw new InterfaceError([...wrong, ...thrown]);
  }

  /** The loop is over, and the application with it. Prints the errors that still wait. */
  ended(): void {
    this.#isOver = true;
    this.#collected = undefined;
    for (const task of this.atEnd) task();
    this.atEnd.clear();
    for (const error of this.#held.splice(0)) show(error);
  }

  /** The library has refused the last call, which was this one. */
  refused(call: Call): void {
    if (!this.#isOver) this.report(call.error(native.lastError()));
  }

  /**
   * A function of the application has thrown. That of a handler which goes on after the end is
   * printed, as it is no wrong call and nobody else would learn of it.
   */
  failed(call: Call, thrown: unknown): void {
    const error = call.error(`the function has thrown ${summary(thrown)}`, { cause: thrown });
    if (this.#isOver) show(error);
    else this.report(error);
  }

  /**
   * Runs a function with which the application reacts to something, such as a handler. It may
   * be `async`: an error that comes later is one of the function as well.
   */
  react<V extends unknown[]>(given: Given<(...values: V) => unknown>, ...values: V): void {
    let result: unknown;
    try {
      result = given.runGiven(...values);
    } catch (thrown) {
      this.failed(given.call, thrown);
      return;
    }
    if (isPromise(result)) result.then(undefined, (thrown) => this.failed(given.call, thrown));
  }

  /**
   * Runs something that calls a function of the application which only computes, such as the
   * key of a record. It must not change anything meanwhile.
   */
  compute<T>(run: () => T): T {
    this.computing += 1;
    try {
      return run();
    } finally {
      this.computing -= 1;
    }
  }

  /**
   * A value that was refused, for the message. While the interface is built it is the
   * application's own, and helps. Later it may come from the user or the clipboard, straight to
   * a method that was given as a handler or through a state, which cannot be told apart from
   * what the application passes.
   */
  shown(value: unknown): string {
    return this.#collected === undefined ? kindOf(value) : shown(value);
  }

  /**
   * The one place where the errors of all calls arrive. `isComputed` says that it comes with
   * something that the library computes. Calls after the end say nothing, as a handler goes on
   * after its `await` when the user has closed the window.
   */
  report(error: NativaneError, isComputed = false): void {
    if (this.#isOver) return;
    if (this.#collected !== undefined) {
      this.#collected.push(error);
    } else if (isComputed || this.computing > 0 || this.isBuildingRow) {
      this.#hold(error);
    } else {
      this.#tellHeld();
      this.#tell(error);
    }
  }

  /**
   * Reports it if the function that computes a signal reads another one, or records with this
   * one, that is no input of it. It would not learn of a change.
   */
  reads(signal: bigint, message: string): void {
    const computation = this.computations.at(-1);
    // One that could not be made never changes.
    if (computation === undefined || this.#isOver || signal === 0n) return;
    if (computation.isTold || computation.inputs.includes(signal)) return;
    computation.isTold = true;
    const error = computation.given.call.error(message);
    if (error.file !== undefined) {
      const place = `${error.file}:${error.line}`;
      if (this.#toldAt.has(place)) return;
      this.#toldAt.add(place);
    }
    this.report(error);
  }

  /**
   * Keeps an error until the library computes nothing any more, as the handler could not set a
   * state until then, and what it made for a row would go with that. It gets it in the next
   * turn, or before the next error.
   */
  #hold(error: NativaneError): void {
    // One that the handler makes itself would call it again and again.
    if (this.#onError === undefined || this.#isTelling()) {
      show(error);
      return;
    }
    this.#held.push(error);
    // If the application ends before, `ended` prints them.
    if (this.#held.length === 1) native.appPost(this.handle, () => this.#tellHeld());
  }

  #isTelling(): boolean {
    return this.#telling.getStore() === true;
  }

  #tellHeld(): void {
    while (this.#held.length > 0 && !this.#isTelling()) this.#tell(this.#held.shift()!);
  }

  #tell(error: NativaneError): void {
    const handler = this.#onError;
    // An error that the handler makes itself is printed.
    if (handler === undefined || this.#isTelling()) {
      show(error);
      return;
    }
    const hasFailed = (thrown: unknown): void => {
      show(error);
      tell("the handler for errors has failed:", thrown);
    };
    native.react(() => {
      try {
        const result = this.#telling.run(true, () => handler.runGiven(error));
        if (isPromise(result)) result.then(undefined, hasFailed);
      } catch (thrown) {
        hasFailed(thrown);
      }
    });
  }

  /**
   * What the library tells of. Errors of calls and callbacks were reported with their place
   * already, except for that of a row of a List which has failed, for a List that has too many
   * rows for their height, and for a value of an event that Node cannot hold. And there are
   * those of a turn, such as a signal that never comes to rest, which also end `run` with an
   * error.
   */
  #hear(status: number, isReturned: boolean): void {
    if (isReturned) return;
    let error: NativaneError | undefined;
    if (status === ERROR_CALLBACK) {
      error = this.rowError;
      this.rowError = undefined;
    }
    const method = status === ERROR_LIMIT ? "List.records" : native.lastFunction();
    error ??= new NativaneError(method === "" ? "run" : method, native.lastError());
    // The library is still at work while it tells of these.
    this.report(error, true);
  }
}
