"""How an application starts and ends."""

from __future__ import annotations

import sys
import threading
from collections.abc import Callable
from typing import Self

from ._abi import ABI_VERSION, ERROR_INTERFACE, OK
from ._callbacks import hold, is_in_callback, release, run_error
from ._errors import Error, InterfaceError, RunError, tell, without_our_frames
from ._interrupts import Interrupts
from ._library import last_error, library
from ._widgets import Ui


class App:
    """An application: its id, and what it does with errors. ``run`` shows its
    interface::

        def build(ui: Ui) -> None:
            ui.window().title("Hello").child(ui.label().text("Hello"))

        App("org.example.Hello").run(build)

    The id is that by which the platform knows the application. It has at least two
    parts with a ``.`` between them. Each consists of ASCII letters, digits, ``_``
    and ``-`` and does not begin with a digit.
    """

    __module__ = "nativane"
    __slots__ = ("_id", "_on_error")

    def __init__(self, id: str) -> None:
        self._id = id
        self._on_error: Callable[[Error], object] | None = None

    def on_error(self, handler: Callable[[Error], object]) -> Self:
        """Calls ``handler`` for each error after the interface was built: a wrong
        call, or an exception in a function of the application, which is then the
        ``__cause__`` of the ``Error``. Without a handler they are printed, and so
        are those that ``handler`` itself makes.

        The handler runs on the thread of the application and may set states.
        """
        self._on_error = handler
        return self

    def run(self, build: Callable[[Ui], object]) -> None:
        """Builds the interface with ``build``, shows it, and returns when the last
        window has closed.

        Code after it is not portable: a platform that owns the loop, as a browser
        does, will return at once. What is to happen at the end belongs in the
        ``on_closed`` of the window.

        If the interface is wrong, nothing is shown. An exception of ``build``
        leaves ``run`` as it is. Wrong calls are raised together as an
        ``InterfaceError``, with that exception as the last if there is one. Any
        other reason not to start is a ``RunError``, as is a failure of the platform.

        An exception in a handler is reported and does not end the application, but
        ``SystemExit`` does, for example of ``sys.exit()``: the windows close, their
        ``on_closed`` handlers run, and ``run`` raises it. Ctrl-C does the same with
        ``KeyboardInterrupt``. This and the handlers of ``signal.signal`` work while
        the application waits, if ``run`` is called on the main thread. On another
        thread, no signal reaches the application, so the main thread has to call
        ``Ui.quit``. That thread cannot be a daemon.
        """
        if is_in_callback(sys._getframe()):
            raise RunError(
                "an application cannot run inside a handler of another one: call "
                "`run` when that has returned"
            )
        if threading.current_thread().daemon:
            # Up to Python 3.12 that ends the thread inside the library, which
            # aborts the process.
            raise RunError(
                "an application cannot run on a daemon thread, which Python stops "
                "wherever it is when the program ends: make the thread without "
                "`daemon=True`"
            )
        ui = Ui(_new(self._id), self._on_error)
        try:
            errors = _Errors()
            library.nva_app_on_error(ui._app, run_error, hold(errors), release)
            _build(ui, build)
            with Interrupts(ui):
                status = library.nva_app_run(ui._app)
                message = last_error()
        finally:
            # Refused if it has run, as it has ended then.
            library.nva_app_destroy(ui._app)
            ui._end()
        outcome, ui._outcome = ui._outcome, None
        if outcome is not None:
            try:
                raise outcome
            finally:
                # Its traceback has this frame, which would keep both.
                del outcome
        if status == ERROR_INTERFACE:
            message = message.replace("nva_window_new", "`ui.window()`")
        if status != OK:
            raise RunError(message)


def _new(id: str) -> int:
    data = id.encode()
    app: int = library.nva_app_new(ABI_VERSION, data, len(data))
    if not app:
        raise RunError(f"the application cannot start: {last_error()}")
    return app


def _build(ui: Ui, build: Callable[[Ui], object]) -> None:
    raised: Exception | None = None
    try:
        build(ui)
    except Exception as error:
        raised = error
    errors: list[Exception] = list(ui._finish())
    try:
        if raised is not None:
            without_our_frames(raised)
            if errors:
                errors.append(raised)
            else:
                raise raised
        if errors:
            raise InterfaceError("the interface cannot be built", errors)
    finally:
        # Its traceback has this frame, which would keep both.
        del raised, errors


class _Errors:
    """What the library tells of. Those of calls and callbacks were reported with
    their place already."""

    def run(self, status: int, is_returned: bool) -> None:
        if not is_returned:
            tell(last_error())
