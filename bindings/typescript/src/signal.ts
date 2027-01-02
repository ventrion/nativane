// Signals with values. The library orders the updates, and the values live here.
//
// Who holds what, so that nothing keeps itself through the library, where the garbage
// collector sees nothing (ADR 0012):
//
// - a `Cell` holds the value, and what computes it;
// - the `Signal` that the application has holds the cell and the handle, which is released
//   when it goes;
// - a function that the library has for a property or an effect holds the cell, and never the
//   `Signal`, so the value is computed for as long as somebody reads it;
// - the one that computes a signal is held by its cell alone, and the library has a weak
//   reference to it. The functions that are made in one place share its variables in
//   JavaScript, so the function given to `map` holds the signal that `map` returns as soon as
//   a handler next to it uses that.

import type { Application } from "./application.ts";
import { Call, Given, ONLY_COMPUTES, refusePromise, shown } from "./errors.ts";
import { native } from "./native.ts";

/** The value of a signal. It has none if it could not be computed. */
export class Cell<T> {
  value: T | undefined;
  hasValue = false;
  /** How often it was given a value, for those that ask whether there is a newer one. */
  version = 0;
  /** What computes it, which lives as long as this does. */
  readonly source: Computed | undefined;

  constructor(source?: Computed) {
    this.source = source;
  }

  put(value: T): void {
    this.value = value;
    this.hasValue = true;
    this.version += 1;
  }
}

/** What computes a value, and returns whether that has changed. */
export interface Computed {
  run(): boolean;
}

/** What the library gets for it. Nobody needs the value any more once it is gone. */
export function recompute(computed: Computed): () => boolean {
  const reference = new WeakRef(computed);
  return () => reference.deref()?.run() ?? false;
}

/** Whether a new value leaves things as they are. When in doubt it does not. */
export function isSame(old: unknown, value: unknown): boolean {
  // The application may have changed an object in place.
  return Object.is(old, value) && (value === null || typeof value !== "object");
}

const SIGNAL_NO_INPUT = "this signal is read but is no input: name it with `combine`";
const STATE_NO_INPUT = "this state is read but is no input: name it with `combine`";

const INSPECT = Symbol.for("nodejs.util.inspect.custom");

/**
 * A value that changes over time, to be read and given to properties: a {@link State}, or what
 * `map` and `combine` derive from one.
 *
 * ```ts
 * const name = ui.state("");
 * const isValid = name.map((name) => name !== "");
 * ui.button().text("Save").enabled(isValid).onClick(save);
 * ```
 *
 * A function given to `map` or `combine` computes a value from those it is given, and changes
 * nothing. It runs at once, and again when one of them has changed, and only then. So it is an
 * error if it reads another state, signal or records with `get`: the signal would keep an old
 * value. Name each with `combine`:
 *
 * ```ts
 * const share = amount.combine(people, each).combine(tip, withTip);
 * ```
 *
 * What it throws the first time leaves `map`; later the signal keeps its value, and the error
 * goes to the handler for errors. It cannot be `async`.
 *
 * A value counts as changed unless it is the same number, text, boolean or other value without
 * parts. An object or an array always counts as changed, as nobody knows whether it was.
 *
 * A signal lives as long as a handle, another signal or a property needs it. Once the
 * application has ended, `get` returns the last value.
 */
export class Signal<T> {
  /**
   * The `nva_signal` of the C ABI, for tools and tests. 0 if it could not be made. That was
   * reported, so whatever is done with it is not.
   */
  readonly handle_: bigint;
  /** @internal */
  readonly app_: Application;
  /** @internal */
  readonly cell_: Cell<T>;

  /** @internal */
  constructor(app: Application, handle: bigint, cell: Cell<T>) {
    this.app_ = app;
    this.handle_ = handle;
    this.cell_ = cell;
    if (handle !== 0n) app.signals.register(this, handle);
  }

