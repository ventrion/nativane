# The controls of the fourth milestone

Accepted by the owner on 2026-12-28, with the recommendation to each of the five questions. It is a plan, not a contract: each slice moves its part into [architecture.md](../architecture.md) and `spec/nativane.toml`. Terms are those of [CONTEXT.md](../../CONTEXT.md).

## In short

**What you get.** The controls for ordinary applications: a settings window, a form with pages, a file list with 100,000 rows, a dialog, a menu. Everything is written as today, with one method for each property and event, in Rust, C++, Python and Go.

**The three decisions that matter most:**

1. **A Table shows texts with the platform's own table; a List shows rows built of nodes.** Both make only the rows that are in view. A Table has selection, keyboard and column headers from the platform. A List can hold buttons and check boxes in its rows, which the table of Windows cannot.
2. **Rows and choices are named by a text, never by a position.** A Select has the value `"A4"`, a Table the keys of the selected records. So the selection stays right when something is sorted, added or removed.
3. **A question to the user is a node with handlers.** `ui.message()...on_confirm(delete).open(window)` returns at once, and the handler runs when the user has answered. It is the same in all four languages, and an agent can answer it.

**Questions to the owner,** all decided as recommended:

1. **Table and List, or only one of them?** I recommend both. With a Table alone, two tickets fall away, but no row can have a button. With a List alone, about three tickets fall away, but no platform's own table is used anywhere: selection, keyboard and headers would be ours to draw.
2. **Menus on GNOME:** a menu bar in the window, as in GIMP, or a ≡ button in the title bar, as the GNOME guidelines want it? I recommend the bar now, because it works in every Linux desktop and shows what the application describes. The button costs one more ticket, and can come later without a change of any application.
3. **The web without menus and file dialogs?** I recommend yes. A browser never tells a path, and keeps shortcuts such as Ctrl+N for itself. Everything else in this proposal works on the web. Menus drawn by us would be one more ticket; files need another API, with contents instead of paths.
4. **Notifications after packaging?** I recommend to put them off. All three systems want an installed application. Without packaging, each developer would have to register theirs by hand, and on macOS a program without a bundle crashes.
5. **A switch on Windows:** the controls that we use there have none. I recommend that we draw it like the one in the Windows settings. Besides the check box in dark mode, it would be the only control of Windows that we draw. The alternative costs nothing: Windows shows a check box, which is native but not what the other platforms show.

**How much:** 25 tickets in 22 slices (section 11). After the first three slices, a settings window can be shown on all platforms; 100,000 rows on Linux need only one more after that.

## What all groups share

**New types of values.** Each works in the spec, the C ABI and the four bindings like those there are.

| Type | For | Rust, C++, Python, Go |
|---|---|---|
| `strings` | options, keys, file endings | `["A4", "Letter"]`, `{"A4", "Letter"}`, `["A4", "Letter"]`, `"A4", "Letter"` |
| `bytes` | the file for an Image | `&[u8]`, `std::span<const std::byte>`, `bytes`, `[]byte` |
| `shortcut` | a MenuItem | a text such as `"Ctrl+S"`, which the core checks |

**`value` is a text in one kind and a number in another.** The spec defines a property once, with one type, and `value` is a string. I propose that a property may have a name of its own in the spec and be spelled `value` in the API: `name = "number", spelled = "value"`. The alternative is another word for a Slider, such as `position`. It saves a few lines in the generators, and everybody would have to learn it.

**An event may have a payload without a property.** Today an event carries the new value of a property. The answer of a file dialog is no property, so the spec gets `payload = "strings"` for an event.

**What the application sets, stays.** If a value does not fit, such as an option that is gone, the control shows nothing selected and the property keeps its value. No `change` is sent, as only the user causes one. When the option comes back, it is selected again.

## 1. Simple controls

```rust
ui.column().gap(12).align(Align::Stretch)
    .child(ui.image().data(include_bytes!("logo.png")).width(64))
    .child(ui.toggle().text("Dark mode").checked(is_dark).on_change(move |on| is_dark.set(on)))
    .child(ui.slider().accessible_label("Volume").step(5)
        .value(volume).on_change(move |value| volume.set(value)))
    .child(ui.separator())
    .child(ui.progress_bar().accessible_label("Upload").value(percent))
    .child(ui.text_area().accessible_label("Notes").grow(1)
        .value(notes).on_change(move |text| notes.set(text)))
```

```cpp
ui.column().gap(12).align(nativane::align::stretch)
    .child(ui.image().data(logo).width(64))
    .child(ui.toggle().text("Dark mode").checked(is_dark)
               .on_change([=](bool on) { is_dark.set(on); }))
    .child(ui.slider().accessible_label("Volume").step(5)
               .value(volume).on_change([=](double value) { volume.set(value); }))
    .child(ui.separator())
    .child(ui.progress_bar().accessible_label("Upload").value(percent))
    .child(ui.text_area().accessible_label("Notes").grow(1)
               .value(notes).on_change([=](const std::string& text) { notes.set(text); }));
```

```python
(
    ui.column().gap(12).align(Align.STRETCH)
    .child(ui.image().data(Path("logo.png").read_bytes()).width(64))
    .child(ui.toggle().text("Dark mode").checked(is_dark).on_change(is_dark.set))
    .child(ui.slider().accessible_label("Volume").step(5).value(volume).on_change(volume.set))
    .child(ui.separator())
    .child(ui.progress_bar().accessible_label("Upload").value(percent))
    .child(ui.text_area().accessible_label("Notes").grow(1).value(notes).on_change(notes.set))
)
```

```go
ui.Column().Gap(12).Align(nativane.AlignStretch).Children(
	ui.Image().Data(logo).Width(64),
	ui.Toggle().Text("Dark mode").BindChecked(isDark).OnChange(isDark.Set),
	ui.Slider().AccessibleLabel("Volume").Step(5).BindValue(volume).OnChange(volume.Set),
	ui.Separator(),
	ui.ProgressBar().AccessibleLabel("Upload").BindValue(percent),
	ui.TextArea().AccessibleLabel("Notes").Grow(1).BindValue(notes).OnChange(notes.Set),
)
```

All have the groups `common`, `control` and `item`, and no children.

| Kind | Properties (default) | Events | Focus |
|---|---|---|---|
| Toggle | `text` (""), `checked` (false) | `change(checked)` | yes |
| Slider | `value`: number (0), `minimum` (0), `maximum` (100), `step` (1, min 0) | `change(value)` | yes |
| ProgressBar | `value`: number (0), `maximum` (100), `indeterminate`: bool (false) | | no |
| Separator | | | no |
| TextArea | `value`: string (""), `wrap` (true) | `change(value)` | yes |
| Image | `data`: bytes (none), `fit`: ImageFit (contain; cover, fill) | | no |

