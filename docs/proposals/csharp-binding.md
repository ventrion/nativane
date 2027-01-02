# A binding for C#

Written on 2027-01-01 against .NET 10.0.16 and the branch `extensions`, and accepted by the owner on the same day. The [roadmap](../roadmap.md) has it as experimental at first. Terms are those of [CONTEXT.md](../../CONTEXT.md).

## Where it stands

On 2027-01-02. What holds is in section 10 and 11 of the [architecture](../architecture.md) and in [ADR 0042](../adr/0042-the-binding-for-csharp.md). The rest of this page is the proposal as it was accepted.

**All ten parts are written.** All of it ran on Linux, without a screen and with GTK4. Parts 1 to 7, which are the binding, its tests, the suite, the examples and Windows Forms and WPF, also passed in the part `csharp` of `check.yml` on Windows Server 2025 and macOS 15 and 26.

**On nuget.org** the organization `Nativane` has the package `Nativane` in version `0.0.1-alpha`. It is empty and keeps the name. Trusted publishing is set up.

**Open, for the owner** ([how](../releasing.md#c)):

- The prefix `Nativane.` is not reserved yet. Until then somebody else can take `Nativane.Canvas`.
- The first release: the variable `PUBLISH_NUGET`. With it `published` in `site/src/data/packages.json` becomes `true`, and "has no packages yet" goes out of [docs/state.md](../state.md) and the [reference](../reference/csharp.md.in).

**Open, of the [conditions](#what-it-costs) for "no longer experimental":**

- 4: a page in Windows Forms and WPF on two monitors with different scales. Both are tested with one monitor, and Windows Forms also at 150 %.
- 5: extensions, the canvas and the browser view in C# have not run on Windows and macOS yet.
- 6: the packages on machines that did not build them. The jobs in `release.yml` are there and have not run yet.
- 7: the steps of the skill and of the page for extensions have not run on Windows and macOS yet.
- 8: a version that was out as `alpha`, and an application written from the documentation alone.

## In short

**We build it, for .NET 10, as a binding like those for Python and Go.**

- **The shape of section 10 of the [architecture](../architecture.md#10-bindings) fits.** C# has overloading, so a property takes a value or a signal under one name, and the compiler refuses wrong names and types.
- **The C ABI stays as it is.** No new function and no bridge in C: C# calls the library itself.
- **`Run` blocks, and a handler may be `async`.** What follows an `await` is back on the thread of the application, as in WPF and Windows Forms.
- **A small application stays small.** Compiled ahead of time (AOT), the counter of the trial is a program of 1.5 MB beside the library of 5.7 MB. Both can also be one file.

```csharp
using Nativane;

new App("org.example.Counter").Run(ui =>
{
    var count = ui.State(0);

    ui.Window().Title("Counter").Child(
        ui.Column().Gap(12).Children(
            ui.Label().Text(count.Map(n => $"Count: {n}")),
            ui.Button().Text("Add").OnClick(() => count.Value++),
            ui.Button().Text("Load").OnClick(async () =>
            {
                using var http = new HttpClient();
                count.Value = int.Parse(await http.GetStringAsync("https://example.org/count"));
            })));
});
```

**Decided by the owner on 2027-01-01:**

1. **.NET 10 is the oldest version that we support.** It has support until [14 November 2028](https://dotnet.microsoft.com/platform/support/policy), and .NET 8 and 9 have had none since November 2026. Programs for .NET 11 can use the same package.
2. **A state is read and written as `count.Value`,** because a binding has to feel natural to those who write the language. The other languages have `get`, `set` and `update`. `Set` stays beside it, for `OnChange(name.Set)`.
3. **One package, `Nativane`, has the library for all platforms,** about 9 MB.
4. **The name on NuGet.** The organisation `Nativane` exists there. The name of a package belongs to us only with its first upload, and the prefix `Nativane.`, for extensions such as `Nativane.Canvas`, has to be [asked for](https://learn.microsoft.com/en-us/nuget/nuget-org/id-prefix-reservation). Both are steps of the owner, before the first release with C#.

## What was tried

The trial is a generator of 80 lines, which makes all 29 kinds from the spec, and 430 lines by hand: signals, callbacks, errors, `Run` and `Start`. It called the real library on Linux without a screen and with GTK 4.14, on Windows Server 2025, and on macOS 15 and 26. The code is in the history of the branch `csharp`, in `trials/csharp` of commit `bb94e19`. It is not the binding.

"All" is Linux without a screen and with GTK4, Windows, and both versions of macOS.

| Tried | Where | Result |
|---|---|---|
| The counter and the form, operated by our test of the examples through the inspection | Linux, no screen | both pass |
| Clicks, typed text with an emoji, a button that follows two signals | all | works |
| Three wrong calls in one interface | all | `Run` throws one exception with all three and their lines |
| Who is on which thread after an `await` | all | [as below](#the-thread) |
| 20,000 signals that nobody uses any more | Linux without a screen, Windows, macOS | all released; at the end the library holds no callback |
| 2,000 clicks while another thread runs the garbage collector, with a pause of 1 ms | Linux without a screen, macOS 26 | no callback is lost, and no click is slower |
| The same without a pause | Linux without a screen, Windows, macOS | no callback is lost. On macOS a click then takes about 0.15 s, so 300 were counted on macOS 26, and on macOS 15 the 2,000 did not end within a minute. No application runs the collector like this |
| 4,000 tasks posted by four threads | Linux without a screen, Windows | all arrive. On macOS the trial did not run, as it has the application on a thread that is not the first, which AppKit refuses |
| AOT, and trimming | AOT on Linux without a screen, Windows and macOS; trimming on Linux | no warning; errors keep their lines |
| A page in a window of Windows Forms and of WPF | Windows | works, `await` too |
| A NuGet package with the library in it | Linux | found with `dotnet run` and in four ways to publish |
| An extension in an assembly of its own: a value, an event, an error, the end | Linux, no screen | works, with AOT too |
| F# | Linux, no screen | works, with lines in errors |
| Ctrl-C, which the program caught and gave to `Quit` | Linux, no screen | the handler of `closed` runs, exit code 130 |

**Not tried:** the suite for bindings; a Table, a List and other records; menus and dialogs for files; `Content` with a widget of the platform, and `Start` with GTK4 and AppKit; input methods; a real mouse and keyboard, as the clicks came from the functions for tests; ARM on Linux and Windows; WPF with one scale for each monitor; and a package with the libraries of several platforms at once.

## Which .NET

**.NET 10 and C# 14.** Later versions run what was built for it. The runners for Windows and macOS have the SDK of .NET 11, and built and ran the trial for 10.

**AOT and trimming work without a warning,** because everything that crosses to C is known when the program is compiled: `LibraryImport` for calls, and static methods with `UnmanagedCallersOnly` for callbacks. Nothing uses reflection. The project is marked with `IsAotCompatible`, so the compiler reports whoever breaks this, and warnings are errors.

The counter on Linux, with `InvariantGlobalization`, without which AOT takes 0.1 MB more. Not counted is the library of Nativane, which has 5.7 MB in the release 0.2.0:

| Published | Size | Start and end, without a screen |
|---|---|---|
| for an installed .NET | 0.4 MB in 5 files | 0.09 s |
| with .NET, trimmed, one file | 14.9 MB | 0.16 s |
| **AOT** | **1.5 MB, one file** | **0.02 s** |

**One file with everything.** AOT can also link the static library, `libnativane_ffi.a` or `nativane_ffi.lib`. That worked on Linux without a screen, on Windows and on macOS. On Windows and macOS the project has to name the libraries of the system. The file had 7.2 MB on Linux, 7.8 on Windows and 9.7 on macOS, with a library that was built for tests. I would describe this, and not put the static libraries into the package, as they are large. Without AOT, `IncludeNativeLibrariesForSelfExtract` packs the shared library into the one file, and .NET unpacks it at the start. That worked on Linux.

## The thread

**`Run` blocks until the last window has closed,** as in Python and Go. It works, because .NET lets a program say where an `await` goes on: a `SynchronizationContext`. That of the binding hands the rest to `nva_app_post`. `Run` sets it and puts the one before back at the end.

| In a handler | What follows |
|---|---|
| `await Task.Delay(5)` | runs on the thread of the application |
| `await` of a library that uses `ConfigureAwait(false)` inside | the same |
| `await Task.Delay(5).ConfigureAwait(false)` | runs on another thread. Setting a state there is an error with its line that names `Ui.Post`, and changes nothing. It goes to the error handler in the next turn, as in Python; the other languages print it |
| an exception after an `await` | goes to the error handler, with the line where the handler was given |
| a task that was cancelled | the same. `HttpClient` cancels when its time is over, so silence would hide a download that has failed |
| an `async void` method | its exception reaches the error handler too, but without a line, as .NET does not say whose it is |
| `task.Wait()` or `.Result` for a task that needs the thread | waits for ever, as in WPF. The documentation has to say it |

**After the end,** the application cannot take what follows an `await`. WPF drops it, and then no `finally` runs. I recommend to run it on a thread of the pool, one after the other, so that a handler can close its file. Calls to Nativane do nothing there and say nothing, as in TypeScript, and an exception is printed. What was given to `Ui.Post` is dropped, as in every language. This is for a program that goes on after `Run`: a process that ends does not wait.

**An `await` in `Main` before `Run`** moves the program to another thread, as `Main` has no context. On Linux and Windows `Run` works there too. On macOS it is an error, "AppKit works on the main thread of the process only", and the binding cannot repair that. So the documentation has to say: load in a handler, or wait in `Main` with `GetAwaiter().GetResult()`.

**The function that builds the interface cannot be `async`,** nor can one given to `Map` or `Combine`. The compiler refuses both with a sentence that says what to do instead.

## Who owns what

- **Callbacks.** The library gets the address of a static method, which the collector never moves, and a `GCHandle` as `user_data`, which keeps the function of the application. The release function of the C ABI frees it. So there is no list of delegates that somebody has to keep alive.
- **No exception gets into C.** That would end the process. Each callback catches all, reports, and calls `nva_callback_fail`.
- **Signals.** A `Signal<T>` has a finalizer, which runs on a thread of the collector. So it puts the number on a list and posts one task that releases all on it.
- **What computes a signal is held weakly by the library.** In C#, as in JavaScript, functions that are made in one place share their variables. So the function given to `Map` may hold the very signal that `Map` returns. With a normal handle not one of 20,000 such signals was released, and with a weak one all were. What reads the value keeps it, and a bound property stayed alive through collections.
- **Nothing is `IDisposable`.** An application would have to write `using` for what the finalizer does, and analyzers would complain about each signal without it. The end of the application releases everything.

## The shape in C#

The form, as it ran in the trial:

```csharp
new App("dev.nativane.Form").Run(ui =>
{
    var name = ui.State("");
    var accepted = ui.State(false);
    var result = ui.State("");

    ui.Window().Id("main").Title("Sign up").Width(320).Child(
        ui.Column().Padding(16).Gap(12).Align(Align.Stretch).Children(
            NameField(ui, name).OnSubmit(Submit),
            ui.Checkbox().Id("terms").Text("I accept the terms").Checked(accepted).OnChange(accepted.Set),
            ui.Button().Id("submit").Text("Sign up").AlignSelf(AlignSelf.End)
                .Enabled(name.Combine(accepted, IsComplete))
                .OnClick(Submit),
            ui.Label().Id("result").Text(result)));

    void Submit()
    {
        if (IsComplete(name.Value, accepted.Value)) result.Value = $"Welcome, {name.Value.Trim()}!";
    }
});

static bool IsComplete(string name, bool accepted) => name.Trim() != "" && accepted;

static TextInput NameField(Ui ui, State<string> name) =>
    ui.TextInput().Id("name").AccessibleLabel("Name").Placeholder("Your name")
        .Value(name).OnChange(name.Set).Focus();
```

- **Events are methods, `OnClick(...)`,** and not events of C# with `+=`. They belong into the chain that writes the tree, they take an `async` function whose errors we see, and a second call replaces the first as in every language.
- **Names.** All are in PascalCase, and no keyword of C# is, so none needs a `_`. No kind, property or enum of the spec collides today. The generator has to refuse a name such as `Equals`, and a property with the name of its kind, which C# does not allow.
- **Beside WPF or Windows Forms** both have a `Button` and a `Window`. That seldom matters, as an application writes `ui.Button()` and names few types. Where it does, `Nativane.Button` says which.
- **Values.** A number is a `double`, and `320` needs no cast. A length is a number or `Length.Auto`. Four insets are `new Insets(Top: 4, Left: 2)`. Texts are `.Options("A4", "Letter")` or any list. A whole number in a state does not fit a Slider: it needs `ui.State(0.0)`, and the compiler says so.
- **`null`** is no value of any property. The compiler warns or refuses, and what gets through is an error with its line.
- **A text with half of a surrogate pair** is an error, as .NET would change it without a word.
- **Changes.** Two values are the same if `Equals` says so, except for one object that is set again: it may have been changed in place, so it counts as a change, as in Python. So a `record` works as one expects.
- **Ctrl-C** is to call `quit`, with the exit code 130, as in TypeScript, unless the program listens for it.
- **The widgets of a platform** are in `Nativane.Gtk`, `Nativane.Win32` and `Nativane.AppKit` of the same package. They take an address as `nint`, which every library for GTK, Windows or macOS can give. So the package depends on none.

**F#** uses the same package: `count.Value <- count.Value + 1`. It gave three rules to the generator, which cost C# nothing: an overload with a plain `double` for lengths and insets, `params` with an array and not with a span, and no error without a line where F# passes none. I recommend to keep one program in F# in the tests, and to promise no more.

## Errors, and what the compiler refuses

**The line comes from the compiler.** Each method has two parameters that it fills in, `CallerFilePath` and `CallerLineNumber`. It costs nothing when the program runs, and works with AOT, where a stack has no lines:

```
Column.Gap: property "gap" takes numbers >= 0, not -1 (Program.cs:54)
Button.OnClick: Exception: no luck (Program.cs:66)
```

- **The price** is two more parameters in what an editor shows, and the path of the source file in the program of the application. We show only the name of the file. Who does not want the path in there sets `PathMap`, which worked.
- **`OnChange(name.Set)` still compiles.** A method with such parameters is no `Action<string>`, so `Set` exists twice, and `OverloadResolutionPriority` has the compiler prefer the one with the line.
- **Where C# has no room for them,** in `Children(a, b)` and `Options("a", "b")`, in the setter of `Value`, and in F# now and then, the line comes from the stack. With AOT that error has no line.

**`Run` throws an `InterfaceException`** with all wrong calls. An exception of the function that builds the interface comes out as it is, with its stack. Later errors go to `OnError`, or are printed.

**The compiler refused 19 of 19 mistakes** in the trial, each at its line: a number or a state of numbers as a text, a property and an event that the kind does not have, a Window or a Label where it cannot be, a payload of another type, a value of another enum and a number in its place, another type for a state, a signal as a condition, `null` as a text, `name.Set` for a truth value, a whole number for a Slider, and five functions that must not be `async`. The test of the binding compiles such a file and compares the list, as the other bindings do.

**I recommend no analyzer of our own.** It would be a second project, for mistakes that are errors with a line when the program runs. One thing remains: a lambda that does nothing but throw counts as `async` for the compiler, so `Run(ui => throw ...)` is refused with the wrong reason.

## On Windows

- **The apartment.** A program with `Main` has to say `[STAThread]` for Windows Forms and WPF. Nativane worked in both apartments. By its source, its dialogs for files have a thread of their own, so they should not depend on it either; the suite has to show that.
- **The manifest.** None is needed. The library asks for the controls of today and the awareness of the scale itself.
- **Within WPF and Windows Forms** there is `App.Start`, with the window from `nva_win32_window_widget`. In WPF a class of 11 lines, an `HwndHost`, shows it. There `await` uses the context of the program around, so `Start` sets none if there is one. A program around GTK4 or AppKit may have none. There the binding has to set its own around each callback, or what follows an `await` would be on another thread. That was not tried.
- **The scale.** The page takes that of its thread. In a program with only Windows Forms, one scale for each monitor worked: the form and the page both had it, and `SetParent` and `await` worked. In a program that also contains WPF, both stayed "system aware", probably because of WPF. WPF with one scale for each monitor was not tried.
- **A console window** opens beside the application unless the project has `<OutputType>WinExe</OutputType>`.

## Extensions

An extension has an assembly and a package of its own. The generator writes it from `extension.toml`, as for the other languages:

```csharp
new Stepper(ui).Id("stepper").Grow(1).Amount(amount).OnChange(amount.Set)
```

`Stepper` is made with `new`, as another package can add no method to `Ui`. It inherits what each host has from `Extension<Stepper>`, whose methods return a `Stepper`, so the chain goes on. A method that C calls cannot be in a generic type, so these are in a class beside it. The trial made the one of `bindings/extension-test` with its library in C: a value, an event, an error with its line, and the end of the instance. To follow a signal, what the user does against older values, internal events and the release of handlers (section 11) were not tried. The description needs a key for the namespace, such as `csharp = "AcmeGauge"`, as it has `go`. No kind may have the name of a word of it: with `Acme.Gauge`, code in the namespace `Acme.Dashboard` could not write `new Gauge(ui)`. The pen of the canvas is written by hand, as in Python and Go.

## Packages

**`Nativane` has the assembly and, in `runtimes/<platform>/native`, the library** for Linux on x64 and ARM64, macOS on both processors, and Windows on x64. The wheels of 0.2.0 with the same libraries have 8.9 MB together. .NET takes the right one, and a program published for one platform has only that.

- **Linux** needs GTK 4.14 and glibc 2.39, as with the wheels. NuGet cannot express that, so the binding has to say it when the library does not load.
- **Publishing** needs no stored key: nuget.org has [trusted publishing](https://learn.microsoft.com/en-us/nuget/nuget-org/trusted-publishing) for a workflow of GitHub and its environment, here `release.yml` and `release`, as PyPI has.
- **While it is experimental** the package has a version such as `0.3.0-alpha`, which nobody gets who has not asked for it.

## What it costs

- **Code.** Python has 6,000 lines by hand, and 4,100 of tests. C# should need about as much, and one generator of 800 lines with one more for extensions.
- **Dependencies.** None for the application. The tests use a program of their own, as those of TypeScript use what Node has, so no framework for tests is needed.
- **Checks, while it is experimental.** `scripts/binding-tests.sh csharp headless|gtk|win32|appkit`, as for the others, and a `part` of its own in `check.yml`. No required check has it, as with Blood. The generated files are checked like all others from the first day, so a change of the spec may need a change of the generator.
- **Checks, after that.** The part `core` needs the SDK on the host, which makes the container of GTK 0.5 GB larger, and some minutes. All trials together took 9 seconds without a screen, and the whole job on Windows 3 minutes, most of it for the library.
- **Releases.** One more package from the libraries that are built already, tried on machines that did not build it.

**It is no longer experimental when**

1. the suite for bindings and the three examples pass on Linux, Windows, macOS 15 and 26, each with a screen;
2. its own tests pass there too: what must not compile, who owns what, the thread, and the end;
3. one program of them runs compiled with AOT on each platform;
4. `Start` is tested in Windows Forms and WPF, in both also with one scale for each monitor;
5. the generator makes the bindings of the sample, the test and the canvas;
6. the package was tried on machines that did not build it;
7. the skill and the website have C# on every page that has the other languages;
8. one version was out as `alpha`, and an application was written with it from the documentation alone.

Then it goes into the required checks.

## The parts of the work

Each part is for one worker and is read by somebody who has not written it. "Green" means `scripts/check.sh core` too, as it compares the generated files.

| | Part | What has to be green |
|---|---|---|
| 1 | The generator `nativane_bindgen::csharp`: the functions of the library and the typed handles. The names that it refuses | `cargo test -p nativane-bindgen`; the generated files compile without a warning |
| 2 | By hand: `App`, `Ui`, callbacks, errors with lines, states and signals with their release. `scripts/binding-tests.sh csharp headless` | their tests and the file of what must not compile; the counter and the form |
| 3 | The thread: the context, `async` handlers, `Post`, the end, Ctrl-C | tests for each line of the table above, also with AOT |
| 4 | Records: Table, List, sorting, selection | their tests; the example `tasks` |
| 5 | Widgets of the platform, `Parts`, `Follow`, and `Start` with its context, first with GTK4 | their tests; the example `embedded` with GTK4 |
| 6 | The program for the suite for bindings, with the generator of `every`; the programs of the guides | the suite, the examples and the guides without a screen and with GTK4 |
| 7 | Windows and macOS: the `part` in `check.yml`, `Start` in Windows Forms, WPF and AppKit | the suite, the tests and the examples there, `embedded` too, and one program with AOT |
| 8 | Extensions: the generator, the key in the description, the pen of the canvas | the tests of `extension-test` and `extension-shapes`; the programs of the sample, and `chart` and `stars`; `scripts/extension-setup.sh` with C# |
| 9 | The packages of Nativane and of an extension, with the versions of Nativane that it takes, tried on other machines; the step in `release.yml` without publishing | `library.sh test` and `extension.sh test` of `scripts/release` on each platform |
| 10 | Section 10 of the architecture, an ADR, the README, the guides, the skill and the website; the program in F# | `scripts/check.sh core` and `site`; the steps of the skill with C# |

Parts 1 to 3 come one after the other. After them 4 and 5 can go beside each other, then 6. After that 7 and 8 can, and then 9. Section 10 grows with each part that decides something, and 10 completes it.
