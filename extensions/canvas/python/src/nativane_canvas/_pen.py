"""What an application draws with, written by hand on what is generated."""

from __future__ import annotations

import math
from collections.abc import Callable, Sequence
from dataclasses import dataclass, field
from typing import Any, ClassVar, Final, Literal, NamedTuple, TypeVar, final

from nativane import Rect, Signal, Ui
from nativane.extension import Call, Computed, report

from . import _generated
from ._generated import Canvas, CanvasDrawing

T = TypeVar("T")

# The largest place and size, on each side of 0, and the largest font, as the library
# has them.
_MOST_PLACE: Final = 16777216.0
_MOST_FONT: Final = 8192.0
_INFINITE: Final = math.inf


class Size(NamedTuple):
    """The size that a text has, in logical pixels."""

    width: float
    height: float


@final
@dataclass(frozen=True, slots=True)
class Color:
    """A colour by its role, which follows the look of the platform, light or dark,
    without another drawing: ``Color.ACCENT``, or one of your own from
    ``Color.own``."""

    # Below 0, or 0 for one of the application. A type checker refuses any other
    # number, such as `Color(light, dark)`, which would else be black when dark.
    _role: Literal[0, -1, -2, -3, -4, -5]
    _light: int = 0
    _dark: int = 0
    # As the numbers of the drawing, or why it is no colour.
    _codes: tuple[float, float] | str = field(init=False, repr=False, compare=False)

    ACCENT: ClassVar[Color]
    """What is chosen or stands out."""
    TEXT: ClassVar[Color]
    """A text."""
    MUTED: ClassVar[Color]
    """What steps back: a remark, or a bar that is not chosen."""
    BACKGROUND: ClassVar[Color]
    """What is behind the canvas."""
    SEPARATOR: ClassVar[Color]
    """A thin line between things."""

    @staticmethod
    def own(light: int, dark: int) -> Color:
        """One of your own, for a light and for a dark look, each as
        ``0xRRGGBB``."""
        return Color(0, light, dark)

    def __post_init__(self) -> None:
        # Once, and not for each shape that is drawn with it.
        codes: tuple[float, float] | str = (self._role, self._role)
        if self._role not in range(-5, 1):
            codes = (
                "a colour is made with Color.own(light, dark) or is one such as "
                "Color.ACCENT"
            )
        elif self._role == 0:
            codes = (self._light * 256.0 + 255, self._dark * 256.0 + 255)
            for one in (self._light, self._dark):
                if not 0 <= one <= 0xFFFFFF:
                    codes = f"{one:#x} is no colour of the form 0xRRGGBB"
                    break
        object.__setattr__(self, "_codes", codes)


Color.ACCENT = Color(-1)
Color.TEXT = Color(-2)
Color.MUTED = Color(-3)
Color.BACKGROUND = Color(-4)
Color.SEPARATOR = Color(-5)


# Each of these says why one cannot draw with it, or nothing.


def _wrong_number(number: float) -> str:
    if -_INFINITE < number < _INFINITE:
        return ""
    return f"{number:.15g} is no number to draw with"


def _wrong_places(*numbers: float) -> str:
    for number in numbers:
        if why := _wrong_number(number):
            return why
        if abs(number) > _MOST_PLACE:
            return (
                f"{number:.15g} is too large to draw with: a place or a size is at "
                f"most {_MOST_PLACE:.15g}"
            )
    return ""


def _wrong_font(size: float) -> str:
    if why := _wrong_number(size):
        return why
    if 0 <= size <= _MOST_FONT:
        return ""
    why = f"a font cannot have the size {size:.15g}"
    return why if size < 0 else f"{why}: it is at most {_MOST_FONT:.15g}"


def _wrong_text(text: str) -> str:
    try:
        text.encode()
    except UnicodeEncodeError:
        return f"the text is not UTF-8: {text!a}"
    return ""


