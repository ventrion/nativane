// What can be wrong, and how the developer is told.

import { findSourceMap } from "node:module";
import { basename } from "node:path";
import { fileURLToPath } from "node:url";
import { inspect, types } from "node:util";

export const ONLY_COMPUTES =
  "nothing can be changed while a signal, a text of a row or an order is computed";
export const READ_RECORDS = "these records are read but are no input: name what `selected` or " +
  "`map` makes of them with `combine`";
export const OTHER_APPLICATION = "the signals or nodes belong to different applications";
export const NO_PROMISE = "the function has returned a promise, but one that computes has to " +
  "return the value itself, so it cannot be `async`";

/**
 * A call that the application may not make, or a function of the application that has thrown.
 *
 * The methods of nodes and signals do not throw it, except `get` of a signal without a value,
 * so that a mistake in one line does not hide those in the others, and does not end an
 * application that is running. Those made while the interface is built come together in one
 * {@link InterfaceError}, and the handler for errors gets the later ones. It reads like this:
 *
 * ```text
 * Row.gap: property "gap" takes numbers >= 0, not -8 (notes.ts:12)
 * ```
 *
 * If a function of the application has thrown, such as the handler of a click, `cause` is what
 * it has thrown.
 */
export class NativaneError extends Error {
  /** The type and its method, such as `"Row.gap"`. A property has the method of its name. */
  readonly method: string;
  /** What is wrong, without the method and the place. */
  readonly reason: string;
  /**
   * The file with the call, or `undefined` if no code of the application has made it. For a
   * later value of a signal, and for a handler, this and the line are those of the call that
   * was given the signal or the handler.
   */
  readonly file: string | undefined;
  /** The line of the call, counted from 1. */
  readonly line: number | undefined;

  constructor(method: string, reason: string, place?: Place, options?: ErrorOptions) {
    const at = place === undefined ? "" : ` (${basename(place.file)}:${place.line})`;
    super(`${method}: ${reason}${at}`, options);
    this.method = method;
    this.reason = reason;
    this.file = place?.file;
    this.line = place?.line;
    // That of this constructor says nothing. This one leads to the call in an editor.
    const from = place === undefined ? "" : `\n    at ${place.file}:${place.line}:${place.column}`;
    this.stack = `${this.name}: ${this.message}${from}`;
  }
}
// Not as a property of each, which would be printed with it.
Object.defineProperty(NativaneError.prototype, "name", { value: "NativaneError" });

/** An application that did not start, or that has not run well. */
export class RunError extends Error {}
Object.defineProperty(RunError.prototype, "name", { value: "RunError" });

/**
 * The function that builds the interface has made wrong calls, so nothing was shown.
 *
 * `errors` has a {@link NativaneError} for each, in their order, and after them what the
 * function has thrown, if it has.
 */
export class InterfaceError extends AggregateError {
  constructor(errors: readonly unknown[]) {
    super(errors, "the interface cannot be built");
  }
}
Object.defineProperty(InterfaceError.prototype, "name", { value: "InterfaceError" });

/** Where a call was made. */
export interface Place {
  readonly file: string;
  readonly line: number;
  readonly column: number;
}

/** The directory of this package, as the frames of its functions have it. */
const OURS = new URL(".", import.meta.url).href;

/** Those of the bindings of extensions, whose frames no error names either. */
const BINDINGS: string[] = [];

/** Takes the directory of a module of the binding of an extension, by its URL. */
export function addBinding(module: string): void {
  const directory = new URL(".", module).href;
  if (!BINDINGS.includes(directory)) BINDINGS.push(directory);
}

/**
 * A call, to name in its errors. It is made in the method that the application has called.
 *
 * An `Error` would have the place as well, but it also has the functions of its frames, and
 * with them their variables, which would all stay for as long as a handler or a signal. So this
 * has the place alone, and looks up what a source map makes of it only for an error.
 */
export class Call {
  readonly method: string;
  readonly #file: string | undefined;
  readonly #line: number = 0;
  readonly #column: number = 0;

  constructor(method: string) {
    this.method = method;
    for (const frame of frames(this)) {
      const file = frame.getFileName();
      if (file === null || file === undefined || file.startsWith("node:")) continue;
      if (BINDINGS.some((directory) => file.startsWith(directory))) continue;
      if (file.startsWith(OURS)) {
        if (frame.getFunctionName() !== RUN) continue;
        // The application has given the method itself to the binding, as in
        // `onChange(name.set.bind(name))`, so the place is where it has done that.
        const given = running.at(-1);
        if (given === undefined) return;
        this.#file = given.call.#file;
        this.#line = given.call.#line;
        this.#column = given.call.#column;
        return;
      }
      this.#file = file;
      this.#line = frame.getLineNumber() ?? 0;
      this.#column = frame.getColumnNumber() ?? 0;
      return;
    }
  }

