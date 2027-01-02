# A document

<!-- summary: A text editor with menus and dialogs for files, which does not lose changes. -->

At the end you have a small text editor. It has a File menu with New, Open, Save and Quit, each with its usual keys. The title shows the name of the file and whether there are changes. Before changes are lost, the program asks.

<!-- picture: guide_document main -->

The program is `guide_document`. It is in [docs/guides/document](document) in Rust, C++, Python, Go, TypeScript and C#. All six do the same and use the same ids. If you have not used Nativane yet, read [A form](form.md) first: it explains states and ids.

## 1. What the program knows

A document editor has to remember three things: the text, the path of its file, and whether the text has changes that are not saved. Each is a state. The path is empty until the document has a file.

The handlers of the menu all need these states and the window. So they are kept together, and each handler gets all of them.

<!-- code: document -->

**Rust**

```rust
/// What the application knows. `Copy`, so every handler can have it.
#[derive(Clone, Copy)]
struct Document {
    ui: Ui,
    window: Window,
    text: State<String>,
    /// The path of the file, or empty before there is one.
    path: State<String>,
    is_changed: State<bool>,
}
```

**C++**

```cpp
// What the application knows. It is copied into every handler: all of it are
// small handles.
struct document {
    nativane::ui ui;
    nativane::window window;
    nativane::state<std::string> text;
    // The path of the file, or empty before there is one.
    nativane::state<std::string> path;
    nativane::state<bool> is_changed;
```

**Python**

```python
class Document:
    """What the application knows, and what it can do with it."""

    def __init__(self, ui: Ui) -> None:
        self.ui = ui
        self.window = ui.window().id("main").width(480).height(320)
        self.text = ui.state("")
        # The path of the file, or empty before there is one.
        self.path = ui.state("")
        self.is_changed = ui.state(False)
```

**Go**

```go
// document is what the application knows.
type document struct {
	ui     nativane.UI
	window nativane.Window
	text   *nativane.State[string]
	// The path of the file, or empty before there is one.
	path      *nativane.State[string]
	isChanged *nativane.State[bool]
}
```

**TypeScript**

```ts
/** What the application knows, and what it can do with it. */
class Document {
  readonly ui: Ui;
  readonly window: Window;
  readonly text: State<string>;
  /** The path of the file, or empty before there is one. */
  readonly path: State<string>;
  readonly isChanged: State<boolean>;

  constructor(ui: Ui) {
    this.ui = ui;
    this.window = ui.window().id("main").width(480).height(320);
    this.text = ui.state("");
    this.path = ui.state("");
    this.isChanged = ui.state(false);
  }
```

**C#**

```csharp
// What the application knows, and what it can do with it.
internal sealed class Document(Ui ui)
{
    internal Window Window { get; } = ui.Window().Id("main").Width(480).Height(320);

    internal State<string> Text { get; } = ui.State("");

    // The path of the file, or empty before there is one.
    internal State<string> Path { get; } = ui.State("");

    internal State<bool> IsChanged { get; } = ui.State(false);
```

<!-- end code -->

## 2. The text and the title

A `TextArea` is a text field with several lines. It scrolls by itself. It follows the state of the text, and each change sets the state and marks the document as changed. Setting the state from your program does not count as a change of the user.

The title is computed from the path and the mark. Nobody has to set it when a file is opened or saved.

<!-- code: window -->

**Rust**

```rust
let text = ui
    .text_area()
    .id("text")
    .accessible_label("Text")
    .grow(1)
    .value(doc.text)
    .on_change(move |text| {
        doc.text.set(text);
        doc.is_changed.set(true);
    })
    .focus();
let title = doc.path.combine(&doc.is_changed, |path, is_changed| {
    let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
    let name = if name.is_empty() { "Untitled" } else { name };
    let mark = if *is_changed { " (changed)" } else { "" };
    format!("{name}{mark}")
});
let content = ui.column().padding(8).align(Align::Stretch).child(text);
doc.window.title(title).child(content);
```

**C++**

```cpp
auto text = ui.text_area()
                .id("text")
                .accessible_label("Text")
                .grow(1)
                .value(doc.text)
                .on_change([=](const std::string& content) {
                    doc.text.set(content);
                    doc.is_changed.set(true);
                })
                .focus();
auto title = doc.path.combine(doc.is_changed, [](const std::string& path, bool is_changed) {
    auto name = path.substr(path.find_last_of("/\\") + 1);
    if (name.empty())
        name = "Untitled";
    return is_changed ? name + " (changed)" : name;
});
auto content = ui.column().padding(8).align(nativane::align::stretch).child(text);
doc.window.title(title).child(content);
```

**Python**

```python
def change(text: str) -> None:
    doc.text.set(text)
    doc.is_changed.set(True)

text = (
    ui.text_area()
    .id("text")
    .accessible_label("Text")
    .grow(1)
    .value(doc.text)
    .on_change(change)
    .focus()
)

def title(path: str, is_changed: bool) -> str:
    mark = " (changed)" if is_changed else ""
    return (Path(path).name or "Untitled") + mark

content = ui.column().padding(8).align(Align.STRETCH).child(text)
doc.window.title(doc.path.combine(doc.is_changed, title)).child(content)
```

**Go**

```go
text := ui.TextArea().ID("text").AccessibleLabel("Text").Grow(1).
	BindValue(doc.text).
	OnChange(func(text string) {
		doc.text.Set(text)
		doc.isChanged.Set(true)
	}).
	Focus()
title := nativane.Combine(doc.path, doc.isChanged, func(path string, isChanged bool) string {
	name := "Untitled"
	if path != "" {
		name = filepath.Base(path)
	}
	if isChanged {
		name += " (changed)"
	}
	return name
})
content := ui.Column().Padding(8).Align(nativane.AlignStretch).Child(text)
doc.window.BindTitle(title).Child(content)
```

**TypeScript**

```ts
const change = (text: string) => {
  doc.text.set(text);
  doc.isChanged.set(true);
};

const text = ui.textArea()
  .id("text")
  .accessibleLabel("Text")
  .grow(1)
  .value(doc.text)
  .onChange(change)
  .focus();

const title = (path: string, isChanged: boolean) =>
  (basename(path) || "Untitled") + (isChanged ? " (changed)" : "");

const content = ui.column().padding(8).align("stretch").child(text);
doc.window.title(doc.path.combine(doc.isChanged, title)).child(content);
```

**C#**

