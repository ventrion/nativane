# Win32: the controls lie side by side in their window, and turns come last in its loop

The contract is in sections 3, 5 and 7 of the architecture document. What is said here of Windows was tried on Windows Server 2025, except where it says otherwise.

## The controls of a window

**All controls are children of the window itself, but for those in a ScrollView (below). A Column or Row has no window of its own.** The core computes every frame anyway, so a container has nothing to do but to add its place, and to pass on whether it is visible and enabled.

- **Clipping:** Windows cuts a child window off at its parent, always. With a window for each container, `overflow: visible` of section 5 would not hold.
- **Where they are made:** in the window that is never shown, from where they move into theirs. An `EDIT` tells the window that it was made in what the user does, not the one that it is in, so one that was made in a Window would be silent once it had left it and that Window was closed.
- **The order of Tab** is that of siblings in Windows, so with one level it is the order of the tree. The backend puts a new control after the one before it, and leaves alone those that are in their place already.
- **Invisible and disabled containers:** the backend computes both for each control and gives them to it alone. With nested windows, a control in a disabled container would look enabled, as Windows only keeps the input from it.
- **Moving a node** within its window does nothing to its control but place it, so it keeps the focus. Between windows, and out of all, the control goes with `SetParent`. Windows has no control without a window, so those of detached nodes wait in one that is never shown.
- **Resizing** places all controls in one step (`DeferWindowPos`), which Windows can do for siblings only.
- **A NativeHost** is a window of its own among these siblings, with the style `WS_EX_CONTROLPARENT`, and holds the `HWND` of the application. So there is one place that cuts the widget off at the frame of the node, that Tab goes into and out of, and that is moved, hidden and disabled like any control, whatever class of window the application gives.
- **What is lost:** an `accessible_label` on a Column or Row has no window that could carry it, and reaches no screen reader. That would need a provider of UI Automation for the window that names its groups and says which control is in which, without taking away what Windows tells of the controls itself. This can be added without a change of the rest, and is left for when somebody works with a screen reader on it.

**Changes are applied at the end of a batch.** An op changes the backend's own state, and the controls follow it once. A node that is taken out and put in again in the same batch has not moved for Windows.

## The controls

**Version 6 of the Common Controls, without a manifest of the application.** Windows gives a program the look of Windows 2000 unless its manifest asks for this version. A library cannot add a manifest to the program that uses it: Cargo passes no linker arguments on to dependents, and a resource needs a build script of the application. So the backend makes an activation context at run time and has it active while it makes a control, as Windows Forms does. Its source is manifest 124 in `shell32.dll`, which asks for just this.

- **What others make:** the library of an extension makes its controls without the backend knowing when: a program in C, C++, Python or Go calls it between two calls of the backend. So a backend with a loop of its own leaves the context active on the thread, for good: contexts have to end in the reverse order, and an application may end within a window procedure. There is one context for the process and it is never released, as a window keeps the one that it was made under, also a window of the program that outlives the application. The window that runs the turns is made under it, so Windows activates it in the turns. The context is only left active where nothing else is, since what is active already would have to end before it. Within a program with a loop of its own the context is not left active, so there it is that of the program that counts for what is made outside of turns and of `start`.

- **What it costs:** the number is not documented. The backend makes a button when it starts and asks for its ideal size, which only version 6 knows. If that fails, the application does not start, and the error says why. A file of our own, such as the crate `native-windows-gui` writes, would need no number. But it has to lie on disk while Windows reads it, and in the temporary directory a normal process could replace it before an application that runs as administrator loads what it names.
- Windows that the application makes itself do not get the look from this. It has to ask for it like any program.

**Texts are measured in the way in which they are drawn:** a Button with `BCM_GETIDEALSIZE`, a Label with `DrawText` and the flags of a `STATIC`. A test compares the pixels of Labels with more room and without. With a word that is wider than the Label, `DT_CALCRECT` breaks the rest at the width of that word, unlike the control, so only then the text is drawn for its height, into a picture of one pixel.

