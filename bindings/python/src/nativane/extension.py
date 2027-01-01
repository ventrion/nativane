"""What the binding of an extension is made with: a library of its own in C that makes a
widget, whose handle is a class of its own and is used like those of Nativane.

``nativane-bindgen`` writes such a binding from the description of the extension, so an
application needs nothing of this module. It looks like this, for the functions in
``acme_gauge.h``::

    _LIBRARY = Library(__name__, "acme_gauge", version=(1, 0))

    class Gauge(Extension):
        __slots__ = ()

        def __init__(self, ui: Ui) -> None:
            super().__init__(ui, _LIBRARY, "gauge")

        def level(self, level: float | Signal[float]) -> Self:
            return self._set("level", float, level)

``_on`` is for an event, ``_hear`` for one that only the package hears, at once, and
``_invoke`` for a call. In the constructor,
``_value_for_agent``, ``_edits`` and ``_parts`` are for what agents do and for events
that tell of a property, and ``_heard`` is for a library that learns when the
application has handled an event. The types are ``bool``, ``float``, ``str`` and the
enums of the extension, whose values are those of its header and whose names those of
its description. ``_ask`` is for a call that returns something, and ``_show`` for a
``Drawing``, whose subclasses have a method for each shape.

What is written by hand on top of that runs a function of the application with
``Computed``, and names what is wrong with a method of its own with ``Call`` and
``report``.
"""

from __future__ import annotations

import copy
import ctypes
import enum
import os
import sys
import threading
from array import array
from collections.abc import Callable
from ctypes import byref, c_double, c_uint64
from typing import Any, Final, Generic, NamedTuple, Self, TypeVar

from ._abi import ERROR_CAPABILITY, OK
from ._callbacks import (
    drop,
    hold,
    release,
    release_owner,
    run_effect,
    run_foreign,
    run_foreign_f64,
    run_foreign_i32,
    run_foreign_string,
    run_nothing,
    run_parts,
    run_string_event,
)
from ._errors import Call, Given, add_binding
from ._host import _WIDGET, Part, Rect, _Parts
from ._library import library
from ._node import Child, Focusable, HasContextMenu, _Handler, is_function
from ._signal import Signal
from ._ui import UiBase
from ._values import BOOL, F64, STRING, PropertyType, Refused, enum_type
from ._widgets import HostProperties

__all__ = ["Call", "Computed", "Drawing", "Extension", "Library", "report"]

T = TypeVar("T")

# The status of a library whose widget has understood a value and keeps what it shows.
_KEPT: Final = 1

_PART_FN: Final = ctypes.CFUNCTYPE(
    None,
    ctypes.c_void_p,
    ctypes.c_void_p,
    ctypes.c_size_t,
    ctypes.c_void_p,
    ctypes.c_size_t,
    ctypes.c_double,
    ctypes.c_double,
    ctypes.c_double,
    ctypes.c_double,
)


class _Failed(Exception):
    """Why there is no instance."""


