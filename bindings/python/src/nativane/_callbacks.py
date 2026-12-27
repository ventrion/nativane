"""The functions that the library calls.

There is one C function for each type of callback. What it does is up to the
entry that its user data stands for: the library holds the number of the entry,
and `_held` holds the entry, until the library calls the release function, which
it does exactly once. So nothing of Python is freed while the library may still
use it, and nothing stays afterwards.

What is posted does not become a task of the library each: it waits here, and one
task runs all that waits. Each call of a function of Python from the library has to
get the GIL back, so with a task each, threads that post without a pause would post
faster than the application works them off, and it would not get to `quit` or to
events any more.

The library gets no release function for this task, as it would call that on
whatever thread has posted one that it refuses. If this is a daemon thread and the
program is ending, Python up to 3.12 ends the thread as soon as it runs code of
Python, and that must not happen inside the library: it aborts the process. So what
waits is let go of when it has run, or else when the application ends.
"""

from __future__ import annotations

import ctypes
import itertools
from collections import deque
from collections.abc import Callable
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


# By the address of the entry, as no other object has it while this one is here.
_held: Final[dict[int, Entry]] = {}
_NO_RELEASE: Final = CALLBACK_TYPES["nva_release_fn"]()


def hold(entry: Entry) -> int:
    """The user data for a callback, to be passed on together with `release`."""
    number = id(entry)
    _held[number] = entry
    return number


def held() -> int:
    """How many entries the library holds and how many tasks wait, for tests."""
    waiting = [task for queue in _queues.copy() for task in queue.waiting()]
    return len(_held) + sum(not isinstance(task, _Mark) for task in waiting)


class _Mark:
    """Not a task, but where a run of a queue ends."""

    __slots__ = ()


# A queue that is longer than this grows faster than it is run.
_LONG: Final = 1000
# How many posts to a long queue there are for each that gives way.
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

    __slots__ = ("_asked", "_is_closed", "_waiting", "app", "due")

    def __init__(self) -> None:
        # The application, 0 until the library has made it.
        self.app = 0
        self._waiting: deque[Entry | _Mark] = deque()
        # None until the library is asked to run what waits, then `_releases` as it
        # was when it was last asked about the application.
        self._asked: object = None
        # The number of the run that is to take all that waits. Another one that
        # the library still has is without effect.
        self.due = 0
        self._is_closed = False
        _queues.add(self)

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
        application catches up. It is not at each post, as that takes a while."""
        length = len(self._waiting)
        return length > _LONG and length % _EACH == 0

    def run(self) -> None:
        """Runs what is waiting now. What comes meanwhile has a turn of its own, so
        that events and `quit` get theirs."""
        with _lock:
            self._asked, self.due = None, 0
        end = _Mark()
        self._waiting.append(end)
        is_done = False
        try:
            # A forked process has another queue, which is empty.
            while self._waiting:
                task = self._waiting.popleft()
                if task is end:
                    is_done = True
                    break
                # Not one that was left by a run that did not get to its end.
                if not isinstance(task, _Mark):
                    task.run()
        finally:
            # A handler for a signal has raised: the rest has the next turn.
            if not is_done and self._waiting:
                self._ask()

    def recover(self) -> None:
        """A handler for a signal has raised on the way of a callback. If that was
        a run of the queue, before it began, no other would be asked for."""
        with _lock:
            self._asked = None
        if self._waiting:
            self._ask()

    def waiting(self) -> list[Entry | _Mark]:
        return list(self._waiting.copy())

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


@_callback("nva_event_fn")
def run_event(number: int, _node: int) -> None:
    _held[number].run()


@_callback("nva_string_event_fn")
def run_string_event(number: int, _node: int, start: int, length: int) -> None:
    # Always UTF-8.
    _held[number].run(ctypes.string_at(start, length).decode())


@_callback("nva_bool_event_fn")
def run_bool_event(number: int, _node: int, value: int) -> None:
    _held[number].run(value != 0)


@_callback("nva_value_fn")
def run_value(number: int, out: int) -> None:
    _held[number].run(out)


@_callback("nva_recompute_fn")
def run_recompute(number: int) -> object:
    return _held[number].run()


@_callback("nva_error_fn")
def run_error(number: int, status: int, is_returned: int) -> None:
    _held[number].run(status, is_returned != 0)


def is_in_callback(frame: FrameType | None) -> bool:
    """Whether the library has called the code that runs in this frame."""
    while frame is not None:
        if frame.f_code in _entry_points:
            return True
        frame = frame.f_back
    return False


_entry_points: Final = frozenset(edges)
