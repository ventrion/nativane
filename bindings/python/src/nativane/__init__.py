"""Nativane: native user interfaces, written as code.

::

    from nativane import Align, App, Ui

    def build(ui: Ui) -> None:
        count = ui.state(0)
        ui.window().title("Counter").width(280).child(
            ui.column().padding(16).gap(12).align(Align.STRETCH)
            .child(ui.label().text(count.map(lambda n: f"Count: {n}")))
            .child(
                ui.button()
                .text("Increment")
                .on_click(lambda: count.update(lambda n: n + 1))
            )
        )

    App("org.example.Counter").run(build)

``App`` starts an application, in a loop of its own with ``run`` or in that of
a program with ``start``, ``Ui`` makes its nodes, states and records, and each
widget kind is a class whose methods build and change a node.

Handlers. ``on_click`` and the others take a function. One that needs statements is
written before the node, or right at it, since the methods return the node::

    @ui.button().text("Save").on_click
    def save() -> None:       # `save` is the button
        write(notes.get())
        status.set("Saved")

In a loop, a ``lambda`` sees the last value of the loop's variable. Make the node in
a function of its own, or use ``functools.partial(remove, item)``.

Errors. A wrong call of a method of nodes and signals raises nothing, also if an
argument has the wrong type. ``App.run`` raises all wrong calls of the interface at
once, and later ones go to the handler of ``App.on_error``, as do the exceptions of
handlers. What does raise: a function given to ``map``, ``combine`` or ``update``, or
for the keys or the order of ``Records``, when that call runs it; ``Signal.get`` if
there is no value; and a signal that is used as a condition.

Threads. Nodes, states and records belong to the thread that calls ``App.run``. Any
other thread hands its results over with ``Ui.post``, and ends when that returns
``False``. A process that was forked has no application.
"""

from . import _widgets
from ._app import App, Running
from ._errors import Error, InterfaceError, RunError
from ._host import Part, Rect
from ._node import Child, Node
from ._records import Records
from ._signal import Signal, State
from ._values import Data, Insets, Length, Texts
from ._widgets import *  # noqa: F403

__all__ = [
    "App",
    "Child",
    "Data",
    "Error",
    "Insets",
    "InterfaceError",
    "Length",
    "Node",
    "Part",
    "Records",
    "Rect",
    "RunError",
    "Running",
    "Signal",
    "State",
    "Texts",
]
__all__ += _widgets.__all__
