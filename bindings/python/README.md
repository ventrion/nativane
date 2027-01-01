# Nativane for Python

[Nativane](https://nativane.dev/) builds native user interfaces from code: one API drives the controls of the platform itself, which is GTK 4 on Linux, Win32 on Windows and AppKit on macOS.

**This is an alpha.** The API still changes, and a new version may break an application: name the exact version that you use.

```python
"""A counter."""

from nativane import Align, App, Justify, Ui


def build(ui: Ui) -> None:
    count = ui.state(0)

    ui.window().id("main").title("Counter").width(280).child(
        ui.column()
        .padding(16)
        .gap(12)
        .align(Align.STRETCH)
        .child(ui.label().id("count").text(count.map(lambda n: f"Count: {n}")))
        .child(
            ui.row()
            .gap(8)
            .justify(Justify.END)
            .child(ui.button().id("reset").text("Reset").on_click(lambda: count.set(0)))
            .child(
                ui.button()
                .id("increment")
                .text("Increment")
                .on_click(lambda: count.update(lambda n: n + 1))
            )
        )
    )


if __name__ == "__main__":
    App("dev.nativane.Counter").run(build)
```

`App` starts an application, `ui` makes its nodes and states, and the methods of a node build and change it. Everything has type annotations, which mypy and pyright check. `help(nativane)` says how handlers, errors and threads work.

## What it needs

- Python 3.11 or later, also without the global interpreter lock. No other package.
- On Linux, GTK 4.14 or later from the system. PyGObject is needed only for widgets of your own in a `NativeHost`; `nativane.gtk` says how.
- On Windows nothing else. `nativane.win32` makes controls of Windows for a `NativeHost`, which takes any `HWND`.

- On macOS nothing else. PyObjC is needed only for views of your own in a `NativeHost`, which `content` takes as they are.

`pip install nativane` installs it. To build a wheel yourself, with Rust and the development files of GTK:

```sh
cargo build --release -p nativane-ffi
NATIVANE_LIBRARY=$PWD/target/release/libnativane_ffi.so uv build --wheel bindings/python
```

On macOS it is `libnativane_ffi.dylib`, and Rust needs the command line tools of Xcode (`xcode-select --install`). On Windows, in PowerShell with Rust and the build tools of Visual Studio:

```powershell
cargo build --release -p nativane-ffi
$env:NATIVANE_LIBRARY = "$PWD\target\release\nativane_ffi.dll"
uv build --wheel bindings\python
```

The wheel contains the library, and is for the platform on which it was built. Without a wheel, put `bindings/python/src` on the `PYTHONPATH`, and set `NATIVANE_LIBRARY` to the file of the library when the application runs.

The library is looked for in this order: the file that `NATIVANE_LIBRARY` names, the directory of the package, and where the system looks. On Windows the last is the directory of `python.exe` and those that the program has named with `os.add_dll_directory`, but not `PATH`. On macOS it is `/usr/local/lib` and then `/opt/homebrew/lib` alone, and never the present directory, in which the loader of the system would look too.

## On Windows

- Ctrl-C in the console ends the application as on Linux: its windows close and `run` raises `KeyboardInterrupt`. Ctrl-Break runs the handler for `signal.SIGBREAK`, if there is one. There are no other signals from outside.
- `pythonw`, or a script with the ending `.pyw`, runs without a console. Errors that would be printed are lost then, so give `App.on_error` a handler.
- The Python has to be one for 64 bits, like the library.

## On macOS

- Any Python 3.11 or later will do, that of Homebrew, python.org or uv. The `/usr/bin/python3` of Apple is older. No variable for the loader is needed (`DYLD_LIBRARY_PATH`).
- `App.run` works on the main thread only, as AppKit does, and raises a `RunError` on another.
- Ctrl-C in the terminal ends the application as on Linux, also while a menu is open.
- In the Dock and the menu bar the application has the name of the interpreter, such as "Python". Command and Q asks every window to close, as the user does with its button; `run` then returns.
- A view that is no object of PyObjC is given by its address in a `ctypes.c_void_p`, and so is a widget on Linux that is none of PyGObject. A wrong address ends the program.
- `NATIVANE_BACKGROUND=1` keeps the windows behind those of others and gives the application a clipboard of its own, so that it neither reads nor changes that of the user, for tests.

## Examples

[counter.py](examples/counter.py) and [form.py](examples/form.py).