```csharp
var text = ui.TextArea().Id("text").AccessibleLabel("Text").Grow(1).Value(doc.Text)
    .OnChange(text =>
    {
        doc.Text.Value = text;
        doc.IsChanged.Value = true;
    })
    .Focus();
var title = doc.Path.Combine(doc.IsChanged, (path, isChanged) =>
    (path == "" ? "Untitled" : Path.GetFileName(path)) + (isChanged ? " (changed)" : ""));
doc.Window.Title(title).Child(ui.Column().Padding(8).Align(Align.Stretch).Child(text));
```

<!-- end code -->

## 3. The menu

A `Menu` that is a child of a window is in its menu bar. Each `MenuItem` has a text and, if you like, a shortcut such as `Ctrl+S`. Nativane uses the Command key for `Ctrl` on macOS.

An item with the role "quit" gets the text and the keys that the platform has for it. It needs no handler: it asks each window to close.

<!-- code: menu -->

**Rust**

```rust
let item = |id, text, keys| ui.menu_item().id(id).text(text).shortcut(keys);
let menu = ui
    .menu()
    .text("File")
    .child(item("menu-new", "New", "Ctrl+N").on_click(move || doc.leave(Document::clear)))
    .child(item("menu-open", "Open…", "Ctrl+O").on_click(move || doc.leave(Document::open)))
    .child(item("menu-save", "Save", "Ctrl+S").on_click(move || doc.save(|_| {})))
    .child(ui.separator())
    .child(ui.menu_item().id("menu-quit").role(MenuRole::Quit));
doc.window.child(menu);
```

**C++**

```cpp
auto item = [=](const char* id, const char* label, const char* keys, next then) {
    return ui.menu_item().id(id).text(label).shortcut(keys).on_click(then);
};
doc.window.child(
    ui.menu()
        .text("File")
        .child(item("menu-new", "New", "Ctrl+N",
            [=] { doc.leave([=] { doc.clear(); }); }))
        .child(item("menu-open", "Open…", "Ctrl+O",
            [=] { doc.leave([=] { doc.open(); }); }))
        .child(item("menu-save", "Save", "Ctrl+S", [=] { doc.save(); }))
        .child(ui.separator())
        .child(ui.menu_item().id("menu-quit").role(nativane::menu_role::quit)));
```

**Python**

```python
def item(id: str, text: str, keys: str, then: Callable[[], object]) -> MenuItem:
    return ui.menu_item().id(id).text(text).shortcut(keys).on_click(then)

doc.window.child(
    ui.menu()
    .text("File")
    .child(item("menu-new", "New", "Ctrl+N", lambda: doc.leave(doc.clear)))
    .child(item("menu-open", "Open…", "Ctrl+O", lambda: doc.leave(doc.open)))
    .child(item("menu-save", "Save", "Ctrl+S", doc.save))
    .child(ui.separator())
    .child(ui.menu_item().id("menu-quit").role(MenuRole.QUIT))
)
```

**Go**

```go
item := func(id, text, keys string, then func()) nativane.MenuItem {
	return ui.MenuItem().ID(id).Text(text).Shortcut(keys).OnClick(then)
}
doc.window.Child(ui.Menu().Text("File").Children(
	item("menu-new", "New", "Ctrl+N", func() { doc.leave(doc.clear) }),
	item("menu-open", "Open…", "Ctrl+O", func() { doc.leave(doc.open) }),
	item("menu-save", "Save", "Ctrl+S", func() { doc.save(func() {}) }),
	ui.Separator(),
	ui.MenuItem().ID("menu-quit").Role(nativane.MenuRoleQuit),
))
```

**TypeScript**

```ts
const item = (id: string, text: string, keys: string, then: () => void): MenuItem =>
  ui.menuItem().id(id).text(text).shortcut(keys).onClick(then);

doc.window.child(
  ui.menu()
    .text("File")
    .child(item("menu-new", "New", "Ctrl+N", () => doc.leave(() => doc.clear())))
    .child(item("menu-open", "Open…", "Ctrl+O", () => doc.leave(() => doc.open())))
    .child(item("menu-save", "Save", "Ctrl+S", () => doc.save()))
    .child(ui.separator())
    .child(ui.menuItem().id("menu-quit").role("quit")),
);
```

**C#**

```csharp
doc.Window.Child(
    ui.Menu().Text("File").Children(
        Item("menu-new", "New", "Ctrl+N", () => doc.Leave(doc.Clear)),
        Item("menu-open", "Open…", "Ctrl+O", () => doc.Leave(doc.Open)),
        Item("menu-save", "Save", "Ctrl+S", () => doc.Save()),
        ui.Separator(),
        ui.MenuItem().Id("menu-quit").Role(MenuRole.Quit)));

MenuItem Item(string id, string text, string keys, Action then) =>
    ui.MenuItem().Id(id).Text(text).Shortcut(keys).OnClick(then);
```

<!-- end code -->

## 4. Do not lose changes

"New", "Open" and closing the window all throw the text away. So they go through one function. It gets what should happen next. Without changes, that happens at once. With changes, a `Message` asks first: "Save", "Don't save" or "Cancel". Enter chooses "Save", and Escape chooses "Cancel".

A message does not wait. `open` returns at once, and the program goes on. What follows the answer is in the handlers. "Cancel" has no handler, so all stays as it is.

<!-- code: leave -->

**Rust**

```rust
/// Asks what to do with changes, if there are any, and then goes on.
fn leave(self, then: fn(Document)) {
    if !self.is_changed.get() {
        return then(self);
    }
    self.ui
        .message()
        .id("unsaved")
        .title("Save the changes?")
        .text("They are lost otherwise.")
        .confirm("Save")
        .on_confirm(move || self.save(then))
        .reject("Don't save")
        .on_reject(move || then(self))
        .cancel("Cancel")
        .open(self.window);
}

fn close(self) {
    self.window.close();
}

fn clear(self) {
    self.show(String::new(), String::new());
}
```

**C++**

```cpp
// Asks what to do with changes, if there are any, and then goes on.
void leave(next then) const
{
    if (!is_changed.get())
        return then();
    ui.message()
        .id("unsaved")
        .title("Save the changes?")
        .text("They are lost otherwise.")
        .confirm("Save")
        .on_confirm([doc = *this, then] { doc.save(then); })
        .reject("Don't save")
        .on_reject(then)
        .cancel("Cancel")
        .open(window);
}

void clear() const { show("", ""); }
```