  /**
   * The current value, also right after a state it depends on was set.
   *
   * In a function that computes another signal it is an error, unless this one is an input of
   * that. Throws if the signal has no value, as it could not be computed.
   */
  get(): T {
    this.app_.reads(this.handle_, SIGNAL_NO_INPUT);
    if (this.handle_ !== 0n && !this.app_.isOver && native.signalRefresh(this.handle_) !== 0) {
      this.app_.refused(new Call("Signal.get"));
    }
    if (!this.cell_.hasValue) {
      throw new Call("Signal.get").error("there is no value, as the signal could not be computed");
    }
    return this.cell_.value as T;
  }

  /** A signal whose value is `compute` of this one's. */
  map<U>(compute: (value: T) => U): Signal<U> {
    return derive(new Call("Signal.map"), compute, [this], isSame);
  }

  /**
   * A signal whose value is `compute` of this one's and another's, which has to belong to the
   * same application.
   */
  combine<B, U>(other: Signal<B>, compute: (value: T, other: B) => U): Signal<U> {
    const call = new Call("Signal.combine");
    if (!(other instanceof Signal)) {
      if (!this.app_.isOver) {
        this.app_.report(call.error(`takes a signal, not ${this.app_.shown(other)}`));
      }
      return new Signal(this.app_, 0n, new Cell<U>());
    }
    return derive(call, compute, [this, other], isSame);
  }

  toString(): string {
    const value = this.cell_.hasValue ? ` ${shown(this.cell_.value)}` : "";
    return `<${this instanceof State ? "State" : "Signal"}${value}>`;
  }

  /** @internal What `console.log` shows, which else would be the whole application. */
  [INSPECT](): string {
    return this.toString();
  }
}

/**
 * A signal whose value the application sets. `ui.state` makes it.
 *
 * ```ts
 * const count = ui.state(0);
 * ui.label().text(count.map((n) => `Count: ${n}`));
 * ui.button().text("Reset").onClick(() => count.set(0));
 * ui.button().text("More").onClick(() => count.update((n) => n + 1));
 * ```
 *
 * It is released when nothing uses it any more. The function that builds a row of a List
 * cannot make one, but gets a signal with the record.
 */
export class State<T> extends Signal<T> {
  /** @internal */
  constructor(app: Application, handle: bigint, value: T) {
    const cell = new Cell<T>();
    cell.put(value);
    super(app, handle, cell);
  }

  /** The current value. */
  override get(): T {
    // There is no reason to ask the library.
    this.app_.reads(this.handle_, STATE_NO_INPUT);
    return this.cell_.value as T;
  }

  /**
   * Changes the value. Properties follow in the next turn. The same value does nothing.
   *
   * An error, which changes nothing, inside a function given to `map` or `combine`.
   */
  set(value: T): void {
    if (this.#isOpen()) this.#replace("State.set", value);
  }

  /**
   * Sets what `change` makes of the present value. It returns the new value, for example of an
   * array:
   *
   * ```ts
   * notes.update((notes) => [...notes, note]);
   * ```
   *
   * What the function throws leaves `update`. It cannot be `async`: wait for the value first,
   * and then call this or `set`.
   */
  update(change: (value: T) => T): void {
    if (!this.#isOpen()) return;
    const app = this.app_;
    if (typeof change !== "function") {
      app.report(new Call("State.update").error(`takes a function, not ${app.shown(change)}`));
      return;
    }
    const value = change(this.cell_.value as T);
    const wrong = refusePromise(value);
    if (wrong === undefined) this.#replace("State.update", value);
    else app.report(new Call("State.update").error(wrong));
  }

  /** Whether the value can be changed. If the state could not be made, that was reported. */
  #isOpen(): boolean {
    return this.handle_ !== 0n && !this.app_.isOver;
  }

  #replace(method: string, value: T): void {
    if (isSame(this.cell_.value, value)) return;
    if (this.app_.computing > 0) {
      // The library knows only of its own callbacks, and not of the functions that make a key
      // or an order of records.
      this.app_.report(new Call(method).error(ONLY_COMPUTES));
      return;
    }
    // The library runs nothing of the application inside this call, so the value may be
    // stored after it.
    if (native.sourceChanged(this.handle_) === 0) this.cell_.put(value);
    else this.app_.refused(new Call(method));
  }
}

