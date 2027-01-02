<!-- Generated from the API of Nativane. Do not edit. -->
# Make a Canvas

`canvas(ui, value, draw)` makes one. `value` is a state or a signal, and `draw` a function of your own that gets a pen and the value. It draws all of it, each time from an empty canvas.

In a browser it is the same code and `Cargo.toml` as in Rust elsewhere, built for `wasm32-unknown-unknown` like the rest of the application; only Rust runs there.

A chart, whose bars the user chooses with the mouse, the arrow keys or a screen reader. `months` is a state with a list, and `chosen` one with a text.

In Rust:

```rust
use nativane_canvas::{Color, Pen, Rect, canvas};

#[derive(Clone, PartialEq)]
struct Month {
    name: String,
    sold: f64,
}

impl Month {
    fn words(&self) -> String {
        format!("{}: {}", self.name, self.sold)
    }
}

fn draw(pen: &mut Pen, months: &Vec<Month>) {
    let wide = pen.width() / months.len() as f64;
    for (at, month) in months.iter().enumerate() {
        let high = pen.glide(&month.name, month.sold, 0.2);
        let bar = Rect::new(at as f64 * wide, 90.0 - high, wide - 8.0, high);
        let color = match pen.part(&month.name, &month.words(), bar) {
            true => Color::Accent,
            false => Color::Muted,
        };
        pen.fill(color).round_rect(bar, 3.0);
        pen.fill(Color::Text).text(bar.x, 94.0, &month.name);
    }
}

        let chart = canvas(ui, months, draw)
            .id("sales")
            .value(chosen)
            .on_change(move |key| chosen.set(key))
            .accessible_label("Sold in a month")
            .width(268)
            .height(112);
```

In C++, where `canvas` is a function whose result has a type for `auto`:

```cpp
using nativane_canvas::canvas, nativane_canvas::color, nativane_canvas::pen, nativane_canvas::rect;

struct month {
    std::string name;
    double sold;

    std::string words() const { return std::format("{}: {}", name, sold); }
    bool operator==(const month&) const = default;
};

void draw(pen& pen, const std::vector<month>& months)
{
    const double wide = pen.width() / months.size();
    double x = 0;
    for (const month& month : months) {
        const double high = pen.glide(month.name, month.sold, 0.2);
        const rect bar{x, 90 - high, wide - 8, high};
        const bool is_chosen = pen.part(month.name, month.words(), bar);
        pen.fill(is_chosen ? color::accent : color::muted).round_rect(bar, 3);
        pen.fill(color::text).text(x, 94, month.name);
        x += wide;
    }
}

        auto chart = canvas(ui, months, draw)
                         .id("sales")
                         .value(chosen)
                         .on_change([=](std::string key) { chosen.set(key); })
                         .accessible_label("Sold in a month")
                         .width(268)
                         .height(112);
```

In Python, with the package `nativane-canvas`:

```python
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


    chart = (
        canvas(ui, months, draw)
        .id("sales")
        .value(chosen)
        .on_change(chosen.set)
        .accessible_label("Sold in a month")
        .width(268)
        .height(112)
    )
```

In TypeScript, with the package `@nativane/canvas`:

```ts
import { canvas, type Pen } from "@nativane/canvas";

interface Month {
  readonly name: string;
  readonly sold: number;
}

const words = (month: Month): string => `${month.name}: ${month.sold}`;

function draw(pen: Pen, months: readonly Month[]): void {
  const wide = pen.width / months.length;
  for (const [at, month] of months.entries()) {
    const high = pen.glide(month.name, month.sold, 0.2);
    const bar = { x: at * wide, y: 90 - high, width: wide - 8, height: high };
    const isChosen = pen.part(month.name, words(month), bar);
    pen.fill(isChosen ? "accent" : "muted").roundRect(bar, 3);
    pen.fill("text").text(bar.x, 94, month.name);
  }
}

  const chart = canvas(ui, months, draw)
    .id("sales")
    .value(chosen)
    .onChange((now) => chosen.set(now))
    .accessibleLabel("Sold in a month")
    .width(268)
    .height(112);
```

