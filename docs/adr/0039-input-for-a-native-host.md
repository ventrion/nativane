# An agent uses the pointer and keys on a widget in a NativeHost, within the process

An agent that writes a control of its own could only test what the application says of it. In the trial a handler for dragging that was no function passed every test and ended the program at the first movement of a real mouse. [The proposal](../proposals/host-input.md) has the probes. The contract is in section 7 of the architecture document.

## Decisions

**The input is made in the process of the application.** XTEST, `SendInput` and the portals move the pointer of the person, and go to whatever is in front. They would also break [ADR 0016](0016-inspection-on-windows.md): through the socket, an agent could operate other programs.

**On GTK4 it goes in where the compositor or the X server hands it over.** GTK 4 has no function that makes an event, and to emit the signals of a gesture would run the handlers without an event, a state or a grab. So, on Wayland, the functions that GDK has given libwayland for the pointer and the keyboard are called as libwayland calls them. On X11, `XPutBackEvent` puts events of XInput 2 into the queue of the connection. The owner has accepted this, only with the feature `inspect`.

**It rests on** the order and the arguments of the events of `wl_pointer` and `wl_keyboard`, which the protocol only ever adds to; on the structures of `XInput2.h` and on Xlib copying an event that is put back (libX11 1.3); and on GDK having a listener on the objects that `gdk_wayland_device_get_wl_pointer` and `gdk_wayland_device_get_wl_keyboard` give. GTK promises none of the last. The functions are looked up in the libraries that are loaded, as not every GTK has both ways.

**Each event is looked at twice.** Before it is made, GTK is asked what is at the place. When it comes back out of the queue of GDK, a controller on the window sees it before any widget does, and asks again. One that would reach another widget by now goes no further, such as the release of a Tab that has led out of the host.

**That controller also shows that the way still works.** Each event has to come back within a second. If a GTK takes its events another way, nothing comes, and the action fails with a message that says so. The tests compare what a widget hears with what it hears from XTEST, so they fail as well. If a function is missing, the backend does not have the capability `host_input`. In neither case is a handler called instead.

**One notch, one press at a time.** Each step waits until the application has had its turn, as between two events of a user. Only the press and the release of a key go in together: GDK repeats a key that is down, and so none ever is when the loop runs.

**A drag out of the widget is refused, on Wayland too.** The proposal had it for X11 alone, where GTK takes the real pointer for it. On Wayland GTK asks the compositor, which ignores it, as the input has none of its numbers. GTK would then wait for the end of a drag that never began.

**On Wayland the pointer is not taken out of another window of the application.** The compositor would go on to send its movements, and GDK would give them to the window that it was told of last. So the input is refused while the person points at another window of the program.

## Consequences

- A control can still tell this from a user on Wayland: the number of the input is none of the compositor's, so it refuses a popup that takes the input, and the clipboard.
- After a layout GTK asks the X server where the pointer is. If the real one is over the window, a `hover` ends there.
- GTK gives a click to what it saw under the pointer last. So a person who clicks in the window after an agent has used it, without the least movement before, clicks where the pointer of the agent was. The first movement of the mouse puts that right.
- Left out are touch, pen, the middle button, popups of the widget, and characters that need an input method.
- Windows, macOS and the guide follow. Until then their backends answer that they cannot yet, and a page always says what to do instead.
