"""The functions that the library calls.

There is one C function for each type of callback. What it does is up to the
entry that its user data stands for: the library holds the number of the entry,
and `_held` holds the entry, until the library calls the release function, which
it does exactly once. So nothing of Python is freed while the library may still
use it, and nothing stays afterwards.

What is posted does not become a task of the library each: it waits here, and one
task runs what waits. Each call of a function of Python from the library has to get
the GIL back, which takes up to 5 ms next to a thread that computes, so with a task
each an application would get few of them done. The library cannot see into this one
task, so its two rules for posted work are here as well: a turn has 8 ms for it, and
none of it runs after `quit`. Nor does the library bring the signals up to date between
two that the one task runs, so it ends after one that needs that before what follows.

The library gets no release function for this task, as it would call that on
whatever thread has posted one that it refuses. If this is a daemon thread and the
program is ending, Python up to 3.12 ends the thread as soon as it runs code of
Python, and that must not happen inside the library: it aborts the process. So what
waits is let go of when it has run, or else when the application ends.
"""

from __future__ import annotations

import ctypes
import itertools
import time
from collections import deque
from collections.abc import Callable, Sequence
from itertools import starmap
from threading import RLock
from types import FrameType
from typing import Any, Final, Protocol

from ._abi import ERROR_ENDED, OK
from ._errors import edge, edges
from ._library import CALLBACK_TYPES, library


class Entry(Protocol):
    """What the library has a callback for. `run` gets what the callback gets after
    its user data, and raises nothing."""

    @property
    def run(self) -> Callable[..., Any]: ...


class Keyed(Protocol):
    """What the library has the three callbacks for the records of a Table or a List
    for. Besides these, that of a Table has `cells` and that of a List `row`."""

    def keys(self, first: int, count: int, out: int) -> None: ...
    def find(self, keys: list[bytes]) -> list[int]: ...


class Told(Protocol):
    """What the library of an extension has the number of."""

    def post(self, arguments: tuple[Any, ...]) -> None: ...


# An `Entry`, `Keyed` or `Told`, by its address, as no other object has it while this
# one is here.
_held: Final[dict[int, Any]] = {}
_TEXTS: Final = ctypes.POINTER(ctypes.c_char_p)
_NO_RELEASE: Final = CALLBACK_TYPES["nva_release_fn"]()


def hold(entry: Entry | Keyed | Told) -> int:
    """The user data for a callback, to be passed on together with `release`."""
    number = id(entry)
    _held[number] = entry
    return number


def is_held(entry: object) -> bool:
    """Whether the library has it, and so has not released it."""
    return _held.get(id(entry)) is entry


def held() -> int:
    """How many entries the library holds and how many tasks wait, for tests."""
    return len(_held) + sum(len(queue) for queue in _queues.copy())


# How long a queue may run in one turn, in seconds: `POST_BUDGET` of the library.
_BUDGET: Final = 0.008
# With more than this waiting, threads post faster than the application runs it.
_LONG: Final = 1000
# How many posts there are then for each that gives way.
_EACH: Final = 64

# Those of the applications that have not ended.
_queues: Final[set[Queue]] = set()
# A number for each run of a queue that the library is asked for, as its user data.
_runs: Final = itertools.count(1)
# Held while a queue asks the library for a turn. It is one for all, as a `__del__`
# that runs then may post to another application.
_lock = RLock()
# Renewed by each release. An application releases all at its end, and refuses a post
# from then on. So after a release `post` asks the library again, even if a queue has
# its turn already, and learns of the end.
_releases = object()
# In a forked process: what was waiting in the parent, which is neither run nor
# released here.
_of_parent: Final[list[object]] = []


