# Put Nativane into an application that you have

<!-- without: TypeScript -->

<!-- summary: A page of a program that exists, with its own windows and loop, comes from Nativane. -->

At the end you have a program of GTK, Win32 or AppKit whose window, sidebar and loop are its own, and whose page "Appearance" comes from Nativane. This is the way to write a settings page, a panel or a new part of a large program once and show it on each system, or to move a program over one part at a time.

<!-- picture: embedded main -->

```text
+-- Preferences ---------------------+
| General     |  Name of the profile |
| Appearance< |  [ Default         ] |
|             |  [ ] Compact lists   |
|             |  [ Save ]  Not saved |
+-------------+----------------------+
  your program    the page of Nativane
```

The program is the example `embedded`, in Rust, C++, Python, Go and C#. TypeScript cannot do this yet: its binding has no `start`. The page is the same on every platform; the few lines that put it into the window are those of each platform. C has the same with `nva_app_new_within`, `nva_app_start` and `nva_gtk_window_widget`, `nva_win32_window_widget` or `nva_appkit_window_widget`. If you have not used Nativane yet, read [A form](form.md) first.

## 1. The page

The page is a function that builds a Window, as in any application. It knows nothing of where it is shown.

<!-- code: page of crates/nativane/examples/embedded/page.rs bindings/cpp/examples/embedded/page.hpp bindings/python/examples/appearance.py bindings/go/examples/embedded/page.go bindings/csharp/examples/embedded/Page.cs -->

**Rust**

```rust
use nativane::{Align, Ui, Window};

pub fn appearance(ui: Ui) -> Window {
    let name = ui.state(String::from("Default"));
    let saved = ui.state(String::from("Not saved yet"));
    let window = ui.window().id("main").title("Appearance");
    window.child(
        ui.column()
            .padding(16)
            .gap(12)
            .align(Align::Stretch)
            .child(ui.label().text("Name of the profile"))
            .child(
                ui.text_input()
                    .id("name")
                    .accessible_label("Name of the profile")
                    .value(name)
                    .on_change(move |text| name.set(text)),
            )
            .child(ui.checkbox().id("compact").text("Compact lists"))
            .child(
                ui.row()
                    .gap(8)
                    .align(Align::Center)
                    .child(
                        ui.button()
                            .id("save")
                            .text("Save")
                            .primary(true)
                            .on_click(move || saved.set(format!("Saved as {}", name.get()))),
                    )
                    .child(ui.label().id("saved").text(saved)),
            ),
    )
}
```

**C++**

```cpp
inline nativane::window appearance(nativane::ui ui)
{
    using enum nativane::align;
    auto name = ui.state("Default");
    auto saved = ui.state("Not saved yet");
    return ui.window().id("main").title("Appearance").child(
        ui.column().padding(16).gap(12).align(stretch).children({
            ui.label().text("Name of the profile"),
            ui.text_input()
                .id("name")
                .accessible_label("Name of the profile")
                .value(name)
                .on_change([=](const std::string& text) { name.set(text); }),
            ui.checkbox().id("compact").text("Compact lists"),
            ui.row().gap(8).align(center).children({
                ui.button().id("save").text("Save").primary(true).on_click(
                    [=] { saved.set("Saved as " + name.get()); }),
                ui.label().id("saved").text(saved)})}));
}
```

**Python**

```python
from nativane import Align, Ui, Window


def appearance(ui: Ui) -> Window:
    name = ui.state("Default")
    saved = ui.state("Not saved yet")
    return (
        ui.window()
        .id("main")
        .title("Appearance")
        .child(
            ui.column()
            .padding(16)
            .gap(12)
            .align(Align.STRETCH)
            .child(ui.label().text("Name of the profile"))
            .child(
                ui.text_input()
                .id("name")
                .accessible_label("Name of the profile")
                .value(name)
                .on_change(name.set)
            )
            .child(ui.checkbox().id("compact").text("Compact lists"))
            .child(
                ui.row()
                .gap(8)
                .align(Align.CENTER)
                .child(
                    ui.button()
                    .id("save")
                    .text("Save")
                    .primary(True)
                    .on_click(lambda: saved.set(f"Saved as {name.get()}"))
                )
                .child(ui.label().id("saved").text(saved))
            )
        )
    )
```

