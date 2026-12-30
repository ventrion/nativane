# A Window can be shown in a widget of another application

An application that exists already takes one part of its interface from Nativane: a panel, or a page of settings. The contract is in section 6 of the architecture document, "The other direction". It is built for GTK4 and the web. What is said here of Windows and macOS was checked against the documents of the platforms, and tried on neither.

## Decisions

**What is embedded is a Window, not another kind of root.** The architecture had planned a root of any kind, made with `add_root`. But the web has shown a Window in an element of somebody else's page since the first milestone, and everything that a tree needs from its root is there already: Dialogs, Messages and dialogs for files want a Window as their owner, `closed` is where an application saves, the primary button and the paths of the inspection belong to one. A Column as a root would have needed each of these again, in the core, in the C ABI and in each binding. With a Window neither the spec nor a signature changes, and a page that was written as a program of its own is embedded as it is. The price is a word: this Window has no title bar, and `title`, its size and its Menus mean less there. `add_root` stays as it was, for tools and tests, and no platform shows such a root.

**The application asks its Window for a widget.** So it is in all languages one more function in the header or module of the platform, next to the one that puts a widget into a NativeHost, and it is decided for each Window: one application may have several embedded Windows, which share their states, and others of their own. The other way, a function that is given the container, would have to know how each container of GTK takes a child, and only the application knows where the widget goes. For Windows, where a window usually is made with its parent, the backend already keeps what has no place yet under `HWND_MESSAGE`, and `SetParent` moves it.

**The widget is a shell, and it stays when the tree goes.** GTK has no way to take a widget out of any container: `gtk_widget_unparent` is for the container alone, and a `GtkStack` or `GtkPaned` would keep a pointer to it. So when the Window closes, the shell is empty, asks for no room, and waits for its container to let it go.

**The reference is that of the application around it.** The backend holds none. So the end of the foreign window, which gives the shell up, closes the Window, and the handler of `closed` runs. If the backend held one, a page would live on unseen after its window, and nobody would save. It closes without `close_requested`: there is nothing left that could stay open.

**The size is asked, not told.** A Window of its own gets a size and keeps it. Within a container the natural size has to follow the content in both directions, and GTK asks for the height at widths that the tree has never had. So the core answers `measure_root(root, width)` at once, from the layout that it has; nothing is sent with an op, and the backends that do not embed are not concerned. AppKit asks in the same way, through `intrinsicContentSize` and the constraints. Windows does not ask, so the program has to: a function there will return this answer.

**Menus of an embedded Window are not shown, and their shortcuts do nothing**, as on the web. The menu bar belongs to the window around it, on macOS to the whole application, and a child window of Win32 [cannot have one](https://learn.microsoft.com/en-us/windows/win32/menurc/about-menus). To show it above the content with GTK alone would be a difference that an application finds on the next platform. Context menus are the tree's own and work.

**Enter stays in the tree, Escape and shortcuts leave it.** Enter presses the primary button of the Window that the focus is in, as everywhere, and it would surprise if it pressed one outside. Escape never closes a Window, so what no control has taken belongs to the window around, which may be a dialog.

**The loop needs a second way to start.** `run` checks the interface, starts the inspection and runs the loop. `start` does the first two, runs one turn and returns. Without that turn the shell would have the size zero until the loop goes on, and a window that is shown right after `start` takes its size from it and keeps it. It is portable, so it stands next to `run` and not in the module of a platform.

## What Windows and macOS need

**Win32.** The shell is a window of the backend with `WS_CHILD` and `WS_EX_CONTROLPARENT`, made under `HWND_MESSAGE`.

- The program calls `SetParent`, sizes it in its `WM_SIZE`, and [synchronizes the state of the focus marks](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setparent) (`WM_CHANGEUISTATE`), which the backend can do itself when it notices its new parent. Both need the same DPI awareness: since Windows 10 1703 `SetParent` fails otherwise, so the backend must take that of the thread, and not set its own.
- A turn is a message to a hidden window of the backend, and any loop that calls `DispatchMessage` delivers it, also one of a modal dialog.
- Tab needs a loop that calls [`IsDialogMessage`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-isdialogmessagew) for the window around it. It [looks into a window with `WS_EX_CONTROLPARENT`](https://learn.microsoft.com/en-us/windows/win32/dlgbox/dlgbox-programming-considerations), so both directions work with nothing more. A loop that does not call it has no Tab among its own controls either. It also takes Enter for the default button of the dialog, so the controls of the tree claim that key in their answer to `WM_GETDLGCODE`.
- A Dialog is owned by `GetAncestor(shell, GA_ROOT)`, looked up when it opens, and that window is disabled meanwhile.
- `WM_DESTROY` of the shell, which comes with that of its parent, is the end of the foreign window. When the tree ends first, the shell stays as an empty window, for the same reasons as with GTK.
- The size: a function returns the least and the natural size for a width, and a message to the parent says that it has changed.

**AppKit.** The shell is an `NSView`, held by its superview.

- Turns come from an observer of the main run loop, which the loop of any program runs.
- `intrinsicContentSize` and constraints for the least size answer from `measure_root`, and `invalidateIntrinsicContentSize` says that they have changed; the height follows the width in the next pass.
- Tab follows `nextKeyView`. The shell joins its first and last control to what the window around has set for it, or leaves the order to `recalculatesKeyViewLoop`.
- `keyDown:` goes from the control with the focus up the responder chain, through the shell to the window around, so Escape gets there by itself. `performKeyEquivalent:` goes down through all views and comes to the shell before the menus, so it answers only for Enter, and only while the focus is inside.
- A Dialog is a sheet of `shell.window`, looked up when it opens.
- `viewWillMoveToWindow:` says that the view comes and goes, `dealloc` that nobody has it any more.

## Consequences

- An application that ends its loop itself and wants its `closed` handlers to run calls `quit` before that. If the last window ends the loop, GTK still runs what is waiting.
- What holds a reference to the shell, or to a widget around it, keeps the Window open. In Rust, Python or Go that is any variable with such a widget in it, and `gtk_window_destroy` does not empty a window that a variable still holds. An application with such variables calls `quit`.
- The picture that the inspection takes of an embedded Window has no background, as that belongs to the window around it.
