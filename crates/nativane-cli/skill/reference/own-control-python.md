# A control of your own

<!-- Generated from docs/guides/own-control.md. Do not edit. -->

This is the Python of the guide. The [reference](python.md) has the rest of the API.

At the end you have a window that rates a film with stars. No kind of node has stars, so the application draws them. They work with the mouse and the keys, screen readers know them, and they have the colours of the platform, light and dark.

## 1. Two parts

The program has two parts. One is the interface, which is the same on every platform. The other is the control, a widget of the platform in a `NativeHost`. It is in a file of its own for each platform, because GTK, Windows, AppKit and a browser have nothing in common here.

First ask whether you need one. A control of your own is 200 to 300 lines for each platform. Five Buttons in a Row, or a Slider, are ten lines for all.

- **Python** can on Linux with PyGObject, on macOS with PyObjC (`pip install pyobjc-framework-Cocoa`), and on Windows with `ctypes`.

## 2. The value

The state holds the value, not the control. The control gets each new value from the state, and tells the application when the user wants another one.

```python
rating = ui.state(3)
# The control has changed by itself when it calls this.
stars = Stars("Rating", rating.set)
```

`content` puts the control into the host. `follow` brings the state into the control: its function runs when the interface is there, and then after each change. So it does not matter whether the user, a menu or the button "Clear" has changed the state. A second `follow` does the same for "disabled".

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

In the control, two functions belong to that. `show` takes a value and does not report it. `choose` is for what the user does: it shows the value, and then reports it. Keep the two apart, or a change goes round in circles.

### Linux, GTK4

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

### Windows, Win32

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

### macOS, AppKit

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

The last part tells the control that it is disabled. The host keeps the mouse and the keys away from it, but most platforms do not change how it looks, and GTK does not tell screen readers.

## 3. The widget

A widget needs a type, a size and a function that draws it.

The size is 136 by 24, in logical pixels. The host asks for it, and the layout gives the control that much, unless the node has a `width` or `grow`. On Windows a window has no size by nature: the host takes the size that it has when it comes.

On Windows the control is a trackbar with another look. That is less work than a new class of windows: the trackbar has the arrow keys, and screen readers know it.

### Linux, GTK4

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

### Windows, Win32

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

### macOS, AppKit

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

## 4. Mouse, keys and focus

What the mouse can do, the keys must do too. Here a click on a star chooses it. The arrows go one up or down, Home and End go to the ends, and a digit chooses directly.

A control that is dragged has GTK4 follow it with `GtkGestureDrag`: its signal `drag-begin` gives the place of the press, and `drag-update` and `drag-end` give how far the pointer is from there, not where it is.

- A click also takes the focus.
- Tab must stop at the control. Each platform has a word for that, such as `focusable`.
- Give back every key that you have no use for. Otherwise Tab, the shortcuts and Enter do not work while the control has the focus.
- Leave the wheel alone. Otherwise a user who scrolls past it changes the value.

### Linux, GTK4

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

### Windows, Win32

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

### macOS, AppKit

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

## 5. A name for screen readers

A screen reader sees no stars. Tell it four things: what the control is (a slider), what it is called ("Rating"), its value, and that it is disabled. A slider can also be set from there, so the control takes a value from the screen reader as it takes one from the keys.

On Windows the trackbar says its value in per cent: three stars are 60 %. On the other platforms the control gives a text, such as "3 of 5".

With GTK4 the class of the widget also has to implement `GtkAccessibleRange`, as the one of section 3 does. Without that interface a screen reader gets no value, and nothing says so.

Name the control and not the host. The focus is in the control, and its name is what is read out. Give the host no `accessible_label`: a screen reader would then meet the name twice.

### Linux, GTK4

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

### Windows, Win32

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

### macOS, AppKit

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

## 6. Draw

The function that draws gets the size and the state, and draws all of it. It changes nothing and does not wait. The platform calls it when it needs a picture. After a change, ask for a new picture (`queue_draw`, `InvalidateRect`, `setNeedsDisplay`) and return. Several changes before the next picture cost one drawing.

