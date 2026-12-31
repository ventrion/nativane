"""Widgets of the platform inside an interface."""

from __future__ import annotations

import ctypes
import sys
from collections.abc import Callable, Iterable
from typing import TYPE_CHECKING, Any, Final, NamedTuple, Self, TypeVar

from ._abi import OK
from ._callbacks import hold, release, run_parts
from ._errors import Given, summary
from ._library import library
from ._node import Node, follow, is_function
from ._values import Refused, utf8

if TYPE_CHECKING:
    from AppKit import NSView
    from gi.repository import Gtk

    from ._signal import Signal
    from ._ui import UiBase

T = TypeVar("T")


class Rect(NamedTuple):
    """A place in the widget of a ``NativeHost``, in logical pixels from its corner at
    the top left."""

    x: float
    y: float
    width: float
    height: float


class Part(NamedTuple):
    """A place in the widget of a ``NativeHost`` that has a name, such as a bar of a
    chart. By its ``name`` it is clicked, and no other part of the host has it. The
    ``text`` is what it shows or means, for people, such as "Jan: 40"."""

    name: str
    text: str
    frame: Rect


class HostContent(Node):
    """What a ``NativeHost`` has besides what is generated."""

    __slots__ = ()

    def content(self, widget: Gtk.Widget | NSView | ctypes.c_void_p | int) -> Self:
        """Shows a widget of the platform in the host, in place of the one it has. On
        Linux that is one of GTK 4, made with PyGObject. ``nativane.gtk`` has its
        ``Gtk`` in the right version::

            from nativane.gtk import Gtk

            ui.native_host().grow(1).content(Gtk.DrawingArea())

        On Windows it is a window, given by the number of its ``HWND``, as ctypes and
        pywin32 have it. ``nativane.win32`` makes a control of Windows for it, and says
        what else can be one::

            from nativane import win32

            calendar = win32.control(ui, "SysMonthCal32", "", 0, 230, 165)
            ui.native_host().content(calendar)

        On macOS it is a view of AppKit, made with PyObjC::

            from AppKit import NSDatePicker

            ui.native_host().content(NSDatePicker.alloc().init())

        On Linux and macOS a widget from elsewhere, as from ctypes or a library in C, is
        given by its address in a ``ctypes.c_void_p``. That has to be right, as nothing
        can check it: with a wrong one the program crashes.

        The widget belongs to the application, as do its events, its focus and its
        looks; the host gives it the frame of the node. The host keeps it until it
        gets another one, until ``remove_content``, or until the node is destroyed.

        It is an error to give it a widget that has a parent, a window of its own, a
        popover, or a widget that the host is in, and to use it where the backend has
        no ``native_host``.
        """
        if not self._id or self._is_out_of_reach("content"):
            return self
        address = _WIDGET.of(widget)
        if address is None:
            message = f"takes {_WIDGET.name}, not {self._ui._shown(widget)}"
            self._ui._report(self._call("content").error(message))
        else:
            self._change_content("content", "set_content", address)
        return self

    def remove_content(self) -> None:
        """Takes the widget out of the host, so that it can be used elsewhere.
        Without effect if there is none.

        It is no longer the content at once. With GTK it loses its parent with the next
        iteration of the main loop, and another host can have it before that. On macOS
        the host was the only one to keep a view that the program has no object for.
        """
        self._change_content("remove_content", "remove_content")

    def follow(self, signal: Signal[T], function: Callable[[T], object]) -> Self:
        """Has the widget in it follow a state or a signal: the function gets the value
        and shows it in the widget, whose properties Nativane does not know::

            level = ui.state(0.5)
            bar = Gtk.LevelBar()
            ui.native_host().content(bar).follow(level, bar.set_value)

        It never runs inside this call: first after the function or handler that makes
        it, in the turn that shows the interface or the change. Then it runs after each
        handler that has changed the signal, once, with the value of that moment.

        The function may do whatever a handler may. Nothing but the signal is followed,
        so ``combine`` several, or call this for each: a second call adds a function and
        replaces none.

        It ends with the node. Until then it also runs while the host is hidden, is in
        no window or has no widget.
        """
        follow(self, "follow", signal, function)
        return self

    def parts(self, function: Callable[[], Iterable[Part]]) -> Self:
        """Has a function tell the parts of the widget in it, such as the bars of a
        chart, for an agent that looks at the application::

            def stars() -> list[Part]:
                return [
                    Part(str(n), f"{n} stars", Rect((n - 1) * 28, 0, 28, 26))
                    for n in range(1, 6)
                ]

            (
                host.kind_name("Rating")
                .value(rating.map(str))
                .parts(stars)
                .on_click_part(lambda star: rating.set(int(star)))
            )

        It is asked whenever somebody looks, and only then, so it tells what is there
        now and nothing has to be said when that changes. It may read states but not
        set any. A second call replaces it.
        """
        if not self._id or self._is_out_of_reach("parts"):
            return self
        call = self._call("parts")
        if is_function(self._ui, call, function):
            entry = _Parts(self._ui, Given(call, function))
            set_parts = library.nva_native_host_set_parts
            if set_parts(self._id, run_parts, hold(entry), release) != OK:
                self._ui._refused(call)
        return self

    def _change_content(self, method: str, name: str, *arguments: int) -> None:
        if not self._id or self._is_out_of_reach(method):
            return
        function: Any = getattr(library, f"{_WIDGET.functions}_{name}", None)
        if function is None:
            message = 'the backend does not have the capability "native_host"'
            self._ui._report(self._call(method).error(message))
        else:
            self._change(method, function, *arguments)


