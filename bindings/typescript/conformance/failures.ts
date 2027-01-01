// The collection of errors, and handlers that fail. What each has to do says `errors.rs` of
// the program in Rust.

import { basename } from "node:path";

import { run, type Column, type NativaneError, type State, type Ui } from "nativane";

import { Log } from "./log.ts";
import { button } from "./scenarios.ts";

export function errors(ui: Ui): void {
  const window = ui.window();
  const column = ui.column();
  window.child(column);
  const gone = ui.button();
  gone.destroy();
  const count = ui.state(0);
  const other = ui.state(0);

  ui.checkbox().width(-4);
  ui.textInput().height(-3);
  ui.label().minWidth(-2);
  ui.row().gap(-8);
  column.padding(-1);
  gone.text("too late");
  window.child(ui.label());

  // A function that computes must not set a state.
  count.map((n) => {
    other.set(1);
    return n;
  });
  throw new Error("the application's own error");
}

export function noWindow(ui: Ui): void {
  ui.label().text("Alone");
}

/** Shows each error in the label `errors`. Its handler exists before the interface. */
class Shown {
  lines: State<string> | undefined;
  column: Column | undefined;

  readonly onError = (error: NativaneError): void => {
    const { file, line, method, reason } = error;
    const place = file === undefined ? "" : `${basename(file)}:${line}: `;
    this.lines?.update((lines) => `${lines}${place}${method}: ${reason}\n`);
    // A mistake of the handler itself is printed, and not given to it.
    if (error.message.includes("width")) this.column?.padding(-1);
  };
}

export function laterErrors(id: string): Promise<void> {
  const shown = new Shown();

  return run(id, (ui) => {
    const log = new Log(ui);
    const lines = shown.lines = ui.state("");
    const column = shown.column = ui.column();
    const isWrong = ui.state(false);
    const gone = ui.button();
    gone.destroy();
    // The mistake of a later value of a signal.
    const row = ui.row().gap(isWrong.map((wrong) => wrong ? -1 : 2));
    const status = ui.label().id("status").text("started");
    const buttons = [
      button(ui, log, "wrong", () => column.gap(-1)),
      button(ui, log, "gone", () => gone.text("x")),
      button(ui, log, "signal", () => isWrong.set(true)),
      // The error handler makes a mistake when it gets this one.
      button(ui, log, "inner", () => status.width(-1)),
      button(ui, log, "more", () => status.text("still here")),
    ];
    ui.window().id("main").child(
      column.children(...buttons)
        .child(row)
        .child(status)
        .child(ui.label().id("errors").text(lines))
        .child(log.label()),
    );
  }, { onError: shown.onError });
}

export function failingHandler(id: string): Promise<void> {
  const shown = new Shown();

  return run(id, (ui) => {
    const log = new Log(ui);
    const lines = shown.lines = ui.state("");
    const did = ui.label().id("did");
    const status = ui.label().id("status");

    const fail = () => {
      did.text("before");
      throw new Error("the handler fails");
    };

    ui.window().id("main").child(
      ui.column()
        .child(button(ui, log, "fail", fail))
        .child(button(ui, log, "more", () => status.text("still here")))
        .children(did, status)
        .child(ui.label().id("errors").text(lines))
        .child(log.label()),
    );
  }, { onError: shown.onError });
}
