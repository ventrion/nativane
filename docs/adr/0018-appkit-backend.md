# AppKit: the controls lie side by side in the content view, and turns run when the loop is about to sleep

The contract is in sections 3, 5 and 7 of the architecture document. What is said here of macOS was tried on macOS 15 and 26, on a screen with one pixel for each point, and what two pixels change on macOS 15 alone, except where it says otherwise.

## The controls of a window

**All controls are subviews of the content view, as with Win32 ([ADR 0017](0017-win32-backend.md)). A Column or Row has no view.** The backend adds up the places, and gives each control whether it is visible and enabled.

- **Clicks:** AppKit looks for what is under the mouse only within the bounds of a view. With a view for each container, a button that sticks out of its Row would be shown, as `overflow: visible` of section 5 wants it, and could not be clicked.
- **Moving a node** within its window changes the order of the views in one call (`setSubviews`), which leaves alone what stays, so the control keeps the focus. Taken out of one view and put into another, it would lose it.
- **Disabling:** AppKit hides a view with the one around it, but knows no disabled views, only disabled controls. So the backend has to compute that in any case.
- **The order of the tree** is that of the views, in which they are drawn and VoiceOver finds them, and of the key view loop, which the backend links itself. AppKit would compute one from the places on the screen.
- **A TextInput** will be a view like the others. The field editor, which has the focus in its place and is shared by all of a window, is a view inside of it while it is edited, and the backend looks for the focus from the inside out already.
- **A NativeHost** will be a view of its own among these, which cuts its content off (`clipsToBounds`), and hold the `NSView` of the application. The key view loop goes from the control before it into that view and from there to the next control.
- **What is lost:** an `accessible_label` on a Column or Row has no view that could carry it, and VoiceOver knows no groups. The content view could give it elements without a view (`NSAccessibilityElement`), without a change of this.

**A control or window that is gone lives a little longer.** Turns run while AppKit follows the mouse on a button, and the turn may destroy that button, in the middle of one of its methods. So the backend takes it off the screen at once and releases it when the loop is back in its usual mode.

## The controls

**The frame of a node is the alignment rectangle of its control:** what one sees of it, without the shadow. Up to macOS 15 the view of a button is 14 points wider and 12 higher than that, in macOS 26 it is the same. So gaps are what the application asked for, neighbours without a gap touch, and `issues` compares with what is seen. A Label has 2 points beside its text, which are not in the frame either, so a text begins exactly where a button above it does.

**A Button** is the usual one of macOS (`NSBezelStylePush`), which has one line and one height. In a higher frame it stays as it is, in the middle, and one would see less than the node has. So a Button that is higher than its natural size, or whose text has line breaks, gets the look for that (`NSBezelStyleFlexiblePush`). The size is measured with a button that nobody sees, because the control answers for the look that it has, and the layout must not depend on what was shown before.

**A Label** is an `NSTextField`, and its cell measures (`cellSizeForBounds`), so a text is measured as it is drawn; a test compares the pixels. Two things differ from section 5 by themselves:

- AppKit breaks a word that is too long for the line anywhere. So the view of a Label is at least as wide as its longest word, and shows that beyond the frame of its node. Where the lines may end, for the longest word, Core Foundation tells by the rules of Unicode (`CFStringTokenizer`).
- A disabled one looks like any other. The backend gives it the colour for that.

**Names for VoiceOver** go to the cell of a control, as that is what AppKit shows it, and not the control.

**Return** presses no Button: in macOS it belongs to a default button, and Nativane has none.

**A click by the inspection** has the control send its action, as it does after a click. `performClick` draws the button pressed as well, and takes 0.1 s for that in macOS 26. `close` goes through the button of the title bar (`performClose`).

**Dark mode**, the accent colour and more contrast need nothing: the controls and the window follow by themselves, and no size depends on them. Nor does macOS have a setting for the font of controls. The texts are measured anew if the installed fonts change or if a window comes to a screen with another scale.

**The keyboard:** Tab reaches a Button only with the setting "Keyboard navigation" of macOS, which is off by default, and then in the order of the tree. The setting is about Tab alone: a Button takes the focus from `focus` in any case, and then Space presses it. So `focus` works on every Mac, and the conformance suite passes with and without the setting. When a window opens, AppKit gives the focus to the first control that Tab reaches, so with the setting to a Button and without it to none, as in any application of the user. Afterwards nobody inherits it: the backend takes the focus from a control before that goes, as AppKit would give it to the next one.

