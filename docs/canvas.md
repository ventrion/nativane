# The canvas: charts and drawings of your own

<!-- summary: Charts, ratings and diagrams that the application draws itself, with parts that the user can choose. -->

A canvas shows what a function of your application draws: a chart, a rating, a diagram or a plan of seats. It is the same drawing on Linux with GTK4, on Windows, on macOS and in the browser, each with the means of that platform: sharp at every scale, with the fonts of a Label and with colours that follow light and dark.

- **Shapes and texts:** rectangles, also with round corners, circles, lines, polygons and texts, filled or as outlines.
- **Parts:** a place in the drawing that the user can choose, such as a bar of a chart. The mouse, the keyboard and screen readers reach the parts, and a coding agent reads and clicks them with `nativane`.
- **Glide:** a number that moves to its new value instead of jumping there, such as the height of a bar. It is still where the user has switched animations off.

## Add it

The canvas is an extension, a package of its own next to Nativane's, in the same version. An application depends on both.

| Language | Package | It begins with |
|---|---|---|
| Rust | `cargo add nativane-canvas` | `use nativane_canvas::canvas;` |
| C++ | the archive `nativane-canvas` of the release, with `find_package(nativane-canvas)` and the target `nativane-canvas::nativane-canvas` | `#include <nativane_canvas.hpp>`, after the header of the platform |
| Python | `pip install nativane-canvas` | `from nativane_canvas import canvas` |
| Go | `go get github.com/ventrion/nativane/extensions/canvas/go`, and the library from the archive | `canvas.New` |
| TypeScript | the package `@nativane/canvas`, which comes to npm with the next release | `import { canvas } from "@nativane/canvas"` |
| C#, experimental | `Nativane.Drawing`, for now from a checkout, see below | `using Nativane.Drawing;`, `Canvas.Of` |

**C# from a checkout:** the package is not on NuGet yet. Set up the project as the [reference](../skills/nativane/reference/csharp.md#install-it) says, and build the library of the canvas in the checkout: `cargo build -p nativane-canvas --lib --no-default-features --features "c-abi widget"`. Then add to the project, beside the lines for Nativane:

- a `ProjectReference` to `../nativane/extensions/canvas/csharp/Nativane.Drawing.csproj`,
- a line `None` like that for `*nativane_ffi`, which copies `../nativane/target/debug/*nativane_canvas.so` beside the program. The file ends with `.dylib` on macOS and with `.dll` on Windows.

A coding agent reads the skill of the canvas, [`nativane-canvas`](../extensions/canvas/skills/nativane-canvas/SKILL.md), next to the skill of Nativane.