- **Scale.** Think in logical pixels. GTK and AppKit bring them to the scale of the screen. On Windows and in a canvas you multiply yourself, and ask for the scale each time: the window may be on another screen by now.
- **Smooth edges.** On Windows, GDI has none. GDI+ has.
- **No flicker.** On Windows, draw beside the screen first.

### Linux, GTK4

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

### Windows, Win32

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

### macOS, AppKit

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

## 7. The colours of the platform

Do not write down a colour. Ask the platform for one of its own, each time you draw. Then the control is right in a dark window, with a contrast theme, and in the accent colour that the user has chosen.

The control also needs a look for "disabled", and a ring for the focus. Take that of the platform. On Windows and in GTK it shows only once the user works with the keys. On Windows ask for a new picture when the focus comes or goes.

### Linux, GTK4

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

### Windows, Win32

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

### macOS, AppKit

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

Look at it in both. On Linux start the program with `GTK_THEME=Adwaita:dark`. Windows and macOS have a setting for it, and the tools for developers of a browser too.

## 8. Move, and stop

A new value fills the stars one after the other. An animation has three rules:

- **It ends.** Each picture asks for the next one only while something still moves. A timer that goes on keeps the processor awake, and empties a battery.
- **It goes by the clock,** not by the number of pictures. Else it is twice as fast on a screen with 120 pictures a second.
- **It is off** if the user has switched animations off. Each platform has a setting for that. The new value is then there at once.

The state has the new value from the start. Only the picture comes after, so nobody has to wait for it.

### Linux, GTK4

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

### Windows, Win32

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

### macOS, AppKit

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