| Kind | GTK4 | Win32 | AppKit | Web |
|---|---|---|---|---|
| Toggle | `GtkSwitch`, `GtkLabel` | `BUTTON` as a check box, drawn by us | [`NSSwitch`](https://developer.apple.com/documentation/appkit/nsswitch), label | `<input type="checkbox" role="switch">` with CSS |
| Slider | `GtkScale` | [trackbar](https://learn.microsoft.com/en-us/windows/win32/controls/tbm-setrange) | `NSSlider` | `<input type="range">` |
| ProgressBar | `GtkProgressBar` | progress bar | `NSProgressIndicator` | `<progress>` |
| Separator | `GtkSeparator` | `STATIC`, drawn by us: etched, and a dim line where dark | `NSBox` | an element with `role="separator"` |
| TextArea | `GtkTextView` in a `GtkScrolledWindow` | `EDIT`, `ES_MULTILINE` | `NSTextView` in an `NSScrollView` | `<textarea>` |
| Image | drawn by us, decoded by `GdkTexture` | drawn by us, decoded by WIC | drawn by us, decoded by Image I/O | `<img>` |

**Toggle**

- **The name is Toggle, not Switch.** `switch` is a keyword in C++, and in C# and JavaScript, which come later. The spec refuses such a kind today.
- **It has a `text`.** The text is at the left, the switch at the right end of the frame, as settings look everywhere. In a frame that is too narrow, the text is cut off before the switch, on GTK with an ellipsis, which is how it shortens a label. `GtkSwitch` and `NSSwitch` have no text, so the backend puts a label next to them. Without this, every setting would be a Row, a Label and a Toggle with the same text again as its `accessible_label`.
- **Windows:** the [list of its controls](https://learn.microsoft.com/en-us/windows/win32/controls/individual-control-info) has no switch (question 5). Drawing goes the way of the Checkbox in dark mode, which we draw already, but in every look. Keyboard and screen reader see a check box.
- **macOS:** `NSSwitch` leaves the space bar alone, unlike a check box, so the backend handles it.

**Slider**

- **Keys:** an arrow is one step, Page Up and Page Down a tenth of the range, Home and End the limits, as [WAI-ARIA](https://www.w3.org/WAI/ARIA/apg/patterns/slider/) says. The backend sees to it where the control does otherwise.
- **`step` 0** means no steps; an arrow then moves by a hundredth. The control of Windows knows only whole numbers, so the backend counts steps there if the range is a whole number of them, at most 2^20, and 10,000 positions otherwise, also without steps.
- **The limits can always be reached:** `maximum` is allowed also where it is no whole number of steps from `minimum`. The rules are in section 2 of the architecture document.
- **`minimum`, not `min`:** `windows.h` defines `min` as a macro, and `slider.min(0)` would not compile in C++.
- **A value outside the limits** is no error, because `minimum` and `maximum` are set one after the other. The control shows the nearest one that is allowed.
- **`change` comes for each move** while the user drags. There is no event for the end of it. A vertical slider is left out.
- **The wheel** scrolls the view around a Slider and never moves it, which `GtkScale` and the trackbar would do. That holds for every control, see section 2 of the architecture document.
- **Windows:** the trackbar has whole positions, so the backend answers UI Automation itself, with the number, the limits and the steps. In dark mode and in a contrast theme it draws the channel, and the thumb where that is dim, as the switch of a Toggle has them; Windows asks for each part.

**ProgressBar**

- **From 0 to `maximum`, 100 by default.** With 0 to 1, as in GTK, each program divides, and dividing by zero is an invalid number. `maximum(total).value(done)` needs no division.
- **Unknown progress** is `indeterminate(true)`. GTK moves its bar only when [told to](https://docs.gtk.org/gtk4/method.ProgressBar.pulse.html), so the backend has a timer while the bar is shown.

**Separator:** a line across its container, so vertical in a Row and horizontal elsewhere. `align_self` `auto` means `stretch` here, or the line would have no length. It has no property for its direction. In a frame that is thicker than the line, the line is in the middle. In a Menu, it separates items.

**TextArea**

- **Line breaks:** `value` has `\n` alone. The core turns CR LF and CR into it; Windows gets its CR LF from the backend. The rule that `value` is one line (section 3, rule 3) becomes one of the TextInput only.
- **Size:** four lines high and as wide as a TextInput. It does not grow with its content but scrolls by itself. So it is usually given `grow` or a `height`.
- **Tab leaves the field.** `GtkTextView` would [insert a tab](https://docs.gtk.org/gtk4/property.TextView.accepts-tab.html), and so would `NSTextView`. A form must be usable with the keyboard, and all platforms should do the same.
- **No `placeholder`:** GTK and AppKit offer none for this control, and Windows [says no](https://learn.microsoft.com/en-us/windows/win32/controls/em-setcuebanner). The kind does not have the property, instead of ignoring it.
- **Every edit sends the whole text.** That is right for notes and too slow for a file of many megabytes. A code editor goes into a NativeHost.
- **Each key costs the whole text once more,** as measured with [scripts/measure/text.rs](../../scripts/measure/text.rs) (`scripts/measure/run.sh text` and `text-web`) on an Ampere Neoverse-N1, in Rust, with a state that takes over each `change` and a Label that follows it. The median of 15 keys in the middle of the text, with GTK4 the work of the processor until nothing is left to do, in headless Chromium the time until the page is laid out again:

  | In the text | GTK4 | a plain `GtkTextView` | Chromium | a plain `<textarea>` |
  |---|---|---|---|---|
  | 1,000 lines, 60 KB | 8 ms | 1 ms | 2 ms | 1 ms |
  | 100 KB | 3 ms | 1 ms | 3 ms | 1 ms |
  | 1 MB | 5 ms | 1 ms | 34 ms | 25 ms |
  | 5 MB | 17 ms | 1 ms | 173 ms | 137 ms |

  The 1,000 lines were the first to be measured, right after the start. So a key is felt from about 1 MB on in a browser, most of which is the browser's own, and from about 5 MB with GTK4. The other languages copy the text once more.

  On Windows, on a runner of GitHub and so not to be compared with these, it takes 1.6 ms with 60 KB, 2.5 ms with 100 KB, 7.6 ms with 1 MB and 33 ms with 5 MB, until the turn is over (`times_of_a_text` in `crates/nativane-win32/tests/win32/text_area.rs`). About two thirds of that with 1 MB or more pass while the control takes the key and the backend reads the text.
  On macOS, on a MacBook Pro with an M2 and not to be compared with these either, it takes 17 ms with 60 KB, 34 ms with 1 MB and 65 ms with 2 MB, in a build without optimization and with the time until the window is drawn (`NATIVANE_MEASURE=1`, `times_of_a_text` in `crates/nativane-appkit/tests/appkit/text_area.rs`). Another text of the application that has nothing in common with the one before takes 0.8 s with 1 MB, as AppKit lays out all of it so that it stays where it was scrolled to.
- **Undo ends at a value of the application,** as in a TextInput.
- **Disabled,** a browser and macOS still let the wheel scroll it, GTK4 and Windows do not.
- **Rule 5 holds** for caret and input methods, and the scroll position stays too. This is most of the work: for the TextInput and the Checkbox of Windows together, it took about 2,500 lines with tests.

**Image**

- **The application gives the bytes of a file, PNG or JPEG.** A path or an address was the alternative. Then the toolkit would read files or load from the network, report failures and do it differently in a browser. `include_bytes!`, `//go:embed` and `read_bytes()` are as short.
- **The platform decodes.** All four know both formats ([GTK](https://docs.gtk.org/gdk4/ctor.Texture.new_from_bytes.html), [Windows](https://learn.microsoft.com/en-us/windows/win32/wic/native-wic-codecs), [macOS](https://developer.apple.com/documentation/appkit/nsimage)). A decoder in the core would make each program larger. More formats may work somewhere, but are not promised. SVG is not among them: the list of Windows does not have it.
- **Size:** one pixel of the file is one logical pixel. With a `width`, the height follows from the proportions. With only a `height`, the width stays as it is, because the layout knows no width that depends on the height (section 6).
- **Sharp at scale 2:** give a file with twice the pixels and the `width` that it shall have. No second file and no name with `@2x` is needed.
- **The core reads the size from the header,** so it is there before a browser has decoded anything, and is the same everywhere ([ADR 0030](../adr/0030-pictures-from-files.md)). The limits, what is decoded on another thread and what Images share are in section 2 of the architecture document.
- **Bytes that cannot be decoded** show nothing, and the inspection reports the new issue `broken_image`. The call itself cannot fail, as a browser decodes later.

## 2. Choices

```rust
ui.select().accessible_label("Paper").options(["A4", "Letter"])
    .value(paper).on_change(move |name| paper.set(name));
ui.radio_group().accessible_label("Sides").options(["One", "Both"])
    .value(sides).on_change(move |name| sides.set(name));
```

```cpp
ui.select().accessible_label("Paper").options({"A4", "Letter"})
    .value(paper).on_change([=](const std::string& name) { paper.set(name); });
ui.radio_group().accessible_label("Sides").options({"One", "Both"})
    .value(sides).on_change([=](const std::string& name) { sides.set(name); });
```

```python
ui.select().accessible_label("Paper").options(["A4", "Letter"]).value(paper).on_change(paper.set)
ui.radio_group().accessible_label("Sides").options(["One", "Both"]).value(sides).on_change(sides.set)
```

```go
ui.Select().AccessibleLabel("Paper").Options("A4", "Letter").BindValue(paper).OnChange(paper.Set)
ui.RadioGroup().AccessibleLabel("Sides").Options("One", "Both").BindValue(sides).OnChange(sides.Set)
```

| Kind | Properties (default) | Events | Focus |
|---|---|---|---|
| Select | `options`: strings (none), `value`: string ("") | `change(value)` | yes |
| RadioGroup | the same | `change(value)` | yes |

| Kind | GTK4 | Win32 | AppKit | Web |
|---|---|---|---|---|
| Select | `GtkDropDown` | `COMBOBOX`, `CBS_DROPDOWNLIST` | `NSPopUpButton` | `<select>` |
| RadioGroup | `GtkCheckButton`s in a group | `BUTTON`, `BS_RADIOBUTTON` | `NSButton`, radio | `<input type="radio">` in a `role="radiogroup"` |

**The value is the text of the option.** The alternatives:

| | For | Against |
|---|---|---|
| text | the same as a TextInput; an agent reads and sets `Letter`; options can move | two options cannot have the same text; a translated program maps text to meaning itself, and sets the value anew when the language changes |
| index | works with an array of values | another meaning as soon as an option is added in front; nothing for "none"; an agent sees `1` |
| key and text | right in every case | each option is written twice; it can follow as optional `keys`, as a Tab has a `key` |

- Two equal options, or an empty one, are an error of `options`. `""` means that nothing is chosen.
- If the options change, the value stays. If none has it, the control is empty.
- An option is one line, like `value`: the core removes line breaks, and then looks for equal and empty ones.
- `change` comes when the user has chosen, not for each option that the arrow keys pass while the list is open. On the web the browser decides what is a choice, and Chromium on Linux and Windows takes the option passed last also when the list is left without one. The wheel changes nothing ([ADR 0020](../adr/0020-lists-of-texts.md)).

**Options are data, not child nodes.** `.child(ui.option().text("A4"))` for each would be longer, and a list from a signal would need a loop that adds and destroys nodes. What is lost is a control between two options, such as a field after "Other". A form then puts the field below the group.

**RadioGroup** places its options below each other, with the distance of the platform. Tab goes to the chosen one, and the arrow keys choose. A Select is as wide as its longest option.

## 3. Containers

```rust
ui.tabs().grow(1)
    .child(ui.tab().text("Account").child(ui.scroll_view().child(
        ui.grid().columns(2).gap(8).padding(16)
            .child(ui.label().text("Name"))
            .child(ui.text_input().accessible_label("Name").grow(1))
            .child(ui.label().text("City"))
            .child(ui.text_input().accessible_label("City").grow(1))
            .child(ui.checkbox().text("Send me news").column_span(2)),
    )))
    .child(ui.tab().text("Advanced").child(advanced));
```

```cpp
ui.tabs().grow(1)
    .child(ui.tab().text("Account").child(ui.scroll_view().child(
        ui.grid().columns(2).gap(8).padding(16)
            .child(ui.label().text("Name"))
            .child(ui.text_input().accessible_label("Name").grow(1))
            .child(ui.label().text("City"))
            .child(ui.text_input().accessible_label("City").grow(1))
            .child(ui.checkbox().text("Send me news").column_span(2)))))
    .child(ui.tab().text("Advanced").child(advanced));
```

```python
form = (
    ui.grid().columns(2).gap(8).padding(16)
    .child(ui.label().text("Name"))
    .child(ui.text_input().accessible_label("Name").grow(1))
    .child(ui.label().text("City"))
    .child(ui.text_input().accessible_label("City").grow(1))
    .child(ui.checkbox().text("Send me news").column_span(2))
)
(
    ui.tabs().grow(1)
    .child(ui.tab().text("Account").child(ui.scroll_view().child(form)))
    .child(ui.tab().text("Advanced").child(advanced))
)
```

```go
form := ui.Grid().Columns(2).Gap(8).Padding(16).Children(
	ui.Label().Text("Name"), ui.TextInput().AccessibleLabel("Name").Grow(1),
	ui.Label().Text("City"), ui.TextInput().AccessibleLabel("City").Grow(1),
	ui.Checkbox().Text("Send me news").ColumnSpan(2),
)
ui.Tabs().Grow(1).Children(
	ui.Tab().Text("Account").Child(ui.ScrollView().Child(form)),
	ui.Tab().Text("Advanced").Child(advanced),
)
```

| Kind | Children | Properties (default) | Events | Focus |
|---|---|---|---|---|
| ScrollView | one | `axis`: ScrollAxis (vertical; horizontal) | | no |
| Tabs | Tab only | `value`: string ("") | `change(value)` | yes |
| Tab | one | `text` (""), `key`: string (""), `enabled`; no `item` | | no |
| Grid | any | `columns`: number (1, min 1), `gap`, `padding`, `align` | | no |

`column_span` (1, min 1) becomes a property of the group `item`, like `grow`. It counts only in a Grid.

| Kind | GTK4 | Win32 | AppKit | Web |
|---|---|---|---|---|
| ScrollView | `GtkScrolledWindow` | a window of ours with the scroll bars of Windows | `NSScrollView` | `overflow: auto` |
| Tabs | `GtkNotebook` | tab control | `NSSegmentedControl` over an `NSTabView` without tabs, as its own tabs cannot be cut off or scrolled | ours, with `role="tablist"` |
| Grid | layout only | layout only | layout only | `display: grid` |

### ScrollView

**Layout.** Across the scrolling axis, the child fills the view, like the child of a Window. Along it, the child has its natural size, but at least that of the view, so that `grow` inside works.

- In CSS this is `overflow: auto` with `flex: 1 0 auto` on the child. Taffy knows a container that scrolls, too.
- **What is around it gives way too:** every node with a vertical ScrollView in it has the smallest height 0 where none is set. CSS alone does not do that, and a list in a Column in a Column would make both as high as all of it. This was found when the slice was built ([ADR 0019](../adr/0019-containers-that-scroll.md)).
- The smallest size along the axis is 0, [as in CSS](https://www.w3.org/TR/css-flexbox-1/#min-size-auto). So a ScrollView shrinks where a Column would push the window larger. Without a `height` or `grow` it is as high as its content.
- **One that fills its container** along its axis, with `grow` or `stretch`, is not measured by its content: its natural size there is 100 pixels, which the container shares out or stretches. Otherwise a long list would take the room of what is next to it. This was found later; section 5 of the architecture document has the rules.
- **The room of the scroll bar** is always kept free where bars take room, as on Windows. Otherwise the bar changes the width, the width changes the height, and the height decides whether there is a bar. In CSS this is [`scrollbar-gutter: stable`](https://developer.mozilla.org/en-US/docs/Web/CSS/scrollbar-gutter), and for a horizontal bar, which that does not cover, `overflow-x: scroll`. Bars that lie over the content, as mostly on macOS and GTK, take none.
- The core asks the backend for this room with a new method, `insets(node)`: what a control keeps for itself at each edge. Tabs need the same for their row of tabs.

**Both axes at once** are left out. A large Image would want it, a form never. It can be added as a value of the enum.

**Position.** The application neither reads nor sets it, but every node of the group `item` gets a method: `node.scroll_into_view()`. It works at the end of the turn, like `focus`. It covers what programs do: show the field with the mistake, or the last line of a log. In each ScrollView the last call counts, and `focus` comes first. The position as a property was the alternative. It would cause a turn for each step of the wheel, and what the application sets would fight with what the user does.

**Focus.** Tab into something out of view scrolls it into view. The web and [GTK](https://docs.gtk.org/gtk4/property.Viewport.scroll-to-focus.html) do this by themselves; the backends do it on Windows and macOS.

**A NativeHost inside** moves with the content and is cut off at the edge. The wheel over it goes to its widget first. A browser view keeps it, so the user scrolls the view only beside it.

**Win32 and AppKit** keep all controls side by side in the window (ADRs 0017 and 0018). Those in a ScrollView become children of its window or view, because that cuts them off. This is the largest change to the two backends:

- A node that moves into or out of a ScrollView would lose the focus, and the backend has to give it back.
- Windows places nothing beyond 32,768 pixels. So the backend puts what is far away just outside the view, where Tab still finds it.
- GTK gives no control more than 8,192 pixels. In a ScrollView, Column, Row and Label have an exception, up to 16 million pixels and for a Label 1 million.

**Inspection.** `frame` of a node inside is relative to its parent and does not change by scrolling. `window_frame` is where the node really is, so it may lie outside the window. `visible` stays `true`. A node that is wholly out of view has the new member `out_of_view: true`. Actions scroll there first, as a user would. `overflow` is not reported along the axis.

### Tabs

- **`value` names the page shown:** the `key` of a Tab, or its `text` if it has none. A key is needed only where the text changes, as in "Inbox (3)". With `value` empty or without a match, the first page is shown. Most programs never touch `value`.
- **The row of tabs:** by nature the Tabs are at least as wide as all tabs. Where they are narrower, the platform decides what the user sees of them: it scrolls them, or on macOS shortens their texts and then shifts the row.
- **Pages keep their nodes** and their state while another is shown. Nodes on a hidden page count as not shown: no frame, no issues, no actions.
- **The size** is that of the largest page, so the window does not jump. For that, hidden pages are laid out too, at the width of the one that is shown. This is an exception to section 5 of the architecture document, by which nothing invisible is measured. In CSS all pages lie in the one cell of a grid, the hidden ones with [`visibility: hidden`](https://developer.mozilla.org/en-US/docs/Web/CSS/visibility): that keeps the room, but takes no focus and is not read aloud. A page with `display: none` would have no size.
- **The core finds the page** and sends the backend its node, not `value` ([ADR 0029](../adr/0029-hidden-pages-of-tabs-are-laid-out.md)). Of two Tabs with one name only the first can be shown. A Table or List asks for records only once its page is shown.
- **Not included:** tabs with a button to close them, and tabs that the user can move.

### Grid

- **Children fill the cells row by row.** A cell is not addressed by number, so a new field moves the rest by itself. An invisible child takes no cell.
- **A column is as wide as its widest child. A column that has a child with `grow` takes the rest of the width instead.** Several of them share the rest by their largest `grow`, whatever is in them: 1 and 1 are two equal halves. So a form needs no description of columns: the labels say nothing, the fields `grow(1)`. The alternative, a list such as `auto 1fr 100px`, would be a small language of its own, which you do not want, or one more type of value.
- **In CSS** a column is `auto` or [`fr`](https://drafts.csswg.org/css-grid-2/#fr-unit), with `justify-content` and `align-content: start`. The core finds the cell of each child and the track of each column, and gives both to Taffy or to the browser. Only the ratio of the factors counts: the core divides them by the smallest, as with a sum below 1 the engines differ.

| | |
|---|---|
| natural width | an `auto` column has that of its widest child; `fr` columns with the same `grow` are all as wide as the widest of them |
| too little room | the `fr` columns give way first, down to their `min-content` width, then the others, where a Label wraps; after that the Grid sticks out, like a Row |
| a child in its cell | with `grow` it fills the width, any other has its natural width, at the start; `width` and the limits apply, `shrink` has no effect |
| height | a row is as high as its highest child and neither grows nor shrinks, so a Grid does not get lower than its content (`grid-auto-rows: max-content`; with `auto` rows, whether Chromium shrinks them depends on details that Taffy does not have); `align` or the child's `align_self` places a child in it. There are at most 10,000 rows |
| a child that spans | its cell has the width of its columns and the gaps between them. It makes no column wider, and with `grow` it fills the cell, but no column takes the rest for it. If it does not fit into the row, it begins the next one; more than `columns` counts as all |

- **Why a child that spans widens nothing:** the engines do not agree on which column then gets how much. I compared Taffy 0.17 with Chromium and Firefox on 3,000 random grids: with ordinary cells over several columns, 2 to 4 % differed, and with this rule none. In CSS and Taffy, every child lies in a box for its cell, in which it is as in a Column; that of a child that spans has `width: 0; min-width: 100%`. What is wider than the form, such as a row of buttons, goes into a Column with the Grid.
- Cells over several rows are left out.

## 4. Many rows

What a program writes for "show these 100,000 files, tell me what is selected, one has changed, sort by a column":

```rust
let files = ui.records(read_folder(), |file: &File| file.path.clone());
let chosen = ui.state(Vec::new());

ui.table().grow(1)
    .child(ui.table_column().text("Name").grow(1)
        .on_click(move || files.sort_by(|a, b| a.name.cmp(&b.name))))
    .child(ui.table_column().text("Size").width(90).text_align(TextAlign::End)
        .on_click(move || files.sort_by(|a, b| a.size.cmp(&b.size))))
    .records(files, |file| [file.name.clone(), format!("{} kB", file.size)])
    .on_change(move |keys| chosen.set(keys))
    .on_submit(move || open(chosen.get()));

files.update("src/main.rs", |file| file.size = 12);
```

```cpp
auto files = ui.records(read_folder(), [](const file& f) { return f.path; });
auto chosen = ui.state(std::vector<std::string>{});

ui.table().grow(1)
    .child(ui.table_column().text("Name").grow(1)
               .on_click([=] { files.sort_by(&file::name); }))
    .child(ui.table_column().text("Size").width(90).text_align(nativane::text_align::end)
               .on_click([=] { files.sort_by(&file::size); }))
    .records(files, [](const file& f) {
        return std::vector{f.name, std::to_string(f.size) + " kB"};
    })
    .on_change([=](const std::vector<std::string>& keys) { chosen.set(keys); })
    .on_submit([=] { open(chosen.get()); });

files.update("src/main.rs", [](file& f) { f.size = 12; });
```

```python
files = ui.records(read_folder(), key=lambda file: file.path)
chosen = ui.state([])

(
    ui.table().grow(1)
    .child(ui.table_column().text("Name").grow(1)
           .on_click(lambda: files.sort(key=lambda file: file.name)))
    .child(ui.table_column().text("Size").width(90).text_align(TextAlign.END)
           .on_click(lambda: files.sort(key=lambda file: file.size)))
    .records(files, lambda file: [file.name, f"{file.size} kB"])
    .on_change(chosen.set)
    .on_submit(lambda: open_all(chosen.get()))
)

files.put(replace(files.get("src/main.rs"), size=12))
```

```go
files := nativane.NewRecords(ui, readFolder(), func(f File) string { return f.Path })
chosen := nativane.NewState(ui, []string{})

table := ui.Table().Grow(1).Children(
	ui.TableColumn().Text("Name").Grow(1).OnClick(func() {
		files.SortFunc(func(a, b File) int { return cmp.Compare(a.Name, b.Name) })
	}),
	ui.TableColumn().Text("Size").Width(90).TextAlign(nativane.TextAlignEnd).OnClick(func() {
		files.SortFunc(func(a, b File) int { return cmp.Compare(a.Size, b.Size) })
	}),
).OnChange(chosen.Set).OnSubmit(func() { open(chosen.Get()) })
nativane.TableRecords(table, files, func(f File) []string {
	return []string{f.Name, fmt.Sprint(f.Size, " kB")}
})

files.Update("src/main.rs", func(f *File) { f.Size = 12 })
```

A List takes the same records, and a function that builds one row. The row gets a signal, so it follows its record:

```rust
ui.list().grow(1).records(tasks, move |task| {
    ui.checkbox()
        .text(task.map(|task| task.title.clone()))
        .checked(task.map(|task| task.is_done))
        .on_change(move |on| {
            tasks.update(&task.get().key, |task| task.is_done = on);
        })
});
```

```cpp
ui.list().grow(1).records(tasks, [=](nativane::signal<task> item) {
    return ui.checkbox()
        .text(item.map([](const task& t) { return t.title; }))
        .checked(item.map([](const task& t) { return t.is_done; }))
        .on_change([=](bool on) {
            tasks.update(item.get().key, [=](task& t) { t.is_done = on; });
        });
});
```

```python
def row(task: Signal[Task]) -> Checkbox:
    return (
        ui.checkbox()
        .text(task.map(lambda task: task.title))
        .checked(task.map(lambda task: task.is_done))
        .on_change(lambda on: tasks.put(replace(task.get(), is_done=on)))
    )

ui.list().grow(1).records(tasks, row)
```

```go
nativane.ListRecords(ui.List().Grow(1), tasks, func(task nativane.Signal[Task]) nativane.Child {
	return ui.Checkbox().
		BindText(nativane.Map(task, func(t Task) string { return t.Title })).
		BindChecked(nativane.Map(task, func(t Task) bool { return t.IsDone })).
		OnChange(func(on bool) {
			tasks.Update(task.Get().Key, func(t *Task) { t.IsDone = on })
		})
})
```

| Kind | Children | Properties (default) | Events | Focus |
|---|---|---|---|---|
| Table | TableColumn only | `selection`: strings (none), `multiple`: bool (false) | `change(selection)`, `submit` | yes |
| TableColumn | none | `text`, `width` (auto), `grow`, `text_align`: TextAlign (start; center, end), `sort`: SortOrder (none; ascending, descending); no `item` | `click` | no |
| List | none of its own | `row_height`: length (auto) | | yes |

| | GTK4 | Win32 | AppKit | Web |
|---|---|---|---|---|
| Table | [`GtkColumnView`](https://docs.gtk.org/gtk4/section-list-widget.html) | list view with [`LVS_OWNERDATA`](https://learn.microsoft.com/en-us/windows/win32/controls/list-view-controls-overview#virtual-list-view-style) | [`NSTableView`](https://developer.apple.com/documentation/appkit/nstableview) | ours, [`role="grid"`](https://www.w3.org/WAI/ARIA/apg/patterns/grid/) |
| List | a `GtkScrolledWindow` with a widget of ours for the rows | a ScrollView | a ScrollView | a ScrollView |

### Table next to List

| | Platform tables with texts | Rows of nodes, made by the core | Both |
|---|---|---|---|
| 100,000 rows | made for it on three platforms: Windows allows [100 million](https://learn.microsoft.com/en-us/windows/win32/controls/lvm-setitemcount), GTK "millions" | possible, but scrolling creates real controls | each where it is good |
| looks and works like the platform | yes, with headers, selection, keyboard | no: we would draw the selection and handle the keys | the Table does |
| a button or two lines in a row | no; on Windows not possible | yes | the List does |
| web | ours in any case | ours | ours twice, but the Table is simple |
| what a program learns | one kind | one kind | two kinds, the same records |

I propose both, the Table first. **What stays impossible:** rows of nodes that can be selected, as in a mail program with two lines for each mail. A row of a List has buttons instead. If this is missed, `selection` can be added to the List.

### Records

`ui.records(items, key)` holds a list whose items have a key. It is a signal like a state, so `files.map(...)` works, for "100,000 files" in a Label.

| Method | |
|---|---|
| `get(key)` | the record, or nothing |
| `put(record)` | replaces the one with the same key, or adds it at the end |
| `insert(index, record)` | |
| `update(key, change)`, `remove(key)` | return whether there was a record with this key |
| `sort_by(order)` | in Python `sort(key=...)`, in Go `SortFunc` |
| `set(items)` | replaces all |

**Why not a state with a list:** a state copies its value for `get` and `update` and compares old and new. With 100,000 records, this happens for one check mark. Records change in place, find a key without a search and need no comparison. There is one way to do it: Table and List take nothing else.

A key is a text, not empty, and must be unique; two equal ones are an error. `update` and `remove` return a bool in every language. An `update` whose record was replaced while the change was made, such as by another `update` of it in there, is an error, as its copy would take the other change away. In CONTEXT.md, **Record** and **Key** become terms.

### How it behaves

- **Selection** is a list of keys, also without `multiple`, where it has one or none. Sorting keeps it. A record that is removed is no longer shown as selected, but its key stays in the value until the user selects again; `get` then returns nothing for it. No `change` is sent for it, as the user did nothing. After Ctrl+A, `change` carries the keys of all records; no texts are made for that.
- **A click on a row** is `change`. A double click and Enter are `submit`, the event that TextInput has, which comes only while something is selected. Its handler reads the selection from the state.
- **Sorting is done by the application,** because only it knows that 9 kB is less than 10 MB. The header gives `click`, and `sort` shows the arrow. A header without a handler does not react.
- **The width of a column** is 120 pixels unless `width` or `grow` says otherwise. The user may drag it, and the application does not learn of that.
- **The natural height of a Table** is ten rows.
- **All rows of a List have the same height:** `row_height`, or that of the first row that the List ever makes. Sorting or a new width does not change it; a row that needs more is cut off, so rows with texts that wrap need `row_height`. So the scroll bar is exact, and no row has to be made to know where another one is. Different heights are left out; a chat with a few hundred entries is a Column in a ScrollView.
- **`table.scroll_to(key)`** and the same on a List bring a row into view. A platform that lays out with its next picture, as GTK does, may show it and report it only with that; GTK scrolls at once where the Table has its size.
- **A List and the keyboard:** the List takes the focus itself, and then the arrows, Page Up and Down, Home and End scroll it. Tab goes on through the controls of the rows in view and then leaves the List, so nobody has to pass 100,000 rows. Shift+Tab from behind enters at the last control in view.
- **A List and screen readers:** each row says its place, "500 of 100,000", in a browser with [`aria-posinset` and `aria-setsize`](https://www.w3.org/TR/wai-aria-1.2/#aria-posinset). GTK has [the same two](https://docs.gtk.org/gtk4/enum.AccessibleRelation.html).
- **The limit:** a List with rows of 40 pixels ends at about 800,000 rows, as layout knows no more than 33,554,432 pixels. In Firefox, elements can be [about half as high](https://meyerweb.com/eric/thoughts/2025/08/07/infinite-pixels/) or less.

### Who makes a row, and when

**In a turn, for the rows in view and a margin.** Table and List do it in the same way:

1. The backend reports which rows are in view, whenever that has changed. This is a function of the sink and no input event: it may follow from `apply` or a new size, and only the last report counts. Windows [tells it](https://learn.microsoft.com/en-us/windows/win32/controls/lvn-odcachehint) by itself.
2. In the turn, the core asks the application for those rows and the margin, as far as it does not have them. For a Table, one call gives the texts of all of them; for a List, the rows are built.
3. The backend gets them with the batch, and the platform draws from that. A row that is not there yet is drawn empty and appears with the next picture.

So no application code runs while the platform draws or while `apply` runs, and rule 2 of section 3 stays as it is.

- **The margin** is as many rows as are in view, above and below, and at least 20 in a Table. In the direction in which the user scrolls it is three times that. So the wheel and Page Down reach rows that are there, and each turn asks only for a few new ones. It is filled up when less than half of it is left. The first 40 rows come with the records, so that a window opens filled.
- **Dragging the bar from top to bottom:** with 100,000 rows on 400 pixels, each pixel is 250 rows. So rows may be empty while the bar moves, with the header and the lines of the platform, and have their texts one picture after it rests.
- **The texts are kept** while their row is no further from the view than three times the margin, on either side. So a view that moves back and forth, by a row or by a page, asks once in each direction and then no more. A Table with 40 rows in view holds the texts of 120 after a jump, and of at most 280 while it is scrolled.
- **When the records have changed,** the core asks again for the whole range, once in a turn. A range that was reported before counts by position: the core cuts it to the number that there is now, and asks for what is there now. So the function never gets an old index. The new number and the texts are in one batch; if the view moves by it, the backend reports again.
- **A click that waits** while the records change means the row that the user saw: the core has its key. Rows that it does not hold, as after Ctrl+A, count by position.
- **The function only computes,** like that of `map`, and sees only the record. If it reads a state, such as a unit, a change of that does not run it again: the handler that sets the unit calls `table.records(...)` again, which keeps selection and position. If the function fails, the rows that were asked for with it stay empty, and the error goes to the error handler. In Rust such a function fails only with a panic; what it may not do, such as a change of the records, is an error for the handler, and the rows are shown all the same.

**The alternative is the direct call:** the platform asks the function when it draws a row, and no row is ever empty. Against it: GTK makes rows [while it is told of a change](https://github.com/GNOME/gtk/blob/4.18.0/gtk/gtklistitemmanager.c#L1582), so inside `apply`. Between a change of the records and the turn, the platform asks with old indexes. And in Python each cell would need the global interpreter lock, for which it may wait a [switch interval](https://docs.python.org/3/library/sys.html#sys.setswitchinterval), 5 ms by default, if another thread is busy; a range needs it once.

Slice 9 has measured whether empty rows are seen when scrolling (section 11): not with the wheel or Page Down at the speed of a hand, once the margin was larger in the direction of the movement. So the texts come in this way, and the direct call is not needed.

**A row of a List belongs to one record:** it is destroyed when it is further away than twice the margin, which for a List is as many rows as are in view on both sides, and built again later. The row with the focus stays. What only the row holds, such as a text that is not bound, is lost, so what has to last belongs into the record. For the same reason `ui.state` is an error in the function that builds a row; in Rust, each scrolling would also leave states behind for ever (ADR 0010).

Using a row again for another record, as GTK does with its rows, was the alternative. It saves making controls, but what a row holds by itself would then turn up at another record. If making controls is too slow, a backend can keep a store of unused ones without a change of the API. This has to be measured in the first slice of the List.

Each row is laid out by itself. The core computes in `f32`, which has steps of a quarter of a pixel at 4 million pixels.

## 5. Dialogs

```rust
let save_as = move || {
    ui.save_dialog().file_name("notes.txt").extensions(["txt"])
        .on_confirm(move |path| { save(&path); window.close(); })
        .open(window);
};
window.on_close_requested(move || {
    ui.message().title("Save the changes?").text("They are lost otherwise.")
        .confirm("Save").on_confirm(save_as)
        .reject("Don't save").on_reject(move || window.close())
        .cancel("Cancel")
        .open(window);
});
```

```cpp
auto save_as = [=] {
    ui.save_dialog().file_name("notes.txt").extensions({"txt"})
        .on_confirm([=](const std::string& path) { save(path); window.close(); })
        .open(window);
};
window.on_close_requested([=] {
    ui.message().title("Save the changes?").text("They are lost otherwise.")
        .confirm("Save").on_confirm(save_as)
        .reject("Don't save").on_reject([=] { window.close(); })
        .cancel("Cancel")
        .open(window);
});
```

```python
def save_to(path: str) -> None:
    save(path)
    window.close()

def ask() -> None:
    (
        ui.message().title("Save the changes?").text("They are lost otherwise.")
        .confirm("Save").on_confirm(
            lambda: ui.save_dialog().file_name("notes.txt").extensions(["txt"])
            .on_confirm(save_to).open(window)
        )
        .reject("Don't save").on_reject(window.close)
        .cancel("Cancel")
        .open(window)
    )

window.on_close_requested(ask)
```

```go
saveAs := func() {
	ui.SaveDialog().FileName("notes.txt").Extensions("txt").
		OnConfirm(func(path string) { save(path); window.Close() }).
		Open(window)
}
window.OnCloseRequested(func() {
	ui.Message().Title("Save the changes?").Text("They are lost otherwise.").
		Confirm("Save").OnConfirm(saveAs).
		Reject("Don't save").OnReject(window.Close).
		Cancel("Cancel").
		Open(window)
})
```

A Dialog has content of its own and is a small window over another one:

```rust
let dialog = ui.dialog().title("Rename");
dialog.child(ui.column().padding(16).gap(12).child(input).child(
    ui.button().text("Rename").primary(true).on_click(move || {
        rename(name.get());
        dialog.close();
    }),
)).open(window);
```

| Kind | Children | Properties (default) | Events |
|---|---|---|---|
| Message | none | `title` (""), `text` (""), `confirm` ("OK"), `reject` (""), `cancel` ("") | `confirm`, `reject`, `cancel` |
| OpenDialog | none | `title`, `extensions`: strings (all), `multiple` (false), `folder`: bool (false) | `confirm(strings)`, `cancel` |
| SaveDialog | none | `title`, `extensions`, `file_name` ("") | `confirm(string)`, `cancel` |
| Dialog | one | as Window | as Window |
| Button | | new: `primary`: bool (false) | |

All four are of the group `common` and have the method `open(window)`.

| Kind | GTK4 | Win32 | AppKit | Web |
|---|---|---|---|---|
| Message | a window of ours that looks like GTK's, as a [`GtkAlertDialog`](https://docs.gtk.org/gtk4/class.AlertDialog.html) gives no access to its buttons ([ADR 0024](../adr/0024-windows-with-an-owner.md)) | a window of ours, built like a task dialog ([ADR 0017](../adr/0017-win32-backend.md)) | a sheet of ours, built like an alert ([ADR 0018](../adr/0018-appkit-backend.md)) | [`<dialog>`](https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/dialog), ours |
| OpenDialog, SaveDialog | [`GtkFileDialog`](https://docs.gtk.org/gtk4/class.FileDialog.html) | `IFileOpenDialog`, `IFileSaveDialog` | [`NSOpenPanel`](https://developer.apple.com/documentation/appkit/nsopenpanel), `NSSavePanel` | none |
| Dialog | `GtkWindow`, modal | a window with an owner that is disabled | a [sheet](https://developer.apple.com/documentation/appkit/nswindow/beginsheet(_:completionhandler:)) | `<dialog>`, `showModal()` |

**How the answer comes back: a handler,** as for everything else. The alternatives:

- **A call that waits** reads best, but it stops the turn in which it is called, and with it the whole interface. In a browser it is not possible at all.
- **`async` and `await`** exist in Python and Rust and need a loop of their own there, which would have to be joined with ours. Go has channels instead, and C++20 has the language part without a library. That would be four different ways.

**Three named buttons, not a list of texts.** A handler for each button cannot be confused by a mistyped or translated text. And the platforms place their buttons differently: Windows wants [the confirming one first and Cancel last](https://learn.microsoft.com/en-us/windows/win32/uxguide/win-dialog-box), macOS has the confirming one at the right. With names, the backend can do that. Enter confirms. Escape cancels if there is a `cancel`. With `confirm` alone it does the same as that, and with `confirm` and `reject` alone nothing, as the user has to choose. Four or more buttons are a Dialog.

**While it is open,** the user cannot operate the window below, and everything else goes on: turns, posted work, other windows. A node that has been answered is destroyed after its handler, like a window that was closed. If the window below is destroyed, the question goes without an answer. Opening one that is open already is an error.

**Decided while the Dialog was built** ([ADR 0024](../adr/0024-windows-with-an-owner.md)): several can be open over one window, and the last one opened is in front of the others. A window that closes closes the Dialogs over it first, each with its `closed`. A TextInput with a handler for `submit` keeps Enter from the primary button, and so does a Table with one while something is selected.

**Decided while the Message was built:** the button that confirms is always there, with an empty text as "OK", so that every question can be answered. `destroy` takes a question back, as it has no `close`. Nothing can be opened over a Message.

**On Windows** the call for a file dialog returns only when that is closed, and runs a loop of its own. The backend makes it on a thread of its own for each dialog, so turns go on as always and the dialogs over two Windows can be answered in any order (ADR 0028). `quit` has to close the dialog; Windows has [a call](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-ifiledialog-close) for that.

**File dialogs** return paths as text. A path that is not valid UTF-8, which Linux allows, cannot be returned; the user gets a message. They are behind the new capability `file_dialogs`, which the web lacks: a browser gives [a name and contents, never a path](https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/input/file).

**`primary`** marks the button that Enter presses in its window, unless a control with the focus takes the key. It has the colour that the platform gives such a button. macOS wants this for every dialog, and there is no way to say it today.

## 6. Menus

```rust
ui.window().title("Notes")
    .child(ui.menu().text("File")
        .child(ui.menu_item().text("Save").shortcut("Ctrl+S").enabled(is_changed).on_click(save))
        .child(ui.separator())
        .child(ui.menu_item().role(MenuRole::Quit)))
    .child(ui.menu().text("View")
        .child(ui.menu_item().text("Wrap lines").checked(wraps)
            .on_click(move || wraps.update(|on| *on = !*on))))
    .child(content);
table.context_menu(ui.menu().child(ui.menu_item().text("Delete").on_click(delete)));
```

```cpp
ui.window().title("Notes")
    .child(ui.menu().text("File")
               .child(ui.menu_item().text("Save").shortcut("Ctrl+S").enabled(is_changed).on_click(save))
               .child(ui.separator())
               .child(ui.menu_item().role(nativane::menu_role::quit)))
    .child(ui.menu().text("View")
               .child(ui.menu_item().text("Wrap lines").checked(wraps)
                          .on_click([=] { wraps.update([](bool& on) { on = !on; }); })))
    .child(content);
table.context_menu(ui.menu().child(ui.menu_item().text("Delete").on_click(remove)));
```

```python
(
    ui.window().title("Notes")
    .child(
        ui.menu().text("File")
        .child(ui.menu_item().text("Save").shortcut("Ctrl+S").enabled(is_changed).on_click(save))
        .child(ui.separator())
        .child(ui.menu_item().role(MenuRole.QUIT))
    )
    .child(
        ui.menu().text("View")
        .child(ui.menu_item().text("Wrap lines").checked(wraps)
               .on_click(lambda: wraps.update(lambda on: not on)))
    )
    .child(content)
)
table.context_menu(ui.menu().child(ui.menu_item().text("Delete").on_click(delete)))
```

```go
window := ui.Window().Title("Notes")
window.Child(ui.Menu().Text("File").Children(
	ui.MenuItem().Text("Save").Shortcut("Ctrl+S").BindEnabled(isChanged).OnClick(save),
	ui.Separator(),
	ui.MenuItem().Role(nativane.MenuRoleQuit),
))
window.Child(ui.Menu().Text("View").Children(
	ui.MenuItem().Text("Wrap lines").BindChecked(wraps).OnClick(func() { wraps.Set(!wraps.Get()) }),
))
window.Child(content)
table.ContextMenu(ui.Menu().Children(ui.MenuItem().Text("Delete").OnClick(remove)))
```

| Kind | Children | Properties (default) | Events |
|---|---|---|---|
| Menu | MenuItem, Menu, Separator | `text` (""), `enabled` | |
| MenuItem | none | `text` (""), `enabled`, `checked` (false), `shortcut`: shortcut (none), `role`: MenuRole (none; about, settings, quit, undo, redo, cut, copy, paste, select_all) | `click` |

A Window takes any number of Menus besides its one child. Every node of the group `item` has the methods `context_menu(menu)` and `remove_context_menu()`. A TextInput or a TextArea without one keeps the menu of the platform, and with one shows that instead.

| | GTK4 | Win32 | AppKit | Web |
|---|---|---|---|---|
| bar | [`GtkPopoverMenuBar`](https://docs.gtk.org/gtk4/class.PopoverMenuBar.html) above the content | the menu of the window | [`mainMenu`](https://developer.apple.com/documentation/appkit/nsapplication/mainmenu) | none |
| context menu | `GtkPopoverMenu` | `TrackPopupMenuEx` | `NSMenu` | none |

- **The bar belongs to a Window,** because its items act on that window. macOS has one bar for the application, so the backend shows that of the window in front.
- **`role` is for the usual entries.** An item with a role has the text and the shortcut of the platform, and macOS moves `about`, `settings` and `quit` into the menu of the application. `quit` asks each window to close, as "Quit" on macOS does already. The editing roles act on the control with the focus. `about` and `settings` need a handler; for the others none is called.
- **macOS keeps its menus** for the application, "Edit" and "Window" also if none is described, as today. A Menu with an item of the role `copy` replaces "Edit".
- **Shortcuts are texts:** `Ctrl`, `Alt` and `Shift`, then a letter (with `Ctrl` only, as `Alt` and a letter opens a menu on Windows and types a character on a Mac), a digit, `Plus`, `Minus`, F1 to F12 or a named key such as `Delete`. `Ctrl` is Command on macOS. The core checks the text, so a mistake is an error like any other. A type with methods, such as `Shortcut::ctrl('S').shift()`, was the alternative. It is longer, and has to be learned in each language.
- Shortcuts of text fields, such as Ctrl+C, belong to the roles and are refused elsewhere. Two enabled items of a window with the same shortcut are a new issue, `duplicate_shortcut`.
- **`checked` is set by the application.** There is no `change`: `click` is enough, and the state goes one way.
- **In a Table,** a right click selects the row first, so the handler finds it in the selection.
- **GNOME** puts the general entries [into a menu at the end of the title bar](https://developer.gnome.org/hig/patterns/controls/menus.html). Their page about menus does not mention a menu bar (question 2).
- **Dark mode on Windows:** the documentation has nothing about a dark menu bar, so the backend draws the entries there, with the documented way for that. In the light look and in contrast themes Windows draws them.
- Menus are behind the new capability `menus`, which the web lacks (question 3).

## 7. Clipboard and notifications

```rust
ui.copy_text("Hello");
ui.paste_text(move |text| notes.set(text));
```

```cpp
ui.copy_text("Hello");
ui.paste_text([=](const std::string& text) { notes.set(text); });
```

```python
ui.copy_text("Hello")
ui.paste_text(notes.set)
```

```go
ui.CopyText("Hello")
ui.PasteText(notes.Set)
```

- **Text only.** Text fields have copy and paste already; this is for a button "Copy link".
- **Reading needs a handler,** because GTK and browsers answer [later](https://docs.gtk.org/gdk4/method.Clipboard.read_text_async.html). If there is no text, or it is refused, the handler gets an empty one.
- A browser allows it only on a [secure page and after the user has done something](https://developer.mozilla.org/en-US/docs/Web/API/Clipboard_API). macOS is about to [ask the user](https://developer.apple.com/documentation/appkit/nspasteboard/accessbehavior-swift.enum/ask) when a program reads the clipboard without a paste.

- **Built** as it is here ([ADR 0031](../adr/0031-clipboard-for-texts.md)). No capability was needed. Where the platform says why it refuses, the handler for errors hears that too.

**Notifications are put off** (question 4). What each platform wants:

| | Needs |
|---|---|
| Linux | a [desktop file with the name of the application id](https://developer.gnome.org/documentation/tutorials/notifications.html) |
| Windows | a [shortcut in the Start menu with an AppUserModelID](https://learn.microsoft.com/en-us/windows/win32/shell/quickstart-sending-desktop-toast) |
| macOS | a bundle; without one the call [ends the program](https://developer.apple.com/forums/thread/724249) |

They belong to a milestone for packaging, which makes these three things.

## 8. Inspection

**Actions.** One is new: `scroll_to`. Everything else uses those there are.

| Kind | Actions | `value` |
|---|---|---|
| Toggle | `click`, `toggle` | |
| Slider | `set_value` | a number within the limits, which goes to the nearest step |
| TextArea | `set_value` | a text, with line breaks |
| Select, RadioGroup, Tabs | `set_value` | the option, or the page |
| Table | `set_value`, `submit` | a key, or a list of keys |
| TableColumn, MenuItem | `click` | |
| Message | `click` | `confirm`, `reject` or `cancel` |
| OpenDialog, SaveDialog | `set_value`, `close` | the path, or a list of them; `close` cancels |
| Dialog | `close`, `resize` | |
| every node in a ScrollView | `scroll_to` | |
| Table, List | `scroll_to` | a key |

`focus` works on every kind that takes it. `click` gets an optional `value`, for Message alone.

**What `tree` shows:**

```
main Window "Files" 0,0 640x480
  main/menu[0] Menu "File" (5 items)
  files Table selection=["src/main.rs"] 100000 rows, 0-13 shown 0,24 640x400
    row "src/lib.rs": "lib.rs", "4 kB"
    row "src/main.rs": "main.rs", "12 kB"  selected
    files/table_column[0] TableColumn "Name" sort=ascending
```

- **Rows of a Table are no nodes.** The Table has the member `rows` with the number, the first one in view, and the key and texts of those in view. `node files --rows 500-599` reads others, at most 1000 at once and both ends included, without scrolling; the core asks for them in a turn. While a row in view has no texts yet, the window counts as outdated, so an answer waits for them. Rows of a List are nodes, those that exist; its `rows` name the key and the path of each in view, and an answer waits until all of these are built.
- **A Menu** is one line in the output of the command; `node main/menu[0]` shows its items. An item can be clicked while its menu is closed, as an agent has no use for an open one. An open menu is not in a screenshot.
- **Message, OpenDialog, SaveDialog and Dialog** are roots, with the member `owner`. An action on the window below is refused with the reason `covered`, and the message names what is in front of it; only `scroll_to` works there.

**File dialogs are answered beside the platform.** The dialog of macOS is drawn by [another process](https://developer.apple.com/documentation/appkit/nsopenpanel), so nothing in the application can operate it. The backend closes it and reports the path as if the user had chosen it. This is the one place where an action does not go through the control (section 7). A Message is operated through its real button where the platform allows it.

**New issues:** `broken_image`, `duplicate_shortcut`. `missing_accessible_name` also holds for Slider, ProgressBar, TextArea, Select, RadioGroup, Table and List. An Image without a name is no issue: it is decoration, and hidden from screen readers.

## 9. C ABI

Everything follows the rules of section 8 of the architecture document. It is a minor version: functions, kinds, enum values, capabilities and types of values are added, and nothing changes its meaning. Before 1.0 a program is built anew for each version anyway.

```c
/* strings: pointers, lengths in bytes (NULL: each ends with a NUL), number */
nva_status nva_select_set_options(nva_node node, const char *const *texts,
                                  const size_t *lengths, size_t count);
/* bytes */
nva_status nva_image_set_data(nva_node node, const void *data, size_t size);

/* The texts of `count` rows from `first` on, row by row, in one call of nva_value_set_strings. */
typedef void (*nva_cells_fn)(void *user_data, size_t first, size_t count, size_t columns, nva_value out);
/* Their keys, in the same way. */
typedef void (*nva_keys_fn)(void *user_data, size_t first, size_t count, nva_value out);
/* Writes the place of each key to `places`; those that are gone keep their -1. */
typedef void (*nva_find_fn)(void *user_data, const char *const *keys, const size_t *lengths,
                            size_t count, int64_t *places);
nva_status nva_table_set_records(nva_node table, size_t count, nva_cells_fn cells, nva_keys_fn keys,
                                 nva_find_fn find, void *user_data, nva_release_fn release);
/* Other records, or another order. */
nva_status nva_node_reset_records(nva_node node, size_t count);
/* Only the content of this record has changed. */
nva_status nva_node_update_record(nva_node node, size_t index);

/* Builds the row `index` and appends it to `parent`. `record` is a signal of the library that
   changes with the record. The index counts only during the call. */
typedef void (*nva_list_row_fn)(void *user_data, size_t index, nva_signal record, nva_node parent);
nva_status nva_list_set_records(nva_node list, size_t count, nva_list_row_fn row, nva_keys_fn keys,
                                nva_find_fn find, void *user_data, nva_release_fn release);
```

- **More functions:** `nva_list_set_records`, `nva_node_open`, `nva_node_scroll_into_view`, `nva_node_scroll_to`, `nva_node_set_context_menu`, `nva_node_remove_context_menu`, `nva_app_copy_text`, `nva_app_paste_text`, and `nva_value_set_strings`, `nva_value_set_bytes` for bound properties. Numbers and shortcuts use the types there are.
- **The records stay in the program.** The library knows their number and asks in a turn, with one call for a range: for texts only in view and margin, for keys also where the user selects beyond that. So 100,000 records cost no more than 280 do. The type for records is written by hand in each binding, like signals.
- **The selected keys** are looked up again only after `nva_node_reset_records`, in one call of `find`. This grows with the selection: after Ctrl+A, each sorting looks up 100,000 keys. `find` may be NULL; the library then asks for all keys and searches itself. This is for programs in C.
- Another number of texts than asked for is an error, `NVA_ERROR_VALUE`.
- The three callbacks share their user data and may do what `recompute` may. They return nothing, as ADR 0011 wants it: `find` writes into memory of the library, which is a new type of argument.

## 10. What changes in the contract

These parts of the architecture document change on purpose. Each needs a decision record in its slice.

| Section | Change | Slice |
|---|---|---|
| 2 | types `strings`, `bytes`, `shortcut`; `spelled`; `payload` | 2, 3, 6, 16, 18 |
| 3 | `value` with several lines in a TextArea | 5 |
| 3 | a report of the rows in view, which may also follow from `apply` or a new size, and an input event for the rows selected; an op with the number of rows and their texts | 9 |
| 3 | roots with an owner; opening one after the turn | 14, 15 |
| 3 | a Window with Menus besides its child | 18 |
| 4 | records as a signal that changes in place, without a comparison; functions for rows, which only compute | 9 |
| 5 | containers that scroll; `insets(node)`; Grid; hidden pages of Tabs are laid out | 4, 7, 8 |
| 5 | the largest sizes, for the content of a ScrollView | 4 |
| 7 | `rows`, `out_of_view`, `owner`, `scroll_to`, answers beside the platform; outdated while rows lack texts | 4, 9, 15, 16 |
| 8 | arguments for lists of texts, bytes and places; the callbacks of records in the table of callbacks | 3, 6, 9, 13 |
| 10 | children that are not of the group `item`: Tab, TableColumn, Menu, MenuItem | 7, 9, 18 |
| 2, 10 | new fixed methods: `scroll_into_view`, `scroll_to`, `records`, `open`, `context_menu`, `copy_text`, `paste_text` | 4, 9, 14, 20, 21 |

## 11. Slices

One kind changes about 18 generated files before a line is written by hand. The sizes count what is written by hand, with tests, and no slice should touch more than about 30 such files: **S** below 1,000 lines, **M** up to 2,000, **L** up to 3,000. They are estimates from the TextInput and the Checkbox of Windows, about 2,500 lines for one platform.

| # | Slice | After | Size | Kind |
|---|---|---|---|---|
| 1 | Toggle, Separator | | M | pattern |
| 2 | Slider, ProgressBar; `spelled` | | M | pattern |
| 3 | `strings` in spec, C ABI and bindings, Select; then RadioGroup | | L, S | two tickets; new type |
| 4 | ScrollView: core, headless, GTK, web; `scroll_to` | | L | **risky**: contract, two layouts |
| 5 | TextArea: core, headless, GTK, web | | M | input methods |
| 6 | Image, `bytes` | 3 | M | pattern, except for decoding |
| 7 | Tabs: all platforms | 4, 10 | L | `insets`, hidden pages |
| 8 | Grid | | M | two layouts to compare |
| 9 | Table, Records: core, headless, GTK, Rust, C ABI | 3 | L | new input events; empty rows to measure |
| 10 | ScrollView: Win32, AppKit | 4 | L | **risky**: controls get another parent |
| 11 | Table: Win32, AppKit; then the web | 9 | L, M | two tickets |
| 12 | Records and Table in C++, Python, Go | 9 | L | by hand in each language |
| 13 | List: core, all platforms, Rust, C ABI; then the bindings | 10, 12 | L, M | two tickets; **risky**: speed |
| 14 | Dialog, `primary` | | L | new: windows with an owner |
| 15 | Message | 14 | M | loops of Windows |
| 16 | OpenDialog, SaveDialog; `payload` | 3, 15 | M | follows 15 |
| 17 | TextArea: Win32, AppKit | 5 | L | input methods, tested on real machines |
| 18 | Menu bar, shortcuts: core, headless, GTK | 1 | L | **risky**: contract |
| 19 | Menu bar: Win32, AppKit | 18 | L | the bar of macOS |
| 20 | Context menus: all platforms | 11, 19 | M | pattern |
| 21 | Clipboard | | S | pattern |
| 22 | Example application, documentation, measurements, acceptance | all | M | |

With the two tickets each of 3, 11 and 13, that is 25 tickets. Notifications are not among them.

**Half a kind.** Slices 4, 5, 9 and 18, and the first ticket of 11, end with a kind that some platforms do not have yet. The conformance suite would fail there. The API spec names the backends that lack a kind (`unfinished`), on the branch of the milestone only: the backend shows an empty place, and the suites leave the kind out. `cargo xtask finished` has to succeed before the milestone is merged; the checks run it for `main`.

**At the same time.** Three people can work next to each other: one on 1, 2, 3, 6, 9, 11 and 12 (values and rows), one on 4, 10, 7, 8 and 13 (layout), one on 14, 15, 16, 18, 19 and 20 (windows and menus). They wait for the first one in four places: 13 for 12, 16 for 3, 18 for 1, and 20 for 11. 5, 17 and 21 fit in anywhere. All change `spec/nativane.toml` and the generated files, so they land one after the other, and each runs `cargo xtask gen` again after its rebase.

**What can be shown early:**

1. After 1 to 3: a settings window with switch, slider, progress and choices, on all platforms and in all languages.
2. After 9: 100,000 files in a Table on Linux, in Rust. This also shows whether empty rows are seen while scrolling. If so, only the margin or the way of the texts changes, not the API.
3. After 10 and 7: a form with pages that scrolls, on all platforms.
4. After 16 and 19: a small editor with menu, "Save the changes?" and file dialogs.

**To measure in 9, 12 and 13:** opening with 100,000 records, memory for each record, one step of the wheel, dragging the bar from top to bottom, one changed record, sorting, also with everything selected. In Rust and in Python, as Python is the slowest, there also with a second thread that computes all the time. The target: open in less than half a second, no step longer than one picture (16 ms).

**Measured in slice 9** in Rust without a screen, with [scripts/measure/records.rs](../../scripts/measure/records.rs) on an Ampere Neoverse-N1, while other work ran. So this is the share of the library, and what a platform takes to draw comes on top. The median of 15 runs with 100,000 records: opening 12 ms, one changed record 0.004 ms, a new one at the front 0.8 ms, scrolling to another place 0.05 ms, selecting all 6 to 11 ms from run to run, selecting one after all 4 ms. Sorting by a number takes 17 ms and by a text 40 to 46 ms, with all selected 33 and about 50 ms. So every sort of all records is above the target. A record costs about 200 bytes with its content, and as much once more while all are replaced.

**Measured with GTK4** and the real control, a Table of three columns in a window of 800 by 600 pixels, with [scripts/measure/table.rs](../../scripts/measure/table.rs) (`scripts/measure/run.sh table`) on the same machine. The times are those that the processor works for the UI thread until nothing is left to do, with the turns and all pictures, which the processor draws too; the median and the longest of 15 runs, and the longest single picture.

| With 100,000 records | Median | Longest | A picture |
|---|---|---|---|
| a step of the wheel | 4 ms | 5 ms | 4 ms |
| the bar to another place | 7 ms | 11 ms | 5 ms |
| one changed record | 1.3 ms | 1.7 ms | 1.6 ms |
| a new record at the front | 5 ms | 8 ms | 5 ms |
| Ctrl+A | 22 ms | 26 ms | 13 ms |
| one selected after all | 18 ms | 18 ms | 13 ms |
| sorting by a number | 21 ms | 23 ms | 7 ms |
| sorting by a text | 44 ms | 51 ms | 6 ms |
| sorting by a number, all selected | 37 ms | 42 ms | 7 ms |

The window is open 0.1 s after the records were given, and 0.18 s after the start of the program. Scrolling and changes are far below the target of 16 ms. Ctrl+A is above it, divided between a turn, which makes the 100,000 keys for `change`, and a picture. Sorting is above it, nearly all of it in the library.

**Empty rows.** Of all pictures drawn while something scrolls without a rest, these had a row in view without its texts:

| | Pictures | With empty rows |
|---|---|---|
| the wheel, 100 steps a second | 180 | 0 |
| the wheel, 300 steps a second | 170 | 0 |
| the wheel, 1000 steps a second | 138 | 1, with one row |
| Page Down held, 25 a second | 130 | 0 |
| the bar from top to bottom in 1.6 s, 1000 rows a step | 95 | 5 to 15 from run to run, all rows |
| the bar, a page a step, 60 a second | 95 | 0 |

With the same margin on both sides, it was 1 of 503 pictures with 300 steps and 5 to 10 of 140 with 1000. Nobody turns a wheel that fast; the margin is there for a slower machine or language. Even most pictures of a dragged bar have their texts, as a turn fits in before the next one. How many, depends on what else the machine does: in one run beside other work, the wheel with 1000 steps a second drew 98 pictures in place of 138, and 27 of them had empty rows.

**Measured in the browser** with the same Table of 800 by 600 pixels in headless Chromium, with [scripts/measure/table_web.rs](../../scripts/measure/table_web.rs) (`scripts/measure/run.sh table-web`) on the same machine, with a load of about 1 on its 4 processors. The times are those that the thread of the page works until nothing is left to do, with the turns, style and layout; Chromium draws in others. 1 ms of each is there without a change. The median and the longest of 15 runs; beside other work the medians differed by 1 ms at most:

| With 100,000 records | Median | Longest |
|---|---|---|
| opening, from the start of the page's script | 111 ms | 120 ms |
| a step of the wheel | 3 ms | 5 ms |
| the bar to another place | 10 ms | 16 ms |
| one changed record | 2 ms | 4 ms |
| a new record at the front | 6 ms | 13 ms |
| Ctrl+A | 8 ms | 18 ms |
| one selected after all | 7 ms | 14 ms |
| sorting by a number | 11 ms | 35 ms |
| sorting by a text | 11 ms | 79 ms |
| sorting by a number, all selected | 29 ms | 50 ms |

Scrolling and changes keep to the target of 16 ms, a jump of the bar just so. Sorting with everything selected is above it, and so is the longest run of each sort and of Ctrl+A.

The rows are then scrolled in the page itself, one step for each picture, and what is looked at is what each picture draws: the page after its scroll events, in the callback that the browser runs before drawing it. The next step comes in a task after that. A row is late if it is not where the position of the bar has it.

| | Pictures | With empty rows | With late rows | Left out by the browser |
|---|---|---|---|---|
| 100 pixels a picture | 300 | 0 | 0 | 0 |
| 1000 pixels a picture | 300 | 0 | 0 | 0 |
| a page a picture | 300 | 0 | 0 | 0 |
| the bar from top to bottom, 1000 rows a picture | 99 | 0 | 0 | 0 |

Each picture had the rows of its position with their texts, as the scroll event, the turn, which is a microtask, and the new rows come before it is drawn. Where a browser scrolls by itself before the page has followed, the rows at the edge of what is there stay in view, so the user sees late rows and no empty ones; no script can count those.

**Measured in slice 13, before the List was built,** what rows of real controls cost: a ScrollView with rows of 40 pixels in a window of 800 by 600, where 15 are in view, with a stand-in that was in [scripts/measure/list.rs](../../scripts/measure/list.rs) then, 15 runs, the median and the longest. The first column is the library alone, without a screen; the others are GTK4, with the turns and all pictures.

| Rows that go and come, of 45 | Library, three controls | GTK4, a Label | a Checkbox | a Button | a Checkbox, a Label and a Button |
|---|---|---|---|---|---|
| none, only scrolled | | 1.2 | 2.0 | 1.9 | 3.1, 3.6 |
| 3, a step of the wheel | 0.24 | 3.5, 3.9 | 4.6, 5.2 | 4.9, 5.4 | 7.3, 7.8 |
| 15, a page | 0.67 | 5.4, 5.7 | 7.4, 7.5 | 7.2, 7.9 | 13, 14 |
| 3, of 120 | | 4.1, 4.4 | 5.4, 5.5 | 6.0, 6.2 | 9.2, 9.5 |
| 40, a page of 40, of 120 | | 11, 11 | 15, 15 | 14, 15 | 30, 31 |
| the bar to another place, 45 anew | 1.8 | 10, 14 | 14, 21 | 13, 19 | 27, 42 |
| the same, only the 16 in view | | 5.7, 6.5 | 7.5, 10 | 6.9, 8.9 | 13, 18 |

All in ms. So the wheel keeps to the 16 ms. A page of 40 rows with three controls each does not, if all are built at once: a control takes about 0.13 ms. So a turn builds 64 nodes, those in view first, and the next one goes on after the picture. The turns of the real List with GTK4 are below. A store of unused controls would save the making and destroying: of about 0.15 ms for a check box 0.066, for a Label a third.

**Measured with the core of the List,** without a screen, so the library alone, with the same script and `--features headless`: 100,000 records, rows of 40 pixels with a check box, a Label and a Button, which are four nodes with their Row. 15 runs, the median, and in brackets the longest where it is far from that, while other work ran on the machine. A step counts only if it builds something; most steps of the wheel stay within the margin.

| | Turns | Longest turn | Rows in view there | All there |
|---|---|---|---|---|
| 15 in view: the first showing, after 53 ms for the records | 1 | 2.2 | 2.2 | 2.2 |
| a step of the wheel by three rows, one in three | 1 | 0.6 (3.5) | 0.6 | 0.6 |
| Page Down | 1 | 0.8 | 0.8 | 0.8 |
| a jump | 3 | 1.0 (1.4) | 1.0 | 2.1 |
| 40 in view: the first showing | 4 | 1.6 | 1.6 | 3.8 |
| a step of the wheel, one in eight | 2 | 1.0 | 1.0 | 1.7 |
| Page Down | 3 | 1.9 (2.6) | 1.9 | 3.6 |
| a jump | 8 | 2.5 | 3.7 | 7.3 |

All in ms. With the 0.13 ms for a control of GTK4, a turn of 64 nodes adds about 6 to 8. So Page Down with 40 rows, 160 nodes, takes three turns of up to 10 ms, with a picture between them, and the rows in view need the first two or three.

**Measured with the real List on GTK4,** with `scripts/measure/run.sh list` in the container on a machine with a load of 3 to 4 on its 4 processors from other work: 100,000 records, the same rows of a check box, a Label and a Button, 24 pixels high, so that 40 are in view on its screen. Opening takes 82 ms with the records. A turn is one with all controls that it makes and destroys, the median of 15 runs and the longest.

| | 25 in view: turns | Longest turn | 40 in view: turns | Longest turn |
|---|---|---|---|---|
| a step of the wheel by three rows, one in five or in eight | 1 | 6.2, 7.1 | 2 | 6.3, 6.3 |
| Page Down | 2 | 8, 9 | 3 | 10, 10 |
| sorting | 4 | 9, 10 | 5 | 11, 12 |
| the bar to another place | 7 | 10, 12 | 10 | 13, 15 |

| Seen in the pictures | 25 in view: with empty rows | One after the other | 40 in view | One after the other |
|---|---|---|---|---|
| the wheel, 1 or 3 steps every 16 ms | 0 of 279 | | 0 of 235 | |
| the wheel, 10 steps every 16 ms | 72 of 82 | 38 | all of 86 | 86 |
| Page Down, 4 or 25 times a second | 1 of 222 | 1 | 0 of 242 | |
| the bar to another place, every 250 ms | 28 of 88, 15 jumps | 3 | 28 of 98, 15 jumps | 2 |
| the bar from top to bottom in 1.6 s | all of 78 | 78 | all of 84 | 84 |

Times in ms. From the start of painting to its end, by the clock, a picture takes at most 13 ms with the wheel at 1 or 3 steps for each, and the longest one of all, with 10 steps, 24 ms. So the wheel with 1 or 3 steps and Page Down at 4 a second show no empty row, and the turns of all but a jump keep to 12 ms. The rows that a jump shows are empty for two or three pictures.

**What a jump cost before,** with 40 rows in view, its longest turn, the median and the longest of 15 runs:

| | Longest turn | Turns |
|---|---|---|
| as the List was built first | 32, 38 | 8 |
| GTK does not allocate the rows that stay anew for each one that goes | 33, 38 | 8 |
| and the core asks only the controls that can have it for the focus | 26, 30 | 8 |
| and rows go in pieces | 18, 20 | 10 |
| and GTK answers `has_focus` by itself, as it is now | 13, 15 | 10 |

All rows of the place before went in the first turn, up to 200 with 40 in view. Two things took longer than thought: to ask 800 nodes whether they have the focus, for which GTK measured each of them, and to destroy their controls. Now the rows leave the List at once, with all that the application has given them, and at most 64 controls, and the rest of a row, are destroyed with each turn, as many as it builds. So they do not pile up while the bar is dragged. A backend may answer `has_focus` by itself. The web does, and so does GTK, which measures only a node that is around the focus.

**Measured in the browser** with the same List in headless Chromium, with `scripts/measure/run.sh list-web` ([scripts/measure/list-web.js](../../scripts/measure/list-web.js)) on the same machine, with a load of 2 to 3 on its 4 processors. The work is that of the thread of the page until nothing is left to do, in several turns with pictures between them, with style and layout; 3 ms of each is there without a change. The median and the longest of 15 runs, in ms. Opening takes 110 ms from the start of the page's script.

| | 25 in view: work | Longest turn | 40 in view: work | Longest turn |
|---|---|---|---|---|
| a step of the wheel by three rows, where it builds any | 4, 12 | at most 7 | 5, 43 | at most 15 |
| Page Down | 20, 28 | 9, 10 | 32, 67 | 12, 28 |
| sorting, with the sort itself | 29, 57 | 13, 39 | 52, 91 | 14, 58 |
| the bar to another place | 38, 81 | 10, 19 | 59, 81 | 12, 13 |

| Pictures with empty rows | 25 in view | 40 in view |
|---|---|---|
| the wheel, 3 or 9 rows a picture | 0 of 600 | 0 of 600 |
| the wheel, 30 rows a picture | 0 of 300 | 299 of 300 |
| a page every third picture, 20 a second | 0 of 300 | 7 of 300, at most 5 one after the other |
| the bar to another place, every 250 ms | 15 of 225, 15 jumps | 21 of 225, 15 jumps |
| the bar, 1000 rows a picture | all | all |

So a jump shows empty rows for one picture, or two with 40 in view: the first turn runs before the browser draws, but builds only 16 of these rows. Two thirds of the time went where nobody had looked: in the browser each question for the position lays out the page if something has changed, so it is asked before a batch and after it, but not within; the styles of a node were written again with each of its properties; and all of the rows that go were measured for the focus.

**Measured on Windows** Server 2025 on GitHub's machines, which have no graphics card, with `cargo test --release -p nativane-win32 --test win32 -- --ignored --nocapture times_of_a_list` ([list_times.rs](../../crates/nativane-win32/tests/win32/list_times.rs)): the same rows, 18 pixels high, so that 40 are in view on that screen. A turn is one with all controls that it makes and destroys, a move what the wheel or the bar does before it, a picture all that is drawn at once. The median of 15 runs and the longest, in ms. Opening takes 74 ms with 25 rows in view and 86 with 40. The process has 178 and 338 windows then. While the List is scrolled it has at most 200 rows, so 800 windows, and for a moment as many more that wait to be destroyed; this is computed from the margin of the core, not counted.

| | 25 in view: move | Turns | Longest turn | Picture | 40 in view: move | Turns | Longest turn | Picture |
|---|---|---|---|---|---|---|---|---|
| a step of the wheel by three lines | 1.1, 1.3 | 1, two in 15 | 8.9 | 0.9, 1.4 | 1.2, 1.8 | 2, one in 15 | 9.0 | 0.8, 1.5 |
| Page Down | 4.0, 4.9 | 2 | 9.8, 14 | 6.5, 9.6 | 6.1, 7.0 | 3 | 9.9, 11 | 10, 15 |
| sorting | | 4 | 11, 12 | 4.0, 4.8 | | 5 | 11, 12 | 4.0, 5.2 |
| the bar to another place | 0.7, 0.9 | 5 | 11, 15 | 4.1, 5.6 | 1.0, 1.2 | 8 | 11, 13 | 3.9, 4.8 |

GitHub's machines differ: on another one all took twice as long, so a turn 20 ms and Page Down more than a picture. There the first version had turns of 45 ms, and what made it faster is in [ADR 0017](../adr/0017-win32-backend.md#list). No row was empty with the wheel at 1 or 3 steps every 16 ms, nor with Page Down four times a second; at 25 times a second 21 of 40 pages were painted with an empty row with 40 in view, and none with 25. With 10 steps of the wheel every 16 ms, a jump and the bar, the rows are empty for a picture or more, as with GTK4.

**What a store would give on Windows:** of 0.54 ms that a row of three controls takes, 0.31 are for making its four windows and 0.07 for destroying them. So a store would save up to two thirds of a turn, more than with GTK4, but a theme, a font, a subclass and the state of each control would have to be as new.

**Measured on macOS** 27.3, on a MacBook Pro with an M2 and a load of 6 on its 8 processors from other work, with `NATIVANE_MEASURE=1 cargo test --release -p nativane-appkit --test appkit -- times_of_a_list` ([list_times.rs](../../crates/nativane-appkit/tests/appkit/list_times.rs)): the same rows, 24 points high, 40 in view. The columns are those of Windows; the picture is what AppKit does to lay out and draw all that is new, without what the window server does. Opening takes 460 to 570 ms with the first window of the process.

| | Move | Turns | Longest turn | Picture |
|---|---|---|---|---|
| a step of the wheel by three rows | 0.1, 0.7 | 2, two in 15 | 17 | 0.7, 25 |
| Page Down | 0.4, 0.9 | 3 | 17, 20 | 24, 52 |
| sorting | | 5 | 12, 17 | 24, 29 |
| the bar to another place | 1.1, 1.4 | 8 | 17, 19 | 23, 28 |

So a turn is at the 16 ms, and not below on a busy Mac. The first version had turns of 31 to 48 ms; what made it faster is in [ADR 0018](../adr/0018-appkit-backend.md#list). **The picture takes longer than the turn:** macOS 27 draws each button and check box with SwiftUI, 0.4 to 0.5 ms for a new one, whoever makes it. As the rows of the margin are drawn before they come into view, a step of the wheel and a page show nothing empty, but the wheel stops for about 40 ms once in seven steps. Rows that are hidden in the margin did not change that, as AppKit lays them out all the same. To put the rows of the margin into the window a few at a time, between two pictures, would spread it; that is not built. No row was empty with the wheel at 1 or 3 steps every 16 ms, though the second needs 26 ms a step, nor with Page Down four times a second. With 10 steps every 16 ms, Page Down 25 times a second, a jump and the bar they are.

**What a store would give on macOS:** a new check box is 0.1 ms to make, 0.14 to measure, 0.05 to put into the window and as much to take out, and 0.4 to 0.5 to draw first. A store would save what is made and part of what is drawn, so more than elsewhere.

**A store of unused controls is not built.** It would save making and destroying, but not measuring with the new text, so a third of what a control costs at most, and the rows of a jump would still be empty for one picture or two. For that each backend would have to put every property, handler and state of a control back to what it was when it was new. It can still come without a change of the API.

**Measured in slice 12** in Python 3.14, without a screen, with [scripts/measure/records.py](../../scripts/measure/records.py) on the same machine while other work ran, next to Rust in the same minute. The median of 15 runs with 100,000 records, in ms. "Busy" is Python next to a second thread that computes all the time.

| | Rust | Python | Python, busy | Longest, busy |
|---|---|---|---|---|
| opening | 14 | 28 | 74 | 121 |
| one changed record | 0.004 | 0.04 | 0.04 | 0.3 |
| a new record at the front | 0.9 | 0.25 | 0.3 | 9 |
| scrolling by three rows | < 0.001 | 0.04 | 0.04 | 24 |
| scrolling to another place | 0.04 | 0.3 | 0.3 | 9 |
| selecting all | 6 | 91 | 174 | 255 |
| selecting one after all | 4 | 5 | 15 | 21 |
| sorting by a number | 20 | 78 | 144 | 240 |
| sorting by a text | 50 | 108 | 180 | 322 |
| sorting by a number, all selected | 43 | 200 | 279 | 467 |
| sorting by a text, all selected | 62 | 261 | 336 | 487 |

So in Python too, opening is far below half a second, and what touches one record or scrolls far below a picture. A turn needs the global interpreter lock once for the texts and once for the keys of a range, and only now and then waits for the other thread. What touches all 100,000 takes several pictures: a sort 0.1 s, which Python itself needs, and all selected 0.1 s, for 100,000 keys that go to the library and come back as `str`. The places of the keys are only looked for when somebody asks for one, so a new record at the front is no more work than moving two lists.

**Measured for the List in the bindings:** a jump in Python 3.14, without a screen, with [scripts/measure/list.py](../../scripts/measure/list.py), next to Rust with [list.rs](../../scripts/measure/list.rs) on the same machine in the same minutes, while other work ran (a load of 8 on 4 processors). 100,000 records and rows of a check box, a Label and a Button, four nodes with their Row. Three runs of 15 jumps each; the table has the lowest and the highest of the three medians, in ms.

| a jump | Rust | Python |
|---|---|---|
| 15 in view, 45 rows built: all there | 2.1 to 5.5 | 7.0 to 13 |
| 40 in view, 120 rows built: the longest turn | 1.7 to 6.0 | 4.5 to 5.9 |
| 40 in view, 120 rows built: all there | 8 to 16 | 21 to 27 |

So a row costs about 0.1 ms more in Python. A turn builds 64 nodes, 16 such rows, in either language, and with the 6 to 8 ms that GTK4 adds for its controls the median of the longest turn stays below 16 ms.

## 12. Left out

| | Why |
|---|---|
| Notifications | need packaging (question 4) |
| Menus, file dialogs on the web | question 3 |
| Table with cells that can be edited, check boxes or images in cells, tree table | large on each platform; a List or a Dialog does it for now |
| Drag and drop, also of rows and files | a topic of its own, with a contract for data |
| Finding a row of a Table by typing its first letters | needs the texts of all rows |
| Selection in a List, rows of different heights | can be added without a change of what is there |
| ScrollView on both axes, vertical Slider, Tabs that close | rarely needed; each can be added |
| Icons in Button, MenuItem and Tab | need an answer to where icons come from on each platform |
| Tray icon, "Open recent", recent files | belong to an installed application |

## 13. What is not verified

Checked in the documentation of the platforms are the statements with a link. No code was run for this proposal, except for the comparison of grids in section 3. Open are:

- **GTK:** how the backend learns which rows of a `GtkColumnView` are in view, as no function tells it; the scroll position should do, as all rows are equally high; which controls a user without a portal gets for file dialogs.
- **Win32:** dark mode of the tab control, list view, trackbar, combo box and menu bar: nothing documented was found. (`TaskDialogIndirect` was tried for the Message and not taken: ADR 0017.)
- **AppKit:** whether an `NSPopUpButton` can show that nothing is chosen; how the arrow keys move an `NSSlider` with steps. (`NSAlert` was tried for the Message and not taken: ADR 0018.)
- **macOS and the clipboard:** in which version the question to the user becomes the rule. Reports differ, and the documentation of Apple does not say. The application goes on while it is open, whichever that is.
- **macOS and notifications:** that a program without a bundle crashes is from Apple's developer forum, not from the documentation.
- **Web:** the largest height of an element is from measurements of others; the Table stays below half of the least one. WebKit was not tried with the Table, as it does not run on the machine of the checks. Which shortcuts a browser keeps for itself differs and was not looked up.
- **Speed:** how long it takes to make the controls of a row. All numbers about it are for the slices to find.
- **Screen readers** were not tried, as before. So it is open which place VoiceOver says for an option of a RadioGroup: the backend sets none, and it should follow from the buttons, which are the children of the group.
