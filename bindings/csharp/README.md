# Nativane for C#

[Nativane](https://nativane.dev/) builds native user interfaces from code: one API drives the controls of the platform itself, which is GTK 4 on Linux, Win32 on Windows and AppKit on macOS.

**This is an alpha, and the binding for C# is experimental.** The API still changes, and a new version may break an application: name the exact version that you use.

```csharp
using Nativane;

new App("dev.nativane.Counter").Run(ui =>
{
    var count = ui.State(0);

    ui.Window().Id("main").Title("Counter").Width(280).Child(
        ui.Column().Padding(16).Gap(12).Align(Align.Stretch).Children(
            ui.Label().Id("count").Text(count.Map(n => $"Count: {n}")),
            ui.Row().Gap(8).Justify(Justify.End).Children(
                ui.Button().Id("reset").Text("Reset").OnClick(() => count.Value = 0),
                ui.Button().Id("increment").Text("Increment").OnClick(() => count.Value++))));
});
```

`App` starts an application, `ui` makes its nodes and states, and the methods of a node build and change it. A handler may be `async`: what follows an `await` is back on the thread of the application.

Install it with `dotnet add package Nativane --prerelease`. Before the first release with C#, NuGet has only an empty package, which keeps the name: [build it from the repository](https://nativane.dev/docs/start/csharp/) until then. The [reference](https://nativane.dev/docs/reference/csharp/) has all kinds, methods and rules, and the [guides](https://nativane.dev/docs/guides/) a whole program for each task.

## What it needs

- .NET 10 or later. No other package.
- On Linux, on x64 or ARM64, GTK 4.14 or later and glibc 2.39 or later from the system, as in Ubuntu 24.04, Debian 13 and Fedora 40. Systems with musl, such as Alpine, do not work.
- On macOS, 14 or later with either processor, nothing else. `App.Run` works on the first thread of the process only, so there must be no `await` in `Main` before it.
- On Windows, on x64, the runtime of Visual C++ (`vcruntime140.dll`), which most computers have and the "Visual C++ Redistributable" brings. Windows on ARM64 runs a program that is built with `-r win-x64`. With `<OutputType>WinExe</OutputType>` no console opens beside the application.

The package contains the library for all of these, and a program that is published for one platform gets only that one. `PublishTrimmed` and `PublishAot` work. For a single file without AOT, set `IncludeNativeLibrariesForSelfExtract` too.

Licence: Apache-2.0. Source, documents and issues: [github.com/ventrion/nativane](https://github.com/ventrion/nativane).
