"""Controls of Windows for the content of a ``NativeHost``::

    from nativane import win32

    WS_TABSTOP = 0x00010000

    calendar = win32.control(ui, "SysMonthCal32", "", WS_TABSTOP, 230, 165)
    ui.native_host().content(calendar)

A window is the number of its ``HWND``, with which ctypes and pywin32 can do the rest.
"""

from __future__ import annotations

import ctypes
from typing import Any

from ._errors import Call
from ._library import library
from ._ui import UiBase
from ._values import shown

__all__ = ["control"]


def control(
    ui: UiBase, class_name: str, text: str, style: int, width: float, height: float
) -> int:
    """Makes a control of Windows for ``NativeHost.content``, and returns its ``HWND``:
    a window of a class that is registered, such as ``"SysMonthCal32"`` or ``"Edit"``,
    with the styles of the class that are given here. With ``WS_TABSTOP``, Tab stops at
    it. Its natural size is this one, in logical pixels, or later one of
    ``SetWindowPos``.

    The class is one of Windows or of comctl32, or one that the program has
    registered with its own module, ``GetModuleHandle(NULL)``; a class that another DLL
    registers has to be ``CS_GLOBALCLASS``.

    It has the current look without a manifest of the application. What it tells its
    parent, such as ``WM_NOTIFY`` and ``WM_COMMAND``, comes back to it with
    ``OCM__BASE`` added to the number of the message, for a procedure of
    ``SetWindowSubclass``.

    The window belongs to the application. A host that lets it go, also because its
    node is destroyed or the application ends, leaves it as a child of
    ``HWND_MESSAGE``, which ``DestroyWindow`` destroys.

    A window of any other origin can be content too, if it is a child window
    (``WS_CHILD``) of the thread of the application whose parent is ``HWND_MESSAGE``.

    If Windows does not make it, that is an error like any other, and the result is 0.
    """
    call = Call("win32", "control")
    if ui._is_out_of_reach("win32", "control"):
        return 0
    make: Any = getattr(library, "nva_win32_control", None)
    if make is None:
        message = 'the backend does not have the capability "native_host"'
        ui._report(call.error(message))
        return 0
    for argument in (class_name, text):
        if not isinstance(argument, str):
            ui._report(call.error(f"takes a text, not {shown(argument)}"))
            return 0
    try:
        name, title = class_name.encode(), text.encode()
        made: int | None = make(
            ui._app, name, len(name), title, len(title), style, width, height
        )
    except (UnicodeEncodeError, ctypes.ArgumentError) as error:
        ui._report(call.error(str(error)))
        return 0
    if not made:
        ui._refused(call)
        return 0
    return made