**Go**

```go
func appearance(ui nativane.UI) nativane.Window {
	name := nativane.NewState(ui, "Default")
	saved := nativane.NewState(ui, "Not saved yet")
	return ui.Window().ID("main").Title("Appearance").Child(
		ui.Column().Padding(16).Gap(12).Align(nativane.AlignStretch).Children(
			ui.Label().Text("Name of the profile"),
			ui.TextInput().ID("name").AccessibleLabel("Name of the profile").
				BindValue(name).OnChange(name.Set),
			ui.Checkbox().ID("compact").Text("Compact lists"),
			ui.Row().Gap(8).Align(nativane.AlignCenter).Children(
				ui.Button().ID("save").Text("Save").Primary(true).OnClick(func() {
					saved.Set("Saved as " + name.Get())
				}),
				ui.Label().ID("saved").BindText(saved),
			),
		),
	)
}
```

**C#**

```csharp
internal static Window Appearance(Ui ui)
{
    var name = ui.State("Default");
    var saved = ui.State("Not saved yet");
    return ui.Window().Id("main").Title("Appearance").Child(
        ui.Column().Padding(16).Gap(12).Align(Align.Stretch).Children(
            ui.Label().Text("Name of the profile"),
            ui.TextInput().Id("name").AccessibleLabel("Name of the profile")
                .Value(name).OnChange(name.Set),
            ui.Checkbox().Id("compact").Text("Compact lists"),
            ui.Row().Gap(8).Align(Align.Center).Children(
                ui.Button().Id("save").Text("Save").Primary(true)
                    .OnClick(() => saved.Value = $"Saved as {name.Value}"),
                ui.Label().Id("saved").Text(saved))));
}
```

<!-- end code -->

## 2. Into a program of GTK4

Call `start` where an application of its own calls `run`: it builds the interface and returns, and the loop of your program runs it from then on. Then take the widget of the Window and put it where any widget goes.

<!-- code: embedded of crates/nativane/examples/embedded/program.rs bindings/cpp/examples/embedded/program_gtk.cpp bindings/python/examples/program_gtk.py bindings/go/examples/embedded/program_gtk.go bindings/csharp/examples/embedded/GtkProgram.cs -->

**Rust**

```rust
/// Adds the page that Nativane shows.
fn add_appearance(pages: &Stack) -> Result<Running, RunError> {
    App::new("dev.nativane.Embedded").start(|ui| {
        let page = appearance(ui);
        pages.add_titled(&page.widget(), Some("appearance"), "Appearance");
    })
}
```

**C++**

```cpp
/// Adds the page that Nativane shows.
nativane::running add_appearance(GtkStack* pages)
{
    return nativane::app("dev.nativane.Embedded").start([=](nativane::ui ui) {
        auto window = appearance(ui);
        gtk_stack_add_titled(pages, window.widget(), "appearance", "Appearance");
    });
}
```

**Python**

```python
def add_appearance(pages: Gtk.Stack) -> Running:
    """Adds the page that Nativane shows."""

    def build(ui: Ui) -> None:
        widget = gtk.widget(appearance(ui))
        pages.add_titled(widget, "appearance", "Appearance")

    return App("dev.nativane.Embedded").start(build)
```

**Go**

```go
// addAppearance adds the page that Nativane shows.
func addAppearance(pages *C.GtkStack) (*nativane.Running, error) {
	return nativane.NewApp("dev.nativane.Embedded").Start(func(ui nativane.UI) error {
		name, title := C.CString("appearance"), C.CString("Appearance")
		defer C.free(unsafe.Pointer(name))
		defer C.free(unsafe.Pointer(title))
		widget := (*C.GtkWidget)(gtk.Widget(appearance(ui)))
		C.gtk_stack_add_titled(pages, widget, name, title)
		return nil
	})
}
```

**C#**