**Python**

```python
def leave(self, then: Callable[[], object]) -> None:
    """Asks what to do with changes, if there are any, and then goes on."""
    if not self.is_changed.get():
        then()
        return
    (
        self.ui.message()
        .id("unsaved")
        .title("Save the changes?")
        .text("They are lost otherwise.")
        .confirm("Save")
        .on_confirm(lambda: self.save(then))
        .reject("Don't save")
        .on_reject(then)
        .cancel("Cancel")
        .open(self.window)
    )

def clear(self) -> None:
    self.show("", "")
```

**Go**

```go
// leave asks what to do with changes, if there are any, and then goes on.
func (d *document) leave(then func()) {
	if !d.isChanged.Get() {
		then()
		return
	}
	d.ui.Message().ID("unsaved").Title("Save the changes?").Text("They are lost otherwise.").
		Confirm("Save").OnConfirm(func() { d.save(then) }).
		Reject("Don't save").OnReject(then).
		Cancel("Cancel").
		Open(d.window)
}

func (d *document) clear() { d.show("", "") }
```

**TypeScript**

```ts
/** Asks what to do with changes, if there are any, and then goes on. */
leave(then: () => void): void {
  if (!this.isChanged.get()) {
    then();
    return;
  }
  this.ui.message()
    .id("unsaved")
    .title("Save the changes?")
    .text("They are lost otherwise.")
    .confirm("Save")
    .onConfirm(() => this.save(then))
    .reject("Don't save")
    .onReject(then)
    .cancel("Cancel")
    .open(this.window);
}

clear(): void {
  this.show("", "");
}
```

**C#**

```csharp
// Asks what to do with changes, if there are any, and then goes on.
internal void Leave(Action then)
{
    if (!IsChanged.Value)
    {
        then();
        return;
    }
    ui.Message().Id("unsaved").Title("Save the changes?").Text("They are lost otherwise.")
        .Confirm("Save").OnConfirm(() => Save(then))
        .Reject("Don't save").OnReject(then)
        .Cancel("Cancel")
        .Open(Window);
}

internal void Clear() => Show("", "");
```

<!-- end code -->

A window with a handler for `close_requested` stays open until the program closes it. `close` closes it without asking again. "Quit" runs the same handler.

<!-- code: close -->

**Rust**

```rust
// The button of the window and "Quit" both ask here.
doc.window
    .on_close_requested(move || doc.leave(Document::close));
```

**C++**

```cpp
// The button of the window and "Quit" both ask here.
doc.window.on_close_requested([=] { doc.leave([=] { doc.window.close(); }); });
```

**Python**

```python
# The button of the window and "Quit" both ask here.
doc.window.on_close_requested(lambda: doc.leave(doc.window.close))
```

**Go**

```go
// The button of the window and "Quit" both ask here.
doc.window.OnCloseRequested(func() { doc.leave(doc.window.Close) })
```

**TypeScript**

```ts
// The button of the window and "Quit" both ask here.
doc.window.onCloseRequested(() => doc.leave(() => doc.window.close()));
```

**C#**

```csharp
// The button of the window and "Quit" both ask here.
doc.Window.OnCloseRequested(() => doc.Leave(() => doc.Window.Close()));
```

<!-- end code -->

## 5. Save

Without a path, the program first asks for one with the dialog of the platform. The dialog asks before it replaces a file, so you do not ask again. What should happen next runs only after the file is written. If the user cancels the dialog, or writing fails, the text stays.

<!-- code: save -->

**Rust**

```rust
fn save(self, then: fn(Document)) {
    let path = self.path.get();
    if !path.is_empty() {
        return self.write(path, then);
    }
    self.ui
        .save_dialog()
        .id("save-dialog")
        .file_name("note.txt")
        .extensions(["txt"])
        .on_confirm(move |path| self.write(path, then))
        .open(self.window);
}

fn write(self, path: String, then: fn(Document)) {
    match std::fs::write(&path, self.text.get()) {
        Ok(()) => {
            self.path.set(path);
            self.is_changed.set(false);
            then(self);
        }
        Err(error) => self.tell("Cannot save the file", &error.to_string()),
    }
}
```

**C++**

```cpp
void save(next then = [] {}) const
{
    if (!path.get().empty())
        return write(path.get(), then);
    ui.save_dialog()
        .id("save-dialog")
        .file_name("note.txt")
        .extensions({"txt"})
        .on_confirm([doc = *this, then](const std::string& to) { doc.write(to, then); })
        .open(window);
}

void write(const std::string& to, const next& then) const
{
    std::ofstream file(to_path(to), std::ios::binary);
    file << text.get();
    file.close();
    if (!file)
        return tell("Cannot save the file", to);
    path.set(to);
    is_changed.set(false);
    then();
}
```

**Python**

```python
def save(self, then: Callable[[], object] = lambda: None) -> None:
    if self.path.get():
        self.write(self.path.get(), then)
        return
    (
        self.ui.save_dialog()
        .id("save-dialog")
        .file_name("note.txt")
        .extensions(["txt"])
        .on_confirm(lambda path: self.write(path, then))
        .open(self.window)
    )

def write(self, path: str, then: Callable[[], object]) -> None:
    try:
        # Not the line ends of the platform, but those of the text.
        Path(path).write_text(self.text.get(), encoding="utf-8", newline="")
    except OSError as error:
        self.tell("Cannot save the file", str(error))
        return
    self.path.set(path)
    self.is_changed.set(False)
    then()
```

**Go**

```go
func (d *document) save(then func()) {
	if path := d.path.Get(); path != "" {
		d.write(path, then)
		return
	}
	d.ui.SaveDialog().ID("save-dialog").FileName("note.txt").Extensions("txt").
		OnConfirm(func(path string) { d.write(path, then) }).
		Open(d.window)
}

func (d *document) write(path string, then func()) {
	if err := os.WriteFile(path, []byte(d.text.Get()), 0o644); err != nil {
		d.tell("Cannot save the file", err.Error())
		return
	}
	d.path.Set(path)
	d.isChanged.Set(false)
	then()
}
```

**TypeScript**

```ts
save(then: () => void = () => {}): void {
  if (this.path.get() !== "") {
    this.write(this.path.get(), then);
    return;
  }
  this.ui.saveDialog()
    .id("save-dialog")
    .fileName("note.txt")
    .extensions(["txt"])
    .onConfirm((path) => this.write(path, then))
    .open(this.window);
}

write(path: string, then: () => void): void {
  try {
    writeFileSync(path, this.text.get());
  } catch (error) {
    this.tell("Cannot save the file", String(error));
    return;
  }
  this.path.set(path);
  this.isChanged.set(false);
  then();
}
```

