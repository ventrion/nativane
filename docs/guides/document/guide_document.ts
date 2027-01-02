// The program of the guide "A document": a small text editor.

import { readFileSync, writeFileSync } from "node:fs";
import { basename } from "node:path";

import { run, type MenuItem, type State, type Ui, type Window } from "nativane";

// snippet: document
/** What the application knows, and what it can do with it. */
class Document {
  readonly ui: Ui;
  readonly window: Window;
  readonly text: State<string>;
  /** The path of the file, or empty before there is one. */
  readonly path: State<string>;
  readonly isChanged: State<boolean>;

  constructor(ui: Ui) {
    this.ui = ui;
    this.window = ui.window().id("main").width(480).height(320);
    this.text = ui.state("");
    this.path = ui.state("");
    this.isChanged = ui.state(false);
  }
  // end: document

  // snippet: leave
  /** Asks what to do with changes, if there are any, and then goes on. */
  leave(then: () => void): void {
    if (!this.isChanged.get()) {
      then();
      return;
    }
    this.ui.message()
      .id("unsaved")
      .title("Save the changes?")
      .text("They are lost otherwise.")
      .confirm("Save")
      .onConfirm(() => this.save(then))
      .reject("Don't save")
      .onReject(then)
      .cancel("Cancel")
      .open(this.window);
  }

  clear(): void {
    this.show("", "");
  }
  // end: leave

  // snippet: save
  save(then: () => void = () => {}): void {
    if (this.path.get() !== "") {
      this.write(this.path.get(), then);
      return;
    }
    this.ui.saveDialog()
      .id("save-dialog")
      .fileName("note.txt")
      .extensions(["txt"])
      .onConfirm((path) => this.write(path, then))
      .open(this.window);
  }

  write(path: string, then: () => void): void {
    try {
      writeFileSync(path, this.text.get());
    } catch (error) {
      this.tell("Cannot save the file", String(error));
      return;
    }
    this.path.set(path);
    this.isChanged.set(false);
    then();
  }
  // end: save

  // snippet: open
  open(): void {
    this.ui.openDialog()
      .id("open-dialog")
      .extensions(["txt"])
      .onConfirm((paths) => this.read(paths[0]!))
      .open(this.window);
  }

  read(path: string): void {
    let text: string;
    try {
      // Throws for bytes that are no UTF-8, and keeps a byte order mark.
      const decoder = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
      text = decoder.decode(readFileSync(path));
    } catch (error) {
      this.tell("Cannot open the file", String(error));
      return;
    }
    this.show(text, path);
  }

  show(text: string, path: string): void {
    this.text.set(text);
    this.path.set(path);
    this.isChanged.set(false);
  }

  tell(title: string, text: string): void {
    this.ui.message().id("error").title(title).text(text).open(this.window);
  }
  // end: open
}

function build(ui: Ui): void {
  const doc = new Document(ui);

  // snippet: window
  const change = (text: string) => {
    doc.text.set(text);
    doc.isChanged.set(true);
  };

  const text = ui.textArea()
    .id("text")
    .accessibleLabel("Text")
    .grow(1)
    .value(doc.text)
    .onChange(change)
    .focus();

  const title = (path: string, isChanged: boolean) =>
    (basename(path) || "Untitled") + (isChanged ? " (changed)" : "");

  const content = ui.column().padding(8).align("stretch").child(text);
  doc.window.title(doc.path.combine(doc.isChanged, title)).child(content);
  // end: window

  // snippet: menu
  const item = (id: string, text: string, keys: string, then: () => void): MenuItem =>
    ui.menuItem().id(id).text(text).shortcut(keys).onClick(then);

  doc.window.child(
    ui.menu()
      .text("File")
      .child(item("menu-new", "New", "Ctrl+N", () => doc.leave(() => doc.clear())))
      .child(item("menu-open", "Open…", "Ctrl+O", () => doc.leave(() => doc.open())))
      .child(item("menu-save", "Save", "Ctrl+S", () => doc.save()))
      .child(ui.separator())
      .child(ui.menuItem().id("menu-quit").role("quit")),
  );
  // end: menu

  // snippet: close
  // The button of the window and "Quit" both ask here.
  doc.window.onCloseRequested(() => doc.leave(() => doc.window.close()));
  // end: close
}

await run("dev.nativane.GuideDocument", build);
