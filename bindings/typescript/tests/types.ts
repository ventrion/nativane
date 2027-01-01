// What compiles, and what must not. `tsc --noEmit` is the test: a line under
// `@ts-expect-error` that compiles is an error of its own. Nothing here runs.

import type { Align, Child, Column, Records, Signal, State, Ui } from "../src/index.ts";

interface File {
  readonly name: string;
  readonly size: number;
}

export function uses(ui: Ui, count: State<number>, name: State<string>, align: State<Align>): void {
  const label = ui.label().text("a").text(name).width(3).width(3.5).width("auto").width(count);
  ui.column().gap(count).padding(2).padding([1, 2, 3, 4]).align("stretch").align(align)
    .justify("space-between").child(label).children(ui.label(), ui.button()).insert(0, label)
    .scrollIntoView().contextMenu(ui.menu()).removeContextMenu().clear();
  ui.select().options(["A4", "Letter"]).value(name);
  ui.image().data(new Uint8Array(0));
  label.names(ui.textInput()).detach();
  // A handler returns what its expression has, or a promise.
  ui.button().onClick(() => true).onClick(async () => {}).focus();
  ui.textInput().onChange((text) => name.set(text));
  ui.checkbox().onChange((checked: boolean) => checked);
  ui.openDialog().onConfirm((paths: string[]) => paths);
  ui.window().width(1).child(ui.column()).child(ui.menu()).close();
  ui.dialog().open(ui.window()).open(ui.dialog());
  ui.tabs().child(ui.tab());
  ui.table().child(ui.tableColumn()).scrollTo("a");
  ui.label().destroy();
}

export function usesOfSignals(ui: Ui, files: Records<File>): void {
  const count = ui.state(0);
  const align = ui.state<Align>("start");
  const chosen = ui.state<string[]>([]);
  const text: Signal<string> = count.map((n) => `${n}`);
  const both: Signal<boolean> = count.combine(text, (n, text) => text.length > n);
  ui.column().align(align).visible(both).gap(count.map((n) => n * 2));
  // What a signal of fewer values has fits one of more.
  const few: Signal<Align> = ui.state<"start" | "end">("end");
  few.get();
  count.set(count.get() + 1);
  count.update((n) => n + 1);
  const numbers: Records<number> = ui.records(new Set([1, 2]), String);
  const found: File | undefined = files.get("a");
  const isThere: boolean = files.update("a", (file) => ({ ...file, size: 1 }));
  numbers.put(isThere ? 1 : found?.size ?? 2);
  numbers.insert(0, 3);
  files.set(files.all().filter((file) => file.size > 0));
  files.sort((a, b) => a.name.localeCompare(b.name));
  const size = ui.tableColumn().text("Size");
  files.keepSorted(size, (a, b) => a.size - b.size);
  ui.label().text(files.map((files) => `${files.length} files`));
  ui.label().text(files.selected(chosen).map((found) => found[0]?.name ?? "none"));
  ui.table().child(size).records(files, (file) => [file.name]).selection(chosen)
    .onChange((keys) => chosen.set(keys));
  const row = (file: Signal<File>): Child =>
    ui.row().child(ui.label().text(file.map((file) => file.name)));
  ui.list().records(files, row).scrollTo("a").records(numbers, (n) => ui.label().text(n.map(String)));
  ui.nativeHost().follow(count, (n) => n.toFixed()).follow(both, async () => {})
    .parts(() => [{ name: "a", text: "A", frame: { x: 0, y: 0, width: 1, height: 1 } }]);
  const isOnItsWay: boolean = ui.post(async () => {});
  ui.post(() => isOnItsWay);
  ui.copyText("a");
  ui.pasteText((text) => chosen.set([text]));
  ui.quit();
}

