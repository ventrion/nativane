"""The handle of an extension: a class of its own, which is used like those of
Nativane. The tests of the bindings for Rust and C++ are the model. Without a screen
the library is a stand-in, and with GTK it shows a widget."""

from __future__ import annotations

import ctypes
import gc
import inspect
import os
import sys
import threading
import time
import types
import unittest
import weakref
from collections.abc import Callable, Iterator
from typing import Any
from unittest import mock

from nativane_extension_test import Stepper, StepperDrawing, Tone, stepper
from support import ID, _function, parts, perform, run, until

from nativane import App, Error, InterfaceError, Node, Ui, _library
from nativane._abi import ERROR_CAPABILITY
from nativane._callbacks import held
from nativane._host import _WIDGET
from nativane.extension import Extension, Library


class Sample:
    """What the extension has for tests, ``nativane_extension_test_test_*``."""

    def __init__(self) -> None:
        path = os.environ["NATIVANE_EXTENSION_TEST_LIBRARY"]
        loaded = ctypes.CDLL(path)

        def function(name: str, returns: Any, *parameters: Any) -> Any:
            found = getattr(loaded, f"nativane_extension_test_test_{name}")
            found.restype, found.argtypes = returns, list(parameters)
            return found

        self.begin = function("begin", None, ctypes.c_double, ctypes.c_int32)
        self.count = function("count", ctypes.c_int32)
        self.step = function("step", None, ctypes.c_double)
        self._heard = function("heard", ctypes.c_char_p)
        self._on_heard = function("on_heard", None, ctypes.c_void_p, ctypes.c_void_p)
        self.when_heard = function("when_heard", None, ctypes.c_double, ctypes.c_int32)
        self.idle = function("idle", None)
        self.ask = function("ask", None)
        self.freed_within = function("freed_within", ctypes.c_int32)
        self.amount = function("amount", ctypes.c_double)
        self.lead = function("lead", None, ctypes.c_double)
        self.keep_with = function("keep_with", None, ctypes.c_int32)
        self.calls = function("calls", ctypes.c_int32)
        self.given = function("given", ctypes.c_int32)
        self.tell_tone = function("tell_tone", None, ctypes.c_int32)
        self.wraps = function("wraps", ctypes.c_int32)
        self.unit = function("unit", ctypes.c_char_p)
        self.tone = function("tone", ctypes.c_int32)
        self.show_something = function("show_something", None, ctypes.c_int32)
        place = ctypes.POINTER(ctypes.c_double)
        self._numbers = function("numbers", ctypes.c_size_t, ctypes.POINTER(place))
        self._text = function("text", ctypes.c_char_p)

    def heard(self) -> str:
        """What it has learned to be handled."""
        text: bytes = self._heard()
        return text.decode()

    def on_heard(self, do: Callable[[], object]) -> None:
        """Has the last instance do this whenever it learns of that."""

        def run(_data: object) -> int:
            do()
            return 0

        # Kept for as long as the library may call it.
        self.kept = ctypes.CFUNCTYPE(ctypes.c_int32, ctypes.c_void_p)(run)
        self._on_heard(ctypes.cast(self.kept, ctypes.c_void_p), None)

    def shown(self) -> tuple[list[float], str]:
        """The drawing that the last instance has."""
        first = ctypes.POINTER(ctypes.c_double)()
        count = self._numbers(ctypes.byref(first))
        return first[:count], self._text().decode()


def property_of(node: Node, name: str) -> str:
    """As the core has it, such as 'String("3")'."""
    get = _function(
        "nva_test_property", ctypes.c_char_p, ctypes.c_uint64, ctypes.c_char_p
    )
    text: bytes = get(node.node_id, name.encode())
    return text.decode()


def line() -> int:
    """That of the caller."""
    frame = inspect.currentframe()
    assert frame is not None and frame.f_back is not None
    return frame.f_back.f_lineno


def told_of(errors: list[Error]) -> list[str]:
    return [f"{e.receiver}.{e.method}: {e.message}" for e in errors]


class Thing:
    """Something that a handler holds."""


