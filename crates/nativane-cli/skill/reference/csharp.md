<!-- Generated from the API of Nativane. Do not edit. -->
# Nativane in C#

The API of Nativane for applications in C#, on Linux with GTK4, and on Windows and macOS with their own controls. [SKILL.md](../SKILL.md) has what holds for every language: the layout rules, and how to look at and operate a running application. `nativane skill install` puts this skill into your project; `cargo install --locked nativane-cli` installs the command.

**The binding for C# is experimental.** Its names may still change, and its package is not on NuGet yet: for now you build it from a checkout.

Contents: [Install it](#install-it), [A whole application](#a-whole-application), [How it works](#how-it-works), [States and signals](#states-and-signals), [Rows that come and go](#rows-that-come-and-go), [Many records](#many-records), [Menus and shortcuts](#menus-and-shortcuts), [The clipboard](#the-clipboard), [async and other threads](#async-and-other-threads), [Errors](#errors), [Quitting](#quitting), [Widgets of the platform](#widgets-of-the-platform), [In an application that you have](#in-an-application-that-you-have), [F#](#f), [Node kinds](#node-kinds), [Shared properties](#shared-properties), [Other methods](#other-methods), [Enums](#enums).

## Install it

It needs the SDK of .NET 10 or later, and no other package:

- On Linux, on x64 or ARM64, GTK 4.14 or later and glibc 2.39 or later, as in Ubuntu 24.04, Debian 13 and Fedora 40. Systems with musl, such as Alpine, do not work.
- On Windows, on x64, the runtime of Visual C++ (`vcruntime140.dll`), which most computers have and the "Visual C++ Redistributable" brings. Windows on ARM64 runs a program that was built with `-r win-x64`.
- macOS 14 or later, on both processors.

Use a checkout of the repository, here in `../nativane`, and build the library with Rust 1.92 or later. That needs on Linux the development files of GTK (`libgtk-4-dev` on Debian), on Windows the build tools of Visual Studio, and on macOS the command line tools of Xcode (`xcode-select --install`). The project of the application, `Notes.csproj`:

```xml
<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup>
    <OutputType>Exe</OutputType>
    <TargetFramework>net10.0</TargetFramework>
    <ImplicitUsings>enable</ImplicitUsings>
    <Nullable>enable</Nullable>
  </PropertyGroup>
  <ItemGroup>
    <ProjectReference Include="../nativane/bindings/csharp/src/Nativane/Nativane.csproj" />
    <!-- The library, beside the program: the one that the system has. -->
    <None Include="../nativane/target/debug/*nativane_ffi.so" CopyToOutputDirectory="PreserveNewest" />
    <None Include="../nativane/target/debug/*nativane_ffi.dylib" CopyToOutputDirectory="PreserveNewest" />
    <None Include="../nativane/target/debug/*nativane_ffi.dll" CopyToOutputDirectory="PreserveNewest" />
  </ItemGroup>
</Project>
```

Build both, on Linux and macOS:

```sh
(cd ../nativane && cargo build -p nativane-ffi)
dotnet build
```

And on Windows, in PowerShell:

```powershell
cargo build -p nativane-ffi --manifest-path ..\nativane\Cargo.toml
dotnet build
```

Start the application, here with the inspection switched on, which the library has by default:

```sh
NATIVANE_INSPECT=1 dotnet run
```

```powershell
$env:NATIVANE_INSPECT = 1
dotnet run
```

After the first release this installs it, with the library for all platforms: `dotnet add package Nativane --prerelease`. The two kinds of reference in the project go then, and Rust is not needed. Until then NuGet has an empty package, which only keeps the name.

- On Windows, `<OutputType>WinExe</OutputType>` leaves out the console that opens beside the application, where printed errors are seen.
- `PublishTrimmed` and `PublishAot` work. One file without AOT needs `IncludeNativeLibrariesForSelfExtract` as well, or the library stays beside it.
- On macOS `Run` works on the first thread of the process only. Command and Q asks every window to close, as the user does with its button. `NATIVANE_BACKGROUND=1` keeps its windows behind those of others and gives the application a clipboard of its own, so that it neither reads nor changes that of the user, for tests.

## A whole application

A list of tasks: Enter or the button adds one, a check box ticks it off, a button removes it, a label counts the open ones, and a filter hides those that are done.

```csharp
// A list of tasks: add one with Enter, tick it off, remove it, count the open ones, and show
// only those.
using System.Collections.Immutable;
using System.Linq;
using Nativane;

new App("dev.nativane.Tasks").Run(ui =>
{
    var made = 0;
    // Whether each task is done, by its number.
    var tasks = ui.State(ImmutableDictionary<int, bool>.Empty);
    var draft = ui.State("");
    var isOpenOnly = ui.State(false);

    var list = ui.Column().Id("list").Gap(4).Align(Align.Stretch);
    var input = ui.TextInput().Id("new").AccessibleLabel("New task").Placeholder("What is to do?")
        .Grow(1).Value(draft).OnChange(draft.Set).Focus();
    // The same for Enter in the input and for the button.
    input.OnSubmit(Add);

    ui.Window().Id("main").Title("Tasks").Width(360).Child(
        ui.Column().Padding(16).Gap(12).Align(Align.Stretch).Children(
            ui.Row().Gap(8).Children(
                input,
                ui.Button().Id("add").Text("Add")
                    .Enabled(draft.Map(text => text.Trim() != "")).OnClick(Add)),
            list,
            ui.Row().Gap(8).Align(Align.Center).Children(
                ui.Label().Id("count").Grow(1)
                    .Text(tasks.Map(all => $"{all.Count(task => !task.Value)} open")),
                ui.Checkbox().Id("open-only").Text("Open only").OnChange(isOpenOnly.Set))));

    void Add()
    {
        var title = draft.Value.Trim();
        if (title == "")
        {
            return;
        }
        var number = ++made;
        tasks.Value = tasks.Value.Add(number, false);
        list.Child(TaskRow(number, title));
        draft.Value = "";
        input.Focus();
    }

    // One row of the list. What removes it takes its data out of the state too.
    Row TaskRow(int number, string title)
    {
        var row = ui.Row().Id($"task-{number}").Gap(8).Align(Align.Center)
            .Visible(isOpenOnly.Combine(
                tasks, (openOnly, all) => !(openOnly && all.GetValueOrDefault(number))));
        return row.Children(
            ui.Checkbox().Id($"done-{number}").Text(title).Grow(1)
                .OnChange(isDone => tasks.Value = tasks.Value.SetItem(number, isDone)),
            ui.Button().Id($"remove-{number}").Text("Remove").OnClick(() =>
            {
                tasks.Value = tasks.Value.Remove(number);
                row.Destroy();
            }));
    }
});
```

## How it works

- `new App(id)` takes an id with at least two parts, such as `org.example.Notes`. `Run` calls the function that builds the interface with a `Ui`, shows it, and returns when the last window has closed.
- `ui` makes everything: a method for each kind of node, `State`, `Records` for a table, `Post` and `Quit`.
- A node is a handle with a method for each property and event. Each returns the node, so calls can be chained, and the same call changes the node later: `label.Text("Done")`.
- A window takes one child, usually a column. A node is shown only once it is in a window.
- A number is a length in logical pixels, and equal insets on all sides. `new Insets(Top: 4, Left: 2)` sets some sides and leaves the others 0, and `Length.Auto` is no fixed size.
- A handler is a function, and may be `async`. It replaces the handler set before. A method fits as it is: `OnChange(name.Set)`.
- **In a `for` loop, a lambda sees the last value of the variable.** Copy it into one that is declared in the loop. `foreach` has one for each turn.
- Beside Windows Forms or WPF, where `Button` and `Window` are other classes, `Nativane.Button` says which. So does `Nativane.App` in a file for WPF.

## States and signals

`ui.State(value)` makes a `State<T>`, whose `Value` is read and written: `count.Value++`. `Map` and `Combine` derive a `Signal<T>`, whose `Value` is read only. A derived signal is computed again only when one of its inputs changes. So it is an error if its function reads another state, signal or records: name each with `Combine`, as in `a.Combine(b, f).Combine(c, g)`. A function that computes cannot be `async`, which the compiler refuses. A `State<T>` is a `Signal<T>` too. A signal within a text shows as `<State 1>`: write `{count.Value}`. A property that is given a state or a signal follows it; a property that is given a value stops following.

The type of a state is that of its first value. A Slider takes a `double`, so its state is `ui.State(30.0)`.

State goes one way. A control that the user changes, such as a text input, check box, select or slider, and that follows a state needs `OnChange` to set it, or what the user enters is undone. The values of a node cannot be read back from it: what the program needs later is in a state.

```csharp
var name = ui.State("");
var isAccepted = ui.State(false);

// Derived signals are computed, not set. `Map` has one input, `Combine` two.
var greeting = name.Map(text => $"Hello, {text}");
var isComplete = name.Combine(isAccepted, (text, accepted) => text != "" && accepted);

var column = ui.Column().Children(
    ui.TextInput().AccessibleLabel("Name").Value(name).OnChange(name.Set),
    ui.Checkbox().Text("I accept the terms").Checked(isAccepted).OnChange(isAccepted.Set),
    ui.Label().Text(greeting),
    ui.Button().Text("Clear").OnClick(() =>
    {
        name.Value = "";
        isAccepted.Value = false;
    }),
    ui.Button().Text("Greet").Enabled(isComplete)
        .OnClick(() => Console.WriteLine($"Hello, {name.Value}")));
```

Two values are the same if `Equals` says so, and setting the same one does nothing. An object that was changed in place and is set again counts as changed.

## Rows that come and go

A few entries are a column that gets a row for each, made in a handler and removed with `Destroy`; for many there are [records](#many-records). Keep the data of all rows in one state, with an id for each, as the application above; what removes a row changes the state and destroys the row.

```csharp
var list = ui.Column().Gap(4);
var first = ui.Label().Text("First");
var second = ui.Label().Text("Second");
list.Children(first, second);
list.Insert(0, ui.Label().Text("Before the first"));
// Takes a node out. It keeps its state and can be a child again.
second.Detach();
list.Child(second);
// Destroys a node: using it again is an error.
first.Destroy();
// Destroys all children.
list.Clear();
```

## Many records

A [Table](#table) shows texts of 100,000 items as easily as of ten: it asks only for those in view. The items are `Records<T>`, made by `ui.Records(items, key)`; `key` returns a string that belongs to one item alone, such as a path. Everything about one of them uses this key, never a position. A change looks only at the item that it is about, so do not keep such a list in a state.

The function of `Records(files, ...)` returns the texts of one record, in a list with one for each column. It only computes: it changes nothing. If it uses something else, such as a unit that the user chooses, call `Records` again when that changes; selection and position stay.

```csharp
var files = ui.Records(ReadFolder(), file => file.Path);
var chosen = ui.State<IReadOnlyList<string>>([]);

var table = ui.Table().Grow(1)
    .Children(
        ui.TableColumn().Text("Name").Grow(1)
            .OnClick(() => files.SortBy(file => file.Name)),
        ui.TableColumn().Text("Size").Width(90).TextAlign(TextAlign.End)
            .OnClick(() => files.SortBy(file => file.Size)))
    .Records(files, file => [file.Name, $"{file.Size} kB"])
    .OnChange(chosen.Set)
    .OnSubmit(() => OpenAll(chosen.Value));

// It follows the selection and the records.
var size = files.Selected(chosen).Map(found => found.Sum(file => file.Size));
var status = ui.Label().Text(size.Map(sum => $"{sum} kB selected"));

files.Update("src/main.rs", file => file with { Size = 14 });
```

| Method | What it does |
|---|---|
| `Get(key)` | The record, or the default of its type, such as `null`. `TryGet(key, out var record)` says whether there is one. |
| `Put(record)` | Replaces the one with the same key, or adds it at the end. |
| `Insert(index, record)` | Adds it at this place. |
| `Update(key, function)` | Replaces one by what the function makes of it, and returns whether there was one. The key stays the same. |
| `Remove(key)` | Takes it out, and returns whether there was one. |
| `SortBy(function)`, `SortByDescending(function)`, `Sort(comparison)` | Sorts them, by what the function returns for each or by a comparison of two. Records that come later are not sorted in. |
| `KeepSorted(column, function)` | A click on the header of the column sorts them by what the function returns for each, or by a comparison of two, and they stay sorted, see below. |
| `Set(records)` | Replaces all. |
| `ToArray()` | A copy of all of them, in their order, as to save them. Records are an `IReadOnlyList<T>`, so `foreach` and LINQ work too. |
| `Map(function)` | A signal of all of them, in a list that is read only, for example for their number. |
| `Selected(keys)` | A signal of the records with the keys of another signal, a list in their order. What is gone is not in it. |

A record is the object itself, not a copy: one that is changed in place has to go through `Put` or `Update`, or no Table learns of it. A `record` of C# and `with` avoid that.

Two records with the same key, or an empty key, are an error, which changes nothing, and so is an `Update` of a record that was replaced while its function ran. `Get`, `Update` and `Remove` of a key that is gone do nothing. If the function for the texts throws, or returns another number of them, the rows stay empty and `OnError` learns of it. `Insert` and `Remove` move every record after theirs, so take many out with one `Set` of those that stay.

**Kept sorted.** Call `KeepSorted` once for each column. The first one named sorts at the start; a click on another sorts by that, a second click on the same one reverses, and the arrow shows it. Equal records keep their order, also reversed, the selection stays with its records, and the column's own click handler runs after the sort. A new, changed or replaced record goes to its place, so sorting and `Insert` are errors from then on. Do not sort by hand.

A [List](#list) shows the same records as rows of nodes:

```csharp
var todos = ui.Records(ReadTodos(), todo => todo.Key);
var open = todos.Map(all => $"{all.Count(todo => !todo.IsDone)} open");

// The row is built once. What may change is bound to the signal of the record.
var rows = ui.List().RowHeight(30).Height(200).Records(todos, todo =>
{
    // It never changes.
    var key = todo.Value.Key;
    return ui.Row().Children(
        ui.Checkbox().Text(todo.Map(one => one.Title))
            .Checked(todo.Map(one => one.IsDone))
            .OnChange(isDone => todos.Update(key, one => one with { IsDone = isDone })),
        ui.Button().Text("Remove").OnClick(() => todos.Remove(key)));
});

todos.Put(new Todo("3", "Water the plants"));
todos.SortBy(todo => todo.Title);
rows.ScrollTo("3");
```

## Menus and shortcuts

The menu bar and its items are described under [Menu](#menu) and [MenuItem](#menuitem).

`ContextMenu` gives any node that is in a container a Menu of its own, which opens with the right button; the [Table](#table) has an example. It is no child of the node, goes with it, and needs no `text`. Its items are those of the bar, but a shortcut there is only shown.

A shortcut is a text such as `"Ctrl+Shift+S"`: `Ctrl` (Command on macOS), `Alt` and `Shift`, then a letter, a digit, `Plus`, `Minus`, `F1` to `F12`, `Delete`, `Enter`, an arrow (`Up`, `Down`, `Left`, `Right`), `Home`, `End`, `PageUp` or `PageDown`. A letter, a digit, `Plus` and `Minus` need `Ctrl`. Those of text fields, such as `Ctrl+C`, and `Ctrl+Q` belong to the roles and are an error here. The control with the focus comes first, so `Delete` deletes a character while the user types in a TextInput. On the web there are no menus and no shortcuts, and the same program runs without them.

## The clipboard

`ui.CopyText("…")` puts a text on the clipboard, for a button "Copy link", and `ui.PasteText(function)` reads the one that is there. Text fields copy and paste by themselves. The function runs once and never inside the call: many platforms answer later, and some ask the user before a program may read. It gets an empty text if there is none or the platform refuses. `OnError` is told why, if the platform says it. Each line break is `\n`. On Linux a text that was copied is gone when the application ends, unless the desktop has a clipboard manager, as the large ones do.

```csharp
var address = ui.State("");
var copy = ui.Button().Text("Copy link")
    .OnClick(() => ui.CopyText("https://nativane.dev"));
var paste = ui.Button().Text("Paste address").OnClick(() => ui.PasteText(text =>
{
    // It runs later, once. The text is empty without one, or if the user refuses.
    if (text != "")
    {
        address.Value = text;
    }
}));
```

## async and other threads

A handler may be `async`. What follows an `await` is back on the thread of the application, unless the program says `ConfigureAwait(false)`. So waiting for a file or a server needs no thread, and work for the processor goes into `Task.Run`:

```csharp
var status = ui.State("");
var count = ui.Button().Text("Count").OnClick(async () =>
{
    status.Value = "Counting ...";
    // Another thread computes, and the window goes on to react.
    var found = await Task.Run(() => Directory.GetFiles(folder).Length);
    // Here it is the thread of the application again.
    status.Value = $"{found} files";
});
```

- **Do not call `Wait()` or `Result` of a task in a handler.** It waits for the thread that it blocks, for ever. Write `await`.
- **A handler that returns a `ValueTask` needs `AsTask()`:** `() => SaveAsync().AsTask()`. Without it nobody learns of its exceptions.
- **`OnClosed` saves without `await`.** When the application ends, the process ends too, and waits for no task.
- **No `await` in `Main` before `Run`.** It moves the program to another thread, where macOS has no applications. Load in a handler, or wait with `GetAwaiter().GetResult()`.
- The user may have closed the window while a handler waits. What follows then runs on a thread of the pool, if the process goes on, and calls of Nativane do nothing there.

On a thread of your own only `ui.Post` and `ui.Quit` may be called; another call there is an error. `Post` runs a function on the thread of the application, in its next turn, and returns `false` once the application has ended. However much is posted, the window goes on to react, but the functions run later and later. So report at most as often as the screen changes, about 60 times in a second, and the last state instead of every step.

```csharp
var status = ui.State("Loading ...");
ui.Window().Child(ui.Label().Text(status));

new Thread(() =>
{
    // `Post` runs the function on the thread of the application. It returns false
    // once that has ended: then stop working.
    ui.Post(() => status.Value = "Done");
}).Start();
```

## Errors

A wrong call of a method of nodes and states throws nothing. `Run` throws all wrong calls of the build function together, as an `InterfaceException` with them in `InnerExceptions`, and shows nothing. Later ones, and exceptions of handlers, go to the handler of `OnError`, or to stderr, and the application goes on. An error is a `NativaneException` with `Method`, `Reason`, `File` and `Line`; it reads `Column.Gap: property "gap" takes numbers >= 0, not -1 (Program.cs:14)`. What does throw: `Value` of a signal that has none, and `Update` and sorting when their function throws. `Map` and `Combine` throw what their function throws the first time, inside the call; later the signal keeps its value, and `OnError` learns of it.

```csharp
var app = new App("dev.nativane.Notes")
    // Gets the errors that arise after the interface was built.
    .OnError(error => Console.Error.WriteLine(error.Message));
try
{
    app.Run(ui =>
    {
        // Two wrong calls: the use of a destroyed node, and a value out of range.
        var gone = ui.Label();
        gone.Destroy();
        gone.Text("too late");
        ui.Window().Child(ui.Column().Gap(-1));
    });
}
catch (InterfaceException wrong)
{
    // All wrong calls of the function that builds: nothing was shown.
    foreach (var error in wrong.InnerExceptions)
    {
        Console.Error.WriteLine(error.Message);
    }
}
```

## Quitting

The application ends when its last window closes. `ui.Quit()` closes all windows without asking `OnCloseRequested`. It does not wait for posted functions, which then do not run; `ui.Post(ui.Quit)` ends after them:

```csharp
var quit = ui.Button().Text("Quit").OnClick(ui.Quit);
```

`window.Close()` closes one window, without asking. To ask before the user closes a window, give it `OnCloseRequested`, as in the example of [Window](#window). A MenuItem with the role `MenuRole.Quit` asks each window in the same way.

Ctrl-C calls `Quit`, and the exit code is 130. A program that sets `Cancel` in `Console.CancelKeyPress` decides itself. A `PosixSignalRegistration` is called too, but does not keep the application from ending.

## Widgets of the platform

For a chart, a rating or a diagram with parts that the user chooses, take [the canvas](https://nativane.dev/docs/canvas/), the package `Nativane.Drawing`. What else no kind of node offers, such as a video, is a widget of the platform in a `NativeHost`. Before you write a control that draws itself, read [A control of your own](own-control-csharp.md): it has the code for each platform, with keys, focus, a name for screen readers, dark colours and animation. [Show 3D](https://github.com/ventrion/nativane/blob/main/docs/guides/3d.md) has the graphics card draw, with OpenGL, Direct3D or Metal.

`host.Content(widget)` takes the address of a widget, a `nint`, which every library for GTK, Windows or macOS can give. A wrong address ends the program. `Follow` has the widget follow a state, and `Parts` tells an agent what is in it.

**Make a file for each platform.** `Content` is in each of the namespaces `Nativane.Gtk`, `Nativane.Win32` and `Nativane.AppKit`, and with two of them in one file the compiler cannot choose. Where one file has to have all, name the class: `GtkExtensions.Content(host, widget)`.

**`LibraryImport` needs `<AllowUnsafeBlocks>true</AllowUnsafeBlocks>` in the project,** and `using System.Runtime.InteropServices;` in the file. Most of the code for a platform has it, here and in the next section.

On Linux it is one of GTK:

```csharp
internal static unsafe partial class HostedGtk
{
    internal static NativeHost Volume(Ui ui, State<double> volume)
    {
        // Horizontal, from 0 to 100.
        var scale = gtk_scale_new_with_range(0, 0, 100, 1);
        // What happens in the widget comes into the interface through a state.
        Action changed = () => volume.Value = gtk_range_get_value(scale);
        g_signal_connect_data(
            scale, "value-changed", &Changed, GCHandle.ToIntPtr(GCHandle.Alloc(changed)), &Gone, 0);
        return ui.NativeHost().Id("volume").AccessibleLabel("Volume").Width(200)
            .Content(scale)
            // And the state into the widget.
            .Follow(volume, value => gtk_range_set_value(scale, value));
    }

    [UnmanagedCallersOnly]
    private static void Changed(nint scale, nint data) =>
        ((Action)GCHandle.FromIntPtr(data).Target!)();

    // GTK calls it when the widget is gone.
    [UnmanagedCallersOnly]
    private static void Gone(nint data, nint closure) => GCHandle.FromIntPtr(data).Free();

    [LibraryImport("libgtk-4.so.1")]
    private static partial nint gtk_scale_new_with_range(
        int orientation, double least, double most, double step);

    [LibraryImport("libgtk-4.so.1")]
    private static partial double gtk_range_get_value(nint range);

    [LibraryImport("libgtk-4.so.1")]
    private static partial void gtk_range_set_value(nint range, double value);

    [LibraryImport("libgobject-2.0.so.0", StringMarshalling = StringMarshalling.Utf8)]
    private static partial ulong g_signal_connect_data(
        nint instance, string signal, delegate* unmanaged<nint, nint, void> handler, nint data,
        delegate* unmanaged<nint, nint, void> gone, int flags);
}
```

On Windows it is a window, given by its `HWND`. `ui.Control` makes one of the controls that Windows has:

```csharp
internal static class HostedWin32
{
    private const uint TabStop = 0x00010000;

    internal static NativeHost Calendar(Ui ui)
    {
        // The name of its class, its text, its styles, and its natural size.
        var calendar = ui.Control("SysMonthCal32", "", TabStop, 230, 165);
        return ui.NativeHost().Id("date").Content(calendar);
    }
}
```

An `HWND` of any other origin is a child window of the thread of the application whose parent is `HWND_MESSAGE`. It belongs to the application, which destroys it once the host has let it go. It needs the style `WS_VISIBLE`, as the host does not show it. What a control tells its parent, such as `WM_NOTIFY`, comes back to the control with `OCM__BASE` added to the number of the message, where a procedure set with `SetWindowSubclass` gets it.

- **A control of Windows Forms** is the window `control.Handle`. Windows Forms puts it into a hidden window of its own, so call `SetParent(control.Handle, HWND_MESSAGE)` before `Content`; `HWND_MESSAGE` is -3.
- **An element of WPF** goes into an `HwndSource` whose `ParentWindow` is -3, with the styles `WS_CHILD | WS_VISIBLE | WS_TABSTOP`. Give it a hook that answers `WM_GETDLGCODE` with `DLGC_WANTCHARS | DLGC_WANTARROWS`, or text and arrows do not get to it.

The [program for WPF](https://github.com/ventrion/nativane/tree/main/bindings/csharp/tests/Wpf) in the tests does this.

On macOS it is a view of AppKit. With the libraries of .NET for macOS it is the `Handle` of an `NSView`; without them the runtime of Objective-C makes one:

```csharp
internal static partial class HostedAppKit
{
    internal static NativeHost Date(Ui ui)
    {
        var picker = Send(Class("NSDatePicker"), Selector("new"));
        var host = ui.NativeHost().Id("date").Content(picker);
        // The host keeps it now.
        Send(picker, Selector("release"));
        return host;
    }

    private const string Library = "/usr/lib/libobjc.A.dylib";

    [LibraryImport(Library, EntryPoint = "objc_getClass", StringMarshalling = StringMarshalling.Utf8)]
    private static partial nint Class(string name);

    [LibraryImport(
        Library, EntryPoint = "sel_registerName", StringMarshalling = StringMarshalling.Utf8)]
    private static partial nint Selector(string name);

    // For a method without arguments.
    [LibraryImport(Library, EntryPoint = "objc_msgSend")]
    private static partial nint Send(nint to, nint selector);
}
```

Any `NSView` that is in no other view will do, and the host keeps it. Its natural size is what AppKit knows of it, and otherwise the size that it has when it comes, so a view that only draws is made with a frame, or the node gets a width and a height.

A widget that several applications need is best [an extension](https://github.com/ventrion/nativane/blob/main/docs/extensions.md), a package with a class like those of Nativane.

## In an application that you have

A program with windows and a loop of its own takes one page or panel from Nativane: `Start` in place of `Run` builds the interface and returns, and `Widget()` of the platform's namespace gives what shows a Window, to put where any widget of the platform goes. This page is used below:

```csharp
internal static Window Appearance(Ui ui)
{
    var name = ui.State("Default");
    var saved = ui.State("Not saved yet");
    return ui.Window().Id("main").Title("Appearance").Child(
        ui.Column().Padding(16).Gap(12).Align(Align.Stretch).Children(
            ui.Label().Text("Name of the profile"),
            ui.TextInput().Id("name").AccessibleLabel("Name of the profile")
                .Value(name).OnChange(name.Set),
            ui.Checkbox().Id("compact").Text("Compact lists"),
            ui.Row().Gap(8).Align(Align.Center).Children(
                ui.Button().Id("save").Text("Save").Primary(true)
                    .OnClick(() => saved.Value = $"Saved as {name.Value}"),
                ui.Label().Id("saved").Text(saved))));
}
```

`Start` returns a `Running`, with `Quit`, which ends the page, and `IsRunning`. The page also ends with the window around it, and `OnClosed` runs in both cases. A program that ends its loop itself calls `Quit` before. Errors of the interface are thrown by `Start`, as by `Run`. The widget has the background and the fonts of its place; Tab goes in and out. Dialogs open over the window around it. Menus of the Window are not shown, but context menus are.

What follows an `await` in a handler goes on where the program has it go, as in Windows Forms and WPF. If the program has set no `SynchronizationContext`, it is the thread of the application, and after the page has ended a thread of the pool: touch no widget of the program there, or set a context for its loop before `Start`. Ctrl-C is left to the program.

On Linux it is a `GtkWidget`:

```csharp
// Adds the page that Nativane shows.
private static Running AddAppearance(nint pages) =>
    new App("dev.nativane.Embedded").Start(ui =>
    {
        var widget = Page.Appearance(ui).Widget();
        _ = gtk_stack_add_titled(pages, widget, "appearance", "Appearance");
    });
```

On Windows it is a child window. The control [FormsPage.cs](https://github.com/ventrion/nativane/blob/main/bindings/csharp/examples/embedded/FormsPage.cs) for Windows Forms shows it: it gives it a place with `SetParent` and `MoveWindow`, and asks `Sizes.Of` what the content needs, as Windows asks no window for its size. Then it is used like any other control:

```csharp
// The page that Nativane shows.
var appearance = new FormsPage(new Nativane.App("dev.nativane.Embedded"), Page.Appearance)
{
    Dock = DockStyle.Fill,
};
```

In WPF an `HwndHost` shows it, as in the [program for WPF](https://github.com/ventrion/nativane/tree/main/bindings/csharp/tests/Wpf) in the tests. Call `Dispose` of the `HwndHost` in `Closed` of the window, or the page does not end with it. Start the program with the awareness of the scale that the window around has.

Windows Forms and WPF know nothing of the fields in the page. So both controls lead Tab through them, and give the focus back to the last one after another window was in front.

On macOS it is an `NSView`, for constraints or a frame:

```csharp
// Adds the page that Nativane shows, to the right of the list.
private static void AddAppearance(nint content) =>
    Running = new App("dev.nativane.Embedded").Start(ui =>
    {
        Pages[1] = Page.Appearance(ui).Widget();
        Place(content, Pages[1]);
    });

private static void Place(nint content, nint page)
{
    Send(page, "setFrame:", new Rectangle(Side, 0, 560 - Side, 320));
    // It gets wider and higher with the window, and AppKit makes that no smaller than the page
    // needs.
    _ = Send(page, "setAutoresizingMask:", 2 | 16);
    _ = Send(content, "addSubview:", page);
}
```

With constraints the page is as high as its width needs, and the window gets no smaller than the page needs. A view in a tab of an `NSTabView` that was never selected has no superview yet, so the page does not end with the window around it. An object of .NET for the view may keep the page open.

## F#

The same package works in F#. A function that returns a node where nothing is expected needs `|> ignore`:

```fsharp
// The counter in F#, with the same package.
open Nativane

App("dev.nativane.Counter").Run(fun ui ->
    let count = ui.State 0
    let shown = ui.Label().Id("count").Text(count.Map(fun n -> $"Count: {n}"))
    let reset = ui.Button().Id("reset").Text("Reset").OnClick(fun () -> count.Value <- 0)

    let increment =
        ui.Button().Id("increment").Text("Increment").OnClick(fun () -> count.Value <- count.Value + 1)

    ui.Window().Id("main").Title("Counter").Width(280).Child(
        ui.Column().Padding(16).Gap(12).Align(Align.Stretch).Children(
            shown,
            ui.Row().Gap(8).Justify(Justify.End).Children(reset, increment)
        )
    )
    |> ignore)
```

One more program in F# is in our tests. We promise no more than that.

## Node kinds

The kinds are `Window`, `Dialog`, `Message`, `OpenDialog`, `SaveDialog`, `Column`, `Row`, `Grid`, `ScrollView`, `Tabs`, `Tab`, `Label`, `Button`, `TextInput`, `TextArea`, `Checkbox`, `Toggle`, `Slider`, `ProgressBar`, `Image`, `Select`, `RadioGroup`, `Table`, `TableColumn`, `Separator`, `Menu`, `MenuItem`, `List`, `NativeHost`. Each method for a property or an event returns the node. A handler is shown as an `Action`; each method takes an `async` function too. Where a property takes a `Length` or `Insets`, it also takes a number.

### Window

A top-level window of the application.

`Width` and `Height` are the first size of its content, not a limit: a window is never smaller than its content needs, it grows when content is added, and the user can resize it. It takes one child, usually a Column, and any number of Menus besides. Without a handler for `OnCloseRequested` it closes when the user asks; with one it stays open until the handler calls `Close`. The application ends when its last window closes.

`ui.Window()` makes one, a `Window`. It takes one child.

| Property | Default | What it is |
|---|---|---|
| `Title(string value)`<br>`Title(Signal<string> signal)` | `""` | Title of the window; of a Message, the question or what has happened, in a few words; of an OpenDialog or a SaveDialog, what the file is for, or nothing for the platform's own words. |
| `Width(Length value)`<br>`Width(Signal<Length> signal)` | `Length.Auto` | Width in logical pixels; for a Window or Dialog, the initial content width. |
| `Height(Length value)`<br>`Height(Signal<Length> signal)` | `Length.Auto` | Height in logical pixels; for a Window or Dialog, the initial content height. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `OnCloseRequested(handler)` | `Action` | The user asked to close the window; with a handler the window stays open. |
| `OnClosed(handler)` | `Action` | The window was closed. |

[Other methods](#other-methods): `Child(node)`, `Close()`.

```csharp
var window = ui.Window().Id("settings").Title("Settings").Width(320);
var isAsked = ui.State(false);
window.Child(ui.Column().Padding(16).Child(
    ui.Label().Text("Close the window again to leave.").Visible(isAsked)));
// With this handler the window stays open until `Close` is called.
window.OnCloseRequested(() =>
{
    if (isAsked.Value)
    {
        window.Close();
    }
    isAsked.Value = true;
});
// Runs when the window is closed. The application ends with its last window.
window.OnClosed(() => Console.WriteLine("closed"));
```

### Dialog

A small window over another one, which the user cannot operate meanwhile.

Ask for anything with a Dialog: give it one child and `Open` it over the window, its owner, which the user cannot operate meanwhile. What follows belongs into the handlers of its buttons, which call `Close`. A Button with `primary` is the one that Enter presses. It closes on request as a Window does, so `OnCloseRequested` decides if it has a handler.

On macOS it has no title bar: its title is a line above its child.

`ui.Dialog()` makes one, a `Dialog`. It takes one child.

| Property | Default | What it is |
|---|---|---|
| `Title(string value)`<br>`Title(Signal<string> signal)` | `""` | Title of the window; of a Message, the question or what has happened, in a few words; of an OpenDialog or a SaveDialog, what the file is for, or nothing for the platform's own words. |
| `Width(Length value)`<br>`Width(Signal<Length> signal)` | `Length.Auto` | Width in logical pixels; for a Window or Dialog, the initial content width. |
| `Height(Length value)`<br>`Height(Signal<Length> signal)` | `Length.Auto` | Height in logical pixels; for a Window or Dialog, the initial content height. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `OnCloseRequested(handler)` | `Action` | The user asked to close the window; with a handler the window stays open. |
| `OnClosed(handler)` | `Action` | The window was closed. |

[Other methods](#other-methods): `Child(node)`, `Open(owner)`, `Close()`.

```csharp
var name = ui.State("notes.txt");
var button = ui.Button().Id("rename").Text("Rename").OnClick(() =>
{
    var text = ui.State(name.Value);
    var dialog = ui.Dialog().Title("Rename");
    dialog.Child(ui.Column().Padding(16).Gap(12).Align(Align.Stretch).Children(
        ui.TextInput().AccessibleLabel("Name").Value(text).OnChange(text.Set),
        ui.Row().Gap(8).Justify(Justify.End).Children(
            ui.Button().Text("Cancel").OnClick(() => dialog.Close()),
            // Enter presses it, also in the text input.
            ui.Button().Text("Rename").Primary(true).OnClick(() =>
            {
                name.Value = text.Value;
                dialog.Close();
            }))));
    // Returns at once. Until the dialog is closed, the user cannot operate `window`.
    dialog.Open(window);
});
```

### Message

A question to the user, or something to tell, in the platform's own form, over a window that cannot be operated meanwhile. The first answer destroys it, after its handler.

Ask a question with up to three answers, or tell something, with a Message, which `Open` shows over a window. The button that confirms is always there, and an empty text for it is "OK"; `reject` and `cancel` are there if they have a text. It is answered once: the handler of the first answer runs, and then the Message is destroyed. Enter confirms, and Escape cancels if there is `cancel`. There is no call that waits for the answer: it would stop the interface.

`ui.Message()` makes one, a `Message`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Title(string value)`<br>`Title(Signal<string> signal)` | `""` | Title of the window; of a Message, the question or what has happened, in a few words; of an OpenDialog or a SaveDialog, what the file is for, or nothing for the platform's own words. |
| `Text(string value)`<br>`Text(Signal<string> signal)` | `""` | Text the node shows. |
| `Confirm(string value)`<br>`Confirm(Signal<string> signal)` | `"OK"` | Text of the button that confirms, which is always there: an empty text is "OK". |
| `Reject(string value)`<br>`Reject(Signal<string> signal)` | `""` | Text of the button that says no, such as "Don't save"; empty means that there is none. |
| `Cancel(string value)`<br>`Cancel(Signal<string> signal)` | `""` | Text of the button that leaves everything as it is; empty means that there is none. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `OnConfirm(handler)` | `Action` | The user confirmed, with the button or with Enter, or chose files or a place for one. |
| `OnReject(handler)` | `Action` | The user chose the button that says no. |
| `OnCancel(handler)` | `Action` | The user cancelled, with the button or with Escape. Also a dialog for files that chose nothing which can be used. |

[Other methods](#other-methods): `Open(owner)`, `Destroy()`.

```csharp
window.OnCloseRequested(() => ui.Message()
    .Title("Save the changes?").Text("They are lost otherwise.")
    .Confirm("Save").OnConfirm(() =>
    {
        Save();
        window.Close();
    })
    .Reject("Don't save").OnReject(() => window.Close())
    // Without a handler, all stays as it is.
    .Cancel("Cancel")
    // Returns at once: what follows the answer is in the handlers.
    .Open(window));
```

### OpenDialog

The platform's dialog in which the user chooses files or folders that there are, over a window that cannot be operated meanwhile. The first answer destroys it, after its handler.

`Open` shows it over a window. The handler of `OnConfirm` gets full paths; reading and writing is up to the application. `OnCancel` runs for everything else that ends the dialog on the user's side. It is answered once, and the node is destroyed after the handler. With `extensions` only files that end in one of them are offered, and without any, all are.

`ui.OpenDialog()` makes one, a `OpenDialog`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Title(string value)`<br>`Title(Signal<string> signal)` | `""` | Title of the window; of a Message, the question or what has happened, in a few words; of an OpenDialog or a SaveDialog, what the file is for, or nothing for the platform's own words. |
| `Extensions(params string[] value)`<br>`Extensions<TList>(Signal<TList> signal)` | none | Which files are offered, by what comes after the last dot of their names, such as `txt`, without a dot. Without any, all. |
| `Multiple(bool value)`<br>`Multiple(Signal<bool> signal)` | `false` | Whether several rows can be selected, or several files chosen. Without it, a Table shows the first of several in `selection`. |
| `Folder(bool value)`<br>`Folder(Signal<bool> signal)` | `false` | Whether the user chooses folders instead of files; `extensions` has no meaning then. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `OnConfirm(handler)` | `Action<IReadOnlyList<string>>` | The user confirmed, with the button or with Enter, or chose files or a place for one. The handler gets `paths`: The full path of each file or folder that was chosen, at least one. |
| `OnCancel(handler)` | `Action` | The user cancelled, with the button or with Escape. Also a dialog for files that chose nothing which can be used. |

[Other methods](#other-methods): `Open(owner)`, `Destroy()`.

```csharp
var button = ui.Button().Id("open").Text("Open…").OnClick(() => ui.OpenDialog()
    .Extensions("txt", "md").Multiple(true)
    // Runs only if the user has chosen something, so `paths` has at least one.
    .OnConfirm(paths =>
    {
        foreach (var path in paths)
        {
            Load(path);
        }
    })
    // Returns at once: the platform shows its dialog after this turn.
    .Open(window));
```

### SaveDialog

The platform's dialog in which the user says where a file goes and what it is called, over a window that cannot be operated meanwhile. It writes nothing. The first answer destroys it, after its handler.

`Open` shows it over a window. The handler of `OnConfirm` gets the full path; writing is up to the application. It asks before it replaces a file, so the application does not ask again. `file_name` is a name alone, without a folder. It is answered once, and the node is destroyed after the handler.

`ui.SaveDialog()` makes one, a `SaveDialog`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Title(string value)`<br>`Title(Signal<string> signal)` | `""` | Title of the window; of a Message, the question or what has happened, in a few words; of an OpenDialog or a SaveDialog, what the file is for, or nothing for the platform's own words. |
| `Extensions(params string[] value)`<br>`Extensions<TList>(Signal<TList> signal)` | none | Which files are offered, by what comes after the last dot of their names, such as `txt`, without a dot. Without any, all. |
| `FileName(string value)`<br>`FileName(Signal<string> signal)` | `""` | The name that the file has if the user gives no other: a name alone, without a folder. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `OnConfirm(handler)` | `Action<string>` | The user confirmed, with the button or with Enter, or chose files or a place for one. The handler gets `path`: The full path of the file, which need not exist. The user has agreed to replace it if it does. |
| `OnCancel(handler)` | `Action` | The user cancelled, with the button or with Escape. Also a dialog for files that chose nothing which can be used. |

[Other methods](#other-methods): `Open(owner)`, `Destroy()`.

```csharp
window.OnCloseRequested(() => ui.Message()
    .Title("Save the changes?").Text("They are lost otherwise.")
    .Confirm("Save…").OnConfirm(SaveAs)
    .Reject("Don't save").OnReject(() => window.Close())
    .Cancel("Cancel")
    .Open(window));

void SaveAs() => ui.SaveDialog().FileName("notes.txt").Extensions("txt")
    .OnConfirm(path =>
    {
        // The platform has asked already whether to replace a file.
        Save(path);
        window.Close();
    })
    // Without a handler for `Cancel`, all stays as it is.
    .Open(window);
```

### Column

Lays out its children from top to bottom.

`gap` is the space between its children and `padding` that around them, in logical pixels. `align` is `start` by default, so children keep their natural size: set it to `stretch` where fields, rows and buttons should fill the width. Give `grow` 1 to the child that takes the rest of the height. A child that is hidden with `visible` false takes no space and no gap.

`ui.Column()` makes one, a `Column`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `Gap(double value)`<br>`Gap(Signal<double> signal)` | `0` | Space between adjacent children in logical pixels. Smallest: `0`. |
| `Padding(Insets value)`<br>`Padding(Signal<Insets> signal)` | 0 on all sides | Space between the container's edges and its children. Smallest: `0`. |
| `Align(Align value)`<br>`Align(Signal<Align> signal)` | `Align.Start` | Placement of the children on the cross axis; in a Grid, of each child in its row. |
| `Justify(Justify value)`<br>`Justify(Signal<Justify> signal)` | `Justify.Start` | Distribution of the children on the main axis. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `Child(node)`, `Children(first, second)`, `Insert(index, node)`, `Clear()`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```csharp
var name = ui.TextInput();
var column = ui.Column().Padding(16).Gap(8).Align(Align.Stretch).Justify(Justify.Center)
    .Children(
        // The text of the Label is the name of the field, also for screen readers.
        ui.Label().Text("Name").Names(name),
        name,
        // One node can leave the `Align` of its container.
        ui.Button().Text("Save").AlignSelf(AlignSelf.End));
```

### Row

Lays out its children from left to right.

`gap` is the space between its children and `padding` that around them, in logical pixels. Give `grow` 1 to the child that takes the rest, such as the TextInput next to a Button. `grow` and `justify` do nothing in a Row that is only as wide as its children, as it has no free space: stretch the Row. A child that is hidden with `visible` false takes no space and no gap.

`ui.Row()` makes one, a `Row`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `Gap(double value)`<br>`Gap(Signal<double> signal)` | `0` | Space between adjacent children in logical pixels. Smallest: `0`. |
| `Padding(Insets value)`<br>`Padding(Signal<Insets> signal)` | 0 on all sides | Space between the container's edges and its children. Smallest: `0`. |
| `Align(Align value)`<br>`Align(Signal<Align> signal)` | `Align.Start` | Placement of the children on the cross axis; in a Grid, of each child in its row. |
| `Justify(Justify value)`<br>`Justify(Signal<Justify> signal)` | `Justify.Start` | Distribution of the children on the main axis. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `Child(node)`, `Children(first, second)`, `Insert(index, node)`, `Clear()`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```csharp
var row = ui.Row().Gap(8).Align(Align.Center).Children(
    ui.TextInput().AccessibleLabel("Search").Grow(1),
    ui.Button().Text("Find"));
```

### Grid

Lays out its children in rows and columns, which they fill row by row. A column that has a child with `grow` takes the rest of the width.

Its rows have `columns` cells each, and an invisible child takes none. A column is as wide as its widest child, unless one of them has `grow`: then it takes a share of the rest of the width. A form is a Grid of two columns, a Label and its field by turns, with `grow` 1 on the fields. `column_span` lets a child take several columns of its row, and has no effect outside a Grid. A ScrollView in a Grid needs a `height` or `max_height` to scroll.

`ui.Grid()` makes one, a `Grid`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `Columns(double value)`<br>`Columns(Signal<double> signal)` | `1` | How many columns the Grid has. The whole part counts, and no more than 1,000. Smallest: `1`. |
| `Gap(double value)`<br>`Gap(Signal<double> signal)` | `0` | Space between adjacent children in logical pixels. Smallest: `0`. |
| `Padding(Insets value)`<br>`Padding(Signal<Insets> signal)` | 0 on all sides | Space between the container's edges and its children. Smallest: `0`. |
| `Align(Align value)`<br>`Align(Signal<Align> signal)` | `Align.Start` | Placement of the children on the cross axis; in a Grid, of each child in its row. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `Child(node)`, `Children(first, second)`, `Insert(index, node)`, `Clear()`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```csharp
var news = ui.State(false);
// Cells are filled row by row. The column of the fields has `Grow` and takes the rest of
// the width, that of the labels is as wide as the widest.
var (name, city) = (ui.TextInput(), ui.TextInput());
var form = ui.Grid().Columns(2).Gap(8).Padding(16).Align(Align.Center).Children(
    ui.Label().Text("Name").Names(name),
    name.Grow(1),
    ui.Label().Text("City").Names(city),
    city.Grow(1),
    // Takes both columns of a row of its own, and makes neither wider.
    ui.Checkbox().Text("Send me news").Checked(news).OnChange(news.Set).ColumnSpan(2));
```

### ScrollView

Shows one child, which may be larger than the view, and lets the user scroll it.

Put what may not fit into a ScrollView: it takes one child, usually a Column, and scrolls along its `axis`. Let it fill its container in the direction in which it scrolls, with `grow` 1 along that direction or `align` `stretch` across it, or give it a `height`; the containers around it fill theirs in the same way. Then it takes what the others leave, at least 100 pixels, and else it is as large as its content. `ScrollIntoView` shows a node.

`ui.ScrollView()` makes one, a `ScrollView`. It takes one child.

| Property | Default | What it is |
|---|---|---|
| `Axis(ScrollAxis value)`<br>`Axis(Signal<ScrollAxis> signal)` | `ScrollAxis.Vertical` | Direction in which the content scrolls; in the other one it fills the view. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `Child(node)`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```csharp
var entries = ui.Column().Gap(4);
for (var number = 1; number <= 50; number++)
{
    entries.Child(ui.Label().Text($"Entry {number}"));
}
var last = ui.Button().Text("The last one");
entries.Child(last);
// With `Stretch` above it, `Grow` gives it the rest of the window in both directions.
var column = ui.Column().Align(Align.Stretch).Grow(1).Children(
    ui.Button().Text("Show the last one").OnClick(() => last.ScrollIntoView()),
    ui.ScrollView().Grow(1).Child(entries));
```

### Tabs

Shows one of several pages, and a row of tabs with which the user chooses another. Without a `value` that names one, it is the first.

`value` names the page that is shown, by its `key`, or by its text if it has none; an empty or unknown one shows the first visible page. `OnChange` comes when the user has chosen another page. All pages exist at once and keep their state, but what is on a page that is not shown counts as hidden. The Tabs are as large as the largest page, so put a long page into a ScrollView.

`ui.Tabs()` makes one, a `Tabs`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `Value(string value)`<br>`Value(Signal<string> signal)` | `""` | What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `OnChange(handler)` | `Action<string>` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

[Other methods](#other-methods): `Child(node)`, `Children(first, second)`, `Insert(index, node)`, `Clear()`, `Focus()`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```csharp
var page = ui.State("general");
var settings = ui.Tabs().Id("settings")
    // Which page is shown. Without a `Value` it is the first, and the user chooses: an
    // application needs this only to know or to change the page.
    .Value(page).OnChange(page.Set)
    .Children(
        ui.Tab().Text("General").Key("general").Child(
            ui.Column().Padding(16).Child(ui.Checkbox().Text("Start at login"))),
        ui.Tab().Text("Server").Key("server").Child(ui.Column().Padding(16)));
// Shows the other page. What is on the first one stays as it is.
page.Value = "server";
```

### Tab

A page of Tabs, with the text of its tab.

It takes one child. Give it a `key` where its text changes, as in "Inbox (3)": without one, the page that is shown has another name then. Its child fills it like the child of a Window, and what sticks out is cut off. Where it needs more, put a Column into it.

`ui.Tab()` makes one, a `Tab`. It takes one child.

| Property | Default | What it is |
|---|---|---|
| `Text(string value)`<br>`Text(Signal<string> signal)` | `""` | Text the node shows. |
| `Key(string value)`<br>`Key(Signal<string> signal)` | `""` | What the `value` of the Tabs calls this page; empty means its `text`. It is one line: the core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control).

[Other methods](#other-methods): `Child(node)`, `Detach()`, `Destroy()`.

```csharp
var unread = ui.State(3);
// The `Key` stays the same while the text changes. Without one, the text is the key.
var inbox = ui.Tab().Key("inbox").Text(unread.Map(n => $"Inbox ({n})"))
    .Child(ui.ScrollView().Child(ui.Column()));
var sent = ui.Tab().Text("Sent").Child(ui.Column());
var mail = ui.Tabs().Value("Sent").Children(inbox, sent);
```

### Label

A piece of read-only text.

Leave its height to the layout: what does not fit is cut off, and the inspection reports `text_clipped`. An empty Label is one line high and has no width. `wrap` is true by default.

`style` makes it a heading, which screen readers find as one: `title` for that of a page, `heading` for that of a section. `names` takes the control beside it, or a container, whose name for screen readers is then the text of the Label, unless it has an `accessible_label`. A second Label for the same control is an error.

`ui.Label()` makes one, a `Label`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Text(string value)`<br>`Text(Signal<string> signal)` | `""` | Text the node shows. |
| `Wrap(bool value)`<br>`Wrap(Signal<bool> signal)` | `true` | Whether the text breaks into several lines when it does not fit. A TextArea without it scrolls sideways. |
| `Style(TextStyle value)`<br>`Style(Signal<TextStyle> signal)` | `TextStyle.Body` | Whether the text is a heading, for the eyes and for screen readers. |
| `Names(INode value)` | none | The node that the text of the Label names for assistive technology, as if it were its `accessible_label`, which wins if there is one. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```csharp
// The heading of a page, for the eyes and for screen readers.
var title = ui.Label().Text("Downloads").Style(TextStyle.Title);
var files = ui.State(3);
var status = ui.Label().Id("status").Text(files.Map(n => $"{n} files"));
```

### Button

A push button.

Its `OnClick` runs when the user presses it. `primary` marks the one that Enter presses in its Window or Dialog, and gives it the colour that the platform has for such a button. The control with the focus comes first, so a Button with the focus presses itself. A key that is held down counts once.

`ui.Button()` makes one, a `Button`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Text(string value)`<br>`Text(Signal<string> signal)` | `""` | Text the node shows. |
| `Primary(bool value)`<br>`Primary(Signal<bool> signal)` | `false` | Whether Enter presses this button in its window, unless the control with the focus takes the key. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `OnClick(handler)` | `Action` | The user activated the button, the header of a column or the item of a menu. |

[Other methods](#other-methods): `Focus()`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```csharp
var saved = ui.State(0);
var save = ui.Button().Id("save").Text("Save")
    .Enabled(saved.Map(n => n < 3))
    .OnClick(() => saved.Value++);
```

### TextInput

A single-line text field.

`OnChange` gets the text that the user has made, and `OnSubmit` runs for Enter. A TextInput without a handler for `OnSubmit` leaves Enter to the primary button. It has no `text` of its own, so have the Label beside it name it with `names`, or give it an `accessible_label`: a `placeholder` is not a name.

`ui.TextInput()` makes one, a `TextInput`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Value(string value)`<br>`Value(Signal<string> signal)` | `""` | What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |
| `Placeholder(string value)`<br>`Placeholder(Signal<string> signal)` | `""` | Hint shown while the text input is empty. The core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `OnChange(handler)` | `Action<string>` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |
| `OnSubmit(handler)` | `Action` | The user confirmed the text input, or the selected rows. |

[Other methods](#other-methods): `Focus()`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```csharp
var name = ui.State("");
var entered = ui.State("");
var input = ui.TextInput().Id("name").AccessibleLabel("Name").Placeholder("Your name")
    .Value(name)
    // The state takes over what the user types. Without this, no edit stays.
    .OnChange(name.Set)
    // Enter.
    .OnSubmit(() => entered.Value = name.Value);
```

### TextArea

A text field with several lines, which scrolls by itself.

`value` has `\n` alone between its lines, and each `OnChange` carries the whole text. By nature it is as wide as a TextInput and four lines high and does not grow with its content, so give it `grow` or a `height`. Enter starts a new line, and Tab leaves it. It has no `placeholder`, so give it an `accessible_label`.

`ui.TextArea()` makes one, a `TextArea`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Value(string value)`<br>`Value(Signal<string> signal)` | `""` | What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |
| `Wrap(bool value)`<br>`Wrap(Signal<bool> signal)` | `true` | Whether the text breaks into several lines when it does not fit. A TextArea without it scrolls sideways. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `OnChange(handler)` | `Action<string>` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

[Other methods](#other-methods): `Focus()`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```csharp
var notes = ui.State("Milk\nBread");
var area = ui.TextArea().Id("notes").AccessibleLabel("Notes")
    // Four lines high without this.
    .Grow(1)
    .Value(notes).OnChange(notes.Set);
```

### Checkbox

A box the user can check, with a label.

Take it for something that is on or off. `OnChange` gets the new state when the user changes it. A `checked` that follows a state needs that handler to set it, or what the user has done is undone. For a setting that takes effect at once, take a Toggle.

`ui.Checkbox()` makes one, a `Checkbox`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Text(string value)`<br>`Text(Signal<string> signal)` | `""` | Text the node shows. |
| `Checked(bool value)`<br>`Checked(Signal<bool> signal)` | `false` | Whether the box, the switch or the item of a menu is checked. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `OnChange(handler)` | `Action<bool>` | The user changed the node's value. The handler gets `checked`: Whether the box, the switch or the item of a menu is checked. |

[Other methods](#other-methods): `Focus()`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```csharp
var isAccepted = ui.State(false);
var terms = ui.Checkbox().Id("terms").Text("I accept the terms")
    .Checked(isAccepted).OnChange(isAccepted.Set);
```

### Toggle

A switch that is on or off, with a label.

Take it for a setting that takes effect at once. Its text is at the left and the switch at the right end of its frame, and a click on the text switches too. `OnChange` gets the new state. In a frame that is too narrow for both, the switch keeps its place and the text is cut off before it.

`ui.Toggle()` makes one, a `Toggle`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Text(string value)`<br>`Text(Signal<string> signal)` | `""` | Text the node shows. |
| `Checked(bool value)`<br>`Checked(Signal<bool> signal)` | `false` | Whether the box, the switch or the item of a menu is checked. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `OnChange(handler)` | `Action<bool>` | The user changed the node's value. The handler gets `checked`: Whether the box, the switch or the item of a menu is checked. |

[Other methods](#other-methods): `Focus()`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```csharp
var isDark = ui.State(false);
var dark = ui.Toggle().Id("dark").Text("Dark mode").Checked(isDark).OnChange(isDark.Set);
```

### Slider

A handle on a line that the user moves to choose a number.

For a number where about is enough; where it must be exact, take a TextInput. It allows `minimum` plus whole steps up to `maximum`, and `maximum` itself; with `step` 0 every number between the limits. `OnChange` comes for each move while the user drags. It is 160 pixels wide where nothing else says so, and the wheel never changes its value.

`ui.Slider()` makes one, a `Slider`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Value(double value)`<br>`Value(Signal<double> signal)` | `0` | The number the control shows: where a Slider stands, or how far a ProgressBar is. |
| `Minimum(double value)`<br>`Minimum(Signal<double> signal)` | `0` | The smallest number the user can choose. |
| `Maximum(double value)`<br>`Maximum(Signal<double> signal)` | `100` | The largest number: the end of a Slider, or a full ProgressBar. |
| `Step(double value)`<br>`Step(Signal<double> signal)` | `1` | How far apart the numbers are that the user can choose, counted from `minimum`; 0 for no steps. Smallest: `0`. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `OnChange(handler)` | `Action<double>` | The user changed the node's value. The handler gets `value`: The number the control shows: where a Slider stands, or how far a ProgressBar is. |

[Other methods](#other-methods): `Focus()`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```csharp
// A number with a point: `ui.State(30)` would be a state of `int`.
var volume = ui.State(30.0);
var slider = ui.Slider().Id("volume").AccessibleLabel("Volume").Step(5)
    .Value(volume).OnChange(volume.Set);
```

### ProgressBar

A bar that shows how far some work is.

The part `value` / `maximum` of its bar is filled. With `indeterminate` it shows that something goes on, in the way of the platform, and ignores `value`. It takes no focus. It is 160 pixels wide where nothing else says so, and needs a name: from a Label that `names` it, or its `accessible_label`.

`ui.ProgressBar()` makes one, a `ProgressBar`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Value(double value)`<br>`Value(Signal<double> signal)` | `0` | The number the control shows: where a Slider stands, or how far a ProgressBar is. |
| `Maximum(double value)`<br>`Maximum(Signal<double> signal)` | `100` | The largest number: the end of a Slider, or a full ProgressBar. |
| `Indeterminate(bool value)`<br>`Indeterminate(Signal<bool> signal)` | `false` | Whether the progress is unknown: the bar then moves by itself and shows no `value`. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```csharp
var done = ui.State(3.0);
var progress = ui.ProgressBar().Id("upload").AccessibleLabel("Upload").Maximum(8)
    .Value(done);
```

### Image

A picture. Without an `accessible_label` it is decoration, which screen readers pass over.

The application gives the bytes of a PNG or JPEG file as `data`. By nature it has the size of the picture, one pixel of the file for one logical pixel, and `fit` says how it lies in a frame of other proportions. Without an `accessible_label` it is decoration. What is no picture shows nothing, and the inspection reports `broken_image`; the call cannot fail.

`ui.Image()` makes one, a `Image`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Data(ReadOnlyMemory<byte> value)`<br>`Data(Signal<ReadOnlyMemory<byte>> signal)` | none | The file of the picture, PNG or JPEG. One pixel of it is one logical pixel, unless the Image has a `width`: then the height follows. By itself it gets no narrower than the picture: a large one that is to follow its window has a `width` of 0 and `grow` in a Row. |
| `Fit(ImageFit value)`<br>`Fit(Signal<ImageFit> signal)` | `ImageFit.Contain` | How the picture lies in a frame of other proportions. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```csharp
// Beside the program, with CopyToOutputDirectory in its project.
var file = File.ReadAllBytes(Path.Combine(AppContext.BaseDirectory, "logo.png"));
var logo = ui.Image().Id("logo").AccessibleLabel("Logo of Example").Data(file).Width(120);
```

### Select

Shows one of several options and lets the user choose another from a list.

Take it for more than about five options. `value` is the text of the chosen option, and empty means that none is. Two equal options, or an empty one, are an error. A `value` that is none of the options shows nothing and stays, so `options` and `value` may change in either order. `OnChange` comes once, when the user has chosen.

`ui.Select()` makes one, a `Select`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Options(params string[] value)`<br>`Options<TList>(Signal<TList> signal)` | none | Texts to choose from, all different and none empty. Each is one line: the core removes line breaks (CR and LF). |
| `Value(string value)`<br>`Value(Signal<string> signal)` | `""` | What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `OnChange(handler)` | `Action<string>` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

[Other methods](#other-methods): `Focus()`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```csharp
var paper = ui.State("A4");
var format = ui.Select().Id("format").AccessibleLabel("Paper")
    .Options("A4", "Letter", "Legal").Value(paper).OnChange(paper.Set);
```

### RadioGroup

Shows several options one below the other, each with a radio button, of which the user chooses one.

Take it for one of a few options, all in sight. What a Select says of `value`, of the options and of what the application sets holds for it too. `OnChange` comes once for each choice of the user. It has no `text` of its own, so have the Label beside it name it with `names`, or give it an `accessible_label`.

`ui.RadioGroup()` makes one, a `RadioGroup`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Options(params string[] value)`<br>`Options<TList>(Signal<TList> signal)` | none | Texts to choose from, all different and none empty. Each is one line: the core removes line breaks (CR and LF). |
| `Value(string value)`<br>`Value(Signal<string> signal)` | `""` | What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `OnChange(handler)` | `Action<string>` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

[Other methods](#other-methods): `Focus()`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```csharp
var sides = ui.State("One");
var printed = ui.RadioGroup().Id("sides").AccessibleLabel("Sides")
    .Options("One", "Both").Value(sides).OnChange(sides.Set);
```

### Table

Shows the texts of many records as rows, which can be selected, below the headers of its columns.

It scrolls by itself: give it `grow` or a `height`. The selection is a list of keys, also without `multiple`, so it survives sorting; `OnChange` gets all that are selected, and `OnSubmit` runs for Enter and a double click. A `Selection` that follows a state needs `OnChange` to set it, and the key of a removed record stays in the selection until the user selects again: reading the record by its key tells whether it is still there. `ScrollTo` brings the row of a key into view.

`ui.Table()` makes one, a `Table`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `Selection(params string[] value)`<br>`Selection<TList>(Signal<TList> signal)` | none | Keys of the selected records. A key that no record has is kept and shows nothing. |
| `Multiple(bool value)`<br>`Multiple(Signal<bool> signal)` | `false` | Whether several rows can be selected, or several files chosen. Without it, a Table shows the first of several in `selection`. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `OnChange(handler)` | `Action<IReadOnlyList<string>>` | The user changed the node's value. The handler gets `selection`: Keys of the selected records. A key that no record has is kept and shows nothing. |
| `OnSubmit(handler)` | `Action` | The user confirmed the text input, or the selected rows. |

[Other methods](#other-methods): `Child(node)`, `Children(first, second)`, `Insert(index, node)`, `Clear()`, `Focus()`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Records(records, texts)`, `ScrollTo(key)`, `Detach()`, `Destroy()`.

```csharp
// Each has a key, a text that no other one has.
var files = ui.Records(ReadFolder(), file => file.Path);
// The keys of the selected records.
var chosen = ui.State<IReadOnlyList<string>>([]);
var table = ui.Table().Id("files").AccessibleLabel("Files").Multiple(true)
    .Children(
        ui.TableColumn().Text("Name").Grow(1),
        ui.TableColumn().Text("Size").Width(90))
    .Records(files, file => [file.Name, $"{file.Size} kB"])
    .OnChange(chosen.Set)
    // Enter, or a double click.
    .OnSubmit(() => OpenAll(chosen.Value));
var count = files.Map(all => $"{all.Count} files");
// Changes one row, and looks at nothing else.
files.Update("src/main.rs", file => file with { Size = 13 });

// A right click selects the row first, so it is among the chosen ones.
table.ContextMenu(ui.Menu().Child(ui.MenuItem().Text("Delete").OnClick(() =>
{
    foreach (var key in chosen.Value)
    {
        files.Remove(key);
    }
})));
```

### TableColumn

A column of a Table, with its header.

`text` is its header. The Table does not sort: name the column to the records with `keep_sorted`, and a click on it sorts them and keeps them so. Else the application sorts, in `OnClick` of the TableColumn, and `sort` shows the arrow. A column is 120 pixels wide where `width` says nothing else, and what is left of the width of the Table is shared by `grow`. The user may drag its width, and the application does not learn of that.

`ui.TableColumn()` makes one, a `TableColumn`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Text(string value)`<br>`Text(Signal<string> signal)` | `""` | Text the node shows. |
| `Width(Length value)`<br>`Width(Signal<Length> signal)` | `Length.Auto` | Width in logical pixels; for a Window or Dialog, the initial content width. |
| `Grow(double value)`<br>`Grow(Signal<double> signal)` | `0` | Share of the container's free space the node takes. In a Grid, it fills its cell, and its column takes the rest of the width. Smallest: `0`. |
| `TextAlign(TextAlign value)`<br>`TextAlign(Signal<TextAlign> signal)` | `TextAlign.Start` | Where the texts of the column and its header are. |
| `Sort(SortOrder value)`<br>`Sort(Signal<SortOrder> signal)` | `SortOrder.None` | The arrow in the header. The rows are as the records are, which the application sorts, unless the records are kept sorted: then they set this. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `OnClick(handler)` | `Action` | The user activated the button, the header of a column or the item of a menu. |

[Other methods](#other-methods): `Detach()`, `Destroy()`.

```csharp
var files = ui.Records(ReadFolder(), file => file.Path);
var name = ui.TableColumn().Id("name").Text("Name").Grow(1);
var size = ui.TableColumn().Id("size").Text("Size").Width(90).TextAlign(TextAlign.End);
// The application sorts, and says where the arrow is.
name.OnClick(() =>
{
    files.SortBy(file => file.Name);
    name.Sort(SortOrder.Ascending);
    size.Sort(SortOrder.None);
});
size.OnClick(() =>
{
    files.SortByDescending(file => file.Size);
    size.Sort(SortOrder.Descending);
    name.Sort(SortOrder.None);
});
```

### Separator

A line across its container, between what comes before and after it.

It is upright in a Row and lies elsewhere. It has no property for its direction and takes no focus. Its thickness is that of the platform. In a Menu it divides the items.

`ui.Separator()` makes one, a `Separator`. It has no children.

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```csharp
var line = ui.Separator().Id("line");
```

### Menu

A list of commands that opens: in the menu bar of a Window, or beside an item of another Menu. A Separator divides its items.

The Menus of a Window are its menu bar, and a Window takes any number of them besides its one child. A Menu in a Menu opens beside its entry. A Menu has no frame and takes no part in the layout. `ContextMenu` gives a node in a container a Menu of its own.

On macOS the Menus are in the bar of the screen while the window is in front.

The guidelines of GNOME want no menu bar but a button in the title bar; Nativane shows a bar there too for now.

`ui.Menu()` makes one, a `Menu`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `Text(string value)`<br>`Text(Signal<string> signal)` | `""` | Text the node shows. |

Shared properties: [common](#shared-common), [control](#shared-control).

[Other methods](#other-methods): `Child(node)`, `Children(first, second)`, `Insert(index, node)`, `Clear()`, `Detach()`, `Destroy()`.

```csharp
window.Child(ui.Menu().Text("File").Children(
    ui.MenuItem().Text("Save").Shortcut("Ctrl+S").Enabled(isChanged).OnClick(Save),
    ui.Separator(),
    // Asks each window to close, as its button does.
    ui.MenuItem().Role(MenuRole.Quit)));
window.Child(ui.Menu().Text("Edit").Children(
    ui.MenuItem().Role(MenuRole.Undo),
    ui.MenuItem().Role(MenuRole.Redo),
    ui.Separator(),
    ui.MenuItem().Role(MenuRole.Cut),
    ui.MenuItem().Role(MenuRole.Copy),
    ui.MenuItem().Role(MenuRole.Paste)));
```

### MenuItem

A command in a Menu.

Its `OnClick` runs when the user chooses it. A MenuItem with a `role` such as "quit" or "copy" has the text and the shortcut of the platform, and does its work without a handler; only the roles "about" and "settings" need one. `checked` shows a mark that only the application sets. A shortcut belongs to the item in the menu bar; in a context menu it is only shown.

`ui.MenuItem()` makes one, a `MenuItem`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Text(string value)`<br>`Text(Signal<string> signal)` | `""` | Text the node shows. |
| `Checked(bool value)`<br>`Checked(Signal<bool> signal)` | `false` | Whether the box, the switch or the item of a menu is checked. |
| `Shortcut(string value)`<br>`Shortcut(Signal<string> signal)` | `""` | Keys that choose the item while its menu is closed, such as "Ctrl+S": Ctrl, Alt, Shift, then a letter, a digit, F1 to F12 or a named key such as Delete, Up or Plus. Ctrl is Command on macOS. Empty means none. |
| `Role(MenuRole value)`<br>`Role(Signal<MenuRole> signal)` | `MenuRole.None` | What the item is for, if every platform has such an item. It then has the text and the shortcut of the platform where the application sets none. |

Shared properties: [common](#shared-common), [control](#shared-control).

| Event | The handler | When |
|---|---|---|
| `OnClick(handler)` | `Action` | The user activated the button, the header of a column or the item of a menu. |

[Other methods](#other-methods): `Detach()`, `Destroy()`.

```csharp
var wraps = ui.State(true);
var item = ui.MenuItem().Text("Wrap lines")
    .Checked(wraps)
    // `Checked` shows a mark and nothing else: the handler changes it.
    .OnClick(() => wraps.Value = !wraps.Value);
```

### List

Shows many records as rows of nodes, which a function of the application builds: only those in view and some around them. All rows are equally high.

Nothing in it can be selected; a row has buttons instead. The function of `Records` builds the row of one record and returns its node, which may have others in it; it gets a signal of the record, which changes with it. It runs once each time a row is built, for those in view and some around them, and again for one that comes back after scrolling. It changes nothing: making a state and changing records are errors there. What it makes, such as handlers and signals with all that they capture, goes with the row. If it fails, the row stays empty and the error goes where those of handlers go.

The signal of the record is a `Signal<T>`.

`ui.List()` makes one, a `List`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `RowHeight(Length value)`<br>`RowHeight(Signal<Length> signal)` | `Length.Auto` | Height of each row in logical pixels; `auto` is that of the first row that the List makes, at the width that it has then, and stays so. A row that needs more is cut off, and its own size has no effect. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `Focus()`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Records(records, row)`, `ScrollTo(key)`, `Detach()`, `Destroy()`.

```csharp
var todos = ui.Records(ReadTodos(), todo => todo.Key);
// Builds the row of one record, whose signal it gets. `ui.State` is an error in there:
// what has to last belongs into the record.
var rows = ui.List().Id("todos").AccessibleLabel("Tasks").Grow(1)
    .Records(todos, todo => ui.Checkbox()
        .Text(todo.Map(one => one.Title))
        .Checked(todo.Map(one => one.IsDone))
        .OnChange(isDone => todos.Put(todo.Value with { IsDone = isDone })));
```

### NativeHost

Hosts one platform widget supplied by the application.

What no kind of node offers, such as a drawing, a video or a browser view, is a widget of the platform in a NativeHost. It is a leaf in the layout. Give it `grow`, or a `width` and a `height`, where the widget has no size of its own. The widget gets the wheel first. An agent sees only its type and frame, unless `kind_name`, `value` and `parts` tell more. It sets a value and clicks on a part only through `OnSetValue` and `OnClickPart`, which do what the user does there.

`ui.NativeHost()` makes one, a `NativeHost`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Value(string value)`<br>`Value(Signal<string> signal)` | `""` | What the widget shows, as a text for an agent, such as "3" for a rating. The user does not see it. |
| `KindName(string value)`<br>`KindName(Signal<string> signal)` | `""` | What kind of control the widget is, for an agent, such as "Rating". Shown in place of NativeHost. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `OnSetValue(handler)` | `Action<string>` | An agent asks for a value: do what the user does to choose it. Never sent for what the user does. The handler gets `value`: The value that the widget is to have. |
| `OnClickPart(handler)` | `Action<string>` | An agent clicks on one of the `parts`: do what a click of the user there does. Never sent for one of the user. The handler gets `part`: The name of the part. |

[Other methods](#other-methods): `Focus()`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`, `Content(widget)`, `RemoveContent()`, `Follow(signal, show)`, `Parts(tell)`.

```csharp
// A widget may ask for little space, so say what it gets. `Content` puts one in, see
// "Widgets of the platform". Without one the host keeps its place, and is empty.
var video = ui.NativeHost().Id("video").AccessibleLabel("Video").Width(320).Height(180);
```

## Shared properties

### Shared: common

Every kind has these.

| Property | Default | What it is |
|---|---|---|
| `Id(string value)`<br>`Id(Signal<string> signal)` | `""` | Application-chosen name of the node for tests and agents; empty means none. |
| `Visible(bool value)`<br>`Visible(Signal<bool> signal)` | `true` | Whether the node is shown; an invisible node takes no space. |
| `AccessibleLabel(string value)`<br>`AccessibleLabel(Signal<string> signal)` | `""` | Name of the node for assistive technology. |
| `AccessibleDescription(string value)`<br>`AccessibleDescription(Signal<string> signal)` | `""` | Longer description of the node for assistive technology. |

### Shared: control

Every kind except `Window` and `Dialog` and `Message` and `OpenDialog` and `SaveDialog` and `TableColumn` has these.

| Property | Default | What it is |
|---|---|---|
| `Enabled(bool value)`<br>`Enabled(Signal<bool> signal)` | `true` | Whether the user can operate the node. |

### Shared: item

How a node takes part in its container's layout. Every kind except `Window` and `Dialog` and `Message` and `OpenDialog` and `SaveDialog` and `Tab` and `TableColumn` and `Menu` and `MenuItem` has these.

| Property | Default | What it is |
|---|---|---|
| `Width(Length value)`<br>`Width(Signal<Length> signal)` | `Length.Auto` | Width in logical pixels; for a Window or Dialog, the initial content width. |
| `Height(Length value)`<br>`Height(Signal<Length> signal)` | `Length.Auto` | Height in logical pixels; for a Window or Dialog, the initial content height. |
| `MinWidth(Length value)`<br>`MinWidth(Signal<Length> signal)` | `Length.Auto` | Smallest width the layout may give the node. |
| `MinHeight(Length value)`<br>`MinHeight(Signal<Length> signal)` | `Length.Auto` | Smallest height the layout may give the node. |
| `MaxWidth(Length value)`<br>`MaxWidth(Signal<Length> signal)` | `Length.Auto` | Largest width the layout may give the node. |
| `MaxHeight(Length value)`<br>`MaxHeight(Signal<Length> signal)` | `Length.Auto` | Largest height the layout may give the node. |
| `Grow(double value)`<br>`Grow(Signal<double> signal)` | `0` | Share of the container's free space the node takes. In a Grid, it fills its cell, and its column takes the rest of the width. Smallest: `0`. |
| `Shrink(double value)`<br>`Shrink(Signal<double> signal)` | `1` | How readily the node gives up size when space is short. Smallest: `0`. |
| `AlignSelf(AlignSelf value)`<br>`AlignSelf(Signal<AlignSelf> signal)` | `AlignSelf.Auto` | Placement on the cross axis, overriding the container's `align`. |
| `ColumnSpan(double value)`<br>`ColumnSpan(Signal<double> signal)` | `1` | How many columns of a Grid the node takes. It counts only in a Grid. The whole part counts, and more than the Grid has counts as all of them. Smallest: `1`. |

## Other methods

| Method | Kinds | What it does |
|---|---|---|
| `Child(node)` | Window, Dialog, Column, Row, Grid, ScrollView, Tabs, Tab, Table, Menu | Adds a node after the other children. One that is a child already, here or elsewhere, is moved. A Window, a Dialog and a ScrollView take one only. |
| `Children(first, second)` | Column, Row, Grid, Tabs, Table, Menu | Adds several nodes, as `child` does. |
| `Insert(index, node)` | Column, Row, Grid, Tabs, Table, Menu | The same as `child`, but the node is at `index` afterwards, counted from 0. |
| `Clear()` | Column, Row, Grid, Tabs, Table, Menu | Destroys all children. |
| `Focus()` | Tabs, Button, TextInput, TextArea, Checkbox, Toggle, Slider, Select, RadioGroup, Table, List, NativeHost | Gives it the keyboard focus, when all changes made so far are shown. It may be called at any time, also in the handler that empties the input and before the window is shown; of several calls before the next picture, the last one counts. Without effect if it is not shown or not enabled by then. |
| `ScrollIntoView()` | Column, Row, Grid, ScrollView, Tabs, Label, Button, TextInput, TextArea, Checkbox, Toggle, Slider, ProgressBar, Image, Select, RadioGroup, Table, Separator, List, NativeHost | Scrolls every ScrollView that it is in, as far as needed to show it, when all changes made so far are shown. It may be called at any time, like `focus` and together with it: the focus is given first. In each ScrollView the last call before the next picture counts. |
| `ContextMenu(menu)` | Column, Row, Grid, ScrollView, Tabs, Label, Button, TextInput, TextArea, Checkbox, Toggle, Slider, ProgressBar, Image, Select, RadioGroup, Table, Separator, List, NativeHost | Opens this Menu when the user asks for one here: with the right button, with Ctrl and a click on macOS, or with the key for it on Windows and Linux. Of several nodes at one place the innermost one with a menu counts. The Menu is no child, but goes with the node, and with another one in its place. A right click in a Table selects the row first, so the handler of an item finds it in the selection. |
| `RemoveContextMenu()` | Column, Row, Grid, ScrollView, Tabs, Label, Button, TextInput, TextArea, Checkbox, Toggle, Slider, ProgressBar, Image, Select, RadioGroup, Table, Separator, List, NativeHost | Destroys the Menu that `context_menu` has set. |
| `Open(owner)` | Dialog, Message, OpenDialog, SaveDialog | Shows it over a Window or a Dialog, its owner, and returns at once. While it is shown, the user cannot operate the windows that it is in front of; handlers, posted work and other windows go on. It is open until it is closed or, for a Message, answered, and goes with its owner. Opening it again is an error: make a new one. |
| `Records(records, texts)` | Table | Shows these records, each as a row, in place of those that it has. The function returns the texts of one, in the order of the columns. It is called again when the record has changed. Selection and position stay. |
| `Records(records, row)` | List | Shows these records, each as a row of nodes, in place of those that it has. The function builds the row of one from the signal of its record and returns its node. It runs for the rows in view and some around them, and what it makes goes with the row. |
| `ScrollTo(key)` | Table, List | Scrolls to the record with this key, as far as needed to show its row, when all changes made so far are shown. Without effect if there is no such record then. |
| `Close()` | Window, Dialog | Closes the window: runs the handler of `closed`, and then destroys it with all that is in it. The Dialogs over it are closed before it, and a Message over it goes without an answer. It does not ask `close_requested`. |
| `Detach()` | Column, Row, Grid, ScrollView, Tabs, Tab, Label, Button, TextInput, TextArea, Checkbox, Toggle, Slider, ProgressBar, Image, Select, RadioGroup, Table, TableColumn, Separator, Menu, MenuItem, List, NativeHost | Takes it out of its parent. It keeps its state and can be a child again. |
| `Destroy()` | Message, OpenDialog, SaveDialog, Column, Row, Grid, ScrollView, Tabs, Tab, Label, Button, TextInput, TextArea, Checkbox, Toggle, Slider, ProgressBar, Image, Select, RadioGroup, Table, TableColumn, Separator, Menu, MenuItem, List, NativeHost | Destroys it with all that is in it. Its handlers are dropped, and using it again is an error. |
| `Content(widget)` | NativeHost | Shows a widget of the platform in it, in place of the one it has. |
| `RemoveContent()` | NativeHost | Takes the widget out of it, so that it can be used elsewhere. |
| `Follow(signal, show)` | NativeHost | Has the widget in it follow a state or signal: the function gets the value and shows it in the widget. It runs once the interface is built, and again after each handler that has changed the signal, until the node is destroyed. It may do what a handler may. A second call adds a function. |
| `Parts(tell)` | NativeHost | Has a function tell an agent the parts of the widget, such as the bars of a chart, each with a name, a text and a frame in the host. It is asked whenever an agent looks, reads states and sets none. |

## Enums

### Align

How a container places its children on the cross axis.

| Value | What it means |
|---|---|
| `Align.Start` | At the start of the cross axis. |
| `Align.Center` | Centered on the cross axis. |
| `Align.End` | At the end of the cross axis. |
| `Align.Stretch` | Stretched to fill the cross axis. |

### AlignSelf

How one node is placed on the cross axis of its container.

| Value | What it means |
|---|---|
| `AlignSelf.Auto` | As the container's `align` says. |
| `AlignSelf.Start` | At the start of the cross axis. |
| `AlignSelf.Center` | Centered on the cross axis. |
| `AlignSelf.End` | At the end of the cross axis. |
| `AlignSelf.Stretch` | Stretched to fill the cross axis. |

### Justify

How a container distributes its children on the main axis.

| Value | What it means |
|---|---|
| `Justify.Start` | Packed at the start of the main axis. |
| `Justify.Center` | Packed in the middle of the main axis. |
| `Justify.End` | Packed at the end of the main axis. |
| `Justify.SpaceBetween` | The free space is spread evenly between the children. |

### ScrollAxis

The direction in which the content of a ScrollView scrolls.

| Value | What it means |
|---|---|
| `ScrollAxis.Vertical` | Up and down. |
| `ScrollAxis.Horizontal` | To the left and to the right. |

### TextAlign

Where the texts of a TableColumn are.

| Value | What it means |
|---|---|
| `TextAlign.Start` | At the left. |
| `TextAlign.Center` | In the middle. |
| `TextAlign.End` | At the right, as numbers are. |

### SortOrder

What the arrow in the header of a TableColumn says about the order of the rows.

| Value | What it means |
|---|---|
| `SortOrder.None` | No arrow: the rows are not sorted by this column. |
| `SortOrder.Ascending` | The smallest first. |
| `SortOrder.Descending` | The largest first. |

### MenuRole

What a MenuItem is for, if every platform has such an item.

| Value | What it means |
|---|---|
| `MenuRole.None` | Something of the application. |
| `MenuRole.About` | Tells about the application, which shows that in its handler. |
| `MenuRole.Settings` | Opens the settings of the application, which does that in its handler. |
| `MenuRole.Quit` | Asks each Window to close. |
| `MenuRole.Undo` | Takes back the last edit in the control with the focus. |
| `MenuRole.Redo` | Repeats what was taken back. |
| `MenuRole.Cut` | Moves what is selected to the clipboard. |
| `MenuRole.Copy` | Copies what is selected to the clipboard. |
| `MenuRole.Paste` | Puts in what the clipboard has. |
| `MenuRole.SelectAll` | Selects all in the control with the focus. |

### ImageFit

How the picture of an Image lies in a frame of other proportions.

| Value | What it means |
|---|---|
| `ImageFit.Contain` | All of it, as large as fits, in the middle. |
| `ImageFit.Cover` | It fills the frame, and what sticks out of the middle is cut off. |
| `ImageFit.Fill` | Stretched to the frame, out of its proportions. |

### TextStyle

What the text of a Label is: how it looks, and what screen readers say of it.

| Value | What it means |
|---|---|
| `TextStyle.Body` | A text like any other. |
| `TextStyle.Heading` | The heading of a section, of level 2. |
| `TextStyle.Title` | The title of a page, a heading of level 1. |
