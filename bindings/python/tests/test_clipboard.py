"""Copying a text and pasting one."""

from __future__ import annotations

import threading
import unittest
from collections.abc import Iterator
from typing import Any

import support

from nativane import Error, State, Ui


class Clipboard(unittest.TestCase):
    def test_what_is_copied_is_pasted_later_and_once(self) -> None:
        found: list[str] = []

        def interface(ui: Ui) -> Iterator[None]:
            ui.window()
            ui.copy_text("a\r\nb\u00fc\U0001f600")
            ui.paste_text(found.append)
            yield
            yield from support.until(lambda: bool(found))
            ui.copy_text("")
            ui.paste_text(found.append)
            self.assertEqual(found, ["a\nb\u00fc\U0001f600"])
            yield from support.until(lambda: len(found) > 1)
            yield
            # Comes too late.
            ui.quit()
            ui.paste_text(found.append)

        support.run(interface)
        self.assertEqual(found, ["a\nb\u00fc\U0001f600", ""])

    def test_what_is_wrong_goes_to_the_error_handler(self) -> None:
        errors: list[Error] = []
        never: list[str] = []

        def interface(ui: Ui) -> Iterator[None]:
            ui.window()
            yield

            def fail(_text: str) -> None:
                raise ValueError("bad text")

            def copies(number: int) -> int:
                ui.copy_text("computed")
                return number

            def pastes(number: int) -> str:
                ui.paste_text(never.append)
                return str(number)

            ui.copy_text(5)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
            ui.copy_text(b"secret")  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
            ui.copy_text("secret\ud800")
            ui.paste_text("text")  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
            thread = threading.Thread(target=lambda: ui.copy_text("elsewhere"))
            thread.start()
            thread.join()
            yield
            ui.paste_text(fail)
            yield from support.until(lambda: len(errors) == 6)
            # Nothing that computes may use it, whether the library knows or not.
            ui.state(1).map(copies)
            ui.records([1], key=pastes)
            yield
            yield

        support.run(interface, errors.append)
        refused = (
            "nothing can be changed while a signal, a text of a row or an order is "
            "computed"
        )
        self.assertEqual(
            [f"{error.receiver}.{error.method}: {error.message}" for error in errors],
            [
                "Ui.copy_text: takes a str, not int",
                "Ui.copy_text: takes a str, not bytes",
                "Ui.copy_text: takes a str without halves of surrogate pairs",
                "Ui.paste_text: takes a function, not a str",
                "Ui.copy_text: the application belongs to another thread: hand a "
                "function that does this to `ui.post`",
                "Ui.paste_text: the function has raised ValueError: bad text",
                f"Ui.copy_text: {refused}",
                f"Ui.paste_text: {refused}",
            ],
        )
        # Nothing of what was to be copied gets into an error, also not through an
        # exception that it carries.
        for error in errors[:3]:
            self.assertNotIn("secret", repr(error) + str(error))
            self.assertIsNone(error.__cause__)
            self.assertIsNone(error.__context__)
        self.assertEqual(never, [])

    def test_no_error_shows_what_was_pasted(self) -> None:
        errors: list[Error] = []
        secret = "hunter2"
        pasted_into: list[int] = []

        def interface(ui: Ui) -> Iterator[None]:
            window = ui.window()
            column = ui.column()
            label = ui.label()
            button = ui.button()
            count: State[object] = ui.state(0)
            column.gap(count)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
            records = ui.records(["a"], key=lambda record: record)
            listed = ui.list()
            listed.records(records, lambda _: ui.label())
            window.child(column.child(label).child(button).child(listed))
            yield
            # Whatever a text can be handed to, as if it were the handler of another
            # one: none of these takes it.
            handlers: list[Any] = [
                column.gap,
                button.enabled,
                column.align,
                count.set,
                count.update,
                count.map,
                button.on_click,
                column.child,
                column.children,
                records.set,
                listed.scroll_into_view,
                ui.post,
                ui.paste_text,
                lambda text: button.enabled(text),
                lambda text: records.sort(key=text),
                lambda text: records.sort(key=len, reverse=text),
                lambda text: records.insert(text, "b"),
                lambda text: listed.records(text, str),  # type: ignore[arg-type]
            ]
            # Not an error, so it goes on to show the value.
            self.assertEqual(repr(ui.state("shown")), "<State 'shown'>")
            pasted_into.append(len(handlers))
            ui.copy_text(secret)
            for handler in handlers:
                ui.paste_text(handler)
            # `scroll_into_view` takes no argument, so that one is an exception.
            yield from support.until(lambda: len(errors) >= len(handlers))
            yield

        support.run(interface, errors.append)
        self.assertEqual([len(errors)], pasted_into)
        for error in errors:
            self.assertNotIn(secret, str(error) + repr(error))
        said = [error.message for error in errors]
        self.assertIn('property "gap" takes a number, not a str', said)
        self.assertIn("takes a function, not a str", said)


if __name__ == "__main__":
    unittest.main()
