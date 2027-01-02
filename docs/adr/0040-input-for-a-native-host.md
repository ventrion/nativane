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

**On Windows it is messages that are posted to the window of the widget.** `SendInput` is out, as it moves the pointer of the person and goes to whatever is in front. For as long as a message is handled, the thread has the keys that belong to it: a hook of the thread (`WH_GETMESSAGE`) sets them with `SetKeyboardState` as a loop takes the message out of the queue, and puts back those of the person before the next one. So it works in the loop of a menu, a scroll bar or a message box.

**A loop that takes only some messages is driven by another thread.** Many controls wait for the release with `GetMessage` for their own window or for the mouse alone. That leaves in the queue what the backend posts to itself to go on, and its timer, so the release would never be made and the application would hang. So while there is input, a second thread sends a message to the hidden window of the backend once that has heard nothing for 750 ms. What is sent is handed on by Windows in every call that looks for a message, whatever that asks for. The thread is one of those that Windows keeps for timers, and not one of our own: an application may end by the destructor of a variable of its thread. Up to Rust 1.97, Windows lets no other thread end meanwhile, and to wait for one there takes for ever. It stops by itself once the window is gone, as the C interface leaves applications behind on purpose when their thread ends.

It is not sooner for `DragDetect`, and for Windows itself after a press on a title. Those wait for real input alone, but give up after 500 ms without any message. That was measured, and does not change with the time for a double click. A first version that sent one every 50 ms kept them waiting. Once the loop is known to take only some, three come quickly for each step.

A loop that wants real input alone and waits without an end (`PM_QS_INPUT`) gets none of ours. There the action fails after a while and says that the release has not arrived, and the release stays in the queue.

A loop that sleeps in `MsgWaitForMultipleObjects` without an end until there is real input (`QS_MOUSE`, `QS_INPUT`) is not even woken by ours, and not by what is sent. If it has not looked for other messages before it sleeps, the thread stands still: the widget stays pressed and no answer comes, until the person moves the mouse over the application or presses a key in it. Only `QS_SENDMESSAGE` and `QS_POSTMESSAGE` would wake it. Real input would too, but that is the pointer of the person.

**There it rests on** what the documentation of Windows promises: a hook sees what `GetMessage` returns and may change it, `SetKeyboardState` changes the keys of the calling thread alone, and posted messages keep their order. Not promised are two things. A message has a mark in the upper half of `wParam` until the hook takes that off, which the messages of the mouse and the keyboard leave free. And the window with which `DoDragDrop` takes the pointer is known by the name of its class.

Nor is it promised that what is sent passes a filter of `PeekMessage`, but the tests have loops with each.

**How we notice that it breaks:** a message that does not come back within a second fails the action, and so does a hook that cannot be set. The tests compare what a control hears with what it hears from `SendInput`, at two scales.

**Nothing is given while the thread of the application has its keys together with another one.** Windows joins the input of two threads, also of two processes, when a window of one is in or over a window of the other, or when a program asks for it with `AttachThreadInput`. Both have one state of the keyboard, one focus and one active window then, so a key could go to where the person is typing. So all windows of the thread are refused, and not only the part that belongs to the other:

- An application with a window of another thread or process anywhere in one of its windows, such as that of WebView2, gets no input at all.
- While an OpenDialog or a SaveDialog is open over any window, which is on a thread of its own, the others get none either.
- Windows has no function that tells what `AttachThreadInput` has joined. It shows in `GetGUIThreadInfo`, which names the same active window for both threads. While none is active it is not seen, and nobody types there then.

If it happens while a button is held, the release still goes out, but with the keys as they are.

**A drag out of a widget is ended and not foreseen.** Nothing tells before that a control will call `DoDragDrop`. That follows the real pointer and offers what is dragged to the window below it at once, before it looks at any message. So as soon as it takes the pointer, a window of one pixel of our own is put below the real one until the drag is over, and it gets Escape.

**The same goes for a widget that moves or sizes a window,** as one does that draws the title of its window itself. Windows follows the real pointer until a button is released. The loop gets Escape, which puts the window back, and the action fails. While the person holds a button, that waits until they let go.

**The release goes to whatever has the pointer by then,** also to a window that the widget has opened with the press and given the pointer to. Nobody else had it before, and it would keep the pointer for ever. The rest of a drag does not go there.

**What the person does in the application goes on.** They may press a control, open a list or move a window between two steps of a drag. The window that has the pointer, or that is moved, is then theirs and gets nothing from here. So for as long as a button is pressed, we note for each capture, each menu and each move as it begins (`SetWinEventHook`) who has pressed something last, the person or the agent. A press in the queue is one of the person if their key or button is down, or if the release is in the queue already: a widget may post itself such a message. Windows takes the pointer for a window and waits for a movement before it moves that, and a key that the person presses in between changes nothing. To look at the real button alone is not enough, as a list is open and a window is moved with the keys while nothing is held.

If the pointer is theirs, the release goes to the window that was pressed and to no other. Some loops take every release in the queue for the own one, whatever window it is for: that of Windows as a window is moved, a menu, `DoDragDrop`, and any that wants the mouse alone. There the release, and with it the answer, waits until the person is done. To end their drag would be worse than to wait, and to leave the widget pressed too. If the application ends meanwhile, the widget gets no release.

**A window behind another program gets the focus within its own thread,** as it will have it when the person comes back. It does not come to the front.

## Consequences

- A control can still tell this from a user on Wayland: the number of the input is none of the compositor's, so it refuses a popup that takes the input, and the clipboard.
- After a layout GTK asks the X server where the pointer is. If the real one is over the window, a `hover` ends there.
- GTK gives a click to what it saw under the pointer last. So a person who clicks in the window after an agent has used it, without the least movement before, clicks where the pointer of the agent was. The first movement of the mouse puts that right. To take the pointer out of the window after each action would end the `hover` that an agent takes a picture of.
- A text that gets selected replaces the primary selection, as GTK gives each selection to it.
- `libc` is a direct dependency of the GTK backend now, for `dlsym`, and only with this feature. `glib` depends on it anyway.
- On Windows a control that asks for the real devices instead of its messages can tell the difference: `GetCursorPos`, `GetAsyncKeyState`, `GetMessagePos`, `DragDetect`. There is no `WM_MOUSEHOVER`, no `WM_SETCURSOR`, no raw input.
- Input that `AttachThreadInput` has joined goes unseen while no window of the two threads is active. A key from here is then in the keyboard of the other thread too while it is handled.
- The first step in a loop that takes only some messages needs about a second, as the second thread is silent for 750 ms. Those after it are quick.
- On 32-bit Windows the action answers that it cannot, as `wParam` has no upper half for the mark there. Today the whole backend builds only for 64 bit.
- Left out are touch, pen, the middle button, popups of the widget, and characters that need an input method.
- macOS and the guide follow. Until then that backend answers that it cannot yet, and a page always says what to do instead.
