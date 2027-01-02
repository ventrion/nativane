# A control of your own

<!-- Generated from docs/guides/own-control.md. Do not edit. -->

This is the Rust of the guide. The [reference](rust.md) has the rest of the API.

At the end you have a window that rates a film with stars. No kind of node has stars, so the application draws them. They work with the mouse and the keys, screen readers know them, and they have the colours of the platform, light and dark.

## 1. Two parts

The program has two parts. One is the interface, which is the same on every platform. The other is the control, a widget of the platform in a `NativeHost`. It is in a file of its own for each platform, because GTK, Windows, AppKit and a browser have nothing in common here.

First ask whether you need one. A control of your own is 200 to 300 lines for each platform. Five Buttons in a Row, or a Slider, are ten lines for all.

- **Rust** can on every platform.

## 2. The value

The state holds the value, not the control. The control gets each new value from the state, and tells the application when the user wants another one.

```rust
let rating = ui.state(3);
// The control has changed by itself when it calls this.
let stars = Stars::new("Rating", move |value| rating.set(value));
```

`content` puts the control into the host. `follow` brings the state into the control: its function runs when the interface is there, and then after each change. So it does not matter whether the user, a menu or the button "Clear" has changed the state. A second `follow` does the same for "disabled".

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

In the control, two functions belong to that. `show` takes a value and does not report it. `choose` is for what the user does: it shows the value, and then reports it. Keep the two apart, or a change goes round in circles.

### Linux, GTK4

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

### Windows, Win32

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

### macOS, AppKit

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

### Browser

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

The last part tells the control that it is disabled. The host keeps the mouse and the keys away from it, but most platforms do not change how it looks, and GTK does not tell screen readers.

## 3. The widget

A widget needs a type, a size and a function that draws it.

The size is 136 by 24, in logical pixels. The host asks for it, and the layout gives the control that much, unless the node has a `width` or `grow`. On Windows a window has no size by nature: the host takes the size that it has when it comes.

On Windows the control is a trackbar with another look. That is less work than a new class of windows: the trackbar has the arrow keys, and screen readers know it.

### Linux, GTK4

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

### Windows, Win32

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

### macOS, AppKit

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

### Browser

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

## 4. Mouse, keys and focus

What the mouse can do, the keys must do too. Here a click on a star chooses it. The arrows go one up or down, Home and End go to the ends, and a digit chooses directly.

A control that is dragged has GTK4 follow it with `GtkGestureDrag`: its signal `drag-begin` gives the place of the press, and `drag-update` and `drag-end` give how far the pointer is from there, not where it is.

- A click also takes the focus.
- Tab must stop at the control. Each platform has a word for that, such as `focusable`.
- Give back every key that you have no use for. Otherwise Tab, the shortcuts and Enter do not work while the control has the focus.
- Leave the wheel alone. Otherwise a user who scrolls past it changes the value.

### Linux, GTK4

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

### Windows, Win32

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

### macOS, AppKit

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

### Browser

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

## 5. A name for screen readers

A screen reader sees no stars. Tell it four things: what the control is (a slider), what it is called ("Rating"), its value, and that it is disabled. A slider can also be set from there, so the control takes a value from the screen reader as it takes one from the keys.

On Windows the trackbar says its value in per cent: three stars are 60 %. On the other platforms the control gives a text, such as "3 of 5".

With GTK4 the class of the widget also has to implement `GtkAccessibleRange`, as the one of section 3 does. Without that interface a screen reader gets no value, and nothing says so.

Name the control and not the host. The focus is in the control, and its name is what is read out. Give the host no `accessible_label`: a screen reader would then meet the name twice.

### Linux, GTK4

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

### Windows, Win32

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

### macOS, AppKit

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

### Browser

```javascript
// The name is set in `makeStars`, and the value in `attributeChangedCallback`.
#setRole() {
  this.tabIndex = 0;
  this.role = 'slider';
  this.ariaValueMin = 0;
  this.ariaValueMax = 5;
}
```

## 6. Draw

The function that draws gets the size and the state, and draws all of it. It changes nothing and does not wait. The platform calls it when it needs a picture. After a change, ask for a new picture (`queue_draw`, `InvalidateRect`, `setNeedsDisplay`) and return. Several changes before the next picture cost one drawing.

