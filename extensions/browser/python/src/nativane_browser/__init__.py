"""A page of the web, or HTML of the application, shown by the engine of the platform.
Experimental: its functions may change::

    page = browser(ui).address("https://example.org").grow(1)
    page.on_error(problem.set)

On Linux the system needs WebKitGTK 6.0.
"""

from ._generated import _LIBRARY, Browser, browser

_INSTALL = (
    "The browser view needs WebKitGTK 6.0: install libwebkitgtk-6.0-4 on Debian and "
    "Ubuntu, or webkitgtk6.0 on Fedora"
)
# The two libraries of WebKitGTK, of which the loader names the one that it misses first.
_LIBRARY.missing = {"libwebkitgtk-6.0": _INSTALL, "libjavascriptcoregtk-6.0": _INSTALL}

__all__ = ["Browser", "browser"]
