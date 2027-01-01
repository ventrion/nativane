"""A signal is computed from its inputs alone: what its function reads besides is an
error, as the signal would not follow it (ADR 0036). The tests of the binding for Rust
are the model: `crates/nativane/tests/inputs.rs`."""

from __future__ import annotations

import inspect
import unittest
from collections.abc import Callable, Iterator
from dataclasses import dataclass, replace

import support

from nativane import App, Error, InterfaceError, Label, Records, Signal, State, Ui

STATE = "this state is read but is no input: name it with `combine`"
SIGNAL = "this signal is read but is no input: name it with `combine`"
RECORDS = (
    "these records are read but are no input: name what `selected` or `map` makes of "
    "them with `combine`"
)


def errors(build: Callable[[Ui], None]) -> list[tuple[int, str, str]]:
    """The errors of an interface, each with the line below that of its `def`."""
    here = inspect.getsourcelines(build)[1]

    def interface(ui: Ui) -> None:
        build(ui)
        ui.window()
        ui.post(ui.quit)

    try:
        App(support.ID).run(interface)
    except InterfaceError as error:
        return [told(here, one) for one in error.exceptions]
    return []


def told(here: int, error: Exception) -> tuple[int, str, str]:
    assert isinstance(error, Error)
    assert error.filename == __file__ and error.lineno is not None
    return error.lineno - here, f"{error.receiver}.{error.method}", error.message


def names_of(ui: Ui) -> Records[str]:
    return ui.records(["Ada", "Bob"], key=str)


@dataclass
class File:
    name: str
    size: int


class InputsTest(unittest.TestCase):
    def test_what_is_no_input_is_told_with_the_line_of_the_signal(self) -> None:
        def build(ui: Ui) -> None:
            amount, tip = ui.state(100), ui.state(10)
            share = amount.map(lambda n: n + tip.get())
            # The value is the one computed.
            self.assertEqual(share.get(), 110)
            twice = tip.map(lambda n: 2 * n)
            both = amount.combine(tip, lambda a, b: a + b + twice.get())
            self.assertEqual(both.get(), 130)
            some = names_of(ui).map(lambda names: len(names) > tip.get())
            self.assertFalse(some.get())

        expected = [
            (2, "Signal.map", STATE),
            (6, "Signal.combine", SIGNAL),
            (8, "Records.map", STATE),
        ]
        self.assertEqual(errors(build), expected)

    def test_records_that_are_read_are_told_too(self) -> None:
        def build(ui: Ui) -> None:
            names, chosen = names_of(ui), ui.state("Ada")
            name = chosen.map(names.get)
            self.assertEqual(name.get(), "Ada")
            count = chosen.map(lambda _: len(names.all()))
            self.assertEqual(count.get(), 2)
            # Its own.
            names.map(lambda all_names: len(all_names) == len(names.all()))

        expected = [(2, "Signal.map", RECORDS), (4, "Signal.map", RECORDS)]
        self.assertEqual(errors(build), expected)

    def test_a_line_is_told_of_once(self) -> None:
        def build(ui: Ui) -> None:
            amount, tip = ui.state(100), ui.state(10)
            for _ in range(3):
                amount.map(lambda n: n + tip.get() + tip.get())
            amount.map(lambda n: n - tip.get())

        expected = [(3, "Signal.map", STATE), (4, "Signal.map", STATE)]
        self.assertEqual(errors(build), expected)

    def test_inputs_and_nested_functions_are_read(self) -> None:
        def build(ui: Ui) -> None:
            a, b = ui.state(1), ui.state(2)
            twice = b.map(lambda n: n + b.get())
            both = a.combine(twice, lambda _a, _b: a.get() + twice.get())
            self.assertEqual(both.get(), 5)
            b.set(3)
            self.assertEqual(both.get(), 7)
            # A signal that is made within a function has inputs of its own.
            nested = a.map(lambda _: b.map(lambda n: n + b.get()).signal_id is not None)
            self.assertTrue(nested.get())
            # One that is also read there hides an input.
            hidden = a.map(lambda n: n + b.map(lambda n: -n).get())
            self.assertEqual(hidden.get(), -2)

        self.assertEqual(errors(build), [(11, "Signal.map", SIGNAL)])

    def test_a_wrong_change_and_an_exception_are_one_error(self) -> None:
        def build(ui: Ui) -> None:
            a, b = ui.state(1), ui.state(2)
            a.map(lambda _: b.update(lambda n: n + 1))
            with self.assertRaises(ZeroDivisionError):
                a.map(lambda n: n / 0)
            self.assertEqual(b.get(), 2)

        text = (
            "nothing can be changed while a signal, a text of a row or an order is "
            "computed"
        )
        self.assertEqual(errors(build), [(2, "State.update", text)])

    def test_it_is_told_once_and_not_at_each_change(self) -> None:
        log: list[Error] = []

        def interface(ui: Ui) -> Iterator[None]:
            amount, tip = ui.state(100), ui.state(10)
            share = amount.map(lambda n: n + tip.get() if n > 100 else n)
            label = ui.label().text(share.map(str))
            ui.window().child(label)
            yield
            for _ in range(3):
                amount.update(lambda n: n + 1)
                yield
            self.assertIn("113", support.described(label))

        support.run(interface, log.append)
        self.assertEqual([error.message for error in log], [STATE])

    def test_a_signal_in_a_row_is_told_of_once_for_all_rows(self) -> None:
        log: list[Error] = []

        def interface(ui: Ui) -> Iterator[None]:
            names, unit = names_of(ui), ui.state("kB")

            def row(name: Signal[str]) -> Label:
                return ui.label().text(name.map(lambda name: name + unit.get()))

            ui.window().child(ui.list().height(200).records(names, row))
            yield
            names.put("Cleo")
            yield
            yield

        support.run(interface, log.append)
        self.assertEqual([error.message for error in log], [STATE])

    def test_what_computes_no_signal_reads_what_it_likes(self) -> None:
        log: list[Error] = []
        seen: set[str] = set()

        def interface(ui: Ui) -> Iterator[None]:
            names, unit = names_of(ui), ui.state("kB")
            size = unit.map(len)

            def see(what: str) -> None:
                self.assertEqual(len(unit.get()), size.get())
                self.assertEqual((len(names.all()), names.get("Ada")), (2, "Ada"))
                seen.add(what)

            def row(name: Signal[str]) -> Label:
                see("row")
                return ui.label().text(name.get())

            def cells(name: str) -> list[str]:
                see("cells")
                return [name]

            def order(name: str) -> str:
                see("order")
                return name

            def handler() -> None:
                see("handler")
                ui.post(see, "posted")
                names.sort(key=order, reverse=True)
                # A function that computes, called from here.
                self.assertEqual(unit.map(len).get(), 2)

            see("build")
            ui.window().child(ui.list().records(names, row))
            table = ui.table().child(ui.table_column()).records(names, cells)
            ui.window().child(table)
            host = ui.native_host().follow(size, lambda _: see("follow"))
            ui.window().child(host)
            button = ui.button().on_click(handler)
            ui.window().child(button)
            yield
            support.perform(button, "click")
            yield
            yield

        support.run(interface, log.append)
        self.assertEqual(log, [])
        expected = {"build", "row", "cells", "follow", "handler", "posted", "order"}
        self.assertEqual(seen, expected)


