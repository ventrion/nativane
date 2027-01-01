// What a NativeHost has besides what is generated.

import type { Application } from "./application.ts";
import { Call, Given, refusePromise } from "./errors.ts";
import { native } from "./native.ts";
import { handlerOf, isFunction, Node } from "./node.ts";
import { type Cell, Signal } from "./signal.ts";
import { textOf } from "./values.ts";

/** A place in the widget of a NativeHost, in logical pixels from its corner at the top left. */
export interface Rect {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
}

/** A place in the widget of a NativeHost that has a name, such as a bar of a chart. */
export interface Part {
  /** By this it is clicked, and no other part of the host has it. */
  readonly name: string;
  /** What it shows or means, for people, such as "Jan: 40". */
  readonly text: string;
  readonly frame: Rect;
}

/** What a NativeHost has besides what is generated. */
export abstract class HostNode extends Node {
  /**
   * Has the widget in it follow a state or a signal: the function gets the value and shows it
   * in the widget, whose properties Nativane does not know.
   *
   * It never runs inside this call: first after the function or handler that makes it, in the
   * turn that shows the interface or the change. Then it runs after each handler that has
   * changed the signal, once, with the value of that moment.
   *
   * The function may do whatever a handler may. Nothing but the signal is followed, so
   * `combine` several, or call this for each: a second call adds a function and replaces none.
   *
   * It ends with the node. Until then it also runs while the host is hidden, is in no window
   * or has no widget.
   */
  follow<T>(signal: Signal<T>, show: (value: T) => unknown): this {
    if (!this.isOpen_) return this;
    const app = this.app_;
    const call = new Call("NativeHost.follow");
    if (!(signal instanceof Signal)) {
      app.report(call.error(`takes a signal, not ${app.shown(signal)}`));
    } else if (isFunction(app, call, show)) {
      // One that could not be made never changes, but may have a value.
      const signals = signal.handle_ === 0n ? [] : [signal.handle_];
      const run = followerOf(signal.cell_, handlerOf(app, new Given(call, show)));
      if (native.effectNew(this.handle_, signals, run) === 0n) app.refused(call);
    }
    return this;
  }

  /**
   * Has a function tell the parts of the widget in it, such as the bars of a chart, for an
   * agent that looks at the application.
   *
   * ```ts
   * host.kindName("Rating").value(rating.map(String)).parts(() =>
   *   [1, 2, 3, 4, 5].map((n) => ({
   *     name: `${n}`,
   *     text: `${n} stars`,
   *     frame: { x: (n - 1) * 28, y: 0, width: 28, height: 26 },
   *   }))
   * ).onClickPart((star) => rating.set(Number(star)));
   * ```
   *
   * It is asked whenever somebody looks, and only then, so it tells what is there now and
   * nothing has to be said when that changes. It may read states but not set any. A second
   * call replaces it.
   */
  parts(tell: () => Iterable<Part>): this {
    if (!this.isOpen_) return this;
    const app = this.app_;
    const call = new Call("NativeHost.parts");
    if (isFunction(app, call, tell)) {
      const given = new Given(call, tell);
      if (native.nativeHostSetParts(this.handle_, partsOf(app, given)) !== 0) app.refused(call);
    }
    return this;
  }
}

/** The value and not the signal, so that the signal can be released (see signal.ts). */
function followerOf<T>(cell: Cell<T>, handler: (value: T) => void): () => void {
  return () => {
    if (cell.hasValue) handler(cell.value as T);
  };
}

function partsOf(app: Application, given: Given<() => Iterable<Part>>): (out: bigint) => void {
  return (out) =>
    app.compute(() => {
      try {
        const told = given.runGiven();
        const wrong = refusePromise(told);
        if (wrong === undefined) { for (const part of told) addPart(app, given.call, out, part); }
        else app.report(given.call.error(wrong));
      } catch (thrown) {
        app.failed(given.call, thrown);
      }
    });
}

/** One that is wrong is left out, and reported. */
function addPart(app: Application, call: Call, out: bigint, part: Part): void {
  try {
    const { name, text, frame: { x, y, width, height } } = part;
    const status = native.valueAddPart(out, textOf(name), textOf(text), x, y, width, height);
    if (status !== 0) app.refused(call);
  } catch {
    const message = "takes a function that returns parts, each with a `name` and a `text`, " +
      "which are strings without halves of surrogate pairs, and a `frame` with the numbers " +
      "`x`, `y`, `width` and `height`";
    app.report(call.error(`${message}, not ${app.shown(part)}`));
  }
}
