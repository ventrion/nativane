"""What can be wrong, and how the developer is told."""

from __future__ import annotations

import os
import sys
from collections.abc import Callable, Sequence
from types import CodeType, FrameType, TracebackType
from typing import Any, Final, NoReturn, TypeVar

F = TypeVar("F", bound=Callable[..., Any])

ENDED: Final = "the application has ended"
FORKED: Final = "the application belongs to the process that this one was forked from"
WRONG_THREAD: Final = (
    "the application belongs to another thread: hand a function that does this to "
    "`ui.post`"
)
ONLY_COMPUTES: Final = (
    "nothing can be changed while a signal, a text of a row or an order is computed"
)
READ_RECORDS: Final = (
    "these records are read but are no input: name what `selected` or `map` makes of "
    "them with `combine`"
)
OTHER_APPLICATION: Final = "the signals or nodes belong to different applications"

_PACKAGE = "nativane."
_STANDARD_LIBRARY = os.path.dirname(os.path.abspath(os.__file__)) + os.sep
_SITE = tuple(
    _STANDARD_LIBRARY + name + os.sep for name in ("site-packages", "dist-packages")
)
# They run functions that they were given earlier or on another thread, so who
# calls them has not made the call.
_RUNNERS = frozenset({"asyncio", "concurrent", "multiprocessing", "threading"})


class Error(Exception):
    """A call that the application may not make, or a function of the
    application that has raised an exception.

    The methods of nodes and signals do not raise it, except ``Signal.get`` without
    a value, so that a mistake in one line does not hide those in the others, and
    does not end an application that is running. ``App.run`` raises all errors made
    while the interface is built as one ``InterfaceError``, and the handler of
    ``App.on_error`` gets the later ones. It reads like this::

        notes.py:12: Row.gap: property "gap" takes numbers >= 0, not -8

    If a function of the application has raised, such as the handler of a click,
    ``__cause__`` is the exception, with its traceback.
    """

    __module__ = "nativane"

    receiver: str
    """The type whose method it is: a widget kind, ``Ui``, ``State`` or ``Signal``."""
    method: str
    """The method. A property has the method of its name."""
    filename: str | None
    """The file with the call, or ``None`` if no code of the application has made
    it, as with ``threading.Thread(target=state.set)``."""
    lineno: int | None
    """The line of the call. For a later value of a signal, and for a handler,
    that of the call which was given the signal or the handler."""
    message: str
    """What is wrong."""

    def __init__(
        self,
        receiver: str,
        method: str,
        filename: str | None,
        lineno: int | None,
        message: str,
    ) -> None:
        super().__init__(receiver, method, filename, lineno, message)
        self.receiver = receiver
        self.method = method
        self.filename = filename
        self.lineno = lineno
        self.message = message

    def __str__(self) -> str:
        what = f"{self.receiver}.{self.method}: {self.message}"
        if self.filename is None:
            return what
        return f"{self.filename}:{self.lineno}: {what}"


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
        self._code = None
        self._position = 0
        # That of the method which was called, also if it is `App.run`.
        method_frame = sys._getframe(1)
        frame: FrameType | None = method_frame
        while frame is not None:
            code = frame.f_code
            if is_ours(frame):
                if code is _GIVEN:
                    # The application has given the method itself to the binding,
                    # as in `ui.post(label.text, "Done")`.
                    given: Call = frame.f_locals["self"].call
                    self._code, self._position = given._code, given._position
                    return
                if code in edges and frame is not method_frame:
                    return
            elif _is_of_standard_library(frame):
                if _module(frame) in _RUNNERS:
                    return
            else:
                self._code, self._position = code, frame.f_lasti
                return
            frame = frame.f_back

    def error(self, message: str, cause: BaseException | None = None) -> Error:
        filename: str | None = None
        lineno: int | None = None
        if self._code is not None:
            filename = self._code.co_filename
            for start, end, line in self._code.co_lines():
                if start <= self._position < end and line is not None:
                    lineno = line
        error = Error(self.receiver, self.method, filename, lineno, message)
        error.__cause__ = cause
        return error


class Given:
    """A function that the application has given to the binding, and the call with
    which it did."""

    __slots__ = ("_function", "call")

    def __init__(self, call: Call, function: Callable[..., object]) -> None:
        self.call = call
        self._function = function

    @property
    def function(self) -> Callable[..., object]:
        return self._function

    def run(self, *arguments: object) -> object:
        # `Call` finds its place through the frame of this method.
        return self._function(*arguments)


_GIVEN: Final = Given.run.__code__

# The code of the functions of this package that the library calls, and of
# `App.run`. Whoever is above their frames has not called what is below.
edges: Final[set[CodeType]] = set()


def edge(function: F) -> F:
    edges.add(function.__code__)
    return function


def is_ours(frame: FrameType) -> bool:
    """Whether the code that runs in a frame is that of this package."""
    name = frame.f_globals.get("__name__")
    if not isinstance(name, str):
        return False
    if name.startswith(_PACKAGE):
        return True
    while name:
        if name in _BINDINGS:
            return True
        name = name.rpartition(".")[0]
    return False


# The packages and modules of the bindings of extensions, whose frames are no more
# those of the application than those of this package are.
_BINDINGS: Final[set[str]] = set()


def add_binding(module: str) -> None:
    """Counts the whole package that the module is in, as more of the binding may be
    there, such as what is written by hand."""
    package = getattr(sys.modules.get(module), "__package__", None)
    _BINDINGS.add(package or module)


def _is_of_standard_library(frame: FrameType) -> bool:
    filename = frame.f_code.co_filename
    return filename.startswith(_STANDARD_LIBRARY) and not filename.startswith(_SITE)


def _module(frame: FrameType) -> str:
    """The name of the package or module on the top level."""
    return str(frame.f_globals.get("__name__")).partition(".")[0]


def is_in_application(frame: FrameType | None) -> bool:
    """Whether an exception raised in this frame gets into code of the application.
    An edge has nobody above it who would catch one."""
    while frame is not None and is_ours(frame):
        if frame.f_code in edges:
            return False
        frame = frame.f_back
    return frame is not None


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


def summary(error: BaseException) -> str:
    """An exception in a message."""
    name = type(error).__qualname__
    try:
        return f"{name}: {error}"
    except Exception:
        # Its `__str__` belongs to the application and may fail as well.
        return name


def end_process(error: BaseException) -> NoReturn:
    """Ends a forked process with an exception, as Python does it, but at once."""
    status = 1
    if not isinstance(error, SystemExit):
        text = describe(error)
    elif error.code is None or isinstance(error.code, int):
        status, text = (error.code or 0) & 0xFF, ""
    else:
        text = f"{error.code}\n"
    try:
        if sys.stderr is not None:
            sys.stderr.write(text)
            sys.stderr.flush()
        if sys.stdout is not None:
            sys.stdout.flush()
    finally:
        os._exit(status)
