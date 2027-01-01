"""Every method with wrong arguments of every kind, as somebody makes them who does
not use a type checker. The test finds the methods itself."""

from __future__ import annotations

import inspect
import unittest
from collections.abc import Callable
from typing import Any

from support import ID

import nativane
from nativane import App, Error, InterfaceError, Node, RunError, Signal, State, Ui

WRONG: dict[str, Any] = {
    "None": None,
    "a number": 5,
    # A shortcut takes this one, too.
    "a text": "F5",
    "a function without parameters": lambda: "x",
}

# What a parameter takes among these, by a word in its annotation.
RIGHT = {"str": "a text", "float": "a number"}

# The methods that call the function which they are given at once.
CALLS = {"map", "combine", "update", "sort", "keep_sorted", "Ui.records"}


def errors_of(build: Callable[[Ui], object]) -> list[Exception]:
    """The errors of an interface with one window, which are all it raises."""

    def with_window(ui: Ui) -> None:
        ui.window()
        build(ui)
        ui.quit()

    try:
        # The posted functions may fail later, which is nothing for here.
        App(ID).on_error(lambda error: None).run(with_window)
    except InterfaceError as error:
        return list(error.exceptions)
    return []


def receivers(ui: Ui) -> dict[str, Any]:
    """An object of each class whose methods an application calls."""
    kinds = [
        name
        for name, member in vars(nativane).items()
        if isinstance(member, type) and issubclass(member, Node)
        if name not in ("Node", "Child")
    ]
    made: dict[str, Any] = {}
    for name in kinds:
        method = "".join(f"_{c.lower()}" if c.isupper() else c for c in name)[1:]
        made[name] = getattr(ui, method)()
    state, records = ui.state("a"), ui.records(["x"], key=str)
    others = {"State": state, "Signal": state.map(str), "Records": records}
    return {**made, "Ui": ui, **others}


def methods(of: type) -> list[tuple[str, dict[str, str]]]:
    """The public methods that have parameters, with the annotations of these. A name
    ends with a `=` if it has to be given."""
    found = []
    for name, function in inspect.getmembers(of, inspect.isfunction):
        if name.startswith("_"):
            continue
        parameters = list(inspect.signature(function).parameters.values())[1:]
        if parameters:
            names = [p.name + "=" * (p.kind is p.KEYWORD_ONLY) for p in parameters]
            annotations = [str(p.annotation) for p in parameters]
            found.append((name, dict(zip(names, annotations, strict=True))))
    return found


def good(annotation: str, ui: Ui) -> Any:
    """An argument that no method refuses."""
    simple = {"int": 0, "str": "x", "bool": False, "Iterable[T]": ["x"]}
    if annotation in simple:
        return simple[annotation]
    if annotation == "Records[T]":
        return ui.records(["x"], key=str)
    if "Callable" in annotation:
        return lambda *values: "x"
    if "Signal" in annotation:
        return ui.state("b")
    if "TableColumn" in annotation:
        return ui.table_column()
    return ui.label()


class Bad:
    def __repr__(self) -> str:
        raise ValueError


# A method, which of its parameters gets what is wrong, and all with their annotations.
Attempt = tuple[str, int, str, dict[str, str]]