```csharp
// Adds the page that Nativane shows.
private static Running AddAppearance(nint pages) =>
    new App("dev.nativane.Embedded").Start(ui =>
    {
        var widget = Page.Appearance(ui).Widget();
        _ = gtk_stack_add_titled(pages, widget, "appearance", "Appearance");
    });
```

<!-- end code -->

## 3. Into a program of Windows

The widget is an `HWND` for `SetParent`. Windows asks no window for its size, so the program gives it its place and asks Nativane what the content needs. The window around gets a `WM_NOTIFY` with the code `SIZE_CHANGED` when that changes. The program in C# is one of Windows Forms, where a control does this: [FormsPage.cs](../../bindings/csharp/examples/embedded/FormsPage.cs).

<!-- code: embedded-win32 of crates/nativane/examples/embedded/program_win32.rs bindings/cpp/examples/embedded/program_win32.cpp bindings/python/examples/program_win32.py bindings/go/examples/embedded/program_win32.go bindings/csharp/examples/embedded/FormsProgram.cs -->

**Rust**

```rust
/// Adds the page that Nativane shows.
fn add_appearance(window: HWND) -> std::result::Result<Running, RunError> {
    App::new("dev.nativane.Embedded").start(|ui| {
        let page = appearance(ui).widget();
        // SAFETY: takes handles.
        unsafe { wm::SetParent(page, Some(window)) }?;
        PARTS.set(Parts {
            appearance: page,
            ..PARTS.get()
        });
        Ok(())
    })
}

/// Gives the list its place, and the pages theirs: in `WM_SIZE`, and in a `WM_NOTIFY` with
/// `SIZE_CHANGED`, when the page needs another size than before.
fn arrange(window: HWND) {
    let Parts {
        list,
        general,
        appearance,
    } = PARTS.get();
    // SAFETY: takes handles, valid or not, and numbers. The rectangle is there for the call.
    unsafe {
        let mut area = Default::default();
        let _ = wm::GetClientRect(window, &mut area);
        let side = 160 * GetDpiForWindow(window) as i32 / 96;
        let _ = wm::MoveWindow(list, 0, 0, side, area.bottom, true);
        // What does not fit is cut off, so the page is never lower than it has to be.
        let width = area.right - side;
        let height = area.bottom.max(sizes(appearance, Some(width)).least.1);
        for page in [general, appearance] {
            let _ = wm::MoveWindow(page, side, 0, width, height, true);
        }
    }
}
```

**C++**

```cpp
/// Adds the page that Nativane shows.
nativane::running add_appearance(HWND window)
{
    return nativane::app("dev.nativane.Embedded").start([=](nativane::ui ui) {
        page = appearance(ui).widget();
        SetParent(page, window);
    });
}

/// Gives the list its place, and the pages theirs: in `WM_SIZE`, and in a `WM_NOTIFY` with
/// `NVA_WIN32_SIZE_CHANGED`, when the page needs another size than before.
void arrange(HWND window)
{
    RECT area{};
    GetClientRect(window, &area);
    const int side = 160 * static_cast<int>(GetDpiForWindow(window)) / 96;
    MoveWindow(list, 0, 0, side, area.bottom, TRUE);
    // What does not fit is cut off, so the page is never lower than it has to be.
    const int width = area.right - side;
    const int height =
        std::max<int>(area.bottom, nativane::win32::sizes(page, width).least_height);
    for (const HWND one : {general, page})
        MoveWindow(one, side, 0, width, height, TRUE);
}
```

**Python**

```python
def add_appearance(self) -> Running:
    """Adds the page that Nativane shows."""

    def build(ui: Ui) -> None:
        self.page = win32.widget(appearance(ui))
        SetParent(self.page, self.window)

    return App("dev.nativane.Embedded").start(build)

def arrange(self) -> None:
    """Gives the list its place, and the pages theirs: in ``WM_SIZE``, and in a
    ``WM_NOTIFY`` with ``win32.SIZE_CHANGED``, when the page needs another size than
    before."""
    area = wintypes.RECT()
    GetClientRect(self.window, ctypes.byref(area))
    side = 160 * GetDpiForWindow(self.window) // 96
    MoveWindow(self.list, 0, 0, side, area.bottom, True)
    # What does not fit is cut off, so the page is never lower than it has to be.
    width = area.right - side
    height = max(area.bottom, win32.sizes(self.page, width).least_height)
    for one in (self.general, self.page):
        MoveWindow(one, side, 0, width, height, True)
```

