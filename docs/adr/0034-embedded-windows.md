# A Window can be shown in a widget of another application

An application that exists already takes one part of its interface from Nativane: a panel, or a page of settings. The contract is in section 6 of the architecture document, "The other direction". It is built for GTK4, Win32 and the web. What is said here of macOS was not tried. What has a link there was checked against that document of the platform; what says "not checked" was not found in one; the rest is what we intend to build.

## Decisions

**What is embedded is a Window, not another kind of root.** The architecture had planned a root of any kind, made with `add_root`. But the web has shown a Window in an element of somebody else's page since the first milestone, and everything that a tree needs from its root is there already: Dialogs, Messages and dialogs for files want a Window as their owner, `closed` is where an application saves, the primary button and the paths of the inspection belong to one. A Column as a root would have needed each of these again, in the core, in the C ABI and in each binding. With a Window neither the spec nor a signature changes, and a page that was written as a program of its own is embedded as it is. The price is a word: this Window has no title bar, and `title`, its size and its Menus mean less there. `add_root` stays as it was, for tools and tests, and no platform shows such a root.

**The application asks its Window for a widget.** So it is in all languages one more function in the header or module of the platform, next to the one that puts a widget into a NativeHost, and it is decided for each Window: one application may have several embedded Windows, which share their states, and others of their own. The other way, a function that is given the container, would have to know how each container of GTK takes a child, and only the application knows where the widget goes. On Windows, where a window usually is made with its parent, the backend already keeps what has no place yet under `HWND_MESSAGE`, and `SetParent` moves it.

**The widget is a shell, and it stays when the tree goes.** GTK has no way to take a widget out of any container: `gtk_widget_unparent` is for the container alone, and a `GtkStack` or `GtkPaned` would keep a pointer to it. So when the Window closes, the shell is empty, asks for no room, and waits for its container to let it go.

**The reference is that of the application around it.** The backend holds none. So the end of the foreign window, which gives the shell up, closes the Window, and the handler of `closed` runs. If the backend held one, a page would live on unseen after its window, and nobody would save. It closes without `close_requested`: there is nothing left that could stay open.

