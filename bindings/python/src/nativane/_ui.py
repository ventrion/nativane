"""What an interface is built with, apart from the methods for the kinds."""

from __future__ import annotations

import time
from collections import deque
from collections.abc import Callable, Iterable
from threading import RLock, get_ident
from typing import TYPE_CHECKING, Any, Final, TypeVar, TypeVarTuple
from weakref import WeakValueDictionary

from ._abi import ERROR_ENDED, ERROR_THREAD, OK
from ._callbacks import Queue, hold, leave_queues_to_parent, release, run_text
from ._errors import (
    ENDED,
    FORKED,
    ONLY_COMPUTES,
    WRONG_THREAD,
    Call,
    Error,
    Given,
    describe,
    end_process,
    show,
    summary,
    tell,
    without_our_frames,
)
from ._library import last_error, library
from ._records import Records
from ._signal import Recomputation, State
from ._values import Refused, kind_of, shown, utf8

if TYPE_CHECKING:
    from ._node import _ColumnClick
    from .extension import Computed

T = TypeVar("T")
Ts = TypeVarTuple("Ts")

# Those that `App.run` has started and not ended, on all threads.
_alive: Final[set[UiBase]] = set()


def leave_to_parent() -> None:
    """In a process that was just forked: its copies of the applications have
    ended. They belong to the parent, like their windows and the connection to the
    display, and another thread may have held a lock of the library."""
    for ui in _alive:
        ui._ended = FORKED
        ui._collected = None
        ui._lock = RLock()
    _alive.clear()
    leave_queues_to_parent()