/** A function that computes from signals: which it may read, and whether it was told. */
export interface Computation {
  readonly given: Given;
  /** The handles of the signals that it may read. */
  readonly inputs: readonly bigint[];
  /** Whether the function has read something that is no input. */
  isTold: boolean;
}

/** Computes the value of a derived signal. */
export class Recomputation implements Computed, Computation {
  readonly given: Given;
  /** The handles of the signals that it may read. */
  readonly inputs: readonly bigint[];
  /** Whether the function has read something that is no input. */
  isTold = false;
  readonly output: Cell<unknown> = new Cell(this);
  /** What the function has thrown the first time, for the caller of `map`. */
  failure: { readonly thrown: unknown } | undefined;
  /** Whether the function has returned a promise the first time, and so always would. */
  isRefused = false;
  /** Whether it has come to an end once, with or without a value. */
  hasRun = false;

  readonly #app: Application;
  readonly #cells: readonly Cell<unknown>[];
  readonly #isSame: (old: unknown, value: unknown) => boolean;

  constructor(
    given: Given,
    signals: readonly Signal<unknown>[],
    isSame: (old: unknown, value: unknown) => boolean,
  ) {
    this.given = given;
    this.#app = signals[0]!.app_;
    this.inputs = signals.map((signal) => signal.handle_);
    this.#cells = signals.map((signal) => signal.cell_);
    this.#isSame = isSame;
  }

  /** Returns whether the value has changed. */
  run(): boolean {
    const app = this.#app;
    const isFirst = !this.hasRun;
    app.computing += 1;
    app.computations.push(this);
    try {
      if (!this.#cells.every((cell) => cell.hasValue)) return false;
      const values = this.#cells.map((cell) => cell.value) as never[];
      const value = this.given.runGiven(...values);
      const wrong = refusePromise(value);
      if (wrong !== undefined) {
        this.isRefused = isFirst;
        app.report(this.given.call.error(wrong));
        return false;
      }
      if (this.output.hasValue && this.#isSame(this.output.value, value)) return false;
      this.output.put(value);
      return true;
    } catch (thrown) {
      if (isFirst) this.failure = { thrown };
      else app.failed(this.given.call, thrown);
      return false;
    } finally {
      this.hasRun = true;
      app.computations.pop();
      app.computing -= 1;
    }
  }
}

/** Makes a signal whose value is computed from those of others, of which there is one. */
export function derive<U>(
  call: Call,
  compute: (...values: never[]) => U,
  inputs: readonly Signal<any>[],
  isSame: (old: any, value: any) => boolean,
): Signal<U> {
  const app = inputs[0]!.app_;
  if (typeof compute !== "function") {
    if (!app.isOver) app.report(call.error(`takes a function, not ${app.shown(compute)}`));
    return new Signal(app, 0n, new Cell<U>());
  }
  const computation = new Recomputation(new Given(call, compute), inputs, isSame);
  // The error of an input that could not be made was reported already. Such a signal never
  // changes.
  const signals = computation.inputs.filter((signal) => signal !== 0n);
  let made = 0n;
  if (!app.isOver) {
    made = native.derivedNew(app.handle, signals, recompute(computation));
    if (made === 0n && signals.length === inputs.length) app.refused(call);
  }
  if (!computation.hasRun) {
    // It gets the value that it would have now.
    for (const input of inputs) {
      if (input.handle_ !== 0n && !input.app_.isOver) native.signalRefresh(input.handle_);
    }
    computation.run();
  }
  const { failure, isRefused } = computation;
  if (failure !== undefined || isRefused) {
    computation.failure = undefined;
    if (made !== 0n) native.signalRelease(made);
    if (failure !== undefined) throw failure.thrown;
    made = 0n;
  }
  return new Signal(app, made, computation.output as Cell<U>);
}
