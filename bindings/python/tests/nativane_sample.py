"""The binding for Python of the extension ``nativane-sample``, as the generator will
write it. It is a module of its own, as its frames are not those of an application."""

from __future__ import annotations

import ctypes
import enum
import os
from collections.abc import Callable
from typing import Self

from nativane import Signal, Ui
from nativane.extension import Extension, Library

_LIBRARY = Library(__name__, "nativane_sample", version=(0, 1))

# For the tests alone: the stand-in has no widget, and a generated binding always shows
# the one of its library.
_STAND_IN = ctypes.CDLL(os.environ["NATIVANE_SAMPLE_LIBRARY"])
_HAS_WIDGET = bool(_STAND_IN.nativane_sample_test_has_widget())


class Tone(enum.Enum):
    """How the number looks."""

    PLAIN = 0
    STRONG = 1


class Stepper(Extension):
    """A number that the user changes with two buttons."""

    __slots__ = ()
    _has_widget = _HAS_WIDGET

    def __init__(self, ui: Ui) -> None:
        super().__init__(ui, _LIBRARY, "stepper")
        self._value_for_agent("amount")
        self._edits("amount", "on_change", float)
        self._edits("wraps", "on_wraps_change", bool)
        self._edits("unit", "on_unit_change", str)
        self._edits("tone", "on_tone_change", Tone)
        self._parts()

    def amount(self, amount: float | Signal[float]) -> Self:
        """The number."""
        return self._set("amount", float, amount)

    def on_change(self, handler: Callable[[float], object]) -> Self:
        """The user has changed the number."""
        return self._on("on_change", float, handler)

    def wraps(self, wraps: bool | Signal[bool]) -> Self:
        """Whether it goes on from the other end."""
        return self._set("wraps", bool, wraps)

    def on_wraps_change(self, handler: Callable[[bool], object]) -> Self:
        return self._on("on_wraps_change", bool, handler)

    def wrap(self, wraps: bool) -> Self:
        return self._invoke("wrap", (bool, wraps))

    def unit(self, unit: str | Signal[str]) -> Self:
        """What stands behind the number."""
        return self._set("unit", str, unit)

    def on_unit_change(self, handler: Callable[[str], object]) -> Self:
        return self._on("on_unit_change", str, handler)

    def rename(self, unit: str) -> Self:
        return self._invoke("rename", (str, unit))

    def tone(self, tone: Tone | Signal[Tone]) -> Self:
        return self._set("tone", Tone, tone)

    def on_tone_change(self, handler: Callable[[Tone], object]) -> Self:
        return self._on("on_tone_change", Tone, handler)

    def paint(self, tone: Tone) -> Self:
        return self._invoke("paint", (Tone, tone))

    def reset(self) -> Self:
        """Goes back to the number that it began with."""
        return self._invoke("reset")


def stepper(ui: Ui) -> Stepper:
    return Stepper(ui)
