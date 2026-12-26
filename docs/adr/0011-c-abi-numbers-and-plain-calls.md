# The C ABI has numbers as handles, and an application that is made, built and run

The contract is section 8 of the architecture document; ADR 0006 has decided on typed functions and generational handles. Most callers are generated bindings: C++, Python with ctypes or cffi, Go with cgo, later C# and Node. Programs in C come second. So a choice is good if every foreign function interface can make the call, if it is cheap, and if it leaves no doubt about who owns what.

## Decisions

**One type for all nodes, a number that names its application.** In C, a type for each kind could only be checked if it were a pointer to a struct, as in [webgpu.h](https://github.com/webgpu-native/webgpu-headers/blob/main/webgpu.h). Then a container could not take any child without a cast, the binding would gain nothing, as it has typed handles of its own, and a pointer has no room for 64 bits everywhere. The kind is checked at run time instead, and a wrong name does not compile. The number also contains the application. So a call needs no further argument, and a handle of another application, which could otherwise be a valid one here, is always noticed. The price is that slots and generations have 22 bits each instead of 32: four million nodes at a time, and a slot that is given up after four million uses.

**An application is a number too**, not a pointer. A pointer from another thread, or one to an application that has ended, could not even be looked at without undefined behaviour.

**Made, built and run in separate calls**, not `run` with a callback that builds, as in the Rust binding. libuv does it like this ([`uv_loop_init`, `uv_run`, `uv_loop_close`](https://docs.libuv.org/en/v1.x/loop.html)). The interface is built by ordinary code of the host language: an exception in it is just that, and does not have to find its way through a C frame. Python and Go keep their main thread, as they call `nva_app_run` on it. Where the browser owns the loop, `nva_app_run` can return at once without another shape. A binding still offers one `run` with a function (section 10), which is now three calls. `nva_app_run` ends the application itself, so that no language has to remember a further call after it.

**Status, last error, and a handler.** Every call returns a status, or a handle, for which 0 is an error. Negative numbers are errors, [as in libuv](https://docs.libuv.org/en/v1.x/errors.html), so that a function such as `nva_app_has` can return its answer in the same number. The message is kept for each thread, [as in libgit2](https://github.com/libgit2/libgit2/blob/main/include/git2/errors.h), and not for each application, [as in SQLite](https://www.sqlite.org/c3ref/errcode.html), since a call may fail because there is no application. An output parameter for the error, as GLib has with `GError`, would cost every call an argument and the program an object to free. The error handler exists because the error of a turn belongs to no call, and because hardly any program in C checks every call. It gets all errors, so that there is one place for them. A Go program has to stay on one thread between the call and the message, which its binding ensures by asking for both in one C function.

**An error while the interface is built prevents the start**, as section 10 says for all bindings. So a program in C can leave out the checks, except for the one of `nva_app_run`.

**Callbacks return nothing.** Section 10 says so for handlers. A callback that can fail will say it with a call, as in [`sqlite3_result_error`](https://www.sqlite.org/c3ref/result_blob.html), and so will one that returns a string, because the library can then copy it while it is certainly there. So neither needs another type of function later.

**The release function runs once, also for a refused call**, as in [`sqlite3_create_function_v2`](https://www.sqlite.org/c3ref/create_function.html). If the caller had to release after an error, every binding would have to tell the errors before the transfer from those after it. It runs on the thread of the application, except for a refused call. An FFI has to be able to run it on any thread only for `nva_app_post`.

**`nva_app_post` promises the task or its release.** [`uv_async_send`](https://docs.libuv.org/en/v1.x/async.html) may merge several calls into one; here each task has its own data, so each runs. A task that comes too late cannot be run, but its release tells of it, and nothing leaks.

**Only plain types.** `WGPUStringView` in webgpu.h is a struct that is passed by value, which some interfaces cannot do or do slowly, so a string is two arguments. Its `WGPUBool` is an integer too, and its `WGPU_STRLEN` is our `NVA_STRLEN`. `NVA_AUTO` is -1, [as GTK has it](https://docs.gtk.org/gtk4/method.Widget.set_size_request.html) for sizes, because it is not a valid length otherwise and any other negative number stays an error. NaN or infinity would be the result of a mistake too often.

**Our own generator for the header**, not cbindgen. [cbindgen](https://github.com/mozilla/cbindgen) derives a header from Rust code, but here both come from the spec, and the Rust code is generated already. It would add a tool, and a header in the order and with the comments of the Rust code. Ours is about 200 lines, reads like one written by hand, and works on a list that the generators of the bindings need anyway. As a declaration and its definition come from the same entry, they cannot differ.

**The version is an argument of the first call.** zlib [passes its version](https://github.com/madler/zlib/blob/develop/zlib.h) to `deflateInit` with a macro, but a macro does not exist outside C, so here everyone writes it. The library refuses a program that is newer than itself, instead of failing later at a function it does not have. Until then the loader has not looked for such a function, unless the program was linked with `-z now`; then the loader itself names it at the start.

**The numbers of enums and capabilities are in the spec**, not counted, so that a new value in the middle of the list does not move the others. No two enums share one, so that `NVA_JUSTIFY_END` as an alignment is an error in C too, which has no other way to notice.

## Consequences

- A binding never handles memory of the library, and there is no function to free anything.
- A call checks the thread, the application, the generation and the kind each time. ADR 0006 wants that.
- That costs little. Measured on an ARM server with a release build, in nanoseconds for a call from C: 3 for one that does nothing, 105 to set a number, 150 to set a string of 18 bytes. Stripped, the shared library has 1.0 MB with GTK and 0.9 MB headless. Built for size (`opt-level = "z"`, `lto = "fat"`, one codegen unit) it has 0.7 and 0.6 MB, and the calls take 200 and 250.
- An exception that leaves a callback ends the process. The [Rust reference](https://doc.rust-lang.org/reference/panic.html#unwinding-across-ffi-boundaries) leaves open what catching one does, and the frames of GTK in between are not made to be unwound. For the same reason a panic of the library in a turn ends it with GTK.
- An application whose thread ends is not released. The callbacks of Python would otherwise run after the interpreter has ended.
- What keeps old programs running is not checked by a tool yet. With version 1.0 a check has to compare the header with the last one released.
