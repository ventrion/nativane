"""Signals with values. The library orders the updates, and the values live here.

Who holds what, so that nothing keeps itself through the library, where the
garbage collector sees nothing (ADR 0012):

- a `Cell` holds the value, and nothing else;
- the `Signal` that the application has holds the cell and the number of the
  signal, which it releases when it goes;
- a callback holds the cells with the values that it reads and writes, never a
  `Signal`.
"""

from __future__ import annotations

import ctypes
import sys
from collections.abc import Callable
from typing import TYPE_CHECKING, Any, Generic, NoReturn, TypeVar

from ._abi import ERROR_ENDED, OK
from ._callbacks import hold, release, run_recompute
from ._errors import ONLY_COMPUTES, WRONG_THREAD, Call, Given, without_our_frames
from ._library import library
from ._values import shown

if TYPE_CHECKING:
    from ._ui import UiBase

T = TypeVar("T")
T_co = TypeVar("T_co", covariant=True)
B = TypeVar("B")
U = TypeVar("U")

# Values of these types cannot change without being replaced.
_CONSTANT = frozenset({bool, int, float, complex, str, bytes, type(None)})


class Cell:
    """The value of a signal. It has none if it could not be computed."""

    __slots__ = ("value", "version")

    value: Any
    # Counts the values that have replaced the first one, also one that is the same
    # object with other contents.
    version: int

    def __init__(self) -> None:
        self.version = 0

    @property
    def has_value(self) -> bool:
        return hasattr(self, "value")


def is_same(old: object, new: object) -> bool:
    """Whether a new value leaves things as they are. When in doubt it does not."""
    if old is new:
        # The application may have changed a list or an object in place.
        return type(old) in _CONSTANT
    # 1 == True == 1.0, but they are not shown alike.
    if type(old) is not type(new):
        return False
    try:
        return bool(old == new)
    except Exception:
        # Such as an array, whose comparison is an array.
        return False


class Signal(Generic[T_co]):
    """A value that changes over time, to be read and given to properties: a
    ``State``, or what ``map`` and ``combine`` derive from one::

        name = ui.state("")
        is_valid = name.map(lambda name: name != "")
        ui.button().text("Save").enabled(is_valid).on_click(save)

    A function given to ``map`` or ``combine`` computes a value from those it is
    given, and changes nothing. It runs at once, and again when one of them has
    changed, and only then. So it is an error if it reads another state, signal or
    records with ``get``: the signal would keep an old value. Name each with
    ``combine``::

        share = amount.combine(people, each).combine(tip, with_tip)

    An exception that it raises the first time leaves ``map``; later the
    signal keeps its value, and the error goes to the handler of ``App.on_error``.

    On another thread than that of the application, ``map`` and ``combine`` are
    errors that run no function. They and those that were given something else than a
    function give a signal without a value, which leaves properties as they are.

    A value counts as changed unless it equals the old one and has the same type. A
    list or another object that can be changed in place always counts as changed
    when it is set again, as nobody knows whether it was.

    A signal lives as long as a handle, another signal or a property needs it. A
    handle does not keep the application alive, and once that has ended, ``get``
    returns the last value.
    """

    __module__ = "nativane"
    __slots__ = ("__weakref__", "_cell", "_id", "_ui")

    _ui: UiBase
    # 0 if it could not be made. That was reported, so whatever is done with it is
    # not.
    _id: int
    _cell: Cell

    def __init__(self, ui: UiBase, signal: int, cell: Cell) -> None:
        self._ui = ui
        self._id = signal
        self._cell = cell

    def __repr__(self) -> str:
        name = type(self).__name__
        # On another thread the value may be changing.
        if self._ui._is_elsewhere or not self._cell.has_value:
            return f"<{name}>"
        return f"<{name} {shown(self._cell.value)}>"

    def __bool__(self) -> NoReturn:
        raise TypeError(
            "a signal is neither true nor false: use its value, with `get()`, or make "
            "another signal, with `map` or `combine`"
        )

    def __del__(
        self,
        # The names of a module may be gone when the interpreter ends.
        is_finalizing: Callable[[], bool] = sys.is_finalizing,
    ) -> None:
        # Not there if `__init__` was not reached.
        signal = getattr(self, "_id", 0)
        if signal and not is_finalizing() and self._ui._ended is None:
            release_signal(self._ui, signal)

    @property
    def signal_id(self) -> int | None:
        """The ``nva_signal`` of the C ABI, for tools and tests that work below this
        API. ``None`` if the signal could not be made, which is an error of its
        own."""
        return self._id or None

    def get(self) -> T_co:
        """The current value, also right after a state it depends on was set.

        In a function that computes another signal it is an error, unless this one
        is an input of that. On another thread than that of the application it is one
        too, and what comes back may be out of date: post a function that reads the
        value. Raises the ``Error`` if the signal has no value, as it could not be
        computed.
        """
        ui = self._ui
        if self._id and ui._is_elsewhere:
            ui._report(Call(type(self).__name__, "get").error(WRONG_THREAD))
        else:
            if ui._functions:
                ui._reads(self._id, _no_input("signal"))
            if self._refresh() not in (OK, ERROR_ENDED):
                ui._refused(Call(type(self).__name__, "get"))
        ui._leave_if_asked()
        if not self._cell.has_value:
            message = "there is no value, as the signal could not be computed"
            raise Call(type(self).__name__, "get").error(message)
        value: T_co = self._cell.value
        return value

    def _refresh(self) -> int:
        """Brings the value up to date. Returns the status."""
        if not self._id or self._ui._ended is not None:
            return OK
        status: int = library.nva_signal_refresh(self._id)
        return status

    def map(self, function: Callable[[T_co], U]) -> Signal[U]:
        """A signal whose value is ``function`` of this one's."""
        return derive(self._ui, "Signal", "map", function, self)

    def combine(self, other: Signal[B], function: Callable[[T_co, B], U]) -> Signal[U]:
        """A signal whose value is ``function`` of this one's and another's, which
        has to belong to the same application."""
        if not isinstance(other, Signal):
            if not self._ui._is_out_of_reach("Signal", "combine"):
                message = f"takes a signal, not {self._ui._shown(other)}"
                self._ui._report(Call("Signal", "combine").error(message))
            return Signal(self._ui, 0, Cell())
        return derive(self._ui, "Signal", "combine", function, self, other)