class UiBase:
    """What `Ui` has besides a method for each kind. Every handle refers to it."""

    __slots__ = (
        "__weakref__",
        "_app",
        "_collected",
        "_columns",
        "_ended",
        "_functions",
        "_held",
        "_is_building_row",
        "_is_telling",
        "_lock",
        "_on_error",
        "_outcome",
        "_posted",
        "_recomputing",
        "_row_error",
        "_thread",
        "_told_at",
    )

    def __init__(self, on_error: Given | None) -> None:
        # 0 until the library has made it.
        self._app = 0
        # What other threads hand over to this one.
        self._posted = Queue()
        self._thread = get_ident()
        self._on_error = on_error
        self._is_telling = False
        # The errors so far, while the interface is being built. The lock is for
        # those of other threads.
        self._collected: list[Error] | None = []
        self._lock = RLock()
        # How many functions are running that only compute, such as those given to
        # `map`.
        self._recomputing = 0
        # Those of them that compute a signal, the innermost last, and the lines whose
        # signals have read what is no input of them. Each is told of once.
        self._functions: list[Recomputation | Computed[Any]] = []
        # The TableColumns that hear a click or sort, by their node.
        self._columns: WeakValueDictionary[int, _ColumnClick] = WeakValueDictionary()
        self._told_at: set[tuple[str, int]] = set()
        # The errors that wait until the library computes nothing any more.
        self._held: deque[Error] = deque()
        self._is_building_row = False
        # What was wrong with a row of a List, until the library asks for it.
        self._row_error: Error | None = None
        # Why it cannot be used any more.
        self._ended: str | None = None
        # What `App.run` is to raise, such as the SystemExit of a handler.
        self._outcome: BaseException | None = None
        _alive.add(self)

    def __repr__(self) -> str:
        return "<Ui>"

    @property
    def application(self) -> int | None:
        """The ``nva_app`` of the C ABI, for tools and tests that work below this
        API. ``None`` once the application has ended."""
        return self._app if self._ended is None else None

    def state(self, value: T) -> State[T]:
        """Makes a value that changes over time. A property that is given the state,
        or a signal derived from it, follows it::

            count = ui.state(0)
            ui.label().text(count.map(lambda n: f"Count: {n}"))

        A type checker learns more than the first value tells from an annotation::

            selected: State[Note | None] = ui.state(None)
        """
        signal = 0
        if not self._is_out_of_reach("Ui", "state"):
            signal = library.nva_source_new(self._app)
            if not signal:
                self._refused(Call("Ui", "state"))
        return State(self, signal, value)

    def records(self, records: Iterable[T], key: Callable[[T], str]) -> Records[T]:
        """Makes records, which a ``Table`` shows. ``key`` returns the key of one, a
        ``str`` that no other one has and that stays the same::

            files = ui.records(read_folder(), key=lambda file: file.path)
        """
        source = 0
        if not self._is_out_of_reach("Ui", "records"):
            if not callable(key):
                message = f"takes a function, not {self._shown(key)}"
                self._report(Call("Ui", "records").error(message))
            else:
                source = library.nva_source_new(self._app)
                if not source:
                    self._refused(Call("Ui", "records"))
        made = Records(self, source, key)
        if source:
            made._begin(records)
        return made

    def post(self, function: Callable[[*Ts], object], *arguments: *Ts) -> bool:
        """Runs a function on the thread of the application, with these arguments.
        This is the one method, besides ``quit``, that works on every thread::

            def download() -> None:
                for part in parts():
                    if not ui.post(progress.set, part.number):
                        return

            threading.Thread(target=download, daemon=True).start()

        Give what changes as an argument. A ``lambda`` that uses a variable of a loop
        gets the value that it has when the function runs.

        The function runs in the next turn, after those posted before it, and not
        inside this call. Returns ``False`` if the application has ended, so that a
        thread can stop, as above. ``True`` means that the function is on its way;
        if the application ends first, it does not run.

        The functions that wait run one after the other for up to 8 ms, and then the
        window changes. The rest runs after that. Nothing tells a thread that it
        posts faster than the application gets the functions done, so one that
        reports its progress should do so no more often than the screen changes. While
        much is waiting, it gives way to the application for a moment now and then.
        """
        call = Call("Ui", "post")
        if not callable(function):
            self._report(call.error(f"takes a function, not {self._shown(function)}"))
            return self._ended is None
        if self._ended is not None:
            return False
        status = self._posted.post(Task(self, call, function, arguments))
        if status not in (OK, ERROR_ENDED):
            self._refused(call)
        if self._posted.is_behind() and self._is_other_thread:
            # Gives up the global interpreter lock, which the threads that post would
            # otherwise have most of the time: the application would get to a tenth
            # of its work, and wait up to 0.1 s for the lock in each turn.
            time.sleep(0)
        return bool(status == OK)

    def copy_text(self, text: str) -> None:
        """Puts a text on the clipboard, in place of what is there, for a button such
        as "Copy link". Text fields copy by themselves::

            ui.button("Copy link").on_click(lambda: ui.copy_text(link))

        It takes effect after the handler that is running, or when the application
        starts. If the platform refuses the text, the error handler is told.
        """
        call = Call("Ui", "copy_text")
        if self._cannot_use_clipboard(call):
            return
        # No message says anything of the text, which may be a password, and none is
        # raised or reported while an exception that holds it is being handled.
        try:
            data = utf8(text)
        except Refused:
            data = None
        if data is None:
            wrong = (
                "a str without halves of surrogate pairs"
                if isinstance(text, str)
                else f"a str, not {type(text).__name__}"
            )
            self._report(call.error(f"takes {wrong}"))
            return
        if library.nva_app_copy_text(self._app, data, len(data)) != OK:
            self._refused(call)

    def paste_text(self, function: Callable[[str], object]) -> None:
        """Reads the text on the clipboard and calls a function with it. Each line
        break in it is ``\\n``. Text fields paste by themselves::

            ui.button("Paste").on_click(lambda: ui.paste_text(address.set))

        The function runs once and later, never inside this call: many platforms
        answer later, and may ask the user first. It gets an empty ``str`` if there is
        no text, or if it is refused. If the application ends before the answer, it does
        not run.
        """
        call = Call("Ui", "paste_text")
        if self._cannot_use_clipboard(call):
            return
        if not callable(function):
            self._report(call.error(f"takes a function, not {self._shown(function)}"))
            return
        entry = _Paste(self, call, function)
        status = library.nva_app_paste_text(self._app, run_text, hold(entry), release)
        if status != OK:
            self._refused(call)

    def _cannot_use_clipboard(self, call: Call) -> bool:
        if self._is_out_of_reach(call.receiver, call.method):
            return True
        if self._recomputing:
            # As in `State.set`.
            self._report(call.error(ONLY_COMPUTES))
        return self._recomputing > 0

    def quit(self) -> None:
        """Ends the application, for a "Quit" in a menu: closes all windows without
        asking their ``on_close_requested``, and runs their ``on_closed``. A window
        that one of these handlers opens is not shown. ``App.run`` then returns.

        It takes effect after the handler that is running, and after the handlers for
        what the user has done before. It does not wait for posted functions: those
        that have not run do not run any more. Post ``ui.quit`` to end after them. It
        works on every thread, and does nothing once the application has ended.
        """
        if self._ended is None:
            library.nva_app_quit(self._app)
            self._posted.quit()

    # For the other modules of the package.

    def _open(self, app: int) -> None:
        """Takes the application that the library has made."""
        self._app = self._posted.app = app

    @property
    def _is_other_thread(self) -> bool:
        return get_ident() != self._thread

    @property
    def _is_elsewhere(self) -> bool:
        """Whether this thread must not look at anything of the application, as that
        is running on another one."""
        return self._ended is None and get_ident() != self._thread

    def _is_out_of_reach(self, receiver: str, method: str) -> bool:
        """Whether a call cannot be made at all, on this thread or since the
        application has ended, which is reported. It comes first in each method,
        before anything that the application has given is looked at. So the library
        does not get a callback either that it would release on this thread."""
        if self._ended is None and get_ident() == self._thread:
            return False
        self._report(Call(receiver, method).error(self._ended or WRONG_THREAD))
        return True

    def _refused(self, call: Call) -> None:
        """The library has refused the last call of this thread."""
        if self._ended is not None:
            message = self._ended
        elif library.nva_last_error() == ERROR_THREAD:
            message = WRONG_THREAD
        else:
            message = last_error()
        self._report(call.error(message))

    def _failed(self, call: Call, error: BaseException) -> None:
        """A function of the application has raised, which the library called."""
        error = without_our_frames(error)
        if self._ended == FORKED:
            # The way to the end of the program goes through the loop, which is the
            # parent's.
            end_process(error)
        if isinstance(error, Exception):
            message = f"the function has raised {summary(error)}"
            self._report(call.error(message, error))
            return
        # SystemExit or KeyboardInterrupt, which are to end the program.
        if self._outcome is None or self._outcome.__traceback__ is None:
            self._outcome = error
        if self._collected is None:
            self.quit()

    def _leave_if_asked(self) -> None:
        """While the interface is built, raises what is to end the program and could
        not leave a function that the library has called. Later the application has
        to end in its order."""
        if self._outcome is None or self._collected is None or self._is_elsewhere:
            return
        outcome, self._outcome = self._outcome, None
        try:
            raise outcome
        finally:
            # Its traceback has this frame, which would keep both.
            del outcome

    def _shown(self, value: object) -> str:
        """A value that was refused, for the message. While the interface is built
        it is the application's own, and helps. Later it may come from the user or
        the clipboard, straight to a method that was given as a handler or through a
        state, which cannot be told apart from what the application passes."""
        return shown(value) if self._collected is not None else kind_of(value)

    def _report(self, error: Error, *, is_computed: bool = False) -> None:
        """The one place where the errors of all calls arrive. `is_computed` says
        that it comes with something that the library computes."""
        if self._ended is not None:
            show(error)
            return
        with self._lock:
            if self._collected is not None:
                self._collected.append(error)
                return
        if self._is_other_thread:
            # The handler may use states, but not on this thread.
            self._posted.post(_Report(self, error))
        elif is_computed or self._recomputing or self._is_building_row:
            self._hold(error)
        else:
            self._tell_held()
            self._tell(error)

    def _hold(self, error: Error) -> None:
        """Keeps an error until the library computes nothing any more, as the
        handler could not set a state until then, and what it made for a row would
        go with that. It gets it in the next turn, or before the next error."""
        # One that the handler makes itself would call it again and again.
        if self._on_error is None or self._is_telling:
            show(error)
            return
        self._held.append(error)
        if len(self._held) == 1:
            # If the application ends before, `_end` prints them.
            self._posted.post(_Held(self))

    def _tell_held(self) -> None:
        while self._held and not self._is_telling:
            self._tell(self._held.popleft())

    def _tell(self, error: Error) -> None:
        handler = self._on_error
        # An error that the handler makes itself is printed.
        if handler is None or self._is_telling:
            show(error)
            return
        self._is_telling = True
        try:
            handler.run(error)
        except Exception as mistake:
            show(error)
            details = describe(without_our_frames(mistake))
            tell("the handler for errors has failed:", details)
        except BaseException as end:
            self._failed(handler.call, end)
        finally:
            self._is_telling = False

    def _finish(self) -> list[Error]:
        """The interface is built. Returns the errors, and hands later ones to the
        error handler."""
        with self._lock:
            collected, self._collected = self._collected, None
        return collected or []

    def _end(self) -> None:
        """The end of `App.run`, whether the application has run or not."""
        _alive.discard(self)
        self._collected = None
        # It may hold this object, which would keep both.
        self._on_error = None
        if self._ended is not None:
            return
        self._ended = ENDED
        try:
            # Refused if it has run, as it has ended then.
            library.nva_app_destroy(self._app)
        finally:
            self._posted.drop()
            while self._held:
                show(self._held.popleft())

    def _end_of_started(self) -> None:
        """The end of an application of `App.start`, which the library tells of once
        it has released everything. There is nothing left to destroy."""
        _alive.discard(self)
        self._collected = None
        self._on_error = None
        if self._ended is None:
            self._ended = ENDED
        self._posted.drop()
        while self._held:
            show(self._held.popleft())

    def _reads(self, signal: int, message: str) -> None:
        """Reports it if the function that computes a signal reads another one, or
        records with this one, that is no input of it. It would not learn of a change.
        For a caller who has seen that there is such a function."""
        # A forked process has only copies, which do not change. A signal that
        # could not be made may be read on another thread, on which the list of
        # functions is that of another one.
        if self._ended is not None or not signal:
            return
        function = self._functions[-1]
        if function.is_told or signal in function.inputs:
            return
        function.is_told = True
        error = function.given.call.error(message)
        if error.filename is not None and error.lineno is not None:
            place = error.filename, error.lineno
            if place in self._told_at:
                return
            self._told_at.add(place)
        self._report(error)

    def _enter_recomputation(self) -> None:
        self._recomputing += 1

    def _leave_recomputation(self) -> None:
        self._recomputing -= 1


