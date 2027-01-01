"""A drawing by the application, with parts that the user can choose, for charts,
ratings and diagrams::

    def draw(pen: Pen, level: float) -> None:
        middle, radius = pen.width / 2, pen.height / 2
        pen.fill(Color.SEPARATOR).circle(middle, radius, radius)
        pen.fill(Color.ACCENT).circle(middle, radius, radius * level)

    level = ui.state(0.3)
    ui.window().child(canvas(ui, level, draw).width(80).height(80))
"""

from nativane import Rect

from ._generated import Canvas
from ._pen import Brush, Color, Pen, Size, canvas

__all__ = ["Brush", "Canvas", "Color", "Pen", "Rect", "Size", "canvas"]
