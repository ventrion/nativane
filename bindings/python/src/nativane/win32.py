"""Controls of Windows for the content of a ``NativeHost``::

    from nativane import win32

    WS_TABSTOP = 0x00010000

    calendar = win32.control(ui, "SysMonthCal32", "", WS_TABSTOP, 230, 165)
    ui.native_host().content(calendar)

A program with windows and a loop of its own takes a page from Nativane with
``widget``, ``sizes`` and ``SIZE_CHANGED``.

A window is the number of its ``HWND``, with which ctypes and pywin32 can do the rest.
"""

from __future__ import annotations

import ctypes
from typing import Any, Final, NamedTuple

from ._abi import OK
from ._embedded import widget_address
from ._errors import Call
from ._library import library
from ._ui import UiBase
from ._widgets import Window

__all__ = ["SIZE_CHANGED", "Sizes", "control", "sizes", "widget"]

# `NVA_WIN32_SIZE_CHANGED` of nativane_win32.h.
SIZE_CHANGED: Final = 0x4E41
"""The code of the ``WM_NOTIFY`` that the window around the ``widget`` of a Window gets
when that needs another size."""


class Sizes(NamedTuple):
    """What size the content of an embedded Window needs, in physical pixels."""

    least_width: int
    """In less than this the content is cut off, as in less than the least height."""
    least_height: int
    natural_width: int
    """What the content takes if there is room, or the ``width`` and ``height`` of the
    Window."""
    natural_height: int


def widget(window: Window) -> int:
    """The window that shows the content of a Window, in place of one that Nativane
    makes, for a program of Windows that has started the application with
    ``App.start``. Returns its ``HWND``; every call the same one. It is a child window
    whose parent is ``HWND_MESSAGE``: the program puts it into one of its own with
    ``SetParent``, and gives it its place in ``WM_SIZE``. It ends with that window, or
    with ``DestroyWindow``, and then the Window closes. When the Window goes first, or
    the application, this window stays, empty, and the program destroys it.

    The widget has the awareness of the scale that the thread has when the application
    starts, and the window around has to have the same.

    Call it while the interface is built, or in the handler that makes the Window:
    before the turn that would show it. It is an error later, for anything but a
    Window, and for one that has closed, and the result is 0 then.
    """
    return widget_address("win32", "nva_win32_window_widget", window)


def sizes(widget: int, width: int = -1) -> Sizes:
    """The sizes for the ``HWND`` of ``widget``. The heights are for one that is
    ``width`` physical pixels wide, or for the natural width if that is negative. All
    are 0 once the Window has closed, while it is not ``visible``, and for any other
    window. After a change of the content the window around gets a ``WM_NOTIFY`` with
    the code ``SIZE_CHANGED``, from which it may ask again. For the thread of the
    window."""
    told = [ctypes.c_int32() for _ in Sizes._fields]
    ask: Any = getattr(library, "nva_win32_sizes", None)
    if ask is None or ask(widget, width, *map(ctypes.byref, told)) != OK:
        return Sizes(0, 0, 0, 0)
    return Sizes(*(number.value for number in told))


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
            ui._report(call.error(f"takes a text, not {ui._shown(argument)}"))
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