**The natural size of a Button** has 8 logical pixels beside the text, with `BCM_SETTEXTMARGIN`, and is at least 75 by 23, as the guidelines for dialogs say. The ideal size of Windows alone leaves 4 pixels, and a button with a short text looks like a label with a border.

**Enter and the focus:** the Button with the focus is the default button, as in a dialog, so its border shows the focus also while Windows hides the dotted line, before the first key. Tab and the arrow keys are left to `IsDialogMessage`.

Enter and Escape are not: `IsDialogMessage` would press the default button of Windows and knows nothing of `submit`. The backend looks at them first and asks the control with the focus whether it wants the key (`WM_GETDLGCODE`), as `IsDialogMessage` does. So an open list, a text field with more lines in a NativeHost and an input method keep it. A primary Button always has the mark of a default button (`BS_DEFPUSHBUTTON`). `IsDialogMessage` takes that from every button that Tab does not lead to, so a Button accepts the mark from the backend alone. Where it is dark, that mark has no colour, and the backend draws the Button. A Button ignores Space that repeats: held while a Dialog comes up, it would press the Button there when it is let go.

**The second click of a double click** that would press a Button, or answer a Message, in another window than the first is not handed on. Windows calls a click a double click only where both are in one window, so the backend follows them in its own loop. In a loop of Windows itself, as of a message box of the application, they are not followed.

**A Dialog** is a window with an owner ([ADR 0024](0024-windows-with-an-owner.md)), with the frame of a dialog and a border to resize it with, over the middle of its owner. `DialogBox` runs a loop of its own and `CreateDialog` wants a template, so the backend does what they do:

- It disables all windows behind the front one with `EnableWindow`. A click on one leads to the Dialog, which Windows does itself.
- Before a Dialog goes, the next window is enabled and gets the keyboard. Windows gives that to no disabled window, but to one of another application.
- It disables no window that is disabled already, and so does not enable it either: a message box of the application over the same window has done that. The box enables the window again when it ends, also if a Dialog has come up over it meanwhile. So each time a window behind a Dialog gets the keyboard, it is disabled and the one in front gets it, from a message that is posted, not from within the change of the active window.
- One that is shown again behind another gets no keyboard, and is put directly behind that one.
- While the owner is minimized, Windows hides the Dialog itself, and shows it again with the owner. One that `visible` has hidden meanwhile is kept from that. One that is opened then comes up alone, as a message box does. When that goes, the keyboard goes to the minimized Window and not to a Dialog that is hidden with it, where Enter would press a button that nobody sees.

**A Message** is a window of our own on the code of the Dialog, built like a task dialog: the question in the larger font and the blue of a main instruction, the text, and a strip with the buttons, the confirming one first and Cancel last. The title bar has the title of the owner, and UI Automation gets the question as the name and the text as the description. One that grows is moved back onto the screen, and else stays where the user has put it. Only the text scrolls: a title that would be higher than half of the room on the screen is cut off, and so is a word in it that is wider than the screen.

`TaskDialogIndirect` was tried first, on Windows Server 2025:

- **A key that is held down answers it.** Enter, pressed in the window before the dialog was there and only repeated since, pressed the default button, and Space, let go in the dialog, did so too. This is what the contract forbids first of all. A callback can refuse an answer, but is not told where it comes from.
- **Buttons change only with a new page** (`TDM_NAVIGATE_PAGE`). That makes all controls anew, so a counting "Delete (5)" would take the focus back to the default button each time.
- **The call returns only when the dialog is closed.** With two over different windows, the call for the first one returned only after the second had been answered, too.
- **It is light also where applications are dark,** and an `&` in a button is a shortcut unless it is doubled.
- Escape does nothing without a button with the number `IDCANCEL` or the flag for it, and `EndDialog` closes it cleanly from outside. That would have fitted.

