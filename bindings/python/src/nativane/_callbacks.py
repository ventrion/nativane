"""The functions that the library calls.

There is one C function for each type of callback. What it does is up to the
entry that its user data stands for: the library holds the number of the entry,
and `_held` holds the entry, until the library calls the release function, which
it does exactly once. So nothing of Python is freed while the library may still
use it, and nothing stays afterwards.

Tasks are the exception. The library gets no release function for them, as it
would call that on whatever thread has posted one that it refuses. If this is a
daemon thread and the program is ending, Python up to 3.12 ends the thread as soon
as it runs code of Python, and that must not happen inside the library: it aborts
the process. So `post` lets go of what was refused, `run_task` of what has run, and
`drop_tasks` of the rest.
"""

from __future__ import annotations

import ctypes
from collections.abc import Callable
from types import FrameType
from typing import Any, Final, Protocol

from ._abi import OK
from ._errors import edge, edges
from ._library import CALLBACK_TYPES, library


class Entry(Protocol):
    """What the library has a callback for. `run` gets what the callback gets after
    its user data, and raises nothing."""

    @property
    def run(self) -> Callable[..., Any]: ...


# By the address of the entry, as no other object has it while this one is here.
_held: Final[dict[int, Entry]] = {}
# The tasks that wait, with their application.
_tasks: Final[dict[int, tuple[int, Entry]]] = {}
_NO_RELEASE: Final = CALLBACK_TYPES["nva_release_fn"]()


def hold(entry: Entry) -> int:
    """The user data for a callback, to be passed on together with `release`."""
    number = id(entry)
    _held[number] = entry
    return number


def held() -> int:
    """How many entries the library holds, for tests."""
    return len(_held) + len(_tasks)


def post(app: int, task: Entry) -> int:
    """Has the library run a task in the next turn. It may be called on every
    thread. Returns the status."""
    number = id(task)
    _tasks[number] = app, task
    status: int = library.nva_app_post(app, run_task, number, _NO_RELEASE)
    if status != OK:
        _tasks.pop(number, None)
    return status


def drop_tasks(app: int) -> None:
    """Lets go of the tasks that an application has not run before it has ended."""
    # All at once, as other threads may still post.
    for number, (of, _task) in _tasks.copy().items():
        if of == app:
            _tasks.pop(number, None)


def _callback(type_name: str) -> Callable[[Callable[..., object]], Any]:
    def make(function: Callable[..., object]) -> Any:
        return CALLBACK_TYPES[type_name](edge(function))

    return make


@_callback("nva_release_fn")
def release(number: int) -> None:
    _held.pop(number, None)


@_callback("nva_task_fn")
def run_task(number: int) -> None:
    _app, task = _tasks[number]
    try:
        task.run()
    finally:
        _tasks.pop(number, None)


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