class Queue:
    """What was posted to an application and waits, in the order of the calls. It may
    be added to on every thread; the deque needs no lock for that, so a `__del__` may
    do it at any moment."""

    __slots__ = (
        "_asked",
        "_is_closed",
        "_is_quitting",
        "_must_settle",
        "_waiting",
        "app",
        "due",
    )

    def __init__(self) -> None:
        # The application, 0 until the library has made it.
        self.app = 0
        self._waiting: deque[Entry] = deque()
        # None until the library is asked to run what waits, then `_releases` as it
        # was when it was last asked about the application.
        self._asked: object = None
        # The number of the run that is to take all that waits. Another one that
        # the library still has is without effect.
        self.due = 0
        self._is_closed = False
        self._is_quitting = False
        # What has just run needs the library's turn before what waits may run.
        self._must_settle = False
        _queues.add(self)

    def __len__(self) -> int:
        return len(self._waiting)

    def post(self, task: Entry) -> int:
        """Has a task run in the next turn. Returns the status."""
        self._waiting.append(task)
        # After adding: then `drop` has removed it, or this sees that it has run.
        if self._is_closed:
            self._waiting.clear()
            return ERROR_ENDED
        # Also in this order: then the turn that was asked for takes it, or this
        # sees that there is none.
        return OK if self._asked is _releases else self._ask()

    def is_behind(self) -> bool:
        """Whether a thread that has posted should give way, so that the one of the
        application gets the GIL. It is not at each post, as that takes a while."""
        length = len(self._waiting)
        return length > _LONG and length % _EACH == 0

    def quit(self) -> None:
        """The application has been told to quit: what waits does not run any more."""
        self._is_quitting = True

    def settle_first(self) -> None:
        """What waits is not run until the library has settled all that the task
        that runs now has caused."""
        self._must_settle = True

    def run(self) -> None:
        """Runs what is waiting now, for as long as a turn has time for it and no
        task has to be settled. The rest and what comes meanwhile have the next
        turn."""
        with _lock:
            self._asked, self.due = None, 0
        end = time.perf_counter() + _BUDGET
        # A task outside of a run may have said so.
        self._must_settle = False
        try:
            for _ in range(len(self._waiting)):
                # A forked process has another queue, which is empty.
                if self._is_quitting or not self._waiting:
                    break
                self._waiting.popleft().run()
                if self._must_settle or time.perf_counter() >= end:
                    break
        finally:
            # Also if a handler for a signal has raised. What was posted meanwhile
            # may have asked already.
            if self._waiting and self._asked is None:
                self._ask()

    def recover(self) -> None:
        """A handler for a signal has raised on the way of a callback. If that was
        a run of the queue, before it began, no other would be asked for."""
        with _lock:
            self._asked = None
        if self._waiting:
            self._ask()

    def drop(self) -> None:
        """Lets go of what has not run before the application has ended."""
        self._is_closed = True
        _queues.discard(self)
        self._waiting.clear()

    def leave_to_parent(self) -> None:
        self._is_closed = True
        _of_parent.append(self._waiting)
        self._waiting = deque()

    def _ask(self) -> int:
        """Has the library run the queue in its next turn, if it has not been asked
        to, and says if it still can."""
        status: int = OK
        with _lock:
            releases = _releases
            if self._asked is not releases:
                # A second run would take what was posted during the first, and ask
                # for more of them.
                number = next(_runs) if self._asked is None else 0
                task = run_task if number else run_nothing
                status = library.nva_app_post(self.app, task, number, _NO_RELEASE)
                if status == OK:
                    self._asked = releases
                    self.due = number or self.due
        return status


def leave_queues_to_parent() -> None:
    """For a process that was just forked."""
    global _lock
    # Another thread of the parent may have held it.
    _lock = RLock()
    for queue in _queues:
        queue.leave_to_parent()
    _queues.clear()


def _callback(type_name: str) -> Callable[[Callable[..., object]], Any]:
    def make(function: Callable[..., object]) -> Any:
        return CALLBACK_TYPES[type_name](edge(function))

    return make


@_callback("nva_release_fn")
def release(number: int) -> None:
    global _releases
    # Its `__del__` may post, so it goes only when this function returns.
    _entry = _held.pop(number, None)
    _releases = object()


@_callback("nva_task_fn")
def run_task(number: int) -> None:
    # Under the lock, as the thread that has asked for this may not have noted it.
    with _lock:
        # A copy, as applications on other threads come and go.
        due = [queue for queue in _queues.copy() if queue.due == number]
    for queue in due:
        queue.run()


@_callback("nva_task_fn")
def run_nothing(_nothing: int) -> None:
    pass


@_callback("nva_task_fn")
def run_effect(number: int) -> None:
    _held[number].run()


@_callback("nva_event_fn")
def run_event(number: int, _node: int) -> None:
    _held[number].run()