class Library:
    """The shared library of an extension. It is loaded when the first node is made,
    so importing the binding needs no library."""

    def __init__(self, module: str, name: str, *, version: tuple[int, int]) -> None:
        """``module`` is the ``__name__`` of the binding, whose frames are not named
        in errors, ``name`` that of the library, the prefix of its functions, and
        ``version`` what the binding needs."""
        add_binding(module)
        self.name = name
        #: What to install if the system lacks a library that this one needs, by a part of
        #: the name of that library as the loader of the system says it. The package of an
        #: extension fills it.
        self.missing: dict[str, str] = {}
        self._module = module
        self._version = version
        self._loaded: ctypes.CDLL | None = None
        self._functions: dict[str, Any] = {}

    def function(self, name: str, returns: Any, *parameters: Any) -> Any:
        """The function of this name after the prefix."""
        found = self._functions.get(name)
        if found is None:
            found = getattr(self._load(), f"{self.name}_{name}")
            found.restype, found.argtypes = returns, list(parameters)
            self._functions[name] = found
        return found

    def last_error(self) -> str:
        message: bytes = self.function("last_error", ctypes.c_char_p)()
        return message.decode(errors="replace")

    def _load(self) -> ctypes.CDLL:
        if self._loaded is not None:
            return self._loaded
        path = self._path()
        try:
            loaded = ctypes.CDLL(path)
            version_of = getattr(loaded, f"{self.name}_version")
        except (OSError, AttributeError) as error:
            variable = f"{self.name.upper()}_LIBRARY"
            message = (
                f"the library {self.name} cannot be loaded: {error}. The variable "
                f"{variable} can name the file"
            )
            for file, advice in self.missing.items():
                if file in str(error):
                    message = f"{message}. {advice}"
                    break
            raise _Failed(message) from None
        version_of.restype, version_of.argtypes = ctypes.c_uint32, []
        version: int = version_of()
        major, minor = version >> 16, version & 0xFFFF
        needs_major, needs_minor = self._version
        # Before 1.0 nothing is promised, as in the C ABI.
        is_served = (
            major == needs_major
            and minor >= needs_minor
            and (major > 0 or minor == needs_minor)
        )
        if not is_served:
            raise _Failed(
                f"the library has the version {major}.{minor}, and this needs "
                f"{needs_major}.{needs_minor}"
            )
        self._loaded = loaded
        return loaded

    def _path(self) -> str:
        given = os.environ.get(f"{self.name.upper()}_LIBRARY")
        if given:
            return given
        if sys.platform == "win32":
            file = f"{self.name}.dll"
        elif sys.platform == "darwin":
            file = f"lib{self.name}.dylib"
        else:
            file = f"lib{self.name}.so"
        of_module = getattr(sys.modules.get(self._module), "__file__", None)
        if of_module:
            beside = os.path.join(os.path.dirname(os.path.abspath(of_module)), file)
            if os.path.exists(beside):
                return beside
        return file


def _digits(value: float) -> str:
    """A number as C and most languages write it."""
    for precision in (15, 16):
        text = f"{value:.{precision}g}"
        if float(text) == value:
            return text
    return f"{value:.17g}"


class _Foreign(NamedTuple):
    """How a value of one type goes to the library of an extension and comes from
    it. ``arguments`` of its property type are what the functions take, and so also
    what the binding compares."""

    ty: PropertyType
    parameters: tuple[Any, ...]
    event: Any
    value: Callable[[tuple[Any, ...]], Any]
    """The value of the arguments."""
    text: Callable[[tuple[Any, ...]], str]
    """The value for an agent."""


_NUMBER: Final = _Foreign(
    F64,
    (ctypes.c_double,),
    run_foreign_f64,
    lambda arguments: arguments[0],
    lambda arguments: _digits(arguments[0]),
)
_TRUTH: Final = _Foreign(
    BOOL,
    (ctypes.c_int32,),
    run_foreign_i32,
    lambda arguments: arguments[0] != 0,
    lambda arguments: "true" if arguments[0] else "false",
)
_TEXT: Final = _Foreign(
    STRING,
    (ctypes.c_char_p, ctypes.c_size_t),
    run_foreign_string,
    lambda arguments: arguments[0].decode(errors="replace"),
    lambda arguments: arguments[0].decode(errors="replace"),
)
_TYPES: Final[dict[type, _Foreign]] = {float: _NUMBER, bool: _TRUTH, str: _TEXT}


def _foreign(of: type) -> _Foreign:
    found = _TYPES.get(of)
    if found is None:
        assert issubclass(of, enum.Enum)
        values: type[enum.Enum] = of

        def name(arguments: tuple[Any, ...]) -> str:
            # A newer library may tell of a value that the binding does not know.
            try:
                return values(arguments[0]).name.lower()
            except ValueError:
                return str(arguments[0])

        found = _TYPES[of] = _Foreign(
            enum_type(values),
            (ctypes.c_int32,),
            run_foreign_i32,
            lambda arguments: values(arguments[0]),
            name,
        )
    return found


