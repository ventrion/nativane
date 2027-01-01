"""GTK 4 for the content of a ``NativeHost``, and for a program of GTK that takes a
page from Nativane, on Linux::

    from nativane.gtk import Gtk

    ui.native_host().content(Gtk.DrawingArea())

``Gtk`` is the module of PyGObject, in the version that Nativane uses. An
application that imports it from ``gi.repository`` itself has to ask for that
version before: ``gi.require_version("Gtk", "4.0")``. Without PyGObject the module
has ``widget`` alone, which then gives addresses.
"""

from __future__ import annotations

import ctypes

from ._embedded import widget_address
from ._widgets import Window

try:
    import gi
except ImportError:
    _Gtk = None
else:
    gi.require_version("Gtk", "4.0")

    from gi.repository import Gtk

    _Gtk = Gtk

__all__ = ["Gtk", "widget"]


def widget(window: Window) -> Gtk.Widget | None:
    """The widget that shows the content of a Window, in place of a window that
    Nativane makes, for a program of GTK that has started the application with
    ``App.start``. Every call returns the same widget. The program puts it where it
    likes, as any widget::

        stack.add_titled(gtk.widget(window), "files", "Files")

    Call it while the interface is built, or in the handler that makes the Window:
    before the turn that would show it. It is an error later, for anything but a
    Window, and for one that has closed, and the result is ``None`` then.

    Nativane keeps the widget until it has a parent for the first time, and from then
    on its container does, and each variable that holds it. When nobody holds it any
    more, as after the window around it was destroyed, the Window closes. So a
    program does not keep it, or a container or window that it is in, in a variable
    that outlives that window, or calls ``quit`` of what ``start`` has returned.

    Without PyGObject the result is the address of the ``GtkWidget`` in a
    ``ctypes.c_void_p``, of which the caller owns no reference.
    """
    address = widget_address("gtk", "nva_gtk_window_widget", window)
    if not address:
        return None
    if _Gtk is None:
        return ctypes.c_void_p(address)
    return _wrapped(address)


def _wrapped(address: int) -> Gtk.Widget:
    """The object of PyGObject for a widget at this address. PyGObject has no function
    for that, but gives the object of what a list of GIO holds, which takes its own
    reference and gives the widget no parent."""
    from gi.repository import Gio, Gtk

    store = Gio.ListStore.new(Gtk.Widget)
    get = ctypes.pythonapi.PyCapsule_GetPointer
    get.restype = ctypes.c_void_p
    get.argtypes = [ctypes.py_object, ctypes.c_char_p]
    append = ctypes.CDLL("libgio-2.0.so.0").g_list_store_append
    append.restype, append.argtypes = None, [ctypes.c_void_p, ctypes.c_void_p]
    append(get(getattr(store, "__gpointer__"), None), address)
    return store.get_item(0)
