"""The functions that the library calls.

There is one C function for each type of callback. What it does is up to the
entry that its user data stands for: the library holds the number of the entry,
and `_held` holds the entry, until the library calls the release function, which
it does exactly once. So nothing of Python is freed while the library may still
use it, and nothing stays afterwards.
"""

from __future__ import annotations

import ctypes
from collections.abc import Callable
from types import CodeType, FrameType
from typing import Any, Final, Protocol

from ._errors import is_ours
from ._library import CALLBACK_TYPES


class Entry(Protocol):
    """What the library has a callback for. `run` gets what the callback gets after
    its user data, and raises nothing."""

    @property
    def run(self) -> Callable[..., Any]: ...


# By the address of the entry, as no other object has it while this one is here.
_held: Final[dict[int, Entry]] = {}

_entry_points: Final[set[CodeType]] = set()


def hold(entry: Entry) -> int:
    """The user data for a callback, to be passed on together with `release`."""
    number = id(entry)
    _held[number] = entry
    return number


def held() -> int:
    """How many entries the library holds, for tests."""
    return len(_held)


def _callback(type_name: str) -> Callable[[Callable[..., object]], Any]:
    def make(function: Callable[..., object]) -> Any:
        _entry_points.add(function.__code__)
        return CALLBACK_TYPES[type_name](function)

    return make


@_callback("nva_release_fn")
def release(number: int) -> None:
    _held.pop(number, None)


# NULL, for a callback without user data.
NO_RELEASE: Final = CALLBACK_TYPES["nva_release_fn"]()


@_callback("nva_task_fn")
def run_task(number: int) -> None:
    _held[number].run()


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


def is_in_application(frame: FrameType | None) -> bool:
    """Whether an exception raised in this frame gets into code of the application.
    An entry point has nobody above it who would catch one."""
    while frame is not None and is_ours(frame):
        if frame.f_code in _entry_points:
            return False
        frame = frame.f_back
    return frame is not None
