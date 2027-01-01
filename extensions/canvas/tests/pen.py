"""The rules of the pen in Python, as section 11 of the architecture document has
them, with the library in stand_in.c, which scripts/binding-tests.sh builds."""

from __future__ import annotations

import ctypes
import gc
import inspect
import itertools
import math
import os
import threading
import unittest
import weakref
from collections.abc import Callable, Iterator
from typing import Any

from nativane_canvas import Brush, Color, Pen, Rect, Size, canvas
from support import run as run_steps

from nativane import App, Error, InterfaceError, Ui

_LIBRARY = ctypes.CDLL(os.environ["NATIVANE_CANVAS_LIBRARY"])


def _function(name: str, returns: Any, *parameters: Any) -> Any:
    found = getattr(_LIBRARY, f"nativane_canvas_test_{name}")
    found.restype, found.argtypes = returns, list(parameters)
    return found


_view = _function(
    "view", None, ctypes.c_double, ctypes.c_double, ctypes.c_double, ctypes.c_int32
)
_frame = _function("frame", None, ctypes.c_int32)
_choose = _function("choose", None, ctypes.c_char_p)
_numbers = _function(
    "numbers", ctypes.c_size_t, ctypes.POINTER(ctypes.POINTER(ctypes.c_double))
)
_text = _function("text", ctypes.c_size_t, ctypes.POINTER(ctypes.c_void_p))
_drawn = _function("drawn", ctypes.c_int32)
_tried = _function("tried", ctypes.c_int32)
_animated = _function("animated", ctypes.c_int32)


def view(
    width: float = 300, height: float = 150, time: float = 0, animates: bool = False
) -> None:
    """What the library says about the next drawing."""
    _view(width, height, time, animates)


def frame(is_outdated: bool) -> None:
    """The next picture comes: the library calls the pen at once."""
    _frame(is_outdated)


def numbers() -> list[float]:
    first = ctypes.POINTER(ctypes.c_double)()
    count = _numbers(ctypes.byref(first))
    return first[:count]


def text() -> str:
    first = ctypes.c_void_p()
    size = _text(ctypes.byref(first))
    return ctypes.string_at(first, size).decode() if first.value else ""


def was() -> tuple[int, int]:
    """How often it was drawn and tried since the last question."""
    return _drawn(), _tried()


def line() -> int:
    """That of the caller."""
    here = inspect.currentframe()
    assert here is not None and here.f_back is not None
    return here.f_back.f_lineno


def told_of(errors: list[Error]) -> list[str]:
    return [f"{e.receiver}.{e.method}: {e.message}" for e in errors]


def run(interface: Callable[[Ui], Iterator[None]]) -> list[Error]:
    """Runs an interface, with a turn for each `yield`, and returns its errors, all of
    which name this file."""
    view()
    was()
    _animated()
    told: list[Error] = []

    run_steps(interface, told.append)
    for error in told:
        assert error.filename == __file__, error
    return told


