# A control of your own

<!-- summary: A rating with stars that the application draws itself, on each platform with its own means. -->

At the end you have a window that rates a film with stars. No kind of node has stars, so the application draws them. They work with the mouse and the keys, screen readers know them, and they have the colours of the platform, light and dark.

<!-- picture: guide_own_control main -->

The program is `guide_own_control`. It is in [docs/guides/own-control](own-control) in Rust, C++, Python, Go, TypeScript and C#. All six do the same and use the same ids. <!-- guide only -->

If you have not used Nativane yet, read [A form](form.md) first. <!-- guide only -->

## 1. Two parts

The program has two parts. One is the interface, which is the same on every platform. The other is the control, a widget of the platform in a `NativeHost`. It is in a file of its own for each platform, because GTK, Windows, AppKit and a browser have nothing in common here.

First ask whether you need one. A control of your own is 200 to 300 lines for each platform. Five Buttons in a Row, or a Slider, are ten lines for all.

Which language can write the control? <!-- guide only -->

- **Rust** can on every platform. <!-- for: rust -->
- **C++** takes the widget from a file in C, or in Objective-C on macOS. GTK and Windows are C, so C++ gains nothing by a file of its own. <!-- for: cpp -->
- **Python** can on Linux with PyGObject, on macOS with PyObjC (`pip install pyobjc-framework-Cocoa`), and on Windows with `ctypes`. <!-- for: python -->
- **Go** is no reasonable choice for writing a widget: all that the platform calls would have to go through C. It uses the same files in C as C++. Go compiles them itself, as they are in the directory of the program. <!-- for: go -->
- **TypeScript** uses the same files in C as C++, as JavaScript has no way of its own to call C. They are built as a library beside the program, and the package [koffi](https://koffi.dev/) calls it (`npm install koffi`). <!-- for: typescript -->
- **C#** uses the same files in C, built as a library beside the program. To write the control in C# itself, each function that the platform calls has to be a static method with `UnmanagedCallersOnly`. <!-- for: csharp -->

Below, open the platform that you need. Where it says "C++ and Go", the code is in C or Objective-C, and TypeScript and C# use it too. <!-- guide only -->

Below, each part has the code of each platform. That of the control is in C, on macOS in Objective-C. <!-- for: cpp go typescript csharp -->

## 2. The value

The state holds the value, not the control. The control gets each new value from the state, and tells the application when the user wants another one.

<!-- code: rating -->

**Rust**

```rust
let rating = ui.state(3);
// The control has changed by itself when it calls this.
let stars = Stars::new("Rating", move |value| rating.set(value));
```

**C++**

```cpp
auto rating = ui.state(3);
// The control has changed by itself when it calls this.
widget stars = make_stars("Rating", [rating](int value) { rating.set(value); });
```

**Python**

```python
rating = ui.state(3)
# The control has changed by itself when it calls this.
stars = Stars("Rating", rating.set)
```

**Go**

```go
rating := nativane.NewState(ui, 3)
// The control has changed by itself when it calls this.
stars := NewStars("Rating", rating.Set)
```

**TypeScript**

```ts
const rating = ui.state(3);
// The control has changed by itself when it calls this.
const stars = new Stars("Rating", (value) => rating.set(value));
```

**C#**

```csharp
var rating = ui.State(3);
// The control has changed by itself when it calls this.
var stars = new Stars("Rating", rating.Set);
```

<!-- end code -->

`content` puts the control into the host. `follow` brings the state into the control: its function runs when the interface is there, and then after each change. So it does not matter whether the user, a menu or the button "Clear" has changed the state. A second `follow` does the same for "disabled".

<!-- code: host -->

**Rust**

```rust
let is_locked = ui.state(false);
let host = ui
    .native_host()
    .id("stars")
    .enabled(is_locked.map(|is_locked| !is_locked));
stars.put_into(host);
// Every change gets to the control through these, wherever it comes from.
let shown = stars.clone();
host.follow(rating, move |value| shown.show(*value))
    .follow(is_locked, move |is_locked| stars.enable(!is_locked));
```

**C++**

```cpp
auto is_locked = ui.state(false);
auto host = ui.native_host()
                .id("stars")
                .enabled(is_locked.map([](bool is_on) { return !is_on; }))
                .content(stars);
// Every change gets to the control through these, wherever it comes from.
host.follow(rating, [stars](int value) { stars_show(stars, value); })
    .follow(is_locked, [stars](bool is_on) { stars_enable(stars, !is_on); });
```

**Python**

```python
is_locked = ui.state(False)
host = (
    ui.native_host()
    .id("stars")
    .enabled(is_locked.map(lambda is_locked: not is_locked))
    .content(stars.widget)
    # Every change gets to the control through these, wherever it comes from.
    .follow(rating, stars.show)
    .follow(is_locked, lambda is_locked: stars.enable(not is_locked))
)
```

**Go**

```go
isLocked := nativane.NewState(ui, false)
host := ui.NativeHost().
	ID("stars").
	BindEnabled(nativane.Map(isLocked, func(isLocked bool) bool { return !isLocked }))
content(host, stars)
// Every change gets to the control through these, wherever it comes from.
nativane.Follow(host, rating, stars.Show)
nativane.Follow(host, isLocked, func(isLocked bool) { stars.Enable(!isLocked) })
```

**TypeScript**

```ts
const isLocked = ui.state(false);
const host = ui.nativeHost()
  .id("stars")
  .enabled(isLocked.map((isLocked) => !isLocked))
  .content(stars.widget)
  // Every change gets to the control through these, wherever it comes from.
  .follow(rating, (value) => stars.show(value))
  .follow(isLocked, (isLocked) => stars.enable(!isLocked));
```

**C#**

```csharp
var isLocked = ui.State(false);
var host = ui.NativeHost().Id("stars").Enabled(isLocked.Map(isLocked => !isLocked));
stars.PutInto(host)
    // Every change gets to the control through these, wherever it comes from.
    .Follow(rating, stars.Show)
    .Follow(isLocked, isLocked => stars.Enable(!isLocked));
```

<!-- end code -->

In the control, two functions belong to that. `show` takes a value and does not report it. `choose` is for what the user does: it shows the value, and then reports it. Keep the two apart, or a change goes round in circles.

<!-- platforms: value from stars -->

<details>
<summary>Linux, GTK4</summary>

**Rust**

```rust
/// Shows a value, without a call of `on_change`.
pub fn show(&self, value: u32) {
    self.0.imp().value.set(value);
    self.0.update_property(&[
        accessible::Property::ValueNow(value.into()),
        accessible::Property::ValueText(&format!("{value} of 5")),
    ]);
    fill(&self.0);
}

/// GTK takes the input from what is in a host that is disabled, but tells screen
/// readers only of the widget itself.
pub fn enable(&self, on: bool) {
    self.0.set_sensitive(on);
}

    /// The user wants this value.
    fn choose(&self, wanted: i64) {
        let wanted = wanted.clamp(0, 5) as u32;
        if wanted == self.value.get() {
            return;
        }
        Stars(self.obj().clone()).show(wanted);
        if let Some(on_change) = &*self.on_change.borrow() {
            on_change(wanted);
        }
    }
```

**C++ and Go**

```c
void stars_show(void *stars, int value)
{
    OwnStars *self = OWN_STARS(stars);
    self->value = value;
    char *text = g_strdup_printf("%d of 5", value);
    gtk_accessible_update_property(GTK_ACCESSIBLE(self), GTK_ACCESSIBLE_PROPERTY_VALUE_NOW,
        (double)value, GTK_ACCESSIBLE_PROPERTY_VALUE_TEXT, text, -1);
    g_free(text);
    fill(self);
}

// The user wants this value.
static void choose(OwnStars *self, int wanted)
{
    wanted = CLAMP(wanted, 0, 5);
    if (wanted == self->value)
        return;
    stars_show(self, wanted);
    self->on_change(self->data, wanted);
}

// GTK takes the input from what is in a host that is disabled, but tells screen readers only
// of the widget itself.
void stars_enable(void *stars, int is_enabled)
{
    gtk_widget_set_sensitive(stars, is_enabled);
}
```

**Python**

```python
def show(self, value: int) -> None:
    """Shows a value, without a call of `on_change`."""
    self._value = value
    self.update_property(
        [Gtk.AccessibleProperty.VALUE_NOW, Gtk.AccessibleProperty.VALUE_TEXT],
        [float(value), f"{value} of 5"],
    )
    self._fill()

def _choose(self, wanted: int) -> None:
    """The user wants this value."""
    wanted = min(max(wanted, 0), 5)
    if wanted != self._value:
        self.show(wanted)
        self._on_change(wanted)

def enable(self, on: bool) -> None:
    """GTK takes the input from what is in a host that is disabled, but tells screen
    readers only of the widget itself."""
    self.set_sensitive(on)
```

</details>

<details>
<summary>Windows, Win32</summary>

**Rust**

```rust
    /// Shows a value, without a call of `on_change`.
    pub fn show(&self, value: u32) {
        if let Some(window) = self.0 {
            send(window, SHOW, value as usize, 0);
        }
    }

    /// Windows disables only the host around it, and draws nothing again.
    pub fn enable(&self, on: bool) {
        if let Some(window) = self.0 {
            // SAFETY: takes a handle, valid or not.
            unsafe {
                let _ = EnableWindow(window, on);
                let _ = InvalidateRect(Some(window), None, false);
            }
        }
    }

/// # Safety
/// `own` is that of the window, here and below.
unsafe fn show(window: HWND, own: *mut Own, value: u32) {
    // SAFETY: the caller sees to it.
    unsafe {
        (*own).value = value;
        DefSubclassProc(window, TBM_SETPOS, WPARAM(1), LPARAM(value as isize));
        fill(window, own);
    }
}

/// The user wants this value.
unsafe fn choose(window: HWND, own: *mut Own, wanted: i32) {
    let wanted = wanted.clamp(0, 5) as u32;
    // SAFETY: the caller sees to it. The function lives on if it destroys the window.
    unsafe {
        if wanted != (*own).value {
            let on_change = Rc::clone(&(*own).on_change);
            show(window, own, wanted);
            on_change(wanted);
        }
    }
}
```

**C++ and Go**

```c
void stars_show(void *stars, int value)
{
    SendMessageW(stars, SHOW, (WPARAM)value, 0);
}

static void show(HWND window, struct own *own, int value)
{
    own->value = value;
    DefSubclassProc(window, TBM_SETPOS, TRUE, value);
    fill(window, own);
}

// The user wants this value.
static void choose(HWND window, struct own *own, int wanted)
{
    wanted = max(0, min(wanted, 5));
    if (wanted == own->value)
        return;
    show(window, own, wanted);
    // The last thing here, as it may destroy the window.
    own->on_change(own->data, wanted);
}

// Windows disables only the host around it, and draws nothing again.
void stars_enable(void *stars, int is_enabled)
{
    EnableWindow(stars, is_enabled);
    InvalidateRect(stars, NULL, FALSE);
}
```

**Python**

```python
def show(self, value: int) -> None:
    """Shows a value, without a call of `on_change`."""
    self._value = value
    user32.SendMessageW(self.widget, TBM_SETPOS, 1, value)
    self._fill()

def _choose(self, wanted: int) -> None:
    """The user wants this value."""
    wanted = min(max(wanted, 0), 5)
    if wanted != self._value:
        self.show(wanted)
        self._on_change(wanted)

def enable(self, on: bool) -> None:
    """Windows disables only the host around it, and draws nothing again."""
    user32.EnableWindow(self.widget, on)
    user32.InvalidateRect(self.widget, None, False)
```

</details>

<details>
<summary>macOS, AppKit</summary>

**Rust**

```rust
/// Shows a value, without a call of `on_change`.
pub fn show(&self, value: u32) {
    if let Some(view) = &self.0 {
        view.show(value);
    }
}

/// AppKit knows no disabled views, so the view has to be told.
pub fn enable(&self, on: bool) {
    if let Some(view) = &self.0 {
        view.ivars().is_enabled.set(on);
        view.setNeedsDisplay(true);
        // SAFETY: a notification of AppKit about a view.
        unsafe {
            NSAccessibilityPostNotification(view, NSAccessibilityLayoutChangedNotification);
        }
    }
}

fn show(&self, value: u32) {
    self.ivars().value.set(value);
    self.fill();
    // SAFETY: a notification of AppKit about a view.
    unsafe { NSAccessibilityPostNotification(self, NSAccessibilityValueChangedNotification) };
}

/// The user wants this value.
fn choose(&self, wanted: i64) {
    let wanted = wanted.clamp(0, 5) as u32;
    if self.ivars().is_enabled.get() && wanted != self.ivars().value.get() {
        self.show(wanted);
        (self.ivars().on_change)(wanted);
    }
}
```

**C++ and Go**

```objc
- (void)show:(int)value
{
    self.value = value;
    self.accessibilityValue = @(value);
    self.accessibilityValueDescription = [NSString stringWithFormat:@"%d of 5", value];
    NSAccessibilityPostNotification(self, NSAccessibilityValueChangedNotification);
    [self fill];
}

// The user wants this value.
- (void)choose:(int)wanted
{
    wanted = MAX(0, MIN(wanted, 5));
    if (!self.isEnabled || wanted == self.value)
        return;
    [self show:wanted];
    self.onChange(self.data, wanted);
}

// AppKit knows no disabled views, so the view has to be told.
- (void)enable:(BOOL)on
{
    self.isEnabled = on;
    self.accessibilityEnabled = on;
    self.needsDisplay = YES;
}
```

**Python**

```python
def show_(self, value: int) -> None:
    self._value = value
    self.setAccessibilityValue_(value)
    self.setAccessibilityValueDescription_(f"{value} of 5")
    NSAccessibilityPostNotification(self, NSAccessibilityValueChangedNotification)
    self.fill()

def choose_(self, wanted: int) -> None:
    """The user wants this value."""
    wanted = min(max(wanted, 0), 5)
    if self._is_enabled and wanted != self._value:
        self.show_(wanted)
        self._on_change(wanted)

def enable_(self, on: bool) -> None:
    """AppKit knows no disabled views, so the view has to be told."""
    self._is_enabled = on
    self.setAccessibilityEnabled_(on)
    self.setNeedsDisplay_(True)
```

</details>

<details>
<summary>Browser</summary>

**Rust**

```rust
/// Shows a value, without a call of `on_change`.
pub fn show(&self, value: u32) {
    // Fails only for a name that is none.
    let _ = self.0.set_attribute("value", &value.to_string());
}

/// The host takes it from the user, but does not change how it looks.
pub fn enable(&self, on: bool) {
    let _ = self.0.set_attribute("aria-disabled", &(!on).to_string());
}
```

**JavaScript**

```javascript
// Called when an attribute has changed, which is how a value is shown.
attributeChangedCallback() {
  this.ariaValueNow = this.value;
  this.ariaValueText = `${this.value} of 5`;
  this.#fill();
}

get value() {
  return Number(this.getAttribute('value'));
}

// The user wants this value.
#choose(wanted) {
  const value = Math.min(Math.max(wanted, 0), 5);
  if (value === this.value) return;
  this.setAttribute('value', value);
  this.onChange(value);
}
```

</details>

<!-- end platforms -->

The last part tells the control that it is disabled. The host keeps the mouse and the keys away from it, but most platforms do not change how it looks, and GTK does not tell screen readers.

## 3. The widget

A widget needs a type, a size and a function that draws it.

The size is 136 by 24, in logical pixels. The host asks for it, and the layout gives the control that much, unless the node has a `width` or `grow`. On Windows a window has no size by nature: the host takes the size that it has when it comes.

On Windows the control is a trackbar with another look. That is less work than a new class of windows: the trackbar has the arrow keys, and screen readers know it.

<!-- platforms: widget from stars -->

<details>
<summary>Linux, GTK4</summary>

**Rust**

```rust
#[derive(Default)]
pub struct Widget {
    pub value: Cell<u32>,
    /// How many stars are filled just now, while that changes.
    pub filled: Cell<f64>,
    pub is_filling: Cell<bool>,
    pub on_change: RefCell<Option<OnChange>>,
}

#[glib::object_subclass]
impl ObjectSubclass for Widget {
    const NAME: &'static str = "OwnStars";
    type Type = super::Widget;
    type ParentType = gtk4::Widget;
    type Interfaces = (gtk4::AccessibleRange,);

    fn class_init(class: &mut Self::Class) {
        class.set_css_name("own-stars");
        class.set_accessible_role(gtk4::AccessibleRole::Slider);
    }
}

impl WidgetImpl for Widget {
    fn measure(&self, orientation: gtk4::Orientation, _: i32) -> (i32, i32, i32, i32) {
        let size = match orientation {
            gtk4::Orientation::Horizontal => 5 * 28 - 4,
            _ => 24,
        };
        (size, size, -1, -1)
    }

    fn snapshot(&self, snapshot: &gtk4::Snapshot) {
        draw(snapshot, &self.obj().color(), self.filled.get());
    }
}
```

**C++ and Go**

```c
G_DECLARE_FINAL_TYPE(OwnStars, own_stars, OWN, STARS, GtkWidget)

struct _OwnStars {
    GtkWidget parent;
    int value;
    // How many stars are filled just now, while that changes.
    double filled;
    gboolean is_filling;
    gint64 last_picture;
    void (*on_change)(void *data, int value);
    void *data;
    void (*free_data)(void *data);
};

static void use_range(GtkAccessibleRangeInterface *range);
G_DEFINE_FINAL_TYPE_WITH_CODE(OwnStars, own_stars, GTK_TYPE_WIDGET,
    G_IMPLEMENT_INTERFACE(GTK_TYPE_ACCESSIBLE_RANGE, use_range))

static void draw(GtkSnapshot *snapshot, const GdkRGBA *color, double filled);

static void measure(GtkWidget *widget, GtkOrientation orientation, int for_size, int *minimum,
    int *natural, int *minimum_baseline, int *natural_baseline)
{
    (void)widget, (void)for_size;
    *minimum = *natural = orientation == GTK_ORIENTATION_HORIZONTAL ? 5 * 28 - 4 : 24;
    *minimum_baseline = *natural_baseline = -1;
}

static void snapshot(GtkWidget *widget, GtkSnapshot *snapshot)
{
    GdkRGBA color;
    gtk_widget_get_color(widget, &color);
    draw(snapshot, &color, OWN_STARS(widget)->filled);
}

static void finalize(GObject *object)
{
    OwnStars *self = OWN_STARS(object);
    self->free_data(self->data);
    G_OBJECT_CLASS(own_stars_parent_class)->finalize(object);
}

static void own_stars_class_init(OwnStarsClass *class)
{
    G_OBJECT_CLASS(class)->finalize = finalize;
    GTK_WIDGET_CLASS(class)->measure = measure;
    GTK_WIDGET_CLASS(class)->snapshot = snapshot;
    gtk_widget_class_set_css_name(GTK_WIDGET_CLASS(class), "own-stars");
    gtk_widget_class_set_accessible_role(GTK_WIDGET_CLASS(class), GTK_ACCESSIBLE_ROLE_SLIDER);
}
```

**Python**

```python
class Stars(Gtk.Widget, Gtk.AccessibleRange):
    """`on_change` is called when the user has changed the value."""

    __gtype_name__ = "OwnStars"

    def __init__(self, name: str, on_change: Callable[[int], object]) -> None:
        super().__init__(
            css_name="own-stars",
            accessible_role=Gtk.AccessibleRole.SLIDER,
            focusable=True,
        )
        self._value = 0
        # How many stars are filled just now, while that changes.
        self._filled = 0.0
        self._is_filling = False
        self._on_change = on_change
        _follow_the_theme(self.get_display())
        self._take_input()
        self._set_name(name)

    @property
    def widget(self) -> Gtk.Widget:
        return self

    def do_measure(
        self, orientation: Gtk.Orientation, _: int
    ) -> tuple[int, int, int, int]:
        size = 5 * 28 - 4 if orientation == Gtk.Orientation.HORIZONTAL else 24
        return size, size, -1, -1

    def do_snapshot(self, snapshot: Gtk.Snapshot) -> None:
        _draw(snapshot, self.get_color(), self._filled)
```

</details>

<details>
<summary>Windows, Win32</summary>

**Rust**

```rust
    /// `on_change` is called when the user has changed the value.
    pub fn new(name: &str, on_change: impl Fn(u32) + 'static) -> Stars {
        let styles = WS_TABSTOP | WINDOW_STYLE(TBS_NOTICKS | TBS_DOWNISLEFT);
        // In logical pixels. The application sees an error of this among its others.
        let Ok(window) = control("msctls_trackbar32", "", styles, 5.0 * 28.0 - 4.0, 24.0) else {
            return Stars(None);
        };
        send(window, TBM_SETRANGE, 0, 5 << 16);
        send(window, TBM_SETPAGESIZE, 0, 1);
        let own = Box::into_raw(Box::new(Own {
            value: 0,
            filled: 0.0,
            is_filling: false,
            last_picture: 0,
            on_change: Rc::new(on_change),
        }));
        // SAFETY: the procedure frees `own` with the last message of the window.
        unsafe {
            let _ = SetWindowSubclass(window, Some(procedure), 1, own as usize);
        }
        set_name(window, name);
        Stars(Some(window))
    }

/// What belongs to the window, and goes with it.
struct Own {
    value: u32,
    /// How many stars are filled just now, while that changes.
    filled: f64,
    is_filling: bool,
    last_picture: u64,
    on_change: Rc<dyn Fn(u32)>,
}

/// A message and a timer of our own, beyond those of a trackbar.
const SHOW: u32 = WM_USER + 0x200;
const FILLING: usize = 0x51;

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    own: usize,
) -> LRESULT {
    let own = own as *mut Own;
    // SAFETY: the calls get what this function was called with. `Stars::new` has made
    // `own`, only this thread uses it, and no reference to it is held over a call.
    unsafe {
        if take_input(window, own, message, wparam, lparam) {
            return LRESULT(0);
        }
        match message {
            SHOW => show(window, own, wparam.0 as u32),
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                draw(window, BeginPaint(window, &mut paint), (*own).filled);
                let _ = EndPaint(window, &paint);
            }
            // For a picture of the window.
            WM_PRINTCLIENT => draw(window, HDC(wparam.0 as *mut _), (*own).filled),
            WM_ERASEBKGND => return LRESULT(1),
            WM_TIMER if wparam.0 == FILLING => fill_more(window, own),
            WM_NCDESTROY => {
                drop(Box::from_raw(own));
                return DefSubclassProc(window, message, wparam, lparam);
            }
            _ => {
                let result = DefSubclassProc(window, message, wparam, lparam);
                // The line around it comes or goes.
                if matches!(message, WM_SETFOCUS | WM_KILLFOCUS | WM_UPDATEUISTATE) {
                    let _ = InvalidateRect(Some(window), None, false);
                }
                // The trackbar may have moved, by a key or a screen reader.
                let place = DefSubclassProc(window, TBM_GETPOS, WPARAM(0), LPARAM(0));
                choose(window, own, place.0 as i32);
                return result;
            }
        }
    }
    LRESULT(0)
}
```

**C++ and Go**

```c
// What belongs to the window, and goes with it.
struct own {
    int value;
    // How many stars are filled just now, while that changes.
    double filled;
    BOOL is_filling;
    ULONGLONG last_picture;
    void (*on_change)(void *data, int value);
    void *data;
    void (*free_data)(void *data);
};

// Messages of our own, beyond those of a trackbar.
enum { SHOW = WM_USER + 0x200, FILLING = 0x51 };

static void draw(HWND window, HDC context, double filled);
static BOOL take_input(HWND window, struct own *own, UINT message, WPARAM wparam, LPARAM lparam);
static void set_name(HWND window, const char *name);
static void show(HWND window, struct own *own, int value);
static void choose(HWND window, struct own *own, int wanted);
static void fill_more(HWND window, struct own *own);

static LRESULT CALLBACK procedure(HWND window, UINT message, WPARAM wparam, LPARAM lparam,
    UINT_PTR id, DWORD_PTR data)
{
    struct own *own = (struct own *)data;
    PAINTSTRUCT paint;
    LRESULT result;
    (void)id;
    if (take_input(window, own, message, wparam, lparam))
        return 0;
    switch (message) {
    case SHOW:
        show(window, own, (int)wparam);
        return 0;
    case WM_PAINT:
        draw(window, BeginPaint(window, &paint), own->filled);
        EndPaint(window, &paint);
        return 0;
    case WM_PRINTCLIENT: // For a picture of the window.
        draw(window, (HDC)wparam, own->filled);
        return 0;
    case WM_ERASEBKGND:
        return 1;
    case WM_TIMER:
        if (wparam == FILLING) {
            fill_more(window, own);
            return 0;
        }
        break;
    case WM_NCDESTROY:
        own->free_data(own->data);
        free(own);
        return DefSubclassProc(window, message, wparam, lparam);
    }
    result = DefSubclassProc(window, message, wparam, lparam);
    // The line around it comes or goes.
    if (message == WM_SETFOCUS || message == WM_KILLFOCUS || message == WM_UPDATEUISTATE)
        InvalidateRect(window, NULL, FALSE);
    // The trackbar may have moved, by a key or a screen reader.
    choose(window, own, (int)DefSubclassProc(window, TBM_GETPOS, 0, 0));
    return result;
}

void *stars_new(const char *name, void (*on_change)(void *data, int value), void *data,
    void (*free_data)(void *data))
{
    INITCOMMONCONTROLSEX classes = {sizeof classes, ICC_BAR_CLASSES};
    DWORD style = WS_CHILD | WS_VISIBLE | WS_TABSTOP | TBS_NOTICKS | TBS_DOWNISLEFT;
    struct own *own = calloc(1, sizeof *own);
    HWND window;
    UINT dpi;
    InitCommonControlsEx(&classes);
    window = CreateWindowExW(0, TRACKBAR_CLASSW, L"", style, 0, 0, 0, 0, HWND_MESSAGE, NULL,
        GetModuleHandleW(NULL), NULL);
    if (window == NULL || own == NULL)
        abort();
    // A window is measured in pixels of the screen. The host takes its size as it is now.
    dpi = GetDpiForWindow(window);
    SetWindowPos(window, NULL, 0, 0, MulDiv(5 * 28 - 4, (int)dpi, 96), MulDiv(24, (int)dpi, 96),
        SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
    SendMessageW(window, TBM_SETRANGE, FALSE, MAKELPARAM(0, 5));
    SendMessageW(window, TBM_SETPAGESIZE, 0, 1);
    own->on_change = on_change;
    own->data = data;
    own->free_data = free_data;
    SetWindowSubclass(window, procedure, 1, (DWORD_PTR)own);
    set_name(window, name);
    return window;
}
```

**Python**

```python
class Stars:
    """`on_change` is called when the user has changed the value."""

    def __init__(self, name: str, on_change: Callable[[int], object]) -> None:
        self._value = 0
        # How many stars are filled just now, while that changes.
        self._filled = 0.0
        self._last_picture: float | None = None
        self._on_change = on_change
        comctl32.InitCommonControls()
        style = WS_CHILD | WS_VISIBLE | WS_TABSTOP | TBS_NOTICKS | TBS_DOWNISLEFT
        only_messages = -3
        self.widget: int = user32.CreateWindowExW(
            *(0, "msctls_trackbar32", "", style, 0, 0, 0, 0),
            *(only_messages, None, None, None),
        )
        # A window is measured in pixels of the screen. The host takes its size as it
        # is.
        scale = user32.GetDpiForWindow(self.widget) / 96
        size = round((5 * 28 - 4) * scale), round(24 * scale)
        not_moved_or_raised = 0x2 | 0x4 | 0x10
        user32.SetWindowPos(self.widget, None, 0, 0, *size, not_moved_or_raised)
        user32.SendMessageW(self.widget, TBM_SETRANGE, 0, 5 << 16)
        user32.SendMessageW(self.widget, TBM_SETPAGESIZE, 0, 1)
        _ALL[self.widget] = self
        comctl32.SetWindowSubclass(self.widget, _procedure, 1, 0)
        self._set_name(name)

    def _handle(self, message: int, wparam: int, lparam: int) -> int:
        if self._take_input(message, wparam, lparam):
            return 0
        if message == WM_PAINT:
            # A PAINTSTRUCT, of which nothing is needed.
            paint = ctypes.create_string_buffer(72)
            self._draw(user32.BeginPaint(self.widget, paint))
            user32.EndPaint(self.widget, paint)
            return 0
        if message == WM_PRINTCLIENT:  # For a picture of the window.
            self._draw(wparam)
            return 0
        if message == WM_ERASEBKGND:
            return 1
        if message == WM_TIMER and wparam == FILLING:
            self._fill_more()
            return 0
        result: int = comctl32.DefSubclassProc(self.widget, message, wparam, lparam)
        if message == WM_NCDESTROY:
            del _ALL[self.widget]
            return result
        # The line around it comes or goes.
        if message in (WM_SETFOCUS, WM_KILLFOCUS, WM_UPDATEUISTATE):
            user32.InvalidateRect(self.widget, None, False)
        # The trackbar may have moved, by a key or a screen reader.
        self._choose(comctl32.DefSubclassProc(self.widget, TBM_GETPOS, 0, 0))
        return result
```

</details>

<details>
<summary>macOS, AppKit</summary>

**Rust**

```rust
pub struct Own {
    name: Retained<NSString>,
    value: Cell<u32>,
    /// How many stars are filled just now, while that changes.
    filled: Cell<f64>,
    last_picture: Cell<Option<Instant>>,
    is_enabled: Cell<bool>,
    on_change: Box<dyn Fn(u32)>,
}

    /// `on_change` is called when the user has changed the value.
    pub fn new(name: &str, on_change: impl Fn(u32) + 'static) -> Stars {
        // The interface is on the main thread, the only one with views.
        let view = MainThreadMarker::new().map(|main| {
            let view = View::alloc(main).set_ivars(Own {
                name: NSString::from_str(name),
                value: Cell::new(0),
                filled: Cell::new(0.0),
                last_picture: Cell::new(None),
                is_enabled: Cell::new(true),
                on_change: Box::new(on_change),
            });
            // SAFETY: the initializer of `NSView`.
            unsafe { msg_send![super(view), init] }
        });
        Stars(view)
    }

    // SAFETY: `NSView` has no requirements for these methods, and there is no `Drop`.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[name = "OwnStars"]
    #[ivars = Own]
    pub struct View;

    // SAFETY: it has no methods that are required.
    unsafe impl NSObjectProtocol for View {}

    impl View {
        /// It counts from the top.
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(intrinsicContentSize))]
        fn intrinsic_content_size(&self) -> NSSize {
            NSSize::new(136.0, 24.0)
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _: NSRect) {
            draw(self.ivars().filled.get(), self.ivars().is_enabled.get());
        }
```

**C++ and Go**

```objc
@interface OwnStars : NSView
@property(nonatomic) int value;
// How many stars are filled just now, while that changes.
@property(nonatomic) double filled;
@property(nonatomic) NSTimeInterval lastPicture;
@property(nonatomic) BOOL isEnabled;
@property(nonatomic) void (*onChange)(void *data, int value);
@property(nonatomic) void *data;
@property(nonatomic) void (*freeData)(void *data);
@end

@implementation OwnStars

- (void)dealloc
{
    self.freeData(self.data);
}

// It counts from the top.
- (BOOL)isFlipped
{
    return YES;
}

- (NSSize)intrinsicContentSize
{
    return NSMakeSize(5 * 28 - 4, 24);
}

- (void)drawRect:(NSRect)area
{
    (void)area;
    draw(self.filled, self.isEnabled);
}

void *stars_new(const char *name, void (*on_change)(void *data, int value), void *data,
    void (*free_data)(void *data))
{
    OwnStars *view = [[OwnStars alloc] initWithFrame:NSZeroRect];
    view.onChange = on_change;
    view.data = data;
    view.freeData = free_data;
    view.isEnabled = YES;
    [view setName:name];
    // Kept until the event that it is made in is over. By then the host has it.
    return (void *)CFAutorelease(CFBridgingRetain(view));
}
```

**Python**

```python
class OwnStars(NSView):
    def initWithName_changed_(
        self, name: str, on_change: Callable[[int], object]
    ) -> OwnStars:
        self = objc.super(OwnStars, self).initWithFrame_(NSZeroRect)
        self._value = 0
        # How many stars are filled just now, while that changes.
        self._filled = 0.0
        self._last_picture: float | None = None
        self._is_enabled = True
        self._on_change = on_change
        self.setName_(name)
        return self

    def isFlipped(self) -> bool:
        """It counts from the top."""
        return True

    def intrinsicContentSize(self) -> NSSize:
        return NSSize(5 * 28 - 4, 24)

    def drawRect_(self, _: NSRect) -> None:
        _draw(self._filled, self._is_enabled)
```

</details>

<details>
<summary>Browser</summary>

**Rust**

```rust
// The path counts from the directory of `Cargo.toml`.
#[wasm_bindgen(module = "/../../docs/guides/own-control/stars_web.js")]
extern "C" {
    #[wasm_bindgen(js_name = makeStars)]
    fn make_stars(name: &str, on_change: JsValue) -> Element;
}

/// What the rest of the application has of the control.
#[derive(Clone)]
pub struct Stars(Element);

impl Stars {
    /// `on_change` is called when the user has changed the value.
    pub fn new(name: &str, on_change: impl Fn(u32) + 'static) -> Stars {
        // Freed with the element, by the garbage collector.
        let on_change = Closure::<dyn Fn(u32)>::new(on_change);
        Stars(make_stars(name, on_change.into_js_value()))
    }

    pub fn put_into(&self, host: NativeHost) {
        host.content(&self.0);
    }
```

**JavaScript**

```javascript
class OwnStars extends HTMLElement {
  static observedAttributes = ['value', 'aria-disabled'];

  #canvas = document.createElement('canvas');
  // How many stars are filled just now, while that changes.
  #filled = 0;
  #lastPicture;
  #dark = matchMedia('(prefers-color-scheme: dark)');
  // Told once when it gets a place in the page: before that it has no colours.
  #placed = new ResizeObserver(() => {
    this.#isSeen = true;
    this.#draw();
  });
  #isSeen = false;
  #changes;

  constructor() {
    super();
    const style = document.createElement('style');
    style.textContent = `
      :host, canvas { display: block; width: 136px; height: 24px; }${colors}`;
    this.attachShadow({ mode: 'open' }).append(style, this.#canvas);
    this.#takeInput();
  }

  connectedCallback() {
    this.#setRole();
    this.#changes = new AbortController();
    const { signal } = this.#changes;
    this.#dark.addEventListener('change', () => this.#draw(), { signal });
    // Also when the user zooms, or takes the window to another screen.
    window.addEventListener('resize', () => this.#draw(), { signal });
    this.#placed.observe(this);
  }

  disconnectedCallback() {
    this.#changes.abort();
    this.#placed.disconnect();
  }

export function makeStars(name, onChange) {
  const stars = document.createElement('own-stars');
  stars.ariaLabel = name;
  stars.onChange = onChange;
  return stars;
}
```

</details>

<!-- end platforms -->

C++ and Go need a few lines around the functions in C, so that a function of the language can be the handler: `make_stars` in the C++ program, and the file [stars.go](own-control/stars.go). The handler lives as long as the control, which says at its end that it is gone. <!-- for: cpp go -->

TypeScript needs a wrapper that calls the functions in C: the file [stars.ts](own-control/stars.ts). koffi keeps a function that C has got until it is released, and releasing one that C may still call is not defined. So there is one of each for all ratings, which are told apart by a number. Install koffi with `npm install koffi`, and compile the library once, in the directory of the program: <!-- for: typescript -->

**TypeScript**

```text
# Linux
cc -shared -fPIC -O2 stars_gtk.c -o libstars.so $(pkg-config --cflags --libs gtk4) -lm

# Windows, in the prompt of Visual Studio
cl /LD /O2 stars_win32.c /link /EXPORT:stars_new /EXPORT:stars_show /EXPORT:stars_enable /OUT:stars.dll comctl32.lib gdi32.lib gdiplus.lib ole32.lib oleacc.lib uuid.lib uxtheme.lib user32.lib

# macOS
clang -dynamiclib -fobjc-arc -O2 stars_appkit.m -o libstars.dylib -framework AppKit
```

C# needs a class around the functions in C: the file [Stars.cs](own-control/Stars.cs). Its first lines have the commands that build the library. It uses `LibraryImport`, which needs `<AllowUnsafeBlocks>true</AllowUnsafeBlocks>` in the project. C gets a handle for the handler, which keeps it alive until the control says that it is gone. <!-- for: csharp -->

## 4. Mouse, keys and focus

What the mouse can do, the keys must do too. Here a click on a star chooses it. The arrows go one up or down, Home and End go to the ends, and a digit chooses directly.

A control that is dragged has GTK4 follow it with `GtkGestureDrag`: its signal `drag-begin` gives the place of the press, and `drag-update` and `drag-end` give how far the pointer is from there, not where it is.

- A click also takes the focus.
- Tab must stop at the control. Each platform has a word for that, such as `focusable`.
- Give back every key that you have no use for. Otherwise Tab, the shortcuts and Enter do not work while the control has the focus.
- Leave the wheel alone. Otherwise a user who scrolls past it changes the value.

<!-- platforms: input from stars -->

<details>
<summary>Linux, GTK4</summary>

**Rust**

```rust
widget.set_focusable(true);
let click = gtk4::GestureClick::new();
click.connect_pressed(|click, _, x, _| {
    if let Some(widget) = click.widget().and_downcast::<super::Widget>() {
        widget.grab_focus();
        widget.imp().choose((x / 28.0) as i64 + 1);
    }
});
widget.add_controller(click);

let keys = gtk4::EventControllerKey::new();
keys.connect_key_pressed(|keys, key, _, held| {
    let Some(widget) = keys.widget().and_downcast::<super::Widget>() else {
        return glib::Propagation::Proceed;
    };
    let now = i64::from(widget.imp().value.get());
    let wanted = match key {
        // The shortcuts are for others.
        _ if held.intersects(
            gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK,
        ) =>
        {
            return glib::Propagation::Proceed;
        }
        gdk::Key::Left | gdk::Key::Down => now - 1,
        gdk::Key::Right | gdk::Key::Up => now + 1,
        gdk::Key::Home => 0,
        gdk::Key::End => 5,
        _ => match key.to_unicode().and_then(|digit| digit.to_digit(6)) {
            Some(digit) => digit.into(),
            // And so is Tab.
            None => return glib::Propagation::Proceed,
        },
    };
    widget.imp().choose(wanted);
    glib::Propagation::Stop
});
widget.add_controller(keys);
```

**C++ and Go**

```c
static void pressed(GtkGestureClick *click, int count, double x, double y, gpointer data)
{
    (void)click, (void)count, (void)y;
    gtk_widget_grab_focus(data);
    choose(data, (int)(x / 28) + 1);
}

static gboolean key_pressed(GtkEventControllerKey *keys, guint key, guint code,
    GdkModifierType held, gpointer data)
{
    (void)keys, (void)code;
    OwnStars *self = data;
    gunichar digit = gdk_keyval_to_unicode(key);
    // The shortcuts are for others.
    if (held & (GDK_CONTROL_MASK | GDK_ALT_MASK))
        return GDK_EVENT_PROPAGATE;
    if (key == GDK_KEY_Left || key == GDK_KEY_Down)
        choose(self, self->value - 1);
    else if (key == GDK_KEY_Right || key == GDK_KEY_Up)
        choose(self, self->value + 1);
    else if (key == GDK_KEY_Home)
        choose(self, 0);
    else if (key == GDK_KEY_End)
        choose(self, 5);
    else if (digit >= '0' && digit <= '5')
        choose(self, (int)digit - '0');
    else // And so is Tab.
        return GDK_EVENT_PROPAGATE;
    return GDK_EVENT_STOP;
}

static void take_input(OwnStars *self)
{
    gtk_widget_set_focusable(GTK_WIDGET(self), TRUE);
    GtkGesture *click = gtk_gesture_click_new();
    g_signal_connect(click, "pressed", G_CALLBACK(pressed), self);
    gtk_widget_add_controller(GTK_WIDGET(self), GTK_EVENT_CONTROLLER(click));
    GtkEventController *keys = gtk_event_controller_key_new();
    g_signal_connect(keys, "key-pressed", G_CALLBACK(key_pressed), self);
    gtk_widget_add_controller(GTK_WIDGET(self), keys);
}
```

**Python**

```python
def _take_input(self) -> None:
    click = Gtk.GestureClick()
    click.connect("pressed", self._pressed)
    self.add_controller(click)
    keys = Gtk.EventControllerKey()
    keys.connect("key-pressed", self._key_pressed)
    self.add_controller(keys)

def _pressed(self, _: Gtk.GestureClick, _count: int, x: float, _y: float) -> None:
    self.grab_focus()
    self._choose(int(x / 28) + 1)

def _key_pressed(
    self, _: Gtk.EventControllerKey, key: int, _code: int, held: Gdk.ModifierType
) -> bool:
    # The shortcuts are for others.
    if held & (Gdk.ModifierType.CONTROL_MASK | Gdk.ModifierType.ALT_MASK):
        return Gdk.EVENT_PROPAGATE
    keys = {
        "Left": self._value - 1,
        "Down": self._value - 1,
        "Right": self._value + 1,
        "Up": self._value + 1,
        "Home": 0,
        "End": 5,
    }
    digit = chr(Gdk.keyval_to_unicode(key))
    wanted = int(digit) if digit in "012345" else keys.get(Gdk.keyval_name(key))
    # And so is Tab.
    if wanted is None:
        return Gdk.EVENT_PROPAGATE
    self._choose(wanted)
    return Gdk.EVENT_STOP
```

</details>

<details>
<summary>Windows, Win32</summary>

**Rust**

```rust
/// Whether the message was for the control and not for the trackbar.
unsafe fn take_input(
    window: HWND,
    own: *mut Own,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> bool {
    // SAFETY: the caller sees to it.
    unsafe {
        match message {
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                let _ = SetFocus(Some(window));
                let x = i32::from(lparam.0 as i16) * 96 / GetDpiForWindow(window) as i32;
                choose(window, own, x / 28 + 1);
            }
            // '0' to '5'. The trackbar has the arrows, and Home and End.
            WM_KEYDOWN
                if (0x30..=0x35).contains(&wparam.0) && GetKeyState(VK_CONTROL.0.into()) >= 0 =>
            {
                choose(window, own, wparam.0 as i32 - 0x30);
            }
            // The wheel scrolls what is around the control and does not change it.
            WM_MOUSEWHEEL => {
                DefWindowProcW(window, message, wparam, lparam);
            }
            _ => return false,
        }
    }
    true
}
```

**C++ and Go**

```c
// Whether the message was for the control and not for the trackbar.
static BOOL take_input(HWND window, struct own *own, UINT message, WPARAM wparam, LPARAM lparam)
{
    switch (message) {
    case WM_LBUTTONDOWN:
    case WM_LBUTTONDBLCLK:
        SetFocus(window);
        choose(window, own, MulDiv((short)LOWORD(lparam), 96, (int)GetDpiForWindow(window)) / 28 + 1);
        return TRUE;
    case WM_KEYDOWN:
        // The trackbar has the arrows, and Home and End.
        if (wparam < '0' || wparam > '5' || GetKeyState(VK_CONTROL) < 0)
            return FALSE;
        choose(window, own, (int)wparam - '0');
        return TRUE;
    case WM_MOUSEWHEEL:
        // The wheel scrolls what is around the control and does not change it.
        DefWindowProcW(window, message, wparam, lparam);
        return TRUE;
    }
    return FALSE;
}
```

**Python**

```python
def _take_input(self, message: int, wparam: int, lparam: int) -> bool:
    """Whether the message was for the control and not for the trackbar."""
    if message in (WM_LBUTTONDOWN, WM_LBUTTONDBLCLK):
        user32.SetFocus(self.widget)
        x = ctypes.c_short(lparam).value * 96 / user32.GetDpiForWindow(self.widget)
        self._choose(int(x // 28) + 1)
    elif message == WM_KEYDOWN and ord("0") <= wparam <= ord("5"):
        # The trackbar has the arrows, and Home and End.
        control = 0x11
        if user32.GetKeyState(control) < 0:
            return False
        self._choose(wparam - ord("0"))
    elif message == WM_MOUSEWHEEL:
        # The wheel scrolls what is around the control and does not change it.
        user32.DefWindowProcW(self.widget, message, wparam, lparam)
    else:
        return False
    return True
```

</details>

<details>
<summary>macOS, AppKit</summary>

**Rust**

```rust
#[unsafe(method(acceptsFirstResponder))]
fn accepts_first_responder(&self) -> bool {
    self.ivars().is_enabled.get()
}

#[unsafe(method(mouseDown:))]
fn mouse_down(&self, event: &NSEvent) {
    if let Some(window) = self.window() {
        window.makeFirstResponder(Some(self));
    }
    let place = self.convertPoint_fromView(event.locationInWindow(), None);
    self.choose((place.x / 28.0) as i64 + 1);
}

#[unsafe(method(keyDown:))]
fn key_down(&self, event: &NSEvent) {
    let now = i64::from(self.ivars().value.get());
    let digit = event.characters().and_then(|keys| keys.to_string().parse().ok());
    match (event.keyCode(), digit) {
        // Left and down, right and up, Home, End.
        (123 | 125, _) => self.choose(now - 1),
        (124 | 126, _) => self.choose(now + 1),
        (115, _) => self.choose(0),
        (119, _) => self.choose(5),
        (_, Some(digit @ 0..=5)) => self.choose(digit),
        // Tab and the shortcuts are for others.
        // SAFETY: with what this method was called with.
        _ => unsafe { msg_send![super(self), keyDown: event] },
    }
}
```

**C++ and Go**

```objc
- (BOOL)acceptsFirstResponder
{
    return self.isEnabled;
}

- (void)mouseDown:(NSEvent *)event
{
    [self.window makeFirstResponder:self];
    NSPoint place = [self convertPoint:event.locationInWindow fromView:nil];
    [self choose:(int)(place.x / 28) + 1];
}

- (void)keyDown:(NSEvent *)event
{
    NSString *text = event.characters;
    unichar digit = text.length == 1 ? [text characterAtIndex:0] : 0;
    switch (event.keyCode) {
    case 123: // Left
    case 125: // Down
        return [self choose:self.value - 1];
    case 124: // Right
    case 126: // Up
        return [self choose:self.value + 1];
    case 115: // Home
        return [self choose:0];
    case 119: // End
        return [self choose:5];
    }
    if (digit >= '0' && digit <= '5')
        return [self choose:digit - '0'];
    // Tab and the shortcuts are for others.
    [super keyDown:event];
}
```

**Python**

```python
def acceptsFirstResponder(self) -> bool:
    return self._is_enabled

def mouseDown_(self, event: NSEvent) -> None:
    self.window().makeFirstResponder_(self)
    place = self.convertPoint_fromView_(event.locationInWindow(), None)
    self.choose_(int(place.x // 28) + 1)

def keyDown_(self, event: NSEvent) -> None:
    down, up = self._value - 1, self._value + 1
    # Left and down, right and up, Home, End.
    keys = {123: down, 125: down, 124: up, 126: up, 115: 0, 119: 5}
    digits = {str(digit): digit for digit in range(6)}
    wanted = keys.get(event.keyCode(), digits.get(event.characters()))
    if wanted is None:
        # Tab and the shortcuts are for others.
        objc.super(OwnStars, self).keyDown_(event)
    else:
        self.choose_(wanted)
```

</details>

<details>
<summary>Browser</summary>

**JavaScript**

```javascript
#takeInput() {
  this.addEventListener('pointerdown', (event) => {
    if (event.button === 0) this.#choose(Math.floor(event.offsetX / 28) + 1);
  });
  this.addEventListener('keydown', (event) => {
    if (event.ctrlKey || event.altKey || event.metaKey) return;
    const wanted = {
      ArrowLeft: this.value - 1, ArrowDown: this.value - 1,
      ArrowRight: this.value + 1, ArrowUp: this.value + 1,
      Home: 0, End: 5, 0: 0, 1: 1, 2: 2, 3: 3, 4: 4, 5: 5,
    }[event.key];
    // Tab and the shortcuts are for others.
    if (wanted === undefined) return;
    event.preventDefault();
    this.#choose(wanted);
  });
}
```

</details>

<!-- end platforms -->

## 5. A name for screen readers

A screen reader sees no stars. Tell it four things: what the control is (a slider), what it is called ("Rating"), its value, and that it is disabled. A slider can also be set from there, so the control takes a value from the screen reader as it takes one from the keys.

On Windows the trackbar says its value in per cent: three stars are 60 %. On the other platforms the control gives a text, such as "3 of 5".

With GTK4 the class of the widget also has to implement `GtkAccessibleRange`, as the one of section 3 does. Without that interface a screen reader gets no value, and nothing says so.

Name the control and not the host. The focus is in the control, and its name is what is read out. Give the host no `accessible_label`: a screen reader would then meet the name twice.

<!-- platforms: names from stars -->

<details>
<summary>Linux, GTK4</summary>

**Rust**

```rust
    // The role is in `class_init`. The value follows in `show`.
    widget.update_property(&[
        accessible::Property::Label(name),
        accessible::Property::ValueMin(0.0),
        accessible::Property::ValueMax(5.0),
    ]);

/// A screen reader can set the value, too.
impl AccessibleRangeImpl for Widget {
    fn set_current_value(&self, value: f64) -> bool {
        self.choose(value.round() as i64);
        true
    }
}
```

**C++ and Go**

```c
// The role is in `own_stars_class_init`. The value follows in `stars_show`.
static void set_name(OwnStars *self, const char *name)
{
    gtk_accessible_update_property(GTK_ACCESSIBLE(self), GTK_ACCESSIBLE_PROPERTY_LABEL, name,
        GTK_ACCESSIBLE_PROPERTY_VALUE_MIN, 0.0, GTK_ACCESSIBLE_PROPERTY_VALUE_MAX, 5.0, -1);
}

// A screen reader can set the value, too.
static gboolean set_current_value(GtkAccessibleRange *range, double value)
{
    choose(OWN_STARS(range), (int)round(value));
    return TRUE;
}

static void use_range(GtkAccessibleRangeInterface *range)
{
    range->set_current_value = set_current_value;
}
```

**Python**

```python
# The role is in `__init__`. The value follows in `show`.
def _set_name(self, name: str) -> None:
    self.update_property(
        [
            Gtk.AccessibleProperty.LABEL,
            Gtk.AccessibleProperty.VALUE_MIN,
            Gtk.AccessibleProperty.VALUE_MAX,
        ],
        [name, 0.0, 5.0],
    )

def do_set_current_value(self, value: float) -> bool:
    """A screen reader can set the value, too."""
    self._choose(round(value))
    return True
```

</details>

<details>
<summary>Windows, Win32</summary>

**Rust**

```rust
/// That it is a slider, and its value, a screen reader gets from the trackbar.
fn set_name(window: HWND, name: &str) {
    let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
    // SAFETY: the name ends with a zero and lives until the call returns.
    unsafe {
        if let Ok(names) =
            CoCreateInstance::<_, IAccPropServices>(&CAccPropServices, None, CLSCTX_INPROC_SERVER)
        {
            let (object, name) = (OBJID_CLIENT.0 as u32, PCWSTR(name.as_ptr()));
            let _ = names.SetHwndPropStr(window, object, CHILDID_SELF, PROPID_ACC_NAME, name);
        }
    }
}
```

**C++ and Go**

```c
// That it is a slider, and its value, a screen reader gets from the trackbar.
static void set_name(HWND window, const char *name)
{
    IAccPropServices *names;
    WCHAR text[128];
    MultiByteToWideChar(CP_UTF8, 0, name, -1, text, 128);
    if (SUCCEEDED(CoCreateInstance(&CLSID_AccPropServices, NULL, CLSCTX_INPROC_SERVER,
            &IID_IAccPropServices, (void **)&names))) {
        IAccPropServices_SetHwndPropStr(names, window, (DWORD)OBJID_CLIENT, CHILDID_SELF,
            PROPID_ACC_NAME, text);
        IAccPropServices_Release(names);
    }
}
```

**Python**

```python
def _set_name(self, name: str) -> None:
    """That it is a slider, and its value, a screen reader gets from the
    trackbar."""

    def guid(text: str) -> Any:
        return (ctypes.c_byte * 16).from_buffer_copy(uuid.UUID(text).bytes_le)

    services, in_process = POINTER(), 1
    class_id = guid("b5f8350b-0548-48b1-a6ee-88bd00b4a5e7")  # CLSID_AccPropServices
    interface = guid("6e26e776-04f0-495d-80e4-3330352e3169")  # IID_IAccPropServices
    failed = ole32.CoCreateInstance(
        class_id, None, in_process, interface, byref(services)
    )
    if failed:
        return
    # The methods of an interface have numbers. This one is SetHwndPropStr.
    set_text = ctypes.WINFUNCTYPE(
        *(INT, HWND, DWORD, DWORD, _Guid, wintypes.LPCWSTR)
    )(7, "SetHwndPropStr")
    client, itself = 0xFFFFFFFC, 0
    its_name = _Guid(
        guid("608d3df8-8128-4aa7-a428-f55e49267291")
    )  # PROPID_ACC_NAME
    set_text(services, self.widget, client, itself, its_name, name)
    ctypes.WINFUNCTYPE(DWORD)(2, "Release")(services)
```

</details>

<details>
<summary>macOS, AppKit</summary>

**Rust**

```rust
// For VoiceOver.
#[unsafe(method(isAccessibilityElement))]
fn is_accessibility_element(&self) -> bool {
    true
}

#[unsafe(method(isAccessibilityEnabled))]
fn is_accessibility_enabled(&self) -> bool {
    self.ivars().is_enabled.get()
}

#[unsafe(method_id(accessibilityRole))]
fn accessibility_role(&self) -> Option<Retained<NSString>> {
    // SAFETY: a constant of AppKit.
    Some(unsafe { NSAccessibilitySliderRole }.to_owned())
}

#[unsafe(method_id(accessibilityLabel))]
fn accessibility_label(&self) -> Option<Retained<NSString>> {
    Some(self.ivars().name.clone())
}

#[unsafe(method_id(accessibilityValue))]
fn accessibility_value(&self) -> Option<Retained<AnyObject>> {
    Some(NSNumber::new_u32(self.ivars().value.get()).into())
}

#[unsafe(method_id(accessibilityValueDescription))]
fn accessibility_value_description(&self) -> Option<Retained<NSString>> {
    Some(NSString::from_str(&format!("{} of 5", self.ivars().value.get())))
}

#[unsafe(method(accessibilityPerformIncrement))]
fn accessibility_perform_increment(&self) -> bool {
    self.choose(i64::from(self.ivars().value.get()) + 1);
    true
}

#[unsafe(method(accessibilityPerformDecrement))]
fn accessibility_perform_decrement(&self) -> bool {
    self.choose(i64::from(self.ivars().value.get()) - 1);
    true
}
```

**C++ and Go**

```objc
// For VoiceOver. The value follows in `show`.
- (void)setName:(const char *)name
{
    self.accessibilityElement = YES;
    self.accessibilityRole = NSAccessibilitySliderRole;
    self.accessibilityLabel = @(name);
    // A view that is no control of AppKit is disabled for VoiceOver until it says otherwise.
    self.accessibilityEnabled = YES;
}

- (BOOL)accessibilityPerformIncrement
{
    [self choose:self.value + 1];
    return YES;
}

- (BOOL)accessibilityPerformDecrement
{
    [self choose:self.value - 1];
    return YES;
}
```

**Python**

```python
def setName_(self, name: str) -> None:
    """For VoiceOver. The value follows in `show_`."""
    self.setAccessibilityElement_(True)
    self.setAccessibilityRole_(NSAccessibilitySliderRole)
    self.setAccessibilityLabel_(name)
    # A view that is no control of AppKit is disabled for VoiceOver until it says
    # otherwise.
    self.setAccessibilityEnabled_(True)

def accessibilityPerformIncrement(self) -> bool:
    self.choose_(self._value + 1)
    return True

def accessibilityPerformDecrement(self) -> bool:
    self.choose_(self._value - 1)
    return True
```

</details>

<details>
<summary>Browser</summary>

**JavaScript**

```javascript
// The name is set in `makeStars`, and the value in `attributeChangedCallback`.
#setRole() {
  this.tabIndex = 0;
  this.role = 'slider';
  this.ariaValueMin = 0;
  this.ariaValueMax = 5;
}
```

</details>

<!-- end platforms -->

## 6. Draw

The function that draws gets the size and the state, and draws all of it. It changes nothing and does not wait. The platform calls it when it needs a picture. After a change, ask for a new picture (`queue_draw`, `InvalidateRect`, `setNeedsDisplay`) and return. Several changes before the next picture cost one drawing.

- **Scale.** Think in logical pixels. GTK and AppKit bring them to the scale of the screen. On Windows and in a canvas you multiply yourself, and ask for the scale each time: the window may be on another screen by now.
- **Smooth edges.** On Windows, GDI has none. GDI+ has.
- **No flicker.** On Windows, draw beside the screen first.

<!-- platforms: drawing from stars -->

<details>
<summary>Linux, GTK4</summary>

**Rust**

```rust
/// Draws five stars of 24 by 24, 28 from one to the next, in logical pixels: GTK
/// brings them to the scale of the screen.
fn draw(snapshot: &gtk4::Snapshot, color: &gdk::RGBA, filled: f64) {
    let line = gsk::Stroke::new(1.5);
    line.set_line_join(gsk::LineJoin::Round);
    for star in 0..5 {
        let path = gsk::PathBuilder::new();
        for corner in 0..10 {
            // The first one is at the top, and each second one further inside.
            let angle = (corner as f32 * 36.0 - 90.0).to_radians();
            let radius = if corner % 2 == 0 { 10.5 } else { 4.8 };
            let x = 28.0 * star as f32 + 12.0 + radius * angle.cos();
            let y = 12.6 + radius * angle.sin();
            match corner {
                0 => path.move_to(x, y),
                _ => path.line_to(x, y),
            }
        }
        path.close();
        let path = path.to_path();
        // One that is just being filled is seen through.
        let part = (filled as f32 - star as f32).clamp(0.0, 1.0);
        let inside = color.with_alpha(color.alpha() * part);
        snapshot.append_fill(&path, gsk::FillRule::Winding, &inside);
        snapshot.append_stroke(&path, &line, color);
    }
}
```

**C++ and Go**

```c
// Draws five stars of 24 by 24, 28 from one to the next, in logical pixels: GTK brings them
// to the scale of the screen.
static void draw(GtkSnapshot *snapshot, const GdkRGBA *color, double filled)
{
    GskStroke *line = gsk_stroke_new(1.5f);
    gsk_stroke_set_line_join(line, GSK_LINE_JOIN_ROUND);
    for (int star = 0; star < 5; star++) {
        GskPathBuilder *builder = gsk_path_builder_new();
        for (int corner = 0; corner < 10; corner++) {
            // The first one is at the top, and each second one further inside.
            double angle = (corner * 36 - 90) * G_PI / 180, radius = corner % 2 ? 4.8 : 10.5;
            float x = (float)(28 * star + 12 + radius * cos(angle));
            float y = (float)(12.6 + radius * sin(angle));
            if (corner == 0)
                gsk_path_builder_move_to(builder, x, y);
            else
                gsk_path_builder_line_to(builder, x, y);
        }
        gsk_path_builder_close(builder);
        GskPath *path = gsk_path_builder_free_to_path(builder);
        // One that is just being filled is seen through.
        GdkRGBA inside = *color;
        inside.alpha *= (float)CLAMP(filled - star, 0, 1);
        gtk_snapshot_append_fill(snapshot, path, GSK_FILL_RULE_WINDING, &inside);
        gtk_snapshot_append_stroke(snapshot, path, line, color);
        gsk_path_unref(path);
    }
    gsk_stroke_free(line);
}
```

**Python**

```python
def _draw(snapshot: Gtk.Snapshot, color: Gdk.RGBA, filled: float) -> None:
    """Draws five stars of 24 by 24, 28 from one to the next, in logical pixels: GTK
    brings them to the scale of the screen."""
    line = Gsk.Stroke.new(1.5)
    line.set_line_join(Gsk.LineJoin.ROUND)
    for star in range(5):
        path = Gsk.PathBuilder.new()
        for corner in range(10):
            # The first one is at the top, and each second one further inside.
            angle = math.radians(corner * 36 - 90)
            radius = 4.8 if corner % 2 else 10.5
            x = 28 * star + 12 + radius * math.cos(angle)
            y = 12.6 + radius * math.sin(angle)
            path.line_to(x, y) if corner else path.move_to(x, y)
        path.close()
        shape = path.to_path()
        # One that is just being filled is seen through.
        inside = color.copy()
        inside.alpha *= min(max(filled - star, 0), 1)
        snapshot.append_fill(shape, Gsk.FillRule.WINDING, inside)
        snapshot.append_stroke(shape, line, color)
```

</details>

<details>
<summary>Windows, Win32</summary>

**Rust**

```rust
fn draw(window: HWND, context: HDC, filled: f64) {
    // SAFETY: takes handles that are valid, and places that live until each call returns.
    unsafe {
        let (mut area, mut picture) = (RECT::default(), HDC::default());
        let _ = GetClientRect(window, &mut area);
        // First beside the screen, or it would flicker.
        let buffer = BeginBufferedPaint(context, &area, BPBF_COMPATIBLEBITMAP, None, &mut picture);
        // The background of the window around it, also if that is dark.
        if let Ok(host) = GetParent(window) {
            let background = send(
                host,
                WM_CTLCOLORSTATIC,
                picture.0 as usize,
                window.0 as isize,
            );
            FillRect(picture, &area, HBRUSH(background as *mut _));
        }
        draw_stars(window, picture, filled);
        // Windows hides it until the user takes the keyboard.
        let hides = send(window, WM_QUERYUISTATE, 0, 0) as u32 & UISF_HIDEFOCUS != 0;
        if GetFocus() == window && !hides {
            let _ = DrawFocusRect(picture, &area);
        }
        let _ = EndBufferedPaint(buffer, true);
    }
}

/// Draws five stars of 24 by 24, 28 from one to the next, in logical pixels, with GDI+,
/// as GDI has no smooth edges.
fn draw_stars(window: HWND, context: HDC, filled: f64) {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        let input = gdi::GdiplusStartupInput {
            GdiplusVersion: 1,
            ..Default::default()
        };
        let mut token = 0;
        // SAFETY: both live until the call returns. It stays started until the program ends.
        unsafe { gdi::GdiplusStartup(&mut token, &input, std::ptr::null_mut()) };
    });
    let [red, green, blue] = color_of(window, context);
    let color = |alpha: u8| u32::from_be_bytes([alpha, red, green, blue]);
    // SAFETY: takes handles that are valid, and places that live until each call returns.
    // What GDI+ makes is deleted once. What it cannot make is null, which it refuses.
    unsafe {
        let scale = GetDpiForWindow(window) as f32 / 96.0;
        let (mut graphics, mut pen) = (std::ptr::null_mut(), std::ptr::null_mut());
        gdi::GdipCreateFromHDC(context, &mut graphics);
        gdi::GdipSetSmoothingMode(graphics, gdi::SmoothingModeAntiAlias);
        gdi::GdipCreatePen1(color(255), 1.5 * scale, gdi::UnitPixel, &mut pen);
        gdi::GdipSetPenLineJoin(pen, gdi::LineJoinRound);
        for star in 0..5 {
            let corners: [gdi::PointF; 10] = std::array::from_fn(|corner| {
                // The first one is at the top, and each second one further inside.
                let angle = (corner as f32 * 36.0 - 90.0).to_radians();
                let radius = if corner % 2 == 0 { 10.5 } else { 4.8 };
                gdi::PointF {
                    X: scale * (28.0 * star as f32 + 12.0 + radius * angle.cos()),
                    Y: scale * (12.6 + radius * angle.sin()),
                }
            });
            // One that is just being filled is seen through.
            let inside = color((255.0 * (filled - f64::from(star)).clamp(0.0, 1.0)) as u8);
            let mut brush = std::ptr::null_mut();
            gdi::GdipCreateSolidFill(inside, &mut brush);
            let winding = gdi::FillModeWinding;
            gdi::GdipFillPolygon(graphics, brush.cast(), corners.as_ptr(), 10, winding);
            gdi::GdipDrawPolygon(graphics, pen, corners.as_ptr(), 10);
            gdi::GdipDeleteBrush(brush.cast());
        }
        gdi::GdipDeletePen(pen);
        gdi::GdipDeleteGraphics(graphics);
    }
}
```

**C++ and Go**

```c
// From GDI+, whose header is for C++ alone. GDI itself has no smooth edges.
typedef struct { float x, y; } point;
int WINAPI GdiplusStartup(ULONG_PTR *token, const void *input, void *output);
int WINAPI GdipCreateFromHDC(HDC context, void **graphics);
int WINAPI GdipSetSmoothingMode(void *graphics, int mode);
int WINAPI GdipCreatePen1(DWORD color, float width, int unit, void **pen);
int WINAPI GdipSetPenLineJoin(void *pen, int join);
int WINAPI GdipCreateSolidFill(DWORD color, void **brush);
int WINAPI GdipFillPolygon(void *graphics, void *brush, const point *points, int count, int mode);
int WINAPI GdipDrawPolygon(void *graphics, void *pen, const point *points, int count);
int WINAPI GdipDeleteBrush(void *brush);
int WINAPI GdipDeletePen(void *pen);
int WINAPI GdipDeleteGraphics(void *graphics);
enum { ANTI_ALIAS = 4, UNIT_PIXEL = 2, JOIN_ROUND = 2, FILL_WINDING = 1 };

// Draws five stars of 24 by 24, 28 from one to the next, in logical pixels.
static void draw_stars(HWND window, HDC context, double filled)
{
    static ULONG_PTR token;
    const struct { UINT32 version; void *callback; BOOL no_thread, no_codecs; } input = {1, NULL, FALSE, FALSE};
    float scale = (float)GetDpiForWindow(window) / 96;
    DWORD color = color_of(window, context);
    void *graphics = NULL, *pen = NULL;
    int star, corner;
    // It stays started until the program ends.
    if (token == 0)
        GdiplusStartup(&token, &input, NULL);
    GdipCreateFromHDC(context, &graphics);
    GdipSetSmoothingMode(graphics, ANTI_ALIAS);
    GdipCreatePen1(0xFF000000 | color, 1.5f * scale, UNIT_PIXEL, &pen);
    GdipSetPenLineJoin(pen, JOIN_ROUND);
    for (star = 0; star < 5; star++) {
        // One that is just being filled is seen through.
        DWORD part = (DWORD)(255 * max(0, min(filled - star, 1)));
        void *brush = NULL;
        point corners[10];
        for (corner = 0; corner < 10; corner++) {
            // The first one is at the top, and each second one further inside.
            double angle = (corner * 36 - 90) * 3.14159265 / 180, radius = corner % 2 ? 4.8 : 10.5;
            corners[corner].x = scale * (float)(28 * star + 12 + radius * cos(angle));
            corners[corner].y = scale * (float)(12.6 + radius * sin(angle));
        }
        GdipCreateSolidFill(part << 24 | color, &brush);
        GdipFillPolygon(graphics, brush, corners, 10, FILL_WINDING);
        GdipDrawPolygon(graphics, pen, corners, 10);
        GdipDeleteBrush(brush);
    }
    GdipDeletePen(pen);
    GdipDeleteGraphics(graphics);
}

static void draw(HWND window, HDC context, double filled)
{
    RECT area;
    HDC picture;
    HPAINTBUFFER buffer;
    HBRUSH background;
    GetClientRect(window, &area);
    // First beside the screen, or it would flicker.
    buffer = BeginBufferedPaint(context, &area, BPBF_COMPATIBLEBITMAP, NULL, &picture);
    if (buffer == NULL)
        return;
    // The background of the window around it, also if that is dark.
    background = (HBRUSH)SendMessageW(
        GetParent(window), WM_CTLCOLORSTATIC, (WPARAM)picture, (LPARAM)window);
    FillRect(picture, &area, background);
    draw_stars(window, picture, filled);
    // Windows hides it until the user takes the keyboard.
    if (GetFocus() == window && !(SendMessageW(window, WM_QUERYUISTATE, 0, 0) & UISF_HIDEFOCUS))
        DrawFocusRect(picture, &area);
    EndBufferedPaint(buffer, TRUE);
}
```

**Python**

```python
def _draw(self, context: int) -> None:
    area, picture, compatible = RECT(), HDC(), 0
    user32.GetClientRect(self.widget, byref(area))
    # First beside the screen, or it would flicker.
    buffer = uxtheme.BeginBufferedPaint(
        context, byref(area), compatible, None, byref(picture)
    )
    if not buffer or picture.value is None:
        return
    # The background of the window around it, also if that is dark.
    around = user32.GetParent(self.widget)
    background = user32.SendMessageW(
        around, WM_CTLCOLORSTATIC, picture.value, self.widget
    )
    user32.FillRect(picture, byref(area), background)
    self._draw_stars(picture.value)
    # Windows hides it until the user takes the keyboard.
    hides = user32.SendMessageW(self.widget, WM_QUERYUISTATE, 0, 0) & 1
    if user32.GetFocus() == self.widget and not hides:
        user32.DrawFocusRect(picture, byref(area))
    uxtheme.EndBufferedPaint(buffer, True)

def _draw_stars(self, context: int) -> None:
    """Draws five stars of 24 by 24, 28 from one to the next, in logical pixels,
    with GDI+, as GDI has no smooth edges."""
    _start_gdiplus()
    color = self._color(context)
    scale = user32.GetDpiForWindow(self.widget) / 96
    graphics, pen, brush = POINTER(), POINTER(), POINTER()
    anti_alias, pixels, round_joins, winding = 4, 2, 2, 1
    gdiplus.GdipCreateFromHDC(context, byref(graphics))
    gdiplus.GdipSetSmoothingMode(graphics, anti_alias)
    gdiplus.GdipCreatePen1(255 << 24 | color, 1.5 * scale, pixels, byref(pen))
    gdiplus.GdipSetPenLineJoin(pen, round_joins)
    for star in range(5):
        corners = (FLOAT * 20)()
        for corner in range(10):
            # The first one is at the top, and each second one further inside.
            angle = math.radians(corner * 36 - 90)
            radius = 4.8 if corner % 2 else 10.5
            x = 28 * star + 12 + radius * math.cos(angle)
            y = 12.6 + radius * math.sin(angle)
            corners[2 * corner : 2 * corner + 2] = [scale * x, scale * y]
        # One that is just being filled is seen through.
        part = int(255 * min(max(self._filled - star, 0), 1))
        gdiplus.GdipCreateSolidFill(part << 24 | color, byref(brush))
        gdiplus.GdipFillPolygon(graphics, brush, corners, 10, winding)
        gdiplus.GdipDrawPolygon(graphics, pen, corners, 10)
        gdiplus.GdipDeleteBrush(brush)
    gdiplus.GdipDeletePen(pen)
    gdiplus.GdipDeleteGraphics(graphics)
```

</details>

<details>
<summary>macOS, AppKit</summary>

**Rust**

```rust
/// Draws five stars of 24 by 24, 28 from one to the next, in points: AppKit brings them to
/// the scale of the screen.
fn draw(filled: f64, is_enabled: bool) {
    let color = color(is_enabled);
    for star in 0..5 {
        let path = NSBezierPath::new();
        path.setLineWidth(1.5);
        path.setLineJoinStyle(NSLineJoinStyle::Round);
        for corner in 0..10 {
            // The first one is at the top, and each second one further inside.
            let angle = (f64::from(corner) * 36.0 - 90.0).to_radians();
            let radius = if corner % 2 == 0 { 10.5 } else { 4.8 };
            let x = 28.0 * f64::from(star) + 12.0 + radius * angle.cos();
            let place = NSPoint::new(x, 12.6 + radius * angle.sin());
            match corner {
                0 => path.moveToPoint(place),
                _ => path.lineToPoint(place),
            }
        }
        path.closePath();
        // One that is just being filled is seen through.
        let part = (filled - f64::from(star)).clamp(0.0, 1.0);
        color.colorWithAlphaComponent(part).set();
        path.fill();
        color.set();
        path.stroke();
    }
}
```

**C++ and Go**

```objc
// Draws five stars of 24 by 24, 28 from one to the next, in points: AppKit brings them to the
// scale of the screen.
static void draw(double filled, BOOL is_enabled)
{
    NSColor *line = color(is_enabled);
    for (int star = 0; star < 5; star++) {
        NSBezierPath *path = [NSBezierPath bezierPath];
        path.lineWidth = 1.5;
        path.lineJoinStyle = NSLineJoinStyleRound;
        for (int corner = 0; corner < 10; corner++) {
            // The first one is at the top, and each second one further inside.
            double angle = (corner * 36 - 90) * M_PI / 180, radius = corner % 2 ? 4.8 : 10.5;
            NSPoint place = NSMakePoint(28 * star + 12 + radius * cos(angle), 12.6 + radius * sin(angle));
            if (corner == 0)
                [path moveToPoint:place];
            else
                [path lineToPoint:place];
        }
        [path closePath];
        // One that is just being filled is seen through.
        [[line colorWithAlphaComponent:MAX(0, MIN(filled - star, 1))] set];
        [path fill];
        [line set];
        [path stroke];
    }
}
```

**Python**

```python
def _draw(filled: float, is_enabled: bool) -> None:
    """Draws five stars of 24 by 24, 28 from one to the next, in points: AppKit brings
    them to the scale of the screen."""
    color = _color(is_enabled)
    for star in range(5):
        path = NSBezierPath.bezierPath()
        path.setLineWidth_(1.5)
        path.setLineJoinStyle_(NSLineJoinStyleRound)
        for corner in range(10):
            # The first one is at the top, and each second one further inside.
            angle = math.radians(corner * 36 - 90)
            radius = 4.8 if corner % 2 else 10.5
            x = 28 * star + 12 + radius * math.cos(angle)
            y = 12.6 + radius * math.sin(angle)
            path.lineToPoint_((x, y)) if corner else path.moveToPoint_((x, y))
        path.closePath()
        # One that is just being filled is seen through.
        color.colorWithAlphaComponent_(min(max(filled - star, 0), 1)).set()
        path.fill()
        color.set()
        path.stroke()
```

</details>

<details>
<summary>Browser</summary>

**JavaScript**

```javascript
// Draws five stars of 24 by 24, 28 from one to the next, in pixels of CSS. A canvas has
// pixels of its own: it needs as many as the screen has there.
#draw() {
  const scale = window.devicePixelRatio;
  this.#canvas.width = Math.round(136 * scale);
  this.#canvas.height = Math.round(24 * scale);
  const context = this.#canvas.getContext('2d');
  context.scale(scale, scale);
  // What the style above says, as it is now: a canvas does not follow it.
  const { color } = getComputedStyle(this);
  context.fillStyle = color;
  context.strokeStyle = color;
  context.lineWidth = 1.5;
  context.lineJoin = 'round';
  for (let star = 0; star < 5; star += 1) {
    context.beginPath();
    for (let corner = 0; corner < 10; corner += 1) {
      // The first one is at the top, and each second one further inside.
      const angle = ((corner * 36 - 90) * Math.PI) / 180;
      const radius = corner % 2 === 0 ? 10.5 : 4.8;
      context.lineTo(
        28 * star + 12 + radius * Math.cos(angle),
        12.6 + radius * Math.sin(angle),
      );
    }
    context.closePath();
    // One that is just being filled is seen through.
    context.globalAlpha = Math.min(Math.max(this.#filled - star, 0), 1);
    context.fill();
    context.globalAlpha = 1;
    context.stroke();
  }
}
```

</details>

<!-- end platforms -->

## 7. The colours of the platform

Do not write down a colour. Ask the platform for one of its own, each time you draw. Then the control is right in a dark window, with a contrast theme, and in the accent colour that the user has chosen.

The control also needs a look for "disabled", and a ring for the focus. Take that of the platform. On Windows and in GTK it shows only once the user works with the keys. On Windows ask for a new picture when the focus comes or goes.

<!-- platforms: colors from stars -->

<details>
<summary>Linux, GTK4</summary>

**Rust**

```rust
/// The colours are those of the theme, also when it changes, because GTK gives them to
/// the widget by its name in CSS. It draws the outline by itself.
fn follow_the_theme(display: &gdk::Display) {
    thread_local!(static STYLE: gtk4::CssProvider = {
        let style = gtk4::CssProvider::new();
        style.load_from_string(
            // Nearer to the text, so that it is light enough where the theme is dark.
            "own-stars { color: mix(@theme_selected_bg_color, @theme_fg_color, 0.3); }
             own-stars:disabled { color: @insensitive_fg_color; }
             own-stars:focus-visible { outline: 2px solid alpha(currentColor, 0.5);
                 outline-offset: 3px; border-radius: 4px; }",
        );
        style
    });
    let priority = gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION;
    // Without effect for one that is there already.
    STYLE.with(|style| gtk4::style_context_add_provider_for_display(display, style, priority));
}
```

**C++ and Go**

```c
// The colours are those of the theme, also when it changes, because GTK gives them to the
// widget by its name in CSS. It draws the outline by itself.
static void follow_the_theme(GdkDisplay *display)
{
    static GtkCssProvider *style;
    if (style == NULL) {
        style = gtk_css_provider_new();
        // Nearer to the text, so that it is light enough where the theme is dark.
        gtk_css_provider_load_from_string(style,
            "own-stars { color: mix(@theme_selected_bg_color, @theme_fg_color, 0.3); }"
            "own-stars:disabled { color: @insensitive_fg_color; }"
            "own-stars:focus-visible { outline: 2px solid alpha(currentColor, 0.5);"
            "    outline-offset: 3px; border-radius: 4px; }");
    }
    // Without effect for one that is there already.
    gtk_style_context_add_provider_for_display(
        display, GTK_STYLE_PROVIDER(style), GTK_STYLE_PROVIDER_PRIORITY_APPLICATION);
}
```

**Python**

```python
# The colours are those of the theme, also when it changes, because GTK gives them to
# the widget by its name in CSS. It draws the outline by itself.
_STYLE = Gtk.CssProvider()
_STYLE.load_from_string(
    # Nearer to the text, so that it is light enough where the theme is dark.
    """own-stars { color: mix(@theme_selected_bg_color, @theme_fg_color, 0.3); }
    own-stars:disabled { color: @insensitive_fg_color; }
    own-stars:focus-visible { outline: 2px solid alpha(currentColor, 0.5);
        outline-offset: 3px; border-radius: 4px; }"""
)


def _follow_the_theme(display: Gdk.Display) -> None:
    priority = Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION
    # Without effect for one that is there already.
    Gtk.StyleContext.add_provider_for_display(display, _STYLE, priority)
```

</details>

<details>
<summary>Windows, Win32</summary>

**Rust**

```rust
/// The colour for the stars, once the window has set those of `context`: red, green and blue.
fn color_of(window: HWND, context: HDC) -> [u8; 3] {
    // SAFETY: takes handles that are valid.
    unsafe {
        let is_enabled = IsWindowEnabled(window).as_bool();
        // Two that are right with a contrast theme as well.
        let color = match is_enabled {
            true => COLOR_HOTLIGHT,
            false => COLOR_GRAYTEXT,
        };
        let [red, green, blue, _] = GetSysColor(color).to_le_bytes();
        // Windows has no colours for a dark application: there the text has another one
        // than elsewhere, and the stars are half as far from white.
        if is_enabled && GetTextColor(context) != COLORREF(GetSysColor(COLOR_WINDOWTEXT)) {
            return [red, green, blue].map(|part| part / 2 + 128);
        }
        [red, green, blue]
    }
}
```

**C++ and Go**

```c
// The colour for the stars, once the window has set those of `context`.
static DWORD color_of(HWND window, HDC context)
{
    // Two that are right with a contrast theme as well.
    COLORREF color = GetSysColor(IsWindowEnabled(window) ? COLOR_HOTLIGHT : COLOR_GRAYTEXT);
    int red = GetRValue(color), green = GetGValue(color), blue = GetBValue(color);
    // Windows has no colours for a dark application: there the text has another one than
    // elsewhere, and the stars are half as far from white.
    if (IsWindowEnabled(window) && GetTextColor(context) != GetSysColor(COLOR_WINDOWTEXT)) {
        red = red / 2 + 128;
        green = green / 2 + 128;
        blue = blue / 2 + 128;
    }
    return (DWORD)(red << 16 | green << 8 | blue);
}
```

**Python**

```python
def _color(self, context: int) -> int:
    """The colour for the stars, once the window has set those of `context`."""
    is_enabled = user32.IsWindowEnabled(self.widget)
    hot_light, gray_text, window_text = 26, 17, 8
    # Two that are right with a contrast theme as well.
    color = user32.GetSysColor(hot_light if is_enabled else gray_text)
    parts = [color & 255, color >> 8 & 255, color >> 16 & 255]
    # Windows has no colours for a dark application: there the text has another one
    # than elsewhere, and the stars are half as far from white.
    text = gdi32.GetTextColor(context)
    if is_enabled and text != user32.GetSysColor(window_text):
        parts = [part // 2 + 128 for part in parts]
    red, green, blue = parts
    return red << 16 | green << 8 | blue
```

</details>

<details>
<summary>macOS, AppKit</summary>

**Rust**

```rust
        /// AppKit draws the ring around this, while the view has the focus.
        #[unsafe(method(drawFocusRingMask))]
        fn draw_focus_ring_mask(&self) {
            let area = self.focusRingMaskBounds();
            NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(area, 4.0, 4.0).fill();
        }

        #[unsafe(method(focusRingMaskBounds))]
        fn focus_ring_mask_bounds(&self) -> NSRect {
            NSInsetRect(self.bounds(), -3.0, -3.0)
        }

/// These are as the window is, light or dark, and AppKit draws again when that changes.
fn color(is_enabled: bool) -> Retained<NSColor> {
    match is_enabled {
        true => NSColor::controlAccentColor(),
        // Not that of a disabled text: one sees through it, and where a line lies over what
        // it goes around, it would be darker.
        false => NSColor::systemGrayColor(),
    }
}
```

**C++ and Go**

```objc
// AppKit draws the ring around this, while the view has the focus.
- (void)drawFocusRingMask
{
    [[NSBezierPath bezierPathWithRoundedRect:self.focusRingMaskBounds xRadius:4 yRadius:4] fill];
}

- (NSRect)focusRingMaskBounds
{
    return NSInsetRect(self.bounds, -3, -3);
}

// These are as the window is, light or dark, and AppKit draws again when that changes.
static NSColor *color(BOOL is_enabled)
{
    // Not that of a disabled text: one sees through it, and where a line lies over what it goes
    // around, it would be darker.
    return is_enabled ? NSColor.controlAccentColor : NSColor.systemGrayColor;
}
```

**Python**

```python
    def drawFocusRingMask(self) -> None:
        """AppKit draws the ring around this, while the view has the focus."""
        area = self.focusRingMaskBounds()
        NSBezierPath.bezierPathWithRoundedRect_xRadius_yRadius_(area, 4, 4).fill()

    def focusRingMaskBounds(self) -> NSRect:
        return NSInsetRect(self.bounds(), -3, -3)

def _color(is_enabled: bool) -> NSColor:
    """These are as the window is, light or dark, and AppKit draws again when that
    changes."""
    # Not that of a disabled text: one sees through it, and where a line lies over what
    # it goes around, it would be darker.
    return NSColor.controlAccentColor() if is_enabled else NSColor.systemGrayColor()
```

</details>

<details>
<summary>Browser</summary>

**JavaScript**

```javascript
// These are names for the colours of the platform, light or dark. The browser knows which,
// if the page has `color-scheme: light dark`, as that of Nativane has.
const colors = `
      :host { color: AccentColor; }
      :host([aria-disabled="true"]) { color: GrayText; }
      :host(:focus) { outline: none; }
      :host(:focus-visible) { outline: 2px solid; outline-offset: 3px; border-radius: 4px; }`;
```

</details>

<!-- end platforms -->

Look at it in both. On Linux start the program with `GTK_THEME=Adwaita:dark`. Windows and macOS have a setting for it, and the tools for developers of a browser too.

## 8. Move, and stop

A new value fills the stars one after the other. An animation has three rules:

- **It ends.** Each picture asks for the next one only while something still moves. A timer that goes on keeps the processor awake, and empties a battery.
- **It goes by the clock,** not by the number of pictures. Else it is twice as fast on a screen with 120 pictures a second.
- **It is off** if the user has switched animations off. Each platform has a setting for that. The new value is then there at once.

The state has the new value from the start. Only the picture comes after, so nobody has to wait for it.

<!-- platforms: animation from stars -->

<details>
<summary>Linux, GTK4</summary>

**Rust**

```rust
/// Fills the stars one after the other, each in 40 ms. The time is that of the picture, so
/// it takes as long on every screen, and nothing runs once `value` is reached.
fn fill(widget: &Widget) {
    let own = widget.imp();
    // Not before it is seen, and not if the user has switched animations off.
    if !widget.is_mapped() || !widget.settings().is_gtk_enable_animations() {
        own.filled.set(own.value.get().into());
        widget.queue_draw();
    } else if !own.is_filling.replace(true) {
        let last = std::cell::Cell::new(None);
        widget.add_tick_callback(move |widget, clock| {
            let own = widget.imp();
            let now = clock.frame_time();
            let step = (now - last.replace(Some(now)).unwrap_or(now)) as f64 / 40_000.0;
            let rest = f64::from(own.value.get()) - own.filled.get();
            // Exactly the value at the end, which a sum would miss by a hair.
            own.filled
                .set(f64::from(own.value.get()) - (rest - rest.clamp(-step, step)));
            widget.queue_draw();
            own.is_filling.set(rest.abs() > step);
            glib::ControlFlow::from(rest.abs() > step)
        });
    }
}
```

**C++ and Go**

```c
// Fills the stars one after the other, each in 40 ms. The time is that of the picture, so it
// takes as long on every screen, and nothing runs once `value` is reached.
static gboolean fill_more(GtkWidget *widget, GdkFrameClock *clock, gpointer data)
{
    (void)data;
    OwnStars *self = OWN_STARS(widget);
    gint64 now = gdk_frame_clock_get_frame_time(clock);
    double step = self->last_picture ? (double)(now - self->last_picture) / 40000.0 : 0;
    double rest = self->value - self->filled;
    self->last_picture = now;
    // Exactly the value at the end, which a sum would miss by a hair.
    self->filled = self->value - (rest - CLAMP(rest, -step, step));
    self->is_filling = fabs(rest) > step;
    gtk_widget_queue_draw(widget);
    return self->is_filling ? G_SOURCE_CONTINUE : G_SOURCE_REMOVE;
}

static void fill(OwnStars *self)
{
    GtkWidget *widget = GTK_WIDGET(self);
    gboolean is_animated;
    g_object_get(gtk_widget_get_settings(widget), "gtk-enable-animations", &is_animated, NULL);
    // Not before it is seen, and not if the user has switched animations off.
    if (!is_animated || !gtk_widget_get_mapped(widget)) {
        self->filled = self->value;
        gtk_widget_queue_draw(widget);
    } else if (!self->is_filling) {
        self->is_filling = TRUE;
        self->last_picture = 0;
        gtk_widget_add_tick_callback(widget, fill_more, NULL, NULL);
    }
}
```

**Python**

```python
def _fill(self) -> None:
    """Fills the stars one after the other, each in 40 ms. The time is that of the
    picture, so it takes as long on every screen, and nothing runs once `value` is
    reached."""
    # Not before it is seen, and not if the user has switched animations off.
    is_animated = self.get_settings().get_property("gtk-enable-animations")
    if not is_animated or not self.get_mapped():
        self._filled = self._value
        self.queue_draw()
    elif not self._is_filling:
        self._is_filling = True
        self._last_picture: int | None = None
        self.add_tick_callback(Stars._fill_more)

def _fill_more(self, clock: Gdk.FrameClock) -> bool:
    now = clock.get_frame_time()
    step = 0.0
    if self._last_picture is not None:
        step = (now - self._last_picture) / 40_000
    self._last_picture = now
    rest = self._value - self._filled
    # Exactly the value at the end, which a sum would miss by a hair.
    self._filled = self._value - (rest - min(max(rest, -step), step))
    self.queue_draw()
    self._is_filling = abs(rest) > step
    return GLib.SOURCE_CONTINUE if self._is_filling else GLib.SOURCE_REMOVE
```

</details>

<details>
<summary>Windows, Win32</summary>

**Rust**

```rust
/// Fills the stars one after the other, each in 40 ms. The timer ends once `value` is
/// reached.
unsafe fn fill_more(window: HWND, own: *mut Own) {
    // SAFETY: the caller sees to it.
    unsafe {
        let now = GetTickCount64();
        let step = (now - (*own).last_picture) as f64 / 40.0;
        let rest = f64::from((*own).value) - (*own).filled;
        (*own).last_picture = now;
        // Exactly the value at the end, which a sum would miss by a hair.
        (*own).filled = f64::from((*own).value) - (rest - rest.clamp(-step, step));
        (*own).is_filling = rest.abs() > step;
        if !(*own).is_filling {
            let _ = KillTimer(Some(window), FILLING);
        }
        let _ = InvalidateRect(Some(window), None, false);
    }
}

unsafe fn fill(window: HWND, own: *mut Own) {
    let mut is_animated = BOOL(0);
    // SAFETY: the caller sees to it, and the answer goes to a place of its type.
    unsafe {
        let place = Some((&raw mut is_animated).cast());
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, place, Default::default());
        // Not before it is seen, and not if the user has switched animations off.
        if !is_animated.as_bool() || !IsWindowVisible(window).as_bool() {
            (*own).filled = (*own).value.into();
            let _ = InvalidateRect(Some(window), None, false);
        } else if !(*own).is_filling {
            (*own).is_filling = true;
            (*own).last_picture = GetTickCount64();
            SetTimer(Some(window), FILLING, 15, None);
        }
    }
}
```

**C++ and Go**

```c
// Fills the stars one after the other, each in 40 ms. The timer ends once `value` is reached.
static void fill_more(HWND window, struct own *own)
{
    ULONGLONG now = GetTickCount64();
    double step = (double)(now - own->last_picture) / 40, rest = own->value - own->filled;
    own->last_picture = now;
    // Exactly the value at the end, which a sum would miss by a hair.
    own->filled = own->value - (rest - max(-step, min(rest, step)));
    own->is_filling = fabs(rest) > step;
    if (!own->is_filling)
        KillTimer(window, FILLING);
    InvalidateRect(window, NULL, FALSE);
}

static void fill(HWND window, struct own *own)
{
    BOOL is_animated = FALSE;
    SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &is_animated, 0);
    // Not before it is seen, and not if the user has switched animations off.
    if (!is_animated || !IsWindowVisible(window)) {
        own->filled = own->value;
        InvalidateRect(window, NULL, FALSE);
    } else if (!own->is_filling) {
        own->is_filling = TRUE;
        own->last_picture = GetTickCount64();
        SetTimer(window, FILLING, 15, NULL);
    }
}
```

**Python**

```python
def _fill(self) -> None:
    is_animated, client_area_animation = BOOL(), 0x1042
    user32.SystemParametersInfoW(client_area_animation, 0, byref(is_animated), 0)
    # Not before it is seen, and not if the user has switched animations off.
    if not is_animated or not user32.IsWindowVisible(self.widget):
        self._filled = self._value
        user32.InvalidateRect(self.widget, None, False)
    elif self._last_picture is None:
        self._last_picture = time.monotonic()
        user32.SetTimer(self.widget, FILLING, 15, None)

def _fill_more(self) -> None:
    """Fills the stars one after the other, each in 40 ms. The timer ends once
    `value` is reached."""
    if self._last_picture is None:
        return
    now = time.monotonic()
    step = (now - self._last_picture) / 0.04
    rest = self._value - self._filled
    # Exactly the value at the end, which a sum would miss by a hair.
    self._filled = self._value - (rest - min(max(rest, -step), step))
    self._last_picture = now
    if abs(rest) <= step:
        self._last_picture = None
        user32.KillTimer(self.widget, FILLING)
    user32.InvalidateRect(self.widget, None, False)
```

</details>

<details>
<summary>macOS, AppKit</summary>

**Rust**

```rust
    #[unsafe(method(fillMore))]
    fn next_picture(&self) {
        self.fill_more();
    }

fn fill(&self) {
    let own = self.ivars();
    let is_still = NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
    // Not before it is seen, and not if the user wants less motion.
    if is_still || !self.window().is_some_and(|window| window.isVisible()) {
        own.filled.set(own.value.get().into());
        self.setNeedsDisplay(true);
    } else if own.last_picture.get().is_none() {
        self.fill_more();
    }
}

/// Fills the stars one after the other, each in 40 ms. Each picture asks for the next
/// one, and nothing runs once `value` is reached.
fn fill_more(&self) {
    let own = self.ivars();
    let now = Instant::now();
    let last = own.last_picture.replace(Some(now)).unwrap_or(now);
    let step = (now - last).as_secs_f64() / 0.04;
    let rest = f64::from(own.value.get()) - own.filled.get();
    // Exactly the value at the end, which a sum would miss by a hair.
    own.filled
        .set(f64::from(own.value.get()) - (rest - rest.clamp(-step, step)));
    self.setNeedsDisplay(true);
    if rest.abs() <= step {
        own.last_picture.set(None);
        return;
    }
    let (next, nothing) = (sel!(fillMore), None::<&AnyObject>);
    // SAFETY: the method above, which takes nothing and returns nothing.
    unsafe {
        let () =
            msg_send![self, performSelector: next, withObject: nothing, afterDelay: 1.0 / 60.0];
    }
}
```

**C++ and Go**

```objc
- (void)fill
{
    // Not before it is seen, and not if the user wants less motion.
    if (NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion || !self.window.isVisible) {
        self.filled = self.value;
        self.needsDisplay = YES;
    } else if (self.lastPicture == 0) {
        [self fillMore];
    }
}

// Fills the stars one after the other, each in 40 ms. Each picture asks for the next one, and
// nothing runs once `value` is reached.
- (void)fillMore
{
    NSTimeInterval now = NSProcessInfo.processInfo.systemUptime;
    double step = self.lastPicture == 0 ? 0 : (now - self.lastPicture) / 0.04;
    double rest = self.value - self.filled;
    // Exactly the value at the end, which a sum would miss by a hair.
    self.filled = self.value - (rest - MAX(-step, MIN(rest, step)));
    self.needsDisplay = YES;
    self.lastPicture = fabs(rest) > step ? now : 0;
    if (self.lastPicture != 0)
        [self performSelector:@selector(fillMore) withObject:nil afterDelay:1.0 / 60];
}
```

**Python**

```python
def fill(self) -> None:
    is_still = (
        NSWorkspace.sharedWorkspace().accessibilityDisplayShouldReduceMotion()
    )
    window = self.window()
    # Not before it is seen, and not if the user wants less motion.
    if is_still or window is None or not window.isVisible():
        self._filled = self._value
        self.setNeedsDisplay_(True)
    elif self._last_picture is None:
        self.fillMore()

def fillMore(self) -> None:
    """Fills the stars one after the other, each in 40 ms. Each picture asks for the
    next one, and nothing runs once `value` is reached."""
    now = time.monotonic()
    step = 0.0 if self._last_picture is None else (now - self._last_picture) / 0.04
    rest = self._value - self._filled
    # Exactly the value at the end, which a sum would miss by a hair.
    self._filled = self._value - (rest - min(max(rest, -step), step))
    self.setNeedsDisplay_(True)
    self._last_picture = now if abs(rest) > step else None
    if self._last_picture is not None:
        self.performSelector_withObject_afterDelay_("fillMore", None, 1 / 60)
```

</details>

<details>
<summary>Browser</summary>

**JavaScript**

```javascript
#fill() {
  // Not before it is seen, and not if the user wants less motion.
  const isStill = matchMedia('(prefers-reduced-motion: reduce)').matches;
  if (isStill || !this.#isSeen) {
    this.#filled = this.value;
    this.#draw();
  } else if (this.#lastPicture === undefined) {
    this.#lastPicture = performance.now();
    requestAnimationFrame((now) => this.#fillMore(now));
  }
}

// Fills the stars one after the other, each in 40 ms. Each picture asks for the next one,
// and nothing runs once the value is reached.
#fillMore(now) {
  const step = Math.max(now - this.#lastPicture, 0) / 40;
  const rest = this.value - this.#filled;
  // Exactly the value at the end, which a sum would miss by a hair.
  this.#filled = this.value - (rest - Math.max(-step, Math.min(rest, step)));
  this.#lastPicture = undefined;
  if (Math.abs(rest) > step) {
    this.#lastPicture = now;
    requestAnimationFrame((next) => this.#fillMore(next));
  }
  this.#draw();
}
```

</details>

<!-- end platforms -->

An animation that never ends also has to stop while nobody sees it. [Show 3D](3d.md#5-turn-and-rest) says how on each platform.

## 9. For agents

An agent sees the host and the type of the widget, not what is in it. Tell it: `kind_name` says what the control is, `value` what it shows, and `parts` where the stars are. Nobody else sees these. With `on_set_value` and `on_click_part` an agent rates as the user does. A value that the program does not take is a failed action for the agent, as `value` stays what it was.

<!-- code: agent -->

**Rust**

```rust
// What the user can do with the mouse and the keys, an agent does with these.
let star = |value: u32| Part {
    name: value.to_string(),
    text: in_words(value),
    frame: Rect {
        x: f64::from(value - 1) * 28.0,
        y: 0.0,
        width: 24.0,
        height: 24.0,
    },
};
host.kind_name("Rating")
    .value(rating.map(|value| value.to_string()))
    .on_set_value(move |value| {
        if let Ok(value @ 0..=5) = value.parse() {
            rating.set(value);
        }
    })
    .parts(move || (1..=5).map(star).collect())
    .on_click_part(move |star| rating.set(star.parse().unwrap_or_default()));
```

**C++**

```cpp
// What the user can do with the mouse and the keys, an agent does with these.
const auto star = [](int value) {
    return nativane::part{
        std::to_string(value), in_words(value), {(value - 1) * 28.0, 0, 24, 24}};
};
host.kind_name("Rating")
    .value(rating.map([](int value) { return std::to_string(value); }))
    .on_set_value([rating](const std::string& value) {
        if (value.size() == 1 && value[0] >= '0' && value[0] <= '5')
            rating.set(value[0] - '0');
    })
    .parts([star] { return std::views::iota(1, 6) | std::views::transform(star); })
    .on_click_part([rating](const std::string& name) { rating.set(std::stoi(name)); });
```

**Python**

```python
# What the user can do with the mouse and the keys, an agent does with these.
def choose(value: str) -> None:
    if value in ("0", "1", "2", "3", "4", "5"):
        rating.set(int(value))

def star(value: int) -> Part:
    return Part(str(value), in_words(value), Rect((value - 1) * 28, 0, 24, 24))

(
    host.kind_name("Rating")
    .value(rating.map(str))
    .on_set_value(choose)
    .parts(lambda: [star(value) for value in range(1, 6)])
    .on_click_part(choose)
)
```

**Go**

```go
// What the user can do with the mouse and the keys, an agent does with these.
choose := func(text string) {
	if value, err := strconv.Atoi(text); err == nil && value >= 0 && value <= 5 {
		rating.Set(value)
	}
}
parts := func() []nativane.Part {
	all := make([]nativane.Part, 5)
	for i := range all {
		frame := nativane.Rect{X: float64(i) * 28, Width: 24, Height: 24}
		all[i] = nativane.Part{Name: strconv.Itoa(i + 1), Text: inWords(i + 1), Frame: frame}
	}
	return all
}
host.KindName("Rating").
	BindValue(nativane.Map(rating, strconv.Itoa)).
	OnSetValue(choose).
	Parts(parts).
	OnClickPart(choose)
```

**TypeScript**

```ts
// What the user can do with the mouse and the keys, an agent does with these.
const choose = (value: string) => {
  if (/^[0-5]$/.test(value)) rating.set(Number(value));
};

const star = (value: number): Part => ({
  name: String(value),
  text: inWords(value),
  frame: { x: (value - 1) * 28, y: 0, width: 24, height: 24 },
});

host.kindName("Rating")
  .value(rating.map(String))
  .onSetValue(choose)
  .parts(() => [1, 2, 3, 4, 5].map(star))
  .onClickPart(choose);
```

**C#**

```csharp
// What the user can do with the mouse and the keys, an agent does with these.
host.KindName("Rating")
    .Value(rating.Map(value => $"{value}"))
    .OnSetValue(Choose)
    .Parts(() => Enumerable.Range(1, 5).Select(value =>
        new Part($"{value}", InWords(value), new Rect((value - 1) * 28, 0, 24, 24))))
    .OnClickPart(Choose);

void Choose(string text)
{
    if (int.TryParse(text, out var value) && value is >= 0 and <= 5)
    {
        rating.Value = value;
    }
}
```

<!-- end code -->

<!-- file: session.txt -->

```text
$ nativane node stars
stars  Rating  value="3"  0,0 136x24  focused
  part "1": "1 star"  0,0 24x24
  part "2": "2 stars"  28,0 24x24
  part "3": "3 stars"  56,0 24x24
  part "4": "4 stars"  84,0 24x24
  part "5": "5 stars"  112,0 24x24
$ nativane click stars 4
stars  Rating  value="4"  0,0 136x24  focused
$ nativane set-value stars 2
stars  Rating  value="2"  0,0 136x24  focused
$ nativane node rating
rating  Label  "2 stars"  148,3 51x18
```

<!-- end file -->

The picture that an agent takes shows the stars, as they are at that moment, also in the middle of an animation. It does not show what another part of the system draws into the window, such as a video or a page of the web on some platforms.

## 10. Try it as the user does

`click` and `set-value` ask the program, as above. They say nothing about the control. To try that, an agent gives it the pointer and the keys: `press`, `drag`, `hover`, `wheel`, `key` and `type`. Here it presses the fifth star, goes one back with the keyboard, and takes a picture to look at. A place is the name of a part, or `x,y` from the top left corner of the host.

<!-- file: try.txt -->

```text
$ nativane screenshot stars --output before.png
$ nativane press stars 5
stars  Rating  value="5"  0,0 136x24  focused
$ nativane key stars Left
stars  Rating  value="4"  0,0 136x24  focused
$ nativane node rating
rating  Label  "4 stars"  148,3 51x18
$ nativane screenshot stars --output after.png
```

<!-- end file -->

`press` also gives the stars the focus, which `key` needs. If the handler of the mouse or the keys is wrong, these commands show it, and `click` does not. In a browser they are refused: use `page.mouse` and `page.keyboard` of what drives the page, such as Playwright.

## The whole program

This is the interface.

The controls are in [docs/guides/own-control](own-control), in the files `stars_gtk`, `stars_win32`, `stars_appkit` and `stars_web`. <!-- guide only -->

<!-- code -->

**Rust**

```rust
//! The program of the guide "A control of your own": a rating with stars that the
//! application draws itself. The control is in a file for each platform.

use nativane::{Align, App, Part, Rect, RunError, Ui};

use stars::Stars;

// The features are those of Nativane: without the backend there is no screen.
#[cfg(all(target_os = "linux", feature = "gtk"))]
#[path = "stars_gtk.rs"]
mod stars;
#[cfg(all(windows, feature = "win32"))]
#[path = "stars_win32.rs"]
mod stars;
#[cfg(all(target_os = "macos", feature = "appkit"))]
#[path = "stars_appkit.rs"]
mod stars;
#[cfg(all(target_arch = "wasm32", feature = "web"))]
#[path = "stars_web.rs"]
mod stars;
/// Without a screen there is nothing to draw on, as in the tests of Nativane.
#[cfg(not(any(
    all(target_os = "linux", feature = "gtk"),
    all(windows, feature = "win32"),
    all(target_os = "macos", feature = "appkit"),
    all(target_arch = "wasm32", feature = "web")
)))]
#[path = "stars_none.rs"]
mod stars;

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.GuideOwnControl").run(build)
}

/// What a number of stars is called.
fn in_words(stars: u32) -> String {
    match stars {
        0 => "No stars".to_owned(),
        1 => "1 star".to_owned(),
        _ => format!("{stars} stars"),
    }
}

fn build(ui: Ui) {
    let rating = ui.state(3);
    // The control has changed by itself when it calls this.
    let stars = Stars::new("Rating", move |value| rating.set(value));

    let is_locked = ui.state(false);
    let host = ui
        .native_host()
        .id("stars")
        .enabled(is_locked.map(|is_locked| !is_locked));
    stars.put_into(host);
    // Every change gets to the control through these, wherever it comes from.
    let shown = stars.clone();
    host.follow(rating, move |value| shown.show(*value))
        .follow(is_locked, move |is_locked| stars.enable(!is_locked));

    // What the user can do with the mouse and the keys, an agent does with these.
    let star = |value: u32| Part {
        name: value.to_string(),
        text: in_words(value),
        frame: Rect {
            x: f64::from(value - 1) * 28.0,
            y: 0.0,
            width: 24.0,
            height: 24.0,
        },
    };
    host.kind_name("Rating")
        .value(rating.map(|value| value.to_string()))
        .on_set_value(move |value| {
            if let Ok(value @ 0..=5) = value.parse() {
                rating.set(value);
            }
        })
        .parts(move || (1..=5).map(star).collect())
        .on_click_part(move |star| rating.set(star.parse().unwrap_or_default()));

    let lock = ui
        .checkbox()
        .id("locked")
        .text("Keep this rating")
        .checked(is_locked)
        .on_change(move |on| is_locked.set(on));
    let clear = ui.button().id("clear").text("Clear");
    ui.window()
        .id("main")
        .title("Rate a film")
        .width(320)
        .child(
            ui.column()
                .padding(16)
                .gap(12)
                .child(ui.label().text("Metropolis (1927)"))
                .child(
                    ui.row().gap(12).align(Align::Center).child(host).child(
                        ui.label()
                            .id("rating")
                            .text(rating.map(|value| in_words(*value))),
                    ),
                )
                .child(lock)
                .child(clear.on_click(move || rating.set(0))),
        );
}
```

**C++**

```cpp
// The program of the guide "A control of your own": a rating with stars that the
// application draws itself. The control is in C, in a file for each platform.

#include <nativane.hpp>

#include <functional>
#include <ranges>
#include <string>
#include <utility>

#include "stars.h"

// What the content of a native_host is.
#if defined(_WIN32)
#include <windows.h>

#include <nativane/win32.hpp>
using widget = HWND;
#elif defined(__APPLE__)
#include <nativane/appkit.hpp>
using widget = NSView*;
#else
#include <nativane/gtk.hpp>
using widget = GtkWidget*;
#endif

namespace {

// `on_change` is called when the user has changed the value. It lives as long as the control.
widget make_stars(const char* name, std::function<void(int)> on_change)
{
    using function = std::function<void(int)>;
    void* made = stars_new(
        name, [](void* data, int value) { (*static_cast<function*>(data))(value); },
        new function(std::move(on_change)), [](void* data) { delete static_cast<function*>(data); });
    return static_cast<widget>(made);
}

// What a number of stars is called.
std::string in_words(int stars)
{
    if (stars == 0)
        return "No stars";
    return std::to_string(stars) + (stars == 1 ? " star" : " stars");
}

void build(nativane::ui ui)
{
    auto rating = ui.state(3);
    // The control has changed by itself when it calls this.
    widget stars = make_stars("Rating", [rating](int value) { rating.set(value); });

    auto is_locked = ui.state(false);
    auto host = ui.native_host()
                    .id("stars")
                    .enabled(is_locked.map([](bool is_on) { return !is_on; }))
                    .content(stars);
    // Every change gets to the control through these, wherever it comes from.
    host.follow(rating, [stars](int value) { stars_show(stars, value); })
        .follow(is_locked, [stars](bool is_on) { stars_enable(stars, !is_on); });

    // What the user can do with the mouse and the keys, an agent does with these.
    const auto star = [](int value) {
        return nativane::part{
            std::to_string(value), in_words(value), {(value - 1) * 28.0, 0, 24, 24}};
    };
    host.kind_name("Rating")
        .value(rating.map([](int value) { return std::to_string(value); }))
        .on_set_value([rating](const std::string& value) {
            if (value.size() == 1 && value[0] >= '0' && value[0] <= '5')
                rating.set(value[0] - '0');
        })
        .parts([star] { return std::views::iota(1, 6) | std::views::transform(star); })
        .on_click_part([rating](const std::string& name) { rating.set(std::stoi(name)); });

    auto lock = ui.checkbox()
                    .id("locked")
                    .text("Keep this rating")
                    .checked(is_locked)
                    .on_change([is_locked](bool on) { is_locked.set(on); });
    auto clear = ui.button().id("clear").text("Clear").on_click([rating] { rating.set(0); });
    auto row = ui.row()
                   .gap(12)
                   .align(nativane::align::center)
                   .child(host)
                   .child(ui.label().id("rating").text(rating.map(in_words)));
    ui.window()
        .id("main")
        .title("Rate a film")
        .width(320)
        .child(ui.column()
                   .padding(16)
                   .gap(12)
                   .child(ui.label().text("Metropolis (1927)"))
                   .child(row)
                   .child(lock)
                   .child(clear));
}

} // namespace

int main()
{
    return nativane::app("dev.nativane.GuideOwnControl").run(build);
}
```

**Python**

```python
"""The program of the guide "A control of your own": a rating with stars that the
application draws itself. The control is in a file for each platform."""

import sys

from nativane import Align, App, Part, Rect, Ui

if sys.platform == "win32":
    from stars_win32 import Stars
elif sys.platform == "darwin":
    from stars_appkit import Stars
else:
    from stars_gtk import Stars


def in_words(stars: int) -> str:
    """What a number of stars is called."""
    if stars == 0:
        return "No stars"
    return "1 star" if stars == 1 else f"{stars} stars"


def build(ui: Ui) -> None:
    rating = ui.state(3)
    # The control has changed by itself when it calls this.
    stars = Stars("Rating", rating.set)

    is_locked = ui.state(False)
    host = (
        ui.native_host()
        .id("stars")
        .enabled(is_locked.map(lambda is_locked: not is_locked))
        .content(stars.widget)
        # Every change gets to the control through these, wherever it comes from.
        .follow(rating, stars.show)
        .follow(is_locked, lambda is_locked: stars.enable(not is_locked))
    )

    # What the user can do with the mouse and the keys, an agent does with these.
    def choose(value: str) -> None:
        if value in ("0", "1", "2", "3", "4", "5"):
            rating.set(int(value))

    def star(value: int) -> Part:
        return Part(str(value), in_words(value), Rect((value - 1) * 28, 0, 24, 24))

    (
        host.kind_name("Rating")
        .value(rating.map(str))
        .on_set_value(choose)
        .parts(lambda: [star(value) for value in range(1, 6)])
        .on_click_part(choose)
    )

    lock = (
        ui.checkbox()
        .id("locked")
        .text("Keep this rating")
        .checked(is_locked)
        .on_change(is_locked.set)
    )
    clear = ui.button().id("clear").text("Clear").on_click(lambda: rating.set(0))
    words = ui.label().id("rating").text(rating.map(in_words))
    ui.window().id("main").title("Rate a film").width(320).child(
        ui.column()
        .padding(16)
        .gap(12)
        .child(ui.label().text("Metropolis (1927)"))
        .child(ui.row().gap(12).align(Align.CENTER).child(host).child(words))
        .child(lock)
        .child(clear)
    )


if __name__ == "__main__":
    App("dev.nativane.GuideOwnControl").run(build)
```

**Go**

```go
// The program of the guide "A control of your own": a rating with stars that the
// application draws itself. The control is in C, in a file for each platform.
package main

import (
	"fmt"
	"log"
	"strconv"

	nativane "github.com/ventrion/nativane/bindings/go"
)

func main() {
	if err := nativane.NewApp("dev.nativane.GuideOwnControl").Run(build); err != nil {
		log.Fatal(err)
	}
}

// inWords is what a number of stars is called.
func inWords(stars int) string {
	switch stars {
	case 0:
		return "No stars"
	case 1:
		return "1 star"
	}
	return fmt.Sprint(stars, " stars")
}

func build(ui nativane.UI) error {
	rating := nativane.NewState(ui, 3)
	// The control has changed by itself when it calls this.
	stars := NewStars("Rating", rating.Set)

	isLocked := nativane.NewState(ui, false)
	host := ui.NativeHost().
		ID("stars").
		BindEnabled(nativane.Map(isLocked, func(isLocked bool) bool { return !isLocked }))
	content(host, stars)
	// Every change gets to the control through these, wherever it comes from.
	nativane.Follow(host, rating, stars.Show)
	nativane.Follow(host, isLocked, func(isLocked bool) { stars.Enable(!isLocked) })

	// What the user can do with the mouse and the keys, an agent does with these.
	choose := func(text string) {
		if value, err := strconv.Atoi(text); err == nil && value >= 0 && value <= 5 {
			rating.Set(value)
		}
	}
	parts := func() []nativane.Part {
		all := make([]nativane.Part, 5)
		for i := range all {
			frame := nativane.Rect{X: float64(i) * 28, Width: 24, Height: 24}
			all[i] = nativane.Part{Name: strconv.Itoa(i + 1), Text: inWords(i + 1), Frame: frame}
		}
		return all
	}
	host.KindName("Rating").
		BindValue(nativane.Map(rating, strconv.Itoa)).
		OnSetValue(choose).
		Parts(parts).
		OnClickPart(choose)

	lock := ui.Checkbox().ID("locked").Text("Keep this rating").
		BindChecked(isLocked).
		OnChange(isLocked.Set)
	ui.Window().ID("main").Title("Rate a film").Width(320).Child(ui.Column().
		Padding(16).
		Gap(12).
		Child(ui.Label().Text("Metropolis (1927)")).
		Child(ui.Row().Gap(12).Align(nativane.AlignCenter).
			Child(host).
			Child(ui.Label().ID("rating").BindText(nativane.Map(rating, inWords)))).
		Child(lock).
		Child(ui.Button().ID("clear").Text("Clear").OnClick(func() { rating.Set(0) })))
	return nil
}
```

**TypeScript**

```ts
// The program of the guide "A control of your own": a rating with stars that the
// application draws itself. The control is in C, in a file for each platform.

import { run, type Part, type Ui } from "nativane";

import { Stars } from "./stars.ts";

/** What a number of stars is called. */
function inWords(stars: number): string {
  if (stars === 0) return "No stars";
  return stars === 1 ? "1 star" : `${stars} stars`;
}

function build(ui: Ui): void {
  const rating = ui.state(3);
  // The control has changed by itself when it calls this.
  const stars = new Stars("Rating", (value) => rating.set(value));

  const isLocked = ui.state(false);
  const host = ui.nativeHost()
    .id("stars")
    .enabled(isLocked.map((isLocked) => !isLocked))
    .content(stars.widget)
    // Every change gets to the control through these, wherever it comes from.
    .follow(rating, (value) => stars.show(value))
    .follow(isLocked, (isLocked) => stars.enable(!isLocked));

  // What the user can do with the mouse and the keys, an agent does with these.
  const choose = (value: string) => {
    if (/^[0-5]$/.test(value)) rating.set(Number(value));
  };

  const star = (value: number): Part => ({
    name: String(value),
    text: inWords(value),
    frame: { x: (value - 1) * 28, y: 0, width: 24, height: 24 },
  });

  host.kindName("Rating")
    .value(rating.map(String))
    .onSetValue(choose)
    .parts(() => [1, 2, 3, 4, 5].map(star))
    .onClickPart(choose);

  const lock = ui.checkbox()
    .id("locked")
    .text("Keep this rating")
    .checked(isLocked)
    .onChange((on) => isLocked.set(on));
  const clear = ui.button().id("clear").text("Clear").onClick(() => rating.set(0));
  const words = ui.label().id("rating").text(rating.map(inWords));
  ui.window().id("main").title("Rate a film").width(320).child(
    ui.column()
      .padding(16)
      .gap(12)
      .child(ui.label().text("Metropolis (1927)"))
      .child(ui.row().gap(12).align("center").child(host).child(words))
      .child(lock)
      .child(clear),
  );
}

await run("dev.nativane.GuideOwnControl", build);
```

**C#**

```csharp
// The program of the guide "A control of your own": a rating with stars that the application
// draws itself. The control is in C, in a file for each platform.
using System;
using System.Linq;
using Nativane;

new App("dev.nativane.GuideOwnControl").Run(ui =>
{
    var rating = ui.State(3);
    // The control has changed by itself when it calls this.
    var stars = new Stars("Rating", rating.Set);

    var isLocked = ui.State(false);
    var host = ui.NativeHost().Id("stars").Enabled(isLocked.Map(isLocked => !isLocked));
    stars.PutInto(host)
        // Every change gets to the control through these, wherever it comes from.
        .Follow(rating, stars.Show)
        .Follow(isLocked, isLocked => stars.Enable(!isLocked));

    // What the user can do with the mouse and the keys, an agent does with these.
    host.KindName("Rating")
        .Value(rating.Map(value => $"{value}"))
        .OnSetValue(Choose)
        .Parts(() => Enumerable.Range(1, 5).Select(value =>
            new Part($"{value}", InWords(value), new Rect((value - 1) * 28, 0, 24, 24))))
        .OnClickPart(Choose);

    void Choose(string text)
    {
        if (int.TryParse(text, out var value) && value is >= 0 and <= 5)
        {
            rating.Value = value;
        }
    }

    ui.Window().Id("main").Title("Rate a film").Width(320).Child(
        ui.Column().Padding(16).Gap(12).Children(
            ui.Label().Text("Metropolis (1927)"),
            ui.Row().Gap(12).Align(Align.Center).Children(
                host,
                ui.Label().Id("rating").Text(rating.Map(InWords))),
            ui.Checkbox().Id("locked").Text("Keep this rating")
                .Checked(isLocked).OnChange(isLocked.Set),
            ui.Button().Id("clear").Text("Clear").OnClick(() => rating.Value = 0)));
});

// What a number of stars is called.
static string InWords(int stars) => stars switch
{
    0 => "No stars",
    1 => "1 star",
    _ => $"{stars} stars",
};
```

<!-- end code -->

In the Nativane repository, `cargo run -p nativane --example guide_own_control` starts the Rust program. The other languages are built as their bindings describe: [C++](../../bindings/cpp/README.md), [Python](../../bindings/python/README.md), [Go](../../bindings/go/README.md), [TypeScript](../../bindings/typescript/README.md), [C#](../../skills/nativane/reference/csharp.md#install-it). <!-- guide only -->

## What to look out for

- **Who owns it.** The host holds the widget until the node is destroyed. GTK, AppKit and a browser then release it, if you do not hold it too. On Windows a window belongs to you: the host lets it go, and `DestroyWindow` is your call. This program has one until its end. If you make many, destroy each with its node.
- **In a List** a row that is out of view is destroyed, and its control with it. When it comes back, it is a new one. So the value is in the record, and `follow` takes it from the signal of the row.
- **In a ScrollView** the control moves along and is cut off at the edge. Nothing is needed for that.
- **Threads.** The control belongs to the thread of the application, like the nodes. See [Work that takes long](thread.md).
- **What `follow` runs** may come at any time until the node is destroyed, also while the host is hidden. So the function must not need the control to be seen.
- **Errors in C.** No exception of C++ or C#, panic of Go or error of TypeScript may leave a function that C has called.
- **Windows and Python:** `ctypes` keeps no function that you give to Windows. Keep it yourself, or the program crashes later.
- **Tests.** Let the test press the keys and click, and compare the picture of the control before and after. The commands for that are under [Try it as the user does](#10-try-it-as-the-user-does).

## Where to read on

- The next guide: [Show 3D](3d.md), which has the graphics card draw what is in the host.
- Widgets of the platform in the reference for [Rust](../../skills/nativane/reference/rust.md#widgets-of-the-platform), [C++](../../skills/nativane/reference/cpp.md#widgets-of-the-platform), [Python](../../skills/nativane/reference/python.md#widgets-of-the-platform), [Go](../../skills/nativane/reference/go.md#widgets-of-the-platform), [TypeScript](../../skills/nativane/reference/typescript.md#widgets-of-the-platform) and [C#](../../skills/nativane/reference/csharp.md#widgets-of-the-platform).
- What holds for a `NativeHost` on each platform: [section 6 of the architecture document](../architecture.md#6-native-hosting).
