"""What a property can be given, and how it gets to the library."""

from __future__ import annotations

import ctypes
import enum
from collections.abc import Callable, Iterator, Sequence
from typing import Final, NamedTuple, Protocol, TypeAlias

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


class Texts(Protocol):
    """A list or another sequence of ``str``, but not a ``str``, which is a sequence
    of its characters."""

    # A `str` only knows whether it contains a `str`, so type checkers refuse it.
    def __contains__(self, value: object, /) -> bool: ...
    def __getitem__(self, index: int, /) -> str: ...
    def __len__(self) -> int: ...
    def __iter__(self) -> Iterator[str]: ...


Texts.__module__ = "nativane"


Data: TypeAlias = "bytes | bytearray | memoryview"
"""The content of a file, as ``Path("logo.png").read_bytes()`` gives it."""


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


def kind_of(value: object) -> str:
    """A value for a message that must not show it, as it may be what the user has
    typed or pasted: its type, unless a value of that type can hold no text."""
    if (
        value is None
        or type(value) in (bool, int, float)
        or isinstance(value, enum.Enum)
    ):
        return shown(value)
    name = type(value).__name__
    return f"{'an' if name[0] in 'AEIOUaeio' else 'a'} {name}"


def utf8(value: object) -> bytes:
    if not isinstance(value, str):
        raise Refused("a str")
    try:
        return value.encode()
    except UnicodeEncodeError as error:
        # Such a str comes from a file name or from JSON, for example.
        half = value[error.start]
        raise Refused(
            f"a str without halves of surrogate pairs such as {half!r} at {error.start}"
        ) from None


def _text(value: object) -> tuple[object, ...]:
    data = utf8(value)
    return data, len(data)


def _texts(value: object) -> tuple[object, ...]:
    return text_list(all_utf8(value))


def all_utf8(value: object) -> list[bytes]:
    """The texts of a list or another sequence."""
    if isinstance(value, (str, bytes, bytearray)) or not isinstance(value, Sequence):
        raise Refused("a list of str")
    # Once, as another sequence may make its elements anew.
    texts: list[bytes] = []
    for text in value:
        try:
            texts.append(str.encode(text))
        except (TypeError, UnicodeEncodeError):
            try:
                utf8(text)
            except Refused as refused:
                number = f"number {len(texts)}, counted from 0,"
                raise Refused(
                    f"a list, each {refused}, which {number} is not"
                ) from None
            raise
    return texts


def text_list(texts: list[bytes]) -> tuple[object, ...]:
    """The arguments of a function that takes several texts."""
    count = len(texts)
    lengths = (ctypes.c_size_t * count)(*map(len, texts))
    return (ctypes.c_char_p * count)(*texts), lengths, count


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


def _bytes(value: object) -> tuple[object, ...]:
    if not isinstance(value, (bytes, bytearray, memoryview)):
        raise Refused("bytes")
    # The same object if it is one of bytes already.
    data = bytes(value)
    return data, len(data)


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
BYTES: Final = PropertyType(_bytes, "nva_value_set_bytes")
STRINGS: Final = PropertyType(_texts, "nva_value_set_strings")
