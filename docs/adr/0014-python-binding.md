# The Python binding is pure Python on ctypes

The contract is section 10 of the architecture document; the documentation for an application is that of the package, `help(nativane)`. ADR 0011 and 0012 say what the C ABI does.

## Decisions

**ctypes**, not cffi or an extension module. The package then needs nothing at run time but the library, and one wheel serves every version of Python, with and without the global interpreter lock (GIL). [cffi](https://cffi.readthedocs.io/en/stable/overview.html) is a dependency, and without a compiler (its ABI mode) not much more than ctypes. An extension module has to be compiled for each version of Python, or for the [stable ABI](https://docs.python.org/3/c-api/stable.html) and once more without the GIL. What ctypes costs, with a release build on ARM and Python 3.14:

| | Rust | Python |
|---|---|---|
| to set a number | 0.09 µs | 1.3 µs, of which 0.7 are the call with ctypes |
| to set a text of 18 bytes | 0.14 µs | 1.5 µs |
| 1000 rows of a Label and a Button with a handler | 2 ms | 17 ms |
| a click whose handler changes a state that a text follows, with its turn | 12 µs | 19 µs |
| `import nativane` | | 25 ms |
| the counter with GTK, to its first picture, fastest of 10 | 113 ms | 123 ms |

An interface is built once and then changes a little, so this is enough. An extension module could save at most the first two lines, and can still replace `_library.py` later without a change for applications.

**Calls keep the GIL, except for the three that take time** (`nva_app_new`, `nva_app_run`, `nva_app_destroy`). ctypes normally gives it up for each call. A thread that computes takes it then, and gives it back after the [switch interval](https://docs.python.org/3/library/sys.html#sys.setswitchinterval) of 5 ms: 300 properties next to such a thread took 668 ms, and 0.2 ms with the GIL kept (`PyDLL`). The library holds no lock while it calls the program, so this cannot block for ever.

**Python 3.11 is the oldest.** 3.10 gets no more security fixes since October 2026. 3.11 also brought `ExceptionGroup`, `typing.Self` and typed variable arguments, all of which are used. The tests run with 3.11, 3.14 and 3.14 without the GIL, and in the container with 3.13. Another interpreter than the main one is refused: callbacks of ctypes run in the main one, and GTK belongs to one thread of the process.

**The wheel has the library next to the package**, built by hatchling with a hook of twenty lines. The variable `NATIVANE_LIBRARY` comes first, for development, and the loader of the system last. The library is loaded by the first call and not by the import, so that code which only mentions an interface can be tested without GTK. GTK itself is not in the wheel: a second copy in a process that uses PyGObject would not work. So its tag is `linux_<machine>`, which PyPI does not take, since [manylinux](https://peps.python.org/pep-0600/) allows only a few libraries of the system. Whoever publishes it has to decide about that.

**One C function for each type of callback**, and the user data is the number of an entry in a dictionary, which the release function removes. A callback of ctypes for each handler would be code made at run time, which could be freed while it runs, by a handler that replaces itself.

**Finalizers post.** `Signal.__del__` releases the signal, or posts a task that does it on another thread, where the garbage collector or the last user may be. PySide calls [`deleteLater`](https://github.com/pyside/pyside-setup/blob/dev/sources/pyside6/libpyside/pyside.cpp) for the same reason. The `__del__` of a variable of [tkinter](https://github.com/python/cpython/blob/3.14/Lib/tkinter/__init__.py) calls Tcl from any thread. At the end of the interpreter it does nothing, as in [wgpu-py](https://github.com/pygfx/wgpu-py/blob/main/wgpu/backends/wgpu_native/_api.py), whose finalizers look whether their module is still there. `weakref.finalize` would run at the exit, which nobody needs, and costs more.

**`run` raises.** An exception that nobody catches is what Python prints anyway, with the status 1, unlike in C++ (ADR 0013). Wrong calls are one `ExceptionGroup`, `InterfaceError`, which prints each with its place. An exception of the function that builds the interface comes out as it is, so that `except FileNotFoundError` works, and is in the group only next to wrong calls, which are bugs of the program. `except*` works in both cases.

**A wrong type is an error like any other**, collected with its place, though Python has `TypeError`: who does not use a type checker sees all of them at once.

**An exception in a handler** is the `__cause__` of an `Error` with the place where the handler was given to the binding, and its traceback begins in the application. The binding tells the error handler itself and does not use `nva_callback_fail`, which only knows text; what a callback returns without a value means the same. If a signal is being computed, the error handler runs in the next turn, since it could not set a state before. The first exception of a function given to `map` leaves `map`: there is no value yet, and the caller is waiting.

**`SystemExit` and `KeyboardInterrupt`** in a handler end the application, with the handlers of `closed`, and `run` raises them. Tkinter lets `SystemExit` through as well.

**Ctrl-C raises `KeyboardInterrupt` from `run`**, as `asyncio.run` and [PyGObject](https://github.com/GNOME/pygobject/blob/main/gi/_ossighelper.py) do, after an orderly end. A normal return would let the program go on as if the user had closed the window. Python runs handlers of signals only in its own code, and the loop waits in C:

- Tkinter wakes up [every 20 ms](https://github.com/python/cpython/blob/3.14/Modules/_tkinter.c) to look. [QtAsyncio](https://github.com/pyside/pyside-setup/blob/dev/sources/pyside6/PySide6/QtAsyncio/events.py) sets `SIG_DFL`, so the program ends at once and without its own handlers.
- PyGObject has Python write the signal to a socket (`signal.set_wakeup_fd`) that the loop watches. Here a thread reads it and posts a task that does nothing, because the loop is none of the binding's business. So all handlers of the application work, not only that for Ctrl-C.
- Only the default handler for Ctrl-C is replaced, by one that calls `quit` as well. A `KeyboardInterrupt` can get lost, for example in a handler of GTK, where PyGObject prints it.
- An exception of a handler of a signal is mostly raised before the first statement of the function that the library calls. No `try` can catch it there, so `sys.exit()` for SIGTERM often did nothing while the application was busy. It arrives at `sys.unraisablehook`, which is why that is replaced too while the application runs.

**`post` takes arguments for its function**, like `call_soon_threadsafe` of asyncio. A `lambda` in a loop would see the last value of the loop's variable, as it runs later. It returns whether the function is on its way, like `send` in Rust, because an exception would print a traceback for each thread that is still working when the user closes the window.

**What counts as a change.** Values are equal if they also have the same type, as `1 == True == 1.0` and each is shown differently. The same list or object, set again, counts as changed, because `notes.get().append(note)` has changed it in place and nobody can tell. So does what cannot be compared, such as an array.

**`bool(signal)` raises.** `if accepted:` would always be true. pyright finds it too.

**Types are in the code, not in stubs**, generated with the methods. DearPyGui generates [stubs](https://github.com/hoffstadt/DearPyGui/blob/master/dearpygui/_dearpygui.pyi) from its C++, in which every number has the default `''`. mypy and pyright check the package and the examples, and `tests/types_rejected.py` says what both have to refuse. `Signal` is covariant, so a property for `float` takes a `Signal[int]`. Only `gap(True)` passes, because `bool` is an `int` for a type checker; it is an error at run time.

**A decorator needs nothing**, since `on_click` returns the node: `@ui.button().text("Save").on_click` before a function names the button after it.

## Rejected

- **Keyword arguments**, `ui.button(text="Save")`. A second way for every property, that cannot be used to change it later (ADR 0009).
- **`with ui.column():`**, as in DearPyGui. The parent would be a hidden state, and a function that makes a part of an interface could not return it.
- **Handlers that get as many arguments as they have parameters**, as in DearPyGui. A type checker cannot follow that.
- **`async def` as a handler.** asyncio needs a loop of its own; its thread can use `post`.

## Consequences

- An application cannot run on a daemon thread. When the program ends, Python 3.11 and 3.12 end such a thread inside the library, which aborts the process.
- What the program itself makes a cycle of through the library, such as a function given to `map` that later holds the result, lives until the application ends. The garbage collector cannot see it.
- PyGObject has no types of its own, so `content` takes anything for a checker without `pygobject-stubs`. At run time the class is checked.
