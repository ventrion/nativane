"""GTK 4 for the content of a ``NativeHost``, on Linux::

    from nativane.gtk import Gtk

    ui.native_host().content(Gtk.DrawingArea())

This is the module ``Gtk`` of PyGObject, in the version that Nativane uses. An
application that imports it from ``gi.repository`` itself has to ask for that
version before: ``gi.require_version("Gtk", "4.0")``.
"""

import gi

gi.require_version("Gtk", "4.0")

from gi.repository import Gtk  # noqa: E402

__all__ = ["Gtk"]