- **Scale.** Think in logical pixels. GTK and AppKit bring them to the scale of the screen. On Windows and in a canvas you multiply yourself, and ask for the scale each time: the window may be on another screen by now.
- **Smooth edges.** On Windows, GDI has none. GDI+ has.
- **No flicker.** On Windows, draw beside the screen first.

### Linux, GTK4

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

### Windows, Win32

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

### macOS, AppKit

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

### Browser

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

## 7. The colours of the platform

Do not write down a colour. Ask the platform for one of its own, each time you draw. Then the control is right in a dark window, with a contrast theme, and in the accent colour that the user has chosen.

The control also needs a look for "disabled", and a ring for the focus. Take that of the platform. On Windows and in GTK it shows only once the user works with the keys. On Windows ask for a new picture when the focus comes or goes.

### Linux, GTK4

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

### Windows, Win32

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

### macOS, AppKit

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

### Browser

```javascript
// These are names for the colours of the platform, light or dark. The browser knows which,
// if the page has `color-scheme: light dark`, as that of Nativane has.
const colors = `
      :host { color: AccentColor; }
      :host([aria-disabled="true"]) { color: GrayText; }
      :host(:focus) { outline: none; }
      :host(:focus-visible) { outline: 2px solid; outline-offset: 3px; border-radius: 4px; }`;
```

Look at it in both. On Linux start the program with `GTK_THEME=Adwaita:dark`. Windows and macOS have a setting for it, and the tools for developers of a browser too.

## 8. Move, and stop

A new value fills the stars one after the other. An animation has three rules:

- **It ends.** Each picture asks for the next one only while something still moves. A timer that goes on keeps the processor awake, and empties a battery.
- **It goes by the clock,** not by the number of pictures. Else it is twice as fast on a screen with 120 pictures a second.
- **It is off** if the user has switched animations off. Each platform has a setting for that. The new value is then there at once.

The state has the new value from the start. Only the picture comes after, so nobody has to wait for it.

### Linux, GTK4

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

### Windows, Win32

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

### macOS, AppKit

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

### Browser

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