## The loop

**`NSApplication` runs it**, so everything works that AppKit does there. A turn is not an event but an observer of the run loop, for the moment before it falls asleep, and the last in the order of those: after the timers, after the events, and after Core Animation has brought to the screen what was drawn. A request sets a variable and wakes the loop, from any thread. It cannot get lost, as the loop never sleeps without having asked.

- **A loop of the program itself** may poll: handle what waits and go on at once, as a game does. Core Foundation does not tell its observers then that it falls asleep, because it does not, and no turn ran (tried with `CFRunLoopRunInMode` and with `nextEventMatchingMask`, both without a time to wait). So outside `run` a turn also runs when a run of the loop ends. There it may come before the event that has ended the run is handled, which is why `run` does not do the same.
- **Work without an end** therefore holds up neither input nor drawing: there is always one round of the loop between two turns. A block for `dispatch_get_main_queue`, or a source of the run loop, would come before the drawing.
- **While AppKit follows the mouse**, as when the user resizes a window, holds a button or has a menu open, it runs the same loop in another mode. The observer belongs to all the common modes, so turns run there like anywhere, at full speed.
- **The end:** `stop` and an event for `NSApplication` to notice it, not `terminate`, which ends the process. `run` can be called again, for the next application of the process. Before it returns, the loop goes round once more without waiting: macOS 26 takes the window that was closed last off the screen only then, and it would stay there while the program goes on without a loop.
- **A panic** is caught where AppKit calls the backend, stops the loop, and goes on behind `run`. If the user is dragging something, that is when they let go. In the loop of a program that runs `NSApplication` itself there is nobody to hand it to; there it is only printed.

**"Quit"** (Command and Q, the Dock, the end of the session) asks each window to close, as if the user had clicked its button, in the order of their creation. So `close_requested` runs, a window may stay, and the application goes on with it. If all windows close, the application ends by itself a moment later. Without a window there is nobody to ask, so the application that `run` runs ends as by `quit`: it may be one that opens its first window later. The answer to macOS is "not now" in all these cases, because "yes" would end the process, and `run` would never return. Only a process in which there is no window and no `run`, one that runs `NSApplication` itself and has got its delegate from an earlier `run`, is let go. **What it costs:** macOS takes this for a refusal, so logging out or shutting down stops there, and the user has to ask for it again.

## The windows

**The minimum size:** AppKit knows one height for all widths, as Windows does, so it gets the width alone. The backend limits the size that the user asks for (`windowWillResize`), and has a window grow that somebody else has made too small.

**A window that fills the screen** keeps its size like a maximized one elsewhere, and gets the one asked for meanwhile when it leaves that. One that was only zoomed still has borders, so it can be resized.

**In front or behind:** a program without a bundle, started from a terminal, is nothing for the user in macOS, so `run` gives it a place in the Dock and a menu bar, and its first window brings it to the front. For that the backend calls `activateIgnoringOtherApps`, which is deprecated: `activate`, which replaces it, asks the application in front to give way, and a terminal does not. With `NATIVANE_BACKGROUND=1` it is an accessory without a place in the Dock, whose windows open behind all others.

**The menu** has what every application has, for itself and for its windows, in English. Command and W closes a window. "Edit" will come with the TextInput, whose keys for the clipboard are items of that menu. A program that has a menu, a delegate or a bundle keeps its own.

## Pictures

The views draw themselves into the picture (`cacheDisplayInRect`), so nobody has to be asked for the permission to record the screen, and it does not matter whether the window is covered, minimized or behind others. The background belongs to the view around the content view, so that one is asked for its part, and the round corners are filled. As with Win32, a window is therefore never outdated: a control is where it was put when the call returns. A NativeHost whose widget draws with the graphics card, such as a `WKWebView`, will need another way, as that draws nothing here.

## What was not tried

- VoiceOver itself: only what the controls tell of themselves.
- A real screen with two pixels for each point. A test adds a virtual one on macOS 15, moves a window there and back and looks at frames and pictures, with `CGVirtualDisplay`, which is private. On the runner with macOS 26 that screen gets no modes and does not come, so two pixels were not tried there.
- A window that fills the screen, and logging out.
- A program with a bundle.
- Intel processors, and macOS before 15. The calls that the backend makes exist since macOS 11.