class _Tracked:
    """What is known of a property."""

    __slots__ = (
        "again",
        "follows",
        "has",
        "is_handled",
        "name",
        "queued",
        "show",
        "waits",
    )

    def __init__(self, name: str) -> None:
        self.name = name
        # How many events wait that tell of a change of it.
        self.queued = 0
        # Whether the handler of such an event runs.
        self.is_handled = False
        # The arguments of what the last event said that the widget has, until it is
        # given something else.
        self.has: tuple[Any, ...] | None = None
        # The effect with which it follows a signal, what that does, and the effect
        # that did it once more after the last event.
        self.follows = 0
        self.show: Callable[[], None] | None = None
        self.again = 0
        # Gives the widget a value that was held back while events waited.
        self.waits: Callable[[], None] | None = None


class _Effect:
    """What an effect of the node runs."""

    __slots__ = ("_call", "_function", "_ui")

    def __init__(self, ui: UiBase, call: Call, function: Callable[[], None]) -> None:
        self._ui = ui
        self._call = call
        self._function = function

    def run(self) -> None:
        try:
            self._function()
        except BaseException as error:
            self._ui._failed(self._call, error)


class _Slot:
    """One event, whose function the library of the extension is given once."""

    __slots__ = ("handler", "heard", "instance", "name", "property", "type")

    def __init__(self, instance: _Instance, name: str, type_: _Foreign | None) -> None:
        self.instance = instance
        # The method that sets the handler.
        self.name = name
        self.type = type_
        # The property that the event tells of.
        self.property: _Tracked | None = None
        self.handler: _Handler | None = None
        # Tells the library that an event was handled, if it asks for that.
        self.heard: Callable[[], None] | None = None

    def post(self, arguments: tuple[Any, ...]) -> None:
        """Called by the library, which may not be called before this returns."""
        if self.property is not None:
            self.property.queued += 1
        event = _Effect(
            self.instance.ui, self.instance.made, lambda: self._run(arguments)
        )
        # Among what `ui.post` is given, in the order of both.
        self.instance.ui._posted.post(event)

    def _run(self, arguments: tuple[Any, ...]) -> None:
        instance, tracked = self.instance, self.property
        if instance.has_ended:
            return
        if tracked is not None:
            tracked.queued -= 1
            tracked.is_handled = True
        try:
            if tracked is not None:
                tracked.has = arguments
                instance.tell_value(tracked, self.type, arguments)
            self._tell(arguments)
        finally:
            try:
                if tracked is not None:
                    tracked.is_handled = False
                    if tracked.queued == 0 and not instance.has_ended:
                        instance.compare(tracked)
            finally:
                # The turn settles all that this has caused, however many rounds that
                # takes, and what is posted in it has the next one.
                if self.heard is not None and not instance.has_ended:
                    event = _Effect(instance.ui, instance.made, self.heard)
                    instance.ui._posted.post(event)

    def _tell(self, arguments: tuple[Any, ...]) -> None:
        # That of now, also if it sets another one while it runs.
        handler = self.handler
        value: tuple[Any, ...] = ()
        if self.type is not None:
            try:
                value = (self.type.value(arguments),)
            except ValueError:
                self._unknown(arguments[0], handler)
                return
        if handler is not None:
            handler.run(*value)

    def _unknown(self, number: object, handler: _Handler | None) -> None:
        """A newer library has told of a value of an enum that there is none of. The
        error is one of the handler that would have heard it, or else of the line
        that has made the node."""
        if handler is not None:
            call = handler._given.call
        else:
            call = copy.copy(self.instance.made)
            call.method = self.name
        message = f"the library tells the value {number}, which this binding does not "
        self.instance.ui._report(call.error(message + "know"))


class _Ended(threading.local):
    """The instances of this thread whose nodes have ended within an internal event."""

    def __init__(self) -> None:
        self.instances: list[_Instance] = []
        self.is_posting = False

    def free(self) -> None:
        instances, self.instances = self.instances, []
        for instance in instances:
            instance.free()


_ended: Final = _Ended()


class _Free:
    """A posted task that does nothing but be released, in a later turn."""

    __slots__ = ()

    def run(self) -> None:
        """The task is another one."""

    def release(self) -> None:
        if not _ended.is_posting:
            _ended.free()


