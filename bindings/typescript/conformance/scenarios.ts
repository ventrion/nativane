// Signals, child operations and windows. What each has to do says `scenarios.rs` of the
// program in Rust.

import process from "node:process";

import type { Button, Row, Signal, Ui, Window } from "nativane";

import { Log } from "./log.ts";

interface File {
  readonly name: string;
  readonly size: number;
}

const files = (): File[] => [{ name: "b", size: 2 }, { name: "a", size: 3 }, { name: "c", size: 1 }];
const byName = (a: File, b: File): number => a.name.localeCompare(b.name);

/** A button with its id as text. It writes its click to the log and then does `action`. */
export function button(ui: Ui, log: Log, id: string, action: () => unknown): Button {
  return ui.button().id(id).text(id).onClick(() => {
    log.event(id, "click");
    action();
  });
}

export function signals(ui: Ui): void {
  const log = new Log(ui);
  const count = ui.state(0);
  const name = ui.state("Ada");
  const code = ui.state("AB");
  const isOn = ui.state(false);

  const counted = count.map((n) => `${n} clicks`);
  const summary = name.combine(count, (name, n) => `${name}: ${n}`);
  const shown = ui.label().id("counted").text(counted);
  const bound = ui.column()
    .id("bound")
    .gap(count)
    .padding(count)
    .width(count.map((n) => 200 + n))
    .align(isOn.map((on) => on ? "center" : "start"));

  const nameInput = ui.textInput().id("name").value(name).onChange((text) => {
    log.eventWith("name", "change", text);
    name.set(text);
  });
  const codeInput = ui.textInput().id("code").value(code).onChange((text) => {
    log.eventWith("code", "change", text);
    code.set(text.toUpperCase());
  });
  const onBox = ui.checkbox().id("on").text("On").checked(isOn).onChange((value) => {
    log.eventWith("on", "change", value);
    isOn.set(value);
  });

  const more = button(ui, log, "more", () => count.update((n) => n + 1));
  const reset = button(ui, log, "reset", () => count.set(0));
  const fix = button(ui, log, "fix", () => shown.text("fixed"));
  const copy = ui.label().id("copy");
  const take = button(ui, log, "take", () => copy.text(name.get()));

  ui.window().id("main").child(
    ui.column()
      .child(shown)
      .child(ui.label().id("summary").text(summary))
      .child(bound)
      .children(nameInput, codeInput, onBox)
      .child(ui.label().id("hint").text("On").visible(isOn))
      .child(ui.button().id("off").text("Off").enabled(isOn.map((on) => !on)))
      .children(more, reset, fix, take)
      .child(copy)
      .child(log.label()),
  );
}

export function children(ui: Ui): void {
  const log = new Log(ui);
  const item = (id: string) => ui.label().id(id).text(id);

  const [a, b, c, d, e] = [item("a"), item("b"), item("c"), item("d"), item("e")];
  const list = ui.column().id("list").children(a, b).child(c);
  const other = ui.row().id("other").children(e);
  const buttons = [
    button(ui, log, "insert", () => list.insert(1, d)),
    button(ui, log, "move", () => other.child(a)),
    button(ui, log, "last", () => list.child(d)),
    button(ui, log, "detach", () => c.detach()),
    button(ui, log, "attach", () => other.insert(0, c)),
    button(ui, log, "destroy", () => b.destroy()),
    button(ui, log, "clear", () => list.clear()),
  ];
  const own: Button = button(ui, log, "own", () => own.destroy());
  ui.window().id("main").child(
    ui.column()
      .child(list)
      .child(other)
      .children(...buttons)
      .child(own)
      .child(log.label()),
  );
}

export function windows(ui: Ui): void {
  const log = new Log(ui);
  const second = ui.state<Window | undefined>(undefined);

  const openSecond = () => {
    const window = ui.window().id("second").title("Second");
    window.onCloseRequested(() => log.event("second", "close_requested"));
    window.onClosed(() => log.event("second", "closed"));
    window.child(ui.label().id("inside").text("Inside"));
    second.set(window);
  };

  const main = ui.window().id("main").title("Main");
  const input = ui.textInput().id("input").accessibleLabel("Input");
  const buttons = [
    button(ui, log, "open", openSecond),
    button(ui, log, "shut", () => second.get()?.close()),
    button(ui, log, "focus", () => input.focus()),
    button(ui, log, "end", () => main.close()),
  ];
  main.onCloseRequested(() => log.event("main", "close_requested"));
  main.child(ui.column().children(...buttons).child(input).child(log.label()));
}

/**
 * A Table of records, with the name as the key. A click on a header sorts, the buttons change
 * the records, and a Label counts them.
 */
