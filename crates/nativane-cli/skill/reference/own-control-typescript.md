# A control of your own

<!-- Generated from docs/guides/own-control.md. Do not edit. -->

This is the TypeScript of the guide. The [reference](typescript.md) has the rest of the API.

At the end you have a window that rates a film with stars. No kind of node has stars, so the application draws them. They work with the mouse and the keys, screen readers know them, and they have the colours of the platform, light and dark.

## 1. Two parts

The program has two parts. One is the interface, which is the same on every platform. The other is the control, a widget of the platform in a `NativeHost`. It is in a file of its own for each platform, because GTK, Windows, AppKit and a browser have nothing in common here.

First ask whether you need one. A control of your own is 200 to 300 lines for each platform. Five Buttons in a Row, or a Slider, are ten lines for all.

- **TypeScript** uses the same files in C as C++, as JavaScript has no way of its own to call C. They are built as a library beside the program, and the package [koffi](https://koffi.dev/) calls it (`npm install koffi`).

Below, each part has the code of each platform. That of the control is in C, on macOS in Objective-C.

## 2. The value

The state holds the value, not the control. The control gets each new value from the state, and tells the application when the user wants another one.

```ts
const rating = ui.state(3);
// The control has changed by itself when it calls this.
const stars = new Stars("Rating", (value) => rating.set(value));
```

`content` puts the control into the host. `follow` brings the state into the control: its function runs when the interface is there, and then after each change. So it does not matter whether the user, a menu or the button "Clear" has changed the state. A second `follow` does the same for "disabled".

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

In the control, two functions belong to that. `show` takes a value and does not report it. `choose` is for what the user does: it shows the value, and then reports it. Keep the two apart, or a change goes round in circles.

### Linux, GTK4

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

### Windows, Win32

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

### macOS, AppKit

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

The last part tells the control that it is disabled. The host keeps the mouse and the keys away from it, but most platforms do not change how it looks, and GTK does not tell screen readers.

## 3. The widget

A widget needs a type, a size and a function that draws it.

The size is 136 by 24, in logical pixels. The host asks for it, and the layout gives the control that much, unless the node has a `width` or `grow`. On Windows a window has no size by nature: the host takes the size that it has when it comes.

On Windows the control is a trackbar with another look. That is less work than a new class of windows: the trackbar has the arrow keys, and screen readers know it.

### Linux, GTK4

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

### Windows, Win32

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

### macOS, AppKit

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

TypeScript needs a wrapper that calls the functions in C: the file [stars.ts](https://github.com/ventrion/nativane/blob/main/docs/guides/own-control/stars.ts). koffi keeps a function that C has got until it is released, and releasing one that C may still call is not defined. So there is one of each for all ratings, which are told apart by a number. Install koffi with `npm install koffi`, and compile the library once, in the directory of the program:

```text
# Linux
cc -shared -fPIC -O2 stars_gtk.c -o libstars.so $(pkg-config --cflags --libs gtk4) -lm

# Windows, in the prompt of Visual Studio
cl /LD /O2 stars_win32.c /link /EXPORT:stars_new /EXPORT:stars_show /EXPORT:stars_enable /OUT:stars.dll comctl32.lib gdi32.lib gdiplus.lib ole32.lib oleacc.lib uuid.lib uxtheme.lib user32.lib

# macOS
clang -dynamiclib -fobjc-arc -O2 stars_appkit.m -o libstars.dylib -framework AppKit
```

## 4. Mouse, keys and focus

What the mouse can do, the keys must do too. Here a click on a star chooses it. The arrows go one up or down, Home and End go to the ends, and a digit chooses directly.

A control that is dragged has GTK4 follow it with `GtkGestureDrag`: its signal `drag-begin` gives the place of the press, and `drag-update` and `drag-end` give how far the pointer is from there, not where it is.

- A click also takes the focus.
- Tab must stop at the control. Each platform has a word for that, such as `focusable`.
- Give back every key that you have no use for. Otherwise Tab, the shortcuts and Enter do not work while the control has the focus.
- Leave the wheel alone. Otherwise a user who scrolls past it changes the value.

### Linux, GTK4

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

### Windows, Win32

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

### macOS, AppKit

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

## 5. A name for screen readers

A screen reader sees no stars. Tell it four things: what the control is (a slider), what it is called ("Rating"), its value, and that it is disabled. A slider can also be set from there, so the control takes a value from the screen reader as it takes one from the keys.

On Windows the trackbar says its value in per cent: three stars are 60 %. On the other platforms the control gives a text, such as "3 of 5".

With GTK4 the class of the widget also has to implement `GtkAccessibleRange`, as the one of section 3 does. Without that interface a screen reader gets no value, and nothing says so.

Name the control and not the host. The focus is in the control, and its name is what is read out. Give the host no `accessible_label`: a screen reader would then meet the name twice.

### Linux, GTK4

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

### Windows, Win32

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

### macOS, AppKit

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

## 6. Draw

The function that draws gets the size and the state, and draws all of it. It changes nothing and does not wait. The platform calls it when it needs a picture. After a change, ask for a new picture (`queue_draw`, `InvalidateRect`, `setNeedsDisplay`) and return. Several changes before the next picture cost one drawing.

- **Scale.** Think in logical pixels. GTK and AppKit bring them to the scale of the screen. On Windows and in a canvas you multiply yourself, and ask for the scale each time: the window may be on another screen by now.
- **Smooth edges.** On Windows, GDI has none. GDI+ has.
- **No flicker.** On Windows, draw beside the screen first.

### Linux, GTK4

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

### Windows, Win32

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

### macOS, AppKit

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

## 7. The colours of the platform

Do not write down a colour. Ask the platform for one of its own, each time you draw. Then the control is right in a dark window, with a contrast theme, and in the accent colour that the user has chosen.

The control also needs a look for "disabled", and a ring for the focus. Take that of the platform. On Windows and in GTK it shows only once the user works with the keys. On Windows ask for a new picture when the focus comes or goes.

### Linux, GTK4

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

### Windows, Win32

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

### macOS, AppKit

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

Look at it in both. On Linux start the program with `GTK_THEME=Adwaita:dark`. Windows and macOS have a setting for it, and the tools for developers of a browser too.

## 8. Move, and stop

A new value fills the stars one after the other. An animation has three rules:

- **It ends.** Each picture asks for the next one only while something still moves. A timer that goes on keeps the processor awake, and empties a battery.
- **It goes by the clock,** not by the number of pictures. Else it is twice as fast on a screen with 120 pictures a second.
- **It is off** if the user has switched animations off. Each platform has a setting for that. The new value is then there at once.

The state has the new value from the start. Only the picture comes after, so nobody has to wait for it.

### Linux, GTK4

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

### Windows, Win32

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

### macOS, AppKit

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

An animation that never ends also has to stop while nobody sees it. [Show 3D](https://github.com/ventrion/nativane/blob/main/docs/guides/3d.md#5-turn-and-rest) says how on each platform.

## 9. For agents

An agent sees the host and the type of the widget, not what is in it. Tell it: `kind_name` says what the control is, `value` what it shows, and `parts` where the stars are. Nobody else sees these. With `on_set_value` and `on_click_part` an agent rates as the user does. A value that the program does not take is a failed action for the agent, as `value` stays what it was.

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

### stars.h

```c
// The rating for C++, Go and TypeScript. It is in a file for each platform: stars_gtk.c,
// stars_win32.c and stars_appkit.m.
#ifndef STARS_H
#define STARS_H

#ifdef __cplusplus
extern "C" {
#endif

// The control for the content of a NativeHost: a GtkWidget *, an HWND or an NSView *.
// `on_change` is called with `data` when the user has changed the value, and `free_data`
// once the control is gone. Until the host has it, nobody owns it.
void *stars_new(const char *name, void (*on_change)(void *data, int value), void *data,
    void (*free_data)(void *data));

// Shows a value, without a call of `on_change`.
void stars_show(void *stars, int value);

void stars_enable(void *stars, int is_enabled);

#ifdef __cplusplus
}
#endif

#endif
```

### stars.ts

```ts
// The rating in TypeScript: the file in C, or in Objective-C on macOS, as a library beside the
// program. JavaScript cannot call C by itself, so the package koffi does.
//
// Build the library once, in the directory of the program. On Linux:
//
//   cc -shared -fPIC -O2 stars_gtk.c -o libstars.so $(pkg-config --cflags --libs gtk4) -lm
//
// On Windows, in the prompt of Visual Studio:
//
//   cl /LD /O2 stars_win32.c /link /EXPORT:stars_new /EXPORT:stars_show /EXPORT:stars_enable ^
//       /OUT:stars.dll comctl32.lib gdi32.lib gdiplus.lib ole32.lib oleacc.lib uuid.lib ^
//       uxtheme.lib user32.lib
//
// On macOS:
//
//   clang -dynamiclib -fobjc-arc -O2 stars_appkit.m -o libstars.dylib -framework AppKit

import process from "node:process";
import { fileURLToPath } from "node:url";

import koffi from "koffi";

const file = process.platform === "win32" ? "stars.dll"
  : process.platform === "darwin" ? "libstars.dylib" : "libstars.so";
const library = koffi.load(fileURLToPath(new URL(file, import.meta.url)));
const CHANGED = koffi.pointer(koffi.proto("void", ["void *", "int"]));
const GONE = koffi.pointer(koffi.proto("void", ["void *"]));
const starsNew = library.func("stars_new", "void *", ["str", CHANGED, "void *", GONE]);
const starsShow = library.func("stars_show", "void", ["void *", "int"]);
const starsEnable = library.func("stars_enable", "void", ["void *", "int"]);

// Releasing a function that C may still call is not defined. So there is one of each for all
// ratings, which are told apart by a number.
const handlers = new Map<bigint, (value: number) => void>();
let last = 0n;
const changed = koffi.register(
  (number: bigint, value: number) => handlers.get(number)?.(value),
  CHANGED,
);
const gone = koffi.register((number: bigint) => void handlers.delete(number), GONE);

export class Stars {
  /** The address of the widget, for the content of a NativeHost. */
  readonly widget: bigint;

  /** `onChange` is called when the user has changed the value. */
  constructor(name: string, onChange: (value: number) => void) {
    last += 1n;
    handlers.set(last, onChange);
    this.widget = starsNew(name, changed, last, gone) as bigint;
  }

  /** Shows a value, without a call of `onChange`. */
  show(value: number): void {
    starsShow(this.widget, value);
  }

  enable(on: boolean): void {
    starsEnable(this.widget, on ? 1 : 0);
  }
}
```

### stars_gtk.c

```c
//go:build linux

// The rating on Linux: a widget of GTK4.

#include <gtk/gtk.h>
#include <math.h>

#include "stars.h"

// (part: widget)

// (part: animation)

// (part: value)

// (part: input)

// (part: names)

// (part: drawing)

// (part: colors)

static void own_stars_init(OwnStars *self)
{
    follow_the_theme(gtk_widget_get_display(GTK_WIDGET(self)));
    take_input(self);
}

void *stars_new(const char *name, void (*on_change)(void *data, int value), void *data,
    void (*free_data)(void *data))
{
    OwnStars *self = g_object_new(own_stars_get_type(), NULL);
    self->on_change = on_change;
    self->data = data;
    self->free_data = free_data;
    set_name(self, name);
    return self;
}
```

### stars_win32.c

```c
//go:build windows

// The rating on Windows: a trackbar that is drawn in another way. So it has the keys, and
// screen readers know what it is and can set it.

#ifndef UNICODE
#define UNICODE
#endif
#define COBJMACROS
#include <windows.h>

#include <commctrl.h>
#include <initguid.h>
#include <math.h>
#include <oleacc.h>
#include <stdlib.h>
#include <uxtheme.h>

#include "stars.h"

// (part: widget)

// (part: animation)

// (part: value)

// (part: input)

// (part: names)

// (part: colors)

// (part: drawing)
```

### stars_appkit.m

```objc
//go:build darwin

// The rating on macOS: a view of AppKit, with ARC.

#import <AppKit/AppKit.h>

#include "stars.h"

static void draw(double filled, BOOL is_enabled);

// (part: widget)

// (part: value)

// (part: input)

// (part: names)

// (part: colors)

// (part: animation)

@end

// (part: colors)

// (part: drawing)

// (part: widget)

void stars_show(void *stars, int value)
{
    [(__bridge OwnStars *)stars show:value];
}

void stars_enable(void *stars, int is_enabled)
{
    [(__bridge OwnStars *)stars enable:is_enabled != 0];
}
```