class EveryMethod(unittest.TestCase):
    def test_a_wrong_argument_is_collected_and_nothing_is_raised(self) -> None:
        seen: set[str] = set()
        classes: dict[str, type] = {}
        errors_of(
            lambda ui: classes.update({n: type(r) for n, r in receivers(ui).items()})
        )
        for receiver, of in classes.items():
            attempts: list[Attempt] = []
            for method, parameters in methods(of):
                for at, annotation in enumerate(parameters.values()):
                    # The others take any value.
                    if annotation not in ("T", "*Ts"):
                        attempts += [(method, at, w, parameters) for w in WRONG]
            # One application for all of a class: each takes a while, on Python
            # without the GIL and a busy machine a good part of a second.
            made = self.make(receiver, attempts)
            for (method, at, wrong, parameters), errors in zip(
                attempts, made, strict=True
            ):
                annotation = list(parameters.values())[at]
                with self.subTest(f"{receiver}.{method}({at}={wrong})"):
                    is_called = bool({method, f"{receiver}.{method}"} & CALLS)
                    if self.is_right(is_called, annotation, wrong):
                        self.assertEqual(errors, [])
                        continue
                    self.assertEqual(len(errors), 1, errors)
                    assert isinstance(errors[0], Error)
                    self.assertEqual(errors[0].method, method)
                    self.assertEqual(errors[0].filename, __file__)
                    # On Windows any number may be a window, which the library knows.
                    self.assertRegex(
                        errors[0].message,
                        "takes|past the end|native_host|cannot be|there is no record",
                    )
                    seen.add(f"{receiver}.{method}")
        # It has found those written by hand and those that are generated.
        by_hand = {"Column.children", "State.update", "Ui.post", "Table.records"}
        self.assertLessEqual({*by_hand, "Records.sort", "Button.text"}, seen)

    def make(self, receiver: str, attempts: list[Attempt]) -> list[list[Exception]]:
        """Makes these calls while one interface is built, each on an object of its
        own, and returns the errors of each."""
        made: list[list[Exception]] = []

        def build(ui: Ui) -> None:
            for method, at, wrong, parameters in attempts:
                values = [good(annotation, ui) for annotation in parameters.values()]
                values[at] = WRONG[wrong]
                given = list(zip(parameters, values, strict=True))
                arguments = [value for name, value in given if name[-1] != "="]
                named = {name[:-1]: value for name, value in given if name[-1] == "="}
                collected = ui._collected
                assert collected is not None
                before = len(collected)
                with self.subTest(f"{receiver}.{method}({at}={wrong}) raises"):
                    getattr(receivers(ui)[receiver], method)(*arguments, **named)
                made.append(list(collected[before:]))

        # `run` raises what was collected, all of it.
        self.assertEqual(errors_of(build), [error for one in made for error in one])
        return made

    @staticmethod
    def is_right(is_called: bool, annotation: str, wrong: str) -> bool:
        if "Callable" in annotation:
            return wrong.startswith("a function") and not is_called
        words = annotation.replace("[", " ").split()
        return any(RIGHT.get(word) == wrong for word in words)

    def test_the_methods_of_an_application(self) -> None:
        def end(ui: Ui) -> None:
            ui.window()
            ui.quit()

        for wrong in (None, 5, "x"):
            with self.subTest(wrong), self.assertRaises(InterfaceError) as raised:
                App(ID).on_error(wrong).run(end)  # type: ignore[arg-type]
            (error,) = raised.exception.exceptions
            self.assertRegex(str(error), r"App\.on_error: takes a function, not ")
            with self.subTest(wrong), self.assertRaisesRegex(RunError, "`run` takes"):
                App(ID).run(wrong)  # type: ignore[arg-type]
        for id in (None, 5, "\ud800"):
            with self.subTest(id), self.assertRaisesRegex(RunError, "the id is a text"):
                App(id).run(end)  # type: ignore[arg-type]


class WhatElseIsWrong(unittest.TestCase):
    def test_a_signal_from_a_wrong_call_has_no_value(self) -> None:
        def build(ui: Ui) -> None:
            count: State[Any] = ui.state(1)
            ran: list[object] = []
            none: tuple[Signal[Any], ...] = (
                count.map(None),  # type: ignore[arg-type]
                count.map(lambda: 1),  # type: ignore[misc, arg-type]
                count.combine(5, lambda a, b: a),  # type: ignore[arg-type]
            )
            for signal in none:
                self.assertEqual(repr(signal), "<Signal>")
                # Using it is no further error, and what it is given to stays.
                label = ui.label().text("before").text(signal)
                self.assertIsNotNone(label.node_id)
                both: Signal[Any] = signal.combine(count, lambda a, b: ran.append(a))
                with self.assertRaisesRegex(Error, "Signal.get: there is no value"):
                    both.get()
                count.set(2)
            self.assertEqual(ran, [])
            count.update(lambda: 3)  # type: ignore[misc, arg-type]
            self.assertEqual(count.get(), 2)

        methods = [getattr(error, "method", error) for error in errors_of(build)]
        self.assertEqual(methods, ["map", "map", "combine", "update"])

    def test_a_type_error_inside_a_function_is_none_of_the_call(self) -> None:
        def build(ui: Ui) -> None:
            count: State[Any] = ui.state(1)
            with self.assertRaises(TypeError):
                count.map(lambda n: n + "x")
            with self.assertRaises(TypeError):
                count.map(len)
            with self.assertRaises(TypeError):
                count.update(lambda n: n + "x")

        self.assertEqual(errors_of(build), [])

    def test_a_value_whose_repr_fails(self) -> None:
        def build(ui: Ui) -> None:
            ui.label().text(Bad())  # type: ignore[arg-type]
            repr(ui.state(Bad()))

        (error,) = errors_of(build)
        self.assertIn("Bad object at", str(error))


if __name__ == "__main__":
    unittest.main()