An animation that never ends also has to stop while nobody sees it. [Show 3D](https://github.com/ventrion/nativane/blob/main/docs/guides/3d.md#5-turn-and-rest) says how on each platform.

## 9. For agents

An agent sees the host and the type of the widget, not what is in it. Tell it: `kind_name` says what the control is, `value` what it shows, and `parts` where the stars are. Nobody else sees these. With `on_set_value` and `on_click_part` an agent rates as the user does. A value that the program does not take is a failed action for the agent, as `value` stays what it was.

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

The picture that an agent takes shows the stars, as they are at that moment, also in the middle of an animation. It does not show what another part of the system draws into the window, such as a video or a page of the web on some platforms.

## 10. Try it as the user does

`click` and `set-value` ask the program, as above. They say nothing about the control. To try that, an agent gives it the pointer and the keys: `press`, `drag`, `hover`, `wheel`, `key` and `type`. Here it presses the fifth star, goes one back with the keyboard, and takes a picture to look at. A place is the name of a part, or `x,y` from the top left corner of the host.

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

`press` also gives the stars the focus, which `key` needs. If the handler of the mouse or the keys is wrong, these commands show it, and `click` does not. In a browser they are refused: use `page.mouse` and `page.keyboard` of what drives the page, such as Playwright.

## The whole program

This is the interface.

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

## What to look out for

- **Who owns it.** The host holds the widget until the node is destroyed. GTK, AppKit and a browser then release it, if you do not hold it too. On Windows a window belongs to you: the host lets it go, and `DestroyWindow` is your call. This program has one until its end. If you make many, destroy each with its node.
- **In a List** a row that is out of view is destroyed, and its control with it. When it comes back, it is a new one. So the value is in the record, and `follow` takes it from the signal of the row.
- **In a ScrollView** the control moves along and is cut off at the edge. Nothing is needed for that.
- **Threads.** The control belongs to the thread of the application, like the nodes. See [Work that takes long](https://github.com/ventrion/nativane/blob/main/docs/guides/thread.md).
- **What `follow` runs** may come at any time until the node is destroyed, also while the host is hidden. So the function must not need the control to be seen.
- **Errors in C.** No exception of C++ or C#, panic of Go or error of TypeScript may leave a function that C has called.
- **Windows and Python:** `ctypes` keeps no function that you give to Windows. Keep it yourself, or the program crashes later.
- **Tests.** Let the test press the keys and click, and compare the picture of the control before and after. The commands for that are under [Try it as the user does](#10-try-it-as-the-user-does).

## The rest of each file

The parts above, put where a line below names them, make these files whole.

### stars_gtk.py

```python
"""The rating on Linux: a widget of GTK4."""

# PyGObject has no types of its own.
# pyright: reportAttributeAccessIssue=false
from __future__ import annotations

import math
from collections.abc import Callable

import gi

from nativane.gtk import Gtk

gi.require_version("Graphene", "1.0")
from gi.repository import Gdk, GLib, Gsk  # noqa: E402

# (part: colors)

# (part: widget)

    # (part: value)

    # (part: input)

    # (part: names)

    # (part: animation)

# (part: drawing)
```

### stars_win32.py

```python
"""The rating on Windows: a trackbar that is drawn in another way, with ctypes. So it
has the keys, and screen readers know what it is and can set it."""

from __future__ import annotations

import ctypes
import math
import sys
import time
import uuid
from collections.abc import Callable
from ctypes import byref, wintypes
from ctypes.wintypes import DWORD, HDC, HWND, RECT, UINT
from typing import Any

assert sys.platform == "win32"

LRESULT, LPARAM, SIZE = ctypes.c_ssize_t, ctypes.c_ssize_t, ctypes.c_size_t
POINTER, FLOAT, INT, BOOL = ctypes.c_void_p, ctypes.c_float, ctypes.c_int, wintypes.BOOL
PROCEDURE = ctypes.WINFUNCTYPE(LRESULT, HWND, UINT, SIZE, LPARAM, SIZE, SIZE)

def _functions(library: str, **types: tuple[Any, ...]) -> Any:
    """A library of Windows: what each function returns, and what it takes. Without
    that, ctypes cuts off handles."""
    found = ctypes.WinDLL(library)
    for name, (result, *takes) in types.items():
        function = getattr(found, name)
        function.restype, function.argtypes = result, takes
    return found

user32 = _functions(
    "user32",
    CreateWindowExW=(
        *(HWND, DWORD, wintypes.LPCWSTR, wintypes.LPCWSTR, DWORD),
        *(INT, INT, INT, INT, HWND, POINTER, POINTER, POINTER),
    ),
    SetWindowPos=(BOOL, HWND, HWND, INT, INT, INT, INT, UINT),
    SendMessageW=(LRESULT, HWND, UINT, SIZE, LPARAM),
    DefWindowProcW=(LRESULT, HWND, UINT, SIZE, LPARAM),
    BeginPaint=(HDC, HWND, POINTER),
    EndPaint=(BOOL, HWND, POINTER),
    InvalidateRect=(BOOL, HWND, POINTER, BOOL),
    FillRect=(INT, HDC, POINTER, POINTER),
    DrawFocusRect=(BOOL, HDC, POINTER),
    GetClientRect=(BOOL, HWND, POINTER),
    GetParent=(HWND, HWND),
    GetFocus=(HWND,),
    SetFocus=(HWND, HWND),
    GetKeyState=(ctypes.c_short, INT),
    EnableWindow=(BOOL, HWND, BOOL),
    IsWindowEnabled=(BOOL, HWND),
    IsWindowVisible=(BOOL, HWND),
    GetDpiForWindow=(UINT, HWND),
    GetSysColor=(DWORD, INT),
    SetTimer=(SIZE, HWND, SIZE, UINT, POINTER),
    KillTimer=(BOOL, HWND, SIZE),
    SystemParametersInfoW=(BOOL, UINT, UINT, POINTER, UINT),
)
comctl32 = _functions(
    "comctl32",
    InitCommonControls=(None,),
    SetWindowSubclass=(BOOL, HWND, PROCEDURE, SIZE, SIZE),
    DefSubclassProc=(LRESULT, HWND, UINT, SIZE, LPARAM),
)
uxtheme = _functions(
    "uxtheme",
    BeginBufferedPaint=(POINTER, HDC, POINTER, INT, POINTER, POINTER),
    EndBufferedPaint=(LRESULT, POINTER, BOOL),
)
gdi32 = _functions("gdi32", GetTextColor=(DWORD, HDC))
gdiplus = _functions(
    "gdiplus",
    GdiplusStartup=(INT, POINTER, POINTER, POINTER),
    GdipCreateFromHDC=(INT, HDC, POINTER),
    GdipSetSmoothingMode=(INT, POINTER, INT),
    GdipCreatePen1=(INT, DWORD, FLOAT, INT, POINTER),
    GdipSetPenLineJoin=(INT, POINTER, INT),
    GdipCreateSolidFill=(INT, DWORD, POINTER),
    GdipFillPolygon=(INT, POINTER, POINTER, POINTER, INT, INT),
    GdipDrawPolygon=(INT, POINTER, POINTER, POINTER, INT),
    GdipDeleteBrush=(INT, POINTER),
    GdipDeletePen=(INT, POINTER),
    GdipDeleteGraphics=(INT, POINTER),
)
ole32 = _functions(
    "ole32", CoCreateInstance=(INT,) + (POINTER, POINTER, DWORD) + (POINTER,) * 2
)

# Messages of a trackbar, and its styles.
TBM_GETPOS, TBM_SETPOS, TBM_SETRANGE, TBM_SETPAGESIZE = 0x400, 0x405, 0x406, 0x415
TBS_NOTICKS, TBS_DOWNISLEFT = 0x10, 0x400
WS_CHILD, WS_VISIBLE, WS_TABSTOP = 0x40000000, 0x10000000, 0x10000
WM_PAINT, WM_ERASEBKGND, WM_NCDESTROY, WM_PRINTCLIENT = 0xF, 0x14, 0x82, 0x318
WM_KEYDOWN, WM_TIMER, WM_QUERYUISTATE, WM_CTLCOLORSTATIC = 0x100, 0x113, 0x129, 0x138
WM_SETFOCUS, WM_KILLFOCUS, WM_UPDATEUISTATE = 0x7, 0x8, 0x128
WM_LBUTTONDOWN, WM_LBUTTONDBLCLK, WM_MOUSEWHEEL = 0x201, 0x203, 0x20A
# The timer that fills the stars.
FILLING = 0x51

# The controls by their windows, each until its window is gone.
_ALL: dict[int, Stars] = {}

# (part: widget)

    # (part: value)

    # (part: input)

    # (part: names)

    # (part: animation)

    # (part: colors)

    # (part: drawing)

class _Guid(ctypes.Structure):
    _fields_ = (("bytes", ctypes.c_byte * 16),)

def _handle(
    window: int, message: int, wparam: int, lparam: int, _id: int, _own: int
) -> int:
    return _ALL[window]._handle(message, wparam, lparam)

# ctypes keeps no function that it gives to Windows, so this does.
_procedure = PROCEDURE(_handle)

_gdiplus = POINTER()

def _start_gdiplus() -> None:
    """It stays started until the program ends."""
    if not _gdiplus:
        version = (ctypes.c_uint64 * 3)(1)
        gdiplus.GdiplusStartup(byref(_gdiplus), version, None)
```

### stars_appkit.py

```python
"""The rating on macOS: a view of AppKit, with PyObjC."""

from __future__ import annotations

import math
import time
from collections.abc import Callable

import objc
from AppKit import (
    NSAccessibilityPostNotification,
    NSAccessibilitySliderRole,
    NSAccessibilityValueChangedNotification,
    NSBezierPath,
    NSColor,
    NSEvent,
    NSInsetRect,
    NSLineJoinStyleRound,
    NSRect,
    NSSize,
    NSView,
    NSWorkspace,
    NSZeroRect,
)

class Stars:
    """What the rest of the application has of the control. `on_change` is called when
    the user has changed the value."""

    def __init__(self, name: str, on_change: Callable[[int], object]) -> None:
        self.widget = OwnStars.alloc().initWithName_changed_(name, on_change)

    def show(self, value: int) -> None:
        """Shows a value, without a call of `on_change`."""
        self.widget.show_(value)

    def enable(self, on: bool) -> None:
        self.widget.enable_(on)

# (part: widget)

    # (part: value)

    # (part: input)

    # (part: names)

    # (part: colors)

    # (part: animation)

# (part: colors)

# (part: drawing)
```