class _Instance:
    """An instance of the library, with what the binding keeps for it. An effect of
    the node owns it."""

    def __init__(
        self,
        ui: UiBase,
        node: int,
        made: Call,
        library_: Library,
        kind: str,
        handle: int,
    ) -> None:
        self.ui = ui
        self.app = ui._app
        self.node = node
        self.made = made
        self.library = library_
        self.kind = kind
        self.handle = handle
        # The property that is the value for an agent.
        self.value: str | None = None
        # The node is gone, and so is the instance.
        self.has_ended = False
        # How many internal events of it run, during which it is not freed.
        self.hearing = 0
        self.properties: dict[str, _Tracked] = {}
        self.slots: dict[str, _Slot] = {}

    def function(self, name: str, returns: Any, *parameters: Any) -> Any:
        return self.library.function(f"{self.kind}_{name}", returns, *parameters)

    def run(self) -> None:
        """The effect that owns it does nothing."""

    def release(self) -> None:
        self.has_ended = True
        # Else `_Hearing.post` has it freed once the library is through with it.
        if not self.hearing:
            self.free()

    def free_later(self) -> None:
        """Frees it in a turn that comes, or if none comes, when the next extension
        of this thread is made. The library has called an internal event and goes on
        with the instance when that has returned."""
        _ended.instances.append(self)
        # A post that is refused, as the application has ended, releases at once,
        # which is too early.
        _ended.is_posting = True
        try:
            library.nva_app_post(self.app, run_nothing, hold(_Free()), release_owner)
        finally:
            _ended.is_posting = False

    def free(self) -> None:
        self.function("free", None, ctypes.c_void_p)(self.handle)
        # What the library was given lives until this has returned.
        for slot in self.slots.values():
            drop(slot)
            slot.handler = None
        self.slots.clear()
        self.properties.clear()

    def succeeds(self, status: int, call: Call) -> bool:
        """Reports the error of a call of the library, if it is one."""
        if status >= 0:
            return True
        self.ui._report(call.error(self.library.last_error()))
        return False

    def property(self, name: str) -> _Tracked:
        found = self.properties.get(name)
        if found is None:
            found = self.properties[name] = _Tracked(name)
        return found

    def tell_value(
        self, tracked: _Tracked, type_: _Foreign | None, arguments: tuple[Any, ...]
    ) -> None:
        if tracked.name != self.value or type_ is None:
            return
        text = type_.text(arguments).encode()
        if library.nva_native_host_set_value(self.node, text, len(text)) != OK:
            self.ui._refused(self.made)

    def give(
        self, tracked: _Tracked, type_: _Foreign, arguments: tuple[Any, ...], call: Call
    ) -> bool:
        """Gives the widget a value, and says whether that is done or will be."""
        # The widget has something newer, and the last event of it compares.
        if tracked.queued > 0 or tracked.has == arguments:
            return True
        set_ = self.function(
            f"set_{tracked.name}", ctypes.c_int32, ctypes.c_void_p, *type_.parameters
        )
        status = set_(self.handle, *arguments)
        if not self.succeeds(status, call):
            return False
        # It has what the last event said, and an agent reads that already.
        if status == _KEPT:
            return True
        tracked.has = None
        self.tell_value(tracked, type_, arguments)
        return True

    def effect(self, signal: int, call: Call, function: Callable[[], None]) -> int:
        """Has a function run in the next turn and then whenever a signal changes.
        0 if that fails, which is reported."""
        entry = _Effect(self.ui, call, function)
        count = 1 if signal else 0
        signals = byref(c_uint64(signal))
        made: int = library.nva_effect_new(
            self.node, signals, count, run_effect, hold(entry), release
        )
        if not made:
            self.ui._refused(call)
        return made

    def end(self, tracked: _Tracked) -> None:
        """Takes away what a property follows or waits for."""
        again, follows = tracked.again, tracked.follows
        tracked.again = tracked.follows = 0
        tracked.show = tracked.waits = None
        for effect in (again, follows):
            if effect and library.nva_effect_release(effect) != OK:
                self.ui._refused(self.made)

    def compare(self, tracked: _Tracked) -> None:
        """Gives what has waited for the events, and has a property that follows a
        signal look at it again, after all that the handler of the last event has
        caused: the signal may say something else than the widget."""
        waits, tracked.waits = tracked.waits, None
        if waits is not None:
            waits()
        if not tracked.follows or tracked.show is None:
            return
        before, tracked.again = tracked.again, self.effect(0, self.made, tracked.show)
        # The effect runs once the library has the turn again, which is before
        # anything that was posted after the event.
        self.ui._posted.settle_first()
        if before and library.nva_effect_release(before) != OK:
            self.ui._refused(self.made)

    def act(self, function: str, text: str, call: Call) -> None:
        """Has the library do what an agent does."""
        if self.has_ended:
            return
        data = text.encode()
        act = self.function(
            function,
            ctypes.c_int32,
            ctypes.c_void_p,
            ctypes.c_char_p,
            ctypes.c_size_t,
        )
        self.succeeds(act(self.handle, data, len(data)), call)

    def parts(self) -> list[Part]:
        found: list[Part] = []

        def add(
            _data: int,
            name: int,
            name_length: int,
            text: int,
            text_length: int,
            x: float,
            y: float,
            width: float,
            height: float,
        ) -> None:
            found.append(
                Part(
                    ctypes.string_at(name, name_length).decode(errors="replace"),
                    ctypes.string_at(text, text_length).decode(errors="replace"),
                    Rect(x, y, width, height),
                )
            )

        if not self.has_ended:
            tell = self.function(
                "parts", ctypes.c_int32, ctypes.c_void_p, _PART_FN, ctypes.c_void_p
            )
            self.succeeds(tell(self.handle, _PART_FN(add), None), self.made)
        return found


