# Keys and the pointer for what is in a NativeHost

A proposal, written on 2027-01-01 for ticket 09n357, and accepted with its three recommendations. It is built for GTK4, Windows and macOS, with what is [different](#8-what-became-different). Before that, two probes, on GTK4 and on Windows, had tested the way that the input takes. Terms are those of [CONTEXT.md](../../CONTEXT.md).

## In short

- **Six new actions for a NativeHost:** `hover`, `press`, `drag`, `wheel`, `key` and `type`. An agent tries its own control with them as a user would.
- **The input is made within the process of the application,** and only for the window with the host. The pointer and the keyboard of the person stay as they are, and nothing reaches another program.
- **GTK4 and Windows: tried, and it works,** also for a window that is behind another one on Windows. The mistake of the [trial](../acceptance-m5.md#what-they-stumbled-over), a handler for dragging that is no function, ends the program of each probe at the first movement with the button held, as with a real mouse.
- **macOS:** the way of our own tests. Hovering is not tried yet.
- **In a browser it is refused.** What drives the page, such as Playwright, has real input, and the error says where to click.

**Questions to the owner:**

1. **May the GTK backend hand its input to GDK at the place where the compositor or the X server does?** GTK 4 has no function for it. The functions used are public ones of libwayland and Xlib, but GTK does not promise that this works. I recommend yes, only with the feature `inspect`.
2. **Leave the browser out, with an error that helps?** I recommend yes.
3. **Refuse the keys for copy, cut and paste?** They would read or replace what the person has in the clipboard. I recommend yes, at first.

## 1. The commands

```
$ nativane press level 92,12
level  Level  value="7"  16,16 136x24  focused
$ nativane press stars 4                    # the middle of a part
$ nativane drag level 10,12 92,12           # press, move, release; more places make a way with corners
$ nativane hover level 30,12                # the pointer stays there, for a screenshot
$ nativane wheel level 92,12 3              # notches, down; -3 is up
$ nativane key level Right Right Shift+End
$ nativane type level "12.5"
```

- **A place** is `x,y` in logical pixels from the top left corner of the host, as the frames of the parts are. Any other text is the name of a part. A part whose name looks like a place is reached by its place.
- **Options** of `press` and `drag`: `--with Shift` (or `Ctrl`, `Alt`, joined with `+`) and `--button right`; of `press` also `--double`.
- **Keys** are written as [shortcuts](../architecture.md#menus) are, `Ctrl` being Command on macOS, and also `Tab`, `Escape`, `Space`, `Backspace` and single characters. They need the focus in the host, which `focus` or a `press` gives.
- **No command leaves anything pressed.** So there is no `press` without its release: an agent that stops halfway would leave the application with a button held.
- **The answer** is the line of the node after the turn, as for every action. If the program ends, the command already says that it may have ended, with exit code 3. The message should also name the action.
- **`click` stays what it is:** on a part it asks the application (`click_part`), so it tests the handler for agents. `press` tests the control. The help, the guide and the skill have to say that in one line.

**In the protocol** they are values of `action`, with `value` as a text or a list of texts, just as above, and the optional members `with`, `button` and `double`. **Over MCP** the tool `action` takes them too.

## 2. How the input is made

**GTK4.** GTK 4 has no function that makes an event, and [`gdk_display_put_event`](https://docs.gtk.org/gdk4/method.Display.put_event.html) is deprecated and has nothing to put. Emitting the signals of a gesture would run the handlers, but without an event, a state or a grab. So the input goes in one step earlier:

- **Wayland:** the functions that GDK has given libwayland for the pointer and the keyboard ([`wl_proxy_get_listener`](https://wayland.freedesktop.org/docs/html/apb.html)) are called as libwayland calls them. Their form is that of the Wayland protocol, which does not change.
- **X11:** `XPutBackEvent` puts an event of XInput 2 into the queue of the program.

The probe, in C with GTK 4.18.6 under Xvfb and Weston 14, had the same outcome on both: hover, press, double click, drag with a grab beyond the edge, wheel, keys with modifiers, text in a `GtkEntry`, Tab. In what the handlers log, a real click by XTEST looks the same. The real pointer of the X server did not move.

**Windows.** `SendInput` is out: it moves the pointer of the person and goes to whatever is in front. Instead, messages are posted to the window of the control. Just before each is dispatched, a hook of the thread (`WH_GETMESSAGE`, which the backend has for embedded Windows) sets the keys with [`SetKeyboardState`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setkeyboardstate), which changes them for this thread alone.

The probe, on Windows Server 2025, both in front and behind Notepad: `GetKeyState`, `SetCapture`, text in an `EDIT`, Tab, a button, a trackbar that is dragged and a scroll bar with a loop of its own all work. Notepad stayed in front and the pointer where it was. Windows sends `WM_MOUSELEAVE` at once, as the real pointer is elsewhere; the hook can take it away.

**macOS.** `NSEvent`s are made and posted within the process, as [our tests](../../crates/nativane-appkit/tests/appkit/support.rs) do, which needs no permission. Posted ones also reach a control that fetches events itself while it is dragged. Keys go to the window directly, as AppKit gives them only to the one in front, so the menu bar does not see them. Whether hovering (`NSTrackingArea`) can be done like this is the first thing to try there.

**In a browser** events of a script have [`isTrusted`](https://developer.mozilla.org/en-US/docs/Web/API/Event/isTrusted) false: no focus moves, no text is typed, and [`setPointerCapture`](https://w3c.github.io/pointerevents/#dom-element-setpointercapture), which a control uses to be dragged, fails for a pointer that does not exist. A right control would look broken.

**What a control can still tell apart from a user:**

| | |
|---|---|
| GTK4 | on Wayland the serial number of the input is none of the compositor's, so it may refuse what needs one: a popup that takes the input, the clipboard, dragging to other programs. On X11 a popup makes GTK ask for the real pointer. |
| Windows | `GetCursorPos` and `GetAsyncKeyState` tell of the real devices, and `GetMessagePos` is wrong. No `WM_MOUSEHOVER`, no touch or pen (`WM_POINTER`), no raw input. |
| macOS | `NSEvent.mouseLocation`, `pressedMouseButtons` and the class property `modifierFlags` tell of the real devices. |

The guide on own controls should say to take the place and the keys from the event, which is right for users too.

## 3. What may never happen

- **The pointer or keyboard of the person is moved or taken.** No `SendInput`, XTEST, `CGEventPost` or portal. While the person holds a button, the action is refused. One exception is left: a control that opens a popup or drags something out on X11 has GTK grab the real pointer, as `click` on a Select may today. `drag` is refused there for a control with a `GtkDragSource`.
- **Another program gets it.** The input never leaves the process. On Windows a window of another process or thread inside the host, such as that of WebView2, is refused.
- **Another window or node gets it.** Before each step the backend asks the platform what is at the place, and it has to be the widget of the host or in it. Only a drag may go on outside, as long as the control holds the pointer. Before each key the focus has to be in the host. If Tab leads out, the rest is not sent, and the error says how many keys were. A key that the control does not take goes on to its window, as for a user: Escape may close a Dialog.
- **A password field gets it.** `key` and `type` are refused if the focus is in one: `GtkPasswordEntry` or a `GtkText` that hides its text, an `EDIT` with `ES_PASSWORD`, an `NSSecureTextField`. One that the application draws itself cannot be recognised.
- **A dialog of the system gets it.** It is another window, and often another process. While one is in front, actions are refused as today.
- **An agent gets more than [ADR 0016](../adr/0016-inspection-on-windows.md) allows.** The actions come over the same socket, and do only what the application can do to itself. `SendInput` would break this: through an application that runs as administrator, an agent could operate every window.

**What is refused,** with the codes that there are (-32003 and its reasons):

| Reason | When |
|---|---|
| `hidden`, `disabled`, `covered`, `not_ready` | as for every action; `covered` also if another node is on top at the place |
| `unsupported` | no NativeHost; nothing in it; the platform cannot do it; a password field; the clipboard; a window of another process |
| `failed` | a place outside of the host, with its size; no such part, with those there are; the focus is not in the host, with the advice to use `focus`; no key types this character; the person holds a button |
| -32602 | what is neither a place nor a key, or a drag with one place |

A host that is out of view is scrolled to first, as for other actions.

## 4. Where a platform cannot do it

The backend has a new capability, `host_input`, which `tree` shows. Without it the answer is `unsupported`, with what to do instead:

- **Browser:** "a page cannot make the input of a user. Use the mouse of what drives the page: this place is at 108,28 in the page, in Playwright `page.mouse.click(108, 28)`."
- **Wayland without a pointer or keyboard,** as in a compositor without a seat, which the probe met: "the compositor has no pointer now. On a desktop, connecting a pointer or any input of a virtual one is enough. Under a compositor that never has one, start the program under X11, such as with `xvfb-run` and `GDK_BACKEND=x11`."
- **Hover on macOS,** if the trial fails: the same way, for `hover` alone.

Never does an action fall back to calling handlers. That is the self-test that passed in the program that crashed.

## 5. Nodes of our own kinds

They get none of it: `unsupported`, with the action to use instead. Their actions go through the control of the platform already, are the same everywhere, and answer with what came of them. Places would make tests depend on the layout and on the look of each platform. That a Button reacts to the mouse is our business and that of the platform, not that of the agent. An extension, such as the canvas, is a NativeHost and gets all six.

## 6. The tests

- **Each platform:** a control that logs what it gets, operated once by the actions and once by the real input that the tests have today (XTEST, `SendInput`, on macOS the events of the tests). Both logs have to be the same but for the table in section 2. GTK runs it under X11 and under Weston, which is a new package in the container.
- **Limits:** each line of section 3 has a test: the real pointer before and after, a neighbour that hears nothing, a password field, a Dialog in front, a place outside, Tab out of the host, a window behind another program.
- **The guides:** the stars and the solid in 3D, in every language, by `press`, `drag` and `key` in the tests that the examples have, and the canvas by the same.
- **The browser:** the error, and that its place is right for `page.mouse`.
- **The trial again:** the C++ program that crashed has to end at `drag`. Then the task "level" with model G in three languages, with the skill saying how to try a control. It counts whether the model uses the actions, and whether it finds its mistakes.

## 7. What it costs

- **Size:** an estimate, to be measured: 10 to 30 kB in each library, no new dependency for Windows and macOS. For GTK the functions of libwayland, Xlib and libXi are looked up while the program runs, as not every GTK has both, so nothing more is linked. All of it needs a new feature of the backends, which `inspect` switches on. Without it nothing of it is there.
- **For agents:** the list of the tools has 2891 bytes of the 3000 that we allow. The six actions need about 500 more, so the limit has to go to 3500.
- **Upkeep:** the way into GDK can break with a new GTK. The tests show that, and a program that does not find the functions says `unsupported`.
- **Work, in this order:** protocol, command and GTK4 (large); Windows (medium); macOS (medium); the error in the browser, the guide, the skill and the trial (medium).

**Left out at first:** touch, pen and pinch, the middle button, dragging to other programs, popups that the control opens as windows of their own, and characters that need an input method.

**Not tried:** GNOME and KDE as compositors, other versions of GTK than 4.18, a window of GTK that is not in front, a scale other than 1, the right button, on Windows a double click, anything on macOS for this proposal, and WebKitGTK or WebView2 as the content.

## 8. What became different

What holds is in [section 7 of the architecture document](../architecture.md#7-inspection), and why in [ADR 0040](../adr/0040-input-for-a-native-host.md).

- **`drag` out of a `GtkDragSource` or of a selected text** is refused on Wayland too, not only on X11.
- **`covered`** is the answer as long as any popover that closes by itself is open in the window, also one that is elsewhere. Only the key Escape goes through, if the focus is in the host.
- **On Wayland the pointer is refused** while the person points at another window of the program.
- **A page of the browser view** gets five of the six. `drag` is refused, as the engine would drag a link or a picture out of the window with the real pointer.
- **On Windows nothing is given as long as another thread shares the keys,** and not only to a window of that: with WebView2 in any window of the application, and while a dialog for files is open.
- **On Windows a widget that moves its window** with the press has that ended, as a drag out of it is, and the action fails.
- **A `GtkWindowHandle`** gets no press and no drag, and Ctrl with a letter of another script is refused.
- **An error on the way says how much has arrived,** in the message and as `done`.
- **The size** is more than the estimate. On Linux with ARM, built for release and stripped, the library for C has 130 kB more with the inspection and 10 kB without it, the example `counter` 99 kB and 22 kB. Without the inspection it is the part of the core, which reads places and keys. A program in a page has 12 kB more, compressed.
- **On macOS `hover` is refused** where a widget also follows the movements of the pointer, as AppKit tells those only of the real one. That the pointer comes and goes can be made.
- **On macOS a drag out of a widget** is refused before it begins, by whatever view it is.
- **`libc`** is a direct dependency of the GTK backend, only with this feature.

With GTK4, three things can surprise the person at the computer: move the mouse before you click after an agent has used the window; selecting a text replaces the primary selection; and on X11 a layout ends `hover` if the real pointer is over the window.