With our own window all rules of the Dialog hold without another line, and dark mode and a contrast theme come with it. What it costs is a layout of a few texts and buttons, and that a new look of task dialogs would not reach it.

- **Its size** follows from what is in it, and the user cannot change it. Texts break at 400 logical pixels, or at 800 if they would be higher than the screen. A text that has no room then is in an `EDIT` that only scrolls, which Tab reaches, and buttons that are too wide for a row are below each other. So the buttons are always on the screen.
- **While it is open** a change is shown at once. The window grows to the right and down, and stays on the screen.
- **The button of the frame** is grey where Escape does nothing.

**Fast clicks:** a Button reports the focus only with `BS_NOTIFY`, and with that style it takes the second of two fast clicks for a double click, after which no click follows. The backend hands it on as a single one (`SetWindowSubclass`).

**A click by the inspection** has the Button send its window `BN_CLICKED`, as it does after a click. `BM_CLICK`, and the space bar as well, first take the focus and bring the window to the front, so an agent could not operate an application without disturbing what the user does. Real clicks and keys are in the tests of the crate.

**A disabled Label is drawn by the backend.** Windows gives the text a white edge, which cannot be read on a dark background. `SS_OWNERDRAW` would be the way for that, but UI Automation takes such a control for an image, so the backend draws in place of the control (`SetWindowSubclass`).

**Names for screen readers** go through Dynamic Annotation (`IAccPropServices`), which UI Automation reads. It is a COM interface, for which the crate is `windows` and not `windows-sys`.

Windows keeps the annotations of a window with that window, but those of all menus of a process with a hidden window of its own, `MSAA_DA_Class`, which belongs to the thread that has set the first one. Runs on Windows Server 2025 have shown what follows:

- **When that thread ends,** the names of every menu in the process are gone. New ones are taken with `S_OK` and lost, on every thread, for as long as Windows counts an annotation that was not taken back. So a thread that does nothing else, `nativane-menu-names`, sets the first one and stays until the process ends. It starts when a menu first needs a name. It does not help if other code in the process has annotated a menu before, on a thread that ends.
- **Annotations of an entry are taken back all at once,** and before another text is set. Taken back one by one, or written over, Windows goes on counting them, and keeps the atom of the entry, of which a session has 16384 for all programs. An entry with a description has three annotations and leaves one atom behind until the user logs out, also when they are taken back at once.
- **Where Windows refuses an annotation,** the backend says so once on stderr: the application works without it, and an error of a turn would end it.

**Dark mode** as far as Windows has it for such programs: `DWMWA_USE_IMMERSIVE_DARK_MODE` for the title bar, the theme `DarkMode_Explorer` for a Button, and the colours of the window and of a Label from the backend. The name of the theme is not documented; Explorer and many programs use it, and Windows ignores a name that it does not know. The functions of `uxtheme.dll` that have only a number are not needed. With a contrast theme, all colours are those of Windows.

## Text fields

**A TextInput is an `EDIT` with one line.** It has the look, the menu, the keys and the undo of every text field of Windows, UI Automation knows it, and input methods work with it.