**C#**

```csharp
internal void Save(Action? then = null)
{
    if (Path.Value != "")
    {
        Write(Path.Value, then);
        return;
    }
    ui.SaveDialog().Id("save-dialog").FileName("note.txt").Extensions("txt")
        .OnConfirm(path => Write(path, then))
        .Open(Window);
}

private void Write(string path, Action? then)
{
    try
    {
        File.WriteAllText(path, Text.Value);
    }
    catch (Exception e) when (e is IOException or UnauthorizedAccessException)
    {
        Tell("Cannot save the file", e.Message);
        return;
    }
    Path.Value = path;
    IsChanged.Value = false;
    then?.Invoke();
}
```

<!-- end code -->

## 6. Open

The dialog gives you the path. Reading the file is up to your program. After that the program sets the text and the path, and the document has no changes.

<!-- code: open -->

**Rust**

```rust
fn open(self) {
    self.ui
        .open_dialog()
        .id("open-dialog")
        .extensions(["txt"])
        .on_confirm(move |paths| paths.into_iter().for_each(|path| self.read(path)))
        .open(self.window);
}

fn read(self, path: String) {
    match std::fs::read_to_string(&path) {
        Ok(text) => self.show(text, path),
        Err(error) => self.tell("Cannot open the file", &error.to_string()),
    }
}

fn show(self, text: String, path: String) {
    self.text.set(text);
    self.path.set(path);
    self.is_changed.set(false);
}

fn tell(self, title: &str, text: &str) {
    let message = self.ui.message().id("error").title(title).text(text);
    message.open(self.window);
}
```

**C++**

```cpp
void open() const
{
    ui.open_dialog()
        .id("open-dialog")
        .extensions({"txt"})
        .on_confirm([doc = *this](const std::vector<std::string>& paths) {
            doc.read(paths.front());
        })
        .open(window);
}

void read(const std::string& from) const
{
    std::ifstream file(to_path(from), std::ios::binary);
    if (!file)
        return tell("Cannot open the file", from);
    std::istreambuf_iterator<char> begin(file), end;
    show(std::string(begin, end), from);
}

void show(const std::string& content, const std::string& from) const
{
    text.set(content);
    path.set(from);
    is_changed.set(false);
}

void tell(const char* title, const std::string& about) const
{
    ui.message().id("error").title(title).text(about).open(window);
}
```

**Python**

```python
def open(self) -> None:
    (
        self.ui.open_dialog()
        .id("open-dialog")
        .extensions(["txt"])
        .on_confirm(lambda paths: self.read(paths[0]))
        .open(self.window)
    )

def read(self, path: str) -> None:
    try:
        text = Path(path).read_text(encoding="utf-8")
    except (OSError, UnicodeError) as error:
        self.tell("Cannot open the file", str(error))
        return
    self.show(text, path)

def show(self, text: str, path: str) -> None:
    self.text.set(text)
    self.path.set(path)
    self.is_changed.set(False)

def tell(self, title: str, text: str) -> None:
    self.ui.message().id("error").title(title).text(text).open(self.window)
```

**Go**

```go
func (d *document) open() {
	d.ui.OpenDialog().ID("open-dialog").Extensions("txt").
		OnConfirm(func(paths []string) { d.read(paths[0]) }).
		Open(d.window)
}

func (d *document) read(path string) {
	text, err := os.ReadFile(path)
	if err != nil {
		d.tell("Cannot open the file", err.Error())
		return
	}
	d.show(string(text), path)
}

func (d *document) show(text, path string) {
	d.text.Set(text)
	d.path.Set(path)
	d.isChanged.Set(false)
}

func (d *document) tell(title, text string) {
	d.ui.Message().ID("error").Title(title).Text(text).Open(d.window)
}
```

**TypeScript**

```ts
open(): void {
  this.ui.openDialog()
    .id("open-dialog")
    .extensions(["txt"])
    .onConfirm((paths) => this.read(paths[0]!))
    .open(this.window);
}

read(path: string): void {
  let text: string;
  try {
    // Throws for bytes that are no UTF-8, and keeps a byte order mark.
    const decoder = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
    text = decoder.decode(readFileSync(path));
  } catch (error) {
    this.tell("Cannot open the file", String(error));
    return;
  }
  this.show(text, path);
}

show(text: string, path: string): void {
  this.text.set(text);
  this.path.set(path);
  this.isChanged.set(false);
}

tell(title: string, text: string): void {
  this.ui.message().id("error").title(title).text(text).open(this.window);
}
```

**C#**

```csharp
// Refuses a file that is no text, which would be damaged when it is saved.
private static readonly UTF8Encoding Utf8 = new(false, throwOnInvalidBytes: true);

internal void Open() =>
    ui.OpenDialog().Id("open-dialog").Extensions("txt")
        .OnConfirm(paths => Read(paths[0]))
        .Open(Window);

private void Read(string path)
{
    try
    {
        Show(Utf8.GetString(File.ReadAllBytes(path)), path);
    }
    catch (Exception e) when (
        e is IOException or UnauthorizedAccessException or DecoderFallbackException)
    {
        Tell("Cannot open the file", e.Message);
    }
}

private void Show(string text, string path)
{
    Text.Value = text;
    Path.Value = path;
    IsChanged.Value = false;
}

private void Tell(string title, string text) =>
    ui.Message().Id("error").Title(title).Text(text).Open(Window);
```

<!-- end code -->

## The whole program

<!-- code -->

**Rust**