class Brush:
    """Draws shapes with one paint. ``Pen.fill`` and ``Pen.stroke`` make it.

    A shape that is less than nothing wide or high shows nothing, as it comes of
    itself in a small window. Like the pen, it is only for the call of ``draw``: one
    that is kept shows nothing."""

    __slots__ = (
        "_codes",
        "_color",
        "_drawing",
        "_is_fine",
        "_line",
        "_opacity",
        "_pen",
    )

    def __init__(self, pen: Pen, color: Color, opacity: float, line: float) -> None:
        self._pen = pen
        # That of this call of `draw`, so that a brush that is kept draws nowhere.
        self._drawing = pen._drawing
        self._color = color
        self._opacity = opacity
        # The width of the line, or below 0 to fill.
        self._line = line
        codes = color._codes
        # What is wrong with the paint is told by the shape that is drawn with it.
        self._is_fine = (
            not isinstance(codes, str)
            and -_INFINITE < opacity < _INFINITE
            and -_MOST_PLACE <= line <= _MOST_PLACE
        )
        self._codes = (0.0, 0.0) if isinstance(codes, str) else codes

    def rect(self, frame: Rect) -> None:
        """A rectangle."""
        x, y, width, height = frame
        if (
            self._is_fine
            and -_MOST_PLACE <= x <= _MOST_PLACE
            and -_MOST_PLACE <= y <= _MOST_PLACE
            and -_MOST_PLACE <= width <= _MOST_PLACE
            and -_MOST_PLACE <= height <= _MOST_PLACE
        ):
            self._drawing.rect(self._codes, self._opacity, self._line, frame)
        else:
            self._refuse("rect", _wrong_places(x, y, width, height))

    def round_rect(self, frame: Rect, radius: float) -> None:
        """A rectangle with round corners, whose radius is at most half of the
        shorter side."""
        x, y, width, height = frame
        if (
            self._is_fine
            and -_MOST_PLACE <= x <= _MOST_PLACE
            and -_MOST_PLACE <= y <= _MOST_PLACE
            and -_MOST_PLACE <= width <= _MOST_PLACE
            and -_MOST_PLACE <= height <= _MOST_PLACE
            and -_MOST_PLACE <= radius <= _MOST_PLACE
        ):
            self._drawing.round_rect(
                self._codes, self._opacity, self._line, frame, radius
            )
        else:
            self._refuse("round_rect", _wrong_places(x, y, width, height, radius))

    def circle(self, x: float, y: float, radius: float) -> None:
        """A circle around a point."""
        if (
            self._is_fine
            and -_MOST_PLACE <= x <= _MOST_PLACE
            and -_MOST_PLACE <= y <= _MOST_PLACE
            and -_MOST_PLACE <= radius <= _MOST_PLACE
        ):
            self._drawing.circle(self._codes, self._opacity, self._line, (x, y), radius)
        else:
            self._refuse("circle", _wrong_places(x, y, radius))

    def polyline(self, points: Sequence[tuple[float, float]]) -> None:
        """Lines from point to point, with round joints. Filled, it is a
        ``polygon``."""
        if self._takes("polyline", points):
            self._drawing.polyline(self._codes, self._opacity, self._line, points)

    def polygon(self, points: Sequence[tuple[float, float]]) -> None:
        """Lines from point to point and back to the first, with round joints."""
        if self._takes("polygon", points):
            self._drawing.polygon(self._codes, self._opacity, self._line, points)

    def text(self, x: float, y: float, text: str) -> None:
        """A text, whose upper left corner is there. Its size is that of
        ``Pen.text_size``."""
        why = _wrong_text(text)
        if (
            self._is_fine
            and not why
            and -_MOST_PLACE <= x <= _MOST_PLACE
            and -_MOST_PLACE <= y <= _MOST_PLACE
        ):
            self._drawing.text(
                self._codes,
                self._opacity,
                self._line,
                (x, y),
                self._pen._text_size,
                text,
            )
        else:
            self._refuse("text", why or _wrong_places(x, y))

    def _takes(self, method: str, points: Sequence[tuple[float, float]]) -> bool:
        for x, y in points:
            if not (
                -_MOST_PLACE <= x <= _MOST_PLACE and -_MOST_PLACE <= y <= _MOST_PLACE
            ):
                self._refuse(method, _wrong_places(x, y))
                return False
        if not self._is_fine:
            self._refuse(method, "")
        return self._is_fine

    def _refuse(self, method: str, why: str) -> None:
        """``why`` says what is wrong with the shape itself, if something is, else
        it is the paint."""
        # A brush that was kept from a drawing before says nothing about this one.
        if self._drawing is not self._pen._drawing:
            return
        codes = self._color._codes
        why = (
            why
            or _wrong_number(self._opacity)
            or _wrong_places(self._line)
            or (codes if isinstance(codes, str) else "")
        )
        self._pen._refuse(method, why)


@dataclass(slots=True)
class _Glide:
    start: float
    end: float
    began: float
    # What was drawn last.
    shown: float
    # The drawing that has asked for it last.
    drawing: int