- **What is written, and when:** the backend compares with what the control holds, and touches it only if that differs. Then `SetWindowText` writes the text and `EM_SETSEL` puts the caret back by rule 5. The control counts in UTF-16 units, the rule in characters. For a selection, `EM_GETCARETINDEX` tells at which end the caret is; Windows has it from version 1809 on.
- **Undo:** `SetWindowText` empties the memory of the control for it, so Ctrl+Z does nothing after the application has written a text. The other way, `EM_REPLACESEL`, would let the user take back what the application did, up to a text that it does not allow. The control remembers one step only in any case.
- **The echo:** `EN_CHANGE` comes while `SetWindowText` runs, so the backend knows which one is its own. It also compares each text with the last that the core knows.
- **Halves of characters:** a character beyond U+FFFF arrives as two letters, each with an `EN_CHANGE`. The first is not reported.
- **What an input method composes:** most, such as those for Chinese and Japanese, show it beside the text, and the control gets it at the end. It goes on when the application writes another text, and comes in behind the caret. The one for Korean has the control put each letter into the text and replace it with the next. The control forgets which one that was when it gets another text, and would add the letter once more, so the backend ends the composition first and drops what comes of it (`WM_IME_CHAR`). The text that is written has the letter already, if the application wants it. To cancel the composition (`CPS_CANCEL`) is not enough, as this input method goes on with the same letter.
- **A finished syllable of Korean** is taken out of the text and then typed again. In between nobody is told: a change in the text of such a composition is reported with the next turn, which comes after everything that waits.
- **A paste with line breaks** is done by the backend, as the control would take only the first line.
- **Ctrl+Backspace** puts the character U+007F into an `EDIT`. The backend has it delete the word before the caret, back to where Ctrl and the left arrow key go.
- **Enter** arrives in the control (`WM_GETDLGCODE` asks for it) and is taken there, before it makes the control beep. While an input method composes, Windows gives it the key and the control sees none. The action `submit` sends the same key, and is refused during a composition, as on the web.
- **Without the focus** the control shows the beginning of a text that the application writes. When the application then gives it the focus, the caret goes behind the text, unless the user has been there since.
- **The placeholder** is the cue text of the control. It also shows while the control has the focus, as with GTK and in a browser, but not while it is disabled.
- **Dark mode:** `DarkMode_CFD` is the theme of the text fields in file dialogs; with `DarkMode_Explorer` the border is white. Its placeholder has the colour #575757 on #383838, and a disabled text is hardly better. The control asks nobody for these colours, so the backend writes both again over what the control has drawn.
- **Height:** as high as a Button, so that both fit in a Row. In a higher frame the text stays at the top, as everywhere in Windows.

## Check boxes

**A Checkbox is a `BUTTON` with `BS_AUTOCHECKBOX`:** it changes its mark itself, and the core undoes that if the application does not take it over. The box and the text are measured with `BCM_GETIDEALSIZE`, except for one without a text, for which Windows says 0 by 0. The text breaks only at a line break, like that of a Button.

**In dark mode the backend draws it.** The theme has a dark box, but the text would stay black, whatever the window answers to `WM_CTLCOLORSTATIC`. The control asks before it draws (`NM_CUSTOMDRAW`), so no other procedure is needed for that. The box is drawn with the theme, so it is the same.

**The action `toggle`** sets the mark and has the control send `BN_CLICKED`, for the same reason as with a Button.

## Slider and ProgressBar

**A Slider is a trackbar** (`msctls_trackbar32`), which knows whole positions. The backend counts steps with them, or parts of the range, and keeps the number itself.

**What Windows cannot know of a window is an annotation.** The windows of Dialogs and Messages are of a class of the backend, so they get the role of a dialog, with which NVDA reads the texts in them. NVDA says nothing of a list item that the focus comes into, and no place that is annotated on a window; so the window around a row of a List is a row for MSAA, whose name is its place, and a list item for UI Automation. The place of an option of a RadioGroup and of a tab is not heard with NVDA. It does not use UI Automation for these controls of Windows, and a place in their names would change the names that tools and tests find them by.

**It answers UI Automation itself.** Windows would tell a tool the positions: 3 of 0 to 10 for 0.3 of 0 to 1. Dynamic Annotation can replace the value that is read out, but not the numbers of the pattern `RangeValue`. So the control has a provider of its own (`WM_GETOBJECT`, `IRawElementProviderSimple`), with the number, the limits and the steps. A provider replaces all that Windows says of a control by itself, except what it knows of any window, so this one also has the name, the description and the kind. `SetValue` goes the way of the keys, with a `change`. The calls may come on any thread. The provider therefore knows only what the backend has put there, and sends the control a message for the rest. Containers that are to be seen by tools will need providers as well; they belong in `sys/automation.rs`.

