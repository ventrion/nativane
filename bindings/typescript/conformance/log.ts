// What the handlers of a scenario have been told, for the check to see. It is `Log` of the
// crate `nativane-conformance` in TypeScript.

import type { Label, State, Ui } from "nativane";

/** The handlers write each event into it, and the check reads it through the inspection. */
export class Log {
  readonly #ui: Ui;
  readonly #lines: State<string>;

  constructor(ui: Ui) {
    this.#ui = ui;
    this.#lines = ui.state("");
  }

  /** The Label with the text. It has to be somewhere in a window. */
  label(): Label {
    return this.#ui.label().id("log").visible(false).text(this.#lines);
  }

  event(id: string, event: string): void {
    this.#write(`${id}.${event}`);
  }

  eventWith(id: string, event: string, value: string | boolean | number | string[]): void {
    const text = Array.isArray(value) ? value.join(" ") : String(value);
    this.#write(`${id}.${event}: ${text}`);
  }

  #write(line: string): void {
    this.#lines.update((lines) => `${lines}${line}\n`);
  }
}