export function mistakesWithSignals(ui: Ui, files: Records<File>, count: State<number>): void {
  // @ts-expect-error the function gets a number
  count.map((text: string) => text);
  // @ts-expect-error a signal that is computed is not set
  count.map((n) => n).set(1);
  // @ts-expect-error a signal is no state
  const state: State<number> = count.map((n) => n);
  // @ts-expect-error a number is no signal
  count.combine(5, (a, b) => a + b);
  // @ts-expect-error a state of a number is updated to one
  count.update((n) => `${n}`);
  // @ts-expect-error a promise is no number
  count.update(async (n) => n);
  // @ts-expect-error a signal is no number
  count.set(count);
  // @ts-expect-error a state needs a value
  ui.state();
  // @ts-expect-error a key is a text
  ui.records([1, 2], (n) => n);
  // @ts-expect-error records have a key
  ui.records([1, 2]);
  // @ts-expect-error one number is no list
  ui.records(5, String);
  // @ts-expect-error records are no signal
  ui.label().text(files);
  // @ts-expect-error this is no File
  files.put({ name: "a" });
  // @ts-expect-error the new record is a File
  files.update("a", (file) => file.name);
  // @ts-expect-error a key is a text
  files.remove(5);
  // @ts-expect-error a comparison returns a number
  files.sort((a, b) => a.size > b.size);
  // @ts-expect-error a Table is no column of one
  files.keepSorted(ui.table(), (a, b) => a.size - b.size);
  // @ts-expect-error the keys are a signal
  files.selected(["a"]);
  // @ts-expect-error a signal does not change the records
  files.map((files) => files.push());
  // @ts-expect-error the texts are an array
  ui.table().records(files, (file) => file.name);
  // @ts-expect-error a row is a node
  ui.list().records(files, (file) => file.get().name);
  // @ts-expect-error a row cannot wait for something
  ui.list().records(files, async () => ui.label());
  // @ts-expect-error a Window is no row
  ui.list().records(files, () => ui.window());
  // @ts-expect-error a List shows records and no array
  ui.list().records([1], () => ui.label());
  // @ts-expect-error a Column shows no records
  ui.column().records(files, () => ui.label());
  // @ts-expect-error the function gets a number
  ui.nativeHost().follow(count, (text: string) => text);
  // @ts-expect-error only a NativeHost has a widget of the platform
  ui.label().follow(count, () => {});
  // @ts-expect-error a part has a text and a frame
  ui.nativeHost().parts(() => [{ name: "a" }]);
  // @ts-expect-error a handler that is called here is none
  ui.post(ui.quit());
  // @ts-expect-error a number is no text
  ui.copyText(5);
  // @ts-expect-error the text is no number
  ui.pasteText((n: number) => n);
  void state;
}

export function mistakes(ui: Ui, count: State<number>, name: State<string>): void {
  const label = ui.label();

  // Names.
  // @ts-expect-error there is no such kind
  ui.gauge();
  // @ts-expect-error a Label has no caption
  label.caption("a");
  // @ts-expect-error a Label has no gap
  label.gap(1);
  // @ts-expect-error a Window does not grow
  ui.window().width(1).grow(1);
  // @ts-expect-error "left" is no value of Align
  ui.column().align("left");

  // Events.
  // @ts-expect-error a Label has no click
  label.onClick(() => {});
  // @ts-expect-error a click has no payload
  ui.button().onClick((text: string) => text);
  // @ts-expect-error a TextInput changes to a text
  ui.textInput().onChange((value: boolean) => value);
  // @ts-expect-error a Checkbox changes to a boolean
  ui.checkbox().onChange((value: string) => name.set(value));
  // @ts-expect-error a handler is a function
  ui.button().onClick(name);

  // Children.
  // @ts-expect-error a Label has no children
  label.child(ui.label());
  // @ts-expect-error a Window is no child
  ui.column().child(ui.window());
  // @ts-expect-error this is no handle
  ui.column().child({ handle_: 1n });
  // A Row and a Column have the same methods, and only their marks differ.
  // @ts-expect-error a Row is no Column
  const column: Column = ui.row();
  // @ts-expect-error a text is no child
  ui.column().child("a");
  // @ts-expect-error a Window takes one child at a time
  ui.window().children(label, label);
  // @ts-expect-error a Window cannot be detached
  ui.window().detach();
  // @ts-expect-error a Window is closed and not destroyed
  ui.window().destroy();
  // @ts-expect-error a Label takes no focus
  label.focus();
  // @ts-expect-error a Label cannot be closed
  label.close();
  // @ts-expect-error a Window is in no ScrollView
  ui.window().scrollIntoView();
  // @ts-expect-error a Window has no context menu
  ui.window().contextMenu(ui.menu());
  // @ts-expect-error a Label is no Menu
  label.contextMenu(label);
  // @ts-expect-error a Column is no Menu
  label.contextMenu(ui.column());
  // @ts-expect-error a Window can be named by no Label
  label.names(ui.window());
  // @ts-expect-error a text is no node
  label.names("city");
  // @ts-expect-error a Dialog opens over a Window or a Dialog
  ui.dialog().open(label);
  // @ts-expect-error a Window is not opened
  ui.window().open(ui.window());

  // Values.
  // @ts-expect-error a number is no text
  label.text(1);
  // @ts-expect-error visible is a boolean
  label.visible(1);
  // @ts-expect-error a text is no boolean
  label.visible("false");
  // @ts-expect-error a text is no length
  label.width("3");
  // @ts-expect-error a gap cannot be "auto"
  ui.column().gap("auto");
  // @ts-expect-error a text is no list of texts
  ui.select().options("A4");
  // @ts-expect-error a number is no text
  ui.select().options(["A4", 5]);
  // @ts-expect-error insets are one number or four
  ui.column().padding([1, 2]);
  // @ts-expect-error "space-between" is a value of Justify only
  ui.column().align("space-between");

  // Signals.
  // @ts-expect-error a signal of a number is none of a text
  label.text(count);
  // @ts-expect-error a signal of a text is none of a boolean
  label.visible(name);
  // @ts-expect-error a gap follows a number
  ui.column().gap(name);
  // @ts-expect-error a state of a number takes no text
  count.set("a");
  // @ts-expect-error a node is no signal
  label.names(name);
}