**The size is asked, not told.** A Window of its own gets a size and keeps it. Within a container the natural size has to follow the content in both directions, and GTK asks for the height at widths that the tree has never had. So the core answers `measure_root(root, width)` at once, from the layout that it has; nothing is sent with an op, and the backends that do not embed are not concerned. AppKit asks too, through [`intrinsicContentSize`](https://developer.apple.com/documentation/appkit/nsview/intrinsiccontentsize) and the constraints, but not for the height at a width: that size must not depend on the frame of the view. Windows does not ask, so the program has to: a function there returns this answer.

**Menus of an embedded Window are not shown, and their shortcuts do nothing**, as on the web. The menu bar belongs to the window around it, on macOS to the whole application, and a child window of Win32 [cannot have one](https://learn.microsoft.com/en-us/windows/win32/menurc/about-menus). To show it above the content with GTK alone would be a difference that an application finds on the next platform. Context menus are the tree's own and work.

**Enter stays in the tree, Escape and shortcuts leave it.** Enter presses the primary button of the Window that the focus is in, as everywhere, and it would surprise if it pressed one outside. Escape never closes a Window, so what no control has taken belongs to the window around, which may be a dialog.

**The window around a Dialog gets a group of its own with GTK4, while something is over it.** A modal window keeps the user from all windows of its `GtkWindowGroup`, and those of an application usually have none, so it would block all of them. If the application has given its window a group, or does so meanwhile, that one stays.

**The loop needs a second way to start.** `run` checks the interface, starts the inspection and runs the loop. `start` does the first two, runs one turn and returns. Without that turn the shell would have the size zero until the loop goes on, and a window that is shown right after `start` takes its size from it and keeps it. It is portable, so it stands next to `run` and not in the module of a platform.

## Windows

What is said here was tried on Windows Server 2025, by the tests in `crates/nativane-win32/tests/win32/embedded.rs`, or is in the linked document.

**Two windows: the shell and the content area.** The application gets the shell, a child window made under [`HWND_MESSAGE`](https://learn.microsoft.com/en-us/windows/win32/winmsg/window-features#message-only-windows). The content area in it is the window of the node, as the window with a frame is that of any other Window, so all that the backend does with a window holds. When the shell gets [`WM_DESTROY`](https://learn.microsoft.com/en-us/windows/win32/winmsg/wm-destroy), what is in it still exists, and the content is taken out: the tree is whole until the core closes it, and a window of the application in a NativeHost is not destroyed with the page.

**A hook of the thread finds the keys.** The first plan was to have the controls answer `WM_GETDLGCODE` for Enter, and to leave the rest to a loop that calls [`IsDialogMessage`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-isdialogmessagew). That is not enough: the program calls it for its own window, and never for our Dialogs, of which it does not know. Tab, Enter and Escape would do nothing in them. The keys that scroll, change the page of Tabs or leave a List have no control that could take them, either. A [`WH_GETMESSAGE`](https://learn.microsoft.com/en-us/windows/win32/winmsg/getmsgproc) hook sees each message that a loop of the thread takes, also one of Windows, and may change it: what the tree has used becomes `WM_NULL`. While a menu is open it leaves the keys alone. The other way, a function that the program calls in its loop, would be forgotten, and does not reach the loops of Windows.

**Tab stays the business of the loop.** `IsDialogMessage` [looks into windows with `WS_EX_CONTROLPARENT`](https://learn.microsoft.com/en-us/windows/win32/dlgbox/dlgbox-programming-considerations), so both directions work, and only the program knows which window is the dialog. Where nobody has called it, `TranslateMessage` makes a character of the key. When the hook sees that, nobody has moved the focus, and Tab goes around in the tree.

**The awareness of the scale is that of the thread.** [`SetParent` fails](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setparent) between windows of different awareness, so `start` leaves that of the thread alone, unlike `run`.

**The size is asked with a function, and `WM_NOTIFY` says that it has changed**, as controls tell the window around them everything. It is sent after the turn, so the application can give the widget another size at once.

**The colour is looked at, not asked.** `DrawThemeParentBackground` has the window around draw one pixel, as the controls of Windows do for a transparent background. A message such as `WM_CTLCOLORSTATIC` is answered by every window that does not know it with a colour that it does not have. Whether the page is dark follows from that pixel, as a dark page in a light window would be wrong whatever the user has chosen.

**What becomes of the windows around** is told by [`SetWinEventHook`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwineventhook): a child window learns nothing when the page around it is hidden or moved to another window.

**The last turn comes with a message.** Turns come with a timer in a loop that is not ours, after everything else. But most programs call `PostQuitMessage` as their window goes, and the loop ends before a timer. So the turn that closes a lost Window runs with the posted message, which such a loop still takes.

**A panic of a handler ends the process**, as with GTK. No code of ours is below that could go on with it.

## What macOS needs

**AppKit.** The shell is an `NSView`, [held by its superview](https://developer.apple.com/documentation/appkit/nsview/addsubview(_:)).

- Turns come from an [observer](https://developer.apple.com/documentation/corefoundation/cfrunloopobserver) of the main run loop, which the loop of any program runs. In which of its modes that of a program around runs is not checked.
- `intrinsicContentSize` and constraints for the least size answer from `measure_root`, and [`invalidateIntrinsicContentSize`](https://developer.apple.com/documentation/appkit/nsview/invalidateintrinsiccontentsize()) says that they have changed. Auto Layout [has no way to ask for the height at a width](https://developer.apple.com/documentation/appkit/nsview/intrinsiccontentsize): the shell would have to invalidate its size once it has its width, which is not checked.
- Tab follows [`nextKeyView`](https://developer.apple.com/documentation/appkit/nsview/nextkeyview). The shell joins its first and last control to what the window around has set for it. A loop that the window [recalculates by itself](https://developer.apple.com/documentation/appkit/nswindow/autorecalculateskeyviewloop) goes [by the places of the views](https://developer.apple.com/documentation/appkit/nswindow/recalculatekeyviewloop()), not by the order of the tree.
- [`keyDown:`](https://developer.apple.com/documentation/appkit/nsresponder/keydown(with:)) goes from the control with the focus up the responder chain, through the shell to the window around, so Escape gets there by itself. [`performKeyEquivalent:`](https://developer.apple.com/documentation/appkit/nsview/performkeyequivalent(with:)) goes down through all views and [comes to the shell before the menus](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/EventOverview/EventArchitecture/EventArchitecture.html), so it answers only for Enter, and only while the focus is inside. Whether a default button of the window around is asked before the shell is not checked.
- A Dialog is a [sheet](https://developer.apple.com/documentation/appkit/nswindow/beginsheet(_:completionhandler:)) of `shell.window`, looked up when it opens. A window shows one sheet at a time and queues the next, so Dialogs over two embedded Windows of one window come one after the other.
- [`viewWillMoveToWindow:`](https://developer.apple.com/documentation/appkit/nsview/viewwillmove(towindow:)) says that the view comes and goes, also that it moves within its window, and is not necessarily called when a window is only closed. [`dealloc`](https://developer.apple.com/documentation/objectivec/nsobject-swift.class/dealloc) says that nobody has it any more.

## Consequences

- An application that ends its loop itself and wants its `closed` handlers to run calls `quit` before that. If the last window ends the loop, GTK still runs what is waiting.
- What holds a reference to the shell, or to a widget around it, keeps the Window open. In Rust, Python or Go that is any variable with such a widget in it, and `gtk_window_destroy` does not empty a window that a variable still holds. An application with such variables calls `quit`.
- The picture that the inspection takes of an embedded Window has no background with GTK, as that belongs to the window around it.
- A program of Win32 that asks `GetMessage` for the messages of one window only gets no turns, as they come to another one.