class SelectedTest(unittest.TestCase):
    def test_the_selected_records_are_a_signal_that_follows_both(self) -> None:
        def build(ui: Ui) -> None:
            all_files = [File("a", 4), File("b", 3), File("c", 2), File("d", 1)]
            files = ui.records(all_files, key=lambda file: file.name)
            chosen: State[list[str]] = ui.state(["c", "a", "x", "c"])
            runs = []

            def text(found: list[File]) -> str:
                runs.append(1)
                return " ".join(f"{file.name}{file.size}" for file in found)

            shown = files.selected(chosen).map(text)
            # In the order of the records, each once, and none for a key that there is
            # not.
            self.assertEqual(shown.get(), "a4 c2")
            files.update("c", lambda file: replace(file, size=9))
            self.assertEqual(shown.get(), "a4 c9")
            # The same object, changed in place.
            all_files[0].size = 5
            files.put(all_files[0])
            self.assertEqual(shown.get(), "a5 c9")
            files.sort(key=lambda file: file.name, reverse=True)
            self.assertEqual(shown.get(), "c9 a5")
            files.remove("a")
            self.assertEqual(shown.get(), "c9")
            files.put(File("x", 1))
            self.assertEqual(shown.get(), "c9 x1")
            chosen.set(["b"])
            self.assertEqual(shown.get(), "b3")
            self.assertIs(files.selected(chosen).get()[0], all_files[1])
            chosen.set([])
            self.assertEqual(shown.get(), "")
            # Without a selection no change of a record is a change.
            before = len(runs)
            files.update("b", lambda file: replace(file, size=7))
            self.assertEqual(shown.get(), "")
            self.assertEqual(len(runs), before)

        self.assertEqual(errors(build), [])

    def test_something_else_than_keys_is_an_error(self) -> None:
        def build(ui: Ui) -> None:
            names, one = names_of(ui), ui.state("Ada")
            found = names.selected(one)  # type: ignore[arg-type]  # pyright: ignore[reportArgumentType]
            self.assertEqual(found.get(), [])
            names.selected(["Ada"])  # type: ignore[arg-type]  # pyright: ignore[reportArgumentType]

        expected = [
            (2, "Records.selected", "takes keys in a list of str, not 'Ada'"),
            (4, "Records.selected", "takes a signal of keys, not ['Ada']"),
        ]
        self.assertEqual(errors(build), expected)


if __name__ == "__main__":
    unittest.main()
