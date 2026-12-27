# The C ABI computes nothing for signals, and a callback says itself that it has failed

This continues ADR 0011 for signals, bound properties, callbacks that fail, the end of an application and inspection. The contract is section 8 of the architecture document. ADR 0005 has decided that the values stay in the host language.

## Decisions

**The functions are those of the core, with handles.** What the binding for Rust adds to them, a value with its type and the comparison with the old one, every language does better itself. A program in C writes about as much for a state as the code in `signal.rs`: compare, `nva_source_changed`, store.

**`recompute` returns whether the value has changed**, the one callback with a result. ADR 0011 lets callbacks return nothing, since a failure or a string needs a call anyway. A truth value needs neither, every foreign function interface can return a number, and a call that is forgotten would stop the updates without a trace.

**The place for a value is a number, not a pointer.** The callback of a bound property gets `nva_value out` and hands it to `nva_value_set_string` and the like. The approved draft had a pointer there. But a program that keeps it, or uses it on another thread, would write into freed memory, and ADR 0011 has made applications and nodes numbers for that reason. A number costs a look at the top of a small stack. It also names the application, so that the error of a wrong value reaches the handler of the right one.

**The last value counts, a wrong one is refused at once, and none leaves the property as it is.** Setting twice is what setting a property twice does. The check is in the call that passes the value and not after the callback, so that the caller gets the status, and its stack trace shows the line. A function for another type is `NVA_ERROR_KIND`, as is the function of another kind of node: neither depends on the value. Nothing converts, so a number is no length: `NVA_AUTO` would be a valid number otherwise. Returning without a value is not an error, because the core allows it (section 4) and a program may have none yet.

**`nva_callback_fail` marks the callback that is running**, as [`sqlite3_result_error`](https://www.sqlite.org/c3ref/result_blob.html) does, but without an argument for the callback, which most of them do not have. It takes any text. The error handler runs only when the callback has returned: until then the binding is in the middle of handling an exception, and the handler might call into it again. The first message counts, because a second one is mostly a consequence.

The error names the function that the callback was given to, such as `nva_button_on_click`. A binding knows more, and puts the type of the exception and its trace into the message.

**A failed `recompute` counts as "unchanged".** Rust leaves a signal stale after a panic, and computes it again when it is next needed. A callback that fails for one value of its inputs would fail again at every read, and report it each time. So it waits for the next change. Only the first computation has nothing to fall back on, and the signal is not made. A property has always had a value, so binding it succeeds, as in Rust with a first value that is not allowed. The failure prevents the start all the same.

**A signal lives as long as something depends on it, and the callbacks hold values, not handles.** The core keeps the inputs of a derived signal, so releasing their handles is safe at any time. The values are out of its reach, so the program must keep them until the release function of the last callback that reads them. This also shows how a binding avoids cycles, in every language in the same way as `signal.rs` does:

- One object holds the value, and nothing else.
- The signal that the application gets holds this object and the number. Its finalizer or destructor calls `nva_signal_release`.
- A callback holds the objects with the values that it reads and with the one that it writes. It never holds the signal that it computes.

If it held that signal, the library would hold the callback, the callback the signal, and the signal would never release the callback. No garbage collector can see this cycle, because it goes through the library. A handler that holds a signal is no cycle: the signal does not hold the handler. The numbers hold nothing, so a node or signal in a handler does not keep the application alive.

A finalizer of Go, C# or Java runs on a thread of its own, and Python may drop the last reference on any thread. `nva_signal_release` is refused there like every other call, so the binding posts a task that calls it. A function for all threads would hide the only error that tells of a signal used on the wrong one.

**`nva_app_quit` works on every thread.** Ctrl-C arrives on a thread of its own, and with `nva_app_post` every binding would need a callback only for this. It takes no argument besides the application and returns nothing that depends on it.

**It does not wait for the tasks that were posted before.** At first it was a task like them. But threads can post faster than an application works that off: after a second of four threads posting functions that take 20 µs, `quit` took 56 s in C++ and 32 s in Go, for the user a program that hangs. Now it takes effect when the callback that is running has returned, on every thread alike, and the tasks that wait are released. Who needs them done posts a task that quits, and so has both behaviours. Input is different: what waits when `quit` takes effect is handled before it, with its handlers. A window shows a text as soon as it is typed, so the handler of `closed` that saves it has to find it, and the user limits how much input there is, so it cannot hold `quit` up.

**`quit` is final.** The handlers of `closed` run, because applications save there. But a window that one of them opens does not keep the application, unlike after closing each window: it is common that the last document that closes opens the start page, and Ctrl-C must end the program then too. To refuse the window would tell of an error where there is none, and to close it like the others might go on for ever, as its handler may open the next one. All windows close in one piece of work, since a turn has only a hundred rounds.

**Two functions for widgets, in a header of their own, with the rules of GTK for ownership.** They have the prefix `nva_gtk_`, since the function for a widget of another platform takes another type. A callback is released when its call is refused; a widget is not. Functions of GTK leave a floating reference alone if they refuse the widget, and a program can try again with it.

**Inspection is always in the shared library.** It is how an agent sees and tests an application, so it must not need another build of a library that programs get as a file. Nothing of it runs unless the environment asks for it, and who can set the environment of a process can do everything with it anyway. The price is size:

| `libnativane_ffi.so`, stripped, on ARM | GTK | headless |
|---|---|---|
| release, without inspection | 1.18 MB | 0.99 MB |
| release | 1.58 MB | 1.38 MB |
| `opt-level = "z"`, fat LTO, one codegen unit, without inspection | 0.79 MB | 0.66 MB |
| the same with inspection | 0.99 MB | 0.86 MB |

So it adds 0.4 MB, or 0.2 MB to a library that is made small, which is little next to a GTK or a Python that a program brings along. Who builds the library and needs it smaller leaves out the cargo feature `inspect`. It is no difference in the ABI, as no function belongs to it.

## Consequences

- With every property there is one more function, so the header has grown from 800 to about 1600 lines, and the library by 0.2 MB. ADR 0006 wants that.
- The type of a callback says nothing about which calls it may make. Section 8 has a table for it, and the library refuses what is not allowed.
- An application that is inspected occupies the socket of its process. A second one that runs at the same time, on another thread or inside a function that the loop of the first one calls, does not start then.
- Handles have used up the types that two bits can tell apart. Another one needs another layout, which is no change of the ABI, because no handle outlives the process.