**Go**

```go
// addAppearance adds the page that Nativane shows.
func (p *preferences) addAppearance() (*nativane.Running, error) {
	return nativane.NewApp("dev.nativane.Embedded").Start(func(ui nativane.UI) error {
		p.page = win32.Widget(appearance(ui))
		setParent.Call(p.page, p.window)
		return nil
	})
}

// arrange gives the list its place, and the pages theirs: in WM_SIZE, and in a WM_NOTIFY
// with win32.SizeChanged, when the page needs another size than before.
func (p *preferences) arrange() {
	var area struct{ left, top, right, bottom int32 }
	getClientRect.Call(p.window, uintptr(unsafe.Pointer(&area)))
	dpi, _, _ := getDpiForWindow.Call(p.window)
	side := 160 * int32(dpi) / 96
	moveWindow.Call(p.list, 0, 0, uintptr(side), uintptr(area.bottom), 1)
	// What does not fit is cut off, so the page is never lower than it has to be.
	width := area.right - side
	height := max(area.bottom, int32(win32.SizesOf(p.page, int(width)).LeastHeight))
	for _, one := range []uintptr{p.general, p.page} {
		moveWindow.Call(one, uintptr(side), 0, uintptr(width), uintptr(height), 1)
	}
}
```

**C#**

```csharp
// The page that Nativane shows.
var appearance = new FormsPage(new Nativane.App("dev.nativane.Embedded"), Page.Appearance)
{
    Dock = DockStyle.Fill,
};
```

<!-- end code -->

Call `start` with the awareness of the scale that the window around was made with, or `SetParent` fails. For Tab to go into the page and out again, the loop of your program calls `IsDialogMessage` for the window around.

## 4. Into a program of macOS

The widget is an `NSView`, for constraints or a frame. In Go, `add_page` of the snippet is a function in Objective-C in the preamble of cgo, which [program_appkit.go](../../bindings/go/examples/embedded/program_appkit.go) shows.

<!-- code: embedded-appkit of crates/nativane/examples/embedded/program_appkit.rs bindings/cpp/examples/embedded/program_appkit.mm bindings/python/examples/program_appkit.py bindings/go/examples/embedded/program_appkit.go bindings/csharp/examples/embedded/AppKitProgram.cs -->

**Rust**

```rust
/// Adds the page that Nativane shows, to the right of the list.
fn add_appearance(
    content: &NSView,
    list: &NSView,
) -> Result<(Retained<NSView>, Running), RunError> {
    let mut page = None;
    let running = App::new("dev.nativane.Embedded").start(|ui| {
        // There is one on the main thread, and the start has checked that.
        if let Some(view) = appearance(ui).widget() {
            content.addSubview(&view);
            arrange(content, list, &view);
            page = Some(view);
        }
    })?;
    // The function above has run.
    let page = page.unwrap_or_else(|| content.into());
    Ok((page, running))
}

/// Gives a page the room beside the list. The window gets no smaller than the page needs.
fn arrange(content: &NSView, list: &NSView, page: &NSView) {
    page.setTranslatesAutoresizingMaskIntoConstraints(false);
    for side in [
        page.leadingAnchor()
            .constraintEqualToAnchor(&list.trailingAnchor()),
        page.trailingAnchor()
            .constraintEqualToAnchor(&content.trailingAnchor()),
        page.topAnchor()
            .constraintEqualToAnchor(&content.topAnchor()),
        page.bottomAnchor()
            .constraintEqualToAnchor(&content.bottomAnchor()),
    ] {
        side.setActive(true);
    }
}
```

**C++**

```objc++
/// Adds the page that Nativane shows, to the right of the list.
nativane::running add_appearance(NSView* content, NSView* list)
{
    return nativane::app("dev.nativane.Embedded").start([=](nativane::ui ui) {
        NSView* const view = appearance(ui).widget();
        [content addSubview:view];
        arrange(content, list, view);
    });
}
```

