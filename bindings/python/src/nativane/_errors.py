"""What can be wrong, and how the developer is told."""

from __future__ import annotations

import sys
from collections.abc import Sequence
from types import CodeType, FrameType, TracebackType
from typing import Any

_PACKAGE = "nativane."


class Error(Exception):
    """A call that the application may not make, or a function of the
    application that has raised an exception.

    The methods of nodes and signals do not raise it, so that a mistake in one
    line does not hide those in the others, and does not end an application that
    is running. ``App.run`` raises all errors made while the interface is built
    as one ``InterfaceError``, and the handler of ``App.on_error`` gets the later
    ones. It reads like this::

        notes.py:12: Row.gap: property "gap" takes numbers >= 0, not -8

    If a function of the application has raised, such as the handler of a click,
    ``__cause__`` is the exception, with its traceback.
    """

    __module__ = "nativane"

    receiver: str
    """The type whose method it is: a widget kind, ``Ui``, ``State`` or ``Signal``."""
    method: str
    """The method. A property has the method of its name."""
    filename: str
    """The file with the call."""
    lineno: int
    """The line of the call. For a later value of a signal, and for a handler,
    that of the call which was given the signal or the handler."""
    message: str
    """What is wrong."""

    def __init__(
        self, receiver: str, method: str, filename: str, lineno: int, message: str
    ) -> None:
        super().__init__(receiver, method, filename, lineno, message)
        self.receiver = receiver
        self.method = method
        self.filename = filename
        self.lineno = lineno
        self.message = message

    def __str__(self) -> str:
        place = f"{self.filename}:{self.lineno}"
        return f"{place}: {self.receiver}.{self.method}: {self.message}"


class RunError(Exception):
    """An application that did not start, or that has not run well."""

    __module__ = "nativane"


class InterfaceError(ExceptionGroup[Exception], RunError):
    """The function that builds the interface has made wrong calls, so nothing
    was shown.

    ``exceptions`` has an ``Error`` for each, in their order, and after them the
    exception that the function has raised, if it has.
    """

    __module__ = "nativane"

    def derive(self, excs: Sequence[Any], /) -> InterfaceError:  # type: ignore[override]
        return InterfaceError(self.message, excs)


class Call:
    """A call under way, to name in its errors. It keeps the place of the call
    and not the frame, which would keep all variables of the caller."""

    __slots__ = ("_code", "_position", "method", "receiver")

    receiver: str
    method: str
    _code: CodeType | None
    _position: int

    def __init__(self, receiver: str, method: str) -> None:
        self.receiver = receiver
        self.method = method
        frame: FrameType | None = sys._getframe(1)
        while frame is not None and is_ours(frame):
            frame = frame.f_back
        self._code = None if frame is None else frame.f_code
        self._position = 0 if frame is None else frame.f_lasti

    def error(self, message: str, cause: BaseException | None = None) -> Error:
        filename, lineno = "<unknown>", 0
        if self._code is not None:
            filename = self._code.co_filename
            for start, end, line in self._code.co_lines():
                if start <= self._position < end and line is not None:
                    lineno = line
        error = Error(self.receiver, self.method, filename, lineno, message)
        error.__cause__ = cause
        return error


def is_ours(frame: FrameType) -> bool:
    """Whether the code that runs in a frame is that of this package."""
    name = frame.f_globals.get("__name__")
    return isinstance(name, str) and name.startswith(_PACKAGE)


def without_our_frames(error: BaseException) -> BaseException:
    """Has the traceback of an exception begin in the application, and returns the
    same exception."""
    traceback: TracebackType | None = error.__traceback__
    while traceback is not None and is_ours(traceback.tb_frame):
        traceback = traceback.tb_next
    # All of it is ours if the application was not even reached, for example with
    # the wrong number of arguments.
    return error if traceback is None else error.with_traceback(traceback)


def show(error: BaseException) -> None:
    """Prints an error, for one that nobody handles."""
    cause = error.__cause__
    tell(str(error), "" if cause is None else describe(cause))


def tell(message: str, details: str = "") -> None:
    """Prints something for the developer."""
    if sys.stderr is None:
        # A program without a console on Windows.
        return
    try:
        sys.stderr.write(f"nativane: {message}\n{details}")
        sys.stderr.flush()
    except (OSError, ValueError):
        # Closed. There is nobody left to tell.
        pass


def describe(error: BaseException) -> str:
    """An exception with its traceback."""
    # Imported here, as it takes longer than the rest of this package.
    import traceback

    return "".join(traceback.format_exception(error))