class Extensions(unittest.TestCase):
    def setUp(self) -> None:
        self.library = Sample()

    def test_it_has_what_every_node_has(self) -> None:
        told: list[Error] = []

        def interface(ui: Ui) -> Iterator[None]:
            menu = ui.menu().child(ui.menu_item().text("Reset"))
            number = stepper(ui).id("number").width(120).grow(1)
            number.enabled(ui.state(False))
            same = number.accessible_label("Amount").context_menu(menu)
            self.assertIs(same.focus().scroll_into_view(), number)
            ui.window().child(ui.column().children([number]))
            yield
            self.assertEqual(property_of(number, "id"), 'String("number")')
            self.assertEqual(property_of(number, "kind_name"), 'String("Stepper")')
            self.assertEqual(property_of(number, "enabled"), "Bool(false)")
            self.assertIn("more", parts(number))

        run(interface, told.append)
        self.assertEqual(told_of(told), [])
        self.assertEqual(self.library.count(), 0)

    def test_a_property_takes_a_value_or_follows_a_signal(self) -> None:
        told: list[Error] = []
        library = self.library

        def interface(ui: Ui) -> Iterator[None]:
            number = stepper(ui).amount(2)
            ui.window().child(number)
            self.assertEqual(library.amount(), 2)
            first = ui.state(3.0)
            second = ui.state(4)
            number.amount(first)
            self.assertEqual(library.amount(), 2)
            yield
            self.assertEqual(library.amount(), 3)
            self.assertEqual(property_of(number, "value"), 'String("3")')
            number.amount(second.map(lambda n: n))
            first.set(30)
            yield
            self.assertEqual(library.amount(), 4)
            number.amount(5.5)
            self.assertEqual(library.amount(), 5.5)
            second.set(40)
            yield
            self.assertEqual(library.amount(), 5.5)
            self.assertEqual(library.given(), 4)
            self.assertEqual(property_of(number, "value"), 'String("5.5")')
            # One that is refused changes nothing.
            number.amount(second).amount(-1)
            yield
            self.assertEqual(library.amount(), 40)
            # A number for an agent is written as C writes it, in every language.
            number.amount(0.0000001)
            self.assertEqual(property_of(number, "value"), 'String("1e-07")')
            number.amount(float("inf"))
            self.assertEqual(property_of(number, "value"), 'String("inf")')

        run(interface, told.append)
        self.assertEqual(told_of(told), ["Stepper.amount: the amount cannot be -1"])

    def test_a_handler_runs_in_the_next_turn_and_replaces_the_one_before(
        self,
    ) -> None:
        told: list[Error] = []
        log: list[str] = []
        library = self.library
        is_held: list[weakref.ref[Thing]] = []

        def never(_now: float) -> None:
            log.append("it was replaced")

        def interface(ui: Ui) -> Iterator[None]:
            library.begin(7, 0)
            number = stepper(ui)
            number.on_change(never)
            number.on_change(lambda now: log.append(f"first {now:g}"))
            ui.window().child(number)
            yield
            library.idle()
            library.step(1)
            yield
            self.assertEqual(log, ["first 7", "first 8"])
            self.assertEqual(property_of(number, "value"), 'String("8")')

            def holding() -> None:
                thing = Thing()
                is_held.append(weakref.ref(thing))

                def replace(_now: float) -> None:
                    number.on_change(lambda now: log.append(f"next {now:g}"))
                    log.append(f"held {type(thing).__name__}")

                number.on_change(replace)

            holding()
            library.step(1)
            library.step(1)
            self.assertEqual(len(log), 2)
            yield
            self.assertEqual(log[2:], ["held Thing", "next 10"])
            gc.collect()
            self.assertIsNone(is_held[0]())

            def fail(_now: float) -> None:
                raise RuntimeError("no")

            number.on_change(fail)
            library.step(1)
            yield
            yield

        run(interface, told.append)
        self.assertEqual(
            told_of(told),
            ["Stepper.on_change: the function has raised RuntimeError: no"],
        )

    def test_an_event_that_waits_ends_with_a_value_that_is_set(self) -> None:
        told: list[Error] = []
        log: list[float] = []
        library = self.library

        def interface(ui: Ui) -> Iterator[None]:
            library.begin(7, 0)
            number = stepper(ui).amount(5)
            number.on_change(log.append)
            ui.window().child(number)
            yield
            library.idle()
            yield
            self.assertEqual(log, [])

        run(interface, told.append)
        self.assertEqual(told_of(told), [])

    def test_an_event_takes_its_turn_among_the_posted_functions(self) -> None:
        told: list[Error] = []
        log: list[str] = []

        def interface(ui: Ui) -> Iterator[None]:
            number = stepper(ui).on_change(lambda now: log.append(f"heard {now:g}"))
            ui.window().child(number)
            yield
            ui.post(log.append, "before")
            self.library.step(1)
            ui.post(log.append, "after")
            yield
            self.assertEqual(log, ["before", "heard 1", "after"])

        run(interface, told.append)
        self.assertEqual(told_of(told), [])

    def test_what_is_posted_after_an_event_finds_the_widget_compared(self) -> None:
        told: list[Error] = []
        seen: list[float] = []
        library = self.library

        def interface(ui: Ui) -> Iterator[None]:
            number = stepper(ui).amount(ui.state(1.0))
            number.on_change(lambda _now: None)
            ui.window().child(number)
            yield

            def look() -> None:
                seen.append(library.amount())

            # Nobody takes the edits over, so they are undone before what follows
            # the last of them.
            library.step(1)
            ui.post(look)
            library.step(1)
            ui.post(look)
            library.step(1)
            ui.post(look)
            yield
            self.assertEqual(seen, [4, 4, 1])

        run(interface, told.append)
        self.assertEqual(told_of(told), [])

    def test_the_library_learns_that_an_event_was_handled(self) -> None:
        told: list[Error] = []
        log: list[str] = []
        library = self.library

        def interface(ui: Ui) -> Iterator[None]:
            # The handler rounds the number, which comes to the widget by three states.
            first, second, third = ui.state(0.0), ui.state(0.0), ui.state(0.0)

            def change(now: float) -> None:
                log.append(f"handler {now:g}{library.heard()}")
                first.set(float(round(now)))

            number = stepper(ui).amount(third).on_change(change)
            number.follow(first, second.set)
            number.follow(second, third.set)
            ui.window().child(number)
            library.on_heard(lambda: log.append(property_of(number, "value")))
            yield
            library.step(3.4)
            yield
            yield
            self.assertEqual(log, ["handler 3.4", 'String("3")'])
            self.assertEqual(library.heard(), "change 3;")
            # What the handler itself has posted comes before it too.
            log.clear()
            number.on_change(lambda _now: ui.post(log.append, "posted"))
            library.step(1)
            yield
            yield
            self.assertEqual(log, ["posted", 'String("3")'])

        run(interface, told.append)
        self.assertEqual(told_of(told), [])

    def test_the_library_learns_of_each_event_once_and_without_a_handler(self) -> None:
        told: list[Error] = []
        library = self.library

        def interface(ui: Ui) -> Iterator[None]:
            number = stepper(ui)
            ui.window().child(number)
            yield
            for by in (60, 40, -1):
                library.step(by)
            yield
            yield
            all_of_them = "change 99;change 99;limit 99;change 99;"
            self.assertEqual(library.heard(), all_of_them)

            def fail(_now: float) -> None:
                raise RuntimeError("no")

            # A handler that replaces itself takes none away, nor does one that fails.
            number.on_change(lambda _now: number.on_change(fail))
            library.step(1)
            library.step(-2)
            number.amount(5).rename("kg").wrap(True)
            yield
            yield
            all_of_them += "change 5;limit 5;change 5;"
            self.assertEqual(library.heard(), all_of_them)

        run(interface, told.append)
        self.assertEqual(
            told_of(told),
            ["Stepper.on_change: the function has raised RuntimeError: no"],
        )

    def test_much_that_is_posted_does_not_bring_it_before_the_handler(self) -> None:
        told: list[Error] = []
        log: list[str] = []
        library = self.library

        def interface(ui: Ui) -> Iterator[None]:
            def work(name: str) -> None:
                # Each takes more than all of a turn has.
                end = time.perf_counter() + 0.009
                while time.perf_counter() < end:
                    pass
                log.append(name)

            number = stepper(ui).on_change(lambda _now: log.append("handler"))
            ui.window().child(number)
            library.on_heard(lambda: log.append("heard"))
            yield
            ui.post(work, "before")
            ui.post(work, "before")
            library.step(1)
            ui.post(work, "after")
            ui.post(work, "after")
            yield
            yield
            expected = ["before", "before", "handler", "after", "after", "heard"]
            self.assertEqual(log, expected)

        run(interface, told.append)
        self.assertEqual(told_of(told), [])

    def test_the_library_does_not_learn_of_it_once_the_node_has_ended(self) -> None:
        told: list[Error] = []
        library = self.library

        def ending(ui: Ui, is_posted: bool) -> Stepper:
            number = stepper(ui)

            def change(_now: float) -> None:
                if is_posted:
                    ui.post(number.destroy)
                else:
                    number.destroy()

            return number.on_change(change)

        def interface(ui: Ui) -> Iterator[None]:
            around = ui.column()
            ui.window().child(around)
            # The handler ends the node, or what it has posted does.
            for is_posted in (False, True):
                around.child(ending(ui, is_posted))
                yield
                library.step(1)
                yield
                yield
                self.assertEqual(library.count(), 0)
                self.assertEqual(library.heard(), "")
            around.child(stepper(ui).on_change(lambda _now: ui.quit()))
            yield
            library.step(1)
            yield

        run(interface, told.append)
        self.assertEqual(told_of(told), [])
        self.assertEqual(library.heard(), "")

    def test_the_library_may_be_called_when_it_learns_of_an_event(self) -> None:
        told: list[Error] = []
        library = self.library
        made = 0

        def interface(ui: Ui) -> Iterator[None]:
            nonlocal made
            made = line() + 1
            number = stepper(ui)
            ui.window().child(number)
            yield
            # It tells of another event within it.
            library.when_heard(2, 0)
            library.step(1)
            for _turn in range(4):
                yield
            self.assertEqual(library.heard(), "change 1;change 3;")
            library.on_heard(lambda: number.amount(20))
            library.step(1)
            yield
            yield
            self.assertEqual(library.amount(), 20)
            self.assertEqual(property_of(number, "value"), 'String("20")')
            self.assertEqual(told, [])
            library.when_heard(0, 1)
            library.step(1)
            yield
            yield

        run(interface, told.append)
        self.assertEqual(told_of(told), ["Stepper.change_heard: it has ended"])
        self.assertEqual(told[0].lineno, made)

    def test_a_value_of_an_enum_that_is_unknown_runs_no_handler(self) -> None:
        told: list[Error] = []
        log: list[Tone] = []
        library = self.library
        handled = made = 0

        def interface(ui: Ui) -> Iterator[None]:
            nonlocal handled, made
            number = stepper(ui).tone(ui.state(Tone.PLAIN))
            handled = line() + 1
            number.on_tone_change(log.append)
            ui.window().child(number)
            yield
            library.tell_tone(7)
            library.tell_tone(2)
            yield
            self.assertEqual(log, [Tone.STRONG])
            # The signal is compared as after every event.
            library.tell_tone(7)
            yield
            self.assertEqual(library.tone(), Tone.PLAIN.value)
            number.destroy()
            # Without a handler, the line that has made the node.
            made = line() + 1
            other = stepper(ui)
            ui.window().child(other)
            library.tell_tone(8)
            yield
            yield

        run(interface, told.append)
        self.assertEqual(
            told_of(told),
            [
                f"Stepper.on_tone_change: the library tells the value {value}, "
                "which this binding does not know"
                for value in (7, 7, 8)
            ],
        )
        self.assertEqual(
            [e.lineno for e in told], [handled, handled, made], told_of(told)
        )

    def test_a_handler_that_raises_leaves_nothing_behind(self) -> None:
        told: list[Error] = []
        library = self.library

        def interface(ui: Ui) -> Iterator[None]:
            state = ui.state(1.0)
            number = stepper(ui).amount(state)

            def fail(_now: float) -> None:
                raise RuntimeError("no")

            number.on_change(fail)
            ui.window().child(number)
            yield
            library.step(1)
            yield
            # The edit that nobody has taken over is undone, and the next value
            # is given at once.
            self.assertEqual(library.amount(), 1)
            number.amount(3)
            self.assertEqual(library.amount(), 3)

        run(interface, told.append)
        self.assertEqual(
            told_of(told),
            ["Stepper.on_change: the function has raised RuntimeError: no"],
        )

    def test_it_follows_a_signal_of_the_application(self) -> None:
        told: list[Error] = []
        followed: list[int] = []

        def interface(ui: Ui) -> Iterator[None]:
            level = ui.state(2)
            number = stepper(ui)
            self.assertIs(number.follow(level, followed.append).amount(1), number)
            ui.window().child(number)
            yield
            level.set(3)
            yield
            self.assertEqual(followed, [2, 3])

        run(interface, told.append)
        self.assertEqual(told_of(told), [])

    def test_without_a_screen_the_instance_is_made_and_its_widget_not_shown(
        self,
    ) -> None:
        told: list[Error] = []
        shown: list[int] = []
        library = self.library

        def nowhere(node: int, _widget: int) -> int:
            shown.append(node)
            return ERROR_CAPABILITY

        def interface(ui: Ui) -> Iterator[None]:
            ui.window().child(stepper(ui).amount(2))
            yield
            self.assertEqual((library.count(), library.amount()), (1, 2))

        show = f"{_WIDGET.functions}_set_content"
        with mock.patch.object(_library.library, show, nowhere, create=True):
            library.show_something(1)
            run(interface, told.append)
            library.show_something(0)
        self.assertEqual(told_of(told), [])
        self.assertEqual(len(shown), 1)

    def test_an_error_in_any_module_of_the_binding_names_the_application(self) -> None:
        # A package `nobody`, whose module "binding" declares the library and whose
        # module "helper" was written by hand.
        names = ("nobody", "nobody.binding", "nobody.helper")
        modules = {name: types.ModuleType(name) for name in names}
        for module in modules.values():
            module.__package__ = "nobody"
        source = "def fill(number):\n    number.amount(-1)\n"
        exec(compile(source, "helper.py", "exec"), modules["nobody.helper"].__dict__)
        with mock.patch.dict(sys.modules, modules):
            Library("nobody.binding", "nativane_extension_test", version=(0, 1))
            here = 0

            def build(ui: Ui) -> None:
                nonlocal here
                here = line() + 1
                modules["nobody.helper"].fill(stepper(ui))

            with self.assertRaises(InterfaceError) as raised:
                App(ID).run(build)
        errors = [e for e in raised.exception.exceptions if isinstance(e, Error)]
        self.assertEqual([(e.filename, e.lineno) for e in errors], [(__file__, here)])

    def test_what_the_user_does_is_not_overwritten_by_what_was_heard_before(
        self,
    ) -> None:
        told: list[Error] = []
        library = self.library

        def interface(ui: Ui) -> Iterator[None]:
            state = ui.state(1.0)
            number = stepper(ui).amount(state)
            ui.window().child(number)
            given = 0

            def steps(by: float) -> None:
                nonlocal given
                given = library.given()
                library.step(by)
                library.step(by)

            yield
            # The handler sets the state: the widget has it all already.
            number.on_change(state.set)
            steps(1)
            yield
            self.assertEqual((state.get(), library.amount()), (3, 3))
            self.assertEqual(library.given(), given)
            # It changes the value, here to what the state has already.
            number.on_change(lambda now: state.set(min(now, 3)))
            steps(1)
            yield
            self.assertEqual((state.get(), library.amount()), (3, 3))
            self.assertEqual(library.given(), given + 1)
            self.assertEqual(property_of(number, "value"), 'String("3")')
            # It does nothing: an edit that nobody takes over is undone.
            number.on_change(lambda _now: None)
            steps(1)
            yield
            self.assertEqual(library.amount(), 3)
            self.assertEqual(library.given(), given + 1)
            state.set(4)
            # But not without a signal, and the last of two values counts.
            yield
            self.assertEqual(library.amount(), 4)
            number.amount(1).on_change(lambda now: number.amount(now * 10))
            steps(1)
            yield
            self.assertEqual(library.amount(), 30)
            self.assertEqual(library.given(), given + 1)
            number.on_change(lambda _now: None).reset()
            self.assertEqual(library.amount(), 0)
            yield
            self.assertEqual(property_of(number, "value"), 'String("0")')
            # One that is given after a call waits for the event of that.
            number.reset().amount(4)
            library.step(1)
            number.amount(6)
            yield
            self.assertEqual(library.amount(), 6)
            self.assertEqual(property_of(number, "value"), 'String("6")')
            library.step(1)
            yield
            self.assertEqual(library.amount(), 7)

        run(interface, told.append)
        self.assertEqual(told_of(told), [])

    def test_properties_events_and_calls_have_every_type_of_value(self) -> None:
        log: list[object] = []
        told: list[Error] = []

        def interface(ui: Ui) -> Iterator[None]:
            wraps, unit = ui.state(True), ui.state("m")
            look = ui.state(Tone.STRONG)
            number = stepper(ui).wraps(wraps).unit(unit).tone(look)

            def heard_wraps(now: bool) -> None:
                log.append(now)
                wraps.set(now)

            def heard_unit(now: str) -> None:
                log.append(now)
                unit.set(now)

            def heard_tone(now: Tone) -> None:
                log.append(now)
                look.set(now)

            number.on_wraps_change(heard_wraps).on_unit_change(heard_unit)
            number.on_tone_change(heard_tone)
            ui.window().child(number)

            sample = self.library

            def library_has(*expected: object) -> None:
                found = (sample.wraps(), sample.unit(), sample.tone())
                self.assertEqual(found, expected)

            yield
            library_has(1, b"m", 2)
            number.wrap(False).rename("km").paint(Tone.PLAIN)
            library_has(0, b"km", 1)
            self.assertEqual(log, [])
            yield
            self.assertEqual(log, [False, "km", Tone.PLAIN])
            self.assertEqual(
                (wraps.get(), unit.get(), look.get()), (False, "km", Tone.PLAIN)
            )
            self.assertEqual(sample.given(), 3)
            number.wraps(True).unit("s").tone(Tone.STRONG)
            yield
            library_has(1, b"s", 2)
            number.unit("a unit that is too long")
            yield
            library_has(1, b"s", 2)

        run(interface, told.append)
        self.assertEqual(
            told_of(told),
            ['Stepper.unit: the unit "a unit that is too long" is too long'],
        )

    def test_a_drawing_goes_to_the_library_with_all_that_is_in_it(self) -> None:
        told: list[Error] = []
        lines: list[int] = []

        def has() -> None:
            numbers, text = self.library.shown()
            dot = [2, 1.5, -2, 3, 0xFF0000FF, -2]
            panel = [3, 1, 2, 3, 4, 1, 2]
            sign = [40, 3, 1, 5, 6, 5, 2, 7, 8, 9, 10, 0.5]
            self.assertEqual(numbers, [*dot, *panel, *sign, 1])
            self.assertEqual(text, "n\u00e9\u20ac b")

        def interface(ui: Ui) -> Iterator[None]:
            number = stepper(ui)
            ui.window().child(number)
            drawing = StepperDrawing().dot((1.5, -2), 3, (0xFF0000FF, -2))
            drawing.panel((1, 2, 3, 4), True, Tone.STRONG)
            drawing.sign("n\u00e9", [(5, 6)], "\u20ac b", [(7, 8), (9, 10)], 0.5)
            self.assertIs(number.draw(drawing.clear()), number)
            has()
            self.assertEqual(number.count(), 4)
            self.assertEqual(number.find("\u20ac"), (3, False))
            self.assertEqual(number.find(" b"), (6, True))
            yield
            # What is refused leaves the drawing as it was, and a result that is none
            # is zero.
            for _ in range(100):
                drawing.clear()
            lines.append(line() + 1)
            number.draw(drawing)
            self.assertEqual(number.find(""), (0, False))
            has()

        run(interface, told.append)
        self.assertEqual(
            told_of(told),
            [
                "Stepper.draw: the drawing is too large",
                "Stepper.find: nothing is everywhere",
            ],
        )
        self.assertEqual(told[0].lineno, lines[0])

    def test_an_event_may_have_no_value_and_a_call_several(self) -> None:
        log: list[object] = []
        told: list[Error] = []

        def interface(ui: Ui) -> Iterator[None]:
            state = ui.state(96.0)

            def heard(now: float) -> None:
                log.append(now)
                state.set(now)

            number = stepper(ui).amount(state).on_change(heard)
            number.on_limit(lambda: log.append("limit"))
            ui.window().child(number)
            yield
            number.step(2, 3)
            self.assertEqual(self.library.amount(), 102)
            yield
            self.assertEqual(log, [98, 100, "limit", 102])

        run(interface, told.append)
        self.assertEqual(told, [])

    def test_a_value_that_waited_and_is_refused_changes_nothing(self) -> None:
        told: list[Error] = []
        library = self.library

        def interface(ui: Ui) -> Iterator[None]:
            state = ui.state(1.0)
            number = stepper(ui).amount(state)
            number.on_change(state.set)
            ui.window().child(number)
            yield
            library.step(1)
            number.amount(-1)
            yield
            self.assertEqual(library.amount(), 2)
            # The signal is still followed.
            state.set(8)
            yield
            self.assertEqual(library.amount(), 8)

        run(interface, told.append)
        self.assertEqual(told_of(told), ["Stepper.amount: the amount cannot be -1"])

    def test_an_agent_reads_what_the_widget_keeps_and_not_what_it_was_given(
        self,
    ) -> None:
        told: list[Error] = []
        library = self.library

        def interface(ui: Ui) -> Iterator[None]:
            state = ui.state(1.0)
            number = stepper(ui).amount(state)
            ui.window().child(number)

            def shows(amount: int) -> None:
                self.assertEqual(library.amount(), amount)
                self.assertEqual(property_of(number, "value"), f'String("{amount}")')

            yield
            # The signal says 1, and the widget has gone from there to 8.
            library.lead(8)
            yield
            self.assertEqual(library.calls(), 2)
            shows(8)
            state.set(2)
            yield
            shows(2)
            # What it was led to is no longer what it has.
            state.set(8)
            yield
            shows(8)
            library.lead(9)
            yield
            # A value takes the place of the signal also then.
            number.amount(8)
            shows(9)
            state.set(3)
            yield
            shows(9)
            library.lead(10)
            number.amount(9)
            yield
            shows(10)
            number.amount(4)
            shows(4)
            library.lead(5)
            yield
            shows(5)
            # A status that there is not is as 0.
            library.keep_with(2)
            number.amount(4)
            self.assertEqual(property_of(number, "value"), 'String("4")')

        try:
            run(interface, told.append)
        finally:
            library.keep_with(1)
        self.assertEqual(told, [])

    def test_a_handler_that_takes_over_what_the_widget_keeps_gives_nothing_back(
        self,
    ) -> None:
        told: list[Error] = []
        library = self.library

        def interface(ui: Ui) -> Iterator[None]:
            state = ui.state(1.0)
            number = stepper(ui).amount(state).on_change(state.set)
            ui.window().child(number)
            yield
            library.lead(8)
            yield
            self.assertEqual((state.get(), library.calls()), (8, 1))
            self.assertEqual(property_of(number, "value"), 'String("8")')
            state.set(1)
            yield
            # It is known to have it still, also after a value that is refused.
            self.assertEqual(library.calls(), 2)
            self.assertEqual(property_of(number, "value"), 'String("8")')
            number.amount(-1)
            self.assertEqual(property_of(number, "value"), 'String("8")')
            state.set(8)
            yield
            self.assertEqual((library.amount(), library.calls()), (8, 3))
            self.assertEqual(property_of(number, "value"), 'String("8")')

        run(interface, told.append)
        self.assertEqual(told_of(told), ["Stepper.amount: the amount cannot be -1"])

    def test_the_instance_is_freed_when_its_node_ends(self) -> None:
        told: list[Error] = []
        library = self.library
        calls: list[float] = []
        before = held()

        def interface(ui: Ui) -> Iterator[None]:
            number = stepper(ui).amount(ui.state(1))
            window = ui.window().child(ui.label())
            ui.window().child(number)

            def destroy(now: float) -> None:
                calls.append(now)
                number.destroy()

            number.on_change(destroy)
            yield
            library.step(1)
            library.step(1)
            self.assertEqual(library.count(), 1)
            yield
            self.assertEqual((len(calls), library.count()), (1, 0))
            number.amount(2).on_change(calls.append).reset().width(1)
            window.child(ui.column())
            ui.window().child(stepper(ui)).close()
            self.assertEqual(library.count(), 1)
            yield
            self.assertEqual(library.count(), 0)
            # The end of the application ends this one.
            stepper(ui).amount(ui.state(1))

        run(interface, told.append)
        self.assertEqual(library.count(), 0)
        self.assertEqual(held(), before)
        self.assertEqual(len(told), 5, told_of(told))
        self.assertEqual([e.receiver for e in told[:4]], ["Stepper"] * 4)

    def test_an_internal_event_runs_at_once_and_only_computes(self) -> None:
        told: list[Error] = []
        library = self.library
        calls: list[str] = []
        at = 0

        def interface(ui: Ui) -> Iterator[None]:
            nonlocal at
            count = ui.state(0)
            number = stepper(ui)
            ui.window().child(number)

            def asked() -> None:
                calls.append("asked")
                # Never within itself.
                library.ask()
                if len(calls) == 1:
                    count.set(1)
                else:
                    raise ValueError("no")

            at = line() + 1
            number._hear("test_on_ask", None, asked)
            yield
            library.ask()
            # At once, and told in a turn that comes.
            self.assertEqual((calls, count.get(), told), (["asked"], 0, []))
            yield
            self.assertEqual(len(told), 1)
            library.ask()
            self.assertEqual((len(calls), len(told)), (2, 1))
            yield

        run(interface, told.append)
        self.assertEqual(
            told_of(told),
            [
                "State.set: nothing can be changed while a signal, a text of a row or "
                "an order is computed",
                "Stepper.test_on_ask: the function has raised ValueError: no",
            ],
        )
        self.assertEqual(told[1].lineno, at)
        self.assertIsInstance(told[1].__cause__, ValueError)

    def test_a_waiting_event_is_dropped_when_an_internal_event_ends_its_node(
        self,
    ) -> None:
        told: list[Error] = []
        library = self.library
        changed: list[float] = []

        def interface(ui: Ui) -> Iterator[None]:
            number = stepper(ui).on_change(changed.append)
            ui.window().child(number)
            number._hear("test_on_ask", None, number.destroy)
            yield
            # It waits for its turn when the code of the package ends the node.
            library.step(1)
            library.ask()
            yield

        run(interface, told.append)
        self.assertEqual((changed, told), ([], []))

    def test_an_instance_is_never_freed_within_an_internal_event(self) -> None:
        told: list[Error] = []
        library = self.library
        before = held()

        def interface(ui: Ui) -> Iterator[None]:
            window = ui.column()
            ui.window().child(window)
            for is_of_the_extension in (False, True):
                number = stepper(ui)
                window.child(number)
                number._hear("test_on_ask", None, number.destroy)
                yield
                if is_of_the_extension:
                    number._invoke("test_ask_of")
                else:
                    library.ask()
                # Kept until the library is through with it.
                self.assertEqual((library.count(), library.freed_within()), (1, -1))
                yield
                self.assertEqual((library.count(), library.freed_within()), (0, 0))
            number = stepper(ui)
            window.child(number)
            number._hear("test_on_ask", None, number.destroy)
            yield
            # The application ends before the turn that would free it.
            library.ask()
            ui.quit()

        run(interface, told.append)
        self.assertEqual(told_of(told), [])
        # Freed by the end, or else when the next one is made.

        def build(ui: Ui) -> None:
            stepper(ui).destroy()
            ui.window()
            ui.quit()

        App(ID).run(build)
        self.assertEqual((library.count(), library.freed_within()), (0, 0))
        self.assertEqual(held(), before)

    def test_an_error_names_the_line_of_the_application(self) -> None:
        library = self.library
        here = 0

        def build(ui: Ui) -> None:
            nonlocal here
            here = line() + 1
            stepper(ui).amount(-1)
            library.begin(-1, 1)
            stepper(ui).amount(-2).on_change(print).reset().width(-3)

        with self.assertRaises(InterfaceError) as raised:
            App(ID).run(build)
        errors = [e for e in raised.exception.exceptions if isinstance(e, Error)]
        self.assertEqual(
            [(e.filename, e.lineno, e.receiver, e.method) for e in errors],
            [
                (__file__, here, "Stepper", "amount"),
                (__file__, here + 2, "Stepper", "new"),
            ],
        )
        self.assertEqual(errors[1].message, "the engine is missing")
        self.assertEqual(library.count(), 0)

        # In a later value of a signal, that of the call which was given the signal.
        told: list[Error] = []

        def interface(ui: Ui) -> Iterator[None]:
            nonlocal here
            amount = ui.state(1)
            here = line() + 1
            ui.window().child(stepper(ui).amount(amount))
            yield
            amount.set(-7)
            yield

        run(interface, told.append)
        self.assertEqual(
            [(e.filename, e.lineno, e.receiver, e.method) for e in told],
            [(__file__, here, "Stepper", "amount")],
        )

    def test_a_library_that_does_not_serve_is_an_error_of_new(self) -> None:
        class Other(Extension):
            __slots__ = ()

        def build(ui: Ui) -> None:
            # "nobody" is not the module of the caller, whose lines errors name.
            for library in (
                Library("nobody", "nativane_extension_test", version=(0, 2)),
                Library("nobody", "nativane_nothing", version=(0, 1)),
            ):
                Other(ui, library, "stepper").width(1).destroy()

        with self.assertRaises(InterfaceError) as raised:
            App(ID).run(build)
        errors = [e for e in raised.exception.exceptions if isinstance(e, Error)]
        self.assertEqual(
            [(e.receiver, e.method) for e in errors], [("Other", "new")] * 2
        )
        self.assertEqual(
            errors[0].message,
            "the library has the version 0.1, and this needs 0.2",
        )
        self.assertIn("NATIVANE_NOTHING_LIBRARY", errors[1].message)

    def test_what_to_install_is_said_for_a_library_that_is_missing(self) -> None:
        class Other(Extension):
            __slots__ = ()

        library = Library("nobody", "nativane_nothing", version=(0, 1))
        library.missing = {"somewhat": "Not this.", "nativane_nothing": "Install it."}

        def build(ui: Ui) -> None:
            Other(ui, library, "stepper")

        with self.assertRaises(InterfaceError) as raised:
            App(ID).run(build)
        errors = [e for e in raised.exception.exceptions if isinstance(e, Error)]
        self.assertTrue(errors[0].message.endswith(". Install it."), errors[0].message)
        self.assertNotIn("Not this.", errors[0].message)

    def test_an_agent_enters_a_value_and_clicks_a_part(self) -> None:
        told: list[Error] = []

        def interface(ui: Ui) -> Iterator[None]:
            amount = ui.state(3.0)
            number = stepper(ui).amount(amount)
            number.on_change(amount.set)
            ui.window().child(number)
            yield
            perform(number, "type 12")
            yield from until(lambda: amount.get() == 12)
            self.assertEqual(amount.get(), 12)
            perform(number, "part more")
            yield from until(lambda: amount.get() == 13)
            self.assertEqual(amount.get(), 13)
            perform(number, "type many")
            yield
            self.assertEqual(amount.get(), 13)

        run(interface, told.append)
        self.assertEqual(told_of(told), ['Stepper.enter: "many" is no number'])

    def test_another_thread_is_refused_before_anything_is_touched(self) -> None:
        told: list[Error] = []
        library = self.library

        def interface(ui: Ui) -> Iterator[None]:
            number: Stepper = stepper(ui).amount(2)
            ui.window().child(number)
            yield
            thread = threading.Thread(target=lambda: number.amount(3).reset())
            thread.start()
            thread.join()
            yield
            self.assertEqual(library.amount(), 2)

        run(interface, told.append)
        self.assertEqual(
            [(e.receiver, e.method) for e in told],
            [("Stepper", "amount"), ("Stepper", "reset")],
        )


if __name__ == "__main__":
    unittest.main()
