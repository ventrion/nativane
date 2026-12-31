"""How an application starts and ends."""

from __future__ import annotations

import sys
import threading
import weakref
from collections.abc import Callable
from typing import Self

from ._abi import ABI_VERSION, ERROR_CALLBACK, ERROR_INTERFACE, ERROR_LIMIT, OK
from ._callbacks import hold, is_in_callback, release, release_owner, run_error
from ._embedded import autorelease_pool
from ._errors import (
    Call,
    Error,
    Given,
    InterfaceError,
    RunError,
    describe,
    edge,
    show,
    tell,
    without_our_frames,
)
from ._interrupts import Interrupts
from ._library import last_error, library
from ._values import kind_of, shown
from ._widgets import Ui


def _refuse_daemon_thread() -> None:
    if threading.current_thread().daemon:
        # Up to Python 3.12 that ends the thread inside the library, which aborts the
        # process.
        raise RunError(
            "an application cannot run on a daemon thread, which Python stops "
            "wherever it is when the program ends: make the thread without "
            "`daemon=True`"
        )


def _tell_pending(ui: Ui) -> None:
    """Prints what nobody is left to raise."""
    outcome, ui._outcome = ui._outcome, None
    if outcome is not None:
        tell("a handler has ended the application with", describe(outcome))


class Running:
    """An application that ``App.start`` has started within a program that has the
    loop. ``quit`` ends it, and so does the end of a ``with`` statement::

        with app.start(build):
            run_the_loop_of_the_program()

    Nothing else does: it goes on if this object is let go, until its last window has
    closed, as after the end of the window around it.
    """

    __module__ = "nativane"
    __slots__ = ("__weakref__", "_ui")

    def __init__(self, ui: Ui) -> None:
        self._ui = ui
        # Also when the program ends and still holds this.
        weakref.finalize(self, _tell_pending, ui)

    @property
    def is_running(self) -> bool:
        """Whether the application has not ended."""
        return self._ui._ended is None

    def quit(self) -> None:
        """Ends the application as ``Ui.quit`` does, and at once: the ``on_closed``
        of its windows have run when this returns. Call it before the program ends
        its loop, as no turn comes after that.

        In a handler of the application, or another function that it runs, the end
        comes after that and this returns before. So it does on another thread than
        the one that has started the application, where the loop ends it. Not for an
        event of a widget in one of its native hosts, which would go within its own
        event: call ``Ui.quit`` there. Once the application has ended, this does
        nothing.

        A ``SystemExit`` or ``KeyboardInterrupt`` of a handler ends the application,
        and the loop of the program goes on. This raises it, and so does the end of
        the ``with`` statement.
        """
        ui = self._ui
        if ui._is_other_thread:
            ui.quit()
            return
        if ui._ended is None:
            ui._posted.quit()
            library.nva_app_quit_now(ui._app)
        outcome, ui._outcome = ui._outcome, None
        if outcome is not None:
            try:
                raise outcome
            finally:
                # Its traceback has this frame, which would keep both.
                del outcome

    def __enter__(self) -> Self:
        return self

    def __exit__(self, *_exception: object) -> None:
        self.quit()