```rust
//! The program of the guide "A document": a small text editor.

use nativane::{Align, App, MenuRole, RunError, State, Ui, Window};

/// What the application knows. `Copy`, so every handler can have it.
#[derive(Clone, Copy)]
struct Document {
    ui: Ui,
    window: Window,
    text: State<String>,
    /// The path of the file, or empty before there is one.
    path: State<String>,
    is_changed: State<bool>,
}

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.GuideDocument").run(build)
}

fn build(ui: Ui) {
    let doc = Document {
        ui,
        window: ui.window().id("main").width(480).height(320),
        text: ui.state(String::new()),
        path: ui.state(String::new()),
        is_changed: ui.state(false),
    };

    let text = ui
        .text_area()
        .id("text")
        .accessible_label("Text")
        .grow(1)
        .value(doc.text)
        .on_change(move |text| {
            doc.text.set(text);
            doc.is_changed.set(true);
        })
        .focus();
    let title = doc.path.combine(&doc.is_changed, |path, is_changed| {
        let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
        let name = if name.is_empty() { "Untitled" } else { name };
        let mark = if *is_changed { " (changed)" } else { "" };
        format!("{name}{mark}")
    });
    let content = ui.column().padding(8).align(Align::Stretch).child(text);
    doc.window.title(title).child(content);

    let item = |id, text, keys| ui.menu_item().id(id).text(text).shortcut(keys);
    let menu = ui
        .menu()
        .text("File")
        .child(item("menu-new", "New", "Ctrl+N").on_click(move || doc.leave(Document::clear)))
        .child(item("menu-open", "Open…", "Ctrl+O").on_click(move || doc.leave(Document::open)))
        .child(item("menu-save", "Save", "Ctrl+S").on_click(move || doc.save(|_| {})))
        .child(ui.separator())
        .child(ui.menu_item().id("menu-quit").role(MenuRole::Quit));
    doc.window.child(menu);

    // The button of the window and "Quit" both ask here.
    doc.window
        .on_close_requested(move || doc.leave(Document::close));
}

impl Document {
    /// Asks what to do with changes, if there are any, and then goes on.
    fn leave(self, then: fn(Document)) {
        if !self.is_changed.get() {
            return then(self);
        }
        self.ui
            .message()
            .id("unsaved")
            .title("Save the changes?")
            .text("They are lost otherwise.")
            .confirm("Save")
            .on_confirm(move || self.save(then))
            .reject("Don't save")
            .on_reject(move || then(self))
            .cancel("Cancel")
            .open(self.window);
    }

    fn close(self) {
        self.window.close();
    }

    fn clear(self) {
        self.show(String::new(), String::new());
    }

    fn save(self, then: fn(Document)) {
        let path = self.path.get();
        if !path.is_empty() {
            return self.write(path, then);
        }
        self.ui
            .save_dialog()
            .id("save-dialog")
            .file_name("note.txt")
            .extensions(["txt"])
            .on_confirm(move |path| self.write(path, then))
            .open(self.window);
    }

    fn write(self, path: String, then: fn(Document)) {
        match std::fs::write(&path, self.text.get()) {
            Ok(()) => {
                self.path.set(path);
                self.is_changed.set(false);
                then(self);
            }
            Err(error) => self.tell("Cannot save the file", &error.to_string()),
        }
    }

    fn open(self) {
        self.ui
            .open_dialog()
            .id("open-dialog")
            .extensions(["txt"])
            .on_confirm(move |paths| paths.into_iter().for_each(|path| self.read(path)))
            .open(self.window);
    }

    fn read(self, path: String) {
        match std::fs::read_to_string(&path) {
            Ok(text) => self.show(text, path),
            Err(error) => self.tell("Cannot open the file", &error.to_string()),
        }
    }

    fn show(self, text: String, path: String) {
        self.text.set(text);
        self.path.set(path);
        self.is_changed.set(false);
    }

    fn tell(self, title: &str, text: &str) {
        let message = self.ui.message().id("error").title(title).text(text);
        message.open(self.window);
    }
}
```

**C++**

```cpp
// The program of the guide "A document": a small text editor.

#include <nativane.hpp>

#include <filesystem>
#include <fstream>
#include <functional>
#include <iterator>
#include <string>
#include <vector>

namespace {

using next = std::function<void()>;

// Nativane has paths in UTF-8, which std::filesystem has to be told.
std::filesystem::path to_path(const std::string& path)
{
    return std::u8string(path.begin(), path.end());
}

// What the application knows. It is copied into every handler: all of it are
// small handles.
struct document {
    nativane::ui ui;
    nativane::window window;
    nativane::state<std::string> text;
    // The path of the file, or empty before there is one.
    nativane::state<std::string> path;
    nativane::state<bool> is_changed;

    // Asks what to do with changes, if there are any, and then goes on.
    void leave(next then) const
    {
        if (!is_changed.get())
            return then();
        ui.message()
            .id("unsaved")
            .title("Save the changes?")
            .text("They are lost otherwise.")
            .confirm("Save")
            .on_confirm([doc = *this, then] { doc.save(then); })
            .reject("Don't save")
            .on_reject(then)
            .cancel("Cancel")
            .open(window);
    }

    void clear() const { show("", ""); }

    void save(next then = [] {}) const
    {
        if (!path.get().empty())
            return write(path.get(), then);
        ui.save_dialog()
            .id("save-dialog")
            .file_name("note.txt")
            .extensions({"txt"})
            .on_confirm([doc = *this, then](const std::string& to) { doc.write(to, then); })
            .open(window);
    }

    void write(const std::string& to, const next& then) const
    {
        std::ofstream file(to_path(to), std::ios::binary);
        file << text.get();
        file.close();
        if (!file)
            return tell("Cannot save the file", to);
        path.set(to);
        is_changed.set(false);
        then();
    }

    void open() const
    {
        ui.open_dialog()
            .id("open-dialog")
            .extensions({"txt"})
            .on_confirm([doc = *this](const std::vector<std::string>& paths) {
                doc.read(paths.front());
            })
            .open(window);
    }

    void read(const std::string& from) const
    {
        std::ifstream file(to_path(from), std::ios::binary);
        if (!file)
            return tell("Cannot open the file", from);
        std::istreambuf_iterator<char> begin(file), end;
        show(std::string(begin, end), from);
    }

    void show(const std::string& content, const std::string& from) const
    {
        text.set(content);
        path.set(from);
        is_changed.set(false);
    }

    void tell(const char* title, const std::string& about) const
    {
        ui.message().id("error").title(title).text(about).open(window);
    }
};

void build(nativane::ui ui)
{
    document doc{ui, ui.window().id("main").width(480).height(320), ui.state(""),
        ui.state(""), ui.state(false)};

    auto text = ui.text_area()
                    .id("text")
                    .accessible_label("Text")
                    .grow(1)
                    .value(doc.text)
                    .on_change([=](const std::string& content) {
                        doc.text.set(content);
                        doc.is_changed.set(true);
                    })
                    .focus();
    auto title = doc.path.combine(doc.is_changed, [](const std::string& path, bool is_changed) {
        auto name = path.substr(path.find_last_of("/\\") + 1);
        if (name.empty())
            name = "Untitled";
        return is_changed ? name + " (changed)" : name;
    });
    auto content = ui.column().padding(8).align(nativane::align::stretch).child(text);
    doc.window.title(title).child(content);

    auto item = [=](const char* id, const char* label, const char* keys, next then) {
        return ui.menu_item().id(id).text(label).shortcut(keys).on_click(then);
    };
    doc.window.child(
        ui.menu()
            .text("File")
            .child(item("menu-new", "New", "Ctrl+N",
                [=] { doc.leave([=] { doc.clear(); }); }))
            .child(item("menu-open", "Open…", "Ctrl+O",
                [=] { doc.leave([=] { doc.open(); }); }))
            .child(item("menu-save", "Save", "Ctrl+S", [=] { doc.save(); }))
            .child(ui.separator())
            .child(ui.menu_item().id("menu-quit").role(nativane::menu_role::quit)));

    // The button of the window and "Quit" both ask here.
    doc.window.on_close_requested([=] { doc.leave([=] { doc.window.close(); }); });
}

} // namespace

int main()
{
    return nativane::app("dev.nativane.GuideDocument").run(build);
}
```