An animation that never ends also has to stop while nobody sees it. [Show 3D](https://github.com/ventrion/nativane/blob/main/docs/guides/3d.md#5-turn-and-rest) says how on each platform.

## 9. For agents

An agent sees the host and the type of the widget, not what is in it. Tell it: `kind_name` says what the control is, `value` what it shows, and `parts` where the stars are. Nobody else sees these. With `on_set_value` and `on_click_part` an agent rates as the user does. A value that the program does not take is a failed action for the agent, as `value` stays what it was.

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

### stars_gtk.rs

```rust
//! The rating on Linux: a widget of GTK4.

use nativane::NativeHost;
use nativane::gtk::HostContent;
use nativane::gtk::gtk4;

use gtk4::prelude::*;
use gtk4::subclass::prelude::*;
use gtk4::{accessible, gdk, glib, gsk};

/// What the rest of the application has of the control.
#[derive(Clone)]
pub struct Stars(Widget);

glib::wrapper! {
    pub struct Widget(ObjectSubclass<imp::Widget>)
        @extends gtk4::Widget,
        @implements gtk4::Accessible, gtk4::AccessibleRange, gtk4::Buildable, gtk4::ConstraintTarget;
}

impl Stars {
    /// `on_change` is called when the user has changed the value.
    pub fn new(name: &str, on_change: impl Fn(u32) + 'static) -> Stars {
        let widget: Widget = glib::Object::new();
        widget.imp().on_change.replace(Some(Box::new(on_change)));
        // (part: names)
        Stars(widget)
    }

    pub fn put_into(&self, host: NativeHost) {
        host.content(&self.0);
    }

    // (part: value)
}

mod imp {
    use std::cell::{Cell, RefCell};

    use super::*;

    type OnChange = Box<dyn Fn(u32)>;

    // (part: widget)

    impl ObjectImpl for Widget {
        fn constructed(&self) {
            self.parent_constructed();
            let widget = self.obj();
            follow_the_theme(&widget.display());

            // (part: input)
        }
    }

    impl Widget {
        // (part: value)
    }

    impl AccessibleImpl for Widget {}

    // (part: names)
}

// (part: animation)

// (part: drawing)

// (part: colors)
```

### stars_win32.rs

```rust
//! The rating on Windows: a trackbar that is drawn in another way. So it has the keys, and
//! screen readers know what it is and can set it. To call Windows is `unsafe`.
#![allow(unsafe_code)]

use std::rc::Rc;
use std::sync::OnceLock;

use nativane::NativeHost;
use nativane::win32::{HostContent, control, windows};

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, COLOR_GRAYTEXT, COLOR_HOTLIGHT, COLOR_WINDOWTEXT, DrawFocusRect, EndPaint,
    FillRect, GetSysColor, GetTextColor, HBRUSH, HDC, InvalidateRect, PAINTSTRUCT,
};
use windows::Win32::Graphics::GdiPlus as gdi;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::Accessibility::{CAccPropServices, IAccPropServices, PROPID_ACC_NAME};
use windows::Win32::UI::Controls::{
    BPBF_COMPATIBLEBITMAP, BeginBufferedPaint, EndBufferedPaint, TBS_DOWNISLEFT, TBS_NOTICKS,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetFocus, GetKeyState, IsWindowEnabled, SetFocus, VK_CONTROL,
};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, DefWindowProcW, GetClientRect, GetParent, IsWindowVisible, KillTimer,
    OBJID_CLIENT, SPI_GETCLIENTAREAANIMATION, SendMessageW, SetTimer, SystemParametersInfoW,
    UISF_HIDEFOCUS, WINDOW_STYLE, WM_CTLCOLORSTATIC, WM_ERASEBKGND, WM_KEYDOWN, WM_KILLFOCUS,
    WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_MOUSEWHEEL, WM_NCDESTROY, WM_PAINT, WM_PRINTCLIENT,
    WM_QUERYUISTATE, WM_SETFOCUS, WM_TIMER, WM_UPDATEUISTATE, WM_USER, WS_TABSTOP,
};
use windows::core::{BOOL, PCWSTR};

/// Messages of a trackbar.
const TBM_GETPOS: u32 = WM_USER;
const TBM_SETPOS: u32 = WM_USER + 5;
const TBM_SETRANGE: u32 = WM_USER + 6;
const TBM_SETPAGESIZE: u32 = WM_USER + 21;

/// What the rest of the application has of the control.
#[derive(Clone)]
pub struct Stars(Option<HWND>);

impl Stars {
    // (part: widget)

    pub fn put_into(&self, host: NativeHost) {
        if let Some(window) = self.0 {
            host.content(window);
        }
    }

    // (part: value)
}

fn send(window: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: takes numbers, and a handle, valid or not.
    unsafe { SendMessageW(window, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))).0 }
}

// (part: widget)

// (part: value)

// (part: input)

// (part: names)

// (part: animation)

// (part: colors)

// (part: drawing)
```

### stars_appkit.rs

```rust
//! The rating on macOS: a view of AppKit. To define a class is `unsafe`.
#![allow(unsafe_code)]

use std::cell::Cell;
use std::time::Instant;

use nativane::NativeHost;
use nativane::appkit::{HostContent, objc2, objc2_app_kit, objc2_foundation};

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibilityLayoutChangedNotification, NSAccessibilityPostNotification,
    NSAccessibilitySliderRole, NSAccessibilityValueChangedNotification, NSBezierPath, NSColor,
    NSEvent, NSLineJoinStyle, NSView, NSWorkspace,
};
use objc2_foundation::{
    NSInsetRect, NSNumber, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString,
};

/// What the rest of the application has of the control.
#[derive(Clone)]
pub struct Stars(Option<Retained<View>>);

// (part: widget)

impl Stars {
    // (part: widget)

    pub fn put_into(&self, host: NativeHost) {
        if let Some(view) = &self.0 {
            host.content(view);
        }
    }

    // (part: value)
}

define_class!(
    // (part: widget)

        // (part: input)

        // (part: colors)

        // (part: names)

        // (part: animation)
    }
);

impl View {
    // (part: animation)

    // (part: value)
}

// (part: colors)

// (part: drawing)
```

### stars_web.rs

```rust
//! The rating in a browser: a custom element, whose class is in `stars_web.js`.

use nativane::NativeHost;
use nativane::web::HostContent;
use nativane::web::web_sys::Element;
use wasm_bindgen::prelude::*;

// (part: widget)

    // (part: value)
}
```

### stars_web.js

```javascript
// The rating in a browser: a custom element with a canvas.

// (part: colors)

// (part: widget)

  // (part: input)

  // (part: value)

  // (part: names)

  // (part: animation)

  // (part: drawing)
}

customElements.define('own-stars', OwnStars);

// (part: widget)
```