class App:
    """An application: its id, and what it does with errors. ``run`` shows its
    interface, and ``start`` does so within a program that has the loop::

        def build(ui: Ui) -> None:
            ui.window().title("Hello").child(ui.label().text("Hello"))

        App("org.example.Hello").run(build)

    The id is that by which the platform knows the application. It has at least two
    parts with a ``.`` between them. Each consists of ASCII letters, digits, ``_``
    and ``-`` and does not begin with a digit.
    """

    __module__ = "nativane"
    __slots__ = ("_id", "_on_error", "_wrong")

    def __init__(self, id: str) -> None:
        self._id = id
        self._on_error: Given | None = None
        # The wrong calls that were made before the interface is built.
        self._wrong: list[Error] = []

    def on_error(self, handler: Callable[[Error], object]) -> Self:
        """Calls ``handler`` for each error after the interface was built: a wrong
        call, or an exception in a function of the application, which is then the
        ``__cause__`` of the ``Error``. Without a handler they are printed, and so
        are those that ``handler`` itself makes, also in what it computes.

        The handler runs on the thread of the application, and may set states and
        open a ``Message``. An error that arises while a signal, a row of a
        ``List``, the texts of a ``Table`` or a key or order of records is made
        waits until that is done, as the handler could not set a state before. It
        gets it in the next turn, or before the next error that arises otherwise,
        so the order of errors stays. One that still waits when the application
        ends is printed.
        """
        call = Call("App", "on_error")
        if callable(handler):
            self._on_error = Given(call, handler)
        else:
            # In a handler the value may be what the user has typed or pasted.
            how = kind_of if is_in_callback(sys._getframe()) else shown
            self._wrong.append(call.error(f"takes a function, not {how(handler)}"))
        return self

    @edge
    def run(self, build: Callable[[Ui], object]) -> None:
        """Builds the interface with ``build``, shows it, and returns when the last
        window has closed.

        Code after it is not portable: a platform that owns the loop, as a browser
        does, will return at once. What is to happen at the end belongs in the
        ``on_closed`` of the window.

        If the interface is wrong, nothing is shown. An exception of ``build``
        leaves ``run`` as it is. Wrong calls are raised together as an
        ``InterfaceError``, with that exception as the last if there is one. If
        ``build`` ends the program, with ``sys.exit()`` for example, that is raised,
        and the wrong calls are printed. Any other reason not to start is a
        ``RunError``, as is a failure of the platform.

        An exception in a handler is reported and does not end the application, but
        ``SystemExit`` does, for example of ``sys.exit()``: the windows close, their
        ``on_closed`` handlers run, and ``run`` raises it. Ctrl-C does the same with
        ``KeyboardInterrupt``. This and the handlers of ``signal.signal`` work while
        the application waits, if ``run`` is called on the main thread. On another
        thread, no signal reaches the application, so the main thread has to call
        ``Ui.quit``. That thread cannot be a daemon.

        A process that the application forks, as ``multiprocessing`` may, has no
        application: what it does with its copy is an error. An exception that
        leaves the handler that has forked ends that process.
        """
        if is_in_callback(sys._getframe()):
            raise RunError(
                "an application cannot run inside a handler of another one: call "
                "`run` when that has returned"
            )
        _refuse_daemon_thread()
        call = Call("App", "run")
        if not callable(build):
            raise RunError(
                "`run` takes the function that builds the interface, not "
                f"{shown(build)}"
            )
        ui = Ui(self._on_error)
        ui._collected = self._wrong.copy()
        status, message = OK, ""
        try:
            # Around everything that can run code of the application, also what goes
            # with the interface at the end.
            with Interrupts(ui, call):
                try:
                    ui._open(_new(self._id))
                    library.nva_app_on_error(
                        ui._app, run_error, hold(_Errors(ui)), release
                    )
                    _build(ui, Given(call, build))
                    if ui._outcome is None:
                        status = library.nva_app_run(ui._app)
                        message = last_error()
                finally:
                    ui._end()
        except Exception as error:
            if ui._outcome is None:
                raise
            tell("the program ends instead of telling of this:", describe(error))
        finally:
            # Again, if the block has not begun.
            ui._end()
        outcome, ui._outcome = ui._outcome, None
        if status == ERROR_INTERFACE:
            message = message.replace("nva_window_new", "`ui.window()`")
        if outcome is not None:
            if status != OK:
                tell(message)
            try:
                raise outcome
            finally:
                # Its traceback has this frame, which would keep both.
                del outcome
        if status != OK:
            raise RunError(message)

    @edge
    def start(self, build: Callable[[Ui], object]) -> Running:
        """Builds the interface with ``build`` within a program that has windows and
        a loop of its own, and returns after the first turn. The program gets the
        widget of a window from the module of its platform, such as
        ``nativane.gtk``, and puts it where it likes::

            from nativane import gtk

            def build(ui: Ui) -> None:
                window = ui.window().child(ui.checkbox().text("Show hidden files"))
                stack.add_child(gtk.widget(window))

            page = App("org.example.Files").start(build)

        The loop of the program runs the application, until its last window has
        closed, as after the end of the window around it, or until ``quit`` of what
        this returns. A variable that holds the widget keeps the window around from
        letting it go.

        The errors are those of ``run``, and are raised. Those of later turns go to
        the handler of ``on_error``. It may be called in a handler of another
        application.
        """
        _refuse_daemon_thread()
        call = Call("App", "start")
        if not callable(build):
            raise RunError(
                "`start` takes the function that builds the interface, not "
                f"{shown(build)}"
            )
        ui = Ui(self._on_error)
        ui._collected = self._wrong.copy()
        entry = _Started(ui)
        status, message = OK, ""
        try:
            ui._open(_new(self._id, "nva_app_new_within"))
            library.nva_app_on_error(ui._app, run_error, hold(entry), release_owner)
            with autorelease_pool():
                _build(ui, Given(call, build))
            if ui._outcome is None:
                status = library.nva_app_start(ui._app)
                message = last_error()
        except BaseException:
            ui._end()
            raise
        if status == ERROR_INTERFACE:
            message = message.replace("nva_window_new", "`ui.window()`")
        if status != OK or (ui._outcome is not None and ui._ended is None):
            outcome, ui._outcome = ui._outcome, None
            ui._end()
            if outcome is None:
                raise RunError(message)
            if status != OK:
                tell(message)
            try:
                raise outcome
            finally:
                del outcome
        running = Running(ui)
        entry.handle = weakref.ref(running)
        return running


