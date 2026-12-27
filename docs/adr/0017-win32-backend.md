# Win32: the controls lie side by side in their window, and turns come last in its loop

The contract is in sections 3, 5 and 7 of the architecture document. What is said here of Windows was tried on Windows Server 2025, except where it says otherwise.

## The controls of a window

**All controls are children of the window itself. A Column or Row has no window of its own.** The core computes every frame anyway, so a container has nothing to do but to add its place, and to pass on whether it is visible and enabled.

- **Clipping:** Windows cuts a child window off at its parent, always. With a window for each container, `overflow: visible` of section 5 would not hold.
- **The order of Tab** is that of siblings in Windows, so with one level it is the order of the tree. The backend puts a new control after the one before it, and leaves alone those that are in their place already.
- **Invisible and disabled containers:** the backend computes both for each control and gives them to it alone. With nested windows, a control in a disabled container would look enabled, as Windows only keeps the input from it.
- **Moving a node** within its window does nothing to its control but place it, so it keeps the focus. Between windows, and out of all, the control goes with `SetParent`. Windows has no control without a window, so those of detached nodes wait in one that is never shown.
- **Resizing** places all controls in one step (`DeferWindowPos`), which Windows can do for siblings only.
- **A NativeHost** will be a window of its own among these siblings, with the style `WS_EX_CONTROLPARENT`, and hold the `HWND` of the application. So there is one place that cuts the widget off at the frame of the node, that Tab goes into and out of, and that is moved, hidden and disabled like any control, whatever class of window the application gives. What the backend knows of the focus works for windows at any depth already.
- **What is lost:** an `accessible_label` on a Column or Row has no window that could carry it, and reaches no screen reader. That would need a provider of UI Automation for the window, which can be added without a change of this.

**Changes are applied at the end of a batch.** An op changes the backend's own state, and the controls follow it once. A node that is taken out and put in again in the same batch has not moved for Windows.

## The controls

**Version 6 of the Common Controls, without a manifest of the application.** Windows gives a program the look of Windows 2000 unless its manifest asks for this version. A library cannot add a manifest to the program that uses it: Cargo passes no linker arguments on to dependents, and a resource needs a build script of the application. So the backend makes an activation context at run time and has it active while it makes a control, as Windows Forms does. Its source is manifest 124 in `shell32.dll`, which asks for just this.

- **What it costs:** the number is not documented. The backend makes a button when it starts and asks for its ideal size, which only version 6 knows. If that fails, the application does not start, and the error says why. A file of our own, such as the crate `native-windows-gui` writes, would need no number. But it has to lie on disk while Windows reads it, and in the temporary directory a normal process could replace it before an application that runs as administrator loads what it names.
- Windows that the application makes itself do not get the look from this. It has to ask for it like any program.

**Texts are measured in the way in which they are drawn:** a Button with `BCM_GETIDEALSIZE`, a Label with `DrawText` and the flags of a `STATIC`. A test compares the pixels of Labels with more room and without. With a word that is wider than the Label, `DT_CALCRECT` breaks the rest at the width of that word, unlike the control, so only then the text is drawn for its height, into a picture of one pixel.

**The natural size of a Button** has 8 logical pixels beside the text, with `BCM_SETTEXTMARGIN`, and is at least 75 by 23, as the guidelines for dialogs say. The ideal size of Windows alone leaves 4 pixels, and a button with a short text looks like a label with a border.

**Enter and the focus:** the Button with the focus is the default button, as in a dialog, so its border shows the focus also while Windows hides the dotted line, before the first key. Tab and the arrow keys are left to `IsDialogMessage`.

**Fast clicks:** a Button reports the focus only with `BS_NOTIFY`, and with that style it takes the second of two fast clicks for a double click, after which no click follows. The backend hands it on as a single one (`SetWindowSubclass`).

**A click by the inspection** has the Button send its window `BN_CLICKED`, as it does after a click. `BM_CLICK`, and the space bar as well, first take the focus and bring the window to the front, so an agent could not operate an application without disturbing what the user does. Real clicks and keys are in the tests of the crate.

**A disabled Label is drawn by the backend.** Windows gives the text a white edge, which cannot be read on a dark background. `SS_OWNERDRAW` would be the way for that, but UI Automation takes such a control for an image, so the backend draws in place of the control (`SetWindowSubclass`).

**Names for screen readers** go through Dynamic Annotation (`IAccPropServices`), which UI Automation reads. It is a COM interface, for which the crate is `windows` and not `windows-sys`.

**Dark mode** as far as Windows has it for such programs: `DWMWA_USE_IMMERSIVE_DARK_MODE` for the title bar, the theme `DarkMode_Explorer` for a Button, and the colours of the window and of a Label from the backend. The name of the theme is not documented; Explorer and many programs use it, and Windows ignores a name that it does not know. The functions of `uxtheme.dll` that have only a number are not needed. With a contrast theme, all colours are those of Windows.

## The loop

**A turn runs when nothing else waits.** Windows gives a thread its messages in an order: those that were posted, then input, then drawing, then timers. A turn as a posted message would go before the user, and one that always asks for the next would let nothing else happen. So the message only wakes the loop. It handles what waits, for 16 ms at most, and then runs the turn.

**In a loop of Windows itself** (a border is dragged, a menu or a message box is open) the message arrives in a window that is never shown. This starts a timer, and the turn comes with that, after everything else. Our loop takes the message before it runs the turn, and such a loop can begin in between, as with a click on the title bar while turns follow each other. So the timer is started when the message is taken, too, and stopped by the turn. That covers every loop, also one of which Windows tells nobody. The shortest is about 10 to 16 ms, so turns are slower there. The layout does not wait for them: Windows tells the size of the window in this loop, and the core computes the frames at once.

**A panic does not cross Windows.** It is caught in the window procedure, ends the loop of Windows if there is one, and goes on in our loop.

## The scale

**Only for the thread:** `SetThreadDpiAwarenessContext` with "per monitor", version 2, as the process may have windows of others. Edges are rounded in physical pixels, as positions in the window. A size from the core that lies on a half may be a little off, as it computes in `f32`; rounding takes one that is up to 0.01 below as the half, so that no text loses a pixel of the width it was measured with.

**The minimum size** cannot be left to `WM_GETMINMAXINFO`, which knows one height for all widths. The backend limits each size that anybody asks for in `WM_WINDOWPOSCHANGING`, and in `WM_SIZING` while a border is dragged.

## Pictures

`PrintWindow` has the window and its controls draw themselves into the picture, also when others cover it. A minimized one has no content area to ask it for, and gets the message `WM_PRINT` instead. So Windows never has an outdated window: a control is where it was put when the call returns, and what is still to be drawn is drawn when the inspection asks.

With `PW_RENDERFULLCONTENT`, `PrintWindow` copies what Windows has composed for the screen. Of 60 windows that were looked at right after they had opened, one was black. A NativeHost will need it nevertheless, for a widget that draws with the graphics card, such as a browser view. Then only a window with such a widget should be copied like that, once Windows has composed it (`DwmFlush`).

## What was not tried

- A screen reader (only what UI Automation tells of the controls), touch, and several monitors with different scales. The scale of a monitor was changed while an application was running.
- The setting "Text size" of the accessibility settings. The value in the registry alone does not change the font that Windows gives for messages, and what else its settings do was not seen.
- Windows 10. The backend needs version 1703, the inspection 1803.