@_callback("nva_string_event_fn")
def run_string_event(number: int, _node: int, start: int, length: int) -> None:
    # Always UTF-8.
    _held[number].run(ctypes.string_at(start, length).decode())


@_callback("nva_text_fn")
def run_text(number: int, start: int, length: int) -> None:
    _held[number].run(ctypes.string_at(start, length).decode())


@_callback("nva_strings_event_fn")
def run_strings_event(
    number: int, _node: int, starts: Any, lengths: Sequence[int], count: int
) -> None:
    _held[number].run(list(map(bytes.decode, read_texts(starts, lengths, count))))


@_callback("nva_cells_fn")
def run_cells(number: int, first: int, count: int, columns: int, out: int) -> None:
    _held[number].cells(first, count, columns, out)


@_callback("nva_list_row_fn")
def run_row(number: int, index: int, record: int, list_: int) -> None:
    _held[number].row(index, record, list_)


@_callback("nva_keys_fn")
def run_keys(number: int, first: int, count: int, out: int) -> None:
    _held[number].keys(first, count, out)


@_callback("nva_find_fn")
def run_find(
    number: int, starts: Any, lengths: Sequence[int], count: int, places: Any
) -> None:
    if count:
        found = _held[number].find(read_texts(starts, lengths, count))
        (ctypes.c_int64 * count).from_address(ctypes.addressof(places.contents))[:] = (
            found
        )


def read_texts(starts: Any, lengths: Any, count: int) -> list[bytes]:
    """The texts of a list, always UTF-8. There may be as many as a Table has records,
    so nothing here is done for each one in Python."""
    if not count:
        return []
    texts: list[bytes] = ctypes.cast(starts, _TEXTS)[:count]
    sizes = lengths[:count]
    if list(map(len, texts)) == sizes:
        return texts
    # A NUL within one ends it there for `c_char_p`.
    return list(starmap(ctypes.string_at, zip(starts[:count], sizes, strict=True)))


@_callback("nva_bool_event_fn")
def run_bool_event(number: int, _node: int, value: int) -> None:
    _held[number].run(value != 0)


@_callback("nva_f64_event_fn")
def run_f64_event(number: int, _node: int, value: float) -> None:
    _held[number].run(value)


@_callback("nva_value_fn")
def run_value(number: int, out: int) -> None:
    _held[number].run(out)


@_callback("nva_parts_fn")
def run_parts(number: int, out: int) -> None:
    _held[number].run(out)


@_callback("nva_recompute_fn")
def run_recompute(number: int) -> object:
    return _held[number].run()


@_callback("nva_error_fn")
def run_error(number: int, status: int, is_returned: int) -> None:
    _held[number].run(status, is_returned != 0)


@_callback("nva_release_fn")
def release_owner(number: int) -> None:
    """For an entry that has to hear of its end."""
    global _releases
    entry = _held.pop(number, None)
    _releases = object()
    if entry is not None:
        entry.release()


def drop(entry: object) -> None:
    """Lets go of an entry whose number the library of an extension has had, which
    releases nothing itself."""
    _held.pop(id(entry), None)


def _foreign(*parameters: Any) -> Callable[[Callable[..., object]], Any]:
    """A function that the library of an extension calls, with the number first."""

    def make(function: Callable[..., object]) -> Any:
        kind = ctypes.CFUNCTYPE(None, ctypes.c_void_p, *parameters)
        return kind(edge(function))

    return make


@_foreign()
def run_foreign(number: int) -> None:
    _held[number].post(())


@_foreign(ctypes.c_int32)
def run_foreign_i32(number: int, value: int) -> None:
    _held[number].post((value,))


@_foreign(ctypes.c_double)
def run_foreign_f64(number: int, value: float) -> None:
    _held[number].post((value,))


@_foreign(ctypes.c_void_p, ctypes.c_size_t)
def run_foreign_string(number: int, start: int, length: int) -> None:
    # Copied, as it is valid only now.
    _held[number].post((ctypes.string_at(start, length), length))


def is_in_callback(frame: FrameType | None) -> bool:
    """Whether the library has called the code that runs in this frame."""
    while frame is not None:
        if frame.f_code in _entry_points:
            return True
        frame = frame.f_back
    return False


_entry_points: Final = frozenset(edges)