class _Glides:
    """The values that glide, by their names."""

    __slots__ = ("_all", "_drawing", "_is_animated", "_now", "is_moving")

    def __init__(self) -> None:
        self._all: dict[str, _Glide] = {}
        self._drawing = 0
        self._now = 0.0
        self._is_animated = False
        # Whether one of them is on its way, so that another drawing is needed.
        self.is_moving = False

    def begin(self, now: float, is_animated: bool) -> None:
        self._drawing += 1
        self._now, self._is_animated, self.is_moving = now, is_animated, False

    def glide(self, name: str, value: float, seconds: float) -> float | None:
        """``None`` if this drawing has another value of this name already."""
        now = self._now
        glide = self._all.get(name)
        if glide is None:
            glide = self._all[name] = _Glide(value, value, now, value, 0)
        if glide.end != value:
            if glide.drawing == self._drawing:
                return None
            glide.start, glide.end, glide.began = glide.shown, value, now
        glide.drawing = self._drawing
        if (
            glide.shown == value
            or not self._is_animated
            or seconds <= 0
            or (done := (now - glide.began) / seconds) >= 1
        ):
            glide.shown = value
        else:
            self.is_moving = True
            glide.shown = glide.start + (value - glide.start) * max(done, 0.0)
        return glide.shown

    def end(self) -> None:
        """Forgets those that this drawing did not have."""
        self._all = {
            name: glide
            for name, glide in self._all.items()
            if glide.drawing == self._drawing
        }


class Pen:
    """Draws on a canvas, each shape on top of those before it. All places and sizes
    are in logical pixels, from the upper left corner of the canvas. What lies beyond
    its edge is not seen.

    A number that is infinite or none is an error, which names the line, and the
    drawing before stays. So it is with a place or a size of more than 16777216 on
    either side of 0, a font of more than 8192, and a text that is not UTF-8.

    It is only for the call of ``draw`` that gets it. After that it does nothing:
    ``measure`` is 0, ``part`` is false and ``glide`` is the value that it is
    given."""

    __slots__ = (
        "_drawing",
        "_glides",
        "_height",
        "_is_open",
        "_node",
        "_text_size",
        "_width",
        "_wrong",
    )

    def __init__(self, node: Canvas) -> None:
        self._node = node
        # Whether `draw` has it.
        self._is_open = False
        self._width = 0.0
        self._height = 0.0
        self._text_size = 0.0
        self._drawing = CanvasDrawing()
        self._glides = _Glides()
        # The first call that was wrong, and why.
        self._wrong: tuple[Call, str] | None = None

    @property
    def width(self) -> float:
        """The width of the canvas."""
        return self._width

    @property
    def height(self) -> float:
        """The height of the canvas."""
        return self._height

    def fill(self, color: Color, opacity: float = 1.0) -> Brush:
        """Fills the next shape: ``pen.fill(Color.ACCENT).rect(bar)``. ``opacity``
        says how much of the colour covers what is below: 0 is nothing and 1 the
        whole colour."""
        return Brush(self, color, opacity, -1)

    def stroke(self, color: Color, width: float, opacity: float = 1.0) -> Brush:
        """Draws the outline of the next shape, with a line of this width. Half of it
        is on each side of the edge."""
        # Below 0 is what fills. A line that is less than nothing wide is none.
        return Brush(self, color, opacity, 0 if width < 0 else width)

    def text_size(self, size: float) -> None:
        """The size of the font of the texts that follow. At first it is that of a
        label, to which 0 returns."""
        if not self._is_open:
            return
        if why := _wrong_font(size):
            self._refuse("text_size", why)
        else:
            self._text_size = size

    def measure(self, text: str) -> Size:
        """The size that this text has."""
        if not self._is_open:
            return Size(0, 0)
        if why := _wrong_text(text):
            self._refuse("measure", why)
        elif self._is_there():
            return Size(*self._node.measure_(text, self._text_size))
        return Size(0, 0)

    def part(self, name: str, text: str, frame: Rect) -> bool:
        """Makes a place in the drawing a part that the user can choose, with a
        click, the arrow keys or a screen reader, as an option of a radio group. The
        name is the value of the canvas then, and ``text`` is what people hear of the
        part.

        Returns whether it is the chosen one. It shows nothing by itself, but the
        ring of the focus."""
        if not self._is_open:
            return False
        if why := _wrong_places(*frame) or _wrong_text(name) or _wrong_text(text):
            self._refuse("part", why)
            return False
        self._drawing.part(name, text, frame)
        return self._is_there() and self._node.is_chosen_(name)

    def glide(self, name: str, value: float, seconds: float) -> float:
        """``value``, or a number on the way there: when a value of this name is
        another one than in the drawing before, it goes there evenly within so many
        seconds. It ends at the value exactly.

        The first value of a name is there at once, and so is each while nobody can
        see the canvas or the user has switched animations off."""
        if not self._is_open:
            return value
        if why := _wrong_number(value) or _wrong_number(seconds) or _wrong_text(name):
            self._refuse("glide", why)
            return value
        now = self._glides.glide(name, float(value), seconds)
        if now is None:
            self._refuse("glide", f'the name "{name}" has two values in this drawing')
            return value
        return now

    def _is_there(self) -> bool:
        """Whether the drawing has not destroyed its canvas."""
        return self._node._computed_size() is not None

    def _take_wrong(self) -> tuple[Call, str] | None:
        wrong, self._wrong = self._wrong, None
        return wrong

    def _refuse(self, method: str, why: str) -> None:
        """Keeps why a call cannot be done. The first one counts."""
        if self._is_open and self._wrong is None:
            self._wrong = (Call("Pen", method), why)