**Python**

```python
"""The program of the guide "A document": a small text editor."""

from collections.abc import Callable
from pathlib import Path

from nativane import Align, App, MenuItem, MenuRole, Ui


class Document:
    """What the application knows, and what it can do with it."""

    def __init__(self, ui: Ui) -> None:
        self.ui = ui
        self.window = ui.window().id("main").width(480).height(320)
        self.text = ui.state("")
        # The path of the file, or empty before there is one.
        self.path = ui.state("")
        self.is_changed = ui.state(False)


    def leave(self, then: Callable[[], object]) -> None:
        """Asks what to do with changes, if there are any, and then goes on."""
        if not self.is_changed.get():
            then()
            return
        (
            self.ui.message()
            .id("unsaved")
            .title("Save the changes?")
            .text("They are lost otherwise.")
            .confirm("Save")
            .on_confirm(lambda: self.save(then))
            .reject("Don't save")
            .on_reject(then)
            .cancel("Cancel")
            .open(self.window)
        )

    def clear(self) -> None:
        self.show("", "")


    def save(self, then: Callable[[], object] = lambda: None) -> None:
        if self.path.get():
            self.write(self.path.get(), then)
            return
        (
            self.ui.save_dialog()
            .id("save-dialog")
            .file_name("note.txt")
            .extensions(["txt"])
            .on_confirm(lambda path: self.write(path, then))
            .open(self.window)
        )

    def write(self, path: str, then: Callable[[], object]) -> None:
        try:
            # Not the line ends of the platform, but those of the text.
            Path(path).write_text(self.text.get(), encoding="utf-8", newline="")
        except OSError as error:
            self.tell("Cannot save the file", str(error))
            return
        self.path.set(path)
        self.is_changed.set(False)
        then()


    def open(self) -> None:
        (
            self.ui.open_dialog()
            .id("open-dialog")
            .extensions(["txt"])
            .on_confirm(lambda paths: self.read(paths[0]))
            .open(self.window)
        )

    def read(self, path: str) -> None:
        try:
            text = Path(path).read_text(encoding="utf-8")
        except (OSError, UnicodeError) as error:
            self.tell("Cannot open the file", str(error))
            return
        self.show(text, path)

    def show(self, text: str, path: str) -> None:
        self.text.set(text)
        self.path.set(path)
        self.is_changed.set(False)

    def tell(self, title: str, text: str) -> None:
        self.ui.message().id("error").title(title).text(text).open(self.window)


def build(ui: Ui) -> None:
    doc = Document(ui)

    def change(text: str) -> None:
        doc.text.set(text)
        doc.is_changed.set(True)

    text = (
        ui.text_area()
        .id("text")
        .accessible_label("Text")
        .grow(1)
        .value(doc.text)
        .on_change(change)
        .focus()
    )

    def title(path: str, is_changed: bool) -> str:
        mark = " (changed)" if is_changed else ""
        return (Path(path).name or "Untitled") + mark

    content = ui.column().padding(8).align(Align.STRETCH).child(text)
    doc.window.title(doc.path.combine(doc.is_changed, title)).child(content)

    def item(id: str, text: str, keys: str, then: Callable[[], object]) -> MenuItem:
        return ui.menu_item().id(id).text(text).shortcut(keys).on_click(then)

    doc.window.child(
        ui.menu()
        .text("File")
        .child(item("menu-new", "New", "Ctrl+N", lambda: doc.leave(doc.clear)))
        .child(item("menu-open", "Open…", "Ctrl+O", lambda: doc.leave(doc.open)))
        .child(item("menu-save", "Save", "Ctrl+S", doc.save))
        .child(ui.separator())
        .child(ui.menu_item().id("menu-quit").role(MenuRole.QUIT))
    )

    # The button of the window and "Quit" both ask here.
    doc.window.on_close_requested(lambda: doc.leave(doc.window.close))


if __name__ == "__main__":
    App("dev.nativane.GuideDocument").run(build)
```

**Go**

