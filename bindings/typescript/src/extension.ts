// What the binding of an extension is made with: a library of its own in C that makes a widget,
// whose handle is a class of its own and is used like those of Nativane.
//
// `nativane-bindgen` writes such a binding from the description of the extension, so an
// application needs nothing of this module. It looks like this, for the functions in
// `acme_gauge.h`:
//
//   export const library_ = new Library({ module: import.meta.url, package: "@acme/gauge",
//     name: "acme_gauge", version: [1, 0], ffi });
//
//   export class Gauge extends Extension {
//     constructor(ui: Ui) {
//       super(ui, library_, "gauge");
//     }
//
//     level(value: Property<number>): this {
//       return this._set("level", "level", number, value);
//     }
//   }
//
// `_on` is for an event, `_hear` for one that only the package hears, at once, and `_invoke` for
// a call. In the constructor, `_valueForAgent`, `_edits` and `_parts` are for what agents do and
// for events that tell of a property, and `_heard` is for a library that learns when the
// application has handled an event. `_ask` is for a call that returns something, and `_show` for
// a `Drawing`, whose subclasses have a method for each shape.
//
// What is written by hand on top of that runs a function of the application with `Computed`, and
// names what is wrong with a method of its own with `Call` and `report`.
//
// The C functions are called through an `Ffi`, which the package of the extension implements, so
// that this module knows of no package that does it.

import { existsSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { threadId } from "node:worker_threads";

import type { Application } from "./application.ts";
import {
  addBinding,
  Call,
  Given,
  NativaneError,
  refusePromise,
  tell,
} from "./errors.ts";
import { HostProperties } from "./generated.ts";
import { type Part, partsOf } from "./host.ts";
import { native } from "./native.ts";
import { childMark, isFunction, type Property } from "./node.ts";
import { packageFor } from "./platforms.ts";
import { type Cell, type Computation, Signal } from "./signal.ts";
import type { UiBase } from "./ui.ts";
import { oneOf, Refused, textOf } from "./values.ts";

export { Call };

// ---- What the package of an extension calls C with ----

/**
 * A parameter of C. A `"text"` is a string in JavaScript and two parameters in C, its UTF-8 and
 * the length of that in bytes, and `"numbers"` are a `Float64Array`, whose address and count C
 * gets. `"i32*"` and `"f64*"` are for what C returns, an array with one place. An address is a
 * `bigint`, 0 for `NULL`, and a size a `number`.
 */
export type ForeignType =
  | "i32"
  | "u32"
  | "f64"
  | "address"
  | "size"
  | "text"
  | "numbers"
  | "i32*"
  | "f64*";

/** What a function of C returns. A `"text"` ends with a byte 0. */
export type ForeignResult = "void" | "i32" | "u32" | "f64" | "address" | "text";

/** A function of a library. */
export type ForeignFunction = (
  ...values: (number | bigint | string | Float64Array | Int32Array)[]
) => unknown;

/** A loaded library. */
export interface ForeignLibrary {
  /** The function of this name, or nothing if the library has none. */
  function(
    name: string,
    result: ForeignResult,
    parameters: readonly ForeignType[],
  ): ForeignFunction | undefined;
}

/** A function of JavaScript that C can call. */
export interface ForeignCallback {
  /** What C is given. */
  readonly address: bigint;
  /** C must not call it any more. */
  release(): void;
}

/** How C is called. */
export interface Ffi {
  /** Loads the library in this file. Throws if that fails, with why. */
  open(path: string): ForeignLibrary;
  /**
   * Makes a function that C can call with parameters of these types, until it is released. What
   * calls it on another thread than this one waits until this one has run it.
   */
  callback(
    result: "void" | "i32",
    parameters: readonly ForeignType[],
    function_: (...values: never[]) => number | void,
  ): ForeignCallback;
  /** The text of so many bytes of UTF-8 at an address. */
  text(address: bigint, length: number): string;
}

// ---- What the library has the number of ----

/** What the user data of a callback stands for. */
interface Entry {
  post?(value: unknown): void;
  part?(part: Part): void;
}

// A callback of C is one for each type and stays, and its user data is a number here. So the
// library can call at any time, also after the instance is freed, and finds nothing then.
const entries = new Map<bigint, Entry>();
// Every thread has its own numbers, as the library of an extension is one for all of them.
let last = BigInt(threadId) << 40n;

function hold(entry: Entry): bigint {
  last += 1n;
  entries.set(last, entry);
  return last;
}

/** @internal How many numbers the libraries of extensions hold, for tests. */
export function held(): number {
  return entries.size;
}

type Trampoline = "none" | "i32" | "f64" | "text" | "part";

const TRAMPOLINES: Record<Trampoline, readonly ForeignType[]> = {
  none: ["address"],
  i32: ["address", "i32"],
  f64: ["address", "f64"],
  text: ["address", "address", "size"],
  part: ["address", "address", "size", "address", "size", "f64", "f64", "f64", "f64"],
};

/** What a callback of this type does. Nothing of it reaches the library as an exception. */
function trampoline(ffi: Ffi, type: Trampoline): (...values: never[]) => void {
  const run = (data: bigint, ...given: unknown[]): void => {
    const entry = entries.get(data);
    if (entry === undefined) return;
    if (type === "part") {
      const [name, nameLength, text, textLength, x, y, width, height] = given as [
        bigint, number, bigint, number, number, number, number, number,
      ];
      entry.part?.({
        name: ffi.text(name, nameLength),
        text: ffi.text(text, textLength),
        frame: { x, y, width, height },
      });
    } else if (type === "text") {
      const [address, length] = given as [bigint, number];
      entry.post?.(ffi.text(address, length));
    } else {
      entry.post?.(given[0]);
    }
  };
  return (...values: unknown[]) => {
    try {
      run(...(values as [bigint, ...unknown[]]));
    } catch (thrown) {
      tell("the binding of an extension has failed:", thrown);
    }
  };
}

// ---- The library ----

/** Why there is no instance. */
class Failed extends Error {}

/** What a function that the library does not have returns: an error. */
const ABSENT = { void: undefined, i32: -1, u32: 0, f64: 0, address: 0n, text: "" };

/**
 * The shared library of an extension. It is loaded when the first node is made, so importing the
 * binding needs no library.
 *
 * It is in `lib/<platform>/` of the package, beside the directory of the module, with the
 * platforms named as the packages of Nativane are, such as `linux-x64`. The variable of the
 * environment `<NAME>_LIBRARY` can name another file.
 */
export class Library {
  /** The name of the library, the prefix of its functions. */
  readonly name: string;
  /**
   * What to install if the system lacks a library that this one needs, by a part of the name of
   * that library as the loader of the system says it. The package of an extension fills it.
   */
  missing: Record<string, string> = {};
  readonly #module: string;
  readonly #package: string;
  readonly #version: readonly [number, number];
  readonly #ffi: Ffi;
  #loaded: ForeignLibrary | undefined;
  readonly #functions = new Map<string, ForeignFunction>();
  readonly #callbacks = new Map<Trampoline, ForeignCallback>();
  /** What the last function that was called lacks, if the library has none of its name. */
  #absent: string | undefined;

  constructor(of: {
    /** The `import.meta.url` of the binding, whose frames no error names. */
    module: string;
    /** The name of the package on npm. */
    package: string;
    name: string;
    /** What the binding needs. */
    version: readonly [major: number, minor: number];
    ffi: Ffi;
  }) {
    addBinding(of.module);
    this.#module = of.module;
    this.#package = of.package;
    this.name = of.name;
    this.#version = of.version;
    this.#ffi = of.ffi;
  }

  /** The function of this name after the prefix. */
  function(
    name: string,
    result: ForeignResult,
    parameters: readonly ForeignType[],
  ): ForeignFunction {
    let found = this.#functions.get(name);
    if (found === undefined) {
      const full = `${this.name}_${name}`;
      const real = this.#load().function(full, result, parameters);
      found = (...values) => {
        this.#absent = real === undefined
          ? `the library ${this.name} has no function ${full}`
          : undefined;
        return real === undefined ? ABSENT[result] : real(...values);
      };
      this.#functions.set(name, found);
    }
    return found;
  }

  lastError(): string {
    return this.#absent ?? String(this.function("last_error", "text", [])());
  }

  /** What C is given for a callback of this type. */
  callback(type: Trampoline): bigint {
    let found = this.#callbacks.get(type);
    if (found === undefined) {
      const run = trampoline(this.#ffi, type);
      found = this.#ffi.callback("void", TRAMPOLINES[type], run);
      this.#callbacks.set(type, found);
    }
    return found.address;
  }

  #load(): ForeignLibrary {
    if (this.#loaded !== undefined) return this.#loaded;
    const variable = `${this.name.toUpperCase()}_LIBRARY`;
    const advice = `The variable ${variable} can name the file`;
    const path = process.env[variable] || this.#bundled(advice);
    const cannot = (error: string): Failed => {
      // The loader does not say which file it was asked for.
      const why = `${path}: ${error}`;
      let message = `the library ${this.name} of the package ${this.#package} cannot be ` +
        `loaded: ${why}. ${advice}`;
      const missing = Object.entries(this.missing).find(([file]) => why.includes(file));
      if (missing !== undefined) message += `. ${missing[1]}`;
      return new Failed(message);
    };
    let loaded: ForeignLibrary;
    let versionOf: ForeignFunction | undefined;
    try {
      loaded = this.#ffi.open(path);
      // koffi closes it when Node takes its environment down, and then its threads would run
      // without their code, as those of WebKit do until the process ends.
      native.keepLibrary(path);
      versionOf = loaded.function(`${this.name}_version`, "u32", []);
    } catch (error) {
      throw cannot(error instanceof Error ? error.message : String(error));
    }
    if (versionOf === undefined) throw cannot(`it has no function ${this.name}_version`);
    const version = versionOf() as number;
    const major = version >>> 16;
    const minor = version & 0xffff;
    const [needsMajor, needsMinor] = this.#version;
    // Before 1.0 nothing is promised, as in the C ABI.
    const isServed = major === needsMajor && minor >= needsMinor &&
      (major > 0 || minor === needsMinor);
    if (!isServed) {
      throw new Failed(
        `the library of the package ${this.#package} has the version ${major}.${minor}, and ` +
          `this needs ${needsMajor}.${needsMinor}`,
      );
    }
    this.#loaded = loaded;
    return loaded;
  }

  /** The file that the package has for this platform. */
  #bundled(advice: string): string {
    const platform = packageFor(process.platform, process.arch)?.replace("@nativane/", "");
    const none = `the package ${this.#package} has no library ${this.name} for`;
    if (platform === undefined) {
      throw new Failed(`${none} ${process.platform} on ${process.arch}. ${advice}`);
    }
    const file = process.platform === "win32"
      ? `${this.name}.dll`
      : `lib${this.name}.${process.platform === "darwin" ? "dylib" : "so"}`;
    // The module is in `src` or `dist` of the package.
    const path = fileURLToPath(new URL(`../lib/${platform}/${file}`, this.#module));
    if (!existsSync(path)) {
      throw new Failed(`${none} ${platform}: there is no ${path}. ${advice}`);
    }
    return path;
  }
}

// ---- The types of the values ----

/** How a value of one type goes to the library of an extension and comes from it. */
export interface Foreign<T> {
  /** The type in C of a parameter. */
  readonly parameter: "i32" | "f64" | "text";
  /** What the function gets. Throws with what would be right. */
  argument(value: unknown): number | string;
  /** The value of what the library tells, or nothing if the binding does not know it. */
  value(told: unknown): T | undefined;
  /** What an agent reads for it. */
  text(told: unknown): string;
  /** What a call returns after an error. */
  readonly zero: T;
}

/**
 * So many digits of a positive number, rounded as C does it, and the power of ten of the first.
 * JavaScript rounds what is halfway between two up, and C to the even one.
 */
function rounded(value: number, precision: number): [digits: string, power: number] {
  const split = (text: string): [string, number] => {
    const [mantissa, power] = text.split("e") as [string, string];
    return [mantissa.replace(".", ""), Number(power)];
  };
  // With so many more digits than a number has apart from its neighbours, it is exact enough to
  // tell what is halfway.
  const [exact, power] = split(value.toExponential(100));
  const isHalfway = /^50*$/.test(exact.slice(precision));
  if (isHalfway && Number(exact[precision - 1]) % 2 === 0) return [exact.slice(0, precision), power];
  return split(value.toExponential(precision - 1));
}

/** A number as C and most languages write it: `%.15g`, and more digits if it needs them. */
function digits(value: number): string {
  if (Number.isNaN(value)) return "nan";
  if (value < 0 || Object.is(value, -0)) return `-${digits(-value)}`;
  if (value === Infinity) return "inf";
  if (value === 0) return "0";
  const written = (precision: number): string => {
    const [all, power] = rounded(value, precision);
    const point = (whole: string, fraction: string) =>
      `${whole}.${fraction}`.replace(/\.?0*$/, "");
    if (power >= precision || power < -4) {
      const exponent = String(Math.abs(power)).padStart(2, "0");
      return `${point(all.slice(0, 1), all.slice(1))}e${power < 0 ? "-" : "+"}${exponent}`;
    }
    if (power < 0) return point("0", "0".repeat(-power - 1) + all);
    return point(all.slice(0, power + 1), all.slice(power + 1));
  };
  for (const precision of [15, 16]) {
    const text = written(precision);
    if (Number(text) === value) return text;
  }
  return written(17);
}

export const number: Foreign<number> = {
  parameter: "f64",
  argument: (value) => {
    if (typeof value !== "number") throw new Refused("a number");
    return value;
  },
  value: (told) => told as number,
  text: (told) => digits(told as number),
  zero: 0,
};

export const boolean: Foreign<boolean> = {
  parameter: "i32",
  argument: (value) => {
    if (typeof value !== "boolean") throw new Refused("a boolean");
    return Number(value);
  },
  value: (told) => told !== 0,
  text: (told) => String(told !== 0),
  zero: false,
};

export const text: Foreign<string> = {
  parameter: "text",
  argument: textOf,
  value: (told) => told as string,
  text: (told) => told as string,
  zero: "",
};

/** An enum, with the number that each value has in the header of the library. */
export function enumeration<T extends string>(
  codes: Readonly<Record<T, number>>,
): Foreign<T> {
  const type = oneOf(codes);
  const names = new Map(Object.entries<number>(codes).map(([name, code]) => [code, name as T]));
  return {
    parameter: "i32",
    argument: (value) => type.arguments(value as T)[0],
    value: (told) => names.get(told as number),
    // As the description has it, which is the same in every language. A newer library may tell
    // of a value that the binding does not know.
    text: (told) => names.get(told as number)?.replaceAll("-", "_") ?? String(told),
    zero: names.values().next().value as T,
  };
}

// ---- The instance ----

/** What is known of a property. */
class Tracked {
  readonly name: string;
  /** How many events wait that tell of a change of it. */
  queued = 0;
  /** Whether the handler of such an event runs. */
  isHandled = false;
  /**
   * What the last event said that the widget has, until it is given something else. Nothing
   * is no value.
   */
  has: unknown;
  /** The effect with which it follows a signal, what that does, and the effect that did it
   * once more after the last event. */
  follows = 0n;
  show: (() => void) | undefined;
  again = 0n;
  /** Gives the widget a value that was held back while events waited. */
  waits: (() => void) | undefined;

  constructor(name: string) {
    this.name = name;
  }
}

/** One event, whose function the library of the extension is given once. */
class Slot implements Entry {
  readonly instance: Instance;
  /** The method that sets the handler. */
  readonly method: string;
  readonly type: Foreign<unknown> | null;
  /** The property that the event tells of. */
  property: Tracked | undefined;
  handler: Given | undefined;
  /** Tells the library that an event was handled, if it asks for that. */
  heard: (() => void) | undefined;

  constructor(instance: Instance, method: string, type: Foreign<unknown> | null) {
    this.instance = instance;
    this.method = method;
    this.type = type;
  }

  /** Called by the library, which may not be called before this returns. */
  post(told: unknown): void {
    if (this.instance.hasEnded) return;
    if (this.property !== undefined) this.property.queued += 1;
    this.instance.post(() => this.#run(told));
  }

  #run(told: unknown): void {
    const { instance } = this;
    const tracked = this.property;
    if (instance.hasEnded) return;
    if (tracked !== undefined) {
      tracked.queued -= 1;
      tracked.isHandled = true;
    }
    try {
      if (tracked !== undefined) {
        tracked.has = told;
        instance.tellValue(tracked, this.type, told);
      }
      this.tell(told);
    } finally {
      try {
        if (tracked !== undefined) {
          tracked.isHandled = false;
          if (tracked.queued === 0 && !instance.hasEnded) instance.compare(tracked);
        }
      } finally {
        // The turn settles all that this has caused, and what is posted in it has the next one.
        if (this.heard !== undefined && !instance.hasEnded) instance.post(this.heard);
      }
    }
  }

  protected tell(told: unknown): void {
    // That of now, also if it sets another one while it runs.
    const handler = this.handler;
    const value = this.type?.value(told);
    if (this.type !== null && value === undefined) {
      this.#unknown(told, handler);
    } else if (handler !== undefined) {
      this.run(handler, this.type === null ? [] : [value]);
    }
  }

  protected run(handler: Given, values: unknown[]): void {
    this.instance.app.react(handler, ...(values as never[]));
  }

  /**
   * A newer library has told of a value of an enum that there is none of. The error is one of
   * the handler that would have heard it, or else of the line that has made the node.
   */
  #unknown(told: unknown, handler: Given | undefined): void {
    const { app, made, name } = this.instance;
    const message = `the library tells the value ${told}, which this binding does not know`;
    app.report(
      handler === undefined
        ? new NativaneError(`${name}.${this.method}`, message, made.place)
        : handler.call.error(message),
    );
  }
}

/**
 * The slot of an internal event, whose function runs at once, within the library. It only
 * computes, as that given to `map`.
 */
class Hearing extends Slot {
  #isRunning = false;

  override post(told: unknown): void {
    const { instance } = this;
    // Never within itself, whatever the library does.
    if (instance.hasEnded || this.#isRunning || this.handler === undefined) return;
    this.#isRunning = true;
    instance.hearing += 1;
    instance.app.computing += 1;
    try {
      this.tell(told);
    } finally {
      instance.app.computing -= 1;
      this.#isRunning = false;
      instance.hearing -= 1;
      if (instance.hasEnded && instance.hearing === 0) instance.freeLater();
    }
  }

  protected override run(handler: Given, values: unknown[]): void {
    const { app } = this.instance;
    try {
      const wrong = refusePromise(handler.runGiven(...(values as never[])));
      if (wrong !== undefined) app.report(handler.call.error(wrong));
    } catch (thrown) {
      app.failed(handler.call, thrown);
    }
  }
}

/** The instances of this thread whose nodes have ended within an internal event. */
const ended: Instance[] = [];

function freeEnded(): void {
  for (const instance of ended.splice(0)) instance.free();
}

/** An instance of the library, with what the binding keeps for it. The node owns it. */
class Instance {
  readonly app: Application;
  readonly node: bigint;
  /** The call that has made it. */
  readonly made: Call;
  readonly library: Library;
  /** The class of the handle, and the kind as its functions have it. */
  readonly name: string;
  readonly kind: string;
  readonly handle: bigint;
  /** The property that is the value for an agent. */
  value: string | undefined;
  /** The node is gone, and so is the instance. */
  hasEnded = false;
  /** How many internal events of it run, during which it is not freed. */
  hearing = 0;
  #isFreed = false;
  readonly properties = new Map<string, Tracked>();
  readonly slots = new Map<string, Slot>();
  /** The numbers of the slots that the library has. */
  readonly #numbers: bigint[] = [];

  constructor(
    app: Application,
    node: bigint,
    made: Call,
    library: Library,
    name: string,
    kind: string,
    handle: bigint,
  ) {
    this.app = app;
    this.node = node;
    this.made = made;
    this.library = library;
    this.name = name;
    this.kind = kind;
    this.handle = handle;
  }

  function(
    name: string,
    result: ForeignResult,
    parameters: readonly ForeignType[],
  ): ForeignFunction {
    return this.library.function(`${this.kind}_${name}`, result, ["address", ...parameters]);
  }

  /** Runs something in a turn that comes, among what `ui.post` is given. */
  post(task: () => void): void {
    if (this.app.isOver) return;
    native.appPost(this.app.handle, () => {
      try {
        task();
      } catch (thrown) {
        this.app.failed(this.made, thrown);
      }
    });
  }

  /** The node has ended. */
  release(): void {
    this.hasEnded = true;
    // Else `Hearing.post` has it freed once the library is through with it.
    if (this.hearing === 0) this.free();
  }

  /**
   * Frees it in a turn that comes, or else when the application ends, or if it has, when the
   * next extension of this thread is made. The library has called an internal event and goes
   * on with the instance when that has returned.
   */
  freeLater(): void {
    ended.push(this);
    if (this.app.isOver) return;
    this.app.atEnd.add(freeEnded);
    this.post(freeEnded);
  }

  free(): void {
    if (this.#isFreed) return;
    this.#isFreed = true;
    this.function("free", "void", [])(this.handle);
    // What the library was given works until this has returned.
    for (const number of this.#numbers.splice(0)) entries.delete(number);
    this.slots.clear();
    this.properties.clear();
  }

  /** Reports the error of a call of the library, if it is one. */
  succeeds(status: unknown, call: Call): boolean {
    if ((status as number) >= 0) return true;
    this.app.report(call.error(this.library.lastError()));
    return false;
  }

  property(name: string): Tracked {
    let found = this.properties.get(name);
    if (found === undefined) this.properties.set(name, found = new Tracked(name));
    return found;
  }

  tellValue(tracked: Tracked, type: Foreign<unknown> | null, told: unknown): void {
    if (tracked.name !== this.value || type === null) return;
    if (native.nativeHostSetValue(this.node, type.text(told)) !== 0) this.app.refused(this.made);
  }

  /** Gives the widget a value, and says whether that is done or will be. */
  give(tracked: Tracked, type: Foreign<unknown>, argument: number | string, call: Call): boolean {
    // The widget has something newer, and the last event of it compares.
    if (tracked.queued > 0 || tracked.has === argument) return true;
    const set = this.function(`set_${tracked.name}`, "i32", [type.parameter]);
    const status = set(this.handle, argument);
    if (!this.succeeds(status, call)) return false;
    // The status of a library whose widget has understood the value and keeps what it shows:
    // it has what the last event said, and an agent reads that already.
    if (status === 1) return true;
    tracked.has = undefined;
    this.tellValue(tracked, type, argument);
    return true;
  }

  /** Has a function run in the next turn and then whenever a signal changes. 0 if that fails. */
  effect(signals: readonly bigint[], call: Call, run: () => void): bigint {
    const made = native.effectNew(this.node, signals, () => {
      try {
        run();
      } catch (thrown) {
        this.app.failed(call, thrown);
      }
    });
    if (made === 0n) this.app.refused(call);
    return made;
  }

  /** Takes away what a property follows or waits for. */
  end(tracked: Tracked): void {
    const { again, follows } = tracked;
    tracked.again = tracked.follows = 0n;
    tracked.show = tracked.waits = undefined;
    this.#releaseEffect(again);
    this.#releaseEffect(follows);
  }

  #releaseEffect(effect: bigint): void {
    if (effect !== 0n && native.effectRelease(effect) !== 0) this.app.refused(this.made);
  }

  /**
   * Gives what has waited for the events, and has a property that follows a signal look at it
   * again, after all that the handler of the last event has caused: the signal may say
   * something else than the widget.
   */
  compare(tracked: Tracked): void {
    const { waits } = tracked;
    tracked.waits = undefined;
    waits?.();
    if (tracked.follows === 0n || tracked.show === undefined) return;
    const before = tracked.again;
    tracked.again = this.effect([], this.made, tracked.show);
    this.#releaseEffect(before);
  }

  /** The slot of an event, which the library is given a function for if it is new. */
  slot(
    method: string,
    function_: string,
    type: Foreign<unknown> | null,
    call: Call,
    of: typeof Slot = Slot,
  ): Slot | undefined {
    const found = this.slots.get(function_);
    if (found !== undefined) return found;
    const slot = new of(this, method, type);
    const kind = type === null ? "none" : type.parameter;
    const give = this.function(function_, "i32", ["address", "address"]);
    const number = hold(slot);
    // Before the call, as the library may call at once.
    this.slots.set(function_, slot);
    this.#numbers.push(number);
    if (this.succeeds(give(this.handle, this.library.callback(kind), number), call)) return slot;
    this.slots.delete(function_);
    entries.delete(number);
    return undefined;
  }

  /** Has the library do what an agent does. */
  act(function_: string, text: string, call: Call): void {
    if (this.hasEnded) return;
    const act = this.function(function_, "i32", ["text"]);
    this.succeeds(act(this.handle, text), call);
  }

  parts(): Part[] {
    const found: Part[] = [];
    if (this.hasEnded) return found;
    const tell = this.function("parts", "i32", ["address", "address"]);
    const number = hold({ part: (part) => found.push(part) });
    try {
      this.succeeds(tell(this.handle, this.library.callback("part"), number), this.made);
    } finally {
      entries.delete(number);
    }
    return found;
  }
}

/** The node and the instance of a new handle. */
function create(
  app: Application,
  name: string,
  library: Library,
  kind: string,
): { node: bigint; instance: Instance } | undefined {
  if (app.isOver) return undefined;
  // Those that no application is left for.
  freeEnded();
  const call = new Call(`${name}.new`);
  const node = native.nativeHostNew(app.handle);
  if (node === 0n) {
    app.refused(call);
    return undefined;
  }
  let instance: Instance | undefined;
  try {
    instance = fill(app, node, call, name, library, kind);
  } catch (error) {
    if (!(error instanceof Failed)) throw error;
    app.report(call.error(error.message));
  }
  if (instance !== undefined) return { node, instance };
  native.nodeDestroy(node);
  return undefined;
}

// `NVA_ERROR_CAPABILITY`.
const ERROR_CAPABILITY = -11;

function fill(
  app: Application,
  node: bigint,
  call: Call,
  name: string,
  library: Library,
  kind: string,
): Instance | undefined {
  const handle = library.function(`${kind}_new`, "address", [])() as bigint;
  if (handle === 0n) throw new Failed(library.lastError());
  const instance = new Instance(app, node, call, library, name, kind, handle);
  const widget = instance.function("widget", "address", [])(handle) as bigint;
  // Without a screen there is nothing to show the widget in, and a stand-in has none.
  if (widget !== 0n) {
    const status = native.nativeHostSetContent(node, widget);
    if (status !== undefined && status !== 0 && status !== ERROR_CAPABILITY) {
      app.refused(call);
      instance.release();
      return undefined;
    }
  }
  if (native.nativeHostSetKindName(node, name) !== 0) {
    app.refused(call);
    instance.release();
    return undefined;
  }
  // The instance ends with the node. If the library refuses, it has ended at once.
  if (native.nodeOnEnd(node, () => instance.release()) === 0n) {
    app.refused(call);
    return undefined;
  }
  return instance;
}

// ---- What the package adds to it ----

/**
 * A function of the application that computes something from the value of a signal, such as a
 * drawing, at times that the extension chooses. It gets what `run` is given, and then the value.
 *
 * What holds for the function of `Signal.map` holds for it: it is an error if it reads another
 * state or signal, at the line that has made this, or sets a state, or returns a promise. What
 * it throws is an error there too.
 *
 * `kind` and `method` are those that such errors name. Something else than a signal and a
 * function is an error as well, and then `signal` is `undefined`.
 */
export class Computed<T> implements Computation {
  readonly given: Given;
  readonly signal: Signal<T> | undefined;
  /** Whether the function has read something that is no input. */
  isTold = false;
  readonly inputs: readonly bigint[] = [];
  readonly #app: Application;
  #seen: number | undefined;

  constructor(
    ui: UiBase,
    kind: string,
    method: string,
    signal: Signal<T>,
    function_: (...values: never[]) => unknown,
  ) {
    const app = this.#app = ui.app_;
    const call = new Call(`${kind}.${method}`);
    this.given = new Given(call, function_);
    // Else the node could not be made either, which was reported.
    if (app.isOver) return;
    if (!(signal instanceof Signal)) {
      app.report(call.error(`takes a signal, not ${app.shown(signal)}`));
    } else if (isFunction(app, call, function_)) {
      this.signal = signal;
      this.inputs = [signal.handle_];
    }
  }

  /** Whether the signal has another value than when this was run last, or it never was. */
  get isOutdated(): boolean {
    const version = this.#present();
    return version !== undefined && version !== this.#seen;
  }

  /**
   * Runs the function. Whether it has come to its end: it does not without a value, as the
   * signal could not be computed, nor if it throws.
   */
  run(...before: unknown[]): boolean {
    const version = this.#seen = this.#present();
    if (this.signal === undefined || version === undefined) return false;
    const app = this.#app;
    const value = (this.signal.cell_ as Cell<T>).value as T;
    const depth = app.computations.length;
    app.computing += 1;
    try {
      app.computations.push(this);
      const wrong = refusePromise(this.given.runGiven(...([...before, value] as never[])));
      if (wrong !== undefined) app.report(this.given.call.error(wrong));
      return wrong === undefined;
    } catch (thrown) {
      app.failed(this.given.call, thrown);
      return false;
    } finally {
      app.computations.length = depth;
      app.computing -= 1;
    }
  }

  /** Reports what is wrong with what the function does, at the line that has made this. */
  complain(message: string): void {
    this.#app.report(this.given.call.error(message));
  }

  /** The number of the present value, or nothing without one. */
  #present(): number | undefined {
    const { signal } = this;
    if (signal === undefined) return undefined;
    // One that depends on a state that has just been set is computed now.
    if (signal.handle_ !== 0n && !this.#app.isOver) native.signalRefresh(signal.handle_);
    return signal.cell_.hasValue ? signal.cell_.version : undefined;
  }
}

/**
 * Reports what the application does wrong with something of an extension that is no property,
 * event or call of a node, as with the pen of a drawing. `call` is made within the method,
 * `new Call("Pen.rect")`, and keeps the line of the application.
 */
export function report(ui: UiBase, call: Call, message: string): void {
  ui.app_.report(call.error(message));
}

/**
 * What an extension shows, as its library takes it in one call: a list of numbers, and the
 * texts one after the other.
 */
export class Drawing {
  /** @internal */
  _numbers: number[] = [];
  /** @internal */
  _text = "";

  /** @internal How many bytes a text has that the drawing takes. */
  protected _length(text: string): number {
    return Buffer.byteLength(this.#taken(text, textOf));
  }

  /** @internal The number of a value of an enum. */
  protected _code<T>(type: Foreign<T>, value: T): number {
    return this.#taken(value, type.argument) as number;
  }

  /** What is wrong is thrown, as nobody else would learn of it. */
  #taken<T, U>(value: T, argument: (value: T) => U): U {
    try {
      return argument(value);
    } catch (refused) {
      throw new TypeError(`a drawing takes ${(refused as Refused).message}`, { cause: refused });
    }
  }
}

type Argument = readonly [type: Foreign<unknown>, value: unknown];
type Values<R extends readonly Foreign<unknown>[]> = {
  [I in keyof R]: R[I] extends Foreign<infer T> ? T : never;
};

/**
 * The base of the handle of an extension. It has what every `NativeHost` has, and the instance
 * of the library is freed when its node ends, whatever ends that.
 *
 * The methods for the generated code report an error with the name of the class, the method
 * that they are given and the line of the application.
 */
export abstract class Extension extends HostProperties {
  declare readonly [childMark]: true;

  readonly #instance: Instance | undefined;

  /**
   * Makes the node and the instance. `kind` is that of the functions of the library. An error is
   * one of the method `new`, and the handle can be used without another one.
   */
  constructor(ui: UiBase, library: Library, kind: string) {
    const made = create(ui.app_, new.target.name, library, kind);
    super(ui.app_, made?.node ?? 0n);
    this.#instance = made?.instance;
  }

  /** The instance, unless the node has ended, which is reported. */
  #reach(method: string): Instance | undefined {
    if (!this.isOpen_) return undefined;
    // It has the name already, so this only asks.
    if (native.nativeHostSetKindName(this.handle_, this.constructor.name) !== 0) {
      this.app_.refused(new Call(this.method_(method)));
      return undefined;
    }
    return this.#instance;
  }

  /**
   * Makes this property the value for an agent, and has `enter` do what the user does to choose
   * another one.
   */
  protected _valueForAgent(name: string): void {
    const instance = this.#instance;
    if (instance === undefined) return;
    instance.value = name;
    const call = new Call(this.method_("enter"));
    const enter = (text: string) => instance.act("enter", text, call);
    if (native.nativeHostOnSetValue(this.handle_, enter) !== 0) this.app_.refused(call);
  }

  /**
   * Has this event tell of the changes of the property that the widget shows already. While one
   * of them waits for its turn, the widget is not given the value of a signal, which would be
   * older than what the user sees.
   */
  protected _edits(
    name: string,
    method: string,
    function_: string,
    type: Foreign<unknown>,
  ): void {
    const instance = this.#instance;
    const slot = instance?.slot(method, function_, type, instance.made);
    if (instance !== undefined && slot !== undefined) slot.property = instance.property(name);
  }

  /**
   * Has the library learn, by its function `name`, when the application has handled this event:
   * once for each, in their order, in the turn after that of the handler. So all that the
   * handler has caused is done, and the widget has the value of a signal that says something
   * else than the event. A handler that is `async` has handled it when it has returned. It does
   * not learn of it once the node has ended.
   */
  protected _heard(
    method: string,
    function_: string,
    type: Foreign<unknown> | null,
    name: string,
  ): void {
    const instance = this.#instance;
    const slot = instance?.slot(method, function_, type, instance.made);
    if (instance === undefined || slot === undefined) return;
    const heard = instance.function(name, "i32", []);
    const call = new Call(this.method_(name));
    slot.heard = () => {
      if (!instance.hasEnded) instance.succeeds(heard(instance.handle), call);
    };
  }

  /** Has an agent know the parts of the widget, and click them. */
  protected _parts(): void {
    const instance = this.#instance;
    if (instance === undefined) return;
    const parts = partsOf(this.app_, new Given(instance.made, () => instance.parts()));
    if (native.nativeHostSetParts(this.handle_, parts) !== 0) this.app_.refused(instance.made);
    const call = new Call(this.method_("click_part"));
    const click = (name: string) => instance.act("click_part", name, call);
    if (native.nativeHostOnClickPart(this.handle_, click) !== 0) this.app_.refused(call);
  }

  /**
   * Sets a property to a value at once, or has it follow a signal, in place of what it was given
   * before. While an event waits that tells of a change of it, a value waits too, and is
   * dropped if the handler of an older one has given it.
   */
  protected _set<T>(method: string, name: string, type: Foreign<T>, value: Property<T>): this {
    const instance = this.#reach(method);
    if (instance === undefined) return this;
    const call = new Call(this.method_(method));
    const tracked = instance.property(name);
    const what = `property "${method}"`;
    if (value instanceof Signal) {
      this.#follow(instance, tracked, type, value, call, what);
      return this;
    }
    const argument = this.#argument(type, value, call, what);
    if (argument === undefined) return this;
    if (tracked.queued > 0 && !tracked.isHandled) {
      tracked.waits = () => {
        // One that the library refuses changes nothing, so the signal is still followed.
        if (instance.give(tracked, type, argument, call)) instance.end(tracked);
      };
    } else if (instance.give(tracked, type, argument, call)) {
      // Also while a handler runs with events waiting: what it says of an edit, the next
      // edit makes out of date, so it is dropped.
      instance.end(tracked);
    }
    return this;
  }

  #follow<T>(
    instance: Instance,
    tracked: Tracked,
    type: Foreign<T>,
    signal: Signal<T>,
    call: Call,
    what: string,
  ): void {
    // The value and not the signal, so that the signal can be released (see signal.ts).
    const cell = signal.cell_;
    const show = () => {
      if (instance.hasEnded || !cell.hasValue) return;
      const argument = this.#argument(type, cell.value, call, what);
      if (argument !== undefined) instance.give(tracked, type, argument, call);
    };
    // One that could not be made never changes, but may have a value.
    const signals = signal.handle_ === 0n ? [] : [signal.handle_];
    const follows = instance.effect(signals, call, show);
    if (follows !== 0n) {
      instance.end(tracked);
      tracked.follows = follows;
      tracked.show = show;
    }
  }

  #argument(
    type: Foreign<unknown>,
    value: unknown,
    call: Call,
    what: string,
  ): number | string | undefined {
    try {
      return type.argument(value);
    } catch (refused) {
      if (!(refused instanceof Refused)) throw refused;
      const message = `${what} takes ${refused.message}, not ${this.app_.shown(value)}`;
      this.app_.report(call.error(message));
      return undefined;
    }
  }

  /** The width and the height that the layout has given the node, or nothing if it is gone. */
  protected _computedSize(): readonly [width: number, height: number] | undefined {
    return this.isOpen_ ? native.nodeComputedSize(this.handle_) : undefined;
  }

  /**
   * Sets the handler of an event with a value of this type, or none, in place of the one before.
   * It runs in the turn after the event.
   */
  protected _on(
    method: string,
    function_: string,
    type: Foreign<unknown> | null,
    handler: (value: never) => unknown,
  ): this {
    return this.#handle(method, function_, type, handler, Slot);
  }

  /**
   * Sets the function of an internal event, which only the package of the extension hears. It
   * runs at once, within the call of the library, so it only computes, as that given to `map`.
   */
  protected _hear(
    method: string,
    function_: string,
    type: Foreign<unknown> | null,
    handler: (value: never) => unknown,
  ): this {
    return this.#handle(method, function_, type, handler, Hearing);
  }

  #handle(
    method: string,
    function_: string,
    type: Foreign<unknown> | null,
    handler: (value: never) => unknown,
    of: typeof Slot,
  ): this {
    const instance = this.#reach(method);
    if (instance === undefined) return this;
    const call = new Call(this.method_(method));
    if (!isFunction(this.app_, call, handler)) return this;
    const slot = instance.slot(method, function_, type, call, of);
    if (slot !== undefined) slot.handler = new Given(call, handler);
    return this;
  }

  /** Calls the library at once, each argument with its type. */
  protected _invoke(method: string, function_: string, ...given: Argument[]): this {
    this._ask(method, function_, [], ...given);
    return this;
  }

  /**
   * Calls the library at once, for values of these types, numbers and booleans, which are zero
   * after an error.
   */
  protected _ask<const R extends readonly Foreign<unknown>[]>(
    method: string,
    function_: string,
    returns: R,
    ...given: Argument[]
  ): Values<R> {
    const none = returns.map((type) => type.zero) as Values<R>;
    const instance = this.#reach(method);
    if (instance === undefined) return none;
    const call = new Call(this.method_(method));
    const parameters: ForeignType[] = [];
    const values: (number | string)[] = [];
    for (const [type, value] of given) {
      const argument = this.#argument(type, value, call, "it");
      if (argument === undefined) return none;
      parameters.push(type.parameter);
      values.push(argument);
    }
    const places = returns.map((type) => {
      return type.parameter === "f64" ? new Float64Array(1) : new Int32Array(1);
    });
    parameters.push(...returns.map((type) => type.parameter === "f64" ? "f64*" : "i32*"));
    const run = instance.function(function_, "i32", parameters);
    const status = run(instance.handle, ...values, ...places);
    if (!instance.succeeds(status, call)) return none;
    return returns.map((type, at) => type.value(places[at]![0])) as Values<R>;
  }

  /** Has the library show a drawing. */
  protected _show(drawing: Drawing): this {
    const instance = this.#reach("draw");
    if (instance === undefined) return this;
    const draw = instance.function("draw", "i32", ["numbers", "text"]);
    const status = draw(instance.handle, Float64Array.from(drawing._numbers), drawing._text);
    instance.succeeds(status, new Call(this.method_("draw")));
    return this;
  }
}
