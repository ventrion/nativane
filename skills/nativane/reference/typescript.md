<!-- Generated from the API of Nativane. Do not edit. -->
# Nativane in TypeScript

The API of Nativane for applications in TypeScript on Node, on Linux with GTK4, and on Windows and macOS with their own controls. [SKILL.md](../SKILL.md) has what holds for every language: the layout rules, and how to look at and operate a running application. `nativane skill install` puts this skill into your project; `cargo install --locked nativane-cli` installs the command.

Contents: [Install it](#install-it), [A whole application](#a-whole-application), [How it works](#how-it-works), [States and signals](#states-and-signals), [Rows that come and go](#rows-that-come-and-go), [Many records](#many-records), [Menus and shortcuts](#menus-and-shortcuts), [The clipboard](#the-clipboard), [Other threads](#other-threads), [Errors](#errors), [Quitting](#quitting), [Widgets of the platform](#widgets-of-the-platform), [In an application that you have](#in-an-application-that-you-have), [Node kinds](#node-kinds), [Shared properties](#shared-properties), [Other methods](#other-methods), [Enums](#enums).

## Install it

```sh
npm init --yes
npm pkg set type=module
npm install --save-exact nativane@0.2.0
```

The package brings the library and the addon for the platform along, so no compiler is needed. It needs Node 24 or later; on Linux also GTK 4.14 or later and glibc 2.39 or later, as in Ubuntu 24.04, Debian 13 and Fedora 40. This is an alpha: a new version may break an application, so keep the exact version, as `--save-exact` does.

Node runs TypeScript as it is. Start the application, here with the inspection switched on, which the library has by default:

```sh
NATIVANE_INSPECT=1 node notes.ts
```

```powershell
$env:NATIVANE_INSPECT = 1
node notes.ts
```

Node leaves the types out and checks none of them. To check them, install the compiler with `npm install --save-dev typescript @types/node`, put this `tsconfig.json` next to the application and run `npx tsc`:

```json
{
  "compilerOptions": {
    "module": "nodenext",
    "types": ["node"],
    "noEmit": true,
    "allowImportingTsExtensions": true,
    "erasableSyntaxOnly": true,
    "verbatimModuleSyntax": true
  }
}
```

`erasableSyntaxOnly` and `verbatimModuleSyntax` make the compiler refuse what Node cannot run, such as an `enum`, or an import of a type without the word `type`. Imports of your own files name them with `.ts`.

For what is not released yet, use a checkout of the repository, here in `../nativane`, and build the library with Rust 1.92 or later. That needs on Linux the development files of GTK (`libgtk-4-dev` on Debian), on Windows the build tools of Visual Studio, and on macOS the command line tools of Xcode (`xcode-select --install`). The addon, with which Node calls the library, is compiled from C with the headers of Node. Where Node has come without them, as from some distributions, they are fetched from nodejs.org. `npm install` of a folder makes a link to it, which is what Node needs: it runs no TypeScript from below `node_modules`, and through the link the files of the package are not there.

```sh
# The library of Nativane, and the addon with which Node calls it.
(cd ../nativane && cargo build -p nativane-ffi && scripts/typescript-addon.sh target/debug)
export NATIVANE_ADDON="$PWD/../nativane/target/debug/nativane.node"
# The application.
npm init --yes
npm pkg set type=module
npm install ../nativane/bindings/typescript
```

This is the same on macOS. On Windows, in the Developer PowerShell of Visual Studio for x64 (`Launch-VsDevShell.ps1 -Arch amd64 -HostArch amd64`). The headers and `node.lib` come from nodejs.org:

```powershell
cargo build -p nativane-ffi --manifest-path ..\nativane\Cargo.toml
mkdir node-files
node ..\nativane\scripts\node-files.mjs node-files
tar -xzf node-files\headers.tar.gz -C node-files --strip-components=3
cl -nologo -std:c11 -utf-8 -O2 -LD -I node-files -I ..\nativane\crates\nativane-ffi\include `
    ..\nativane\bindings\typescript\native\*.c -Fe:nativane.node `
    ..\nativane\target\debug\nativane_ffi.dll.lib node-files\node.lib user32.lib
# Windows looks for the library next to the addon.
copy ..\nativane\target\debug\nativane_ffi.dll .
$env:NATIVANE_ADDON = "$PWD\nativane.node"
npm init --yes
npm pkg set type=module
npm install ..\nativane\bindings\typescript
```

`NATIVANE_ADDON` has to be set wherever the application starts.

On macOS only the main thread of Node can have an application, not a worker. Command and Q asks every window to close, as the user does with its button. `NATIVANE_BACKGROUND=1` keeps its windows behind those of others and gives the application a clipboard of its own, so that it neither reads nor changes that of the user, for tests.

## A whole application

A list of tasks: Enter or the button adds one, a check box ticks it off, a button removes it, a label counts the open ones, and a filter hides those that are done.

```ts
import { run, type Row, type State, type Ui } from "nativane";

// Whether each task is done, by its number.
type Tasks = ReadonlyMap<number, boolean>;

// One row of the list. A function of its own, so that the handlers see this `number`. What
// removes the row takes its data out of the state too.
function taskRow(
  ui: Ui,
  number: number,
  title: string,
  tasks: State<Tasks>,
  isOpenOnly: State<boolean>,
): Row {
  const row = ui.row().id(`task-${number}`).gap(8).align("center");

  const tick = (isDone: boolean) => tasks.update((all) => new Map(all).set(number, isDone));

  const remove = () => {
    tasks.update((all) => new Map([...all].filter(([other]) => other !== number)));
    row.destroy();
  };

  return row
    .visible(isOpenOnly.combine(tasks, (openOnly, all) => !(openOnly && all.get(number))))
    .child(ui.checkbox().id(`done-${number}`).text(title).grow(1).onChange(tick))
    .child(ui.button().id(`remove-${number}`).text("Remove").onClick(remove));
}

await run("dev.nativane.Tasks", (ui) => {
  const made = ui.state(0);
  const tasks = ui.state<Tasks>(new Map());
  const draft = ui.state("");
  const isOpenOnly = ui.state(false);

  const list = ui.column().id("list").gap(4).align("stretch");
  const input = ui.textInput()
    .id("new")
    .accessibleLabel("New task")
    .placeholder("What is to do?")
    .grow(1)
    .value(draft)
    .onChange((text) => draft.set(text))
    .focus();

  // The same for Enter in the input and for the button.
  const add = () => {
    const title = draft.get().trim();
    if (title === "") return;
    const number = made.get() + 1;
    made.set(number);
    tasks.update((all) => new Map(all).set(number, false));
    list.child(taskRow(ui, number, title, tasks, isOpenOnly));
    draft.set("");
    input.focus();
  };

  input.onSubmit(add);

  const openCount = tasks.map((all) => [...all.values()].filter((isDone) => !isDone).length);

  ui.window().id("main").title("Tasks").width(360).child(
    ui.column()
      .padding(16)
      .gap(12)
      .align("stretch")
      .child(
        ui.row()
          .gap(8)
          .child(input)
          .child(
            ui.button()
              .id("add")
              .text("Add")
              .enabled(draft.map((text) => text.trim() !== ""))
              .onClick(add),
          ),
      )
      .child(list)
      .child(
        ui.row()
          .gap(8)
          .align("center")
          .child(ui.label().id("count").grow(1).text(openCount.map((count) => `${count} open`)))
          .child(
            ui.checkbox()
              .id("open-only")
              .text("Open only")
              .onChange((isChecked) => isOpenOnly.set(isChecked)),
          ),
      ),
  );
});
```

## How it works

- `run(id, build)` takes an id with at least two parts, such as `org.example.Notes`. It calls `build` with a `Ui`, shows what that has made, and gives a promise, which is fulfilled when the last window has closed. Node goes on meanwhile: timers, files and connections work. `build` cannot be `async`.
- `ui` makes everything: a method for each kind of node, `state`, `records` for a table, `post` and `quit`.
- A node is a handle with a method for each property and event. Each returns the node, so calls can be chained, and the same call changes the node later: `label.text("Done")`.
- A window takes one child, usually a column. A node is shown only once it is in a window.
- A number is a length in logical pixels, and equal insets on all sides. `[top, right, bottom, left]` sets each side, and `"auto"` is no fixed size.
- A handler is a function, and may be `async`. It replaces the handler set before. `Handler<T>` in the tables below is `(value: T) => unknown`, and `Handler` gets nothing.
- **A method given by itself loses its object:** `onChange(name.set)` fails when it runs. Write `onChange((text) => name.set(text))`.
- A number is not a text: `` `${n}` ``.
- Everything has types. An import that is only a type says so, as in `import { run, type State, type Ui } from "nativane"`.

## States and signals

`ui.state(value)` makes a `State`, which `set` and `update` change and `get` reads. The function of `update` returns the new value. `map` and `combine` derive a `Signal`, which is read only. A derived signal is computed again only when one of its inputs changes. So it is an error if its function reads another state, signal or records with `get`: name each with `combine`, as in `a.combine(b, f).combine(c, g)`. A function that computes cannot be `async`. A `State` is a `Signal` too, and every signal has `get`. A signal as a condition is always true, and in a text shows as `<State 1>`: call `get`. A property that is given a state or a signal follows it; a property that is given a value stops following.

State goes one way. A control that the user changes, such as a text input, check box, select or slider, and that follows a state needs `onChange` to set it, or what the user enters is undone. The values of a node cannot be read back from it: what the program needs later is in a state.

```ts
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
```

## Rows that come and go

A few entries are a column that gets a row for each, made in a handler and removed with `destroy`; for many there are [records](#many-records). Keep the data of all rows in one state, with an id for each, as `Tasks` above; what removes a row changes the state and destroys the row.

```ts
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
```

## Many records

A [Table](#table) shows texts of 100,000 items as easily as of ten: it asks only for those in view. The items are `Records`, made by `ui.records(items, key)`; `key` returns a string that belongs to one item alone, such as a path. Everything about one of them uses this key, never a position. A change looks only at the item that it is about, so do not keep such a list in a state.

The function of `records(files, ...)` returns the texts of one record, in an array with one for each column. It only computes: it changes nothing. If it uses something else, such as a unit that the user chooses, call `records` again when that changes; selection and position stay.

```ts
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
```

| Method | What it does |
|---|---|
| `get(key)` | The record, or `undefined`. |
| `put(record)` | Replaces the one with the same key, or adds it at the end. |
| `insert(index, record)` | Adds it at this place. |
| `update(key, function)` | Replaces one by what the function makes of it, and returns whether there was one. The key stays the same. |
| `remove(key)` | Takes it out, and returns whether there was one. |
| `sort(compare)` | Sorts them by a comparison, as that of `Array.sort`. Records that come later are not sorted in. |
| `keepSorted(column, compare)` | A click on the header of the column sorts them by this comparison, and they stay sorted, see below. |
| `set(records)` | Replaces all. |
| `all()` | A new array of all of them, in their order, as to save them. |
| `map(function)` | A signal of all of them, in an array that is read only, for example for their number. |
| `selected(keys)` | A signal of the records with the keys of another signal, an array in their order. What is gone is not in it. |

A record is the object itself, not a copy: one that is changed in place has to go through `put` or `update`, or no Table learns of it. Read-only fields and `{ ...record, size: 13 }` avoid that.

Two records with the same key, or an empty key, are an error, which changes nothing, and so is an `update` of a record that was replaced while its function ran. `get`, `update` and `remove` of a key that is gone do nothing. If the function for the texts throws, or returns another number of them, the rows stay empty and `onError` learns of it. `insert` and `remove` move every record after theirs, so take many out with one `set` of those that stay.

**Kept sorted.** Call `keepSorted` once for each column. The first one named sorts at the start; a click on another sorts by that, a second click on the same one reverses, and the arrow shows it. Equal records keep their order, also reversed, the selection stays with its records, and the column's own click handler runs after the sort. A new, changed or replaced record goes to its place, so `sort` and `insert` are errors from then on. Do not sort by hand.

A [List](#list) shows the same records as rows of nodes:

```ts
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
```

## Menus and shortcuts

The menu bar and its items are described under [Menu](#menu) and [MenuItem](#menuitem).

`contextMenu` gives any node that is in a container a Menu of its own, which opens with the right button; the [Table](#table) has an example. It is no child of the node, goes with it, and needs no `text`. Its items are those of the bar, but a shortcut there is only shown.

A shortcut is a text such as `"Ctrl+Shift+S"`: `Ctrl` (Command on macOS), `Alt` and `Shift`, then a letter, a digit, `Plus`, `Minus`, `F1` to `F12`, `Delete`, `Enter`, an arrow (`Up`, `Down`, `Left`, `Right`), `Home`, `End`, `PageUp` or `PageDown`. A letter, a digit, `Plus` and `Minus` need `Ctrl`. Those of text fields, such as `Ctrl+C`, and `Ctrl+Q` belong to the roles and are an error here. The control with the focus comes first, so `Delete` deletes a character while the user types in a TextInput.

## The clipboard

`ui.copyText("…")` puts a text on the clipboard, for a button "Copy link", and `ui.pasteText(function)` reads the one that is there. Text fields copy and paste by themselves. The function runs once and never inside the call: many platforms answer later, and some ask the user before a program may read. It gets an empty text if there is none or the platform refuses. `onError` is told why, if the platform says it. Each line break is `\n`. On Linux a text that was copied is gone when the application ends, unless the desktop has a clipboard manager, as the large ones do.

```ts
const copyLink = () => ui.copyText("https://nativane.dev");

const address = ui.state("");
// The function runs later, once. The text is empty without one, or if the user refuses.
const pasteAddress = () =>
  ui.pasteText((text) => {
    if (text !== "") address.set(text);
  });

const copy = ui.button().text("Copy link").onClick(copyLink);
const paste = ui.button().text("Paste address").onClick(pasteAddress);
```

## Other threads

No other thread of Node can call the application. A worker sends a message instead, with `parentPort.postMessage` of `node:worker_threads`, which arrives on the thread of the application by itself. A handler that computes for long stops the whole interface, as it stops everything in Node, so give that to a worker. One that only waits, for a file or a server, is `async` and stops nothing. `post` runs a function without arguments in the next turn of the application, and is rarely needed; it returns `false` once the application has ended. The process goes on while a worker runs, also after the application: to stop one, `terminate` it in `onClosed` of the window.

```ts
const status = ui.state("Loading ...");
ui.label().text(status);

// What a worker sends arrives on the thread of the application, like every event of Node.
const worker = new Worker(new URL("./download.ts", import.meta.url));
worker.on("message", (text: string) => status.set(text));
```

What the handler does after an `await` is a call like any other. The user may have closed the window by then: calls after the end do nothing and throw nothing.

```ts
const text = ui.state("");
// Node goes on while the handler waits, and the window reacts meanwhile.
const read = async () => text.set(await readFile(import.meta.filename, "utf8"));
const load = ui.button().text("Load").onClick(read);
const status = ui.label().text(text.map((text) => `${text.length} characters`));
```

## Errors

A wrong call of a method of nodes and states throws nothing, also if an argument has the wrong type. The promise of `run` is rejected with an `InterfaceError`, which has all wrong calls of the build function in `errors`, and nothing is shown. Later ones, what handlers throw and what their promises are rejected with go to `onError` of the third argument of `run`, or to stderr, and the application goes on. An error is a `NativaneError` with `method`, `reason`, `file` and `line`; it reads `Column.gap: property "gap" takes numbers >= 0, not -1 (notes.ts:14)`. What does throw: `get` of a signal that has no value, and `map`, `combine`, `update` of a state and sorting when their function throws.

```ts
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
```

## Quitting

The application ends when its last window closes. `ui.quit()` closes all windows without asking `onCloseRequested`. It does not wait for posted functions, which then do not run; `ui.post(() => ui.quit())` ends after them:

```ts
const quit = ui.button().text("Quit").onClick(() => ui.quit());
```

Ctrl-C calls `quit`, and the exit code is 130; a program that listens for `SIGINT` itself decides itself. `process.exit`, and an exception or a rejected promise outside of all handlers, end the process without `onClosed`.

`window.close()` closes one window, without asking. To ask before the user closes a window, give it `onCloseRequested`, as in the example of [Window](#window). A MenuItem with the role "quit" asks each window in the same way.

## Widgets of the platform

For a chart, a rating or a diagram with parts that the user chooses, take [the canvas](https://nativane.dev/docs/canvas/), the package `@nativane/canvas`. What else no kind of node offers, such as a video, is a widget of the platform in a `NativeHost`. Before you write a control that draws itself, read [A control of your own](own-control-typescript.md): it has the code for each platform, with keys, focus, a name for screen readers, dark colours and animation. [Show 3D](https://github.com/ventrion/nativane/blob/main/docs/guides/3d.md) has the graphics card draw, with OpenGL, Direct3D or Metal.

`host.content(widget)` takes the address of a widget, a `bigint`, and shows it in the host. A wrong address ends the program. `host.removeContent()` takes the widget out again. `host.follow(signal, show)` has the widget follow a state, and `host.parts(tell)` tells an agent what is in it. JavaScript cannot call C by itself: the package [koffi](https://koffi.dev/) does, as `bigint` for a pointer and `null` for 0. It closes your library when Node ends, which crashes if a thread still runs in it: end its threads before, or on Linux link it with `-z nodelete`. In a timer or after an `await`, call nothing with it that waits for the user in a loop of its own, such as `MessageBoxW`: handlers that Nativane would call meanwhile do not run, which is an error of `run`. In a handler, before the first `await`, they run after it. For a question to the user there is [Message](#message). A control that draws itself is best written in C, or in Objective-C on macOS, and built as a library beside the program.

On Linux it is one of GTK. The GTK that the program uses is the one that `koffi.load` finds:

```ts
// The functions of GTK that this takes, with the package koffi: `npm install koffi`.
const gtk = koffi.load("libgtk-4.so.1");
const newScale = gtk.func(
  "void *gtk_scale_new_with_range(int orientation, double min, double max, double step)",
);
const getValue = gtk.func("double gtk_range_get_value(void *range)");
const setValue = gtk.func("void gtk_range_set_value(void *range, double value)");
const connect = gtk.func(
  "unsigned long g_signal_connect_data(void *instance, str signal, void *handler, " +
    "void *data, void *destroy, int flags)",
);

const volume = ui.state(50);
const scale = newScale(0, 0, 100, 1) as bigint;
// What happens in the widget comes into the interface through a state.
const type = koffi.pointer(koffi.proto("void", ["void *", "void *"]));
const changed = koffi.register(() => volume.set(getValue(scale) as number), type);
connect(scale, "value-changed", changed, null, null, 0);

// A widget asks for little space, so say what it gets.
const host = ui.nativeHost()
  .id("volume")
  .width(240)
  .height(40)
  .content(scale)
  // What changes the state gets to the widget through this.
  .follow(volume, (value) => setValue(scale, value));
const mute = ui.button().text("Mute").onClick(() => volume.set(0));
const label = ui.label().text(volume.map((volume) => `${volume.toFixed(0)} %`));
return ui.column().child(host).child(label).child(mute);
```

On Windows it is a window, given by its `HWND`. `control` from `nativane/win32` makes one of the controls that Windows has:

```ts
// The class "SysMonthCal32" with no text, and the natural size in logical pixels. With
// WS_TABSTOP, Tab stops at it. From "nativane/win32".
const WS_TABSTOP = 0x00010000;
const calendar = control(ui, "SysMonthCal32", "", WS_TABSTOP, 230, 165);
const host = ui.nativeHost().id("calendar").content(calendar);
```

An `HWND` of any other origin is a child window of the thread of the application whose parent is `HWND_MESSAGE`. It belongs to the application, which destroys it once the host has let it go. What a control tells its parent, such as `WM_NOTIFY`, comes back to the control with `OCM__BASE` added to the number of the message, where a procedure set with `SetWindowSubclass` gets it.

On macOS it is a view of AppKit:

```ts
// The runtime of Objective-C, with the package koffi: `npm install koffi`.
const objc = koffi.load("/usr/lib/libobjc.A.dylib");
const classOf = objc.func("void *objc_getClass(const char *name)");
const selector = objc.func("void *sel_registerName(const char *name)");
const send = objc.func("void *objc_msgSend(void *object, void *selector)");

const picker = send(classOf("NSDatePicker"), selector("new")) as bigint;
const host = ui.nativeHost().id("date").content(picker);
// The host keeps it now, so what `new` has made is let go.
send(picker, selector("release"));
```

Any `NSView` that is in no other view will do, and the host keeps it. Its natural size is what AppKit knows of it, and otherwise the size that it has when it comes, so a view that only draws is made with a frame, or the node gets a width and a height.

A widget that several applications need is best [an extension](https://github.com/ventrion/nativane/blob/main/docs/extensions.md), a package with a handle like those of Nativane.

## In an application that you have

TypeScript has no `start` yet, only `run`, so a program that has windows and a loop of its own cannot show a page of Nativane from TypeScript.

## Node kinds

The kinds are `Window`, `Dialog`, `Message`, `OpenDialog`, `SaveDialog`, `Column`, `Row`, `Grid`, `ScrollView`, `Tabs`, `Tab`, `Label`, `Button`, `TextInput`, `TextArea`, `Checkbox`, `Toggle`, `Slider`, `ProgressBar`, `Image`, `Select`, `RadioGroup`, `Table`, `TableColumn`, `Separator`, `Menu`, `MenuItem`, `List`, `NativeHost`. A method that takes `Property<T>` takes a value, or a signal that the property then follows. Each method for a property or an event returns the node.

### Window

A top-level window of the application.

`width` and `height` are the first size of its content, not a limit: a window is never smaller than its content needs, it grows when content is added, and the user can resize it. It takes one child, usually a Column, and any number of Menus besides. Without a handler for `onCloseRequested` it closes when the user asks; with one it stays open until the handler calls `close`. The application ends when its last window closes.

`ui.window()` makes one, a `Window`. It takes one child.

| Property | Default | What it is |
|---|---|---|
| `title(value: Property<string>)` | `""` | Title of the window; of a Message, the question or what has happened, in a few words; of an OpenDialog or a SaveDialog, what the file is for, or nothing for the platform's own words. |
| `width(value: Property<Length>)` | `"auto"` | Width in logical pixels; for a Window or Dialog, the initial content width. |
| `height(value: Property<Length>)` | `"auto"` | Height in logical pixels; for a Window or Dialog, the initial content height. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `onCloseRequested(handler)` | `Handler` | The user asked to close the window; with a handler the window stays open. |
| `onClosed(handler)` | `Handler` | The window was closed. |

[Other methods](#other-methods): `child(node)`, `close()`.

```ts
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
```

### Dialog

A small window over another one, which the user cannot operate meanwhile.

Ask for anything with a Dialog: give it one child and `open` it over the window, its owner, which the user cannot operate meanwhile. What follows belongs into the handlers of its buttons, which call `close`. A Button with `primary` is the one that Enter presses. It closes on request as a Window does, so `onCloseRequested` decides if it has a handler.

On macOS it has no title bar: its title is a line above its child.

`ui.dialog()` makes one, a `Dialog`. It takes one child.

| Property | Default | What it is |
|---|---|---|
| `title(value: Property<string>)` | `""` | Title of the window; of a Message, the question or what has happened, in a few words; of an OpenDialog or a SaveDialog, what the file is for, or nothing for the platform's own words. |
| `width(value: Property<Length>)` | `"auto"` | Width in logical pixels; for a Window or Dialog, the initial content width. |
| `height(value: Property<Length>)` | `"auto"` | Height in logical pixels; for a Window or Dialog, the initial content height. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `onCloseRequested(handler)` | `Handler` | The user asked to close the window; with a handler the window stays open. |
| `onClosed(handler)` | `Handler` | The window was closed. |

[Other methods](#other-methods): `child(node)`, `open(owner)`, `close()`.

```ts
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
```

### Message

A question to the user, or something to tell, in the platform's own form, over a window that cannot be operated meanwhile. The first answer destroys it, after its handler.

Ask a question with up to three answers, or tell something, with a Message, which `open` shows over a window. The button that confirms is always there, and an empty text for it is "OK"; `reject` and `cancel` are there if they have a text. It is answered once: the handler of the first answer runs, and then the Message is destroyed. Enter confirms, and Escape cancels if there is `cancel`. There is no call that waits for the answer: it would stop the interface.

`ui.message()` makes one, a `Message`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `title(value: Property<string>)` | `""` | Title of the window; of a Message, the question or what has happened, in a few words; of an OpenDialog or a SaveDialog, what the file is for, or nothing for the platform's own words. |
| `text(value: Property<string>)` | `""` | Text the node shows. |
| `confirm(value: Property<string>)` | `"OK"` | Text of the button that confirms, which is always there: an empty text is "OK". |
| `reject(value: Property<string>)` | `""` | Text of the button that says no, such as "Don't save"; empty means that there is none. |
| `cancel(value: Property<string>)` | `""` | Text of the button that leaves everything as it is; empty means that there is none. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `onConfirm(handler)` | `Handler` | The user confirmed, with the button or with Enter, or chose files or a place for one. |
| `onReject(handler)` | `Handler` | The user chose the button that says no. |
| `onCancel(handler)` | `Handler` | The user cancelled, with the button or with Escape. Also a dialog for files that chose nothing which can be used. |

[Other methods](#other-methods): `open(owner)`, `destroy()`.

```ts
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
```

### OpenDialog

The platform's dialog in which the user chooses files or folders that there are, over a window that cannot be operated meanwhile. The first answer destroys it, after its handler.

`open` shows it over a window. The handler of `onConfirm` gets full paths; reading and writing is up to the application. `onCancel` runs for everything else that ends the dialog on the user's side. It is answered once, and the node is destroyed after the handler. With `extensions` only files that end in one of them are offered, and without any, all are.

`ui.openDialog()` makes one, a `OpenDialog`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `title(value: Property<string>)` | `""` | Title of the window; of a Message, the question or what has happened, in a few words; of an OpenDialog or a SaveDialog, what the file is for, or nothing for the platform's own words. |
| `extensions(value: Property<readonly string[]>)` | none | Which files are offered, by what comes after the last dot of their names, such as `txt`, without a dot. Without any, all. |
| `multiple(value: Property<boolean>)` | `false` | Whether several rows can be selected, or several files chosen. Without it, a Table shows the first of several in `selection`. |
| `folder(value: Property<boolean>)` | `false` | Whether the user chooses folders instead of files; `extensions` has no meaning then. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `onConfirm(handler)` | `Handler<string[]>` | The user confirmed, with the button or with Enter, or chose files or a place for one. The handler gets `paths`: The full path of each file or folder that was chosen, at least one. |
| `onCancel(handler)` | `Handler` | The user cancelled, with the button or with Escape. Also a dialog for files that chose nothing which can be used. |

[Other methods](#other-methods): `open(owner)`, `destroy()`.

```ts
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
```

### SaveDialog

The platform's dialog in which the user says where a file goes and what it is called, over a window that cannot be operated meanwhile. It writes nothing. The first answer destroys it, after its handler.

`open` shows it over a window. The handler of `onConfirm` gets the full path; writing is up to the application. It asks before it replaces a file, so the application does not ask again. `file_name` is a name alone, without a folder. It is answered once, and the node is destroyed after the handler.

`ui.saveDialog()` makes one, a `SaveDialog`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `title(value: Property<string>)` | `""` | Title of the window; of a Message, the question or what has happened, in a few words; of an OpenDialog or a SaveDialog, what the file is for, or nothing for the platform's own words. |
| `extensions(value: Property<readonly string[]>)` | none | Which files are offered, by what comes after the last dot of their names, such as `txt`, without a dot. Without any, all. |
| `fileName(value: Property<string>)` | `""` | The name that the file has if the user gives no other: a name alone, without a folder. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `onConfirm(handler)` | `Handler<string>` | The user confirmed, with the button or with Enter, or chose files or a place for one. The handler gets `path`: The full path of the file, which need not exist. The user has agreed to replace it if it does. |
| `onCancel(handler)` | `Handler` | The user cancelled, with the button or with Escape. Also a dialog for files that chose nothing which can be used. |

[Other methods](#other-methods): `open(owner)`, `destroy()`.

```ts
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
```

### Column

Lays out its children from top to bottom.

`gap` is the space between its children and `padding` that around them, in logical pixels. `align` is `start` by default, so children keep their natural size: set it to `stretch` where fields, rows and buttons should fill the width. Give `grow` 1 to the child that takes the rest of the height. A child that is hidden with `visible` false takes no space and no gap.

`ui.column()` makes one, a `Column`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `gap(value: Property<number>)` | `0` | Space between adjacent children in logical pixels. Smallest: `0`. |
| `padding(value: Property<Insets>)` | 0 on all sides | Space between the container's edges and its children. Smallest: `0`. |
| `align(value: Property<Align>)` | `"start"` | Placement of the children on the cross axis; in a Grid, of each child in its row. |
| `justify(value: Property<Justify>)` | `"start"` | Distribution of the children on the main axis. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `child(node)`, `children(first, second)`, `insert(index, node)`, `clear()`, `scrollIntoView()`, `contextMenu(menu)`, `removeContextMenu()`, `detach()`, `destroy()`.

```ts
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
```

### Row

Lays out its children from left to right.

`gap` is the space between its children and `padding` that around them, in logical pixels. Give `grow` 1 to the child that takes the rest, such as the TextInput next to a Button. `grow` and `justify` do nothing in a Row that is only as wide as its children, as it has no free space: stretch the Row. A child that is hidden with `visible` false takes no space and no gap.

`ui.row()` makes one, a `Row`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `gap(value: Property<number>)` | `0` | Space between adjacent children in logical pixels. Smallest: `0`. |
| `padding(value: Property<Insets>)` | 0 on all sides | Space between the container's edges and its children. Smallest: `0`. |
| `align(value: Property<Align>)` | `"start"` | Placement of the children on the cross axis; in a Grid, of each child in its row. |
| `justify(value: Property<Justify>)` | `"start"` | Distribution of the children on the main axis. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `child(node)`, `children(first, second)`, `insert(index, node)`, `clear()`, `scrollIntoView()`, `contextMenu(menu)`, `removeContextMenu()`, `detach()`, `destroy()`.

```ts
const row = ui.row()
  .gap(8)
  .align("center")
  .child(ui.textInput().accessibleLabel("Search").grow(1))
  .child(ui.button().text("Find"));
```

### Grid

Lays out its children in rows and columns, which they fill row by row. A column that has a child with `grow` takes the rest of the width.

Its rows have `columns` cells each, and an invisible child takes none. A column is as wide as its widest child, unless one of them has `grow`: then it takes a share of the rest of the width. A form is a Grid of two columns, a Label and its field by turns, with `grow` 1 on the fields. `column_span` lets a child take several columns of its row, and has no effect outside a Grid. A ScrollView in a Grid needs a `height` or `max_height` to scroll.

`ui.grid()` makes one, a `Grid`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `columns(value: Property<number>)` | `1` | How many columns the Grid has. The whole part counts, and no more than 1,000. Smallest: `1`. |
| `gap(value: Property<number>)` | `0` | Space between adjacent children in logical pixels. Smallest: `0`. |
| `padding(value: Property<Insets>)` | 0 on all sides | Space between the container's edges and its children. Smallest: `0`. |
| `align(value: Property<Align>)` | `"start"` | Placement of the children on the cross axis; in a Grid, of each child in its row. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `child(node)`, `children(first, second)`, `insert(index, node)`, `clear()`, `scrollIntoView()`, `contextMenu(menu)`, `removeContextMenu()`, `detach()`, `destroy()`.

```ts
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
```

### ScrollView

Shows one child, which may be larger than the view, and lets the user scroll it.

Put what may not fit into a ScrollView: it takes one child, usually a Column, and scrolls along its `axis`. Let it fill its container in the direction in which it scrolls, with `grow` 1 along that direction or `align` `stretch` across it, or give it a `height`; the containers around it fill theirs in the same way. Then it takes what the others leave, at least 100 pixels, and else it is as large as its content. `scrollIntoView` shows a node.

`ui.scrollView()` makes one, a `ScrollView`. It takes one child.

| Property | Default | What it is |
|---|---|---|
| `axis(value: Property<ScrollAxis>)` | `"vertical"` | Direction in which the content scrolls; in the other one it fills the view. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `child(node)`, `scrollIntoView()`, `contextMenu(menu)`, `removeContextMenu()`, `detach()`, `destroy()`.

```ts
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
```

### Tabs

Shows one of several pages, and a row of tabs with which the user chooses another. Without a `value` that names one, it is the first.

`value` names the page that is shown, by its `key`, or by its text if it has none; an empty or unknown one shows the first visible page. `onChange` comes when the user has chosen another page. All pages exist at once and keep their state, but what is on a page that is not shown counts as hidden. The Tabs are as large as the largest page, so put a long page into a ScrollView.

`ui.tabs()` makes one, a `Tabs`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `value(value: Property<string>)` | `""` | What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `onChange(handler)` | `Handler<string>` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

[Other methods](#other-methods): `child(node)`, `children(first, second)`, `insert(index, node)`, `clear()`, `focus()`, `scrollIntoView()`, `contextMenu(menu)`, `removeContextMenu()`, `detach()`, `destroy()`.

```ts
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
```

### Tab

A page of Tabs, with the text of its tab.

It takes one child. Give it a `key` where its text changes, as in "Inbox (3)": without one, the page that is shown has another name then. Its child fills it like the child of a Window, and what sticks out is cut off. Where it needs more, put a Column into it.

`ui.tab()` makes one, a `Tab`. It takes one child.

| Property | Default | What it is |
|---|---|---|
| `text(value: Property<string>)` | `""` | Text the node shows. |
| `key(value: Property<string>)` | `""` | What the `value` of the Tabs calls this page; empty means its `text`. It is one line: the core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control).

[Other methods](#other-methods): `child(node)`, `detach()`, `destroy()`.

```ts
const unread = ui.state(3);
// The `key` stays the same while the text changes. Without one, the text is the key.
const inbox = ui.tab().key("inbox").text(unread.map((unread) => `Inbox (${unread})`));
inbox.child(ui.scrollView().child(ui.column()));
const sent = ui.tab().text("Sent").child(ui.column());
const mail = ui.tabs().value("Sent").child(inbox).child(sent);
```

### Label

A piece of read-only text.

Leave its height to the layout: what does not fit is cut off, and the inspection reports `text_clipped`. An empty Label is one line high and has no width. `wrap` is true by default.

`style` makes it a heading, which screen readers find as one: `title` for that of a page, `heading` for that of a section. `names` takes the control beside it, or a container, whose name for screen readers is then the text of the Label, unless it has an `accessible_label`. A second Label for the same control is an error.

`ui.label()` makes one, a `Label`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `text(value: Property<string>)` | `""` | Text the node shows. |
| `wrap(value: Property<boolean>)` | `true` | Whether the text breaks into several lines when it does not fit. A TextArea without it scrolls sideways. |
| `style(value: Property<TextStyle>)` | `"body"` | Whether the text is a heading, for the eyes and for screen readers. |
| `names(value: Child)` | none | The node that the text of the Label names for assistive technology, as if it were its `accessible_label`, which wins if there is one. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `scrollIntoView()`, `contextMenu(menu)`, `removeContextMenu()`, `detach()`, `destroy()`.

```ts
// The heading of a page, for the eyes and for screen readers.
const title = ui.label().text("Downloads").style("title");
const files = ui.state(3);
const status = ui.label().id("status").text(files.map((files) => `${files} files`));
```

### Button

A push button.

Its `onClick` runs when the user presses it. `primary` marks the one that Enter presses in its Window or Dialog, and gives it the colour that the platform has for such a button. The control with the focus comes first, so a Button with the focus presses itself. A key that is held down counts once.

`ui.button()` makes one, a `Button`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `text(value: Property<string>)` | `""` | Text the node shows. |
| `primary(value: Property<boolean>)` | `false` | Whether Enter presses this button in its window, unless the control with the focus takes the key. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `onClick(handler)` | `Handler` | The user activated the button, the header of a column or the item of a menu. |

[Other methods](#other-methods): `focus()`, `scrollIntoView()`, `contextMenu(menu)`, `removeContextMenu()`, `detach()`, `destroy()`.

```ts
const saved = ui.state(0);
const save = ui.button()
  .id("save")
  .text("Save")
  .enabled(saved.map((saved) => saved < 3))
  .onClick(() => saved.update((saved) => saved + 1));
```

### TextInput

A single-line text field.

`onChange` gets the text that the user has made, and `onSubmit` runs for Enter. A TextInput without a handler for `onSubmit` leaves Enter to the primary button. It has no `text` of its own, so have the Label beside it name it with `names`, or give it an `accessible_label`: a `placeholder` is not a name.

`ui.textInput()` makes one, a `TextInput`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `value(value: Property<string>)` | `""` | What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |
| `placeholder(value: Property<string>)` | `""` | Hint shown while the text input is empty. The core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `onChange(handler)` | `Handler<string>` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |
| `onSubmit(handler)` | `Handler` | The user confirmed the text input, or the selected rows. |

[Other methods](#other-methods): `focus()`, `scrollIntoView()`, `contextMenu(menu)`, `removeContextMenu()`, `detach()`, `destroy()`.

```ts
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
```

### TextArea

A text field with several lines, which scrolls by itself.

`value` has `\n` alone between its lines, and each `onChange` carries the whole text. By nature it is as wide as a TextInput and four lines high and does not grow with its content, so give it `grow` or a `height`. Enter starts a new line, and Tab leaves it. It has no `placeholder`, so give it an `accessible_label`.

`ui.textArea()` makes one, a `TextArea`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `value(value: Property<string>)` | `""` | What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |
| `wrap(value: Property<boolean>)` | `true` | Whether the text breaks into several lines when it does not fit. A TextArea without it scrolls sideways. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `onChange(handler)` | `Handler<string>` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

[Other methods](#other-methods): `focus()`, `scrollIntoView()`, `contextMenu(menu)`, `removeContextMenu()`, `detach()`, `destroy()`.

```ts
const notes = ui.state("Milk\nBread");
const textArea = ui.textArea()
  .id("notes")
  .accessibleLabel("Notes")
  // Four lines high without this.
  .grow(1)
  .value(notes)
  .onChange((text) => notes.set(text));
```

### Checkbox

A box the user can check, with a label.

Take it for something that is on or off. `onChange` gets the new state when the user changes it. A `checked` that follows a state needs that handler to set it, or what the user has done is undone. For a setting that takes effect at once, take a Toggle.

`ui.checkbox()` makes one, a `Checkbox`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `text(value: Property<string>)` | `""` | Text the node shows. |
| `checked(value: Property<boolean>)` | `false` | Whether the box, the switch or the item of a menu is checked. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `onChange(handler)` | `Handler<boolean>` | The user changed the node's value. The handler gets `checked`: Whether the box, the switch or the item of a menu is checked. |

[Other methods](#other-methods): `focus()`, `scrollIntoView()`, `contextMenu(menu)`, `removeContextMenu()`, `detach()`, `destroy()`.

```ts
const isAccepted = ui.state(false);
const terms = ui.checkbox()
  .id("terms")
  .text("I accept the terms")
  .checked(isAccepted)
  .onChange((isChecked) => isAccepted.set(isChecked));
```

### Toggle

A switch that is on or off, with a label.

Take it for a setting that takes effect at once. Its text is at the left and the switch at the right end of its frame, and a click on the text switches too. `onChange` gets the new state. In a frame that is too narrow for both, the switch keeps its place and the text is cut off before it.

`ui.toggle()` makes one, a `Toggle`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `text(value: Property<string>)` | `""` | Text the node shows. |
| `checked(value: Property<boolean>)` | `false` | Whether the box, the switch or the item of a menu is checked. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `onChange(handler)` | `Handler<boolean>` | The user changed the node's value. The handler gets `checked`: Whether the box, the switch or the item of a menu is checked. |

[Other methods](#other-methods): `focus()`, `scrollIntoView()`, `contextMenu(menu)`, `removeContextMenu()`, `detach()`, `destroy()`.

```ts
const isDark = ui.state(false);
const dark = ui.toggle()
  .id("dark")
  .text("Dark mode")
  .checked(isDark)
  .onChange((isChecked) => isDark.set(isChecked));
```

### Slider

A handle on a line that the user moves to choose a number.

For a number where about is enough; where it must be exact, take a TextInput. It allows `minimum` plus whole steps up to `maximum`, and `maximum` itself; with `step` 0 every number between the limits. `onChange` comes for each move while the user drags. It is 160 pixels wide where nothing else says so, and the wheel never changes its value.

`ui.slider()` makes one, a `Slider`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `value(value: Property<number>)` | `0` | The number the control shows: where a Slider stands, or how far a ProgressBar is. |
| `minimum(value: Property<number>)` | `0` | The smallest number the user can choose. |
| `maximum(value: Property<number>)` | `100` | The largest number: the end of a Slider, or a full ProgressBar. |
| `step(value: Property<number>)` | `1` | How far apart the numbers are that the user can choose, counted from `minimum`; 0 for no steps. Smallest: `0`. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `onChange(handler)` | `Handler<number>` | The user changed the node's value. The handler gets `value`: The number the control shows: where a Slider stands, or how far a ProgressBar is. |

[Other methods](#other-methods): `focus()`, `scrollIntoView()`, `contextMenu(menu)`, `removeContextMenu()`, `detach()`, `destroy()`.

```ts
const volume = ui.state(30);
const slider = ui.slider()
  .id("volume")
  .accessibleLabel("Volume")
  .step(5)
  .value(volume)
  .onChange((value) => volume.set(value));
```

### ProgressBar

A bar that shows how far some work is.

The part `value` / `maximum` of its bar is filled. With `indeterminate` it shows that something goes on, in the way of the platform, and ignores `value`. It takes no focus. It is 160 pixels wide where nothing else says so, and needs a name: from a Label that `names` it, or its `accessible_label`.

`ui.progressBar()` makes one, a `ProgressBar`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `value(value: Property<number>)` | `0` | The number the control shows: where a Slider stands, or how far a ProgressBar is. |
| `maximum(value: Property<number>)` | `100` | The largest number: the end of a Slider, or a full ProgressBar. |
| `indeterminate(value: Property<boolean>)` | `false` | Whether the progress is unknown: the bar then moves by itself and shows no `value`. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `scrollIntoView()`, `contextMenu(menu)`, `removeContextMenu()`, `detach()`, `destroy()`.

```ts
const done = ui.state(3);
const progress = ui.progressBar()
  .id("upload")
  .accessibleLabel("Upload")
  .maximum(8)
  .value(done);
```

### Image

A picture. Without an `accessible_label` it is decoration, which screen readers pass over.

The application gives the bytes of a PNG or JPEG file as `data`. By nature it has the size of the picture, one pixel of the file for one logical pixel, and `fit` says how it lies in a frame of other proportions. Without an `accessible_label` it is decoration. What is no picture shows nothing, and the inspection reports `broken_image`; the call cannot fail.

`ui.image()` makes one, a `Image`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `data(value: Property<Uint8Array>)` | none | The file of the picture, PNG or JPEG. One pixel of it is one logical pixel, unless the Image has a `width`: then the height follows. By itself it gets no narrower than the picture: a large one that is to follow its window has a `width` of 0 and `grow` in a Row. |
| `fit(value: Property<ImageFit>)` | `"contain"` | How the picture lies in a frame of other proportions. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `scrollIntoView()`, `contextMenu(menu)`, `removeContextMenu()`, `detach()`, `destroy()`.

```ts
const file = readFileSync(new URL("./logo.png", import.meta.url));
const logo = ui.image().id("logo").accessibleLabel("Logo of Example").data(file).width(120);
```

### Select

Shows one of several options and lets the user choose another from a list.

Take it for more than about five options. `value` is the text of the chosen option, and empty means that none is. Two equal options, or an empty one, are an error. A `value` that is none of the options shows nothing and stays, so `options` and `value` may change in either order. `onChange` comes once, when the user has chosen.

`ui.select()` makes one, a `Select`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `options(value: Property<readonly string[]>)` | none | Texts to choose from, all different and none empty. Each is one line: the core removes line breaks (CR and LF). |
| `value(value: Property<string>)` | `""` | What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `onChange(handler)` | `Handler<string>` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

[Other methods](#other-methods): `focus()`, `scrollIntoView()`, `contextMenu(menu)`, `removeContextMenu()`, `detach()`, `destroy()`.

```ts
const paper = ui.state("A4");
const format = ui.select()
  .id("format")
  .accessibleLabel("Paper")
  .options(["A4", "Letter", "Legal"])
  .value(paper)
  .onChange((chosen) => paper.set(chosen));
```

### RadioGroup

Shows several options one below the other, each with a radio button, of which the user chooses one.

Take it for one of a few options, all in sight. What a Select says of `value`, of the options and of what the application sets holds for it too. `onChange` comes once for each choice of the user. It has no `text` of its own, so have the Label beside it name it with `names`, or give it an `accessible_label`.

`ui.radioGroup()` makes one, a `RadioGroup`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `options(value: Property<readonly string[]>)` | none | Texts to choose from, all different and none empty. Each is one line: the core removes line breaks (CR and LF). |
| `value(value: Property<string>)` | `""` | What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `onChange(handler)` | `Handler<string>` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

[Other methods](#other-methods): `focus()`, `scrollIntoView()`, `contextMenu(menu)`, `removeContextMenu()`, `detach()`, `destroy()`.

```ts
const sides = ui.state("One");
const printed = ui.radioGroup()
  .id("sides")
  .accessibleLabel("Sides")
  .options(["One", "Both"])
  .value(sides)
  .onChange((chosen) => sides.set(chosen));
```

### Table

Shows the texts of many records as rows, which can be selected, below the headers of its columns.

It scrolls by itself: give it `grow` or a `height`. The selection is a list of keys, also without `multiple`, so it survives sorting; `onChange` gets all that are selected, and `onSubmit` runs for Enter and a double click. A `selection` that follows a state needs `onChange` to set it, and the key of a removed record stays in the selection until the user selects again: reading the record by its key tells whether it is still there. `scrollTo` brings the row of a key into view.

`ui.table()` makes one, a `Table`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `selection(value: Property<readonly string[]>)` | none | Keys of the selected records. A key that no record has is kept and shows nothing. |
| `multiple(value: Property<boolean>)` | `false` | Whether several rows can be selected, or several files chosen. Without it, a Table shows the first of several in `selection`. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `onChange(handler)` | `Handler<string[]>` | The user changed the node's value. The handler gets `selection`: Keys of the selected records. A key that no record has is kept and shows nothing. |
| `onSubmit(handler)` | `Handler` | The user confirmed the text input, or the selected rows. |

[Other methods](#other-methods): `child(node)`, `children(first, second)`, `insert(index, node)`, `clear()`, `focus()`, `scrollIntoView()`, `contextMenu(menu)`, `removeContextMenu()`, `records(records, texts)`, `scrollTo(key)`, `detach()`, `destroy()`.

```ts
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
```

### TableColumn

A column of a Table, with its header.

`text` is its header. The Table does not sort: name the column to the records with `keep_sorted`, and a click on it sorts them and keeps them so. Else the application sorts, in `onClick` of the TableColumn, and `sort` shows the arrow. A column is 120 pixels wide where `width` says nothing else, and what is left of the width of the Table is shared by `grow`. The user may drag its width, and the application does not learn of that.

`ui.tableColumn()` makes one, a `TableColumn`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `text(value: Property<string>)` | `""` | Text the node shows. |
| `width(value: Property<Length>)` | `"auto"` | Width in logical pixels; for a Window or Dialog, the initial content width. |
| `grow(value: Property<number>)` | `0` | Share of the container's free space the node takes. In a Grid, it fills its cell, and its column takes the rest of the width. Smallest: `0`. |
| `textAlign(value: Property<TextAlign>)` | `"start"` | Where the texts of the column and its header are. |
| `sort(value: Property<SortOrder>)` | `"none"` | The arrow in the header. The rows are as the records are, which the application sorts, unless the records are kept sorted: then they set this. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `onClick(handler)` | `Handler` | The user activated the button, the header of a column or the item of a menu. |

[Other methods](#other-methods): `detach()`, `destroy()`.

```ts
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
```

### Separator

A line across its container, between what comes before and after it.

It is upright in a Row and lies elsewhere. It has no property for its direction and takes no focus. Its thickness is that of the platform. In a Menu it divides the items.

`ui.separator()` makes one, a `Separator`. It has no children.

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `scrollIntoView()`, `contextMenu(menu)`, `removeContextMenu()`, `detach()`, `destroy()`.

```ts
const line = ui.separator().id("line");
```

### Menu

A list of commands that opens: in the menu bar of a Window, or beside an item of another Menu. A Separator divides its items.

The Menus of a Window are its menu bar, and a Window takes any number of them besides its one child. A Menu in a Menu opens beside its entry. A Menu has no frame and takes no part in the layout. `contextMenu` gives a node in a container a Menu of its own.

On macOS the Menus are in the bar of the screen while the window is in front.

The guidelines of GNOME want no menu bar but a button in the title bar; Nativane shows a bar there too for now.

`ui.menu()` makes one, a `Menu`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `text(value: Property<string>)` | `""` | Text the node shows. |

Shared properties: [common](#shared-common), [control](#shared-control).

[Other methods](#other-methods): `child(node)`, `children(first, second)`, `insert(index, node)`, `clear()`, `detach()`, `destroy()`.

```ts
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
```

### MenuItem

A command in a Menu.

Its `onClick` runs when the user chooses it. A MenuItem with a `role` such as "quit" or "copy" has the text and the shortcut of the platform, and does its work without a handler; only the roles "about" and "settings" need one. `checked` shows a mark that only the application sets. A shortcut belongs to the item in the menu bar; in a context menu it is only shown.

`ui.menuItem()` makes one, a `MenuItem`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `text(value: Property<string>)` | `""` | Text the node shows. |
| `checked(value: Property<boolean>)` | `false` | Whether the box, the switch or the item of a menu is checked. |
| `shortcut(value: Property<string>)` | `""` | Keys that choose the item while its menu is closed, such as "Ctrl+S": Ctrl, Alt, Shift, then a letter, a digit, F1 to F12 or a named key such as Delete, Up or Plus. Ctrl is Command on macOS. Empty means none. |
| `role(value: Property<MenuRole>)` | `"none"` | What the item is for, if every platform has such an item. It then has the text and the shortcut of the platform where the application sets none. |

Shared properties: [common](#shared-common), [control](#shared-control).

| Event | The handler | When |
|---|---|---|
| `onClick(handler)` | `Handler` | The user activated the button, the header of a column or the item of a menu. |

[Other methods](#other-methods): `detach()`, `destroy()`.

```ts
const wraps = ui.state(true);
const item = ui.menuItem()
  .text("Wrap lines")
  .checked(wraps)
  // `checked` shows a mark and nothing else: the handler changes it.
  .onClick(() => wraps.update((on) => !on));
```

### List

Shows many records as rows of nodes, which a function of the application builds: only those in view and some around them. All rows are equally high.

Nothing in it can be selected; a row has buttons instead. The function of `records` builds the row of one record and returns its node, which may have others in it; it gets a signal of the record, which changes with it. It runs once each time a row is built, for those in view and some around them, and again for one that comes back after scrolling. It changes nothing: making a state and changing records are errors there. What it makes, such as handlers and signals with all that they capture, goes with the row. If it fails, the row stays empty and the error goes where those of handlers go.

The signal of the record is a `Signal<T>`.

`ui.list()` makes one, a `List`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `rowHeight(value: Property<Length>)` | `"auto"` | Height of each row in logical pixels; `auto` is that of the first row that the List makes, at the width that it has then, and stays so. A row that needs more is cut off, and its own size has no effect. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `focus()`, `scrollIntoView()`, `contextMenu(menu)`, `removeContextMenu()`, `records(records, row)`, `scrollTo(key)`, `detach()`, `destroy()`.

```ts
const tasks = ui.records(readTasks(), (task) => task.key);

// Builds the row of one record, whose signal it gets. `ui.state` is an error in there: what
// has to last belongs into the record.
const row = (task: Signal<Task>) =>
  ui.checkbox()
    .text(task.map((task) => task.title))
    .checked(task.map((task) => task.isDone))
    .onChange((isDone) => tasks.put({ ...task.get(), isDone }));

const rows = ui.list().id("tasks").accessibleLabel("Tasks").grow(1).records(tasks, row);
```

### NativeHost

Hosts one platform widget supplied by the application.

What no kind of node offers, such as a drawing, a video or a browser view, is a widget of the platform in a NativeHost. It is a leaf in the layout. Give it `grow`, or a `width` and a `height`, where the widget has no size of its own. The widget gets the wheel first. An agent sees only its type and frame, unless `kind_name`, `value` and `parts` tell more. It sets a value and clicks on a part only through `onSetValue` and `onClickPart`, which do what the user does there.

`ui.nativeHost()` makes one, a `NativeHost`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `value(value: Property<string>)` | `""` | What the widget shows, as a text for an agent, such as "3" for a rating. The user does not see it. |
| `kindName(value: Property<string>)` | `""` | What kind of control the widget is, for an agent, such as "Rating". Shown in place of NativeHost. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `onSetValue(handler)` | `Handler<string>` | An agent asks for a value: do what the user does to choose it. Never sent for what the user does. The handler gets `value`: The value that the widget is to have. |
| `onClickPart(handler)` | `Handler<string>` | An agent clicks on one of the `parts`: do what a click of the user there does. Never sent for one of the user. The handler gets `part`: The name of the part. |

[Other methods](#other-methods): `focus()`, `scrollIntoView()`, `contextMenu(menu)`, `removeContextMenu()`, `detach()`, `destroy()`, `content(widget)`, `removeContent()`, `follow(signal, show)`, `parts(tell)`.

```ts
const video = ui.nativeHost().id("video").accessibleLabel("Video").width(320).height(180);
// `widget` is the address of a widget of the platform, see "Widgets of the platform".
// Without one the host keeps its place, and is empty.
if (widget !== undefined) video.content(widget);
```

## Shared properties

### Shared: common

Every kind has these.

| Property | Default | What it is |
|---|---|---|
| `id(value: Property<string>)` | `""` | Application-chosen name of the node for tests and agents; empty means none. |
| `visible(value: Property<boolean>)` | `true` | Whether the node is shown; an invisible node takes no space. |
| `accessibleLabel(value: Property<string>)` | `""` | Name of the node for assistive technology. |
| `accessibleDescription(value: Property<string>)` | `""` | Longer description of the node for assistive technology. |

### Shared: control

Every kind except `Window` and `Dialog` and `Message` and `OpenDialog` and `SaveDialog` and `TableColumn` has these.

| Property | Default | What it is |
|---|---|---|
| `enabled(value: Property<boolean>)` | `true` | Whether the user can operate the node. |

### Shared: item

How a node takes part in its container's layout. Every kind except `Window` and `Dialog` and `Message` and `OpenDialog` and `SaveDialog` and `Tab` and `TableColumn` and `Menu` and `MenuItem` has these.

| Property | Default | What it is |
|---|---|---|
| `width(value: Property<Length>)` | `"auto"` | Width in logical pixels; for a Window or Dialog, the initial content width. |
| `height(value: Property<Length>)` | `"auto"` | Height in logical pixels; for a Window or Dialog, the initial content height. |
| `minWidth(value: Property<Length>)` | `"auto"` | Smallest width the layout may give the node. |
| `minHeight(value: Property<Length>)` | `"auto"` | Smallest height the layout may give the node. |
| `maxWidth(value: Property<Length>)` | `"auto"` | Largest width the layout may give the node. |
| `maxHeight(value: Property<Length>)` | `"auto"` | Largest height the layout may give the node. |
| `grow(value: Property<number>)` | `0` | Share of the container's free space the node takes. In a Grid, it fills its cell, and its column takes the rest of the width. Smallest: `0`. |
| `shrink(value: Property<number>)` | `1` | How readily the node gives up size when space is short. Smallest: `0`. |
| `alignSelf(value: Property<AlignSelf>)` | `"auto"` | Placement on the cross axis, overriding the container's `align`. |
| `columnSpan(value: Property<number>)` | `1` | How many columns of a Grid the node takes. It counts only in a Grid. The whole part counts, and more than the Grid has counts as all of them. Smallest: `1`. |

## Other methods

| Method | Kinds | What it does |
|---|---|---|
| `child(node)` | Window, Dialog, Column, Row, Grid, ScrollView, Tabs, Tab, Table, Menu | Adds a node after the other children. One that is a child already, here or elsewhere, is moved. A Window, a Dialog and a ScrollView take one only. |
| `children(first, second)` | Column, Row, Grid, Tabs, Table, Menu | Adds several nodes, as `child` does. |
| `insert(index, node)` | Column, Row, Grid, Tabs, Table, Menu | The same as `child`, but the node is at `index` afterwards, counted from 0. |
| `clear()` | Column, Row, Grid, Tabs, Table, Menu | Destroys all children. |
| `focus()` | Tabs, Button, TextInput, TextArea, Checkbox, Toggle, Slider, Select, RadioGroup, Table, List, NativeHost | Gives it the keyboard focus, when all changes made so far are shown. It may be called at any time, also in the handler that empties the input and before the window is shown; of several calls before the next picture, the last one counts. Without effect if it is not shown or not enabled by then. |
| `scrollIntoView()` | Column, Row, Grid, ScrollView, Tabs, Label, Button, TextInput, TextArea, Checkbox, Toggle, Slider, ProgressBar, Image, Select, RadioGroup, Table, Separator, List, NativeHost | Scrolls every ScrollView that it is in, as far as needed to show it, when all changes made so far are shown. It may be called at any time, like `focus` and together with it: the focus is given first. In each ScrollView the last call before the next picture counts. |
| `contextMenu(menu)` | Column, Row, Grid, ScrollView, Tabs, Label, Button, TextInput, TextArea, Checkbox, Toggle, Slider, ProgressBar, Image, Select, RadioGroup, Table, Separator, List, NativeHost | Opens this Menu when the user asks for one here: with the right button, with Ctrl and a click on macOS, or with the key for it on Windows and Linux. Of several nodes at one place the innermost one with a menu counts. The Menu is no child, but goes with the node, and with another one in its place. A right click in a Table selects the row first, so the handler of an item finds it in the selection. |
| `removeContextMenu()` | Column, Row, Grid, ScrollView, Tabs, Label, Button, TextInput, TextArea, Checkbox, Toggle, Slider, ProgressBar, Image, Select, RadioGroup, Table, Separator, List, NativeHost | Destroys the Menu that `context_menu` has set. |
| `open(owner)` | Dialog, Message, OpenDialog, SaveDialog | Shows it over a Window or a Dialog, its owner, and returns at once. While it is shown, the user cannot operate the windows that it is in front of; handlers, posted work and other windows go on. It is open until it is closed or, for a Message, answered, and goes with its owner. Opening it again is an error: make a new one. |
| `records(records, texts)` | Table | Shows these records, each as a row, in place of those that it has. The function returns the texts of one, in the order of the columns. It is called again when the record has changed. Selection and position stay. |
| `records(records, row)` | List | Shows these records, each as a row of nodes, in place of those that it has. The function builds the row of one from the signal of its record and returns its node. It runs for the rows in view and some around them, and what it makes goes with the row. |
| `scrollTo(key)` | Table, List | Scrolls to the record with this key, as far as needed to show its row, when all changes made so far are shown. Without effect if there is no such record then. |
| `close()` | Window, Dialog | Closes the window: runs the handler of `closed`, and then destroys it with all that is in it. The Dialogs over it are closed before it, and a Message over it goes without an answer. It does not ask `close_requested`. |
| `detach()` | Column, Row, Grid, ScrollView, Tabs, Tab, Label, Button, TextInput, TextArea, Checkbox, Toggle, Slider, ProgressBar, Image, Select, RadioGroup, Table, TableColumn, Separator, Menu, MenuItem, List, NativeHost | Takes it out of its parent. It keeps its state and can be a child again. |
| `destroy()` | Message, OpenDialog, SaveDialog, Column, Row, Grid, ScrollView, Tabs, Tab, Label, Button, TextInput, TextArea, Checkbox, Toggle, Slider, ProgressBar, Image, Select, RadioGroup, Table, TableColumn, Separator, Menu, MenuItem, List, NativeHost | Destroys it with all that is in it. Its handlers are dropped, and using it again is an error. |
| `content(widget)` | NativeHost | Shows a widget of the platform in it, in place of the one it has. |
| `removeContent()` | NativeHost | Takes the widget out of it, so that it can be used elsewhere. |
| `follow(signal, show)` | NativeHost | Has the widget in it follow a state or signal: the function gets the value and shows it in the widget. It runs once the interface is built, and again after each handler that has changed the signal, until the node is destroyed. It may do what a handler may. A second call adds a function. |
| `parts(tell)` | NativeHost | Has a function tell an agent the parts of the widget, such as the bars of a chart, each with a name, a text and a frame in the host. It is asked whenever an agent looks, reads states and sets none. |

## Enums

### Align

How a container places its children on the cross axis.

| Value | What it means |
|---|---|
| `"start"` | At the start of the cross axis. |
| `"center"` | Centered on the cross axis. |
| `"end"` | At the end of the cross axis. |
| `"stretch"` | Stretched to fill the cross axis. |

### AlignSelf

How one node is placed on the cross axis of its container.

| Value | What it means |
|---|---|
| `"auto"` | As the container's `align` says. |
| `"start"` | At the start of the cross axis. |
| `"center"` | Centered on the cross axis. |
| `"end"` | At the end of the cross axis. |
| `"stretch"` | Stretched to fill the cross axis. |

### Justify

How a container distributes its children on the main axis.

| Value | What it means |
|---|---|
| `"start"` | Packed at the start of the main axis. |
| `"center"` | Packed in the middle of the main axis. |
| `"end"` | Packed at the end of the main axis. |
| `"space-between"` | The free space is spread evenly between the children. |

### ScrollAxis

The direction in which the content of a ScrollView scrolls.

| Value | What it means |
|---|---|
| `"vertical"` | Up and down. |
| `"horizontal"` | To the left and to the right. |

### TextAlign

Where the texts of a TableColumn are.

| Value | What it means |
|---|---|
| `"start"` | At the left. |
| `"center"` | In the middle. |
| `"end"` | At the right, as numbers are. |

### SortOrder

What the arrow in the header of a TableColumn says about the order of the rows.

| Value | What it means |
|---|---|
| `"none"` | No arrow: the rows are not sorted by this column. |
| `"ascending"` | The smallest first. |
| `"descending"` | The largest first. |

### MenuRole

What a MenuItem is for, if every platform has such an item.

| Value | What it means |
|---|---|
| `"none"` | Something of the application. |
| `"about"` | Tells about the application, which shows that in its handler. |
| `"settings"` | Opens the settings of the application, which does that in its handler. |
| `"quit"` | Asks each Window to close. |
| `"undo"` | Takes back the last edit in the control with the focus. |
| `"redo"` | Repeats what was taken back. |
| `"cut"` | Moves what is selected to the clipboard. |
| `"copy"` | Copies what is selected to the clipboard. |
| `"paste"` | Puts in what the clipboard has. |
| `"select-all"` | Selects all in the control with the focus. |

### ImageFit

How the picture of an Image lies in a frame of other proportions.

| Value | What it means |
|---|---|
| `"contain"` | All of it, as large as fits, in the middle. |
| `"cover"` | It fills the frame, and what sticks out of the middle is cut off. |
| `"fill"` | Stretched to the frame, out of its proportions. |

### TextStyle

What the text of a Label is: how it looks, and what screen readers say of it.

| Value | What it means |
|---|---|
| `"body"` | A text like any other. |
| `"heading"` | The heading of a section, of level 2. |
| `"title"` | The title of a page, a heading of level 1. |
