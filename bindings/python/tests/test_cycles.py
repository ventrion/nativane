"""A function of the application that raises keeps none of its objects alive: without
the garbage collector, as a cycle through the traceback would need it."""

from __future__ import annotations

import contextlib
import gc
import io
import unittest
import weakref
from collections.abc import Callable, Iterator

import support

from nativane import App, Error, InterfaceError, State, Ui


class Token:
    pass


class Failing(unittest.TestCase):
    def setUp(self) -> None:
        self.made: weakref.WeakSet[Token] = weakref.WeakSet()
        self.told = 0
        gc.collect()
        gc.disable()
        self.addCleanup(gc.enable)

    def fail_with_a_token(self, *_arguments: object) -> str:
        """A function of the application with an object of its own, which raises."""
        token = Token()
        self.made.add(token)
        raise ValueError(type(token).__name__)

    def frees(self, start: Callable[[Ui], object], errors: int = 1) -> None:
        """Runs what `start` sets off, and expects nothing of it to be left once the
        handler for errors, which keeps nothing, has returned."""

        def tell(_error: Error) -> None:
            self.told += 1

        def interface(ui: Ui) -> Iterator[None]:
            ui.window()
            yield
            then = start(ui)
            if callable(then):
                yield
                then()
            yield from support.until(lambda: self.told >= errors)
            yield
            self.assertEqual(self.told, errors)
            self.assertEqual(len(self.made), 0)

        support.run(interface, tell)

    def test_a_handler(self) -> None:
        def start(ui: Ui) -> object:
            button = ui.button()
            ui.window().child(button)
            button.on_click(self.fail_with_a_token)
            return lambda: support.perform(button, "click")

        self.frees(start)

    def test_a_handler_with_a_value(self) -> None:
        def start(ui: Ui) -> object:
            field = ui.text_input()
            ui.window().child(field)
            field.on_change(self.fail_with_a_token)
            return lambda: support.perform(field, "type a")

        self.frees(start)

    def test_a_posted_function_and_a_paste(self) -> None:
        def start(ui: Ui) -> None:
            ui.post(self.fail_with_a_token)
            ui.paste_text(self.fail_with_a_token)

        self.frees(start, errors=2)

    def test_map_and_combine_that_raise_later(self) -> None:
        def start(ui: Ui) -> None:
            count = ui.state(0)
            label = ui.label()

            def fails_later(*numbers: int) -> str:
                return self.fail_with_a_token() if numbers[0] else ""

            label.text(count.map(fails_later))
            ui.label().text(count.combine(count, fails_later))
            count.set(1)

        self.frees(start, errors=2)

    def test_map_and_update_that_raise_at_once(self) -> None:
        def start(ui: Ui) -> None:
            count = ui.state("")
            for call in (
                lambda: count.map(self.fail_with_a_token),
                lambda: count.combine(count, self.fail_with_a_token),
                lambda: count.update(self.fail_with_a_token),
            ):
                try:
                    call()
                except ValueError:
                    self.told += 1

        self.frees(start, errors=3)

    def test_the_functions_of_records(self) -> None:
        def start(ui: Ui) -> None:
            records = ui.records(["a", "b"], key=str)
            for call in (
                lambda: ui.records(["a"], key=self.fail_with_a_token),
                lambda: records.sort(key=self.fail_with_a_token),
                lambda: records.update("a", self.fail_with_a_token),
            ):
                try:
                    call()
                except ValueError:
                    self.told += 1
            table = ui.table().child(ui.table_column())
            ui.window().child(table)
            table.records(records, self.fail_with_a_token)  # type: ignore[arg-type]

        self.frees(start, errors=4)

    def test_what_raises_within_a_handler(self) -> None:
        def start(ui: Ui) -> None:
            records = ui.records(["a", "b"], key=str)
            count = ui.state("")
            for call in (
                lambda: count.map(self.fail_with_a_token),
                lambda: count.update(self.fail_with_a_token),
                lambda: records.sort(key=self.fail_with_a_token),
                lambda: records.update("a", self.fail_with_a_token),
                lambda: ui.records(["a"], key=self.fail_with_a_token),
            ):
                ui.post(call)

        self.frees(start, errors=5)

    def test_the_value_of_a_bound_property(self) -> None:
        def start(ui: Ui) -> None:
            state: State[object] = ui.state("")

            class Fails(str):
                def encode(inner, *_arguments: object) -> bytes:
                    self.fail_with_a_token()
                    return b""

            ui.label().text(state)  # type: ignore[arg-type]
            state.set(Fails("a"))

        self.frees(start)

    def test_the_function_that_builds_the_interface(self) -> None:
        def raises(_ui: Ui) -> None:
            self.fail_with_a_token()

        def through_map(ui: Ui) -> None:
            ui.state(1).map(self.fail_with_a_token)

        def with_a_wrong_call(ui: Ui) -> None:
            ui.column().gap(-1)
            self.fail_with_a_token()

        for build in (raises, through_map, with_a_wrong_call):
            with self.subTest(build.__name__):
                try:
                    App(support.ID).run(build)
                except (ValueError, InterfaceError):
                    pass
                else:
                    self.fail("nothing is raised")
                self.assertEqual(len(self.made), 0)

    def test_the_handler_for_errors_that_raises(self) -> None:
        def tell(_error: Error) -> None:
            self.told += 1
            self.fail_with_a_token()

        def interface(ui: Ui) -> Iterator[None]:
            ui.window()
            yield
            ui.post(self.fail_with_a_token)
            yield from support.until(lambda: self.told > 0)
            yield
            self.assertEqual(len(self.made), 0)

        with contextlib.redirect_stderr(io.StringIO()):
            support.run(interface, tell)


if __name__ == "__main__":
    unittest.main()