class _Act:
    """What an agent does to a host."""

    __slots__ = ("_call", "_function", "_instance")

    def __init__(self, instance: _Instance, function: str, call: Call) -> None:
        self._instance = instance
        self._function = function
        self._call = call

    def run(self, text: str) -> None:
        self._instance.act(self._function, text, self._call)


class _Hearing(_Slot):
    """The slot of an internal event, whose function runs at once, within the
    library. It only computes, as that given to ``map``."""

    __slots__ = ("is_running",)

    def __init__(self, instance: _Instance, name: str, type_: _Foreign | None) -> None:
        super().__init__(instance, name, type_)
        self.is_running = False

    def post(self, arguments: tuple[Any, ...]) -> None:
        instance = self.instance
        # Never within itself, whatever the library does.
        if instance.has_ended or self.is_running or self.handler is None:
            return
        self.is_running = True
        instance.hearing += 1
        instance.ui._enter_recomputation()
        try:
            self._tell(arguments)
        finally:
            instance.ui._leave_recomputation()
            self.is_running = False
            instance.hearing -= 1
            if instance.has_ended and not instance.hearing:
                instance.free_later()


class Computed(Generic[T]):
    """A function of the application that computes something from the value of a
    signal, such as a drawing, at times that the extension chooses. It gets what
    ``run`` is given, and then the value.

    What holds for the function of ``Signal.map`` holds for it: it is an error if it
    reads another state or signal, at the line that has made this, or sets a state.
    An exception that it raises is an error there too.

    ``kind`` and ``method`` are those that such errors name. Something else than a
    signal and a function is an error as well, and then ``signal`` is ``None``."""

    __slots__ = ("_seen", "_ui", "given", "inputs", "is_told", "signal")

    def __init__(
        self,
        ui: UiBase,
        kind: str,
        method: str,
        signal: Signal[T],
        function: Callable[..., object],
    ) -> None:
        call = Call(kind, method)
        self._ui = ui
        self.given = Given(call, function)
        self.signal: Signal[T] | None = None
        self.is_told = False
        """Whether the function has read something that is no input."""
        self.inputs: list[int] = []
        self._seen: int | None = None
        # Else the node could not be made either, which was reported.
        if ui._ended is not None or ui._is_other_thread:
            return
        if not isinstance(signal, Signal):
            ui._report(call.error(f"takes a signal, not {ui._shown(signal)}"))
        elif not callable(function):
            ui._report(call.error(f"takes a function, not {ui._shown(function)}"))
        else:
            self.signal = signal
            self.inputs = [signal._id]

    @property
    def is_outdated(self) -> bool:
        """Whether the signal has another value than when this was run last, or it
        never was."""
        version = self._present()
        return version is not None and version != self._seen

    def run(self, *before: object) -> bool:
        """Runs the function. Whether it has come to its end: it does not without a
        value, as the signal could not be computed, nor if it raises."""
        self._seen = self._present()
        if self.signal is None or self._seen is None:
            return False
        ui = self._ui
        value = self.signal._cell.value
        functions = ui._functions
        depth = len(functions)
        ui._enter_recomputation()
        try:
            functions.append(self)
            self.given.run(*before, value)
            return True
        except BaseException as error:
            ui._failed(self.given.call, error)
            return False
        finally:
            del functions[depth:]
            ui._leave_recomputation()

    def complain(self, message: str) -> None:
        """Reports what is wrong with what the function does, at the line that has
        made this."""
        report(self._ui, self.given.call, message)

    def _present(self) -> int | None:
        """The number of the present value, or ``None`` without one."""
        if self.signal is None:
            return None
        # One that depends on a state that has just been set is computed now.
        self.signal._refresh()
        cell = self.signal._cell
        return cell.version if cell.has_value else None


