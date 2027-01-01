"""A rating with stars."""

import math

from nativane import App, Ui
from nativane_canvas import Color, Pen, Rect, canvas


def corner(star: int, n: int) -> tuple[float, float]:
    angle = math.radians(n * 36 - 90)
    radius = 4.8 if n % 2 else 10.5
    x = 28 * star + 12 + radius * math.cos(angle)
    return x, 12.6 + radius * math.sin(angle)


def in_words(stars: int) -> str:
    return "1 star" if stars == 1 else f"{stars} stars"


def draw(pen: Pen, rating: int) -> None:
    filled = pen.glide("filled", rating, 0.2)
    for star in range(5):
        frame = Rect(28 * star, 0, 28, 26)
        pen.part(str(star + 1), in_words(star + 1), frame)
        points = [corner(star, n) for n in range(10)]
        full = min(max(filled - star, 0), 1)
        pen.fill(Color.ACCENT, full).polygon(points)
        pen.stroke(Color.ACCENT, 1.5).polygon(points)


def build(ui: Ui) -> None:
    rating = ui.state(3)
    is_open = ui.state(True)
    stars = (
        canvas(ui, rating, draw)
        .id("rating")
        .value(rating.map(str))
        .on_change(lambda key: rating.set(int(key or 0)))
        .accessible_label("Rating")
        .enabled(is_open)
        .width(140)
        .height(26)
    )

    ui.window().id("main").title("Stars").width(240).child(
        ui.column()
        .padding(16)
        .gap(12)
        .child(stars)
        .child(ui.label().id("words").text(rating.map(in_words)))
        .child(ui.button().id("none").text("None").on_click(lambda: rating.set(0)))
        .child(
            ui.checkbox()
            .id("open")
            .text("Open")
            .checked(is_open)
            .on_change(is_open.set)
        )
    )


if __name__ == "__main__":
    App("dev.nativane.Stars").run(build)
