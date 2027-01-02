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

**On macOS `hover` tells a widget that the pointer comes and goes, and no more.** Tried on macOS 15, 26 and 27, with areas that are always active and with those of the window in front. The application itself never was in front: the runners of GitHub did not give it that. So this is still to be tried there:

- An `NSEvent` of `enterExitEvent…` whose `trackingNumber` is the address of the area reaches the owner of the area as `mouseEntered:` or `mouseExited:`. Nothing promises that number, so the event is asked for its `trackingArea` first.
- A `mouseMoved` that is posted reaches no area, neither as an `NSEvent` nor made from a `CGEvent` with the number of the window, also after `mouseEntered:`. AppKit follows the real pointer there. `cursorUpdate` does not arrive either.

So `hover` is refused where an area asks for `mouseMoved:`. To call that method instead would be a handler that is called in place of the widget.

**On macOS the pointer goes through the queue of the program, and a key to the window.** A control that is dragged takes the next events out of the queue itself, so they have to be there. `NSApplication` gives a key in the queue only to the window in front. A key that is given to the window instead passes by the menu bar, which could otherwise paste or quit. In a window of a program around the tree that is not in our hands, and neither in a page, as WebKit asks the bar for what the page has not taken. There a key with Command is refused. WebKit then hands such a key to `NSApplication`, which would give it to whatever window of the program is in front, maybe that in which the person types. So a key that was made here and comes back goes no further, and does not count as one that the person holds.

**On macOS two questions of AppKit are answered for the time of a press.** AppKit keeps the first click in a window that is not in front from a view that does not say `acceptsFirstMouse:`, which most have never thought of. And `NSEvent.pressedMouseButtons` tells of the real mouse, by which a slider ends a drag up to macOS 26. Both methods get another implementation in this process (`method_setImplementation`), and then their own again: the first until the one view was asked once, the second while the button is held here.

**Others may replace the same methods, before, during and after.** So the implementation that was there goes back only if ours is still in its place. What somebody has put there meanwhile stays, and calls ours as the one before. Ours are therefore blocks (`imp_implementationWithBlock`): each knows what it has found, hands on to that whenever nothing is held, and is never freed. One that is found again is used again, so there are only as many as others have put something there.

**What would take the real pointer does not begin.** With `beginDraggingSessionWithItems:event:source:` and its older forms macOS drags with the real pointer, and drops what is dragged on whatever lies below it, as no real button is down. Any view may call it, so looking for an `NSDraggingSource` is not enough. While a button is held here, these methods and `performWindowDragWithEvent:` do nothing but note that they were called, and the action fails.

**All of them go back before the answer,** also when a handler panics or the application ends in the middle. The tests compare the implementations before and after every input.

**On macOS whatever lies over the host has to be known.** AppKit tells of each popover that opens (`NSPopoverWillShowNotification`), and of each menu. Any other window there is a reason to refuse: the list of a field that completes its text, or a kind of popover that a later macOS brings.

**Each event is looked at again where it is handed on, on macOS too.** Between the look and the event the loop goes round, and a timer of the widget may move the focus into a field for a password, or the person may press a button. So all checks run again right before the widget gets it: for the pointer in the monitor, for a key and the wheel in the block that gives them to the window, and for a key once more after its modifiers. An event that was given up reaches nobody any more when it comes late, however many there are. Only a release always arrives.

**While a button is held, the input does not rest on the sleep of the loop.** A control may follow the pointer in a loop that asks for events again and again, and never sleeps, or in a mode of its own, in which there is no observer. It would wait for a release that never comes, and the application with it. So a thread looks whether the input goes on, and if not for 30 ms, has the loop call it in whatever mode it is in, with a source in each mode that there is (`CFRunLoopSourceSignal`, which any thread may call). Only a mode in which there is nothing at all, no timer and no source, stays out of reach: nobody can ask for its name, and an event that another thread posts does not arrive there either. A control without any loop, which only asks `pressedMouseButtons`, gets the truth after three seconds. The thread is there only as long as an input is under way.

**The release does not end a drag of the person.** A control that follows the real pointer takes any release out of the queue. And `NSWindow` keeps one pressed view for each button, the last one, and gives the release to that; tried on macOS 27 with left and right. So when the application is about to hand on a press of the person, the window gets our release first (`sendEvent:`), while its pressed view is still the widget. `NSApp.currentEvent` is their press then, which a widget could notice.