def _new(id: str, function: str = "nva_app_new") -> int:
    app = 0
    try:
        data = id.encode()
    except (AttributeError, UnicodeEncodeError):
        message = f"the id is a text such as 'org.example.Notes', not {shown(id)}"
    else:
        app = getattr(library, function)(ABI_VERSION, data, len(data))
        message = "" if app else last_error()
    if not app:
        raise RunError(f"the application cannot start: {message}")
    return app


def _build(ui: Ui, build: Given) -> None:
    raised: Exception | None = None
    try:
        if ui._outcome is None:
            build.run(ui)
    except Exception as error:
        raised = error
    except BaseException:
        # The end of the program. A group of errors cannot contain it.
        for wrong in ui._finish():
            show(wrong)
        raise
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
        if ui._ended is not None:
            raise RunError(ui._ended)
    finally:
        # Its traceback has this frame, which would keep both.
        del raised, errors


class _Errors:
    """What the library tells of. Those of calls and callbacks were reported with
    their place already, except for that of a row of a List which has failed, and
    for a List that has too many rows for their height."""

    __slots__ = ("_ui",)

    def __init__(self, ui: Ui) -> None:
        self._ui = ui

    def run(self, status: int, is_returned: bool) -> None:
        if is_returned:
            return
        ui = self._ui
        # The library computes the rows while it tells of these.
        if status == ERROR_CALLBACK and ui._row_error is not None:
            error, ui._row_error = ui._row_error, None
            ui._report(error, is_computed=True)
        elif status == ERROR_LIMIT:
            error = Error("List", "records", None, None, last_error())
            ui._report(error, is_computed=True)
        else:
            tell(last_error())


class _Started(_Errors):
    """The same for an application of `App.start`, which also learns of its end."""

    __slots__ = ("handle",)

    def __init__(self, ui: Ui) -> None:
        super().__init__(ui)
        self.handle: weakref.ref[Running] | None = None

    def release(self) -> None:
        ui = self._ui
        ui._end_of_started()
        # Nobody is left to raise it. Else the handle prints it when it goes.
        if self.handle is not None and self.handle() is None:
            _tell_pending(ui)