| Pen | Rust | C++ | Python | TypeScript |
|---|---|---|---|---|
| the size of the canvas, in logical pixels like all places and sizes | `width()`, `height()` | `width()`, `height()` | `width`, `height` | `width`, `height` |
| what draws the next shape: filled, or its outline | `fill(paint)`, `stroke(paint, width)` | `fill(paint)`, `stroke(paint, width)` | `fill(color, opacity=1)`, `stroke(color, width, opacity=1)` | `fill(color, opacity = 1)`, `stroke(color, width, opacity = 1)` |
| the font of the texts that follow; without it, or with 0, that of a Label | `text_size(size)` | `text_size(size)` | `text_size(size)` | `textSize(size)` |
| the size that this text has, with `width` and `height` | `measure(text)` | `measure(text)` | `measure(text)` | `measure(text)` |
| makes a place a part that the user can choose, and returns whether it is the chosen one | `part(name, text, frame)` | `part(name, text, frame)` | `part(name, text, frame)` | `part(name, text, frame)` |
| `value`, or a number on the way there from the one that this name had before | `glide(name, value, seconds)` | `glide(name, value, seconds)` | `glide(name, value, seconds)` | `glide(name, value, seconds)` |
| **After `fill` or `stroke`** | | | | |
| a rectangle, also with round corners | `rect(frame)`, `round_rect(frame, radius)` | `rect(frame)`, `round_rect(frame, radius)` | `rect(frame)`, `round_rect(frame, radius)` | `rect(frame)`, `roundRect(frame, radius)` |
| a circle around a point | `circle(x, y, radius)` | `circle(x, y, radius)` | `circle(x, y, radius)` | `circle(x, y, radius)` |
| lines from point to point, and with `polygon` back to the first | `polyline(&[(x, y)])`, `polygon(&[(x, y)])` | `polyline({{x, y}})`, `polygon({{x, y}})` with a vector of `point` | `polyline([(x, y)])`, `polygon([(x, y)])` | `polyline([[x, y]])`, `polygon([[x, y]])` |
| a text, whose upper left corner is there | `text(x, y, text)` | `text(x, y, text)` | `text(x, y, text)` | `text(x, y, text)` |
| **Paints** | | | | |
| a role, which follows light, dark and disabled | `Color::Accent`, `Text`, `Muted`, `Background`, `Separator` | `color::accent`, `text`, `muted`, `background`, `separator` | `Color.ACCENT`, `TEXT`, `MUTED`, `BACKGROUND`, `SEPARATOR` | `"accent"`, `"text"`, `"muted"`, `"background"`, `"separator"` |
| one of your own, for light and for dark | `Color::Own(0x1c71d8, 0x78aeed)` | `color::own(0x1c71d8, 0x78aeed)` | `Color.own(0x1c71d8, 0x78aeed)` | `{ light: 0x1c71d8, dark: 0x78aeed }` |
| lets something through | `Color::Accent.opacity(0.5)` | `color::accent.opacity(0.5)` | `fill(Color.ACCENT, 0.5)` | `fill("accent", 0.5)` |
| a place | `Rect::new(x, y, width, height)` | `rect{x, y, width, height}` | `Rect(x, y, width, height)` | `{ x, y, width, height }` |

- **`draw` only draws.** It runs again when the value changes, the size or the chosen part, and with each picture while something glides. It may not read another state or set one, as in `map`: name several with `combine`. In TypeScript it cannot be `async`.
- **Give it a size,** with `width` and `height` or `grow`. It has none by itself, and then nothing is drawn.
- **Parts are the options of a RadioGroup** for the user. `value` is the name of the chosen one. Without an `on_change` that takes the choice over, it is undone.
- **Each name is there once** in a drawing, for `part` and for `glide`.
- **What is less than nothing wide or high** shows nothing, so a small window needs no `if`. A number that is infinite or none is an error with its line, and the drawing before stays. So is a place or a size of more than 16,777,216, and a font of more than 8,192.

## In Go

The package is `github.com/ventrion/nativane/extensions/canvas/go`, imported as `canvas`, and `canvas.New` makes one.

