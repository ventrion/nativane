// The TypeScript code of the skill for coding agents (`skills/nativane`): `cargo xtask gen`
// copies what stands between the markers into its reference. Here each part runs.

import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import {
  copyFileSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { Worker } from "node:worker_threads";

import { InterfaceError, type NativaneError } from "../src/errors.ts";
import type {
  Button,
  Column,
  Grid,
  Image,
  Label,
  List,
  MenuItem,
  ProgressBar,
  RadioGroup,
  Row,
  Select,
  Separator,
  Slider,
  Table,
  Tabs,
  TextArea,
  TextInput,
  Toggle,
  Ui,
  Window,
} from "../src/generated.ts";
import type { Child } from "../src/node.ts";
import { run } from "../src/run.ts";
import type { Signal, State } from "../src/signal.ts";
import { begin, perform } from "./running.ts";
import * as stepping from "./support.ts";

const ID = "dev.nativane.Reference";

function settingsWindow(ui: Ui): Window {
  // snippet: Window
  const window = ui.window().id("settings").title("Settings").width(320);
  const isAsked = ui.state(false);

  // With this handler the window stays open until `close` is called.
  const ask = () => {
    if (isAsked.get()) window.close();
    isAsked.set(true);
  };

  window.child(
    ui.column()
      .padding(16)
      .child(ui.label().text("Close the window again to leave.").visible(isAsked)),
  );
  // `onClosed` runs when the window is closed. The application ends with its last window.
  window.onCloseRequested(ask).onClosed(() => console.log("closed"));
  // end: Window
  return window;
}

function column(ui: Ui): Column {
  // snippet: Column
  const name = ui.textInput();
  const column = ui.column()
    .padding(16)
    .gap(8)
    .align("stretch")
    .justify("center")
    // The text of the Label is the name of the field, also for screen readers.
    .child(ui.label().text("Name").names(name))
    .child(name)
    // One node can leave the `align` of its container.
    .child(ui.button().text("Save").alignSelf("end"));
  // end: Column
  return column;
}

function row(ui: Ui): Row {
  // snippet: Row
  const row = ui.row()
    .gap(8)
    .align("center")
    .child(ui.textInput().accessibleLabel("Search").grow(1))
    .child(ui.button().text("Find"));
  // end: Row
  return row;
}

function grid(ui: Ui): Grid {
  // snippet: Grid
  const news = ui.state(false);
  // Cells are filled row by row. The column of the fields has `grow` and takes the rest of
  // the width, that of the labels is as wide as the widest.
  const name = ui.textInput();
  const city = ui.textInput();
  const form = ui.grid()
    .columns(2)
    .gap(8)
    .padding(16)
    .align("center")
    .child(ui.label().text("Name").names(name))
    .child(name.grow(1))
    .child(ui.label().text("City").names(city))
    .child(city.grow(1))
    // Takes both columns of a row of its own, and makes neither wider.
    .child(
      ui.checkbox()
        .text("Send me news")
        .checked(news)
        .onChange((isChecked) => news.set(isChecked))
        .columnSpan(2),
    );
  // end: Grid
  return form;
}

function scrollView(ui: Ui): Column {
  // snippet: ScrollView
  const lines = ui.column();
  // Lower than its content, it scrolls. With `grow` it takes the room there is.
  const log = ui.scrollView().id("log").height(200).child(lines);

  const addLine = () => {
    const line = ui.label().text("One more");
    lines.child(line);
    // Shows the new line, also if the user has scrolled up.
    line.scrollIntoView();
  };

  const add = ui.button().text("Add a line").onClick(addLine);
  const column = ui.column().align("stretch").child(log).child(add);
  // end: ScrollView
  return column;
}

function tabs(ui: Ui): Tabs {
  // snippet: Tabs
  const server = ui.column().padding(16).gap(8);
  const general = ui.column().padding(16).child(ui.checkbox().text("Start at login"));
  const page = ui.state("general");
  const settings = ui.tabs()
    .id("settings")
    // Which page is shown. Without a `value` it is the first, and the user chooses: an
    // application needs this only to know or to change the page.
    .value(page)
    .onChange((key) => page.set(key))
    .child(ui.tab().text("General").key("general").child(general))
    .child(ui.tab().text("Server").key("server").child(server));
  // Shows the other page. What is on the first one stays as it is.
  page.set("server");
  // end: Tabs
  return settings;
}

function tab(ui: Ui): Tabs {
  // snippet: Tab
  const unread = ui.state(3);
  // The `key` stays the same while the text changes. Without one, the text is the key.
  const inbox = ui.tab().key("inbox").text(unread.map((unread) => `Inbox (${unread})`));
  inbox.child(ui.scrollView().child(ui.column()));
  const sent = ui.tab().text("Sent").child(ui.column());
  const mail = ui.tabs().value("Sent").child(inbox).child(sent);
  // end: Tab
  return mail;
}

function label(ui: Ui): Column {
  // snippet: Label
  // The heading of a page, for the eyes and for screen readers.
  const title = ui.label().text("Downloads").style("title");
  const files = ui.state(3);
  const status = ui.label().id("status").text(files.map((files) => `${files} files`));
  // end: Label
  return ui.column().child(title).child(status);
}

function button(ui: Ui): Button {
  // snippet: Button
  const saved = ui.state(0);
  const save = ui.button()
    .id("save")
    .text("Save")
    .enabled(saved.map((saved) => saved < 3))
    .onClick(() => saved.update((saved) => saved + 1));
  // end: Button
  return save;
}

function textInput(ui: Ui): TextInput {
  // snippet: TextInput
  const name = ui.state("");
  const entered = ui.state("");
  const textInput = ui.textInput()
    .id("name")
    .accessibleLabel("Name")
    .placeholder("Your name")
    .value(name)
    // The state takes over what the user types. Without this, no edit stays.
    .onChange((text) => name.set(text))
    // Enter.
    .onSubmit(() => entered.set(name.get()));
  // end: TextInput
  return textInput;
}

function textArea(ui: Ui): TextArea {
  // snippet: TextArea
  const notes = ui.state("Milk\nBread");
  const textArea = ui.textArea()
    .id("notes")
    .accessibleLabel("Notes")
    // Four lines high without this.
    .grow(1)
    .value(notes)
    .onChange((text) => notes.set(text));
  // end: TextArea
  return textArea;
}

function checkbox(ui: Ui) {
  // snippet: Checkbox
  const isAccepted = ui.state(false);
  const terms = ui.checkbox()
    .id("terms")
    .text("I accept the terms")
    .checked(isAccepted)
    .onChange((isChecked) => isAccepted.set(isChecked));
  // end: Checkbox
  return terms;
}

function slider(ui: Ui): Slider {
  // snippet: Slider
  const volume = ui.state(30);
  const slider = ui.slider()
    .id("volume")
    .accessibleLabel("Volume")
    .step(5)
    .value(volume)
    .onChange((value) => volume.set(value));
  // end: Slider
  return slider;
}

function progressBar(ui: Ui): ProgressBar {
  // snippet: ProgressBar
  const done = ui.state(3);
  const progress = ui.progressBar()
    .id("upload")
    .accessibleLabel("Upload")
    .maximum(8)
    .value(done);
  // end: ProgressBar
  return progress;
}

function image(ui: Ui): Image {
  // snippet: Image
  const file = readFileSync(new URL("./logo.png", import.meta.url));
  const logo = ui.image().id("logo").accessibleLabel("Logo of Example").data(file).width(120);
  // end: Image
  return logo;
}

function toggle(ui: Ui): Toggle {
  // snippet: Toggle
  const isDark = ui.state(false);
  const dark = ui.toggle()
    .id("dark")
    .text("Dark mode")
    .checked(isDark)
    .onChange((isChecked) => isDark.set(isChecked));
  // end: Toggle
  return dark;
}

function dialog(ui: Ui, window: Window): Button {
  // snippet: Dialog
  const name = ui.state("notes.txt");

  const rename = () => {
    const text = ui.state(name.get());
    const dialog = ui.dialog().title("Rename");

    const confirm = () => {
      name.set(text.get());
      dialog.close();
    };

    const cancel = ui.button().text("Cancel").onClick(() => dialog.close());
    // Enter presses it, also in the text input.
    const ok = ui.button().text("Rename").primary(true).onClick(confirm);
    dialog.child(
      ui.column()
        .padding(16)
        .gap(12)
        .align("stretch")
        .child(
          ui.textInput()
            .accessibleLabel("Name")
            .value(text)
            .onChange((value) => text.set(value)),
        )
        .child(ui.row().gap(8).justify("end").children(cancel, ok)),
    );
    // Returns at once. Until the dialog is closed, the user cannot operate `window`.
    dialog.open(window);
  };

  const button = ui.button().id("rename").text("Rename").onClick(rename);
  // end: Dialog
  return button;
}

function message(ui: Ui, window: Window): void {
  const save = () => console.log("saved");

  // snippet: Message
  const saveAndClose = () => {
    save();
    window.close();
  };

  const ask = () => {
    ui.message()
      .title("Save the changes?")
      .text("They are lost otherwise.")
      .confirm("Save")
      .onConfirm(saveAndClose)
      .reject("Don't save")
      .onReject(() => window.close())
      // Without a handler, all stays as it is.
      .cancel("Cancel")
      // Returns at once: what follows the answer is in the handlers.
      .open(window);
  };

  window.onCloseRequested(ask);
  // end: Message
}

function openDialog(ui: Ui, window: Window): Button {
  const load = (path: string) => console.log(path);

  // snippet: OpenDialog
  const loadAll = (paths: string[]) => paths.forEach(load);

  const openFiles = () => {
    ui.openDialog()
      .extensions(["txt", "md"])
      .multiple(true)
      // Runs only if the user has chosen something, so `paths` has at least one.
      .onConfirm(loadAll)
      // Returns at once: the platform shows its dialog after this turn.
      .open(window);
  };

  const button = ui.button().id("open").text("Open…").onClick(openFiles);
  // end: OpenDialog
  return button;
}

function saveDialog(ui: Ui, window: Window): void {
  const save = (path: string) => console.log(path);

  // snippet: SaveDialog
  const saveTo = (path: string) => {
    // The platform has asked already whether to replace a file.
    save(path);
    window.close();
  };

  const saveAs = () => {
    ui.saveDialog()
      .fileName("notes.txt")
      .extensions(["txt"])
      .onConfirm(saveTo)
      // Without a handler for `cancel`, all stays as it is.
      .open(window);
  };

  const ask = () => {
    ui.message()
      .title("Save the changes?")
      .text("They are lost otherwise.")
      .confirm("Save…")
      .onConfirm(saveAs)
      .reject("Don't save")
      .onReject(() => window.close())
      .cancel("Cancel")
      .open(window);
  };

  window.onCloseRequested(ask);
  // end: SaveDialog
}

function menus(ui: Ui, window: Window, isChanged: State<boolean>): void {
  const save = () => isChanged.set(false);

  // snippet: Menu
  window
    .child(
      ui.menu()
        .text("File")
        .child(ui.menuItem().text("Save").shortcut("Ctrl+S").enabled(isChanged).onClick(save))
        .child(ui.separator())
        // Asks each window to close, as its button does.
        .child(ui.menuItem().role("quit")),
    )
    .child(
      ui.menu()
        .text("Edit")
        .child(ui.menuItem().role("undo"))
        .child(ui.menuItem().role("redo"))
        .child(ui.separator())
        .child(ui.menuItem().role("cut"))
        .child(ui.menuItem().role("copy"))
        .child(ui.menuItem().role("paste")),
    );
  // end: Menu
}

function menuItem(ui: Ui): MenuItem {
  // snippet: MenuItem
  const wraps = ui.state(true);
  const item = ui.menuItem()
    .text("Wrap lines")
    .checked(wraps)
    // `checked` shows a mark and nothing else: the handler changes it.
    .onClick(() => wraps.update((on) => !on));
  // end: MenuItem
  return item;
}

function select(ui: Ui): Select {
  // snippet: Select
  const paper = ui.state("A4");
  const format = ui.select()
    .id("format")
    .accessibleLabel("Paper")
    .options(["A4", "Letter", "Legal"])
    .value(paper)
    .onChange((chosen) => paper.set(chosen));
  // end: Select
  return format;
}

function radioGroup(ui: Ui): RadioGroup {
  // snippet: RadioGroup
  const sides = ui.state("One");
  const printed = ui.radioGroup()
    .id("sides")
    .accessibleLabel("Sides")
    .options(["One", "Both"])
    .value(sides)
    .onChange((chosen) => sides.set(chosen));
  // end: RadioGroup
  return printed;
}

interface File {
  readonly path: string;
  readonly name: string;
  readonly size: number;
}

const readFolder = (): File[] => [
  { path: "src/main.rs", name: "main.rs", size: 12 },
  { path: "src/lib.rs", name: "lib.rs", size: 4 },
];

const opened: (readonly string[])[] = [];
const openAll = (paths: readonly string[]) => opened.push(paths);

function table(ui: Ui): Table {
  // snippet: Table
  // Each has a key, a text that no other one has.
  const files = ui.records(readFolder(), (file) => file.path);
  // The keys of the selected records.
  const chosen = ui.state<string[]>([]);
  const table = ui.table()
    .id("files")
    .accessibleLabel("Files")
    .multiple(true)
    .child(ui.tableColumn().text("Name").grow(1))
    .child(ui.tableColumn().text("Size").width(90))
    .records(files, (file) => [file.name, `${file.size} kB`])
    .onChange((keys) => chosen.set(keys))
    // Enter, or a double click.
    .onSubmit(() => openAll(chosen.get()));
  const count = files.map((files) => `${files.length} files`);
  // Changes one row, and looks at nothing else.
  files.update("src/main.rs", (file) => ({ ...file, size: 13 }));

  // A right click selects the row first, so it is among the chosen ones.
  const remove = () => chosen.get().forEach((key) => files.remove(key));

  table.contextMenu(ui.menu().child(ui.menuItem().text("Delete").onClick(remove)));
  // end: Table
  ui.label().text(count);
  return table;
}

interface Task {
  readonly key: string;
  readonly title: string;
  readonly isDone: boolean;
}

const readTasks = (): Task[] => [
  { key: "1", title: "Buy milk", isDone: false },
  { key: "2", title: "Call Ada", isDone: false },
];

function taskList(ui: Ui): List {
  // snippet: List
  const tasks = ui.records(readTasks(), (task) => task.key);

  // Builds the row of one record, whose signal it gets. `ui.state` is an error in there: what
  // has to last belongs into the record.
  const row = (task: Signal<Task>) =>
    ui.checkbox()
      .text(task.map((task) => task.title))
      .checked(task.map((task) => task.isDone))
      .onChange((isDone) => tasks.put({ ...task.get(), isDone }));

  const rows = ui.list().id("tasks").accessibleLabel("Tasks").grow(1).records(tasks, row);
  // end: List
  return rows;
}

function sortedTable(ui: Ui): Table {
  // snippet: TableColumn
  const files = ui.records(readFolder(), (file) => file.path);
  const name = ui.tableColumn().id("name").text("Name").grow(1);
  const size = ui.tableColumn().id("size").text("Size").width(90);
  size.textAlign("end");

  // The application sorts, and says where the arrow is.
  const sortByName = () => {
    files.sort((a, b) => a.name.localeCompare(b.name));
    name.sort("ascending");
    size.sort("none");
  };

  const sortBySize = () => {
    files.sort((a, b) => b.size - a.size);
    size.sort("descending");
    name.sort("none");
  };

  name.onClick(sortByName);
  size.onClick(sortBySize);
  // end: TableColumn
  const table = ui.table().accessibleLabel("Sorted files").child(name).child(size);
  return table.records(files, (file) => [file.name, `${file.size} kB`]);
}

function separator(ui: Ui): Separator {
  // snippet: Separator
  const line = ui.separator().id("line");
  // end: Separator
  return line;
}

function nativeHost(ui: Ui, widget?: bigint): Child {
  // snippet: NativeHost
  const video = ui.nativeHost().id("video").accessibleLabel("Video").width(320).height(180);
  // `widget` is the address of a widget of the platform, see "Widgets of the platform".
  // Without one the host keeps its place, and is empty.
  if (widget !== undefined) video.content(widget);
  // end: NativeHost
  return video;
}

function states(ui: Ui): Column {
  // snippet: states
  const name = ui.state("");
  const isAccepted = ui.state(false);

  // Derived signals are computed, not set. `map` has one input, `combine` two.
  const greeting = name.map((name) => `Hello, ${name}`);
  const isComplete = name.combine(isAccepted, (name, isAccepted) => name !== "" && isAccepted);

  const textInput = ui.textInput().accessibleLabel("Name").value(name);
  textInput.onChange((text) => name.set(text));
  const terms = ui.checkbox().text("I accept the terms").checked(isAccepted);
  terms.onChange((isChecked) => isAccepted.set(isChecked));

  const clear = () => {
    name.set("");
    // `update` makes the new value of the present one.
    isAccepted.update(() => false);
  };

  const greet = ui.button()
    .text("Greet")
    .enabled(isComplete)
    .onClick(() => console.log("complete:", isComplete.get(), name.get()));
  const column = ui.column()
    .child(textInput)
    .child(terms)
    .child(ui.label().text(greeting))
    .child(ui.button().text("Clear").onClick(clear))
    .child(greet);
  // end: states
  return column;
}

function children(ui: Ui): Column {
  // snippet: children
  const list = ui.column().gap(4);
  const first = ui.label().text("First");
  const second = ui.label().text("Second");
  list.children(first, second);
  list.insert(0, ui.label().text("Before the first"));
  // Takes a node out. It keeps its state and can be a child again.
  second.detach();
  list.child(second);
  // Destroys a node: using it again is an error.
  first.destroy();
  // Destroys all children.
  list.clear();
  // end: children
  return list;
}

const examples: ((ui: Ui) => Child)[] = [
  column,
  grid,
  scrollView,
  tabs,
  tab,
  row,
  label,
  button,
  textInput,
  textArea,
  checkbox,
  toggle,
  slider,
  progressBar,
  image,
  select,
  radioGroup,
  table,
  sortedTable,
  taskList,
  separator,
  nativeHost,
  states,
  children,
];

test("every kind of node runs", async () => {
  await stepping.run(function* (ui) {
    settingsWindow(ui);
    const column = ui.column();
    const window = ui.window().child(column);
    column.child(dialog(ui, window));
    message(ui, window);
    column.child(openDialog(ui, window));
    saveDialog(ui, window);
    menus(ui, window, ui.state(true));
    window.child(ui.menu().child(menuItem(ui)));
    for (const example of examples) column.child(example(ui));
    yield;
  });
});

test("a table of files", async () => {
  await stepping.run(function* (ui) {
    // snippet: records
    const files = ui.records(readFolder(), (file) => file.path);
    const chosen = ui.state<string[]>([]);

    const table = ui.table()
      .grow(1)
      .child(
        ui.tableColumn()
          .text("Name")
          .grow(1)
          .onClick(() => files.sort((a, b) => a.name.localeCompare(b.name))),
      )
      .child(
        ui.tableColumn()
          .text("Size")
          .width(90)
          .textAlign("end")
          .onClick(() => files.sort((a, b) => a.size - b.size)),
      )
      .records(files, (file) => [file.name, `${file.size} kB`])
      .onChange((keys) => chosen.set(keys))
      .onSubmit(() => openAll(chosen.get()));

    // It follows the selection and the records.
    const size = files.selected(chosen).map((found) => found.reduce((sum, f) => sum + f.size, 0));
    const status = ui.label().text(size.map((size) => `${size} kB selected`));

    files.update("src/main.rs", (file) => ({ ...file, size: 14 }));
    // end: records
    ui.window().child(ui.column().child(table).child(status));
    yield;
    yield;
    const main = "src/main.rs=main.rs|14 kB";
    const lib = "src/lib.rs=lib.rs|4 kB";
    yield* stepping.until(() => stepping.rows(table).endsWith(`${main}, ${lib}`));
    stepping.perform(table, "select src/main.rs");
    yield;
    // The header of the column "Name".
    stepping.perform(stepping.childOf(table, 0), "click");
    yield;
    yield* stepping.until(() => stepping.rows(table).endsWith(`${lib}, *${main}`));
    assert.match(stepping.described(status), /14 kB selected/);
    opened.length = 0;
    stepping.perform(table, "submit");
    yield;
    assert.deepEqual(opened, [["src/main.rs"]]);
  });
});

test("a list of tasks", async () => {
  await stepping.run(function* (ui) {
    // snippet: list-records
    const tasks = ui.records(readTasks(), (task) => task.key);
    const open = tasks.map((tasks) => `${tasks.filter((task) => !task.isDone).length} open`);

    // The row is built once. What may change is bound to the signal of the record.
    const row = (task: Signal<Task>) => {
      const check = (isDone: boolean) => {
        tasks.update(task.get().key, (task) => ({ ...task, isDone }));
      };
      return ui.row()
        .child(
          ui.checkbox()
            .text(task.map((task) => task.title))
            .checked(task.map((task) => task.isDone))
            .onChange(check),
        )
        .child(ui.button().text("Remove").onClick(() => tasks.remove(task.get().key)));
    };

    const rows = ui.list().rowHeight(30).height(200).records(tasks, row);

    tasks.put({ key: "3", title: "Water the plants", isDone: false });
    tasks.sort((a, b) => a.title.localeCompare(b.title));
    rows.scrollTo("3");
    // end: list-records
    ui.window().child(ui.column().child(rows).child(ui.label().text(open)));
    yield;
    yield* stepping.until(() => stepping.childOf(rows, 2) !== 0n);
    assert.equal(open.get(), "3 open");
  });
});

test("the window stays open the first time", async (t) => {
  const printed = t.mock.method(console, "log", () => {});
  await stepping.run(function* (ui) {
    const window = settingsWindow(ui);
    yield;
    stepping.perform(window, "close");
    yield;
    assert.match(stepping.described(window), /Close the window/);
    stepping.perform(window, "close");
    yield;
  });
  assert.deepEqual(printed.mock.calls.map((call) => call.arguments), [["closed"]]);
});

test("a worker brings its result into the interface", { timeout: 20_000 }, async () => {
  let seen = "";
  await run(ID, (ui) => {
    // snippet: threads
    const status = ui.state("Loading ...");
    ui.label().text(status);

    // What a worker sends arrives on the thread of the application, like every event of Node.
    const worker = new Worker(new URL("./download.ts", import.meta.url));
    worker.on("message", (text: string) => status.set(text));
    // end: threads
    ui.window().child(ui.label().text(status));
    worker.on("message", () => {
      seen = status.get();
      ui.quit();
    });
  });
  assert.equal(seen, "Done");
});

test("a handler may wait", { timeout: 20_000 }, async () => {
  let loadButton!: Button;
  let statusLabel!: Label;
  let window!: Window;
  const running = begin(ID, (ui) => {
    // snippet: async
    const text = ui.state("");
    // Node goes on while the handler waits, and the window reacts meanwhile.
    const read = async () => text.set(await readFile(import.meta.filename, "utf8"));
    const load = ui.button().text("Load").onClick(read);
    const status = ui.label().text(text.map((text) => `${text.length} characters`));
    // end: async
    [loadButton, statusLabel] = [load, status];
    window = ui.window().child(ui.column().child(load).child(status));
  });
  await perform(loadButton, "click");
  const end = performance.now() + 10_000;
  while (stepping.described(statusLabel).includes('"0 characters"') && performance.now() < end) {
    await new Promise((done) => setImmediate(done));
  }
  assert.doesNotMatch(stepping.described(statusLabel), /"0 characters"/);
  window.close();
  await running;
});

test("wrong calls are thrown together or go to the handler", async () => {
  const build = (ui: Ui) => {
    const gone = ui.label();
    gone.destroy();
    gone.text("too late");
    ui.window().child(ui.column().gap(-1));
  };
  await assert.rejects(run(ID, build), (error: InterfaceError) => error.errors.length === 2);

  const printed: unknown[] = [];
  const { log } = console;
  console.log = (line: unknown) => printed.push(line);
  try {
    // snippet: errors
    // Two wrong calls: the use of a destroyed node, and a value out of range.
    const build = (ui: Ui) => {
      const gone = ui.label();
      gone.destroy();
      gone.text("too late");
      ui.window().child(ui.column().gap(-1));
    };

    try {
      // `onError` gets the errors that arise after the interface was built.
      await run("dev.nativane.Notes", build, { onError: (error) => console.log(error.message) });
    } catch (error) {
      // All wrong calls of the function that builds: nothing was shown.
      if (!(error instanceof InterfaceError)) throw error;
      for (const wrong of error.errors as NativaneError[]) console.log(wrong.message);
    }
    // end: errors
  } finally {
    console.log = log;
  }
  assert.equal(printed.length, 2);
  assert.match(String(printed[1]), /^Column\.gap: .* \(reference\.test\.ts:\d+\)$/);
});

test("a link is copied and pasted", { timeout: 20_000 }, async () => {
  let copyButton!: Button;
  let pasteButton!: Button;
  let pasted!: State<string>;
  let window!: Window;
  const running = begin(ID, (ui) => {
    // snippet: clipboard
    const copyLink = () => ui.copyText("https://nativane.dev");

    const address = ui.state("");
    // The function runs later, once. The text is empty without one, or if the user refuses.
    const pasteAddress = () =>
      ui.pasteText((text) => {
        if (text !== "") address.set(text);
      });

    const copy = ui.button().text("Copy link").onClick(copyLink);
    const paste = ui.button().text("Paste address").onClick(pasteAddress);
    // end: clipboard
    [copyButton, pasteButton, pasted] = [copy, paste, address];
    window = ui.window().child(ui.row().children(copy, paste));
  });
  await perform(copyButton, "click");
  await perform(pasteButton, "click");
  const end = performance.now() + 10_000;
  while (pasted.get() === "" && performance.now() < end) {
    await new Promise((done) => setImmediate(done));
  }
  assert.equal(pasted.get(), "https://nativane.dev");
  window.close();
  await running;
});

test("quitting closes every window", { timeout: 20_000 }, async () => {
  const closed: string[] = [];
  let quitButton!: Button;
  const running = begin(ID, (ui) => {
    // snippet: quit
    const quit = ui.button().text("Quit").onClick(() => ui.quit());
    // end: quit
    quitButton = quit;
    ui.window().onClosed(() => void closed.push("first")).child(quit);
    ui.window().onClosed(() => void closed.push("second"));
  });
  await perform(quitButton, "click");
  // It is fulfilled only because the click has ended the application.
  await running;
  assert.deepEqual(closed, ["first", "second"]);
});

// The skill gives these settings to whoever checks the types of an application.
test("the settings of the skill accept the example", { timeout: 60_000 }, (t) => {
  const here = (path: string) => fileURLToPath(new URL(path, import.meta.url));
  const packages = here("../node_modules/");
  const app = mkdtempSync(join(tmpdir(), "nativane-reference-"));
  t.after(() => rmSync(app, { recursive: true, force: true }));
  copyFileSync(here("../../../docs/reference/apps/tsconfig.json"), join(app, "tsconfig.json"));
  copyFileSync(here("../examples/tasks.ts"), join(app, "notes.ts"));
  writeFileSync(join(app, "package.json"), '{ "type": "module" }');
  // A junction on Windows, which needs no permission.
  const link = (target: string, name: string) => {
    mkdirSync(dirname(join(app, "node_modules", name)), { recursive: true });
    symlinkSync(target, join(app, "node_modules", name), "junction");
  };
  link(here(".."), "nativane");
  link(join(packages, "@types/node"), "@types/node");
  link(join(packages, "undici-types"), "undici-types");
  const typescript = createRequire(import.meta.url).resolve("typescript/package.json");
  const tsc = join(dirname(typescript), "bin/tsc");
  execFileSync(process.execPath, [tsc, "-p", app], { encoding: "utf8", stdio: "pipe" });
});