**The wheel** goes on to the window around, as `DefWindowProc` hands it on. The trackbar would move.

**In dark mode and in a contrast theme** the trackbar asks for each of its parts (`NM_CUSTOMDRAW`). The dark theme has a white channel and a light thumb for a disabled one, so the backend fills both in the colours of the switch of a Toggle. In a contrast theme they are those of the system. The thumb that can be moved keeps its look in dark mode.

**The dark look of a progress bar** is one for a light window. So it gets none, and the colours of the backend, which only a bar without a look takes. That one gives itself a white edge (`WS_EX_STATICEDGE`), which the backend takes away while it is dark. In a contrast theme it has the edge, or an empty bar could not be seen.

**`GetWindowSubclass` is missing** by name in the version of `comctl32.dll` with which a program without a manifest starts, although its three neighbours are there. A program that names it does not start.

## Tabs

**Tabs are a tab control (`SysTabControl32`) and a window for each page beside it.** The control knows no pages: it draws the frame around the place of one, and tells which tab was chosen. The window of a page is a view that does not scroll. It cuts off what sticks out, is what UI Automation knows as the page, with its name, and shows or hides all that is on it at once.

- **The control has a hole where the page is** (`SetWindowRgn`). It is before its pages in the order of Tab, so it lies over them, and would draw and take the clicks there. To put the pages into the control instead has them drawn over it, but the dialogs of Windows go either into a control with Tab or stop at it, not both.
- **The colour of a page** is not that of a window where Windows has a theme for tabs. The backend asks the theme by having it draw a page, and uses the answer for all that is on one: Labels, the background of the buttons, ScrollViews, the rows of a List. In a contrast theme and in dark mode both are the same.
- **Dark mode:** the tab control has no dark look, so the backend draws all of it, with the two buttons that scroll the tabs (`msctls_updown32`).
- **A tab that is disabled** Windows does not know either. The backend writes its text over the one that Windows has drawn, takes no click there, and passes over it with the keys, which it handles itself.
- **Ctrl with Tab, Page Up and Page Down** show another page from inside one, as in the property sheets of Windows, unless the control with the focus asks for all keys. In a Table Ctrl with Page Up and Page Down is its own.
- **A tool that uses UI Automation** chooses a tab with a message to the control, which tells of it as if the user had. If the tab is disabled, the backend chooses the old one again.
- **The space around the texts** does not follow the scale by itself (`TCM_SETPADDING`).
- **The size of the row** and the edges around the page are what the control answers to `TCM_ADJUSTRECT`. How wide all tabs are follows from their places.
- **The control scrolls to a tab only when it is chosen anew,** so after a change of the tabs or of its width the backend chooses none and then the same one again, if that is not in view.

## ScrollView

**A window of the backend with a scroll bar of Windows** (`WS_VSCROLL` or `WS_HSCROLL`) and with the style `WS_EX_CONTROLPARENT`, so that Tab goes into it. What it scrolls is in it, side by side as in a window, because Windows cuts that off at its edge. It has the procedure of a Window, so what its controls ask and tell, such as their colours and clicks, is answered there in the same way. Text fields, trackbars and check boxes tell the hidden window that they were made in, wherever they are.

