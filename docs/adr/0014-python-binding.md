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

**The wheel has the library next to the package**, built by hatchling with a hook of twenty lines. The variable `NATIVANE_LIBRARY` comes first, for development, and the loader of the system last, except on macOS (below). The library is loaded by the first call and not by the import, so that code which only mentions an interface can be tested without GTK. GTK itself is not in the wheel: a second copy in a process that uses PyGObject would not work. So its tag is `linux_<machine>`, which PyPI does not take, since [manylinux](https://peps.python.org/pep-0600/) allows only a few libraries of the system. Whoever publishes it has to decide about that.

**One C function for each type of callback**, and the user data is the number of an entry in a dictionary, which the release function removes. A callback of ctypes for each handler would be code made at run time, which could be freed while it runs, by a handler that replaces itself.

**Finalizers post.** `Signal.__del__` releases the signal, or posts a task that does it on another thread, where the garbage collector or the last user may be. PySide calls [`deleteLater`](https://github.com/pyside/pyside-setup/blob/dev/sources/pyside6/libpyside/pyside.cpp) for the same reason. The `__del__` of a variable of [tkinter](https://github.com/python/cpython/blob/3.14/Lib/tkinter/__init__.py) calls Tcl from any thread. At the end of the interpreter it does nothing, as in [wgpu-py](https://github.com/pygfx/wgpu-py/blob/main/wgpu/backends/wgpu_native/_api.py), whose finalizers look whether their module is still there. `weakref.finalize` would run at the exit, which nobody needs, and costs more.

**What is posted waits in the binding,** in a queue for each application, and one task of the library runs what waits. With a task for each function, each was a callback of its own that had to get the GIL back, after up to 5 ms next to a thread that computes. The library cannot see into its one task, so the queue follows the two rules for posted work itself: it runs for 8 ms and leaves the rest to the next turn, and it stops when `quit` was called. What is posted while it runs has the next turn as well; signals settle once for all that has run together. The queue is a `deque`, which a `__del__` may add to at any moment, and a lock is held only while the library is asked for a turn. When much is waiting, `post` on another thread gives up the GIL at every 64th call (`time.sleep(0)`), as the threads that post would have it most of the time. Without that, four of them left the application so little of it that it ran 3,000 functions of 20 µs in a second instead of 42,000, and `quit` took up to 0.15 s instead of 3 ms. It never waits for the application, which may be waiting for the thread. A handler for a signal may raise just as the library calls the queue's task, so `sys.unraisablehook` has the queue ask for it again.

**The library releases no task.** For every other callback it calls a release function, and those run on the thread of the application. That of a task that is refused runs on the thread that has posted it. If this is a daemon thread and the program is ending, Python 3.11 and 3.12 end the thread as soon as it runs code of Python, and inside the library that aborts the process. So the task has no release function: the queue lets go of a function that has run, and `run` of the rest at its end. An application releases everything at its end, so after a release the next `post` asks the library again, with a task that does nothing if the queue has its turn already, and returns `False` from then on. For the same reason every method looks at the thread itself, before a callback gets to the library. So a daemon thread may post at any time, also without looking at the result.

**`run` raises.** An exception that nobody catches is what Python prints anyway, with the status 1, unlike in C++ (ADR 0013). Wrong calls are one `ExceptionGroup`, `InterfaceError`, which prints each with its place. An exception of the function that builds the interface comes out as it is, so that `except FileNotFoundError` works, and is in the group only next to wrong calls, which are bugs of the program. `except*` works in both cases. `SystemExit` cannot be in an `ExceptionGroup`, and must not be replaced by one, so wrong calls before a `sys.exit()` are printed.

**A wrong type is an error like any other**, collected with its place, though Python has `TypeError`: who does not use a type checker sees all of them at once. That includes a function with the wrong number of parameters, where it is called at once, by `map`, `combine` and `update`. A test finds all methods by itself and calls each with wrong arguments. `map(5)` has no value to compute, so it gives a signal without one, like `map` on another thread; `get` then raises, as in C++ (ADR 0013), because `None` would only fail later.

**The place of a call** is that of the innermost frame of the application. The search ends where the library or the binding calls something, so `ui.post(label.text, 5)` names this line, whose place the binding has kept, and not that of `App.run` further up. Frames of the standard library are passed over, except those of threads and of asyncio, which run what they were given before: for these there is no place, as every line would be a wrong one.

**An exception in a handler** is the `__cause__` of an `Error` with the place where the handler was given to the binding, and its traceback begins in the application. The binding tells the error handler itself and does not use `nva_callback_fail`, which only knows text; what a callback returns without a value means the same. If a signal is being computed, the error handler runs in the next turn, since it could not set a state before. The first exception of a function given to `map` leaves `map`: there is no value yet, and the caller is waiting.

**`SystemExit` and `KeyboardInterrupt`** in a handler end the application, with the handlers of `closed`, and `run` raises them. Tkinter lets `SystemExit` through as well.

**Ctrl-C raises `KeyboardInterrupt` from `run`**, as `asyncio.run` and [PyGObject](https://github.com/GNOME/pygobject/blob/main/gi/_ossighelper.py) do, after an orderly end. A normal return would let the program go on as if the user had closed the window. Python runs handlers of signals only in its own code, and the loop waits in C:

- Tkinter wakes up [every 20 ms](https://github.com/python/cpython/blob/3.14/Modules/_tkinter.c) to look. [QtAsyncio](https://github.com/pyside/pyside-setup/blob/dev/sources/pyside6/PySide6/QtAsyncio/events.py) sets `SIG_DFL`, so the program ends at once and without its own handlers.
- PyGObject has Python write the signal to a socket (`signal.set_wakeup_fd`) that the loop watches. Here a thread reads it and posts a task that does nothing, because the loop is none of the binding's business. So all handlers of the application work, not only that for Ctrl-C.
- Only the default handler for Ctrl-C is replaced, by one that calls `quit` as well. A `KeyboardInterrupt` can get lost, for example in a handler of GTK, where PyGObject prints it.
- All this covers `run` from its start to its end, as the library calls functions of Python also while the interface is built and when it is released. While it is built, the exception is raised where the application can catch it, or else at the next call that comes back from the library.
- The thread ends when it reads a byte that is no signal. The end of the pipe would not do, because a process that a handler has forked has a copy of it.
- An exception of a handler of a signal is mostly raised before the first statement of the function that the library calls. No `try` can catch it there, so `sys.exit()` for SIGTERM often did nothing while the application was busy. It arrives at `sys.unraisablehook`, which is why that is replaced too during `run`.

**A forked process has no application.** `multiprocessing` forks on Linux up to Python 3.13, often in a handler. The process gets copies of the application, the pipe and the handlers. A function for `os.register_at_fork` takes the handlers, the pipe and what was posted away, and marks the application as ended, so nothing calls the library any more, whose locks another thread may have held. An exception that leaves the handler, such as `sys.exit()`, would have to go through the loop of the parent, with its windows and its connection to the display, so it ends the process there with `os._exit`, as `multiprocessing` does. A handler that simply returns in the new process is a mistake that cannot be noticed.

**`post` takes arguments for its function**, like `call_soon_threadsafe` of asyncio. A `lambda` in a loop would see the last value of the loop's variable, as it runs later. It returns whether the function is on its way, like `send` in Rust, because an exception would print a traceback for each thread that is still working when the user closes the window.

**What counts as a change.** Values are equal if they also have the same type, as `1 == True == 1.0` and each is shown differently. The same list or object, set again, counts as changed, because `notes.get().append(note)` has changed it in place and nobody can tell. So does what cannot be compared, such as an array.

**Records are two lists and a dictionary:** the objects, their keys in UTF-8 as the library takes them, and the place of each key. A record that comes in at the front moves all others, and to number the dictionary anew for each would make many of them slow. So the places from the change on count as unknown and are set when somebody looks for a key there. A function for the texts runs for a whole range within one callback, so the lock is taken once for it. `update` returns the new record from its function, unlike in Rust, since objects of Python are not copied: a change in place could not be undone when it is refused. What the Table has holds the lists and the function, and they know it by a weak reference, so no cycle goes through the library.

**`bool(signal)` raises.** `if accepted:` would always be true. pyright finds it too.

**Types are in the code, not in stubs**, generated with the methods. DearPyGui generates [stubs](https://github.com/hoffstadt/DearPyGui/blob/master/dearpygui/_dearpygui.pyi) from its C++, in which every number has the default `''`. mypy and pyright check the package and the examples, and `tests/types_rejected.py` says what both have to refuse. `Signal` is covariant, so a property for `float` takes a `Signal[int]`. Only `gap(True)` passes, because `bool` is an `int` for a type checker; it is an error at run time.

**A decorator needs nothing**, since `on_click` returns the node: `@ui.button().text("Save").on_click` before a function names the button after it.

## On Windows

**The library is loaded by its full path,** that of `NATIVANE_LIBRARY` or that next to the package. Python then has Windows look for what the library needs next to it and in the system, and never in `PATH`, where anybody may put a file. Only without both does the name alone go to Windows, which looks in the directories of `os.add_dll_directory`.

**Ctrl-C works in the same way as on Linux.** Windows gives it to a thread of its own, on which Python writes to the same pipe. So the console needs no handler of ours (`SetConsoleCtrlHandler`), and handlers for `signal.SIGINT` and `signal.SIGBREAK` run while the application waits. Python has a pipe that does not block there only from 3.12 on, and it is not needed: who writes is that thread, and it may wait. That a console is closed, or the user logs off, is no signal for Python, and ends the program.

**A window is a number,** as ctypes and pywin32 have it, so `content` cannot tell one from another number. The library asks Windows whether there is such a window.

## On macOS

**The library is loaded by its full path,** as elsewhere. So no variable of `dyld` is needed, which macOS takes away from a program of the system such as `/bin/sh` and what that starts. A bare name does not go to `dlopen`, as `dyld` looks for it in the present directory too, where anybody may put a file whose code would then run. Without `NATIVANE_LIBRARY` and a library next to the package, the binding looks itself in `/usr/local/lib`, where `dyld` would, and in `/opt/homebrew/lib`, where Homebrew puts libraries on a Mac with Apple silicon. On Linux and Windows a bare name is not looked for there, unless the user says so in `LD_LIBRARY_PATH`.

**The wheel is for the processor of its library,** which `lipo` tells the hook. A Python for two processors (`universal2`) says that the wheel is, too, and it would install where it cannot run.

**`content` takes a view of PyObjC,** which hands out its address with a method for ctypes (`__c_void_p__`), so the binding need not import it. The library then asks the object whether it is an `NSView`. An address without PyObjC has to be in a `ctypes.c_void_p`. A plain number is refused, though Windows takes one: Windows can be asked whether it is a window, and here a wrong one ends the program. There is no module `nativane.appkit`: `import AppKit` has no version to choose, as GTK has, and a view needs no help, as a control of Windows does. PyObjC itself has not been tried, only an object with that method. On Linux an address in a `ctypes.c_void_p` is a widget too, as a library in C has no object of PyGObject to give, and the library asks it in the same way.

**Ctrl-C** needs nothing of its own. The task that it posts runs in every loop of AppKit, also while a menu is open. The backend then closes the menu, as its loop would go on until the user does that.

**The interpreter is the program for macOS.** That of Homebrew and python.org starts a copy of itself in a bundle, `Python.app`, and that of uv is none. The binding does the same for both, and in the menu bar and the Dock an application has the name of the interpreter, "Python" or "python3.14", until it is a bundle of its own.

**The main thread** is the only one for an application, so `run` raises on another. `multiprocessing` starts new interpreters there and does not fork, for reasons of AppKit.

## Rejected

- **Keyword arguments**, `ui.button(text="Save")`. A second way for every property, that cannot be used to change it later (ADR 0009).
- **`with ui.column():`**, as in DearPyGui. The parent would be a hidden state, and a function that makes a part of an interface could not return it.
- **Handlers that get as many arguments as they have parameters**, as in DearPyGui. A type checker cannot follow that.
- **`async def` as a handler.** asyncio needs a loop of its own; its thread can use `post`.

## Consequences

- Nothing bounds the queue, as nothing bounds that of the library. Threads that post faster than the application gets the functions done take memory, and what they report arrives late, but the window reacts and `quit` does not wait. A thread with much to report should post less often (section 10).
- An application cannot run on a daemon thread. When the program ends, Python 3.11 and 3.12 end such a thread inside the library, which aborts the process.
- What the program itself makes a cycle of through the library, such as a function given to `map` that later holds the result, lives until the application ends. The garbage collector cannot see it.
- PyGObject has no types of its own, so `content` takes anything for a checker without `pygobject-stubs`. At run time the class is checked.
