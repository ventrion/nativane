"""The binding for Python of the extension ``nativane-sample``, as the generator will
write it. It is a module of its own, as its frames are not those of an application."""

from __future__ import annotations

from collections.abc import Callable
from typing import Self

from nativane import Signal, Ui
from nativane.extension import Extension, Library

_LIBRARY = Library(__name__, "nativane_sample", version=(0, 1))


class Stepper(Extension):
    """A number that the user changes with two buttons."""

    __slots__ = ()

    def __init__(self, ui: Ui) -> None:
        super().__init__(ui, _LIBRARY, "stepper")
        self._value_for_agent("amount")
        self._edits("amount", "on_change", float)
        self._parts()

    def amount(self, amount: float | Signal[float]) -> Self:
        """The number."""
        return self._set("amount", float, amount)

    def on_change(self, handler: Callable[[float], object]) -> Self:
        """The user has changed the number."""
        return self._on("on_change", float, handler)

    def reset(self) -> Self:
        """Goes back to the number that it began with."""
        return self._invoke("reset")


def stepper(ui: Ui) -> Stepper:
    return Stepper(ui)
