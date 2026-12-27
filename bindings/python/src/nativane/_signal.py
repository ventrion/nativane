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
from ._callbacks import hold, release, run_recompute, run_task
from ._errors import Call, without_our_frames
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
    """The value of a signal."""

    __slots__ = ("value",)

    value: Any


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
    changed. An exception that it raises the first time leaves ``map``; later the
    signal keeps its value, and the error goes to the handler of ``App.on_error``.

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
        return f"<{type(self).__name__} {shown(self._cell.value)}>"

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
        if signal and not is_finalizing() and not self._ui._is_ended:
            release_signal(self._ui, signal)

    @property
    def signal_id(self) -> int | None:
        """The ``nva_signal`` of the C ABI, for tools and tests that work below this
        API. ``None`` if the signal could not be made, which is an error of its
        own."""
        return self._id or None

    def get(self) -> T_co:
        """The current value, also right after a state it depends on was set."""
        if self._id:
            status = library.nva_signal_refresh(self._id)
            if status not in (OK, ERROR_ENDED):
                self._ui._refused(Call(type(self).__name__, "get"))
        value: T_co = self._cell.value
        return value

    def map(self, function: Callable[[T_co], U]) -> Signal[U]:
        """A signal whose value is ``function`` of this one's."""
        return _derive(self._ui, "map", function, self)

    def combine(self, other: Signal[B], function: Callable[[T_co, B], U]) -> Signal[U]:
        """A signal whose value is ``function`` of this one's and another's, which
        has to belong to the same application."""
        if not isinstance(other, Signal):
            raise TypeError(f"`combine` takes a signal, not {shown(other)}")
        return _derive(self._ui, "combine", function, self, other)


class State(Signal[T]):
    """A signal whose value the application sets. ``Ui.state`` makes it::

        count = ui.state(0)
        ui.label().text(count.map(lambda n: f"Count: {n}"))
        ui.button().text("Reset").on_click(lambda: count.set(0))
        ui.button().text("More").on_click(lambda: count.update(lambda n: n + 1))

    It is released when nothing uses it any more, so each row of a list may have one.
    """

    __module__ = "nativane"
    __slots__ = ()

    def __init__(self, ui: UiBase, signal: int, value: T) -> None:
        cell = Cell()
        cell.value = value
        super().__init__(ui, signal, cell)

    def get(self) -> T:
        """The current value."""
        # The same as that of any signal, but only another thread has a reason to
        # ask the library, which refuses it.
        if self._ui._is_other_thread:
            return super().get()
        value: T = self._cell.value
        return value

    def set(self, value: T) -> None:
        """Changes the value. Properties follow in the next turn. The same value does
        nothing.

        An error, which changes nothing, inside a function given to ``map`` or
        ``combine``, and once the application has ended.
        """
        self._replace("set", value)

    def update(self, function: Callable[[T], T]) -> None:
        """Sets what ``function`` makes of the present value. It returns the new
        value, for example of a list::

            notes.update(lambda notes: [*notes, note])
        """
        self._replace("update", function(self._cell.value))

    def _replace(self, method: str, value: T) -> None:
        if not self._id:
            return
        # On another thread the library refuses the call, also with the same value.
        if is_same(self._cell.value, value) and not self._ui._is_other_thread:
            return
        # The library runs nothing of the application inside this call, so the
        # value may be stored after it.
        if library.nva_source_changed(self._id) == OK:
            self._cell.value = value
        else:
            self._ui._refused(Call("State", method))


def release_signal(ui: UiBase, signal: int) -> None:
    """Gives the handle of a signal up, on whatever thread its last user was."""
    if not ui._is_other_thread:
        library.nva_signal_release(signal)
        return
    # Fails only if the application has ended, and the signal with it.
    library.nva_app_post(ui._app, run_task, hold(_Release(signal)), release)


class _Release:
    __slots__ = ("_signal",)

    def __init__(self, signal: int) -> None:
        self._signal = signal

    def run(self) -> None:
        library.nva_signal_release(self._signal)


class _Recomputation:
    """Computes the value of a derived signal."""

    __slots__ = ("_call", "_function", "_inputs", "_ui", "failure", "has_run", "output")

    def __init__(
        self,
        ui: UiBase,
        call: Call,
        function: Callable[..., object],
        inputs: list[Cell],
    ) -> None:
        self._ui = ui
        self._call = call
        self._function = function
        self._inputs = inputs
        self.output = Cell()
        self.has_run = False
        self.failure: BaseException | None = None

    def compute(self) -> object:
        return self._function(*[cell.value for cell in self._inputs])

    def run(self) -> int:
        is_first, self.has_run = not self.has_run, True
        self._ui._enter_recomputation()
        try:
            value = self.compute()
            if not is_first and is_same(self.output.value, value):
                return 0
            self.output.value = value
            return 1
        except BaseException as error:
            if is_first:
                # For the caller of `map`, who is waiting for this.
                self.failure = error
            else:
                self._ui._failed(self._call, error)
            return 0
        finally:
            self._ui._leave_recomputation()


def _derive(
    ui: UiBase, method: str, function: Callable[..., U], *inputs: Signal[Any]
) -> Signal[U]:
    call = Call("Signal", method)
    recomputation = _Recomputation(ui, call, function, [s._cell for s in inputs])
    # A signal that could not be made never changes.
    ids = [signal._id for signal in inputs if signal._id]
    made = library.nva_derived_new(
        ui._app,
        (ctypes.c_uint64 * len(ids))(*ids),
        len(ids),
        run_recompute,
        hold(recomputation),
        release,
    )
    failure = recomputation.failure
    if failure is not None:
        recomputation.failure = None
        if made:
            library.nva_signal_release(made)
        try:
            raise without_our_frames(failure)
        finally:
            # Its traceback has this frame, which would keep both.
            del failure
    if not made:
        # The error of an input that could not be made was reported already.
        if len(ids) == len(inputs):
            ui._refused(call)
        if not recomputation.has_run:
            recomputation.output.value = recomputation.compute()
    return Signal(ui, made, recomputation.output)
