// What the generated classes stand on. They call the methods here with the name
// for errors, such as "Label.text", functions of the addon and a value.

import { native } from "./native.ts";
import { Signal } from "./signal.ts";

/** What a property takes: a value, or a signal that it follows. */
export type Property<T> = T | Signal<T>;

// `unknown` and not `void`, so that an arrow function may return what its expression
// has, and an `async` one its promise.
/** The handler of an event, which gets the payload of the event if it has one. */
export type Handler<T = void> = (value: T) => unknown;

// The compiler compares the shapes of classes. These symbols, which the generated
// classes only declare, tell one kind from another.

/** Marks the kind of a handle. */
export const kindMark: unique symbol = Symbol("kind");
/** Marks the handles of the nodes that can be in another one. */
export const childMark: unique symbol = Symbol("child");
/** Marks the handles of the nodes that a Dialog or a Message can be opened over. */
export const ownerMark: unique symbol = Symbol("owner");

/** A handle of a node that can be in another one. */
export type Child = Node & { readonly [childMark]: true };
/** A handle of a node that a Dialog or a Message can be opened over. */
export type Owner = Node & { readonly [ownerMark]: true };

/** An application, as far as the handles need it: it collects the wrong calls. */
export class Application {
  readonly handle: bigint;
  readonly errors: string[] = [];

  constructor(id: string) {
    this.handle = native.appNew(id);
    if (this.handle === 0n) throw new Error(native.lastError());
  }

  /** Takes note of a call that has returned a status or a handle. */
  check(what: string, result: number | bigint): void {
    if (typeof result === "bigint" ? result === 0n : result !== 0) {
      this.errors.push(`${what}: ${native.lastError()}`);
    }
  }
}

/** A typed handle of a node. */
export abstract class Node {
  readonly handle_: bigint;
  protected readonly app_: Application;

  constructor(app: Application, handle: bigint) {
    this.app_ = app;
    this.handle_ = handle;
  }

  /** Sets a property to a value, or has it follow a signal. */
  protected property_<T, A extends unknown[]>(
    what: string,
    value: Property<T>,
    args: (value: T) => A,
    set: (node: bigint, ...args: A) => number,
    bind: (node: bigint, signals: readonly bigint[], value: (out: bigint) => void) => number,
    pass: (out: bigint, ...args: A) => number,
  ): this {
    if (!(value instanceof Signal)) return this.change_(what, set, ...args(value));
    // The library tells the application of a value that the property does not take.
    return this.change_(what, bind, [value.handle_], (out: bigint) => {
      pass(out, ...args(value.get()));
    });
  }

  /** Calls a function of the library with this node. */
  protected change_<A extends unknown[]>(
    what: string,
    change: (node: bigint, ...args: A) => number,
    ...args: A
  ): this {
    this.app_.check(what, change(this.handle_, ...args));
    return this;
  }

  /** Appends several nodes. */
  protected append_(what: string, children: readonly Node[]): this {
    for (const child of children) this.change_(what, native.nodeAppend, child.handle_);
    return this;
  }

  /** Sets the handler of an event. */
  protected on_<V extends unknown[]>(
    what: string,
    register: (node: bigint, handler: (...values: V) => unknown) => number,
    handler: (...values: V) => unknown,
  ): this {
    return this.change_(what, register, handler);
  }
}

/** What the generated class `Ui` stands on. */
export abstract class UiBase {
  protected readonly app_: Application;

  constructor(app: Application) {
    this.app_ = app;
  }

  protected make_<T extends Node>(
    type: new (app: Application, handle: bigint) => T,
    make: (app: bigint) => bigint,
    what: string,
  ): T {
    const handle = make(this.app_.handle);
    this.app_.check(what, handle);
    return new type(this.app_, handle);
  }
}
