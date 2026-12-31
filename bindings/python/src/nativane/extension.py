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

``_on`` is for an event and ``_invoke`` for a call. In the constructor,
``_value_for_agent``, ``_edits`` and ``_parts`` are for what agents do and for events
that tell of a property. The types are ``bool``, ``float``, ``str`` and the enums of the
extension, whose values are those of its header and whose names those of its
description. ``_ask`` is for a call that returns something, and ``_show`` for a
``Drawing``, whose subclasses have a method for each shape.
"""

from __future__ import annotations

import copy
import ctypes
import enum
import os
import sys
from array import array
from collections.abc import Callable
from ctypes import byref, c_uint64
from typing import Any, Final, NamedTuple, Self, TypeVar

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

__all__ = ["Drawing", "Extension", "Library"]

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
            raise _Failed(
                f"the library {self.name} cannot be loaded: {error}. The variable "
                f"{variable} can name the file"
            ) from None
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

    __slots__ = ("handler", "instance", "name", "property", "type")

    def __init__(self, instance: _Instance, name: str, type_: _Foreign | None) -> None:
        self.instance = instance
        # The method that sets the handler.
        self.name = name
        self.type = type_
        # The property that the event tells of.
        self.property: _Tracked | None = None
        self.handler: _Handler | None = None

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
            if tracked is not None:
                tracked.is_handled = False
                if tracked.queued == 0 and not instance.has_ended:
                    instance.compare(tracked)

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
        self.properties: dict[str, _Tracked] = {}
        self.slots: dict[str, _Slot] = {}

    def function(self, name: str, returns: Any, *parameters: Any) -> Any:
        return self.library.function(f"{self.kind}_{name}", returns, *parameters)

    def run(self) -> None:
        """The effect that owns it does nothing."""

    def release(self) -> None:
        self.has_ended = True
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

    def _slot(
        self, instance: _Instance, event: str, type_: _Foreign | None, call: Call
    ) -> _Slot | None:
        """The slot of an event. If it is new, the library is given a function for
        it. ``None`` if it takes none, which is reported."""
        found = instance.slots.get(event)
        if found is not None:
            return found
        slot = _Slot(instance, event, type_)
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
        instance = self._reach(method)
        if instance is None:
            return self
        call = self._call(method)
        if not is_function(self._ui, call, handler):
            return self
        foreign = None if type_ is None else _foreign(type_)
        slot = self._slot(instance, method, foreign, call)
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
