// What the typed handles of all widget kinds have in common. The generated classes call the
// methods here with the name for errors, such as "Label.text", functions of the addon and what
// the application has given.

import type { Application } from "./application.ts";
import { Call, Given, OTHER_APPLICATION } from "./errors.ts";
import { native } from "./native.ts";
import { type Cell, Signal } from "./signal.ts";
import { type PropertyType, Refused, textOf } from "./values.ts";

/** What a property takes: a value, or a signal that it follows. */
export type Property<T> = T | Signal<T>;

// `unknown` and not `void`, so that an arrow function may return what its expression
// has, and an `async` one its promise.
/**
 * The handler of an event, which gets the payload of the event if it has one. It may be
 * `async`.
 */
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

/**
 * A typed handle of a node. It refers to the node, and does not keep it. Whatever is done with
 * a node that was destroyed is an error.
 */
export abstract class Node {
  /**
   * The `nva_node` of the C ABI, for tools and tests. 0 if it could not be made. That was
   * reported, so whatever is done with it is not.
   */
  readonly handle_: bigint;
  /** @internal */
  readonly app_: Application;

  /** @internal */
  constructor(app: Application, handle: bigint) {
    this.app_ = app;
    this.handle_ = handle;
  }

  /** @internal What `console.log` shows, which else would be the whole application. */
  [Symbol.for("nodejs.util.inspect.custom")](): string {
    return `<${this.constructor.name} 0x${this.handle_.toString(16)}>`;
  }

  /** @internal The name of a method for an error, such as "Stepper.width". */
  protected method_(method: string): string {
    return `${this.constructor.name}.${method}`;
  }

  /** Whether calls with it do something. Else there is nobody to tell of an error either. */
  protected get isOpen_(): boolean {
    return this.handle_ !== 0n && !this.app_.isOver;
  }

  /** Sets a property to a value, or has it follow a signal. */
  protected property_<T, A extends unknown[]>(
    method: string,
    value: Property<T>,
    type: PropertyType<T, A>,
    set: (node: bigint, ...args: A) => number,
    bind: (node: bigint, signals: readonly bigint[], value: (out: bigint) => void) => number,
  ): this {
    if (!this.isOpen_) return this;
    if (value instanceof Signal) {
      const call = new Call(method);
      const bound = new BoundValue(this.app_, call, type, value.cell_);
      // One that could not be made never changes, so the property depends on nothing.
      const signals = value.handle_ === 0n ? [] : [value.handle_];
      if (bind(this.handle_, signals, bound.run.bind(bound)) !== 0) this.app_.refused(call);
      return this;
    }
    try {
      if (set(this.handle_, ...type.arguments(value)) !== 0) this.app_.refused(new Call(method));
    } catch (thrown) {
      this.app_.report(new Call(method).error(wrongValue(this.app_, method, type, value, thrown)));
    }
    return this;
  }

  /** Calls a function of the library with this node. */
  protected change_<A extends unknown[]>(
    method: string,
    change: (node: bigint, ...args: A) => number,
    ...args: A
  ): this {
    if (this.isOpen_ && change(this.handle_, ...args) !== 0) this.app_.refused(new Call(method));
    return this;
  }

  /** Calls a function of the library with this node and another one. */
  protected with_(
    method: string,
    change: (node: bigint, other: bigint) => number,
    other: Node,
  ): this {
    if (this.isNode_(method, other)) this.change_(method, change, other.handle_);
    return this;
  }

  /** Appends several nodes. */
  protected append_(method: string, children: readonly Node[]): this {
    for (const child of children) this.with_(method, native.nodeAppend, child);
    return this;
  }

  /** Puts a node at a place among the others. */
  protected insert_(method: string, index: number, child: Node): this {
    if (!this.isNode_(method, child)) return this;
    if (isPlace(index)) return this.change_(method, native.nodeInsert, child.handle_, index);
    const message = `takes a position counted from 0, not ${this.app_.shown(index)}`;
    this.app_.report(new Call(method).error(message));
    return this;
  }

  /** Sets the handler of an event. */
  protected on_<V extends unknown[]>(
    method: string,
    register: (node: bigint, handler: (...values: V) => unknown) => number,
    handler: (...values: V) => unknown,
  ): this {
    const call = new Call(method);
    if (!this.isOpen_ || !isFunction(this.app_, call, handler)) return this;
    const given = new Given(call, handler);
    if (register(this.handle_, handlerOf(this.app_, given)) !== 0) this.app_.refused(call);
    return this;
  }

