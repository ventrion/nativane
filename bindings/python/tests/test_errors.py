"""Where errors and exceptions go."""

from __future__ import annotations

import concurrent.futures
import contextlib
import functools
import io
import operator
import os
import sys
import threading
import traceback
import unittest
from collections.abc import Callable, Iterator
from typing import Any

from support import ID, perform, run

from nativane import App, Error, InterfaceError, RunError, State, Ui


def line_of(function: Callable[..., object], offset: int) -> int:
    return function.__code__.co_firstlineno + offset


class WhileTheInterfaceIsBuilt(unittest.TestCase):
    def test_all_wrong_calls_are_raised_together(self) -> None:
        def build(ui: Ui) -> None:
            ui.window().child(
                ui.column()
                .gap(-1)
                .child(ui.label().text(3))  # type: ignore[arg-type]
                .padding(
                    -2,
                )
            )

        with self.assertRaises(InterfaceError) as raised:
            App(ID).run(build)
        errors = raised.exception.exceptions
        places = [
            (e.receiver, e.method, (e.lineno or 0) - line_of(build, 0))
            for e in errors
            if isinstance(e, Error)
        ]
        # Python makes the argument of `child` before it calls that.
        self.assertEqual(
            places,
            [("Column", "gap", 3), ("Label", "text", 4), ("Column", "padding", 5)],
        )
        file = {e.filename for e in errors if isinstance(e, Error)}
        self.assertEqual(file, {__file__})

    def test_a_label_names_one_node_that_can_have_a_name(self) -> None:
        def build(ui: Ui) -> None:
            city, first = ui.text_input(), ui.label().text("City")
            ui.window().child(ui.column().child(first.names(city)).child(city))
            ui.label().names(city)
            ui.label().names(ui.separator())
            ui.label().names("city")  # type: ignore[arg-type]

        with self.assertRaises(InterfaceError) as raised:
            App(ID).run(build)
        errors = [str(error) for error in raised.exception.exceptions]
        expected = [
            "Label.names: another Label names this TextInput already",
            'Label.names: property "names" takes no Separator',
            "Label.names: takes a node, not 'city'",
        ]
        self.assertEqual(len(errors), len(expected))
        for error, part in zip(errors, expected, strict=True):
            self.assertIn(part, error)

    def test_an_exception_of_the_function_leaves_run_as_it_is(self) -> None:
        def build(ui: Ui) -> None:
            ui.window()
            raise FileNotFoundError("notes.txt")

        with self.assertRaises(FileNotFoundError):
            App(ID).run(build)

    def test_an_exception_comes_after_the_wrong_calls(self) -> None:
        def build(ui: Ui) -> None:
            ui.row().gap(-1)
            raise FileNotFoundError("notes.txt")

        caught: list[BaseException] = []
        try:
            App(ID).run(build)
        except* FileNotFoundError as group:
            caught.extend(group.exceptions)
        except* Error as group:
            self.assertIsInstance(group, InterfaceError)
            caught.extend(group.exceptions)
        self.assertEqual([type(e) for e in caught], [FileNotFoundError, Error])

        with self.assertRaises(RunError):
            App(ID).run(build)

    def test_the_end_of_the_program_is_no_error(self) -> None:
        def build(ui: Ui) -> None:
            ui.row().gap(-1)
            sys.exit(3)

        with contextlib.redirect_stderr(io.StringIO()) as printed:
            with self.assertRaises(SystemExit) as raised:
                App(ID).run(build)
        self.assertEqual(raised.exception.code, 3)
        # The wrong calls cannot be in it.
        line = f"nativane: {__file__}:{line_of(build, 1)}: Row.gap: "
        self.assertTrue(printed.getvalue().startswith(line), printed.getvalue())
        self.assertEqual(printed.getvalue().count("\n"), 1)

    def test_other_reasons_not_to_start(self) -> None:
        with self.assertRaisesRegex(RunError, "make one with `ui.window"):
            App(ID).run(lambda ui: ui.label())
        with self.assertRaisesRegex(RunError, "cannot start: .*org.example.Notes"):
            App("notes").run(lambda ui: ui.window())

    def test_wrong_arguments_are_named(self) -> None:
        def build(ui: Ui) -> None:
            window = ui.window()
            column = ui.column()
            window.child(None)  # type: ignore[arg-type]
            column.children(["text"])  # type: ignore[list-item]
            column.child(ui.window())  # type: ignore[arg-type]
            column.insert(-1, ui.label())
            column.insert(5, ui.label())
            ui.button().on_click(None)  # type: ignore[arg-type]
            ui.post(5)  # type: ignore[arg-type]

        with self.assertRaises(InterfaceError) as raised:
            App(ID).run(build)
        messages = [str(e).split(": ", 1)[1] for e in raised.exception.exceptions]
        self.assertEqual(
            messages,
            [
                "Window.child: takes a node, not None",
                "Column.children: takes a node, not 'text'",
                "Column.child: a Window cannot be a child of a Column",
                "Column.insert: takes a position counted from 0, not -1",
                "Column.insert: index 5 is past the end of 0 children",
                "Button.on_click: takes a function, not None (is it called here, as in "
                "`save()`, instead of named?)",
                "Ui.post: takes a function, not 5",
            ],
        )

    def test_a_function_that_fails_at_once_fails_the_map(self) -> None:
        def build(ui: Ui) -> None:
            ui.window()
            count = ui.state(0)
            with self.assertRaises(ZeroDivisionError):
                count.map(lambda n: 1 // n)
            # The application goes on, as with any exception that is caught.
            ui.quit()

        App(ID).run(build)

    def test_a_handle_that_could_not_be_made_is_one_error(self) -> None:
        kept: list[Ui] = []

        def interface(ui: Ui) -> Iterator[None]:
            kept.append(ui)
            ui.window()
            yield

        run(interface)
        with contextlib.redirect_stderr(io.StringIO()) as printed:
            label = kept[0].label()
            state = kept[0].state(0)
            label.text("x").text(state.map(str))
            state.set(1)
        lines = printed.getvalue().splitlines()
        self.assertEqual(
            [line.split(": ", 2)[2] for line in lines],
            [f"Ui.{name}: the application has ended" for name in ("label", "state")],
        )


class ThePlace(unittest.TestCase):
    """The line of an error if the application has given a method of the binding to
    the binding itself, or to something else."""

    def lines(self, interface: Callable[[Ui], Iterator[None]]) -> list[int | None]:
        """The lines of the errors, counted from the first one of the interface."""
        errors: list[Error] = []
        run(interface, errors.append)
        for error in errors:
            if error.lineno is None:
                self.assertIsNone(error.filename)
                self.assertTrue(str(error).startswith(error.receiver), str(error))
            else:
                self.assertEqual(error.filename, __file__)
        return [e.lineno and e.lineno - line_of(interface, 0) for e in errors]

    def test_a_method_given_to_the_binding(self) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            label, old = ui.label(), ui.label()
            text: Callable[..., Any] = label.text
            button = ui.button().on_click(functools.partial(text, 5))
            ui.window().child(ui.column().children([label, button, old]))
            yield
            perform(button, "click")
            yield
            old.destroy()
            ui.post(text, 5)
            ui.post(old.destroy)
            ui.post(ui.post, text, 5)
            yield
            yield
            count = ui.state(5)
            count.update(text)
            count.map(text)
            yield

        self.assertEqual(self.lines(interface), [3, 9, 10, 11, 15, 16])

    def test_a_method_given_to_a_thread_has_no_place(self) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            ui.window()
            count = ui.state(0)
            yield
            thread = threading.Thread(target=count.set, args=[1])
            thread.start()
            thread.join()
            with concurrent.futures.ThreadPoolExecutor(1) as pool:
                pool.submit(count.set, 1)
                pool.submit(lambda: count.set(1))
            yield
            yield

        self.assertEqual(self.lines(interface), [None, None, 9])

    def test_a_method_that_the_standard_library_calls(self) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            ui.window()
            other = ui.window()
            yield
            with contextlib.closing(other):
                other.close()
                yield

        self.assertEqual(self.lines(interface), [4])

    def test_a_method_given_to_the_application(self) -> None:
        def inner(ui: Ui) -> None:
            ui.window()
            ui.post(lambda: ui.row().gap(-1))
            ui.post(ui.quit)

        def outer(ui: Ui) -> None:
            text: Callable[[object], object] = ui.label().text  # type: ignore[assignment]
            App(ID).on_error(text).run(inner)

        errors: list[object] = []
        starts: list[Callable[[], None]] = [
            lambda: App(ID).run(outer),
            lambda: App(ID).run(operator.methodcaller("post", 5)),
        ]
        for start in starts:
            with self.assertRaises(InterfaceError) as raised:
                start()
            errors.extend(raised.exception.exceptions)
        self.assertEqual(
            [(e.method, e.lineno) for e in errors if isinstance(e, Error)],
            [("text", line_of(outer, 2)), ("post", line_of(outer, 7))],
        )


class WhileItRuns(unittest.TestCase):
    def test_an_exception_in_a_handler_goes_to_the_error_handler(self) -> None:
        errors: list[Error] = []

        def interface(ui: Ui) -> Iterator[None]:
            def fail() -> None:
                raise ValueError("no such note")

            button = ui.button().on_click(fail)
            ui.window().child(button)
            yield
            perform(button, "click")
            yield
            # It goes on.
            perform(button, "click")
            yield

        run(interface, errors.append)
        self.assertEqual(len(errors), 2)
        error = errors[0]
        self.assertEqual((error.receiver, error.method), ("Button", "on_click"))
        self.assertEqual(error.lineno, line_of(interface, 4))
        self.assertIn("ValueError: no such note", str(error))
        cause = error.__cause__
        self.assertIsInstance(cause, ValueError)
        assert cause is not None
        # Its traceback begins in the application.
        frames = traceback.extract_tb(cause.__traceback__)
        self.assertEqual([frame.name for frame in frames], ["fail"])

    def test_without_an_error_handler_it_is_printed_with_its_traceback(self) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            def fail() -> None:
                raise ValueError("no such note")

            button = ui.button().on_click(fail)
            ui.window().child(button)
            yield
            perform(button, "click")
            yield

        with contextlib.redirect_stderr(io.StringIO()) as printed:
            run(interface)
        text = printed.getvalue()
        line = line_of(interface, 4)
        place = f"nativane: {__file__}:{line}: Button.on_click: "
        self.assertTrue(text.startswith(place), text)
        self.assertIn('raise ValueError("no such note")', text)
        self.assertNotIn("_callbacks.py", text)

    def test_functions_that_compute_and_that_are_posted(self) -> None:
        errors: list[Error] = []

        def interface(ui: Ui) -> Iterator[None]:
            count = ui.state(1)
            inverse = count.map(lambda n: 6 // n)
            label = ui.label().text(inverse.map(str))
            ui.window().child(label)
            yield
            count.set(0)
            yield
            # It keeps the value.
            self.assertEqual(inverse.get(), 6)
            count.set(2)
            self.assertEqual(inverse.get(), 3)
            ui.post(int, "x")
            yield
            yield

        run(interface, errors.append)
        found = [(e.receiver, e.method, type(e.__cause__)) for e in errors]
        self.assertEqual(
            found, [("Signal", "map", ZeroDivisionError), ("Ui", "post", ValueError)]
        )

    def test_the_error_handler_may_set_a_state(self) -> None:
        shown: list[State[str]] = []

        def handle(error: Error) -> None:
            shown[0].set(str(error.__cause__))

        def interface(ui: Ui) -> Iterator[None]:
            shown.append(ui.state(""))
            count = ui.state(1)
            ui.window().child(ui.label().text(count.map(lambda n: str(1 // n))))
            yield
            # Also if the error comes while a signal is computed.
            count.set(0)
            yield
            yield
            self.assertIn("by zero", shown[0].get())

        with contextlib.redirect_stderr(io.StringIO()) as printed:
            run(interface, handle)
        self.assertEqual(printed.getvalue(), "")

    def test_an_error_that_comes_too_late_for_the_handler_is_printed(self) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            def closed() -> None:
                thread = threading.Thread(target=lambda: ui.label())
                thread.start()
                thread.join()

            ui.window().on_closed(closed)
            yield

        # The handler would get it in the next turn, which never comes.
        with contextlib.redirect_stderr(io.StringIO()) as printed:
            run(interface, lambda error: None)
        self.assertIn("Ui.label: the application belongs", printed.getvalue())

    def test_an_error_handler_that_fails(self) -> None:
        def handle(error: Error) -> None:
            raise KeyError("in the handler")

        def interface(ui: Ui) -> Iterator[None]:
            ui.window()
            yield
            ui.row().gap(-1)
            yield

        with contextlib.redirect_stderr(io.StringIO()) as printed:
            run(interface, handle)
        text = printed.getvalue()
        self.assertIn('Row.gap: property "gap" takes numbers >= 0, not -1', text)
        self.assertIn("KeyError: 'in the handler'", text)

    def test_sys_exit_in_a_handler_ends_the_application(self) -> None:
        order: list[str] = []

        def interface(ui: Ui) -> Iterator[None]:
            button = ui.button().on_click(lambda: sys.exit(4))
            ui.window().child(button).on_closed(lambda: order.append("closed"))
            yield
            perform(button, "click")
            yield
            yield
            order.append("goes on")
            yield

        with self.assertRaises(SystemExit) as raised:
            run(interface)
        self.assertEqual(raised.exception.code, 4)
        self.assertEqual(order, ["closed"])

    def test_an_application_does_not_run_in_a_handler_of_another(self) -> None:
        errors: list[Error] = []

        def interface(ui: Ui) -> Iterator[None]:
            ui.window()
            ui.post(lambda: App(ID).run(lambda ui: ui.window()))
            yield
            yield

        run(interface, errors.append)
        self.assertIn("cannot run inside a handler", str(errors[0]))

    def test_nothing_is_told_without_a_console(self) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            ui.window()
            yield
            ui.row().gap(-1)
            yield

        old, sys.stderr = sys.stderr, None
        try:
            run(interface)
        finally:
            sys.stderr = old


if __name__ == "__main__":
    assert os.path.isabs(__file__)
    unittest.main()