That needs the widget to have returned from `mouseDown:`. If it runs a loop there that hands on other events, it may wait for the release in the queue. Whether it has returned tells the stack: the press of the person is then handed on no deeper in it than ours was. If it has not, ours waits until theirs is up. `pressedMouseButtons` says that before the program has the event, so we wait until that was seen too, by the monitor or as `currentEvent`, or for a second in which the loop goes round. If theirs was the same button in the same window, ours is not sent at all, and the answer says so: to call `mouseUp:` of the widget would be a handler that is called in its place. A press of theirs that is still in the queue has ours put in before it.

**A step that a control leaves in the queue counts when it is known what became of it.** A control may run a loop in its press without fetching events, such as for an animation, or take the release alone out of the queue. During the loop both look the same, so the drag goes on after a tenth of a second. Then the steps that are handed on before the release reach the widget. Those that come after it do not, as the control has chosen to take the release alone; whether the release is still in the queue is asked for without taking it. If the release does not come within a second, the action fails, and the answer counts only what has arrived. Until the widget has the release, nothing that it begins takes the real pointer, though the button is up already.

**On macOS, Escape closes only what the widget has opened.** AppKit says of no menu and no popover who has opened it. So one counts as of the widget if it opens while that handles what was made here, or the application does in the turn after. The menu bar does not, nor what the person opens, nor a popover that was there before or comes later, by a timer. Then the error gives no advice to send Escape. During a drag nothing goes on over an open menu: a trial has shown that the menu takes what is made here, as the release closes it, and whether it would choose an item cannot be told.

**Each step of a drag waits for two pictures of the screen.** A slider of macOS 27 takes the place of the pointer only with the next picture, which may come after the release. Without the wait, the answer would have the value before, and a place between two others would be passed over. This is a time, 34 ms from when the widget has the event, and not the pictures themselves. It rests on a screen with 60 pictures a second and on a widget that draws within that. On a slower one, such as with 30, a step may be passed over, and the value of the last one come after the answer. A display link of the view would count the pictures, but a trial has shown that it gets none while the screen is locked, where an agent works too, so the time would be needed anyway.

**On macOS it rests on** what the documentation promises: events that are made with `NSEvent` and posted come back in their order, a monitor of the program (`addLocalMonitorForEventsMatchingMask`) sees them before any view, and `hitTest:` says which view that will be. Not promised are five things: the `trackingNumber` above; that a window has one pressed view for each button; that AppKit asks the two methods, and nothing else, whether a press counts; that a control which follows the pointer in a loop of its own takes an event past the monitor, and that `currentEvent` is then that one, or else, for a control that does not take it, that a tenth of a second in its loop is late enough to go on; and the name `NSRemoteView` of a view that another process draws.

**How we notice that it breaks:** a press that does not come back within a second fails the action, and is taken out of the queue if it comes later. An area that does not know itself by its number fails `hover`. The tests compare what a widget hears with what it hears from the events that stand for a user in all our tests. They cannot compare with a real mouse: that would need `CGEventPost`, and with it the pointer of the person and a permission.

**The wheel on macOS goes to the window directly.** Only Core Graphics makes such an event, and it loses its window in the queue.

## Consequences

- A control can still tell this from a user on Wayland: the number of the input is none of the compositor's, so it refuses a popup that takes the input, and the clipboard.
- After a layout GTK asks the X server where the pointer is. If the real one is over the window, a `hover` ends there.
- GTK gives a click to what it saw under the pointer last. So a person who clicks in the window after an agent has used it, without the least movement before, clicks where the pointer of the agent was. The first movement of the mouse puts that right. To take the pointer out of the window after each action would end the `hover` that an agent takes a picture of.
- A text that gets selected replaces the primary selection, as GTK gives each selection to it.
- `libc` is a direct dependency of the GTK backend now, for `dlsym`, and only with this feature. `glib` depends on it anyway.
- Left out are touch, pen, the middle button, popups of the widget, and characters that need an input method.
- A control can tell this from a user on macOS too: the class methods `mouseLocation` and `modifierFlags` of `NSEvent` tell of the real devices, and there are no movements without a button.
- An application that really is in front has not been tried on macOS: the runners of GitHub did not give it that, and a Mac that somebody works on is not ours to bring one there.
- Windows and the guide follow. Until then that backend answers that it cannot yet, and a page always says what to do instead.