class Task:
    """A function that was posted."""

    __slots__ = ("_arguments", "_given", "_ui")

    def __init__(
        self,
        ui: UiBase,
        call: Call,
        function: Callable[..., object],
        arguments: tuple[object, ...],
    ) -> None:
        self._ui = ui
        self._given = Given(call, function)
        self._arguments = arguments

    def run(self) -> None:
        try:
            self._given.run(*self._arguments)
        except BaseException as error:
            self._ui._failed(self._given.call, error)


class _Paste:
    """A function that waits for the text on the clipboard."""

    __slots__ = ("_given", "_ui")

    def __init__(self, ui: UiBase, call: Call, function: Callable[..., object]) -> None:
        self._ui = ui
        self._given = Given(call, function)

    def run(self, text: str) -> None:
        try:
            self._given.run(text)
        except BaseException as error:
            self._ui._failed(self._given.call, error)


class _Held:
    """Tells the errors that have waited for the library."""

    __slots__ = ("_ui",)

    def __init__(self, ui: UiBase) -> None:
        self._ui = ui

    def run(self) -> None:
        self._ui._tell_held()


class _Report:
    """An error on its way to the thread of the application. If that ends before,
    it is printed."""

    __slots__ = ("_error", "_is_told", "_ui")

    def __init__(self, ui: UiBase, error: Error) -> None:
        self._ui = ui
        self._error = error
        self._is_told = False

    def __del__(self) -> None:
        if not self._is_told and self._ui._ended != FORKED:
            show(self._error)

    def run(self) -> None:
        self._is_told = True
        self._ui._tell(self._error)
