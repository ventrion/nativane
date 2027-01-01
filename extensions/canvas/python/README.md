# nativane-canvas

A canvas shows what a function of your application draws, in an application with [Nativane](https://nativane.dev): a chart, a rating or a diagram. It draws with GTK4 on Linux, Direct2D on Windows and Core Graphics on macOS, sharp at every scale, with the fonts and the colours of the platform. The user chooses its parts with the mouse, the keyboard or a screen reader.

**This is an alpha.** The API still changes, and a new version may break an application: name the exact version that you use.

```sh
pip install nativane-canvas
```

What was sold in each month, of which the user chooses one:

```python
"""What was sold in each month, of which the user chooses one."""

from dataclasses import dataclass, replace

from nativane import App, State, Ui

# snippet: chart
from nativane_canvas import Color, Pen, Rect, canvas


@dataclass(frozen=True)
class Month:
    name: str
    sold: float

    def words(self) -> str:
        return f"{self.name}: {self.sold:g}"


def draw(pen: Pen, months: list[Month]) -> None:
    wide = pen.width / len(months)
    for at, month in enumerate(months):
        high = pen.glide(month.name, month.sold, 0.2)
        bar = Rect(at * wide, 90 - high, wide - 8, high)
        is_chosen = pen.part(month.name, month.words(), bar)
        color = Color.ACCENT if is_chosen else Color.MUTED
        pen.fill(color).round_rect(bar, 3)
        pen.fill(Color.TEXT).text(bar.x, 94, month.name)


# end: chart


def words(months: list[Month], chosen: str) -> str:
    return next((month.words() for month in months if month.name == chosen), "")


def build(ui: Ui) -> None:
    sold = [("Jan", 40), ("Feb", 65), ("Mar", 82), ("Apr", 54)]
    months = ui.state([Month(name, each) for name, each in sold])
    chosen: State[str] = ui.state("Mar")

    # snippet: chart
    chart = (
        canvas(ui, months, draw)
        .id("sales")
        .value(chosen)
        .on_change(chosen.set)
        .accessible_label("Sold in a month")
        .width(268)
        .height(112)
    )
    # end: chart

    def halve() -> None:
        months.update(lambda all: [replace(one, sold=one.sold / 2) for one in all])

    ui.window().id("main").title("Sales").child(
        ui.column()
        .padding(16)
        .gap(12)
        .child(chart)
        .child(ui.label().id("words").text(months.combine(chosen, words)))
        .child(ui.button().id("halve").text("Halve").primary(True).on_click(halve))
    )


if __name__ == "__main__":
    App("dev.nativane.Chart").run(build)
```

[The canvas](https://nativane.dev/docs/canvas/) has the whole guide.

Licence: Apache-2.0. Source, documents and issues: [github.com/ventrion/nativane](https://github.com/ventrion/nativane).