export function records(ui: Ui): void {
  const log = new Log(ui);
  const shown = ui.records(files(), (file) => file.name);
  const chosen = ui.state<string[]>([]);

  const table = ui.table()
    .id("files")
    .accessibleLabel("Files")
    .multiple(true)
    .height(200)
    .width(300)
    .child(
      ui.tableColumn().id("name").text("Name").grow(1).onClick(() => {
        log.event("name", "click");
        shown.sort(byName);
      }),
    )
    .child(
      ui.tableColumn().id("size").text("Size").width(90).onClick(() => {
        log.event("size", "click");
        shown.sort((a, b) => a.size - b.size);
      }),
    )
    .records(shown, (file) => [file.name, `${file.size} kB`])
    .selection(chosen)
    .onChange((keys) => {
      log.eventWith("files", "change", keys);
      chosen.set(keys);
    })
    .onSubmit(() => log.event("files", "submit"));
  const count = shown.map((all) => `${all.length} files`);
  const buttons = [
    button(ui, log, "change", () => shown.update("b", (file) => ({ ...file, size: 5 }))),
    button(ui, log, "add", () => shown.put({ name: "d", size: 0 })),
    button(ui, log, "remove", () => shown.remove("a")),
  ];
  ui.window().child(
    ui.column()
      .child(table)
      .child(ui.label().id("count").text(count))
      .children(...buttons)
      .child(log.label()),
  );
}

/**
 * A List of records, with the name as the key. The row of each has two Labels and a Button
 * that doubles the size; further buttons change the records, and a Label counts them.
 */
export function list(ui: Ui): void {
  const log = new Log(ui);
  const shown = ui.records(files(), (file) => file.name);

  const row = (file: Signal<File>): Row => {
    const { name } = file.get();
    const double = `double-${name}`;
    const click = () => {
      log.event(double, "click");
      shown.update(file.get().name, (old) => ({ ...old, size: 2 * old.size }));
    };
    return ui.row()
      .child(ui.label().id(`name-${name}`).text(file.map((file) => file.name)))
      .child(ui.label().id(`size-${name}`).text(file.map((file) => `${file.size} kB`)))
      .child(ui.button().id(double).text("Double").onClick(click));
  };

  const view = ui.list()
    .id("files")
    .accessibleLabel("Files")
    .rowHeight(30)
    .height(200)
    .width(300)
    .records(shown, row);
  const count = shown.map((all) => `${all.length} files`);
  const buttons = [
    button(ui, log, "sort", () => shown.sort(byName)),
    button(ui, log, "add", () => shown.put({ name: "d", size: 0 })),
    button(ui, log, "remove", () => shown.remove("a")),
  ];
  ui.window().child(
    ui.column()
      .child(view)
      .child(ui.label().id("count").text(count))
      .children(...buttons)
      .child(log.label()),
  );
}

export function scrolling(ui: Ui): void {
  const log = new Log(ui);
  const lines = Array.from({ length: 20 }, (_, index) => ui.label().id(`line${index}`).height(50));
  const buttons = [
    button(ui, log, "end", () => lines.at(-1)?.scrollIntoView()),
    button(ui, log, "start", () => lines[0]?.scrollIntoView()),
  ];
  const view = ui.scrollView().id("view").height(100).child(ui.column().children(...lines));
  ui.window().id("main").child(
    ui.column().children(...buttons).child(view).child(log.label()),
  );
}

export function contextMenu(ui: Ui): void {
  const log = new Log(ui);
  const menu = (id: string) =>
    ui.menu().child(ui.menuItem().id(id).text(id).onClick(() => log.event(id, "click")));

  const label = ui.label().id("label").text("Label").contextMenu(menu("old"));
  const buttons = [
    button(ui, log, "replace", () => label.contextMenu(menu("new"))),
    button(ui, log, "remove", () => label.removeContextMenu()),
  ];
  ui.window().id("main").child(
    ui.column().child(label).children(...buttons).child(log.label()),
  );
}

export function clipboard(ui: Ui): void {
  const log = new Log(ui);
  const text = ui.state("");
  const isBoth = ui.state(false);
  const found = ui.state("");

  const paste = () => ui.pasteText((text) => found.update((all) => `${all}[${text}]`));
  const copy = () => {
    ui.copyText(text.get());
    if (isBoth.get()) paste();
  };

  const field = ui.textArea().id("text").accessibleLabel("Text");
  const both = ui.checkbox().id("both").text("Both");
  ui.window().id("main").title("Main").child(
    ui.column()
      .child(field.value(text).onChange((value) => {
        text.set(value);
        log.event("text", "change");
      }))
      .child(both.checked(isBoth).onChange((checked) => {
        isBoth.set(checked);
        log.event("both", "change");
      }))
      .children(button(ui, log, "copy", copy), button(ui, log, "paste", paste))
      .child(ui.label().id("found").text(found))
      .child(log.label()),
  );
}

export function quit(ui: Ui): void {
  const log = new Log(ui);

  const openSecond = () => {
    const window = ui.window().id("second").title("Second");
    window.onCloseRequested(() => log.event("second", "close_requested"));
  };
  const quitFirst = () => {
    // It must not run any more.
    ui.post(() => process.exit(3));
    ui.quit();
  };

  const buttons = [button(ui, log, "open", openSecond), button(ui, log, "quit", quitFirst)];
  ui.window().id("main").title("Main").child(
    ui.column().children(...buttons).child(log.label()),
  );
}
