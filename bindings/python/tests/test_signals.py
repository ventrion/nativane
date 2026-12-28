"""Values, signals and what a property takes."""

from __future__ import annotations

import enum
import unittest
from collections import UserList, deque
from collections.abc import Iterator

from support import described, run

from nativane import (
    Align,
    App,
    Insets,
    InterfaceError,
    Justify,
    Length,
    Signal,
    State,
    Ui,
)


def refusal(build: object) -> list[str]:
    """The errors of an interface, without their places."""
    try:
        App("dev.nativane.Test").run(build)  # type: ignore[arg-type]
    except InterfaceError as error:
        return [str(one).split(": ", 1)[1] for one in error.exceptions]
    raise AssertionError("it was not refused")


class Signals(unittest.TestCase):
    def test_a_property_follows_a_signal_until_it_is_set(self) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            count = ui.state(1)
            label = ui.label().text(count.map(str))
            ui.window().child(label)
            self.assertEqual(described(label), 'Label text=String("1")')
            yield
            count.set(2)
            self.assertEqual(count.get(), 2)
            yield
            self.assertEqual(described(label), 'Label text=String("2")')
            label.text("fixed")
            count.set(3)
            yield
            self.assertEqual(described(label), 'Label text=String("fixed")')

        run(interface)

    def test_every_type_of_property_takes_values_and_signals(self) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            one = ui.state(1)
            column = ui.column()
            ui.window().child(column)
            column.gap(1.5).width(10).height(Length.AUTO).visible(False)
            column.padding(Insets(1, 2.5, 3, 4)).justify(Justify.SPACE_BETWEEN)
            by_value = described(column)
            column.gap(one.map(lambda _: 1.5)).width(one.map(lambda _: 10))
            column.height(one.map(lambda _: Length.AUTO))
            column.visible(one.map(lambda _: False))
            column.padding(one.map(lambda _: Insets(1, 2.5, 3, 4)))
            column.justify(one.map(lambda _: Justify.SPACE_BETWEEN))
            yield
            self.assertEqual(described(column), by_value)
            self.assertIn("SpaceBetween", by_value)

        run(interface)

    def test_values_of_another_type_are_refused(self) -> None:
        def build(ui: Ui) -> None:
            label = ui.label()
            ui.window().child(ui.column().child(label))
            label.text(5)  # type: ignore[arg-type]
            label.text(ui.state(5))  # type: ignore[arg-type]
            label.visible(1)  # type: ignore[arg-type]
            label.grow(True)
            label.width(None)  # type: ignore[arg-type]
            ui.column().padding((1, 2, 3, 4))  # type: ignore[arg-type]
            ui.column().align(Justify.END)  # type: ignore[arg-type]
            ui.column().align(101)  # type: ignore[arg-type]

        self.assertEqual(
            refusal(build),
            [
                'Label.text: property "text" takes a str, not 5',
                'Label.text: property "text" takes a str, not 5',
                'Label.visible: property "visible" takes a bool, not 1',
                'Label.grow: property "grow" takes a number, not True',
                'Label.width: property "width" takes a number or Length.AUTO, not None',
                'Column.padding: property "padding" takes Insets, or a number for all '
                "sides, not (1, 2, 3, 4)",
                'Column.align: property "align" takes a value of Align, not '
                "<Justify.END: 303>",
                'Column.align: property "align" takes a value of Align, not 101',
            ],
        )

    def test_numbers_out_of_range_are_refused(self) -> None:
        def build(ui: Ui) -> None:
            row = ui.row()
            row.gap(-1).gap(float("nan")).gap(10**400).width(-2)
            row.padding(Insets(0, 0, 0, float("inf")))

        errors = refusal(build)
        methods = [error.split(":")[0] for error in errors]
        expected = ["Row.gap", "Row.gap", "Row.gap", "Row.width", "Row.padding"]
        self.assertEqual(methods, expected)
        self.assertIn("a number that a float can hold", errors[2])

    def test_minus_one_is_no_automatic_width(self) -> None:
        def build(ui: Ui) -> None:
            ui.window()
            ui.label().width(-1)

        (error,) = refusal(build)
        self.assertIn("Label.width", error)

    def test_text_may_have_any_character_but_half_a_pair(self) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            typed = ui.state("a\0b é🙂")
            label = ui.label().text("a\0b é🙂")
            bound = ui.label().text(typed)
            ui.window().child(ui.row().children([label, bound]))
            yield
            self.assertEqual(described(label), described(bound))
            self.assertIn("a\\0b é🙂", described(label).replace("\\u{0}", "\\0"))

        run(interface)

        def build(ui: Ui) -> None:
            ui.label().text("bad \ud800")

        self.assertEqual(
            refusal(build),
            [
                'Label.text: property "text" takes a str without halves of surrogate '
                "pairs such as '\\ud800' at 4, not 'bad \\ud800'"
            ],
        )

    def test_a_list_of_texts_is_any_sequence_but_a_text(self) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            texts = ["A4", "a\0b é🙂"]
            select = ui.select()
            ui.window().child(select)
            for value in (texts, tuple(texts), deque(texts), UserList(texts)):
                select.options([])
                self.assertNotIn("options", described(select))
                select.options(value)
                shown = described(select).replace("\\u{0}", "\\0")
                self.assertIn('Strings(["A4", "a\\0b é🙂"])', shown)
            changing = ui.state(texts)
            select.options(changing)
            yield
            # The library has a copy, which a change in place does not touch.
            texts.append("Letter")
            self.assertNotIn("Letter", described(select))
            changing.set(texts)
            yield
            self.assertIn("Letter", described(select))

        run(interface)

        def build(ui: Ui) -> None:
            select = ui.select()
            select.options("A4")  # type: ignore[arg-type]
            select.options(ui.state("A4"))  # type: ignore[arg-type]
            select.options({"A4"})  # type: ignore[arg-type]
            select.options(["A4", 5])  # type: ignore[list-item]
            select.options(["bad \ud800"])
            select.options(["A4", "A4"])
            select.options([""])

        takes = 'Select.options: property "options" takes'
        self.assertEqual(
            refusal(build),
            [
                f"{takes} a list of str, not 'A4'",
                f"{takes} a list of str, not 'A4'",
                f"{takes} a list of str, not {{'A4'}}",
                f"{takes} a list, each a str, which number 1, counted from 0, is not, "
                "not ['A4', 5]",
                f"{takes} a list, each a str without halves of surrogate pairs such as "
                "'\\ud800' at 4, which number 0, counted from 0, is not, not "
                "['bad \\ud800']",
                f"{takes} different texts, but number 1 is the same as number 0, "
                "counted from 0",
                f"{takes} no empty text, as number 0 is, counted from 0",
            ],
        )

    def test_what_counts_as_a_change(self) -> None:
        class Color(enum.Enum):
            RED = 1

        class Odd:
            def __eq__(self, other: object) -> bool:
                raise ValueError("like an array")

        def interface(ui: Ui) -> Iterator[None]:
            ui.window()
            computed: list[object] = []
            state: State[object] = ui.state(1)
            derived = state.map(lambda value: computed.append(value) or value)  # type: ignore[func-returns-value]

            def changes(value: object) -> bool:
                before = len(computed)
                state.set(value)
                derived.get()
                return len(computed) > before

            self.assertFalse(changes(1))
            # They are equal, but shown differently.
            self.assertTrue(changes(1.0))
            self.assertTrue(changes(True))
            notes = ["a"]
            self.assertTrue(changes(notes))
            self.assertFalse(changes(["a"]))
            # Changed in place.
            notes = state.get()  # type: ignore[assignment]
            notes.append("b")
            self.assertTrue(changes(notes))
            self.assertTrue(changes(Color.RED))
            self.assertTrue(changes(Odd()))
            self.assertTrue(changes(Odd()))
            yield

        run(interface)

    def test_signals_of_signals_are_current_at_once(self) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            ui.window()
            a, b = ui.state(1), ui.state(10)
            total: Signal[int] = a.combine(b, lambda a, b: a + b)
            doubled = total.map(lambda n: n * 2)
            self.assertEqual(doubled.get(), 22)
            a.set(2)
            b.update(lambda n: n + 10)
            self.assertEqual(doubled.get(), 44)
            yield

        run(interface)

    def test_a_signal_is_no_condition(self) -> None:
        def build(ui: Ui) -> None:
            if ui.state(True):
                raise AssertionError

        with self.assertRaisesRegex(TypeError, "neither true nor false"):
            App("dev.nativane.Test").run(build)

    def test_a_handle_keeps_its_value_after_the_end(self) -> None:
        kept: list[Signal[int]] = []

        def interface(ui: Ui) -> Iterator[None]:
            ui.window()
            count = ui.state(1)
            kept.extend([count, count.map(lambda n: n + 1)])
            yield

        run(interface)
        self.assertEqual([signal.get() for signal in kept], [1, 2])
        self.assertEqual(repr(kept[0]), "<State 1>")

    def test_signals_of_another_application_are_refused(self) -> None:
        foreign: list[State[int]] = []

        def inner(ui: Ui) -> None:
            ui.window()
            mine = ui.state(1)
            both = mine.combine(foreign[0], lambda a, b: a + b)
            # It has the value computed once.
            self.assertEqual(both.get(), 8)
            foreign[0].set(8)
            self.assertEqual(both.get(), 8)
            ui.label().text(foreign[0].map(str))
            ui.label().text(both.map(str))

        def outer(ui: Ui) -> None:
            ui.window()
            foreign.append(ui.state(7))
            errors = refusal(inner)
            different = "the signals or nodes belong to different applications"
            self.assertEqual(
                errors, [f"Signal.combine: {different}", f"Label.text: {different}"]
            )
            ui.quit()

        App("dev.nativane.Test").run(outer)

    def test_the_values_of_the_enums_have_their_documentation(self) -> None:
        self.assertEqual(Align.CENTER.name, "CENTER")
        self.assertEqual(
            Align.__doc__, "How a container places its children on the cross axis."
        )


if __name__ == "__main__":
    unittest.main()