- **What is out of view is put just outside of it,** on the side where it is. Windows limits places to 16 bits, and the content may be far longer. Tab goes by the order of siblings and not by places, so it finds them. A step of the wheel moves only what is in view before or after it: with 1,000 check boxes that took 3 ms on GitHub's machine, and 5 ms with the drawing, in a build without optimization. The inspection computes where such a control really is. UI Automation has the place outside of the view, and does not say that the control is off the screen.
- **All controls move in one step** (`DeferWindowPos`), and Windows copies what it has drawn of them. `ScrollWindowEx` would move every control, also those far away.
- **Another parent:** Windows hides a control while it gets one (`SetParent`), and gives the focus to the old parent. So the backend gives it back, once the control is in its place. The caret, the selection and Undo are in the control and stay. What an input method composes ends, as with any loss of the focus. A drag ends, as the backend takes the mouse from the control first.
- **The bar** is there also if there is nothing to scroll (`SIF_DISABLENOSCROLL`). Its dark look is that of the theme `DarkMode_Explorer`. While the user drags it, Windows runs a loop of its own, in which turns come with the timer. A view that is hidden, moved or destroyed meanwhile ends that. If the content gets longer during a drag, the way of the thumb is still that of the beginning, so the new end is reached with the next one.
- **The wheel** moves by the lines that the user has set, a line being one of text, and never by more than a page. Parts of a step, as touchpads send them, add up. Shift and the wheel, and a wheel that tilts, scroll horizontally. A view that has no further to go leaves the wheel to the window around, as `DefWindowProc` does it.
- **The open list of a Select** closes without a choice when its view scrolls, moves or is hidden. It is a window above all others, and Windows would leave it where it was.
- **Keys:** the loop of the backend looks for them, as it does for Tab. A program with a loop of its own has neither. Page Up and Down, Home and End scroll the vertical ScrollView around a control that has no use for them, from a TextInput and the row of tabs only those for a page, and a view that has no further to go leaves the key to the one around it. The arrows scroll from a view that has the focus, as elsewhere they move it. When a key has moved the focus, the view scrolls to it; a click does not scroll.
- **A view that takes the focus itself** loses `WS_EX_CONTROLPARENT` and gets `WS_TABSTOP`. This is decided when Tab is pressed, as widgets of the application change when they like. The dotted line of the focus lies along its edge, below the controls there. A disabled view takes it too, as it still scrolls.

## List

**The same window with a bar, and in it a window around each row that there is.** That one cuts the row off, which Windows does for a child window by itself, and tells screen readers its place. With it a row moves in one piece.

- **Only the rows in view are shown.** The margin that the core keeps is hidden, so Tab and UI Automation pass over it without more work, and Windows draws nothing of it. A row with the focus stays shown, just outside of the view if it is far away, as Windows takes the focus from what is hidden. Once the focus has left it, it is hidden.
- **A step of the wheel** is one call of `ScrollWindowEx`, and the rows that come into view are shown after it. `DeferWindowPos`, as in a ScrollView, had all controls in view draw themselves again: 9 ms for the moves and 21 for the drawing with 40 rows on GitHub's machine, in place of 2 and 2.
- **A row that leaves the List** is hidden where it is, with all its controls, and destroyed when the core says so. An open list in it closes, and a drag ends. One that was detached lives on, and goes on to wherever it is put, also turns later. If its List is destroyed meanwhile, the window around it waits in the hidden window of the backend, as Windows would destroy it with the List.
- **Its controls are made in the window around the row,** and not in the hidden window of the backend as all others. That saves a `SetParent` for each, half as much as making it. But a control can be taken out of its row and outlive it, and what it tells the window that it was made in has to arrive. So when a row goes while such a control lives, the window around the row moves into the hidden window, answers as before, and is destroyed with the last of these controls.
- **What Windows says of the size of a short text** is remembered for each scale, as the rows have the same buttons and the core asks for each size up to three times. This took a quarter of the time of a row. A long text is asked for each time: one that wraps would add a copy of itself for each width that its window has while it is resized.
- **Tab:** the dialogs of Windows stop at a window or go into it, by its styles, and a List needs both. So before each press of Tab the backend chooses: going forwards they stop at the List, going backwards from behind they go into it. From the List to its first control and back, and around in a window with nothing else in it, the backend moves the focus itself, as the dialogs do it: a TextInput selects its text, and the focus is shown.
- **The line of the focus** is a window with a hole that lies over the rows, since these cover all of the List. It is there while the List itself has the focus and Windows shows it. The mouse goes through it.
- **For UI Automation** Dynamic Annotation says that the window is a list and what is around a row an item of it, with its place and the number of all, as for the buttons of a RadioGroup. A row is told when it is shown.
- **How many windows:** a process may have 10,000 by default. A row with three controls takes four, and with 40 rows in view and the margin of the core there are at most 200 rows, so 800 windows, and for a moment as many more that wait to be destroyed.
- **A disabled List** still scrolls with the wheel and the bar, as a ScrollView does, but takes no focus.