```go
// The program of the guide "A document": a small text editor.
package main

import (
	"log"
	"os"
	"path/filepath"

	nativane "github.com/ventrion/nativane/bindings/go"
)


// document is what the application knows.
type document struct {
	ui     nativane.UI
	window nativane.Window
	text   *nativane.State[string]
	// The path of the file, or empty before there is one.
	path      *nativane.State[string]
	isChanged *nativane.State[bool]
}


func main() {
	if err := nativane.NewApp("dev.nativane.GuideDocument").Run(build); err != nil {
		log.Fatal(err)
	}
}

func build(ui nativane.UI) error {
	doc := &document{
		ui:        ui,
		window:    ui.Window().ID("main").Width(480).Height(320),
		text:      nativane.NewState(ui, ""),
		path:      nativane.NewState(ui, ""),
		isChanged: nativane.NewState(ui, false),
	}

	text := ui.TextArea().ID("text").AccessibleLabel("Text").Grow(1).
		BindValue(doc.text).
		OnChange(func(text string) {
			doc.text.Set(text)
			doc.isChanged.Set(true)
		}).
		Focus()
	title := nativane.Combine(doc.path, doc.isChanged, func(path string, isChanged bool) string {
		name := "Untitled"
		if path != "" {
			name = filepath.Base(path)
		}
		if isChanged {
			name += " (changed)"
		}
		return name
	})
	content := ui.Column().Padding(8).Align(nativane.AlignStretch).Child(text)
	doc.window.BindTitle(title).Child(content)

	item := func(id, text, keys string, then func()) nativane.MenuItem {
		return ui.MenuItem().ID(id).Text(text).Shortcut(keys).OnClick(then)
	}
	doc.window.Child(ui.Menu().Text("File").Children(
		item("menu-new", "New", "Ctrl+N", func() { doc.leave(doc.clear) }),
		item("menu-open", "Open…", "Ctrl+O", func() { doc.leave(doc.open) }),
		item("menu-save", "Save", "Ctrl+S", func() { doc.save(func() {}) }),
		ui.Separator(),
		ui.MenuItem().ID("menu-quit").Role(nativane.MenuRoleQuit),
	))

	// The button of the window and "Quit" both ask here.
	doc.window.OnCloseRequested(func() { doc.leave(doc.window.Close) })
	return nil
}


// leave asks what to do with changes, if there are any, and then goes on.
func (d *document) leave(then func()) {
	if !d.isChanged.Get() {
		then()
		return
	}
	d.ui.Message().ID("unsaved").Title("Save the changes?").Text("They are lost otherwise.").
		Confirm("Save").OnConfirm(func() { d.save(then) }).
		Reject("Don't save").OnReject(then).
		Cancel("Cancel").
		Open(d.window)
}

func (d *document) clear() { d.show("", "") }


func (d *document) save(then func()) {
	if path := d.path.Get(); path != "" {
		d.write(path, then)
		return
	}
	d.ui.SaveDialog().ID("save-dialog").FileName("note.txt").Extensions("txt").
		OnConfirm(func(path string) { d.write(path, then) }).
		Open(d.window)
}

func (d *document) write(path string, then func()) {
	if err := os.WriteFile(path, []byte(d.text.Get()), 0o644); err != nil {
		d.tell("Cannot save the file", err.Error())
		return
	}
	d.path.Set(path)
	d.isChanged.Set(false)
	then()
}


func (d *document) open() {
	d.ui.OpenDialog().ID("open-dialog").Extensions("txt").
		OnConfirm(func(paths []string) { d.read(paths[0]) }).
		Open(d.window)
}

func (d *document) read(path string) {
	text, err := os.ReadFile(path)
	if err != nil {
		d.tell("Cannot open the file", err.Error())
		return
	}
	d.show(string(text), path)
}

func (d *document) show(text, path string) {
	d.text.Set(text)
	d.path.Set(path)
	d.isChanged.Set(false)
}

func (d *document) tell(title, text string) {
	d.ui.Message().ID("error").Title(title).Text(text).Open(d.window)
}
```

**TypeScript**

```ts
// The program of the guide "A document": a small text editor.

import { readFileSync, writeFileSync } from "node:fs";
import { basename } from "node:path";

import { run, type MenuItem, type State, type Ui, type Window } from "nativane";

/** What the application knows, and what it can do with it. */
class Document {
  readonly ui: Ui;
  readonly window: Window;
  readonly text: State<string>;
  /** The path of the file, or empty before there is one. */
  readonly path: State<string>;
  readonly isChanged: State<boolean>;

  constructor(ui: Ui) {
    this.ui = ui;
    this.window = ui.window().id("main").width(480).height(320);
    this.text = ui.state("");
    this.path = ui.state("");
    this.isChanged = ui.state(false);
  }

  /** Asks what to do with changes, if there are any, and then goes on. */
  leave(then: () => void): void {
    if (!this.isChanged.get()) {
      then();
      return;
    }
    this.ui.message()
      .id("unsaved")
      .title("Save the changes?")
      .text("They are lost otherwise.")
      .confirm("Save")
      .onConfirm(() => this.save(then))
      .reject("Don't save")
      .onReject(then)
      .cancel("Cancel")
      .open(this.window);
  }

  clear(): void {
    this.show("", "");
  }

  save(then: () => void = () => {}): void {
    if (this.path.get() !== "") {
      this.write(this.path.get(), then);
      return;
    }
    this.ui.saveDialog()
      .id("save-dialog")
      .fileName("note.txt")
      .extensions(["txt"])
      .onConfirm((path) => this.write(path, then))
      .open(this.window);
  }

  write(path: string, then: () => void): void {
    try {
      writeFileSync(path, this.text.get());
    } catch (error) {
      this.tell("Cannot save the file", String(error));
      return;
    }
    this.path.set(path);
    this.isChanged.set(false);
    then();
  }

  open(): void {
    this.ui.openDialog()
      .id("open-dialog")
      .extensions(["txt"])
      .onConfirm((paths) => this.read(paths[0]!))
      .open(this.window);
  }

  read(path: string): void {
    let text: string;
    try {
      // Throws for bytes that are no UTF-8, and keeps a byte order mark.
      const decoder = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
      text = decoder.decode(readFileSync(path));
    } catch (error) {
      this.tell("Cannot open the file", String(error));
      return;
    }
    this.show(text, path);
  }

  show(text: string, path: string): void {
    this.text.set(text);
    this.path.set(path);
    this.isChanged.set(false);
  }

  tell(title: string, text: string): void {
    this.ui.message().id("error").title(title).text(text).open(this.window);
  }
}

function build(ui: Ui): void {
  const doc = new Document(ui);

  const change = (text: string) => {
    doc.text.set(text);
    doc.isChanged.set(true);
  };

  const text = ui.textArea()
    .id("text")
    .accessibleLabel("Text")
    .grow(1)
    .value(doc.text)
    .onChange(change)
    .focus();

  const title = (path: string, isChanged: boolean) =>
    (basename(path) || "Untitled") + (isChanged ? " (changed)" : "");

  const content = ui.column().padding(8).align("stretch").child(text);
  doc.window.title(doc.path.combine(doc.isChanged, title)).child(content);

  const item = (id: string, text: string, keys: string, then: () => void): MenuItem =>
    ui.menuItem().id(id).text(text).shortcut(keys).onClick(then);

  doc.window.child(
    ui.menu()
      .text("File")
      .child(item("menu-new", "New", "Ctrl+N", () => doc.leave(() => doc.clear())))
      .child(item("menu-open", "Open…", "Ctrl+O", () => doc.leave(() => doc.open())))
      .child(item("menu-save", "Save", "Ctrl+S", () => doc.save()))
      .child(ui.separator())
      .child(ui.menuItem().id("menu-quit").role("quit")),
  );

  // The button of the window and "Quit" both ask here.
  doc.window.onCloseRequested(() => doc.leave(() => doc.window.close()));
}

await run("dev.nativane.GuideDocument", build);
```