  /**
   * Whether the library can be given this other node. Reports the error if not, unless one of
   * both could not be made, which was reported.
   */
  protected isNode_(method: string, other: unknown): other is Node {
    if (!this.isOpen_) return false;
    if (other instanceof Node) return other.handle_ !== 0n;
    const message = `takes a node, not ${this.app_.shown(other)}`;
    this.app_.report(new Call(method).error(message));
    return false;
  }
}

/** Whether it is the place of something in a list. */
export function isPlace(index: unknown): index is number {
  return Number.isSafeInteger(index) && (index as number) >= 0;
}

/** Reports it if this is no function. */
export function isFunction(app: Application, call: Call, value: unknown): boolean {
  if (typeof value === "function") return true;
  let message = `takes a function, not ${app.shown(value)}`;
  if (value === undefined) {
    message += " (is it called here, as in `save()`, instead of named?)";
  }
  app.report(call.error(message));
  return false;
}

/** What the library gets for a handler. */
export function handlerOf<V extends unknown[]>(
  app: Application,
  given: Given<(...values: V) => unknown>,
): (...values: V) => void {
  return (...values) => app.react(given, ...values);
}

/** What was wrong with the value of a property. */
function wrongValue<T, A extends unknown[]>(
  app: Application,
  method: string,
  type: PropertyType<T, A>,
  value: unknown,
  thrown: unknown,
): string {
  const takes = thrown instanceof Refused
    ? thrown.message
    : thrown instanceof TypeError ? type.takes : undefined;
  // Something else, such as what the getter of an element has thrown.
  if (takes === undefined) return String(thrown);
  const property = method.slice(method.indexOf(".") + 1);
  return `property "${property}" takes ${takes}, not ${app.shown(value)}`;
}

/** Passes the value of a signal to a property. */
class BoundValue<T, A extends unknown[]> {
  readonly #app: Application;
  readonly #call: Call;
  readonly #type: PropertyType<T, A>;
  readonly #cell: Cell<T>;

  constructor(app: Application, call: Call, type: PropertyType<T, A>, cell: Cell<T>) {
    this.#app = app;
    this.#call = call;
    this.#type = type;
    this.#cell = cell;
  }

  run(out: bigint): void {
    // Without a value the property stays as it is.
    if (!this.#cell.hasValue) return;
    const value = this.#cell.value as T;
    try {
      if (this.#type.pass(out, ...this.#type.arguments(value)) !== 0) {
        this.#app.refused(this.#call);
      }
    } catch (thrown) {
      const message = wrongValue(this.#app, this.#call.method, this.#type, value, thrown);
      this.#app.report(this.#call.error(message));
    }
  }
}

/**
 * What a click on a TableColumn does: first records are sorted, then the application hears of
 * it. The library has one handler for both.
 */
export class ColumnClick {
  /** That of the application. */
  heard: (() => void) | undefined;
  /** Sorts the records that have named the column last. `of` is their signal. */
  sort: { readonly of: bigint; readonly run: () => void } | undefined;

  run(): void {
    const { heard, sort } = this;
    sort?.run();
    heard?.();
  }
}

/** What a TableColumn has besides what is generated. */
export abstract class ColumnNode extends Node {
  /** @internal */
  readonly click_: ColumnClick = new ColumnClick();

  /** @internal Has the library tell of a click. Returns whether it does. */
  listen_(call: Call): boolean {
    const { click_ } = this;
    // Also if it does already, as this fails if the column is gone.
    if (native.tableColumnOnClick(this.handle_, click_.run.bind(click_)) === 0) return true;
    this.app_.refused(call);
    return false;
  }

  protected override on_<V extends unknown[]>(
    method: string,
    _register: (node: bigint, handler: (...values: V) => unknown) => number,
    handler: (...values: V) => unknown,
  ): this {
    // The click is the one event that it has.
    const call = new Call(method);
    if (!this.isOpen_ || !isFunction(this.app_, call, handler)) return this;
    const given = new Given(call, handler as () => unknown);
    if (this.listen_(call)) this.click_.heard = handlerOf(this.app_, given);
    return this;
  }
}

/** Whether both belong to the same application. Reports the error if not. */
export function isOfSame(app: Application, call: Call, other: { app_: Application }): boolean {
  if (app === other.app_) return true;
  app.report(call.error(OTHER_APPLICATION));
  return false;
}

/** A key, if it is a text that the library takes. Reports the error if not. */
export function checkedKey(app: Application, method: string, key: unknown): string | undefined {
  try {
    return textOf(key);
  } catch (refused) {
    const message = `takes a key, ${(refused as Refused).message}, not ${app.shown(key)}`;
    app.report(new Call(method).error(message));
    return undefined;
  }
}
