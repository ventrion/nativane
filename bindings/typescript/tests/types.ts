// What compiles, and what must not. `tsc --noEmit` is the test: a line under
// `@ts-expect-error` that compiles is an error of its own. Nothing here runs.

import type { Align, Column, Ui } from "../src/generated.ts";
import type { State } from "../src/signal.ts";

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
