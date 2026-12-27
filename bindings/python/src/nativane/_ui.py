"""What an interface is built with, apart from the methods for the kinds."""

from __future__ import annotations

from collections.abc import Callable
from threading import get_ident
from typing import Final, TypeVar, TypeVarTuple

from ._abi import ERROR_ENDED, ERROR_THREAD, OK
from ._callbacks import hold, release, run_task
from ._errors import Call, Error, describe, show, tell, without_our_frames
from ._library import last_error, library
from ._signal import State
from ._values import shown

T = TypeVar("T")
Ts = TypeVarTuple("Ts")

WRONG_THREAD: Final = (
    "the application belongs to another thread: hand a function that does this to "
    "`ui.post`"
)


class UiBase:
    """What `Ui` has besides a method for each kind. Every handle refers to it."""

    __slots__ = (
        "__weakref__",
        "_app",
        "_collected",
        "_is_ended",
        "_is_telling",
        "_on_error",
        "_outcome",
        "_recomputing",
        "_thread",
    )

    def __init__(self, app: int, on_error: Callable[[Error], object] | None) -> None:
        self._app = app
        self._thread = get_ident()
        self._on_error = on_error
        self._is_telling = False
        # The errors so far, while the interface is being built.
        self._collected: list[Error] | None = []
        # How many functions given to `map` or `combine` are running.
        self._recomputing = 0
        self._is_ended = False
        # What `App.run` is to raise, such as the SystemExit of a handler.
        self._outcome: BaseException | None = None

    def __repr__(self) -> str:
        return "<Ui>"

    @property
    def application(self) -> int | None:
        """The ``nva_app`` of the C ABI, for tools and tests that work below this
        API. ``None`` once the application has ended."""
        return None if self._is_ended else self._app

    def state(self, value: T) -> State[T]:
        """Makes a value that changes over time. A property that is given the state,
        or a signal derived from it, follows it::

            count = ui.state(0)
            ui.label().text(count.map(lambda n: f"Count: {n}"))

        A type checker learns more than the first value tells from an annotation::

            selected: State[Note | None] = ui.state(None)
        """
        signal = library.nva_source_new(self._app)
        if not signal:
            self._refused(Call("Ui", "state"))
        return State(self, signal, value)

    def post(self, function: Callable[[*Ts], object], *arguments: *Ts) -> bool:
        """Runs a function on the thread of the application, with these arguments.
        This is the one method, besides ``quit``, that works on every thread::

            def download() -> None:
                for part in parts():
                    ui.post(progress.set, part.number)

            threading.Thread(target=download, daemon=True).start()

        Give what changes as an argument. A ``lambda`` that uses a variable of a loop
        gets the value that it has when the function runs.

        The function runs in the next turn, after those posted before it, and not
        inside this call. Returns ``False`` if the application has ended, so that a
        thread can stop. ``True`` means that the function is on its way; if the
        application ends first, it does not run.
        """
        call = Call("Ui", "post")
        if not callable(function):
            self._report(call.error(f"takes a function, not {shown(function)}"))
            return not self._is_ended
        return self._post(Task(self, call, function, arguments), call)

    def _post(self, task: Task, call: Call) -> bool:
        status = library.nva_app_post(self._app, run_task, hold(task), release)
        if status not in (OK, ERROR_ENDED):
            self._refused(call)
        return bool(status == OK)

    def quit(self) -> None:
        """Ends the application, for a "Quit" in a menu: closes all windows without
        asking their ``on_close_requested``, and runs their ``on_closed``. A window
        that one of these handlers opens is not shown. ``App.run`` then returns.

        It takes effect in the current turn or the next one, so the handler that
        calls it runs to its end. It works on every thread, and does nothing once
        the application has ended.
        """
        library.nva_app_quit(self._app)

    # For the other modules of the package.

    @property
    def _is_other_thread(self) -> bool:
        return get_ident() != self._thread

    def _refused(self, call: Call) -> None:
        """The library has refused the last call of this thread."""
        is_wrong_thread = library.nva_last_error() == ERROR_THREAD
        message = WRONG_THREAD if is_wrong_thread else last_error()
        self._report(call.error(message))

    def _failed(self, call: Call, error: BaseException) -> None:
        """A function of the application has raised, which the library called."""
        error = without_our_frames(error)
        if isinstance(error, Exception):
            name = type(error).__qualname__
            message = f"the function has raised {name}: {error}"
            self._report(call.error(message, error))
            return
        # SystemExit or KeyboardInterrupt, which are to end the program.
        if self._outcome is None or self._outcome.__traceback__ is None:
            self._outcome = error
        self.quit()

    def _report(self, error: Error) -> None:
        """The one place where the errors of all calls arrive."""
        if self._collected is not None:
            self._collected.append(error)
        elif self._is_ended:
            show(error)
        elif self._is_other_thread or self._recomputing:
            # The handler may use states, but not on that thread, nor while a
            # signal is computed. The next turn is soon enough.
            later = _Report(self, error)
            library.nva_app_post(self._app, run_task, hold(later), release)
        else:
            self._tell(error)

    def _tell(self, error: Error) -> None:
        handler = self._on_error
        # An error that the handler makes itself is printed.
        if handler is None or self._is_telling:
            show(error)
            return
        self._is_telling = True
        try:
            handler(error)
        except Exception as mistake:
            show(error)
            details = describe(without_our_frames(mistake))
            tell("the handler for errors has failed:", details)
        except BaseException as end:
            self._failed(Call("App", "on_error"), end)
        finally:
            self._is_telling = False

    def _finish(self) -> list[Error]:
        """The interface is built. Returns the errors, and hands later ones to the
        error handler."""
        collected, self._collected = self._collected, None
        return collected or []

    def _end(self) -> None:
        self._is_ended = True
        self._collected = None
        # It may hold this object, which would keep both.
        self._on_error = None

    def _enter_recomputation(self) -> None:
        self._recomputing += 1

    def _leave_recomputation(self) -> None:
        self._recomputing -= 1


class Task:
    """A function that was posted."""

    __slots__ = ("_arguments", "_call", "_function", "_ui")

    def __init__(
        self,
        ui: UiBase,
        call: Call,
        function: Callable[..., object],
        arguments: tuple[object, ...],
    ) -> None:
        self._ui = ui
        self._call = call
        self._function = function
        self._arguments = arguments

    def run(self) -> None:
        try:
            self._function(*self._arguments)
        except BaseException as error:
            self._ui._failed(self._call, error)


class _Report:
    """An error on its way to the thread of the application. If that ends before,
    it is printed."""

    __slots__ = ("_error", "_is_told", "_ui")

    def __init__(self, ui: UiBase, error: Error) -> None:
        self._ui = ui
        self._error = error
        self._is_told = False

    def __del__(self) -> None:
        if not self._is_told:
            show(self._error)

    def run(self) -> None:
        self._is_told = True
        self._ui._tell(self._error)
