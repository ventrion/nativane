"""What the modules of the platforms share for embedded Windows."""

from __future__ import annotations

import ctypes
import sys
from collections.abc import Iterator
from contextlib import contextmanager

from ._errors import Call
from ._library import library
from ._node import Node


def widget_address(module: str, function: str, window: Node) -> int:
    """The address of the widget of a Window, from this function of the library. 0 if
    there is none, which is reported with the line of the application."""
    if not isinstance(window, Node):
        raise TypeError(
            f"`{module}.widget` takes a Window, not {type(window).__name__}"
        )
    ui = window._ui
    if not window._id or ui._is_out_of_reach(module, "widget"):
        return 0
    call = Call(module, "widget")
    ask = getattr(library, function, None)
    if ask is None:
        message = 'the backend does not have the capability "native_host"'
        ui._report(call.error(message))
        return 0
    widget: int | None = ask(window._id)
    if not widget:
        ui._refused(call)
        return 0
    return widget


@contextmanager
def autorelease_pool() -> Iterator[None]:
    """On macOS, a pool of its own, so that what the block puts into one goes at its
    end. The pool of the program may last until the end of the process, and a view
    would last with it. Elsewhere there is nothing to do."""
    if sys.platform != "darwin":
        yield
        return
    objc = ctypes.CDLL("/usr/lib/libobjc.A.dylib")
    push, pop = objc.objc_autoreleasePoolPush, objc.objc_autoreleasePoolPop
    push.restype, push.argtypes = ctypes.c_void_p, []
    pop.restype, pop.argtypes = None, [ctypes.c_void_p]
    pool = push()
    try:
        yield
    finally:
        pop(pool)