  get place(): Place | undefined {
    if (this.#file === undefined) return undefined;
    const file = this.#file.startsWith("file:") ? fileURLToPath(this.#file) : this.#file;
    const here = { file, line: this.#line, column: this.#column };
    // There is one only if Node was told to use them, as by `--enable-source-maps`.
    const origin = findSourceMap(file)?.findOrigin(here.line, here.column);
    if (origin === undefined || !("fileName" in origin)) return here;
    const source = origin.fileName;
    return {
      file: source.startsWith("file:") ? fileURLToPath(source) : source,
      line: origin.lineNumber,
      column: origin.columnNumber,
    };
  }

  error(reason: string, options?: ErrorOptions): NativaneError {
    return new NativaneError(this.method, reason, this.place, options);
  }
}

/** The frames above this constructor of {@link Call}, the innermost first. */
function frames(call: Call): readonly NodeJS.CallSite[] {
  const { prepareStackTrace, stackTraceLimit } = Error;
  const holder: { stack?: unknown } = {};
  try {
    Error.stackTraceLimit = 10;
    Error.prepareStackTrace = (_error, sites) => sites;
    Error.captureStackTrace(holder, call.constructor as new () => unknown);
    // The function runs for this.
    const { stack } = holder;
    return Array.isArray(stack) ? stack as NodeJS.CallSite[] : [];
  } catch {
    // Nobody can set these with `--frozen-intrinsics`.
    return [];
  } finally {
    try {
      Error.stackTraceLimit = stackTraceLimit;
      if (prepareStackTrace === undefined) {
        delete (Error as { prepareStackTrace?: unknown }).prepareStackTrace;
      } else {
        Error.prepareStackTrace = prepareStackTrace;
      }
    } catch {
      // As above.
    }
  }
}

type Any = (...values: never[]) => unknown;

/** Those that this thread runs, the innermost last. */
const running: Given[] = [];

/** A function that the application has given to the binding, and the call that got it. */
export class Given<F extends Any = Any> {
  readonly call: Call;
  readonly #function: F;

  constructor(call: Call, function_: F) {
    this.call = call;
    this.#function = function_;
  }

  /** Calls the function. {@link Call} finds its place through the frame of this method. */
  runGiven(...values: Parameters<F>): ReturnType<F> {
    running.push(this as unknown as Given);
    try {
      const function_ = this.#function;
      return function_(...values) as ReturnType<F>;
    } finally {
      running.pop();
    }
  }
}

const RUN = "runGiven";

/** Whether a function has returned a promise, whose failure nobody would learn of. */
export function isPromise(value: unknown): value is Promise<unknown> {
  return types.isPromise(value);
}

/** Of a function that only computes, and so has to have its value when it returns. */
export function refusePromise(value: unknown): string | undefined {
  if (!isPromise(value)) return undefined;
  // That it is there at all is the error, so its own end is of no interest.
  value.catch(() => {});
  return NO_PROMISE;
}

/** What a function has thrown, in a message. */
export function summary(thrown: unknown): string {
  try {
    return thrown instanceof Error ? String(thrown) : shown(thrown);
  } catch {
    // Its `toString` belongs to the application and may fail as well.
    return "something that cannot be shown";
  }
}

/** A value for a message. */
export function shown(value: unknown): string {
  let text: string;
  try {
    text = typeof value === "string"
      ? JSON.stringify(value)
      : inspect(value, { depth: 1, breakLength: Infinity, compact: true });
  } catch {
    // An object may say how it is shown, which may fail.
    text = typeof value;
  }
  return text.length <= 60 ? text : `${text.slice(0, 57)}...`;
}

/**
 * A value for a message that must not show it, as it may be what the user has typed or pasted:
 * its type, unless a value of that type can hold no text.
 */
export function kindOf(value: unknown): string {
  if (Array.isArray(value)) return "an array";
  switch (typeof value) {
    case "string":
      return "a string";
    case "function":
      return "a function";
    case "symbol":
      return "a symbol";
    case "object":
      return value === null ? "null" : `an object${classOf(value as object)}`;
    default:
      return shown(value);
  }
}

/** Its name comes from a program and not from a user. */
function classOf(value: object): string {
  try {
    const name: unknown = value.constructor.name;
    return typeof name === "string" && name !== "Object" ? ` of the class ${name}` : "";
  } catch {
    return "";
  }
}

/** Prints an error, for one that nobody handles. */
export function show(error: NativaneError): void {
  tell(error.message, error.cause);
}

/** Prints something for the developer. */
export function tell(message: string, cause?: unknown): void {
  let details = "";
  try {
    if (cause !== undefined) details = `${inspect(cause)}\n`;
  } catch {
    // An object may say how it is shown, which may fail. The message has what there is.
  }
  process.stderr.write(`nativane: ${message}\n${details}`);
}
