# An agent uses the pointer and keys on a widget in a NativeHost, within the process

An agent that writes a control of its own could only test what the application says of it. In the trial a handler for dragging that was no function passed every test and ended the program at the first movement of a real mouse. [The proposal](../proposals/host-input.md) has the probes. The contract is in section 7 of the architecture document.

## Decisions

**The input is made in the process of the application.** XTEST, `SendInput` and the portals move the pointer of the person, and go to whatever is in front. They would also break [ADR 0016](0016-inspection-on-windows.md): through the socket, an agent could operate other programs.

**On GTK4 it goes in where the compositor or the X server hands it over.** GTK 4 has no function that makes an event, and to emit the signals of a gesture would run the handlers without an event, a state or a grab. So, on Wayland, the functions that GDK has given libwayland for the pointer and the keyboard are called as libwayland calls them. On X11, `XPutBackEvent` puts events of XInput 2 into the queue of the connection. The owner has accepted this, only with the feature `inspect`.

**It rests on** the order and the arguments of the events of `wl_pointer` and `wl_keyboard`, which the protocol only ever adds to; on the structures of `XInput2.h` and on Xlib copying an event that is put back (libX11 1.3); and on GDK having a listener on the objects that `gdk_wayland_device_get_wl_pointer` and `gdk_wayland_device_get_wl_keyboard` give. GTK promises none of the last. The functions are looked up in the libraries that are loaded, as not every GTK has both ways.

**Each event is looked at twice.** Before it is made, GTK is asked what is at the place. When it comes back out of the queue of GDK, a controller on the window sees it before any widget does, and asks again. One that would reach another widget by now goes no further, such as the release of a Tab that has led out of the host.

**That controller also shows that the way still works.** Each event has to come back within a second. If a GTK takes its events another way, nothing comes, and the action fails with a message that says so. The tests compare what a widget hears with what it hears from XTEST, so they fail as well. If a function is missing, the backend does not have the capability `host_input`. In neither case is a handler called instead.

**The request counts what the widget has got.** Each error after that says it, so that nobody types the same twice. The core adds it to whatever error the backend gives, so a new error cannot forget it.

**While a popover is open, only Escape goes through.** GTK gives a popover the keys of the whole window, and that of a text field has Copy and Paste. Without Escape an agent could not close what it has opened. The popover gets its event without the window, so for this one key it is looked at too.

**Shortcuts for the clipboard are looked for in all layouts,** as GTK does: with a Cyrillic layout on, the key that has a Latin C copies too.

**One notch, one press at a time.** Each step waits until the application has had its turn, as between two events of a user. Whoever waits for the answer has turns run without an end, and the core tells those from what the application wants. Only the press and the release of a key go in together: GDK repeats a key that is down, and so none ever is when the loop runs.

**A drag out of the widget is refused, on Wayland too.** The proposal had it for X11 alone, where GTK takes the real pointer for it. On Wayland GTK asks the compositor, which ignores it, as the input has none of its numbers. GTK would then wait for the end of a drag that never began. The same goes for selected text, which GTK drags without a `GtkDragSource`, and for a page of WebKitGTK, which drags its links and pictures itself: nobody but the engine knows where there is one, and a trial has shown that the real pointer is taken. So there a slider cannot be dragged either. A `GtkWindowHandle` is refused for a press as well: the window manager would move the window with the real pointer.

**Any popover that closes by itself covers the whole window,** whoever has opened it: GTK gives it the next press, wherever that is.

**On Wayland the pointer is not taken out of another window of the application.** The compositor would go on to send its movements, and GDK would give them to the window that it was told of last. So the input is refused while the person points at another window of the program.

**On Windows it is messages that are posted to the window of the widget.** `SendInput` is out, as it moves the pointer of the person and goes to whatever is in front. For as long as a message is handled, the thread has the keys that belong to it: a hook of the thread (`WH_GETMESSAGE`) sets them with `SetKeyboardState` as a loop takes the message out of the queue, and puts back those of the person before the next one. So it works in any loop, such as that of a menu, a scroll bar or a message box.

**There it rests on** what the documentation of Windows promises: a hook sees what `GetMessage` returns and may change it, `SetKeyboardState` changes the keys of the calling thread alone, and posted messages keep their order. Not promised are two things. A message has a mark in the upper half of `wParam` until the hook takes that off, which the messages of the mouse and the keyboard leave free. And the window with which `DoDragDrop` takes the pointer is known by the name of its class.

**How we notice that it breaks:** a message that does not come back within a second fails the action, and so does a hook that cannot be set. The tests compare what a control hears with what it hears from `SendInput`, at two scales.

**The thread of an application has the same keys as another one if a window of that is in its own,** such as the browser of WebView2. So the whole window is refused then, and not only the part that belongs to the other.

**A drag out of a widget is ended and not foreseen.** Nothing tells before that a control will call `DoDragDrop`. That follows the real pointer and offers what is dragged to the window below it at once, before it looks at any message. So as soon as it takes the pointer, a window of one pixel of our own is put below the real one until the drag is over, and it gets Escape.

**A window behind another program gets the focus within its own thread,** as it will have it when the person comes back. It does not come to the front.

## Consequences

- A control can still tell this from a user on Wayland: the number of the input is none of the compositor's, so it refuses a popup that takes the input, and the clipboard.
- After a layout GTK asks the X server where the pointer is. If the real one is over the window, a `hover` ends there.
- GTK gives a click to what it saw under the pointer last. So a person who clicks in the window after an agent has used it, without the least movement before, clicks where the pointer of the agent was. The first movement of the mouse puts that right. To take the pointer out of the window after each action would end the `hover` that an agent takes a picture of.
- A text that gets selected replaces the primary selection, as GTK gives each selection to it.
- `libc` is a direct dependency of the GTK backend now, for `dlsym`, and only with this feature. `glib` depends on it anyway.
- On Windows a control that asks for the real devices instead of its messages can tell the difference: `GetCursorPos`, `GetAsyncKeyState`, `GetMessagePos`, `DragDetect`. There is no `WM_MOUSEHOVER`, no `WM_SETCURSOR`, no raw input.
- Left out are touch, pen, the middle button, popups of the widget, and characters that need an input method.
- macOS and the guide follow. Until then that backend answers that it cannot yet, and a page always says what to do instead.