class Drawing(unittest.TestCase):
    def test_it_draws_when_something_has_changed_and_not_else(self) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            value, other = ui.state(1.0), ui.state(1.0)
            chosen = ui.state("a")

            def draw(pen: Pen, now: float) -> None:
                is_chosen = pen.part("a", "", Rect(0, 0, 0, 0))
                pen.fill(Color.TEXT).circle(1 if is_chosen else 0, pen.width, now)

            node = canvas(ui, value, draw).value(chosen).on_change(chosen.set)
            ui.window().child(node)
            yield
            self.assertEqual(numbers()[-3:], [1, 300, 1])
            # The value, and then the chosen part, which is a signal too.
            self.assertEqual(was(), (2, 0))
            value.set(1.0)
            other.set(2)
            chosen.set("a")
            frame(False)
            yield
            self.assertEqual(was(), (0, 0))
            value.set(5)
            value.set(2)
            yield
            self.assertEqual((was(), numbers()[-1]), ((1, 0), 2))
            # The size is another one, and it is drawn before the picture comes.
            view(200, 100)
            frame(True)
            self.assertEqual((was(), numbers()[-2]), ((1, 0), 200))
            # The user chooses, which is seen before the application knows.
            _choose(b"b")
            self.assertEqual((numbers()[-3], chosen.get()), (0, "a"))
            yield
            self.assertEqual((was(), chosen.get()), ((1, 0), "b"))
            chosen.set("a")
            yield
            self.assertEqual((was(), numbers()[-3]), ((1, 0), 1))
            node.destroy()
            value.set(3)
            yield
            self.assertEqual(was(), (0, 0))

        self.assertEqual(told_of(run(interface)), [])

    def test_a_list_that_is_changed_in_place_is_drawn_again(self) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            points = ui.state([1.0])

            def draw(pen: Pen, all_of_them: list[float]) -> None:
                pen.fill(Color.TEXT).circle(len(all_of_them), 0, 0)

            ui.window().child(canvas(ui, points, draw))
            yield
            was()

            def add(now: list[float]) -> list[float]:
                now.append(2)
                return now

            points.update(add)
            yield
            self.assertEqual((was(), numbers()[-3]), ((1, 0), 2))

        self.assertEqual(told_of(run(interface)), [])

    def test_a_drawing_has_every_shape_with_its_paint(self) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            def draw(pen: Pen, _now: int) -> None:
                pen.fill(Color.ACCENT).rect(Rect(1, 2, 3, 4))
                own = Color.own(0x1C71D8, 0xFFFFFF)
                pen.stroke(own, 2, 0.5).round_rect(Rect(1, 2, 3, 4), 5)
                pen.stroke(Color.MUTED, -1).polyline([(1, 2), (3, 4)])
                pen.fill(Color.BACKGROUND).polygon([(1, 2)])
                pen.fill(Color.SEPARATOR).text(1, 2, "\u00e4")
                pen.text_size(20)
                self.assertEqual(pen.measure("two"), Size(60, 20))
                # The size of the pen within the call of a shape.
                pen.fill(Color.TEXT).text(pen.width - 10, pen.height, "b")
                pen.part("name", "words", Rect(1, 2, 3, 4))
                # What comes of itself in a small window shows nothing.
                pen.fill(Color.TEXT, 7).round_rect(Rect(0, 0, -8, -1), -1)
                pen.fill(Color.TEXT).circle(16777216, 0, -1)
                # Of any size, as it is no place.
                self.assertEqual(pen.glide("sold", 1e300, 0.2), 1e300)

            ui.window().child(canvas(ui, ui.state(0), draw))
            yield
            blue, white = 0x1C71D8FF, 0xFFFFFFFF
            expected = [
                *(1, -1, -1, 1, -1, 1, 2, 3, 4),
                *(2, blue, white, 0.5, 2, 1, 2, 3, 4, 5),
                *(4, -3, -3, 1, 0, 2, 1, 2, 3, 4),
                *(5, -4, -4, 1, -1, 1, 1, 2),
                *(6, -5, -5, 1, -1, 1, 2, 0, 2),
                *(6, -2, -2, 1, -1, 290, 150, 20, 1),
                *(7, 4, 5, 1, 2, 3, 4),
                *(2, -2, -2, 7, -1, 0, 0, -8, -1, -1),
                *(3, -2, -2, 1, -1, 16777216, 0, -1),
            ]
            self.assertEqual(numbers(), expected)
            self.assertEqual(text(), "\u00e4bnamewords")

        self.assertEqual(told_of(run(interface)), [])

    def refuses(self, at: int, message: str, draw: Callable[[Pen], object]) -> None:
        """What an error says of a drawing that is wrong unless the state is 0. The
        one before stays."""

        def interface(ui: Ui) -> Iterator[None]:
            value = ui.state(0)

            def both(pen: Pen, now: int) -> None:
                pen.part("before" if now == 0 else "after", "", Rect(0, 0, 0, 0))
                if now != 0:
                    draw(pen)

            ui.window().child(canvas(ui, value, both))
            yield
            was()
            value.set(1)
            yield
            self.assertEqual((was(), text()), ((0, 1), "before"))
            # It is not tried again without a reason, but with one.
            frame(False)
            self.assertEqual(was(), (0, 0))
            frame(True)
            self.assertEqual(was(), (0, 1))
            yield
            value.set(0)
            yield
            self.assertEqual((was(), _animated()), ((1, 0), 0))

        told = run(interface)
        self.assertEqual(told_of(told), [message, message])
        self.assertEqual([error.lineno for error in told], [at, at])

    def test_an_error_names_the_line_and_the_drawing_before_stays(self) -> None:
        nan, inf, white = math.nan, math.inf, Color.TEXT
        no_number = " is no number to draw with"
        most = " is too large to draw with: a place or a size is at most 16777216"
        cases: list[tuple[str, Callable[[Pen], object]]] = []

        def case(message: str, draw: Callable[[Pen], object]) -> None:
            cases.append((message, draw))

        # Each on a line of its own, which the error names.
        case(f"circle: nan{no_number}", lambda p: p.fill(white).circle(1, nan, 1))
        case(f"glide: inf{no_number}", lambda p: p.glide("high", inf, 1))
        case(
            'glide: the name "high" has two values in this drawing',
            lambda p: (p.glide("high", 1, 0.2), p.glide("high", 2, 0.2)),
        )
        case(
            "text: 0xff0000ff is no colour of the form 0xRRGGBB",
            lambda p: p.stroke(Color.own(0xFF, 0xFF0000FF), 1).text(0, 0, ""),
        )
        case("text_size: a font cannot have the size -1", lambda p: p.text_size(-1))
        case(
            "text_size: a font cannot have the size 8193: it is at most 8192",
            lambda p: p.text_size(8193),
        )
        case(
            f"part: -16777218{most}",
            lambda p: p.part("a", "", Rect(-16777218, 0, 1, 1)),
        )
        case(f"polyline: 100000000{most}", lambda p: p.stroke(white, 1e8).polyline([]))
        case(
            f"rect: inf{no_number}",
            lambda p: p.fill(white, inf).rect(Rect(0, 0, 0, 0)),
        )
        case(
            f"round_rect: -inf{no_number}",
            lambda p: p.fill(white).round_rect(Rect(0, 0, 0, 0), -inf),
        )
        case(
            f"polygon: nan{no_number}",
            lambda p: p.fill(white).polygon([(0, 0), (nan, 0)]),
        )
        case(f"circle: nan{no_number}", lambda p: p.stroke(white, nan).circle(0, 0, 1))
        case(
            "measure: the text is not UTF-8: '\\udcff'",
            lambda p: p.measure("\udcff"),
        )
        # What a type checker refuses, for those who run none.
        of_any: Any = Color
        case(
            "rect: a colour is made with Color.own(light, dark) or is one such as "
            "Color.ACCENT",
            lambda p: p.fill(of_any(0x1C71D8, 0x78AEED)).rect(Rect(0, 0, 0, 0)),
        )

        for message, draw in cases:
            with self.subTest(message):
                # The line of the call: that of its `lambda`.
                at = draw.__code__.co_firstlineno
                self.refuses(at, f"Pen.{message}", draw)

    def test_after_a_wrong_call_an_exception_is_no_second_error(self) -> None:
        def draw(pen: Pen) -> None:
            pen.fill(Color.TEXT).circle(1, math.nan, 1)
            raise ValueError("it follows from that")

        self.refuses(
            draw.__code__.co_firstlineno + 1,
            "Pen.circle: nan is no number to draw with",
            draw,
        )

    def test_a_pen_and_a_brush_that_are_kept_do_nothing(self) -> None:
        kept: list[tuple[Pen, Brush]] = []

        def interface(ui: Ui) -> Iterator[None]:
            def draw(pen: Pen, _now: int) -> None:
                pen.fill(Color.TEXT).circle(1, 1, 1)
                kept.append((pen, pen.fill(Color.ACCENT)))

            node = canvas(ui, ui.state(0), draw)
            ui.window().child(node)
            yield
            shown = numbers()

            def use() -> None:
                pen, brush = kept[0]
                brush.rect(Rect(0, 0, 1, 1))
                brush.circle(math.nan, 0, 0)
                pen.fill(Color.TEXT).text(0, 0, "a")
                pen.text_size(-1)
                self.assertEqual(pen.measure("a"), Size(0, 0))
                self.assertFalse(pen.part("a", "", Rect(0, 0, 0, 0)))
                self.assertEqual(pen.glide("a", 2, 1), 2)

            use()
            was()
            frame(True)
            self.assertEqual((was(), numbers()), ((1, 0), shown))
            node.destroy()
            use()
            yield

        self.assertEqual(told_of(run(interface)), [])

    def test_a_brush_of_an_earlier_drawing_refuses_nothing_in_a_later_one(
        self,
    ) -> None:
        kept: list[Brush] = []

        def interface(ui: Ui) -> Iterator[None]:
            value = ui.state(0)

            def draw(pen: Pen, now: int) -> None:
                if now:
                    brush = kept[0]
                    brush.rect(Rect(math.nan, 0, 1, 1))
                    brush.round_rect(Rect(0, 0, 1, 1), math.nan)
                    brush.circle(math.nan, 0, 0)
                    brush.polyline([(math.nan, 0)])
                    brush.polygon([(math.nan, 0)])
                    brush.text(0, 0, "\udcff")
                kept.append(pen.fill(Color.ACCENT))
                pen.fill(Color.TEXT).circle(now, 0, 0)

            ui.window().child(canvas(ui, value, draw))
            yield
            was()
            value.set(1)
            yield
            self.assertEqual((was(), numbers()[-3]), ((1, 0), 1))

        self.assertEqual(told_of(run(interface)), [])

    def test_a_value_glides_as_in_every_language(self) -> None:
        path = os.path.join(os.path.dirname(__file__), "glide.txt")
        with open(path, encoding="utf-8") as file:
            steps = [
                [float(word) for word in one.split()]
                for one in file
                if not one.startswith("#")
            ]
        self.assertGreater(len(steps), 20)
        shown: list[float] = []

        def interface(ui: Ui) -> Iterator[None]:
            def draw(pen: Pen, _now: int) -> None:
                _time, value, seconds = steps[len(shown)][:3]
                pen.part("a", "", Rect(0, 0, 0, 0))
                pen.fill(Color.TEXT).circle(0, 0, 0)
                shown.append(pen.glide("a", value, seconds))

            view(time=steps[0][0], animates=True)
            ui.window().child(canvas(ui, ui.state(0), draw))
            yield
            self.assertEqual((was(), _animated()), ((1, 0), 0))
            for before, now in itertools.pairwise(steps):
                view(time=now[0], animates=bool(now[3]))
                # The pen draws by itself while something is on its way.
                frame(before[5] == 0)
                self.assertEqual(was(), (1, 0))
                self.assertEqual(_animated(), now[5])

        self.assertEqual(told_of(run(interface)), [])
        self.assertEqual(shown, [one[4] for one in steps])

    def test_before_the_platform_has_laid_it_out_it_has_the_computed_size(
        self,
    ) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            def draw(pen: Pen, _now: int) -> None:
                pen.fill(Color.TEXT).circle(pen.width, pen.height, 0)

            view(0, 0)
            node = canvas(ui, ui.state(0), draw)
            ui.window().child(ui.column().child(node))
            yield
            # Without a size there is nothing to draw on.
            self.assertEqual(was(), (0, 0))
            node.width(80).height(20)
            yield
            frame(True)
            self.assertEqual((was(), numbers()[5:7]), ((1, 0), [80, 20]))

        self.assertEqual(told_of(run(interface)), [])

    def test_a_drawing_only_draws(self) -> None:
        at = 0

        def interface(ui: Ui) -> Iterator[None]:
            nonlocal at
            value, second = ui.state(0), ui.state(1)

            def draw(pen: Pen, now: int) -> None:
                if now == 0:
                    return
                value.get()
                second.get()
                second.set(5)

            at = line() + 1
            ui.window().child(canvas(ui, value, draw))
            yield
            value.set(1)
            yield
            self.assertEqual(second.get(), 1)
            value.set(2)
            yield
            # What the library computes tells its errors in the next turn.
            yield

        told = run(interface)
        read = "Canvas.draw: this state is read but is no input: name it with `combine`"
        changed = (
            "State.set: nothing can be changed while a signal, a text of a row or an "
            "order is computed"
        )
        self.assertEqual(told_of(told), [read, changed, changed])
        self.assertEqual(told[0].lineno, at)

    def test_a_drawing_that_destroys_its_canvas_is_an_error(self) -> None:
        at = 0

        def interface(ui: Ui) -> Iterator[None]:
            nonlocal at
            value = ui.state(0)
            around = ui.column()

            def draw(pen: Pen, now: int) -> None:
                if now == 0:
                    return
                around.destroy()
                # What the pen does after it is no other error.
                assert not pen.part("a", "", Rect(0, 0, 0, 0))
                assert pen.measure("a").width == 0
                pen.fill(Color.TEXT).circle(0, 0, 1)

            at = line() + 1
            around.child(canvas(ui, value, draw))
            ui.window().child(ui.column().child(around))
            yield
            value.set(1)
            yield
            value.set(2)
            yield

        told = run(interface)
        self.assertEqual(
            told_of(told), ["Canvas.draw: the drawing has destroyed its canvas"]
        )
        self.assertEqual(told[0].lineno, at)

    def test_a_drawing_tells_the_first_error_only(self) -> None:
        """The same table as in the tests of the other languages."""
        wrong = "Pen.text_size: a font cannot have the size -1"
        end = "Canvas.draw: the drawing has destroyed its canvas"
        raised = "Canvas.draw: the function has raised ValueError: no"
        cases = (
            (("wrong",), wrong),
            (("wrong", "other"), wrong),
            (("wrong", "end"), wrong),
            (("end", "wrong"), wrong),
            (("wrong", "raise"), wrong),
            (("wrong", "end", "raise"), wrong),
            (("end", "wrong", "raise"), wrong),
            (("end",), end),
            (("end", "raise"), raised),
            (("raise",), raised),
        )
        for steps, expected in cases:
            with self.subTest(steps=steps):
                self._tells_the_first_error(steps, expected)

    def _tells_the_first_error(self, steps: tuple[str, ...], expected: str) -> None:
        made = at = drawn = 0

        def interface(ui: Ui) -> Iterator[None]:
            nonlocal made, drawn
            value = ui.state(0)
            around = ui.column()

            def draw(pen: Pen, now: int) -> None:
                nonlocal at
                if now != 1:
                    return
                for step in steps:
                    if step == "wrong":
                        at = line() + 1
                        pen.text_size(-1)
                    elif step == "other":
                        pen.fill(Color.TEXT).circle(0, 0, math.nan)
                    elif step == "end":
                        around.destroy()
                    else:
                        raise ValueError("no")

            def good(pen: Pen, now: int) -> None:
                pen.fill(Color.TEXT).circle(now, 0, 1)

            made = line() + 1
            around.child(canvas(ui, value, draw))
            # One that draws well whatever became of the other one.
            ui.window().child(ui.column().child(around).child(canvas(ui, value, good)))
            yield
            was()
            value.set(1)
            yield
            # What the library computes tells its errors in the next turn.
            yield
            was()
            value.set(2)
            yield
            drawn = was()[0]

        told = run(interface)
        self.assertEqual(told_of(told), [expected])
        self.assertEqual(told[0].lineno, at if expected.startswith("Pen") else made)
        # The second canvas, and the first one if it is still there.
        self.assertEqual(drawn, 1 if "end" in steps else 2)

    def test_an_exception_after_the_canvas_is_destroyed_is_the_one_error(
        self,
    ) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            value = ui.state(0)
            around = ui.column()

            def draw(pen: Pen, now: int) -> None:
                if now:
                    around.destroy()
                    raise ValueError("no")

            around.child(canvas(ui, value, draw))
            ui.window().child(ui.column().child(around))
            yield
            value.set(1)
            yield
            # What the library computes tells its errors in the next turn.
            yield

        self.assertEqual(
            told_of(run(interface)),
            ["Canvas.draw: the function has raised ValueError: no"],
        )

    def test_a_canvas_may_be_destroyed_within_the_call_of_the_library(self) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            around = ui.column()
            is_last: list[bool] = []

            def draw(pen: Pen, _now: int) -> None:
                if is_last:
                    around.destroy()
                    pen.fill(Color.TEXT).circle(0, 0, 1)

            around.child(canvas(ui, ui.state(0), draw))
            ui.window().child(ui.column().child(around))
            yield
            was()
            is_last.append(True)
            # The library goes on with the instance when this returns.
            frame(True)
            self.assertEqual(was(), (0, 0))
            yield

        self.assertEqual(
            told_of(run(interface)),
            ["Canvas.draw: the drawing has destroyed its canvas"],
        )

    def test_an_exception_is_an_error_of_the_drawing(self) -> None:
        at = 0

        def interface(ui: Ui) -> Iterator[None]:
            nonlocal at
            value = ui.state(0)

            def draw(pen: Pen, now: int) -> None:
                pen.part("a", "", Rect(0, 0, 0, 0))
                pen.glide("a", now, 1)
                if now == 1:
                    raise ValueError("no")

            view(animates=True)
            at = line() + 1
            ui.window().child(canvas(ui, value, draw))
            yield
            was()
            value.set(1)
            yield
            self.assertEqual(was(), (0, 1))
            frame(False)
            self.assertEqual(was(), (0, 0))
            value.set(2)
            yield
            self.assertEqual(was(), (1, 0))

        told = run(interface)
        self.assertEqual(
            told_of(told), ["Canvas.draw: the function has raised ValueError: no"]
        )
        self.assertEqual(told[0].lineno, at)
        cause = told[0].__cause__
        assert cause is not None and cause.__traceback__ is not None
        self.assertEqual(cause.__traceback__.tb_frame.f_code.co_name, "draw")

    def test_what_ends_the_program_leaves_run(self) -> None:
        for kind in (KeyboardInterrupt, SystemExit):

            def draw(pen: Pen, now: int, kind: type[BaseException] = kind) -> None:
                if now == 1:
                    raise kind

            def interface(ui: Ui, draw: Callable[[Pen, int], None] = draw) -> None:
                value = ui.state(0)
                ui.window().child(canvas(ui, value, draw))
                ui.post(ui.post, value.set, 1)

            view()
            with self.assertRaises(kind):
                App("dev.nativane.Test").run(interface)

    def test_what_ends_the_program_leaves_run_from_the_picture_that_comes(
        self,
    ) -> None:
        for kind in (KeyboardInterrupt, SystemExit):
            is_last: list[bool] = []
            went_on: list[bool] = []

            def draw(
                pen: Pen,
                _now: int,
                kind: type[BaseException] = kind,
                is_last: list[bool] = is_last,
            ) -> None:
                if is_last:
                    raise kind

            def interface(
                ui: Ui,
                draw: Callable[[Pen, int], None] = draw,
                is_last: list[bool] = is_last,
                went_on: list[bool] = went_on,
            ) -> None:
                ui.window().child(canvas(ui, ui.state(0), draw))

                def come() -> None:
                    is_last.append(True)
                    # The library calls the pen within this call of it.
                    frame(True)
                    went_on.append(True)
                    ui.post(went_on.append, False)

                ui.post(come)

            view()
            with self.assertRaises(kind):
                App("dev.nativane.Test").run(interface)
            # The call of the library has returned, and nothing came after it.
            self.assertEqual(went_on, [True])

    def test_a_state_that_another_thread_sets_during_a_drawing_is_an_error(
        self,
    ) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            value, second = ui.state(0), ui.state(1)

            def draw(pen: Pen, now: int) -> None:
                if now:
                    thread = threading.Thread(target=lambda: second.set(5))
                    thread.start()
                    thread.join()
                pen.fill(Color.TEXT).circle(now, 0, 0)

            ui.window().child(canvas(ui, value, draw))
            yield
            was()
            value.set(1)
            yield
            # The drawing is made all the same, as the error is not one of it.
            self.assertEqual((was(), numbers()[-3], second.get()), ((1, 0), 1, 1))
            yield

        told = run(interface)
        self.assertEqual([(e.receiver, e.method) for e in told], [("State", "set")])
        self.assertIn("thread", told[0].message)

    def test_something_else_than_a_signal_and_a_function_is_an_error(self) -> None:
        def interface(ui: Ui) -> None:
            anything: Any = canvas
            ui.window().child(
                ui.column()
                .child(anything(ui, 3, print))
                .child(anything(ui, ui.state(0), 4))
            )
            ui.quit()

        with self.assertRaises(InterfaceError) as raised:
            App("dev.nativane.Test").run(interface)
        errors = [e for e in raised.exception.exceptions if isinstance(e, Error)]
        self.assertEqual(
            told_of(errors),
            [
                "Canvas.draw: takes a signal, not 3",
                "Canvas.draw: takes a function, not 4",
            ],
        )

    def test_nothing_keeps_the_canvas_or_the_state_after_its_end(self) -> None:
        class Thing:
            pass

        kept: list[weakref.ref[Any]] = []

        def interface(ui: Ui) -> Iterator[None]:
            def make() -> Any:
                value, thing = ui.state(0), Thing()

                def draw(pen: Pen, _now: int) -> None:
                    pen.text_size(len(type(thing).__name__))

                node = canvas(ui, value, draw)
                kept.extend(map(weakref.ref, (thing, draw, value)))
                return node

            node = make()
            ui.window().child(node)
            yield
            node.destroy()
            del node
            yield
            self.assertEqual([one() for one in kept], [None, None, None])

        gc.collect()
        gc.disable()
        try:
            self.assertEqual(told_of(run(interface)), [])
        finally:
            gc.enable()


if __name__ == "__main__":
    unittest.main()
