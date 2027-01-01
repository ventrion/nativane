// Values that the interface follows. Only as much of them as the typed handles
// need: derived signals and the release of signals are not here yet.

import { native } from "./native.ts";
import type { Application } from "./node.ts";

/** A value that a property can follow. */
export class Signal<T> {
  readonly handle_: bigint;
  #value: T;
  protected readonly app_: Application;

  constructor(app: Application, value: T) {
    this.app_ = app;
    this.#value = value;
    this.handle_ = native.sourceNew(app.handle);
    app.check("Signal", this.handle_);
  }

  get(): T {
    return this.#value;
  }

  protected store_(value: T): void {
    this.#value = value;
  }
}

/** A signal whose value the application sets. */
export class State<T> extends Signal<T> {
  set(value: T): void {
    if (Object.is(value, this.get())) return;
    const status = native.sourceChanged(this.handle_);
    this.app_.check("State.set", status);
    if (status === 0) this.store_(value);
  }
}