**C#**

```csharp
// The program of the guide "A document": a small text editor.
using System;
using System.IO;
using System.Text;
using Nativane;

new App("dev.nativane.GuideDocument").Run(ui =>
{
    var doc = new Document(ui);

    var text = ui.TextArea().Id("text").AccessibleLabel("Text").Grow(1).Value(doc.Text)
        .OnChange(text =>
        {
            doc.Text.Value = text;
            doc.IsChanged.Value = true;
        })
        .Focus();
    var title = doc.Path.Combine(doc.IsChanged, (path, isChanged) =>
        (path == "" ? "Untitled" : Path.GetFileName(path)) + (isChanged ? " (changed)" : ""));
    doc.Window.Title(title).Child(ui.Column().Padding(8).Align(Align.Stretch).Child(text));

    doc.Window.Child(
        ui.Menu().Text("File").Children(
            Item("menu-new", "New", "Ctrl+N", () => doc.Leave(doc.Clear)),
            Item("menu-open", "Open…", "Ctrl+O", () => doc.Leave(doc.Open)),
            Item("menu-save", "Save", "Ctrl+S", () => doc.Save()),
            ui.Separator(),
            ui.MenuItem().Id("menu-quit").Role(MenuRole.Quit)));

    MenuItem Item(string id, string text, string keys, Action then) =>
        ui.MenuItem().Id(id).Text(text).Shortcut(keys).OnClick(then);

    // The button of the window and "Quit" both ask here.
    doc.Window.OnCloseRequested(() => doc.Leave(() => doc.Window.Close()));
});

// What the application knows, and what it can do with it.
internal sealed class Document(Ui ui)
{
    internal Window Window { get; } = ui.Window().Id("main").Width(480).Height(320);

    internal State<string> Text { get; } = ui.State("");

    // The path of the file, or empty before there is one.
    internal State<string> Path { get; } = ui.State("");

    internal State<bool> IsChanged { get; } = ui.State(false);


    // Asks what to do with changes, if there are any, and then goes on.
    internal void Leave(Action then)
    {
        if (!IsChanged.Value)
        {
            then();
            return;
        }
        ui.Message().Id("unsaved").Title("Save the changes?").Text("They are lost otherwise.")
            .Confirm("Save").OnConfirm(() => Save(then))
            .Reject("Don't save").OnReject(then)
            .Cancel("Cancel")
            .Open(Window);
    }

    internal void Clear() => Show("", "");


    internal void Save(Action? then = null)
    {
        if (Path.Value != "")
        {
            Write(Path.Value, then);
            return;
        }
        ui.SaveDialog().Id("save-dialog").FileName("note.txt").Extensions("txt")
            .OnConfirm(path => Write(path, then))
            .Open(Window);
    }

    private void Write(string path, Action? then)
    {
        try
        {
            File.WriteAllText(path, Text.Value);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            Tell("Cannot save the file", e.Message);
            return;
        }
        Path.Value = path;
        IsChanged.Value = false;
        then?.Invoke();
    }


    // Refuses a file that is no text, which would be damaged when it is saved.
    private static readonly UTF8Encoding Utf8 = new(false, throwOnInvalidBytes: true);

    internal void Open() =>
        ui.OpenDialog().Id("open-dialog").Extensions("txt")
            .OnConfirm(paths => Read(paths[0]))
            .Open(Window);

    private void Read(string path)
    {
        try
        {
            Show(Utf8.GetString(File.ReadAllBytes(path)), path);
        }
        catch (Exception e) when (
            e is IOException or UnauthorizedAccessException or DecoderFallbackException)
        {
            Tell("Cannot open the file", e.Message);
        }
    }

    private void Show(string text, string path)
    {
        Text.Value = text;
        Path.Value = path;
        IsChanged.Value = false;
    }

    private void Tell(string title, string text) =>
        ui.Message().Id("error").Title(title).Text(text).Open(Window);

}
```

<!-- end code -->

In the Nativane repository, `cargo run -p nativane --example guide_document` starts the Rust program. The other languages are built as their bindings describe: [C++](../../bindings/cpp/README.md), [Python](../../bindings/python/README.md), [Go](../../bindings/go/README.md), [TypeScript](../../bindings/typescript/README.md), [C#](../../skills/nativane/reference/csharp.md#install-it).

## What to look out for

- A browser has no menus, and a page never learns a path. This program is for Linux, Windows and macOS.
- A `TextArea` has a line feed between two lines, on every platform. A file with the line ends of Windows gets line feeds when the user changes the text and saves it.
- The text must be UTF-8. The Rust, Python, TypeScript and C# programs say so when a file is not. The C++ and Go programs do not check.
- The program reads and writes in the handler, so the window waits. For large files, read in another thread. In TypeScript and C#, make the handler `async`, and use `node:fs/promises` or `File.ReadAllTextAsync` and `File.WriteAllTextAsync`. The user can then go on typing meanwhile, so mark the document as saved only if its text is still the one that you wrote.
- Only the close button and "Quit" ask. If your program ends in another way, for example with `quit` from your code, ask there too.
- There is no "Save As" here. It is the save dialog without the check for a path.

## Where to read on

- The next guide: [Work that takes long](thread.md).
- The `Menu` and the `Message` in the reference for [Rust](../../skills/nativane/reference/rust.md#menu), [C++](../../skills/nativane/reference/cpp.md#menu), [Python](../../skills/nativane/reference/python.md#menu), [Go](../../skills/nativane/reference/go.md#menu), [TypeScript](../../skills/nativane/reference/typescript.md#menu) and [C#](../../skills/nativane/reference/csharp.md#menu).
- The dialogs for files in the reference for [Rust](../../skills/nativane/reference/rust.md#opendialog), [C++](../../skills/nativane/reference/cpp.md#opendialog), [Python](../../skills/nativane/reference/python.md#opendialog), [Go](../../skills/nativane/reference/go.md#opendialog), [TypeScript](../../skills/nativane/reference/typescript.md#opendialog) and [C#](../../skills/nativane/reference/csharp.md#opendialog).
- The larger example [contacts.rs](../../crates/nativane/examples/contacts.rs) has a table, tabs and the same way to ask.
