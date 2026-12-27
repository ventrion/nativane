# Nativane for Python

[Nativane](https://nativane.dev/) builds native user interfaces from code: one API drives the controls of the platform itself, which is GTK 4 on Linux.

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

Nothing is published yet. To build a wheel, with Rust and the development files of GTK:

```sh
cargo build --release -p nativane-ffi
NATIVANE_LIBRARY=$PWD/target/release/libnativane_ffi.so uv build --wheel bindings/python
```

The wheel contains the library, and is for the platform on which it was built. Without a wheel, put `bindings/python/src` on the `PYTHONPATH`, and set `NATIVANE_LIBRARY` to the file of the library when the application runs.

## Examples

[counter.py](examples/counter.py) and [form.py](examples/form.py).
