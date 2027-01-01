# Extensions: a canvas and a browser view

A proposal to the owner. Nothing of it is built. A small trial with GTK has tested the main ideas.

## In short

- **An extension is a library of its own that makes a widget and knows nothing of Nativane.** Its binding puts the widget into a NativeHost, with functions that every application has today.
- **The browser view first.** Eleven functions around the browser that the system has.
- **The canvas after it, smaller than its ticket.** Sixteen functions for charts, ratings and diagrams. One drawing for all platforms, instead of up to 380 lines for each.

![A chart and a rating with stars, drawn by the trial](m5-extensions/chart.png)

*The trial: both drawings are the Python code below. Mouse, arrow keys and animation work.*

## 1. What an extension is

C++, Python and Go share one library, 3.5 MB with GTK. A second one in Rust that used the crate `nativane` would bring a second core, which knows nothing of the windows of the first. Four ways around that:

| | Size | Who can write one |
|---|---|---|
| **A. A library that only makes a widget** | 0.4 MB | anybody |
| B. A library that calls ours in C | as A | anybody |
| C. A part of our library | 0.07 MB, for everybody | only we |
| D. A file in C for each platform | under 0.1 MB | anybody |

- **B** has to find our library in the running program. With Python on Linux it did not, which could be repaired. But a program in Rust has no such library.
- **C** suits the canvas, but the browser view would make every program on Linux need WebKitGTK: 240 MB on Debian 13. Or we would ship four libraries in place of one.
- **D** is C and Objective-C by hand, Python needs it compiled anyway, and it does not help in a browser.

**I recommend A.** The trial is one: 0.4 MB, of which any library in Rust with GTK has 0.33.

**What it costs:** one more package for each language, with the library in it: a wheel, a CMake package, a Go module. In Rust it is a normal crate.

**Described as data,** in the format of `spec/nativane.toml`, with two additions: calls such as `back`, and shapes.

```toml
[extension]
name = "browser"

[[kind]]
name = "BrowserView"
properties = ["address", "html"]
events = ["title", "message"]
calls = ["back", "forward", "reload"]
```

From this our generator writes the C header, the bindings, the reference and a page for the skill. Others use it too: they write the description and the widget, and need nothing from us.

**What NativeHost lacks for it.** All of it helps the guide on own controls too:

- **For agents:** a host can tell its value and its parts, and take `click` and `set-value`. Today an agent sees only a type and a frame.
- A handle of the extension's own that can be a child.
- An error names the line of the application, not one in the extension.
- In Python on Linux, `content` takes the address of a widget, as on macOS.

## 2. The canvas

A function draws, and gets the value of a signal. It runs again when the signal or the size changes. Several signals are combined. The ticket wants every signal followed that is read; I would name them, as [everywhere else](../adr/0005-signals-order-in-core-values-in-host.md).

**A chart, operated with mouse and keyboard.** `Month` belongs to the application; its `words()` gives "Jan: 40".

```python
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
    .value(chosen)
    .on_change(chosen.set)
    .accessible_label("Sold in a month")
    .width(268)
    .height(112)
)
```

```rust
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
    .value(chosen)
    .on_change(move |key| chosen.set(key))
    .accessible_label("Sold in a month")
    .width(268)
    .height(112);
```

```cpp
void draw(pen& pen, const std::vector<month>& months)
{
    const double wide = pen.width() / months.size();
    double x = 0;
    for (const month& month : months) {
        const double high = pen.glide(month.name, month.sold, 0.2);
        const rect bar{x, 90 - high, wide - 8, high};
        const bool is_chosen = pen.part(month.name, month.words(), bar);
        pen.fill(is_chosen ? color::accent : color::muted)
            .round_rect(bar, 3);
        pen.fill(color::text).text(x, 94, month.name);
        x += wide;
    }
}

auto chart = canvas(ui, months, draw)
                 .value(chosen)
                 .on_change([=](std::string key) { chosen.set(key); })
                 .accessible_label("Sold in a month")
                 .width(268)
                 .height(112);
```

```go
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
	BindValue(chosen).
	OnChange(chosen.Set).
	AccessibleLabel("Sold in a month").
	Width(268).
	Height(112)
```

**`part` is the main idea.** It names a place in the drawing. From that one line come the click, the arrow keys, the ring of the focus, the name for screen readers, and what an agent sees:

```
$ nativane node sales
sales Canvas "Sold in a month" value="Mar" 16,16 268x112
  part "Jan": "Jan: 40" 16,66 37x40
  ...
$ nativane set-value sales Apr
```

