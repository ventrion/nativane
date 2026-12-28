# The Go binding has a second method for signals, and keeps the goroutine of main on its thread

The contract is section 10 of the architecture document; the documentation for an application is in `bindings/go/nativane.go`. ADR 0011 and 0012 say what the C ABI does. Number 0014 is that of the Python binding.

## Decisions

**`Text("a")` and `BindText(signal)`.** Go has no overloading. A parameter of an interface type would need `Text(nativane.String("a"))` for every plain text, and `any` would let `Text(1)` compile. Go 1.27 has [methods with type parameters](https://go.dev/doc/go1.27), with which `Text[V string | Signal[string]](V)` and `count.Map(f)` work; tried with 1.27.4. It is the newest version, and Debian 13 has 1.24, so the binding asks for 1.24. With a later minimum both can be added without breaking a program.

**`NewState(ui, 0)`, `Map` and `Combine` are functions**, as they have type parameters. `Signal[T]` is an interface that only the binding implements. So a `*State[T]` is one, and the compiler finds the types: `Map(count, func(n int) string { ... })`.

**The value types are those of Go, and nothing converts.** A number is a `float64`, so constants need no conversion and an `int` in a variable needs one, as everywhere in Go. A width is a `Length`, a `float64` of its own like `time.Duration`, because `Auto` must not be a gap. `Padding(16)` takes one number and `PaddingInsets(Insets{Top: 8})` four, with names, as nobody knows the order. An enum is an `int32` with constants. `Align(7)` compiles, as with every enum in Go, and is an error of the library.

**`Children(a, b)` is the way to write a tree.** Go wants the dot of a chain at the end of a line, and gofmt indents a chain once, however deep it is. Nested `Child` calls therefore hide the tree. Arguments are indented by their depth and end with a comma, like a composite literal.

**The function that builds the interface returns an `error`, and a panic in it goes on through `Run`.** Errors are values in Go, and an application reads its settings there. No frame of C is in between, so the panic can go on, with its stack, to whoever wants it. `Run` releases the application, and prints the wrong calls so far, which may be the reason. To return the panic as an error would hide a bug as if it were a missing file.

**A panic in a handler is recovered**, as [net/http](https://pkg.go.dev/net/http#Handler) does it, and becomes an `*Error` with the place where the handler was given, the place of the panic, its stack, and its value if that is an error. [gotk4](https://github.com/diamondburned/gotk4/blob/4/pkg/core/closure/funcstack.go) adds the place of the closure and panics again, which ends the program.

**`runtime.Goexit` in a handler ends the application.** Nothing can stop it, and the frames of C below are never returned to. Without its goroutine main the program would hang for ever, so it is ended with status 2 and a message. Any other goroutine may end, with its thread: that is what `t.FailNow` in a handler does, and the test fails as it should.

**The package locks the goroutine of main to the first thread when it is initialized**, as [Fyne](https://github.com/fyne-io/fyne/blob/master/internal/driver/glfw/loop.go) does, since macOS wants the interface there. [Gio](https://github.com/gioui/gio/blob/main/app/doc.go) leaves it to `app.Main`, which works only because its windows live in goroutines of their own. The price is that a switch between that goroutine and another one takes longer. `Run` also locks the goroutine that calls it, whichever that is. It does not refuse another one than main, as `go test` runs each test in one, and the backend knows better what the platform allows.

**The library notices calls from other goroutines.** Go gives a locked thread to no other goroutine, so such a call always comes from another thread, and the check of section 8 finds it. Fyne has to read the number of the goroutine out of a stack trace. The binding replaces the message by one that names `UI.Post`, and prints it, because `OnError` is a function of the application and must not run there. `Get` returns the zero value; a panic there would end the program. The value is not touched, so the race detector sees nothing.

**One C function makes the call and fetches the message**, in `bridge.c`, one for each type of argument and not for each property. A goroutine that is not locked may be on another thread for its next call. The function of the library is an argument, so what is generated is Go only.

**The error handler of the library is written in C and does not enter Go** for an error that the call returns. It notes for the thread that the application was told, so the method knows whether it may report there. Nodes and signals have a pointer to their application. What belongs to none, such as a nil signal, is reported to the one that runs on the thread.

**An error has the line of the application's call**, found by walking up the stack past the functions of the binding. A method that is given as a handler, as in `OnClick(node.Detach)`, has no such call, so its error has the line of `OnClick`.

**Handles for callbacks are `cgo.Handle`**, passed as `uintptr_t`: no pointer of Go gets into C. The release function deletes the handle. Its table also orders the memory accesses of a posting goroutine before those of the function, which the race detector could not see through the library.

**A signal is released by `runtime.AddCleanup`**, which runs on a goroutine of its own and so posts a task. All signals that are waiting share one task, as each is a turn. A signal holds its place for the value, and callbacks hold only places (ADR 0012). A finalizer would not run for signals in a cycle; a cleanup does.

**`Run` returns a `*BuildError`** with the list and the error of the application. `errors.Join` gives the same text, but a program could not get at the list without knowing the type inside.

**Records are not a `Signal`,** as `Get` takes a key there, and so have a function of their own that derives one, `MapRecords`. It hands out the slice of the records itself, which a copy for each change would defeat; that the function neither changes nor keeps it is a rule that nothing checks. `Update` gets a pointer to a copy, so a change that is refused leaves nothing behind but in what the record itself points to. What the library has for a Table is a `cgo.Handle` like that of every callback; when it is released, the Table is taken off the list of the records, so nothing waits for the garbage collector to stop telling a Table that is gone. A key that is no UTF-8, as a file name may be, is refused where it comes in and not when it is shown.

**A value that cannot be compared counts as changed.** `NewState[T comparable]` would refuse slices, which are the data of most lists. The type tells whether `==` exists, and an interface that holds a slice is caught at the comparison.

**`nil` is an error**, as a handler, function, child or signal. The library takes nil as "remove the handler", but no other binding offers that, and it is usually a variable that was not set yet. The zero value of a handle is an error too, and never a panic.

**`gtk.Content(host, pointer)` is a function in a package of its own.** A package cannot add a method to the type of another one, and a method in the main package could not link without GTK. It returns the host, so it can stand in a tree. The pointer is an `unsafe.Pointer` or a `uintptr`, as `Native` of gotk4 returns that. The package declares the two functions of the library itself, since `gtk.h` would take longer to compile than all the rest.

**The library is found with `CGO_LDFLAGS`.** The package only says `-lnativane_ffi`. The header is a generated copy in the module, because a module cannot refer to files outside, and `nva_app_new` compares the version. pkg-config would be a further tool for what is one directory. A path into the checkout would be wrong in the module cache.

## On Windows

**cgo wants a GCC, and the library comes from the compiler of Visual Studio.** That fits, as the interface is plain C, and all compilers have the same calling convention for it on 64 bits. The linker of MinGW takes the DLL itself, without an import library. It would take `nativane_ffi.lib` before that, which is the static library with the name that Visual Studio wants, so the documentation has the DLL in a directory of its own. `-l:nativane_ffi.dll` would name the file, but Go does not allow that flag in a package.

**`win32.Content(host, window)`** is like `gtk.Content`. The parameter is any type that is a `uintptr`, as `syscall.Handle` and the `HWND` of `golang.org/x/sys/windows` are. The packages are built only where they are of use, `gtk` not on Windows, so that `./...` works on both.

## On macOS

**The first thread is that of main already,** because the package locks the goroutine of main to it when it is initialized. An application has to do nothing for it but call `Run` from `main`. Elsewhere the library refuses to start, before anything of AppKit is touched, and `Run` returns that error. To hand the call over to main instead would need main to wait for it, which only the application can do. The tests do that in `TestMain`, as `go test` runs each in a goroutine of its own.

**`appkit.Content(host, view)`** is like `gtk.Content`. The package is built on macOS only, and `gtk` no longer there.

**The linker warns** of an `-rpath` and a library that it is given more than once, as cgo passes `CGO_LDFLAGS` for each package. It ignores the second, so the warnings are harmless.

## Numbers

A release build without a screen, Go 1.27 on an ARM server, in nanoseconds:

| | |
|---|---|
| set a number, of which 105 are the library | 161 |
| set a text of 18 bytes | 208 |
| `State.Get`, which asks the library whether this is the right thread | 121 |
| `State.Set` | 231 |
| `State.Set` and `Get` of a signal computed from it | 776 |
| give a node a handler, which looks up the place of the call; 3 allocations | 1012 |
| a turn with nothing but a posted function | 1398 |
| the same with a click and its handler | 2456 |

The counter without debug information has 1.7 MB.

## Consequences

- A `State` that is a nil pointer, or a node that was never made, is noticed when it is used, not by the compiler.
- With Go 1.27 there will be a better way to write some of this. The names `Map` and `BindText` then stay for old programs.
- What the handler for errors does wrong while it is told of a panic or a turn is printed by the library, as in C++, with the name of the C function and without a line. The binding stays silent then: the line would need a second message, and the library has no way to hold back its own. What the binding itself finds, such as a nil handler, it prints with the line.
- A cgo program does not cross-compile without a C compiler for the target.