## Windows of the application

**The application gives an `HWND`,** as this is what every library for Windows has to offer, from a control of Windows to a browser view. The contract is in section 6 of the architecture document.

- **It is a child of `HWND_MESSAGE` before and after.** A child window needs a parent when it is made, and this is the one that Windows has for windows that are nowhere. If any other were allowed, the backend could not tell a free window from one that is in use, nor give it back as it came. A window with a frame or a popup is refused rather than changed, as its styles are the application's.
- **Whose it is:** Windows destroys a window with its parent. So the backend takes the content out before it destroys a host, and the application ends with its windows still there.
- **Its size:** `WM_GETMINMAXINFO`, `BCM_GETIDEALSIZE` and the like know the size of a few classes or the limits of a user, and nothing holds for all. The size with which the application has made the window is something it had to say anyway. A later `SetWindowPos` is caught before it happens (`WM_WINDOWPOSCHANGING`, `SetWindowSubclass`), and the size is taken for the wish of the application.
- **What it tells its parent** would be lost in the host. A function to register for it would be one more thing with a lifetime. Sent back as `OCM_` messages, it reaches the procedure that the application has put on its control for other reasons already.
- **Controls that remember their first window:** an `EDIT` and most of the common controls send what they have to tell to the window that they were made in. `HWND_MESSAGE` as that window would lose it all, so `control` makes them in a window of its own that is never seen, takes them out, and passes on what it gets to the window that they are in. A combo box or a toolbar passes on what it gets from inside to that window too, so what comes back goes to the next window around. `CCM_SETNOTIFYWINDOW` would not do: only some of the common controls know it, and an `EDIT` is none of them. A control that the application makes itself tells the window that it has chosen.
- **`WM_CLOSE`:** a text field with more lines posts it to such a window on Escape, and Windows destroys what does not answer. A NativeHost and that window answer it.
- **The function `control`** makes a control of Windows with the parent that is needed, as that is five lines of `unsafe` code, with version 6 of the Common Controls, which an application without a manifest would not get, and with a size in logical pixels.
- **A `WebView2`** is not a window, but wants one as its parent. The application gives the NativeHost a window of its own and that window to WebView2. This was not tried.

## The loop

**A turn runs when nothing else waits.** Windows gives a thread its messages in an order: those that were posted, then input, then drawing, then timers. A turn as a posted message would go before the user, and one that always asks for the next would let nothing else happen. So the message only wakes the loop. It handles what waits, for 16 ms at most, and then runs the turn.

**A Menu is a menu of Windows, and the backend draws its entries where it is dark.** Windows has no documented colours for that: the messages with which it draws a dark bar itself are not described anywhere. Entries that the owner draws are, and so is a background for menus. A light bar below a dark title would be the first thing that everybody sees. The texts stay in the menu, so screen readers and the first letters find them. In the light look and in a contrast theme Windows draws all of it. The keys of shortcuts are looked up by the loop and not with `TranslateAccelerator`, which knows neither the control with the focus nor what a key types. While a menu is open, a message filter (`WH_MSGFILTER`) does the same, and keeps the repetitions of a held key from choosing again. Of a key that is used with Alt, or of F10, Windows is told without saying which: it would open the menu as the key is let go, and close the window for F4.