def report(ui: UiBase, call: Call, message: str) -> None:
    """Reports what the application does wrong with something of an extension that is
    no property, event or call of a node, as with the pen of a drawing. ``call`` is
    made within the method, ``Call("Pen", "rect")``, and keeps the line of the
    application."""
    ui._report(call.error(message))


class Drawing:
    """What an extension shows, as its library takes it in one call: a list of numbers,
    and the texts one after the other."""

    __slots__ = ("_numbers", "_text")

    def __init__(self) -> None:
        self._numbers: array[float] = array("d")
        self._text = bytearray()


class Extension(HostProperties, Focusable, HasContextMenu, Child):
    """The base of the handle of an extension. It has what every ``NativeHost`` has,
    and the instance of the library is freed when its node ends, whatever ends that.

    The methods for the generated code report an error with the name of the class,
    the method that they are given and the line of the application."""

    __slots__ = ("_instance", "_kind")

    def __init__(self, ui: UiBase, library_: Library, kind: str) -> None:
        """Makes the node and the instance. ``kind`` is that of the functions of the
        library. An error is one of the method ``new``, and the handle can be used
        without another one."""
        super().__init__(ui, 0)
        self._kind = kind
        self._instance: _Instance | None = None
        if ui._is_out_of_reach(type(self).__name__, "new"):
            return
        # Those that no application is left for.
        _ended.free()
        call = self._call("new")
        node: int = library.nva_native_host_new(ui._app)
        if not node:
            ui._refused(call)
            return
        try:
            self._instance = self._fill(node, library_, call)
        except _Failed as error:
            ui._report(call.error(str(error)))
        if self._instance is None:
            library.nva_node_destroy(node)
        else:
            self._id = node

    def _fill(self, node: int, library_: Library, call: Call) -> _Instance | None:
        new = library_.function(f"{self._kind}_new", ctypes.c_void_p)
        handle: int | None = new()
        if not handle:
            raise _Failed(library_.last_error())
        instance = _Instance(self._ui, node, call, library_, self._kind, handle)
        # Without a screen there is nothing to show the widget in, and a stand-in has
        # none.
        show = getattr(library, f"{_WIDGET.functions}_set_content", None)
        widget = instance.function("widget", ctypes.c_void_p, ctypes.c_void_p)(handle)
        if show is not None and widget:
            status = show(node, widget)
            if status != OK and status != ERROR_CAPABILITY:
                self._ui._refused(call)
                instance.release()
                return None
        name = type(self).__name__.encode()
        if library.nva_native_host_set_kind_name(node, name, len(name)) != OK:
            self._ui._refused(call)
            instance.release()
            return None
        # The effect runs once and does nothing. It ends with the node, and the
        # instance with it. One that is refused is released at once.
        if not library.nva_effect_new(
            node, byref(c_uint64(0)), 0, run_effect, hold(instance), release_owner
        ):
            self._ui._refused(call)
            return None
        return instance

    def _reach(self, method: str) -> _Instance | None:
        """The instance, unless the node has ended or belongs to another thread,
        which is reported."""
        if not self._id or self._is_out_of_reach(method):
            return None
        # It has the name already, so this only asks.
        name = type(self).__name__.encode()
        if library.nva_native_host_set_kind_name(self._id, name, len(name)) != OK:
            self._ui._refused(self._call(method))
            return None
        return self._instance

    def _value_for_agent(self, name: str) -> None:
        """Makes this property the value for an agent, and has ``enter`` do what the
        user does to choose another one."""
        instance = self._instance
        if instance is None:
            return
        instance.value = name
        call = self._call("enter")
        entry = _Act(instance, "enter", call)
        set_handler = library.nva_native_host_on_set_value
        if set_handler(self._id, run_string_event, hold(entry), release) != OK:
            self._ui._refused(call)

    def _edits(self, name: str, event: str, type_: type) -> None:
        """Has this event tell of the changes of the property that the widget shows
        already. While one of them waits for its turn, the widget is not given the
        value of a signal, which would be older than what the user sees."""
        instance = self._instance
        if instance is None:
            return
        slot = self._slot(instance, event, _foreign(type_), instance.made)
        if slot is not None:
            slot.property = instance.property(name)

    def _heard(self, event: str, type_: type | None, name: str) -> None:
        """Has the library learn, by its function of this name, when the application
        has handled this event: once for each, in their order, in the turn after that
        of the handler. So all that the handler has caused is done, and the widget has
        the value of a signal that says something else than the event. It does not
        learn of it once the node has ended."""
        instance = self._instance
        if instance is None:
            return
        foreign = None if type_ is None else _foreign(type_)
        slot = self._slot(instance, event, foreign, instance.made)
        if slot is None:
            return
        heard = instance.function(name, ctypes.c_int32, ctypes.c_void_p)
        call = self._call(name)

        def tell() -> None:
            if not instance.has_ended:
                instance.succeeds(heard(instance.handle), call)

        slot.heard = tell

    def _parts(self) -> None:
        """Has an agent know the parts of the widget, and click them."""
        instance = self._instance
        if instance is None:
            return
        entry = _Parts(self._ui, Given(instance.made, instance.parts))
        set_parts = library.nva_native_host_set_parts
        if set_parts(self._id, run_parts, hold(entry), release) != OK:
            self._ui._refused(instance.made)
        call = self._call("click_part")
        click = _Act(instance, "click_part", call)
        set_handler = library.nva_native_host_on_click_part
        if set_handler(self._id, run_string_event, hold(click), release) != OK:
            self._ui._refused(call)

    def _set(self, name: str, type_: type[T], value: T | Signal[T]) -> Self:
        """Sets a property to a value at once, or has it follow a signal, in place of
        what it was given before. While an event waits that tells of a change of it,
        a value waits too, and is dropped if the handler of an older one has given
        it."""
        instance = self._reach(name)
        if instance is None:
            return self
        call = self._call(name)
        foreign = _foreign(type_)
        tracked = instance.property(name)
        if isinstance(value, Signal):
            self._follow_property(instance, tracked, foreign, value, call)
            return self
        arguments = self._arguments(foreign, value, call, f'property "{name}"')
        if arguments is None:
            return self
        if tracked.queued > 0 and not tracked.is_handled:

            def give() -> None:
                # One that the library refuses changes nothing, so the signal is
                # still followed.
                if instance.give(tracked, foreign, arguments, call):
                    instance.end(tracked)

            tracked.waits = give
        elif instance.give(tracked, foreign, arguments, call):
            # Also while a handler runs with events waiting: what it says of an edit,
            # the next edit makes out of date, so it is dropped.
            instance.end(tracked)
        return self

    def _follow_property(
        self,
        instance: _Instance,
        tracked: _Tracked,
        foreign: _Foreign,
        signal: Signal[Any],
        call: Call,
    ) -> None:
        cell = signal._cell
        method = f'property "{call.method}"'

        def show() -> None:
            if instance.has_ended or not cell.has_value:
                return
            arguments = self._arguments(foreign, cell.value, call, method)
            if arguments is not None:
                instance.give(tracked, foreign, arguments, call)

        follows = instance.effect(signal._id, call, show)
        if follows:
            instance.end(tracked)
            tracked.follows, tracked.show = follows, show

    def _arguments(
        self, foreign: _Foreign, value: object, call: Call, what: str
    ) -> tuple[Any, ...] | None:
        try:
            return foreign.ty.arguments(value)
        except Refused as refused:
            message = f"{what} takes {refused}, not {self._ui._shown(value)}"
            self._ui._report(call.error(message))
            return None

    def _computed_size(self) -> tuple[float, float] | None:
        """The width and the height that the layout of Nativane has given the node,
        both 0 before the first one, or ``None`` if the node is gone."""
        width, height = c_double(), c_double()
        read = library.nva_node_computed_size
        if not self._id or read(self._id, byref(width), byref(height)) != OK:
            return None
        return width.value, height.value

    def _slot(
        self,
        instance: _Instance,
        event: str,
        type_: _Foreign | None,
        call: Call,
        of: type[_Slot] = _Slot,
    ) -> _Slot | None:
        """The slot of an event. If it is new, the library is given a function for
        it. ``None`` if it takes none, which is reported."""
        found = instance.slots.get(event)
        if found is not None:
            return found
        slot = of(instance, event, type_)
        tell = run_foreign if type_ is None else type_.event
        give = instance.function(
            event, ctypes.c_int32, ctypes.c_void_p, type(tell), ctypes.c_void_p
        )
        # Before the call, as the library keeps the number.
        instance.slots[event] = slot
        if instance.succeeds(give(instance.handle, tell, hold(slot)), call):
            return slot
        del instance.slots[event]
        drop(slot)
        return None

    def _on(
        self, method: str, type_: type | None, handler: Callable[..., object]
    ) -> Self:
        """Sets the handler of an event with a value of this type, or ``None``, in
        place of the one before. It runs in the turn after the event."""
        return self._handle(method, type_, handler, _Slot)

    def _hear(
        self, method: str, type_: type | None, function: Callable[..., object]
    ) -> Self:
        """Sets the function of an internal event, which only the package of the
        extension hears. It runs at once, within the call of the library, so it only
        computes, as that given to ``map``."""
        return self._handle(method, type_, function, _Hearing)

    def _handle(
        self,
        method: str,
        type_: type | None,
        handler: Callable[..., object],
        of: type[_Slot],
    ) -> Self:
        instance = self._reach(method)
        if instance is None:
            return self
        call = self._call(method)
        if not is_function(self._ui, call, handler):
            return self
        foreign = None if type_ is None else _foreign(type_)
        slot = self._slot(instance, method, foreign, call, of)
        if slot is not None:
            slot.handler = _Handler(self._ui, call, handler)
        return self

    def _invoke(self, method: str, *given: tuple[type, object]) -> Self:
        """Calls the library at once, each argument with its type."""
        self._ask(method, (), *given)
        return self

    def _ask(
        self, method: str, returns: tuple[type, ...], *given: tuple[type, object]
    ) -> tuple[Any, ...]:
        """Calls the library at once, for values of these types, which are zero after an
        error."""
        none = tuple(of() for of in returns)
        instance = self._reach(method)
        if instance is None:
            return none
        call = self._call(method)
        parameters: list[Any] = []
        arguments: list[Any] = []
        for type_, value in given:
            foreign = _foreign(type_)
            of_one = self._arguments(foreign, value, call, "it")
            if of_one is None:
                return none
            parameters += foreign.parameters
            arguments += of_one
        places = [_foreign(of).parameters[0]() for of in returns]
        parameters += [ctypes.POINTER(type(place)) for place in places]
        function = instance.function(
            method, ctypes.c_int32, ctypes.c_void_p, *parameters
        )
        status = function(instance.handle, *arguments, *map(byref, places))
        if not instance.succeeds(status, call):
            return none
        return tuple(of(place.value) for of, place in zip(returns, places, strict=True))

    def _show(self, drawing: Drawing) -> Self:
        """Has the library show a drawing."""
        instance = self._reach("draw")
        if instance is None:
            return self
        function = instance.function(
            "draw",
            ctypes.c_int32,
            ctypes.c_void_p,
            ctypes.c_void_p,
            ctypes.c_size_t,
            ctypes.c_char_p,
            ctypes.c_size_t,
        )
        at, count = drawing._numbers.buffer_info()
        text = bytes(drawing._text)
        status = function(instance.handle, at, count, text, len(text))
        instance.succeeds(status, self._call("draw"))
        return self