Parts behave as the options of a RadioGroup: one is chosen, and the arrows choose the next. Flutter does [something similar](https://api.flutter.dev/flutter/rendering/CustomPainter/semanticsBuilder.html), for screen readers only.

**All functions:**

| | |
|---|---|
| Canvas | `value`, `on_change` |
| Pen | `width`, `height`, `fill`, `stroke`, `measure`, `part`, `glide` |
| After `fill` or `stroke` | `rect`, `round_rect`, `circle`, `polyline`, `polygon`, `text` |
| Text | `text_size` |

- **`glide`** is the whole animation: the way from the last value to the new one, in a given time. It ends exactly at the value, stops out of view, and jumps if the user has switched animations off. egui has [the same](https://docs.rs/egui/latest/egui/struct.Context.html#method.animate_value_with_time).
- **Colours** are roles: `accent`, `text`, `muted`, `background`, `separator`. Light, dark and disabled need no new drawing. One of your own takes two values, for light and dark.

**The stars of the guide,** on every platform:

```python
def corner(star: int, n: int) -> tuple[float, float]:
    angle = math.radians(n * 36 - 90)
    radius = 4.8 if n % 2 else 10.5
    x = 28 * star + 12 + radius * math.cos(angle)
    return x, 12.6 + radius * math.sin(angle)

def draw(pen: Pen, rating: int) -> None:
    filled = pen.glide("filled", rating, 0.2)
    for star in range(5):
        frame = Rect(28 * star, 0, 28, 26)
        pen.part(str(star + 1), in_words(star + 1), frame)
        points = [corner(star, n) for n in range(10)]
        full = min(max(filled - star, 0), 1)
        pen.fill(Color.ACCENT, full).polygon(points)
        pen.stroke(Color.ACCENT, 1.5).polygon(points)

stars = (
    canvas(ui, rating, draw)
    .value(rating.map(str))
    .on_change(lambda key: rating.set(int(key)))
    .accessible_label("Rating").width(140).height(26)
)
```

These are 22 lines. The guide needs 783 in Python: 210 for GTK, 362 for Windows, 211 for macOS. Only the digit keys are missing.

### What draws

| | Draws | Text |
|---|---|---|
| GTK4 | [GSK](https://docs.gtk.org/gsk4/struct.Path.html) | Pango |
| Windows | [Direct2D](https://learn.microsoft.com/en-us/windows/win32/direct2d/direct2d-portal) | [DirectWrite](https://learn.microsoft.com/en-us/windows/win32/directwrite/direct-write-portal) |
| macOS | [Core Graphics](https://developer.apple.com/documentation/coregraphics) | [Core Text](https://developer.apple.com/documentation/coretext) |
| Browser | [Canvas 2D](https://developer.mozilla.org/en-US/docs/Web/API/CanvasRenderingContext2D) | the same |

One renderer for all would be less work. But with [tiny-skia](https://crates.io/crates/tiny-skia) and [cosmic-text](https://crates.io/crates/cosmic-text) the library has 2.8 MB, seven times as much, and its text looks unlike that of a Label beside it. **I recommend the platform's own.**

### How fast

The binding writes the drawing into one list of numbers and one text, and hands both over in one call. 10,000 shapes, 1,000 of them texts, from Python, on our ARM server without a graphics card:

| | |
|---|---|
| Python draws | 11 ms |
| one call, 578 kB | 0.1 ms |
| GTK builds the picture | 13 ms |
| pixels, on the processor | 46 ms (Cairo: 32) |

At 60 pictures a second there are 16 ms for each, so 10,000 moving shapes are too many for Python here, and 1,000 are not. A call for each shape would take three times as long as the list. Cairo is faster here, but only GSK can use a graphics card, so I would take GSK.

**Since it is built,** from Rust, on the same server while others worked on it (`extensions/canvas/examples/times.rs`): 10,000 shapes are drawn in 0.3 ms and handed over in 0.9 ms. GTK builds the picture in 17 ms, and its pixels on the processor take 69 ms. From a key to the picture that shows the choice it takes 15 ms with 10 shapes, 27 ms with 1,000 and 195 ms with 10,000. The 11 ms for Python above are those of the trial: with the pen as it is, which has a brush, checks each call and writes each shape, Python takes 19 ms for the 10,000 shapes, and Go under 1 ms.

### Left out

- **At first:** curves, pictures, clipping, moving and turning, free pointer and keys, the wheel. The ticket has them. A chart does not need them, a game does.
- **For good:** layers, effects, printing, 3D, editing text. For these there is NativeHost.

## 3. The browser view

**Built since, with GTK4 and on macOS, as experimental** ([README](../../extensions/browser/README.md)), and it differs from what follows: a page is shown only once its address is known and the application was told of it, and of the names of WebKit that Apple does not document it uses one alone, `mediaDevicesEnabled`.

```python
view = browser(ui).address("https://example.org").grow(1)
view.on_title(title.set).on_error(problem.set)
ui.button().text("Back").on_click(view.back)
```

**All functions:** `address`, `html`, `back`, `forward`, `reload`, `on_title`, `on_address`, `on_error`, `on_new_window`, `send`, `on_message`.

| | Engine | On the user's machine |
|---|---|---|
| GTK4 | WebKitGTK, by [`webkit6`](https://docs.rs/webkit6/latest/webkit6/) | a package, [54 MB to load](https://packages.debian.org/trixie/libwebkitgtk-6.0-4) |
| Windows | WebView2, by [`webview2-com`](https://crates.io/crates/webview2-com) | [in Windows 11](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/evergreen-vs-fixed-version), and on most with 10 |
| macOS | WKWebView, by [`objc2-web-kit`](https://crates.io/crates/objc2-web-kit) | always |
| Browser | `<iframe>` | always |

All three crates can be had under the MIT licence. `webview2-com` has one owner, and its last release is of March 2026.

- **If the engine is missing:** on Windows `on_error` says so, with Microsoft's address for it. On Linux the program does not start, as without GTK, so its package has to ask for WebKitGTK. In Python only the `import` fails.
- **Tab** has to leave the page. GTK needs [a trick that we know](../acceptance-m1.md#a-browser-view-in-a-nativehost). WebView2 [tells us](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2controller#add_movefocusrequested) when Tab wants out.
- **In the browser** an `<iframe>` hides the title, address and history of a foreign page, and many sites [refuse to be shown](https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/X-Frame-Options) in one. So there: `address`, `html` and messages. The rest is an error that says so.

**Why not [`wry`](https://github.com/tauri-apps/wry)?** It is very active, MIT or Apache-2.0, and made for whole windows. On Linux it uses GTK 3, which GTK 4 [does not allow](https://github.com/GNOME/gtk/blob/4.18.0/gtk/gtkmain.c#L499) in the same program. The [move to GTK 4](https://github.com/tauri-apps/wry/pull/1767) "will take a while still", a maintainer wrote in December. On Windows it does not listen when Tab wants out. We should learn from it, not use it.

### Safe defaults

- **Messages only for HTML that the application gives itself.** A page from an address can neither send nor receive any. If the user follows a link out of the HTML, the way is closed. Messages are text. An editor or a map in the view needs them, so I would have them from the start.
- **A new window** never opens. `on_new_window` gets its address.
- **Downloads, camera, microphone, place and `file:` addresses** are refused. The user may choose a file for a page.
- **Nothing is kept** after the end, so a sign-in is lost. Keeping it can come later.
- On Windows, `html` takes [at most 2 MB](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2#navigatetostring).

## 4. The order

Small is like `follow`, medium like the Slider, large like the Table.

| | Step | Size |
|---|---|---|
| 1 | The frame: description, generator, what NativeHost lacks | medium |
| 2 | Browser view with GTK and on macOS | medium |
| 3 | Browser view on Windows and in the browser | medium |
| 4 | Canvas with GTK and in the browser | large |
| 5 | Canvas on Windows and macOS | large |
| 6 | What the canvas leaves out at first, when somebody asks | medium |

- **If you want only one,** take the browser view: less code, and a chart can be drawn in it, at the price of a whole browser.
- **Best left to others:** ready charts, maps, code editors, 3D. They can be extensions, or pages in the browser view.

## Not tried

- Anything on Windows and macOS, and a graphics card.
- Parts for screen readers and for agents, and the ring of the focus. Screen readers are the most work on Windows and macOS; [AccessKit](https://accesskit.dev/) (MIT or Apache-2.0) may do it.
- WebView2 and WKWebView in a NativeHost.
- C++, Rust and Go: the code above was only checked by the compilers, against empty functions.

## Questions to the owner

1. **Shall an extension be a library of its own that only makes a widget, with bindings generated from a description?** I recommend yes.
2. **Shall the browser view come first, or the canvas?** I recommend the browser view.
3. **Shall the canvas draw with the means of each platform, and not with one renderer for all?** I recommend yes.
4. **Shall the canvas begin smaller than its ticket, without pictures, curves, turning and free pointer and keys?** I recommend yes.
5. **Shall messages be in the first browser view, but only for HTML that the application gives itself?** I recommend yes.
