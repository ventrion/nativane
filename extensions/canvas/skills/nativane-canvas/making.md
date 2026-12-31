# Make a Canvas

`canvas(ui, value, draw)` makes one. `value` is a state or a signal, and `draw` a function of your own that gets a pen and the value. It draws all of it, each time from an empty canvas.

In a browser it is the same code and `Cargo.toml`, built for `wasm32-unknown-unknown` like the rest of the application; only Rust runs there.

A chart, whose bars the user chooses with the mouse, the arrow keys or a screen reader, in Rust:

```rust
use nativane::{State, Ui};
use nativane_canvas::{Canvas, Color, Pen, Rect, canvas};

#[derive(Clone, PartialEq)]
struct Month {
    name: String,
    sold: f64,
}

fn draw(pen: &mut Pen, months: &Vec<Month>) {
    let wide = pen.width() / months.len() as f64;
    for (at, month) in months.iter().enumerate() {
        let high = pen.glide(&month.name, month.sold, 0.2);
        let bar = Rect::new(at as f64 * wide, 90.0 - high, wide - 8.0, high);
        let words = format!("{}: {}", month.name, month.sold);
        let color = match pen.part(&month.name, &words, bar) {
            true => Color::Accent,
            false => Color::Muted,
        };
        pen.fill(color).round_rect(bar, 3.0);
        pen.fill(Color::Text).text(bar.x, 94.0, &month.name);
    }
}

fn chart(ui: Ui, months: State<Vec<Month>>) -> Canvas {
    let chosen = ui.state(String::from("Mar"));
    canvas(ui, months, draw)
        .value(chosen)
        .on_change(move |name| chosen.set(name))
        .accessible_label("Sold in a month")
        .width(268)
        .height(112)
}
```

| Pen | |
|---|---|
| `width()`, `height()` | the size of the canvas, in logical pixels like all places and sizes |
| `fill(paint)`, `stroke(paint, width)` | what draws the next shape: filled, or its outline |
| `text_size(size)` | the font of the texts that follow; without it, or with 0, that of a Label |
| `measure(text)` | the size that this text has |
| `part(name, text, frame)` | makes a place a part that the user can choose, and returns whether it is the chosen one |
| `glide(name, value, seconds)` | `value`, or a number on the way there from the one that this name had before |

After `fill` or `stroke`: `rect(frame)`, `round_rect(frame, radius)`, `circle(x, y, radius)`, `polyline(points)`, `polygon(points)`, `text(x, y, text)`.

- **`draw` only draws.** It runs again when the value changes, the size or the chosen part, and with each picture while something glides. It may not read another state or set one, as in `map`: name several with `combine`.
- **Give it a size,** with `width` and `height` or `grow`. It has none by itself, and then nothing is drawn.
- **Colours are roles:** `Accent`, `Text`, `Muted`, `Background`, `Separator`. They follow light, dark and disabled. One of your own is `Color::Own(0x1c71d8, 0x78aeed)`, for light and for dark. `Color::Accent.opacity(0.5)` lets something through.
- **Parts are the options of a RadioGroup** for the user. `value` is the name of the chosen one. Without an `on_change` that takes the choice over, it is undone.
- **Each name is there once** in a drawing, for `part` and for `glide`.
- **What is less than nothing wide or high** shows nothing, so a small window needs no `if`. A number that is infinite or none is an error with its line, and the drawing before stays. So is a place or a size of more than 16,777,216, and a font of more than 8,192.
