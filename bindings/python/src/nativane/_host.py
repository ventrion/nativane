"""Widgets of the platform inside an interface."""

from __future__ import annotations

import ctypes
import sys
from typing import TYPE_CHECKING, Any, Self

from ._library import library
from ._node import Node
from ._values import shown

if TYPE_CHECKING:
    from gi.repository import Gtk


class HostContent(Node):
    """What a ``NativeHost`` has besides what is generated."""

    __slots__ = ()

    def content(self, widget: Gtk.Widget) -> Self:
        """Shows a widget of the platform in the host, in place of the one it has: on
        Linux one of GTK 4, made with PyGObject. ``nativane.gtk`` has its ``Gtk`` in
        the right version::

            from nativane.gtk import Gtk

            ui.native_host().grow(1).content(Gtk.DrawingArea())

        The widget belongs to the application, as do its events, its focus and its
        looks; the host gives it the frame of the node. The host keeps it until it
        gets another one, until ``remove_content``, or until the node is destroyed.

        It is an error to give it a widget that has a parent, a window, a popover, or
        a widget that the host is in, and to use it where the backend has no
        ``native_host``.
        """
        if not self._id or self._is_out_of_reach("content"):
            return self
        address = _address(widget)
        if address is None:
            message = f"takes a widget of GTK 4, not {shown(widget)}"
            self._ui._report(self._call("content").error(message))
        else:
            self._change_content("content", "nva_gtk_native_host_set_content", address)
        return self

    def remove_content(self) -> None:
        """Takes the widget out of the host, so that it can be used elsewhere.
        Without effect if there is none.

        It is no longer the content at once, and loses its parent with the next
        iteration of the main loop. Another host can have it before that.
        """
        self._change_content("remove_content", "nva_gtk_native_host_remove_content")

    def _change_content(self, method: str, name: str, *arguments: int) -> None:
        if not self._id or self._is_out_of_reach(method):
            return
        function: Any = getattr(library, name, None)
        if function is None:
            message = 'the backend does not have the capability "native_host"'
            self._ui._report(self._call(method).error(message))
        else:
            self._change(method, function, *arguments)


def _address(widget: object) -> int | None:
    """The `GtkWidget *` of a widget of PyGObject."""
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