class State(Signal[T]):
    """A signal whose value the application sets. ``Ui.state`` makes it::

        count = ui.state(0)
        ui.label().text(count.map(lambda n: f"Count: {n}"))
        ui.button().text("Reset").on_click(lambda: count.set(0))
        ui.button().text("More").on_click(lambda: count.update(lambda n: n + 1))

    It is released when nothing uses it any more. The function that builds a row of a
    ``List`` cannot make one, but gets a signal with the record.
    """

    __module__ = "nativane"
    __slots__ = ()

    def __init__(self, ui: UiBase, signal: int, value: T) -> None:
        cell = Cell()
        cell.value = value
        super().__init__(ui, signal, cell)

    def get(self) -> T:
        """The current value."""
        # The same as that of any signal, but there is no reason to ask the
        # library.
        ui = self._ui
        if ui._is_elsewhere:
            return super().get()
        if ui._functions:
            ui._reads(self._id, _no_input("state"))
        value: T = self._cell.value
        return value

    def set(self, value: T) -> None:
        """Changes the value. Properties follow in the next turn. The same value does
        nothing.

        An error, which changes nothing, inside a function given to ``map`` or
        ``combine``, on another thread than that of the application, and once that
        has ended.
        """
        if self._is_open("set"):
            self._replace("set", value)

    def update(self, function: Callable[[T], T]) -> None:
        """Sets what ``function`` makes of the present value. It returns the new
        value, for example of a list::

            notes.update(lambda notes: [*notes, note])

        An exception that the function raises leaves ``update``. The function does
        not run where ``set`` is an error, except inside one given to ``map``.
        """
        if not self._is_open("update"):
            return
        if not callable(function):
            message = f"takes a function, not {self._ui._shown(function)}"
            self._ui._report(Call("State", "update").error(message))
            return
        try:
            value = function(self._cell.value)
        except TypeError as error:
            if takes(function, 1, error):
                raise
            message = f"takes a function with one parameter: {error}"
            wrong = Call("State", "update").error(message, error.with_traceback(None))
            self._ui._report(wrong)
            return
        self._replace("update", value)

    def _is_open(self, method: str) -> bool:
        """Whether the value can be changed here. Reports the error if not, unless
        the state could not be made, which was reported."""
        return self._id != 0 and not self._ui._is_out_of_reach("State", method)

    def _replace(self, method: str, value: T) -> None:
        if is_same(self._cell.value, value):
            return
        if self._ui._recomputing:
            # The library knows only of its own callbacks, and not of the functions
            # that make a key or an order of records.
            self._ui._report(Call("State", method).error(ONLY_COMPUTES))
            return
        # The library runs nothing of the application inside this call, so the
        # value may be stored after it.
        if library.nva_source_changed(self._id) == OK:
            self._cell.value = value
            self._cell.version += 1
        else:
            self._ui._refused(Call("State", method))


def _no_input(what: str) -> str:
    return f"this {what} is read but is no input: name it with `combine`"


