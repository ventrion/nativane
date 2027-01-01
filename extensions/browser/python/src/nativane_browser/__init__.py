"""A page of the web, or HTML of the application, shown by the engine of the platform.
Experimental: its functions may change::

    page = browser(ui).address("https://example.org").grow(1)
    page.on_error(problem.set)
"""

from ._generated import Browser, browser

__all__ = ["Browser", "browser"]