**The content keeps its size beside the bar**, so the backend sizes the window when a bar comes, goes or changes, and when the user chooses another font for menus. Windows itself makes a window higher then by what one line grows, but not for more lines, nor what a maximized window goes back to; the backend does the latter by one line. A window that is maximized or minimized is not sized, and at another scale it goes where Windows says. What it goes back to is set with `SetWindowPlacement`, with `SW_HIDE` or `SW_SHOWNA`: the state that `GetWindowPlacement` answers would show a hidden window.

**In a loop of Windows itself** (a border is dragged, a menu or a message box is open) the message arrives in a window that is never shown. This starts a timer, and the turn comes with that, after everything else. Our loop takes the message before it runs the turn, and such a loop can begin in between, as with a click on the title bar while turns follow each other. So the timer is started when the message is taken, too, and stopped by the turn. That covers every loop, also one of which Windows tells nobody. The shortest is about 10 to 16 ms, so turns are slower there. The layout does not wait for them: Windows tells the size of the window in this loop, and the core computes the frames at once.

**A panic does not cross Windows.** It is caught in the window procedure, ends the loop of Windows if there is one, and goes on in our loop.

## The scale

**Only for the thread:** `SetThreadDpiAwarenessContext` with "per monitor", version 2, as the process may have windows of others. Edges are rounded in physical pixels, as positions in the window. A size from the core that lies on a half may be a little off, as it computes in `f32`; rounding takes one that is up to 0.01 below as the half, so that no text loses a pixel of the width it was measured with.

**The minimum size** cannot be left to `WM_GETMINMAXINFO`, which knows one height for all widths. The backend limits each size that anybody asks for in `WM_WINDOWPOSCHANGING`, and in `WM_SIZING` while a border is dragged.

## Pictures

What is in a NativeHost is not asked whether it is drawn. The backend has it draw when somebody asks for a picture, and a widget that asks for the next drawing in each one would never be current.

`PrintWindow` has the window and its controls draw themselves into the picture, also when others cover it. A minimized one has no content area to ask it for, and gets the message `WM_PRINT` instead. So Windows never has an outdated window: a control is where it was put when the call returns, and what is still to be drawn is drawn when the inspection asks.

With `PW_RENDERFULLCONTENT`, `PrintWindow` copies what Windows has composed for the screen. Of 60 windows that were looked at right after they had opened, one was black. A widget that draws with the graphics card, such as a browser view, is only in this picture, and nothing tells whether a widget is one. So a Window with something in a NativeHost is copied like that, once Windows has composed it (`DwmFlush`). If all of it is black, the backend tries once more, and then has the window draw itself. A test looks at a swap chain in a host. Such a part may be several pictures behind, and each picture that the inspection takes brings the next one: on the runner, whose driver computes on the processor, up to seven older ones came after an animation before that which the chain had shown last, 200 ms after it as well, and up to three of them were alike. The program was at rest by then. So who compares pictures waits for one that stays. It was not seen on a computer with a graphics card, as none was tried.

## What was tried with input methods

The runner of GitHub has those of Windows, although none is switched on. The tests in `tests/composition` switch on Pinyin and Korean (`ITfInputProcessorProfileMgr`), type, and look at what is composed, at the text and at the events. Windows takes a moment for this, and an input method that says that it is there may still let the first key pass, so the tests type until it composes. They are a program of their own, as an input method is there for whatever has the focus.

## What was not tried

- Scrolling with a finger or a touchpad: only the messages that a touchpad sends.
- The input method for Japanese and others than these two, and the window with the words to choose from: where it opens was not looked at.
- A screen reader (only what UI Automation tells of the controls), touch, and several monitors with different scales. The scale of a monitor was changed while an application was running.
- The setting "Text size" of the accessibility settings. The value in the registry alone does not change the font that Windows gives for messages, and what else its settings do was not seen.
- Windows 10. The backend needs version 1703, the inspection 1803.