**Python**

```python
def add_appearance(content: Any, side: Any, pages: list[Any]) -> Running:
    """Adds the page that Nativane shows, to the right of the list."""

    def build(ui: Ui) -> None:
        view = appkit.widget(appearance(ui))
        content.addSubview_(view)
        arrange(content, side, view)
        pages.append(view)

    return App("dev.nativane.Embedded").start(build)
```

**Go**

```go
// addAppearance adds the page that Nativane shows, to the right of the list.
func addAppearance() (*nativane.Running, error) {
	return nativane.NewApp("dev.nativane.Embedded").Start(func(ui nativane.UI) error {
		C.add_page(appkit.Widget(appearance(ui)))
		return nil
	})
}
```

**C#**

```csharp
// Adds the page that Nativane shows, to the right of the list.
private static void AddAppearance(nint content) =>
    Running = new App("dev.nativane.Embedded").Start(ui =>
    {
        Pages[1] = Page.Appearance(ui).Widget();
        Place(content, Pages[1]);
    });

private static void Place(nint content, nint page)
{
    Send(page, "setFrame:", new Rectangle(Side, 0, 560 - Side, 320));
    // It gets wider and higher with the window, and AppKit makes that no smaller than the page
    // needs.
    _ = Send(page, "setAutoresizingMask:", 2 | 16);
    _ = Send(content, "addSubview:", page);
}
```

<!-- end code -->

In a browser none of this is needed: an application there is always a part of a page.

## 5. The size

Your program decides the size. The widget asks for the least and the natural size of its content, as a control does, and asks again when the content changes. `width` and `height` of the Window replace the natural size. In less than the least size the content is cut off at the edge of the widget.

With Auto Layout on macOS the page is as high as its width needs, and the window gets no smaller than the page needs. With frames the program asks `intrinsicContentSize`.

## 6. Look, focus and keys

The page has the background and the fonts of its place, and follows light and dark there. Tab goes from your window into the page and out again. Dialogs and Messages of the page open over your window. Context menus work.

What does not go:

- **Enter** does in the page what it does in a Window of Nativane: it presses the primary Button. It never presses the default button of your window.
- **Menus** of the embedded Window are not shown and their shortcuts do nothing: the menu bar belongs to your program.
- **Dialogs** block the whole window around, not only the page. On macOS a Dialog waits while another sheet of the window is there. With GTK4, of two pages in one window with a Dialog each, the user can operate only the Dialog that came last.
- **Closing** the page is up to your program: nobody asks an embedded Window to close, and `resize` and `close` of `nativane` are refused for it.

## 7. The end

The page and your window end together: when the window around is destroyed and nobody holds the widget any more, the Window closes, with `on_closed`. A program that ends its loop itself calls `quit` on what `start` has returned, before that. Details differ:

- **Rust:** the page stays while your program keeps a reference to the widget.
- **C++:** the end of the `nativane::running` that `start` returns ends the page, so keep it as long as the page is to be there, or call `detach`.
- **Python:** a variable that still holds the widget, or a window that it is in, keeps the page open.
- **Go:** nothing ends the page when the `Running` is forgotten; `defer running.Quit()` where the program ends its loop itself. Call `Start` on the thread of the loop.
- **C#:** nothing ends the page when the `Running` is forgotten. In WPF, call `Dispose` of the `HwndHost` in `Closed` of the window. After the end, what follows an `await` in a handler runs on a thread of the pool, unless the program has a `SynchronizationContext`, as Windows Forms and WPF have.

## What an agent sees

The page is inspected and operated like any application of Nativane, with `NATIVANE_INSPECT=1`: [Check an application](check.md). The rest of your window is not in the tree.

The reference of each language says more about `start`: [Rust](../../skills/nativane/reference/rust.md#in-an-application-that-you-have), [C++](../../skills/nativane/reference/cpp.md#in-an-application-that-you-have), [Python](../../skills/nativane/reference/python.md#in-an-application-that-you-have), [Go](../../skills/nativane/reference/go.md#in-an-application-that-you-have), [C#](../../skills/nativane/reference/csharp.md#in-an-application-that-you-have).
