"""``follow`` of a ``NativeHost``: the contract in section 10 of the architecture
document."""

from __future__ import annotations

import gc
import threading
import unittest
import weakref
from collections.abc import Iterator
from typing import Any

from support import ID, run

from nativane import App, Error, InterfaceError, Signal, Ui
from nativane._callbacks import held


class Thing:
    """Something that a function of the application holds."""

    def touch(self, *_values: object) -> None: ...


class Follow(unittest.TestCase):
    def test_it_runs_once_the_interface_is_built_and_after_each_change(self) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            seen: list[object] = []
            level, other = ui.state(1), ui.state(10)
            host = ui.native_host()
            ui.window().child(host)
            self.assertIs(host.follow(level, seen.append), host)
            host.follow(
                level.map(lambda n: n > 5), lambda n: seen.append((n, other.get()))
            )
            level.set(2)
            self.assertEqual(seen, [])
            yield
            self.assertEqual(seen, [2, (False, 10)])
            level.set(3)
            level.set(4)
            self.assertEqual(len(seen), 2)
            yield
            self.assertEqual(seen[2:], [4])
            other.set(20)
            yield
            self.assertEqual(seen[3:], [])
            level.set(6)
            yield
            self.assertEqual(seen[3:], [6, (True, 20)])

        run(interface)

    def test_it_may_set_what_it_follows(self) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            seen: list[int] = []
            level = ui.state(0)

            def show(value: int) -> None:
                seen.append(value)
                level.set(min(value + 1, 3))

            ui.window().child(ui.native_host().follow(level, show))
            yield
            self.assertEqual(seen, [0, 1, 2, 3])

        run(interface)

    def test_it_ends_with_the_node(self) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            seen: list[int] = []
            level = ui.state(0)
            column = ui.column()
            ui.window().child(column)
            # In no window so far.
            host = ui.native_host().follow(level, seen.append)
            yield
            column.child(host.visible(False))
            level.set(1)
            yield
            host.detach()
            level.set(2)
            yield
            self.assertEqual(seen, [0, 1, 2])
            level.set(3)
            host.destroy()
            yield
            self.assertEqual(seen, [0, 1, 2])

            last = ui.native_host()

            def show(value: int) -> None:
                last.destroy()
                level.set(4)
                seen.append(value)

            last.follow(level, show)
            yield
            level.set(5)
            yield
            self.assertEqual(seen, [0, 1, 2, 3])

        run(interface)

    def test_wrong_calls(self) -> None:
        def build(ui: Ui) -> None:
            level = ui.state(0)
            host = ui.native_host()
            ui.window().child(host)
            host.follow(5, print)  # type: ignore[arg-type]
            host.follow(level, "show")  # type: ignore[arg-type]
            host.follow(level, print())  # type: ignore[arg-type]
            gone = ui.native_host()
            gone.destroy()
            gone.follow(level, print)

            def inner(other: Ui) -> None:
                other.window().child(other.native_host().follow(level, print))

            with self.assertRaises(InterfaceError) as raised:
                App(ID).run(inner)
            (error,) = raised.exception.exceptions
            self.assertRegex(str(error), r"test_follow\.py:\d+: NativeHost\.follow: ")

        with self.assertRaises(InterfaceError) as raised:
            App(ID).run(build)
        errors = [
            error for error in raised.exception.exceptions if isinstance(error, Error)
        ]
        self.assertEqual({error.method for error in errors}, {"follow"})
        messages = [error.message for error in errors]
        self.assertEqual(messages[0], "takes a signal, not 5")
        self.assertEqual(messages[1], "takes a function, not 'show'")
        self.assertRegex(messages[2], "^takes a function, not None ")
        self.assertRegex(messages[3], "destroyed")
        self.assertEqual(len(messages), 4)

    def test_a_signal_without_a_value_and_another_thread(self) -> None:
        errors: list[Error] = []

        def interface(ui: Ui) -> Iterator[None]:
            seen: list[int] = []
            level = ui.state(0)
            host = ui.native_host()
            ui.window().child(host)
            nothing: list[Signal[Any]] = []

            def elsewhere() -> None:
                host.follow(level, seen.append)
                nothing.append(level.map(abs))

            yield
            thread = threading.Thread(target=elsewhere)
            thread.start()
            thread.join()
            host.follow(nothing[0], seen.append)
            level.set(1)
            yield
            yield
            self.assertEqual(seen, [])

        run(interface, errors.append)
        methods = [f"{error.receiver}.{error.method}" for error in errors]
        self.assertEqual(methods, ["NativeHost.follow", "Signal.map"])

    def test_an_exception_goes_to_the_error_handler(self) -> None:
        errors: list[Error] = []
        seen: list[int] = []

        def interface(ui: Ui) -> Iterator[None]:
            level = ui.state(0)
            row = ui.row()

            def show(value: int) -> None:
                seen.append(value)
                if value == 1:
                    row.gap(-1)
                elif value < 3:
                    raise ValueError(value)

            ui.window().child(row.child(ui.native_host().follow(level, show)))
            for value in 1, 2, 3:
                yield
                level.set(value)
            yield

        run(interface, errors.append)
        self.assertEqual(seen, [0, 1, 2, 3])
        methods = [f"{error.receiver}.{error.method}" for error in errors]
        expected = ["NativeHost.follow", "Row.gap", "NativeHost.follow"]
        self.assertEqual(methods, expected)
        self.assertIsInstance(errors[0].__cause__, ValueError)
        self.assertEqual(errors[2].message, "the function has raised ValueError: 2")


class WithoutCollector(unittest.TestCase):
    """What goes, goes because nothing refers to it any more."""

    def setUp(self) -> None:
        gc.collect()
        gc.disable()
        self.addCleanup(gc.enable)
        self.held = held()

    def tearDown(self) -> None:
        self.assertEqual(held(), self.held)

    def test_it_is_released_with_the_node_and_at_the_end(self) -> None:
        things: list[weakref.ref[object]] = []

        def follow(ui: Ui) -> Any:
            """The function holds the host, and so itself, and the signal."""
            thing = Thing()
            things.append(weakref.ref(thing))
            level = ui.state(0)
            host = ui.native_host()
            derived = level.map(lambda n: n + 1)
            host.follow(derived, lambda n: thing.touch(ui, host, level, derived))
            return host

        def interface(ui: Ui) -> Iterator[None]:
            column = ui.column()
            ui.window().child(column)
            column.child(follow(ui))
            follow(ui)
            yield
            column.clear()
            self.assertEqual([thing() is None for thing in things], [True, False])
            # A call that is refused keeps nothing.
            gone = ui.native_host()
            gone.destroy()
            thing = Thing()
            gone.follow(ui.state(0), thing.touch)
            things.append(weakref.ref(thing))
            del thing
            yield
            self.assertIsNone(things[2]())

        run(interface, lambda error: None)
        self.assertEqual([thing() for thing in things], [None] * 3)

    def test_nothing_is_left_of_one_that_raises(self) -> None:
        made: weakref.WeakSet[Thing] = weakref.WeakSet()
        told: list[str] = []

        def show(value: int) -> None:
            thing = Thing()
            made.add(thing)
            raise ValueError(value)

        def interface(ui: Ui) -> Iterator[None]:
            level = ui.state(0)
            ui.window().child(ui.native_host().follow(level, show))
            yield
            level.set(1)
            yield
            self.assertEqual(len(made), 0)

        run(interface, lambda error: told.append(error.method))
        self.assertEqual(told, ["follow", "follow"])


if __name__ == "__main__":
    unittest.main()
