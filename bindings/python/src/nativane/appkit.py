"""Views of AppKit, for a program of macOS that takes a page from Nativane::

    from nativane import appkit

    def build(ui: Ui) -> None:
        window = ui.window().child(ui.checkbox().text("Show hidden files"))
        view.addSubview_(appkit.widget(window))

The content of a ``NativeHost`` needs nothing of this module.
"""

from __future__ import annotations

import ctypes
from typing import TYPE_CHECKING

from ._embedded import autorelease_pool, widget_address
from ._widgets import Window

if TYPE_CHECKING:
    from AppKit import NSView

__all__ = ["widget"]


def widget(window: Window) -> NSView | None:
    """The view that shows the content of a Window, in place of a window that
    Nativane makes, for a program of AppKit that has started the application with
    ``App.start``. Every call returns the same view. The program puts it into one of
    its own, with a frame or with constraints.

    Call it while the interface is built, or in the handler that makes the Window:
    before the turn that would show it. It is an error later, for anything but a
    Window, and for one that has closed, and the result is ``None`` then.

    Nativane keeps the view until it is in another one for the first time, and from
    then on its superview does, and each variable that holds it. When nobody holds it
    any more, as after the end of the window around it, the Window closes. So a
    program does not keep it in a variable that outlives that window, or calls
    ``quit`` of what ``start`` has returned. A view in a tab of an ``NSTabView``
    that was never selected has no superview yet.

    Place the view in an ``objc.autorelease_pool()``, as what PyObjC does with it may
    put it into the pool of the program. Without PyObjC the result is its address in
    a ``ctypes.c_void_p``, of which the caller owns no reference.
    """
    with autorelease_pool():
        address = widget_address("appkit", "nva_appkit_window_widget", window)
        if not address:
            return None
        try:
            import objc
        except ImportError:
            return ctypes.c_void_p(address)
        view: NSView = objc.objc_object(c_void_p=address)
        return view