class _Picture:
    """What a canvas draws, and when."""

    __slots__ = ("_is_drawing", "_pen", "_ui", "_value")

    def __init__(self, ui: Ui, node: Canvas, value: Computed[Any]) -> None:
        self._ui = ui
        self._pen = Pen(node)
        self._value = value
        self._is_drawing = False

    def show(self, *_value: object) -> None:
        """Draws, if there is a reason to."""
        # Never within itself, as nothing runs while something is only computed.
        if self._is_drawing:
            return
        self._is_drawing = True
        try:
            self._show()
        finally:
            self._is_drawing = False

    def _show(self) -> None:
        pen, value = self._pen, self._value
        node, glides = pen._node, pen._glides
        width, height, time, is_animated, is_outdated = node.view_()
        if not (is_outdated or glides.is_moving or value.is_outdated):
            return
        if width <= 0 or height <= 0:
            # The platform may not have laid it out yet, but the parts are asked for:
            # the layout of Nativane is done by then.
            width, height = node._computed_size() or (0.0, 0.0)
        if width <= 0 or height <= 0:
            return
        pen._width, pen._height = width, height
        pen._text_size = 0.0
        pen._drawing = CanvasDrawing()
        pen._wrong = None
        glides.begin(time, is_animated)
        pen._is_open = True
        try:
            is_done = value.run(pen)
        finally:
            pen._is_open = False
        drawing, pen._drawing = pen._drawing, CanvasDrawing()
        wrong = pen._take_wrong()
        if not pen._is_there():
            # Only the first error is told, and that of the pen was before every other
            # one. An exception without one has been told already.
            if wrong:
                report(self._ui, *wrong)
            elif is_done:
                value.complain("the drawing has destroyed its canvas")
            return
        glides.end()
        if not is_done or wrong:
            # The drawing before stays, until there is another reason to draw.
            glides.is_moving = False
            node.tried_(width, height)
            if wrong:
                report(self._ui, *wrong)
            return
        node.draw_(drawing)
        if glides.is_moving:
            node.animate_()


def _first_alone(
    draw: Callable[[Pen, T], object],
) -> Callable[[Pen, T], None]:
    """``draw``, whose exception is no second error: the first one of a drawing is
    told, and if the pen has one already, that was before."""

    def drawing(pen: Pen, value: T) -> None:
        try:
            draw(pen, value)
        except Exception:
            if pen._wrong is None:
                raise

    return drawing


def canvas(ui: Ui, value: Signal[T], draw: Callable[[Pen, T], object]) -> Canvas:
    """Makes a canvas, which shows what ``draw`` draws of the value of a state or a
    signal. It gets a pen and the value, and what it returns is not used.

    ``draw`` runs when the value has changed, the size, or which part is chosen, and
    with each picture while a ``Pen.glide`` is on its way: right before the picture
    that shows it, so it only draws and does not wait for anything. It begins with an
    empty drawing each time. What holds for the function of ``Signal.map`` holds for
    it: it changes no state and reads no other one, so ``combine`` several. Nor does
    it destroy the canvas. An exception that it raises is an error of the drawing.

    A canvas has no size by itself, so give it one, or let it ``grow``::

        def draw(pen: Pen, level: float) -> None:
            middle, radius = pen.width / 2, pen.height / 2
            pen.fill(Color.SEPARATOR).circle(middle, radius, radius)
            pen.fill(Color.ACCENT).circle(middle, radius, radius * level)

        level = ui.state(0.3)
        ui.window().child(canvas(ui, level, draw).width(80).height(80))
    """
    node = _generated.canvas(ui)
    # What is no function is left as it is, for the error that says so.
    function = _first_alone(draw) if callable(draw) else draw
    computed: Computed[T] = Computed(ui, "Canvas", "draw", value, function)
    if computed.signal is not None:
        picture = _Picture(ui, node, computed)
        node.on_frame_(picture.show)
        node.follow(computed.signal, picture.show)
    return node