def release_signal(ui: UiBase, signal: int) -> None:
    """Gives the handle of a signal up, on whatever thread its last user was."""
    if not ui._is_other_thread:
        library.nva_signal_release(signal)
        return
    # Fails only if the application has ended, and the signal with it.
    ui._posted.post(_Release(signal))


class _Release:
    __slots__ = ("_signal",)

    def __init__(self, signal: int) -> None:
        self._signal = signal

    def run(self) -> None:
        library.nva_signal_release(self._signal)


class Recomputation:
    """Computes the value of a derived signal."""

    __slots__ = (
        "_cells",
        "_is_same",
        "_ui",
        "failure",
        "given",
        "has_run",
        "inputs",
        "is_told",
        "output",
    )

    def __init__(
        self,
        ui: UiBase,
        given: Given,
        inputs: tuple[Signal[Any], ...],
        is_same: Callable[[Any, Any], bool],
    ) -> None:
        self._ui = ui
        self.given = given
        self._cells = [signal._cell for signal in inputs]
        self.inputs = [signal._id for signal in inputs]
        self._is_same = is_same
        self.is_told = False
        """Whether the function has read something that is no input."""
        self.output = Cell()
        self.has_run = False
        """Whether it has come to an end once, with or without a value."""
        self.failure: BaseException | None = None
        """What the function has raised the first time."""

    def run(self) -> int:
        """Returns whether the value has changed."""
        functions = self._ui._functions
        depth = len(functions)
        self._ui._enter_recomputation()
        try:
            if not all(cell.has_value for cell in self._cells):
                return 0
            # After the end nothing changes, so nothing gets out of date, and any
            # thread may compute.
            if self._ui._ended is None:
                functions.append(self)
            value = self.given.run(*[cell.value for cell in self._cells])
            del functions[depth:]
            if self.has_run and self._is_same(self.output.value, value):
                return 0
            self.output.value = value
            self.output.version += 1
            return 1
        except BaseException as error:
            if self.has_run:
                self._ui._failed(self.given.call, error)
            else:
                # For the caller of `map`, who is waiting for this.
                self.failure = error
            return 0
        finally:
            self.has_run = True
            del functions[depth:]
            self._ui._leave_recomputation()


def derive(
    ui: UiBase,
    receiver: str,
    method: str,
    function: Callable[..., U],
    *inputs: Signal[Any],
    is_same: Callable[[Any, Any], bool] = is_same,
) -> Signal[U]:
    call = Call(receiver, method)
    # The error of an input that could not be made was reported already. Such a
    # signal never changes.
    ids = [signal._id for signal in inputs if signal._id]
    is_reported = len(ids) < len(inputs)
    computation = Recomputation(ui, Given(call, function), inputs, is_same)
    none: Signal[U] = Signal(ui, 0, computation.output)
    if any(signal._ui._is_elsewhere for signal in inputs):
        # The values may be changing, and no function of the application runs here.
        if not is_reported:
            ui._report(call.error(WRONG_THREAD))
        return none
    if not callable(function):
        ui._report(call.error(f"takes a function, not {ui._shown(function)}"))
        return none
    made = 0
    if ui._ended is None:
        made = library.nva_derived_new(
            ui._app,
            (ctypes.c_uint64 * len(ids))(*ids),
            len(ids),
            run_recompute,
            hold(computation),
            release,
        )
    if not made:
        if not is_reported:
            ui._refused(call)
        if not computation.has_run:
            # It gets the value that it would have now.
            for signal in inputs:
                signal._refresh()
            computation.run()
    failure, computation.failure = computation.failure, None
    if failure is None:
        ui._leave_if_asked()
        if not computation.has_run:
            # An exception of a handler for a signal of the operating system has
            # come before the function, and `App.run` is going to raise it.
            failure = ui._outcome
    if failure is None and computation.has_run:
        return Signal(ui, made, computation.output)
    if made:
        library.nva_signal_release(made)
    if failure is None:
        return none
    try:
        if not takes(function, len(inputs), failure):
            message = f"takes a function with a parameter for each value: {failure}"
            ui._report(call.error(message, failure.with_traceback(None)))
            return none
        raise without_our_frames(failure)
    finally:
        # Its traceback has this frame, which would keep both.
        del failure


def takes(function: Callable[..., object], count: int, error: BaseException) -> bool:
    """Whether a function that has raised this can be called with so many
    arguments. Otherwise it is the wrong one, which is an error of the call."""
    if not isinstance(error, TypeError):
        return True
    # Imported here, as it takes longer than the rest of this package.
    import inspect

    try:
        signature = inspect.signature(function)
    except (TypeError, ValueError):
        # Some functions written in C do not tell.
        return True
    try:
        signature.bind(*[None] * count)
    except TypeError:
        return False
    return True
