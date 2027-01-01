// What an interface is built with, apart from the methods for the kinds.

import type { Application } from "./application.ts";
import { Call, Given, ONLY_COMPUTES } from "./errors.ts";
import { native } from "./native.ts";
import { handlerOf, isFunction, type Node } from "./node.ts";
import { Records } from "./records.ts";
import { State } from "./signal.ts";
import { type Refused, textOf } from "./values.ts";

/** What `Ui` has besides a method for each kind. */
export abstract class UiBase {
  /** @internal */
  readonly app_: Application;

  /** @internal */
  constructor(app: Application) {
    this.app_ = app;
  }

  /**
   * Makes a value that changes over time. A property that is given the state, or a signal derived
   * from it, follows it.
   *
   * ```ts
   * const count = ui.state(0);
   * ui.label().text(count.map((n) => `Count: ${n}`));
   * ```
   *
   * The compiler learns more than the first value tells from a type:
   *
   * ```ts
   * const selected = ui.state<Note | undefined>(undefined);
   * ```
   */
  state<T>(value: T): State<T> {
    return new State(this.app_, this.#source("Ui.state"), value);
  }

  /**
   * Makes records, which a {@link Table} or a {@link List} shows. `key` returns the key of one,
   * a text that no other one has and that stays the same.
   *
   * ```ts
   * const files = ui.records(readFolder(), (file) => file.path);
   * ```
   */
  records<T>(records: Iterable<T>, key: (record: T) => string): Records<T> {
    const call = new Call("Ui.records");
    const source = !this.app_.isOver && isFunction(this.app_, call, key)
      ? this.#source("Ui.records")
      : 0n;
    return new Records(this.app_, call, source, records, key);
  }

  /**
   * Runs a function in the next turn, after those posted before it, and not inside this call:
   * after the handler that is running, and after the start if the interface is not shown yet.
   *
   * What comes from elsewhere, as with `await` or in a message of a worker, arrives on the
   * thread of the application by itself and needs no `post`.
   *
   * Returns whether the function is on its way, which it is not once the application has ended.
   * If that ends first, the function does not run.
   */
  post(task: () => unknown): boolean {
    const app = this.app_;
    if (app.isOver) return false;
    const call = new Call("Ui.post");
    if (!isFunction(app, call, task)) return true;
    if (native.appPost(app.handle, handlerOf(app, new Given(call, task))) === 0) return true;
    app.refused(call);
    return false;
  }

  /**
   * Puts a text on the clipboard, in place of what is there, for a button such as "Copy link".
   * Text fields copy by themselves.
   *
   * ```ts
   * ui.button().text("Copy link").onClick(() => ui.copyText(link));
   * ```
   *
   * It takes effect after the handler that is running, or when the application starts. If the
   * platform refuses the text, the handler for errors is told.
   */
  copyText(text: string): void {
    const method = "Ui.copyText";
    if (!this.#canUseClipboard(method)) return;
    let checked: string;
    try {
      checked = textOf(text);
    } catch (refused) {
      // No message says anything of the text, which may be a password.
      const what = typeof text === "string" ? "" : `, not a value of the type ${typeof text}`;
      this.app_.report(new Call(method).error(`takes ${(refused as Refused).message}${what}`));
      return;
    }
    if (native.appCopyText(this.app_.handle, checked) !== 0) this.app_.refused(new Call(method));
  }

  /**
   * Reads the text on the clipboard and calls a function with it. Each line break in it is
   * `"\n"`. Text fields paste by themselves.
   *
   * ```ts
   * ui.button().text("Paste").onClick(() => ui.pasteText((text) => address.set(text)));
   * ```
   *
   * The function runs once and later, never inside this call: many platforms answer later, and
   * may ask the user first. It gets an empty text if there is none, or if it is refused. If the
   * application ends before the answer, it does not run.
   */
  pasteText(handler: (text: string) => unknown): void {
    if (!this.#canUseClipboard("Ui.pasteText")) return;
    const app = this.app_;
    const call = new Call("Ui.pasteText");
    if (!isFunction(app, call, handler)) return;
    const given = new Given(call, handler);
    if (native.appPasteText(app.handle, handlerOf(app, given)) !== 0) app.refused(call);
  }

  /**
   * Ends the application, for a "Quit" in a menu: closes all windows without asking their
   * `onCloseRequested`, and runs their `onClosed`. A window that one of these handlers opens is
   * not shown.
   *
   * It takes effect after the handler that is running, and after the handlers for what the user
   * has done before. It does not wait for posted functions: those that have not run do not run
   * any more. Post a function that quits to end after them. Does nothing once the application has
   * ended.
   */
  quit(): void {
    if (!this.app_.isOver) native.appQuit(this.app_.handle);
  }

  protected make_<T extends Node>(
    type: new (app: Application, handle: bigint) => T,
    make: (app: bigint) => bigint,
    method: string,
  ): T {
    return new type(this.app_, this.#made(method, make));
  }

  #source(method: string): bigint {
    return this.#made(method, native.sourceNew);
  }

  /** The handle of something new, or 0. */
  #made(method: string, make: (app: bigint) => bigint): bigint {
    if (this.app_.isOver) return 0n;
    const handle = make(this.app_.handle);
    if (handle === 0n) this.app_.refused(new Call(method));
    return handle;
  }

  #canUseClipboard(method: string): boolean {
    if (this.app_.isOver) return false;
    if (this.app_.computing === 0) return true;
    // As in `State.set`.
    this.app_.report(new Call(method).error(ONLY_COMPUTES));
    return false;
  }
}