```go
// Month is a bar of the chart.
type Month struct {
	Name string
	Sold float64
}

// Words say what was sold.
func (m Month) Words() string { return fmt.Sprintf("%s: %g", m.Name, m.Sold) }

func draw(pen *canvas.Pen, months []Month) {
	wide := pen.Width() / float64(len(months))
	for i, month := range months {
		high := pen.Glide(month.Name, month.Sold, 0.2)
		x := float64(i) * wide
		bar := canvas.Rect{X: x, Y: 90 - high, Width: wide - 8, Height: high}
		color := canvas.Muted
		if pen.Part(month.Name, month.Words(), bar) {
			color = canvas.Accent
		}
		pen.Fill(color).RoundRect(bar, 3)
		pen.Fill(canvas.Text).Text(x, 94, month.Name)
	}
}

		chart := canvas.New(ui, months, draw).
			ID("sales").
			BindValue(chosen).
			OnChange(chosen.Set).
			AccessibleLabel("Sold in a month").
			Width(268).
			Height(112)
```

| Pen | Go |
|---|---|
| the size of the canvas | `Width()`, `Height()` |
| what draws the next shape: filled, or its outline | `Fill(color)`, `Stroke(color, width)` |
| the font of the texts that follow, and the size of one | `TextSize(size)`, `Measure(text)` with `Width` and `Height` |
| a part, and a value that glides | `Part(name, text, frame)`, `Glide(name, value, seconds)` |
| shapes, after `Fill` or `Stroke` | `Rect(frame)`, `RoundRect(frame, radius)`, `Circle(x, y, radius)`, `Text(x, y, text)` |
| lines, with a slice of `canvas.Point` | `Polyline(points)`, `Polygon(points)` |
| colours, and one through which something is seen | `canvas.Accent`, `Text`, `Muted`, `Background`, `Separator`, `canvas.Own(light, dark)`, `canvas.Accent.Opacity(0.5)` |
| a place | `canvas.Rect{X: x, Y: y, Width: width, Height: height}` |

## In C#

The package is `Nativane.Canvas`, with the namespace `Nativane.Drawing`, and `Canvas.Of(ui, value, draw)` makes one. In a file that also uses `System.Drawing`, `Color` is ambiguous: `Nativane.Drawing.Color` says which.

```csharp
using Nativane.Drawing;

static void Draw(Pen pen, IReadOnlyList<Month> months)
{
    var wide = pen.Width / months.Count;
    for (var at = 0; at < months.Count; at++)
    {
        var month = months[at];
        var high = pen.Glide(month.Name, month.Sold, 0.2);
        var bar = new Rect(at * wide, 90 - high, wide - 8, high);
        var isChosen = pen.Part(month.Name, month.Words, bar);
        pen.Fill(isChosen ? Color.Accent : Color.Muted).RoundRect(bar, 3);
        pen.Fill(Color.Text).Text(bar.X, 94, month.Name);
    }
}

    var chart = Canvas.Of(ui, months, Draw)
        .Id("sales")
        .Value(chosen)
        .OnChange(chosen.Set)
        .AccessibleLabel("Sold in a month")
        .Width(268)
        .Height(112);
```

| Pen | C# |
|---|---|
| the size of the canvas | `Width`, `Height` |
| what draws the next shape: filled, or its outline | `Fill(color, opacity: 1)`, `Stroke(color, width, opacity: 1)` |
| the font of the texts that follow, and the size of one | `TextSize(size)`, `Measure(text)` with `Width` and `Height` |
| a part, and a value that glides | `Part(name, text, frame)`, `Glide(name, value, seconds)` |
| shapes, after `Fill` or `Stroke` | `Rect(frame)`, `RoundRect(frame, radius)`, `Circle(x, y, radius)`, `Text(x, y, text)` |
| lines, with a list of points | `Polyline([(x, y), (x, y)])`, `Polygon([(x, y), (x, y)])` |
| colours | `Color.Accent`, `Text`, `Muted`, `Background`, `Separator`, `Color.Own(light, dark)` |
| a place | `new Rect(x, y, width, height)` |
