# The C# binding calls the C ABI itself, and `await` goes on in a turn

The contract is section 10 of the architecture document. The trials before this, with what the owner decided, are in the [proposal](../proposals/csharp-binding.md); the code is in `bindings/csharp`.

## Decisions

**.NET 10 is the oldest version, and the binding is an assembly without a bridge in C.** `LibraryImport` and static methods with `UnmanagedCallersOnly` say at compile time all that crosses to C. So a program can be trimmed and compiled ahead of time without a warning, and the tests of the binding run in that form too.

**`run` blocks, and an `await` goes on in a turn.** Node goes on with a promise only between its own callbacks, so there `run` cannot block (ADR 0039). .NET lets the thread say where an `await` goes on: with a `SynchronizationContext`. That of the binding posts to the application, and `Run` sets it for its time. So `Run` blocks as in Python and Go, and handlers may be `async` all the same.

**With `Start` the program's own context is used if it has one.** Windows Forms and WPF have one. Beside GTK4 or AppKit there may be none, and then that of the binding is set for the time of each callback and taken away again, as the loop and its thread belong to the program.

**What follows an `await` runs after the end too.** A handler waits while the user closes the window. To drop the rest, as WPF does, would leave out its `finally`. So it runs on a thread of the pool, one piece after the other, and calls of the binding do nothing there. What was given to `Post` is dropped, as in every language. A process that ends does not wait for any of it.

**A state is read and written as `Value`.** Somebody who writes C# expects `count.Value++`, and not `get`, `set` and `update`. `Set` stays, for `OnChange(name.Set)`.

**Events are methods, `OnClick(...)`, and not events of C#.** They belong into the chain that writes the tree, they take an `async` function whose exceptions we see, and a second call replaces the first as in every language.

**The line of a call comes from the compiler,** through `CallerFilePath` and `CallerLineNumber`. It costs nothing when the program runs, and holds ahead of time, where a stack has no lines. Where C# has no room for these parameters, as after `params`, the line comes from the stack.

**A function that computes cannot be `async`, by the compiler.** An overload for functions that return a task is marked `Obsolete` as an error, with a sentence that says what to do. TypeScript can say it only when the program runs.

**What computes a signal is held weakly by the library.** Functions that are made in one place share their variables in C#, as in JavaScript, so the function given to `Map` may hold the signal that `Map` returns. With a normal handle not one of 20,000 such signals was released.

**Nothing is `IDisposable`.** What holds something of the library has a finalizer, which puts its number on a list; one posted task releases all on it, on the thread of the application. With `using` each application would have to do by hand what the finalizer does.

**Widgets of a platform are addresses, `nint`,** in namespaces of their own. Each library for GTK, Windows or macOS can give one, so the package depends on none.

**F# uses the same package.** That gave the generator three rules: an overload with a plain `double` for lengths and insets, `params` with an array and not with a span, and no error without a line where F# passes none. One program in F# is in the tests, and more is not promised.

**An extension gives its namespace, with the key `csharp`, and its package for C# has the name of that namespace.** .NET developers expect package, assembly and root namespace to have one name. The name that the package has in other languages says too little for it: that of the canvas is `nativane-canvas`, and a namespace `Nativane.Canvas` would hide the class `Canvas`. So the packages are `Nativane.Drawing` and `Nativane.Browsing`. C# looks for a name in the namespaces around the code before it looks at `using`, so with `Acme.Gauge`, code in `Acme.Dashboard` could not write `new Gauge(ui)`. So `nativane-bindgen` refuses a namespace that has the name of a kind or an enum in it. Without the key nothing is made for C#, and descriptions from before it stay valid.

**The class of a kind inherits from `Extension<TSelf>` and gives itself.** Its methods then return the class of the kind, and a chain goes on with the methods of the extension. What C calls cannot be in a generic type, so it is in classes beside it.

**An extension says for which frame it was compiled.** Its package has the assembly of its author and meets the Nativane of the application, where a method that is missing ends in a `MissingMethodException` that helps nobody. `ExtensionLibrary.Frame` is a constant, so the compiler writes its value into the package. The constructor of `Extension<TSelf>` compares it before it calls anything of the package, and says which of the two is too old. That constructor must never change.

**The library is beside the program,** as .NET does it for all packages, and there is no variable for another place as in Python. What is built from the source is copied there.

**Experimental at first.** No part of `scripts/check.sh` runs it, and in `check.yml` it has a part of its own, which neither `all` nor a label starts. Its generated files are checked like all others, and the names in the spec have to suit it. The proposal says when it becomes a binding like the others.

## Consequences

- `task.Wait()` in a handler, for a task that needs the thread, waits for ever, as in WPF.
- On macOS an `await` in `Main` before `Run` puts the program on another thread, where AppKit cannot run. That is an error, and the binding cannot repair it.
- .NET does not tell who else listens for Ctrl-C. A program that sets `Cancel` in `Console.CancelKeyPress` decides alone; one that listens with `PosixSignalRegistration` is called, but the application ends too.
- An exception of an `async void` function reaches the handler for errors without a line, as .NET does not say whose it is.
- A public method that gets one more parameter breaks an assembly that was compiled against the one before, as the two parameters for the line are always the last.
