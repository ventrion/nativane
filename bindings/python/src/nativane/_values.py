"""What a property can be given, and how it gets to the library."""

from __future__ import annotations

import enum
from collections.abc import Callable
from typing import Final, NamedTuple

from ._abi import AUTO


class Length(enum.Enum):
    """A width or height that is no number. A number is one in logical pixels."""

    __module__ = "nativane"

    AUTO = "auto"
    """As the layout decides."""


class Insets(NamedTuple):
    """The distances from the four sides of a rectangle, in logical pixels. For the
    same on all sides, a property takes a number instead."""

    top: float
    right: float
    bottom: float
    left: float


Insets.__module__ = "nativane"


class Refused(Exception):
    """A value of the wrong type, or one that the library cannot be given."""


class PropertyType:
    """The type of a property: how a value becomes the arguments of a function of
    the library, and the function that passes the value of a signal on."""

    __slots__ = ("arguments", "pass_on")

    arguments: Callable[[object], tuple[object, ...]]
    """Raises ``Refused`` with what the property takes."""
    pass_on: str

    def __init__(
        self, arguments: Callable[[object], tuple[object, ...]], pass_on: str
    ) -> None:
        self.arguments = arguments
        self.pass_on = pass_on


def shown(value: object) -> str:
    """A value for a message."""
    try:
        text = repr(value)
    except Exception:
        # Its `__repr__` belongs to the application and may fail.
        text = object.__repr__(value)
    return text if len(text) <= 60 else f"{text[:57]}..."


def _text(value: object) -> tuple[object, ...]:
    if not isinstance(value, str):
        raise Refused("a str")
    try:
        data = value.encode()
    except UnicodeEncodeError as error:
        # Such a str comes from a file name or from JSON, for example.
        half = value[error.start]
        raise Refused(
            f"a str without halves of surrogate pairs such as {half!r} at {error.start}"
        ) from None
    return data, len(data)


def _number(value: object, takes: str) -> float:
    # A bool is an int in Python, but True is no number of pixels.
    if not isinstance(value, (int, float)) or isinstance(value, bool):
        raise Refused(takes)
    try:
        return float(value)
    except OverflowError:
        raise Refused("a number that a float can hold") from None


def _bool(value: object) -> tuple[object, ...]:
    if not isinstance(value, bool):
        raise Refused("a bool")
    return (value,)


def _f64(value: object) -> tuple[object, ...]:
    return (_number(value, "a number"),)


def _length(value: object) -> tuple[object, ...]:
    if value is Length.AUTO:
        return (AUTO,)
    return (_number(value, "a number or Length.AUTO"),)


def _insets(value: object) -> tuple[object, ...]:
    takes = "Insets, or a number for all sides"
    if isinstance(value, Insets):
        return tuple(_number(side, "Insets of numbers") for side in value)
    return (_number(value, takes),) * 4


def enum_type(values: type[enum.Enum]) -> PropertyType:
    """The type of a property that takes the values of an enum of the spec."""

    def code(value: object) -> tuple[object, ...]:
        if not isinstance(value, values):
            raise Refused(f"a value of {values.__name__}")
        return (value.value,)

    return PropertyType(code, "nva_value_set_enum")


BOOL: Final = PropertyType(_bool, "nva_value_set_bool")
F64: Final = PropertyType(_f64, "nva_value_set_f64")
STRING: Final = PropertyType(_text, "nva_value_set_string")
LENGTH: Final = PropertyType(_length, "nva_value_set_length")
INSETS: Final = PropertyType(_insets, "nva_value_set_insets")