class _Parts:
    """Passes on the parts of a widget."""

    __slots__ = ("_given", "_ui")

    def __init__(self, ui: UiBase, given: Given) -> None:
        self._ui = ui
        self._given = given

    def run(self, out: int) -> None:
        self._ui._enter_recomputation()
        try:
            told: Any = self._given.run()
            for part in told:
                self._add(out, part)
        except BaseException as error:
            self._ui._failed(self._given.call, error)
        finally:
            self._ui._leave_recomputation()

    def _add(self, out: int, part: Any) -> None:
        """One that is wrong is left out, and reported."""
        what = "each with a name, a text and a Rect"
        try:
            name, text, (x, y, width, height) = part
            what = "with a str for the name and the text"
            texts = utf8(name), utf8(text)
            what = "with numbers for the frame"
            frame = float(x), float(y), float(width), float(height)
        except (TypeError, ValueError, OverflowError, Refused) as error:
            message = f"takes a function that returns Parts, {what}: {summary(error)}"
            self._ui._report(self._given.call.error(message))
            return
        (name, text), add = texts, library.nva_value_add_part
        if add(out, name, len(name), text, len(text), *frame) != OK:
            self._ui._refused(self._given.call)


class _Widget(NamedTuple):
    """What a widget is on this platform."""

    name: str
    functions: str
    of: Callable[[object], int | None]


def _gtk_widget(widget: object) -> int | None:
    """The `GtkWidget *` of a widget of PyGObject, or an address that is said to be one,
    whose type the library checks. Not a plain number, which would get there by
    mistake."""
    if isinstance(widget, ctypes.c_void_p):
        return widget.value or 0
    # A widget exists only if the application has imported this. The module does
    # that of version 3 as well, whose widgets the library must not get.
    gtk = sys.modules.get("gi.repository.Gtk")
    if gtk is None or gtk.MAJOR_VERSION != 4 or not isinstance(widget, gtk.Widget):
        return None
    get = ctypes.pythonapi.PyCapsule_GetPointer
    get.restype = ctypes.c_void_p
    get.argtypes = [ctypes.py_object, ctypes.c_char_p]
    address: int | None = get(getattr(widget, "__gpointer__"), None)
    return address


def _window(widget: object) -> int | None:
    """The number of an `HWND`, also in the type that ctypes has for it."""
    if isinstance(widget, ctypes.c_void_p):
        return widget.value or 0
    if isinstance(widget, int) and not isinstance(widget, bool):
        return widget if 0 <= widget < 1 << 64 else None
    return None


def _view(widget: object) -> int | None:
    """The `NSView *` of a view of PyObjC, whose type the library checks, or an address
    that is said to be one. Not a plain number, which would get there by mistake."""
    if not isinstance(widget, ctypes.c_void_p | type):
        # PyObjC has this for each of its objects, as for `ctypes`.
        address = getattr(widget, "__c_void_p__", None)
        widget = address() if callable(address) else None
    return widget.value or 0 if isinstance(widget, ctypes.c_void_p) else None


_WIDGETS: Final = {
    "win32": _Widget(
        "the HWND of a window, a number", "nva_win32_native_host", _window
    ),
    "darwin": _Widget(
        "an NSView of PyObjC, or its address as a ctypes.c_void_p",
        "nva_appkit_native_host",
        _view,
    ),
}
_WIDGET: Final = _WIDGETS.get(
    sys.platform,
    _Widget(
        "a widget of GTK 4, or its address as a ctypes.c_void_p",
        "nva_gtk_native_host",
        _gtk_widget,
    ),
)
